use std::sync::Arc;
use std::time::{Duration, Instant};

use copybox_core::database::DatabaseService;
use copybox_core::hotkeys::{effective_binding, parse_gesture, HotkeyAction};
use copybox_core::settings::SettingsManager;
use copybox_linux::hotkey_x11::X11HotkeyManager;
use copybox_linux::keymap::{keysym_to_vk, x11_state_to_mods};
use copybox_linux::single_instance::IpcCommand;
use copybox_linux::util::{ease_out_cubic, eval_edge_dwell_hit, ResizeEdge};
use copybox_linux::x11_window_info::{
    get_foreground_window_info, intern_atom, is_foreground_window_fullscreen, query_monitors,
    query_pointer_pos,
};
use copybox_linux::xdnd_x11::{register_x11_drop_target, X11DropTargetState};
use copybox_platform::traits::GlobalHotkeyBackend;
use copybox_platform::types::ScreenRect;
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ChangeWindowAttributesAux, ClientMessageEvent, ColormapAlloc,
    ConfigureWindowAux, ConnectionExt, CreateWindowAux, EventMask, ImageFormat, PropMode,
    VisualClass, Visualid, Window, WindowClass, CLIENT_MESSAGE_EVENT,
};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use crate::gfx::SkiaSurface;
use crate::linux_host::driver::{HostDirective, LinuxAppDriver, LinuxClipboardMode};

const NET_WM_STATE_REMOVE: u32 = 0;
const NET_WM_STATE_ADD: u32 = 1;
const NET_WM_MOVERESIZE_MOVE: u32 = 8;

fn pick_argb_visual(conn: &RustConnection, screen_num: usize) -> (u8, Visualid, bool) {
    let screen = &conn.setup().roots[screen_num];
    for depth_info in &screen.allowed_depths {
        if depth_info.depth == 32 {
            for vis in &depth_info.visuals {
                if vis.class == VisualClass::TRUE_COLOR {
                    return (32, vis.visual_id, true);
                }
            }
        }
    }
    (screen.root_depth, screen.root_visual, false)
}

fn detect_x11_dpi_scale(conn: &RustConnection, root: Window) -> f32 {
    for var in ["COPYBOX_SCALE", "GDK_SCALE", "QT_SCALE_FACTOR"] {
        if let Ok(raw) = std::env::var(var) {
            if let Ok(val) = raw.trim().parse::<f32>() {
                if val.is_finite() && (0.5..=4.0).contains(&val) {
                    return val.clamp(1.0, 3.0);
                }
            }
        }
    }
    if let Ok(cookie) = conn.get_property(
        false,
        root,
        AtomEnum::RESOURCE_MANAGER,
        AtomEnum::STRING,
        0,
        4096,
    ) {
        if let Ok(reply) = cookie.reply() {
            let text = String::from_utf8_lossy(&reply.value);
            for line in text.lines() {
                if let Some(rest) = line.trim().strip_prefix("Xft.dpi:") {
                    if let Ok(dpi) = rest.trim().parse::<f32>() {
                        if dpi.is_finite() && dpi >= 72.0 {
                            return (dpi / 96.0).clamp(1.0, 3.0);
                        }
                    }
                }
            }
        }
    }
    1.0
}

fn apply_frameless_hints(conn: &RustConnection, win: Window) {
    if let Some(motif) = intern_atom(conn, "_MOTIF_WM_HINTS") {
        // flags=MWM_HINTS_DECORATIONS (2), functions=0, decorations=0, input_mode=0, status=0
        let hints: [u32; 5] = [2, 0, 0, 0, 0];
        let _ = conn.change_property32(PropMode::REPLACE, win, motif, motif, &hints);
    }
    if let Some(net_wm_name) = intern_atom(conn, "_NET_WM_NAME") {
        if let Some(utf8) = intern_atom(conn, "UTF8_STRING") {
            let _ = conn.change_property8(PropMode::REPLACE, win, net_wm_name, utf8, b"CopyBox");
        }
    }
    let _ = conn.change_property8(
        PropMode::REPLACE,
        win,
        AtomEnum::WM_NAME,
        AtomEnum::STRING,
        b"CopyBox",
    );
    let _ = conn.change_property8(
        PropMode::REPLACE,
        win,
        AtomEnum::WM_CLASS,
        AtomEnum::STRING,
        b"copybox\0CopyBox\0",
    );
}

fn send_wm_state_toggle(
    conn: &RustConnection,
    root: Window,
    win: Window,
    state_atom: Atom,
    prop: Atom,
    enable: bool,
) {
    let ev = ClientMessageEvent {
        response_type: CLIENT_MESSAGE_EVENT,
        format: 32,
        sequence: 0,
        window: win,
        type_: state_atom,
        data: [
            if enable {
                NET_WM_STATE_ADD
            } else {
                NET_WM_STATE_REMOVE
            },
            prop,
            0,
            1,
            0,
        ]
        .into(),
    };
    let _ = conn.send_event(
        false,
        root,
        EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
        ev,
    );
}

fn apply_wm_state_hints(
    conn: &RustConnection,
    root: Window,
    win: Window,
    show_in_taskbar: bool,
    mapped: bool,
) {
    let Some(net_wm_state) = intern_atom(conn, "_NET_WM_STATE") else {
        return;
    };
    let above = intern_atom(conn, "_NET_WM_STATE_ABOVE");
    let skip_taskbar = intern_atom(conn, "_NET_WM_STATE_SKIP_TASKBAR");
    let skip_pager = intern_atom(conn, "_NET_WM_STATE_SKIP_PAGER");
    let win_type = intern_atom(conn, "_NET_WM_WINDOW_TYPE");
    let type_val = if show_in_taskbar {
        intern_atom(conn, "_NET_WM_WINDOW_TYPE_NORMAL")
    } else {
        intern_atom(conn, "_NET_WM_WINDOW_TYPE_UTILITY")
    };

    if let (Some(wt), Some(tv)) = (win_type, type_val) {
        let _ = conn.change_property32(PropMode::REPLACE, win, wt, AtomEnum::ATOM, &[tv]);
    }

    if mapped {
        if let Some(a) = above {
            send_wm_state_toggle(conn, root, win, net_wm_state, a, true);
        }
        if let Some(st) = skip_taskbar {
            send_wm_state_toggle(conn, root, win, net_wm_state, st, !show_in_taskbar);
        }
        if let Some(sp) = skip_pager {
            send_wm_state_toggle(conn, root, win, net_wm_state, sp, !show_in_taskbar);
        }
    } else {
        let mut states = Vec::with_capacity(3);
        if let Some(a) = above {
            states.push(a);
        }
        if !show_in_taskbar {
            if let Some(st) = skip_taskbar {
                states.push(st);
            }
            if let Some(sp) = skip_pager {
                states.push(sp);
            }
        }
        let _ = conn.change_property32(
            PropMode::REPLACE,
            win,
            net_wm_state,
            AtomEnum::ATOM,
            &states,
        );
    }
    let _ = conn.flush();
}

fn initiate_window_move_drag(conn: &RustConnection, root: Window, win: Window) {
    let Some(atom) = intern_atom(conn, "_NET_WM_MOVERESIZE") else {
        return;
    };
    let Some(pt) = query_pointer_pos(conn, root) else {
        return;
    };
    let _ = conn.ungrab_pointer(x11rb::CURRENT_TIME);
    let ev = ClientMessageEvent {
        response_type: CLIENT_MESSAGE_EVENT,
        format: 32,
        sequence: 0,
        window: win,
        type_: atom,
        data: [pt.x as u32, pt.y as u32, NET_WM_MOVERESIZE_MOVE, 1, 1].into(),
    };
    let _ = conn.send_event(
        false,
        root,
        EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
        ev,
    );
    let _ = conn.flush();
}

fn initiate_window_resize_drag(
    conn: &RustConnection,
    root: Window,
    win: Window,
    edge: ResizeEdge,
) {
    let Some(atom) = intern_atom(conn, "_NET_WM_MOVERESIZE") else {
        return;
    };
    let Some(pt) = query_pointer_pos(conn, root) else {
        return;
    };
    let _ = conn.ungrab_pointer(x11rb::CURRENT_TIME);
    let ev = ClientMessageEvent {
        response_type: CLIENT_MESSAGE_EVENT,
        format: 32,
        sequence: 0,
        window: win,
        type_: atom,
        data: [pt.x as u32, pt.y as u32, edge.x11_moveresize_dir(), 1, 1].into(),
    };
    let _ = conn.send_event(
        false,
        root,
        EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
        ev,
    );
    let _ = conn.flush();
}

const SUPER_V_HOTKEY_ID: i32 = 9001;

fn apply_x11_backdrop_blur(conn: &RustConnection, win: Window, material: &str) {
    let Some(blur_atom) = intern_atom(conn, "_KDE_NET_WM_BLUR_BEHIND_REGION") else {
        return;
    };
    if material.eq_ignore_ascii_case("Mica") || material.eq_ignore_ascii_case("Acrylic") {
        // Empty CARDINAL array tells KWin to blur behind the full ARGB window contour.
        let _ = conn.change_property32(
            PropMode::REPLACE,
            win,
            blur_atom,
            AtomEnum::CARDINAL,
            &[],
        );
    } else {
        let _ = conn.delete_property(win, blur_atom);
    }
    let _ = conn.flush();
}

fn rebind_global_hotkeys(
    hk_mgr: &mut X11HotkeyManager,
    driver: &LinuxAppDriver,
) -> (Vec<(i32, HotkeyAction)>, bool) {
    hk_mgr.unregister_all();
    let mut table = Vec::new();
    let settings = &driver.state.settings_mgr.settings;
    for (idx, &action) in HotkeyAction::ALL_GLOBAL.iter().enumerate() {
        let raw = effective_binding(settings, action);
        if raw.trim().is_empty() {
            continue;
        }
        if let Some(g) = parse_gesture(&raw) {
            let id = (idx + 1) as i32;
            if hk_mgr.register_hotkey(id, g.win32_mods(), g.vk) {
                table.push((id, action));
            }
        }
    }
    let mut super_v_conflict = false;
    if settings.takeover_win_v {
        if hk_mgr.register_hotkey(SUPER_V_HOTKEY_ID, 0x0008, b'V' as u32) {
            table.push((SUPER_V_HOTKEY_ID, HotkeyAction::ToggleWindow));
        } else {
            super_v_conflict = true;
        }
    }
    (table, super_v_conflict)
}

fn lookup_keysym(
    conn: &RustConnection,
    keycode: u8,
    shift: bool,
) -> Option<u32> {
    let reply = conn.get_keyboard_mapping(keycode, 1).ok()?.reply().ok()?;
    let per = reply.keysyms_per_keycode as usize;
    if per == 0 || reply.keysyms.is_empty() {
        return None;
    }
    let idx = if shift && per > 1 && reply.keysyms[1] != 0 {
        1
    } else {
        0
    };
    let ks = reply.keysyms[idx];
    if ks == 0 {
        None
    } else {
        Some(ks)
    }
}

fn keysym_to_char(ks: u32) -> Option<char> {
    if (0x0020..=0x007E).contains(&ks) || (0x00A0..=0x00FF).contains(&ks) {
        char::from_u32(ks)
    } else if (0x0100_0000..=0x0110_FFFF).contains(&ks) {
        char::from_u32(ks & 0x00FF_FFFF)
    } else {
        None
    }
}

fn present_surface_chunked(
    conn: &RustConnection,
    win: Window,
    gc: u32,
    depth: u8,
    surface: &SkiaSurface,
    bgra_buf: &mut Vec<u8>,
) {
    surface.write_premultiplied_bgra(bgra_buf);
    let w = surface.width;
    let h = surface.height;
    let stride = (w as usize) * 4;
    if stride == 0 || h == 0 || bgra_buf.len() < stride * h as usize {
        return;
    }
    let max_req = conn.maximum_request_bytes().max(65536);
    let rows_per_chunk = ((max_req.saturating_sub(128)) / stride).max(1) as u32;
    let mut y = 0u32;
    while y < h {
        let chunk_h = rows_per_chunk.min(h - y);
        let start = (y as usize) * stride;
        let end = start + (chunk_h as usize) * stride;
        let _ = conn.put_image(
            ImageFormat::Z_PIXMAP,
            win,
            gc,
            w as u16,
            chunk_h as u16,
            0,
            y as i16,
            0,
            depth,
            &bgra_buf[start..end],
        );
        y += chunk_h;
    }
    let _ = conn.flush();
}

fn apply_geometry(conn: &RustConnection, win: Window, rect: ScreenRect) {
    let w = rect.width().max(240) as u32;
    let h = rect.height().max(240) as u32;
    let aux = ConfigureWindowAux::new()
        .x(rect.left)
        .y(rect.top)
        .width(w)
        .height(h);
    let _ = conn.configure_window(win, &aux);
    let _ = conn.flush();
}

pub fn run_x11_host(
    settings_mgr: SettingsManager,
    db: Arc<DatabaseService>,
    start_silent: bool,
    ipc_rx: Option<std::sync::mpsc::Receiver<IpcCommand>>,
) -> Result<(), String> {
    let (conn_raw, screen_num) =
        x11rb::connect(None).map_err(|e| format!("X11 connect failed: {e}"))?;
    let conn = Arc::new(conn_raw);
    let screen = &conn.setup().roots[screen_num];
    let root = screen.root;
    let (depth, visual_id, _has_argb) = pick_argb_visual(&conn, screen_num);
    let dpi_scale = detect_x11_dpi_scale(&conn, root);

    let mut driver = LinuxAppDriver::new(settings_mgr, db, ipc_rx, dpi_scale, LinuxClipboardMode::X11)?;
    let monitors = query_monitors(&conn, screen_num);
    let mut cur_rect = driver.compute_target_rect(&monitors, query_pointer_pos(&conn, root));
    let mut win_w = cur_rect.width().max(240) as u32;
    let mut win_h = cur_rect.height().max(240) as u32;

    let cmap = conn
        .generate_id()
        .map_err(|e| format!("X11 generate colormap id: {e}"))?;
    conn.create_colormap(ColormapAlloc::NONE, cmap, root, visual_id)
        .map_err(|e| format!("X11 create_colormap: {e}"))?;

    let win = conn
        .generate_id()
        .map_err(|e| format!("X11 generate window id: {e}"))?;
    let win_aux = CreateWindowAux::new()
        .colormap(cmap)
        .background_pixel(0)
        .border_pixel(0)
        .event_mask(
            EventMask::EXPOSURE
                | EventMask::STRUCTURE_NOTIFY
                | EventMask::KEY_PRESS
                | EventMask::BUTTON_PRESS
                | EventMask::BUTTON_RELEASE
                | EventMask::POINTER_MOTION
                | EventMask::FOCUS_CHANGE,
        );
    conn.create_window(
        depth,
        win,
        root,
        cur_rect.left as i16,
        cur_rect.top as i16,
        win_w as u16,
        win_h as u16,
        0,
        WindowClass::INPUT_OUTPUT,
        visual_id,
        &win_aux,
    )
    .map_err(|e| format!("X11 create_window: {e}"))?;

    let gc = conn
        .generate_id()
        .map_err(|e| format!("X11 generate gc id: {e}"))?;
    conn.create_gc(gc, win, &Default::default())
        .map_err(|e| format!("X11 create_gc: {e}"))?;

    apply_frameless_hints(&conn, win);
    let wm_protocols = intern_atom(&conn, "WM_PROTOCOLS");
    let wm_delete = intern_atom(&conn, "WM_DELETE_WINDOW");
    if let (Some(wp), Some(wd)) = (wm_protocols, wm_delete) {
        let _ = conn.change_property32(PropMode::REPLACE, win, wp, AtomEnum::ATOM, &[wd]);
    }

    let wants_taskbar = || {
        driver.state.settings_mgr.settings.is_centered_mode()
            && driver.state.settings_mgr.settings.centered_show_in_taskbar
    };
    apply_wm_state_hints(&conn, root, win, wants_taskbar(), false);
    apply_x11_backdrop_blur(&conn, win, &driver.state.settings_mgr.settings.backdrop_material);
    register_x11_drop_target(&conn, win);
    let mut drop_target = X11DropTargetState::default();

    // Ensure non-blocking key events on our window
    let _ = conn.change_window_attributes(
        win,
        &ChangeWindowAttributesAux::new().do_not_propogate_mask(EventMask::NO_EVENT),
    );

    let mut hk_mgr = X11HotkeyManager::new(Arc::clone(&conn), root);
    let (mut hk_table, init_super_v_conflict) = rebind_global_hotkeys(&mut hk_mgr, &driver);
    if init_super_v_conflict {
        let lang = driver.state.lang().to_string();
        driver
            .state
            .set_toast(copybox_core::i18n::tr(&lang, "TakeoverSuperVConflictToast"));
    }
    let mut subwins = crate::linux_host::x11_subwindows::X11SubWindowManager::new(
        &conn, root, depth, visual_id, cmap, dpi_scale,
    );

    let mut surface = SkiaSurface::new(win_w, win_h)?;
    let mut bgra_buf = Vec::new();
    let mut mapped = false;
    let mut last_present = Instant::now() - Duration::from_secs(1);
    let mut edge_poll_at = Instant::now();
    let mut edge_dwell_since: Option<Instant> = None;
    let mut edge_armed = true;
    let mut cached_monitors = monitors;
    let mut last_mon_refresh = Instant::now();

    let show_now = |conn: &RustConnection,
                    driver: &mut LinuxAppDriver,
                    surface: &mut SkiaSurface,
                    bgra_buf: &mut Vec<u8>,
                    cur_rect: &mut ScreenRect,
                    win_w: &mut u32,
                    win_h: &mut u32,
                    mapped: &mut bool| {
        let mons = query_monitors(conn, screen_num);
        let ptr = query_pointer_pos(conn, root);
        *cur_rect = driver.compute_target_rect(&mons, ptr);
        *win_w = cur_rect.width().max(240) as u32;
        *win_h = cur_rect.height().max(240) as u32;
        driver.last_window_pos = (cur_rect.left, cur_rect.top);
        let was_mapped = *mapped;
        let animate_slide = !was_mapped
            && driver.state.settings_mgr.settings.enable_window_animations
            && driver.state.settings_mgr.settings.is_sidebar_mode();
        let st = driver.state.settings_mgr.settings.is_centered_mode()
            && driver.state.settings_mgr.settings.centered_show_in_taskbar;
        if animate_slide {
            let edge = driver
                .state
                .settings_mgr
                .settings
                .dock_edge
                .trim()
                .to_ascii_lowercase();
            let (sx, sy) = if edge == "left" {
                (cur_rect.left - *win_w as i32, cur_rect.top)
            } else if edge == "top" {
                (cur_rect.left, cur_rect.top - *win_h as i32)
            } else {
                (cur_rect.right, cur_rect.top)
            };
            let _ = conn.configure_window(
                win,
                &ConfigureWindowAux::new()
                    .x(sx)
                    .y(sy)
                    .width(*win_w)
                    .height(*win_h),
            );
            apply_wm_state_hints(conn, root, win, st, false);
            let _ = conn.map_window(win);
            *mapped = true;
            driver.on_shown();
            driver.render_surface(surface, *win_w, *win_h);
            present_surface_chunked(conn, win, gc, depth, surface, bgra_buf);
            for step in 1..=8 {
                let p = ease_out_cubic(step as f32 / 8.0);
                let cx = sx as f32 + (cur_rect.left - sx) as f32 * p;
                let cy = sy as f32 + (cur_rect.top - sy) as f32 * p;
                let _ = conn.configure_window(
                    win,
                    &ConfigureWindowAux::new().x(cx.round() as i32).y(cy.round() as i32),
                );
                let _ = conn.flush();
                std::thread::sleep(Duration::from_millis(14));
            }
            apply_geometry(conn, win, *cur_rect);
        } else {
            apply_geometry(conn, win, *cur_rect);
            if !*mapped {
                apply_wm_state_hints(conn, root, win, st, false);
                let _ = conn.map_window(win);
                *mapped = true;
            }
            driver.on_shown();
            driver.render_surface(surface, *win_w, *win_h);
            present_surface_chunked(conn, win, gc, depth, surface, bgra_buf);
        }
        apply_wm_state_hints(conn, root, win, st, true);
        let _ = conn.set_input_focus(
            x11rb::protocol::xproto::InputFocus::POINTER_ROOT,
            win,
            x11rb::CURRENT_TIME,
        );
        let _ = conn.flush();
    };

    let hide_now = |conn: &RustConnection, driver: &mut LinuxAppDriver, mapped: &mut bool| {
        if *mapped {
            let _ = conn.unmap_window(win);
            let _ = conn.flush();
            *mapped = false;
        }
        driver.on_hidden();
    };

    if !start_silent {
        show_now(
            &conn,
            &mut driver,
            &mut surface,
            &mut bgra_buf,
            &mut cur_rect,
            &mut win_w,
            &mut win_h,
            &mut mapped,
        );
    }

    let apply_directive = |dir: HostDirective,
                           conn: &RustConnection,
                           driver: &mut LinuxAppDriver,
                           hk_mgr: &mut X11HotkeyManager,
                           hk_table: &mut Vec<(i32, HotkeyAction)>,
                           surface: &mut SkiaSurface,
                           bgra_buf: &mut Vec<u8>,
                           cur_rect: &mut ScreenRect,
                           win_w: &mut u32,
                           win_h: &mut u32,
                           mapped: &mut bool| {
        if dir.rebind_hotkeys {
            let (table, conflict) = rebind_global_hotkeys(hk_mgr, driver);
            *hk_table = table;
            if conflict {
                let lang = driver.state.lang().to_string();
                driver
                    .state
                    .set_toast(copybox_core::i18n::tr(&lang, "TakeoverSuperVConflictToast"));
                driver.dirty = true;
            }
        }
        if dir.reconfigure_backdrop {
            apply_x11_backdrop_blur(conn, win, &driver.state.settings_mgr.settings.backdrop_material);
            driver.dirty = true;
        }
        if let Some(payload) = dir.start_external_drag {
            if *mapped {
                let _ = copybox_linux::xdnd_x11::run_x11_external_drag(
                    conn,
                    screen_num,
                    win,
                    &payload,
                );
                driver.dirty = true;
            }
        }
        if dir.reconfigure_geometry {
            let mons = query_monitors(conn, screen_num);
            *cur_rect = driver.compute_target_rect(&mons, query_pointer_pos(conn, root));
            *win_w = cur_rect.width().max(240) as u32;
            *win_h = cur_rect.height().max(240) as u32;
            apply_geometry(conn, win, *cur_rect);
            driver.dirty = true;
        }
        if dir.reconfigure_taskbar {
            let st = driver.state.settings_mgr.settings.is_centered_mode()
                && driver.state.settings_mgr.settings.centered_show_in_taskbar;
            apply_wm_state_hints(conn, root, win, st, *mapped);
        }
        if dir.start_move_drag && *mapped {
            initiate_window_move_drag(conn, root, win);
        }
        if let Some(edge) = dir.start_resize_drag {
            if *mapped {
                initiate_window_resize_drag(conn, root, win, edge);
            }
        }
        if dir.show && !*mapped {
            show_now(
                conn, driver, surface, bgra_buf, cur_rect, win_w, win_h, mapped,
            );
        } else if dir.hide && *mapped {
            hide_now(conn, driver, mapped);
        }
    };

    while !driver.should_quit {
        let bg_dir = driver.poll_background_events();
        apply_directive(
            bg_dir,
            &conn,
            &mut driver,
            &mut hk_mgr,
            &mut hk_table,
            &mut surface,
            &mut bgra_buf,
            &mut cur_rect,
            &mut win_w,
            &mut win_h,
            &mut mapped,
        );
        if driver.should_quit {
            break;
        }

        let mut pending_dir = HostDirective::default();
        loop {
            match conn.poll_for_event() {
                Ok(Some(ev)) => {
                    if subwins.handle_event(&conn, &ev, driver.clipboard.as_deref()) {
                        continue;
                    }
                    match ev {
                    Event::Expose(_) => {
                        driver.dirty = true;
                    }
                    Event::ConfigureNotify(cfg) if cfg.window == win => {
                        let nw = (cfg.width as u32).max(240);
                        let nh = (cfg.height as u32).max(240);
                        if let Ok(tc) = conn.translate_coordinates(win, root, 0, 0) {
                            if let Ok(tr) = tc.reply() {
                                driver.last_window_pos = (tr.dst_x as i32, tr.dst_y as i32);
                            }
                        }
                        if nw != win_w || nh != win_h {
                            win_w = nw;
                            win_h = nh;
                            driver.on_window_resized_px(nw, nh);
                            driver.dirty = true;
                        }
                    }
                    Event::MotionNotify(m) => {
                        let sc = driver.effective_scale();
                        let d = driver.on_mouse_move(m.event_x as f32 / sc, m.event_y as f32 / sc);
                        pending_dir.merge(d);
                    }
                    Event::ButtonPress(b) => {
                        let sc = driver.effective_scale();
                        let dx = b.event_x as f32 / sc;
                        let dy = b.event_y as f32 / sc;
                        match b.detail {
                            1 | 3 => {
                                let d = driver.on_mouse_down(dx, dy, b.detail);
                                pending_dir.merge(d);
                            }
                            4 => driver.on_mouse_wheel(1.2),
                            5 => driver.on_mouse_wheel(-1.2),
                            _ => {}
                        }
                    }
                    Event::ButtonRelease(b) => {
                        let sc = driver.effective_scale();
                        let dx = b.event_x as f32 / sc;
                        let dy = b.event_y as f32 / sc;
                        if b.detail == 1 || b.detail == 3 {
                            let d = driver.on_mouse_up(dx, dy, b.detail);
                            pending_dir.merge(d);
                        }
                    }
                    Event::KeyPress(k) => {
                        if let Some(id) = hk_mgr.match_key_press(k.detail, k.state.into()) {
                            if let Some((_, act)) = hk_table.iter().find(|(hid, _)| *hid == id) {
                                let fg = get_foreground_window_info(&conn, root);
                                let d = driver.trigger_global_hotkey(*act, fg.handle);
                                pending_dir.merge(d);
                                continue;
                            }
                        }
                        let (ctrl, alt, shift, win_mod) = x11_state_to_mods(k.state.into());
                        if let Some(ks) = lookup_keysym(&conn, k.detail, shift) {
                            let vk = keysym_to_vk(ks).unwrap_or(0);
                            let ch = keysym_to_char(ks);
                            let d = driver.on_key_down(vk, ctrl, alt, shift, win_mod, ch);
                            pending_dir.merge(d);
                        }
                    }
                    Event::FocusOut(_) if mapped => {
                        if driver.state.settings_mgr.settings.hide_on_deactivate
                            && !driver.state.is_pinned
                        {
                            pending_dir.hide = true;
                        }
                    }
                    Event::SelectionNotify(sn) => {
                        if let Some(payload) =
                            drop_target.handle_selection_notify(&conn, win, &sn)
                        {
                            driver.ingest_external_drop(payload);
                        }
                    }
                    Event::ClientMessage(cm) => {
                        if drop_target.handle_client_message(&conn, win, &cm) {
                            continue;
                        }
                        if let Some(wd) = wm_delete {
                            if cm.data.as_data32()[0] == wd {
                                if driver
                                    .state
                                    .settings_mgr
                                    .settings
                                    .close_action
                                    .eq_ignore_ascii_case("Exit")
                                {
                                    driver.should_quit = true;
                                } else {
                                    pending_dir.hide = true;
                                }
                            }
                        }
                    }
                    _ => {}
                }
                }
                Ok(None) => break,
                Err(_) => {
                    driver.should_quit = true;
                    break;
                }
            }
        }

        apply_directive(
            pending_dir,
            &conn,
            &mut driver,
            &mut hk_mgr,
            &mut hk_table,
            &mut surface,
            &mut bgra_buf,
            &mut cur_rect,
            &mut win_w,
            &mut win_h,
            &mut mapped,
        );

        if mapped && driver.dirty && last_present.elapsed() >= Duration::from_millis(8) {
            driver.render_surface(&mut surface, win_w, win_h);
            present_surface_chunked(&conn, win, gc, depth, &surface, &mut bgra_buf);
            last_present = Instant::now();
        }

        let sub_cmds = driver.take_subwindow_commands();
        if !sub_cmds.is_empty() {
            let mons = query_monitors(&conn, screen_num);
            subwins.set_dpi_scale(driver.effective_scale());
            subwins.execute(
                &conn,
                sub_cmds,
                &driver.gfx,
                &mut driver.thumbs,
                cur_rect,
                &mons,
            );
        }
        subwins.tick(&conn, &driver.gfx, &mut driver.thumbs);

        // X11 edge-dwell auto-reveal when Sidebar is hidden
        if !mapped
            && driver.state.settings_mgr.settings.is_sidebar_mode()
            && driver.state.settings_mgr.settings.sidebar_edge_delay_ms > 0
            && !driver.state.settings_mgr.settings.is_manual_dnd_mode
            && edge_poll_at.elapsed() >= Duration::from_millis(45)
        {
            edge_poll_at = Instant::now();
            if last_mon_refresh.elapsed() >= Duration::from_secs(2) {
                cached_monitors = query_monitors(&conn, screen_num);
                last_mon_refresh = Instant::now();
            }
            let mon_tuples: Vec<(i32, i32, i32, i32)> = cached_monitors
                .iter()
                .map(|m| {
                    (
                        m.monitor_rect.left,
                        m.monitor_rect.top,
                        m.monitor_rect.right,
                        m.monitor_rect.bottom,
                    )
                })
                .collect();
            let primary_only = driver
                .state
                .settings_mgr
                .settings
                .monitor_strategy
                .eq_ignore_ascii_case("PrimaryOnly");
            let dock_edge = driver.state.settings_mgr.settings.dock_edge.clone();
            if let Some(ptr) = query_pointer_pos(&conn, root) {
                let hit = eval_edge_dwell_hit(ptr.x, ptr.y, &mon_tuples, &dock_edge, primary_only);
                if hit {
                    if edge_armed {
                        let since = *edge_dwell_since.get_or_insert_with(Instant::now);
                        let req_ms = driver
                            .state
                            .settings_mgr
                            .settings
                            .sidebar_edge_delay_ms
                            .clamp(50, 2000) as u64;
                        if since.elapsed() >= Duration::from_millis(req_ms) {
                            let block_fs = driver
                                .state
                                .settings_mgr
                                .settings
                                .enable_fullscreen_dnd
                                && is_foreground_window_fullscreen(&conn, root);
                            if !block_fs {
                                show_now(
                                    &conn,
                                    &mut driver,
                                    &mut surface,
                                    &mut bgra_buf,
                                    &mut cur_rect,
                                    &mut win_w,
                                    &mut win_h,
                                    &mut mapped,
                                );
                            }
                            edge_armed = false;
                            edge_dwell_since = None;
                        }
                    }
                } else {
                    edge_dwell_since = None;
                    edge_armed = true;
                }
            }
        } else if mapped {
            edge_dwell_since = None;
            edge_armed = false;
        }

        std::thread::sleep(Duration::from_millis(if mapped { 8 } else { 30 }));
    }

    subwins.destroy_all(&conn);

    hk_mgr.unregister_all();
    let _ = conn.free_gc(gc);
    let _ = conn.destroy_window(win);
    let _ = conn.free_colormap(cmap);
    let _ = conn.flush();
    Ok(())
}
