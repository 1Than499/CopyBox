use std::os::fd::AsRawFd;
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
    ConfigureWindowAux, ConnectionExt, CreateWindowAux, EventMask, ImageFormat, NotifyDetail,
    NotifyMode, PropMode, VisualClass, Visualid, Window, WindowClass, CLIENT_MESSAGE_EVENT,
};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use crate::gfx::SkiaSurface;
use crate::linux_host::driver::{HostDirective, LinuxAppDriver, LinuxClipboardMode};

const NET_WM_STATE_REMOVE: u32 = 0;
const NET_WM_STATE_ADD: u32 = 1;
const NET_WM_MOVERESIZE_MOVE: u32 = 8;

struct HostAtoms {
    motif_wm_hints: Option<Atom>,
    net_wm_name: Option<Atom>,
    utf8_string: Option<Atom>,
    net_wm_state: Option<Atom>,
    net_wm_state_above: Option<Atom>,
    net_wm_state_skip_taskbar: Option<Atom>,
    net_wm_state_skip_pager: Option<Atom>,
    net_wm_window_type: Option<Atom>,
    net_wm_window_type_normal: Option<Atom>,
    net_wm_window_type_utility: Option<Atom>,
    net_wm_moveresize: Option<Atom>,
    kde_blur_behind: Option<Atom>,
    net_active_window: Option<Atom>,
    wm_protocols: Option<Atom>,
    wm_delete_window: Option<Atom>,
}

impl HostAtoms {
    fn intern_all(conn: &RustConnection) -> Self {
        Self {
            motif_wm_hints: intern_atom(conn, "_MOTIF_WM_HINTS"),
            net_wm_name: intern_atom(conn, "_NET_WM_NAME"),
            utf8_string: intern_atom(conn, "UTF8_STRING"),
            net_wm_state: intern_atom(conn, "_NET_WM_STATE"),
            net_wm_state_above: intern_atom(conn, "_NET_WM_STATE_ABOVE"),
            net_wm_state_skip_taskbar: intern_atom(conn, "_NET_WM_STATE_SKIP_TASKBAR"),
            net_wm_state_skip_pager: intern_atom(conn, "_NET_WM_STATE_SKIP_PAGER"),
            net_wm_window_type: intern_atom(conn, "_NET_WM_WINDOW_TYPE"),
            net_wm_window_type_normal: intern_atom(conn, "_NET_WM_WINDOW_TYPE_NORMAL"),
            net_wm_window_type_utility: intern_atom(conn, "_NET_WM_WINDOW_TYPE_UTILITY"),
            net_wm_moveresize: intern_atom(conn, "_NET_WM_MOVERESIZE"),
            kde_blur_behind: intern_atom(conn, "_KDE_NET_WM_BLUR_BEHIND_REGION"),
            net_active_window: intern_atom(conn, "_NET_ACTIVE_WINDOW"),
            wm_protocols: intern_atom(conn, "WM_PROTOCOLS"),
            wm_delete_window: intern_atom(conn, "WM_DELETE_WINDOW"),
        }
    }
}

struct X11KeymapCache {
    min_keycode: u8,
    keysyms_per_keycode: usize,
    keysyms: Vec<u32>,
}

impl X11KeymapCache {
    fn load(conn: &RustConnection) -> Self {
        let setup = conn.setup();
        let min_kc = setup.min_keycode;
        let max_kc = setup.max_keycode;
        let count = max_kc.saturating_sub(min_kc).saturating_add(1);
        if let Ok(cookie) = conn.get_keyboard_mapping(min_kc, count) {
            if let Ok(reply) = cookie.reply() {
                return Self {
                    min_keycode: min_kc,
                    keysyms_per_keycode: reply.keysyms_per_keycode as usize,
                    keysyms: reply.keysyms,
                };
            }
        }
        Self {
            min_keycode: min_kc,
            keysyms_per_keycode: 0,
            keysyms: Vec::new(),
        }
    }

    fn refresh(&mut self, conn: &RustConnection) {
        *self = Self::load(conn);
    }

    fn lookup(&self, keycode: u8, shift: bool) -> Option<u32> {
        let per = self.keysyms_per_keycode;
        if per == 0 || keycode < self.min_keycode {
            return None;
        }
        let base = (keycode - self.min_keycode) as usize * per;
        if base >= self.keysyms.len() {
            return None;
        }
        let col = if shift && per > 1 && base + 1 < self.keysyms.len() && self.keysyms[base + 1] != 0
        {
            1
        } else {
            0
        };
        let ks = self.keysyms[base + col];
        (ks != 0).then_some(ks)
    }
}

struct SlideAnim {
    start_x: i32,
    start_y: i32,
    target: ScreenRect,
    started_at: Instant,
    duration: Duration,
}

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

fn apply_frameless_hints(conn: &RustConnection, atoms: &HostAtoms, win: Window) {
    if let Some(motif) = atoms.motif_wm_hints {
        // flags=MWM_HINTS_DECORATIONS (2), functions=0, decorations=0, input_mode=0, status=0
        let hints: [u32; 5] = [2, 0, 0, 0, 0];
        let _ = conn.change_property32(PropMode::REPLACE, win, motif, motif, &hints);
    }
    if let (Some(net_wm_name), Some(utf8)) = (atoms.net_wm_name, atoms.utf8_string) {
        let _ = conn.change_property8(PropMode::REPLACE, win, net_wm_name, utf8, b"CopyBox");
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
    atoms: &HostAtoms,
    root: Window,
    win: Window,
    show_in_taskbar: bool,
    mapped: bool,
) {
    let Some(net_wm_state) = atoms.net_wm_state else {
        return;
    };
    let above = atoms.net_wm_state_above;
    let skip_taskbar = atoms.net_wm_state_skip_taskbar;
    let skip_pager = atoms.net_wm_state_skip_pager;
    let win_type = atoms.net_wm_window_type;
    let type_val = if show_in_taskbar {
        atoms.net_wm_window_type_normal
    } else {
        atoms.net_wm_window_type_utility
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

fn initiate_window_move_drag(
    conn: &RustConnection,
    atoms: &HostAtoms,
    root: Window,
    win: Window,
) {
    let Some(atom) = atoms.net_wm_moveresize else {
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
    atoms: &HostAtoms,
    root: Window,
    win: Window,
    edge: ResizeEdge,
) {
    let Some(atom) = atoms.net_wm_moveresize else {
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

fn apply_x11_backdrop_blur(
    conn: &RustConnection,
    atoms: &HostAtoms,
    win: Window,
    material: &str,
) {
    let Some(blur_atom) = atoms.kde_blur_behind else {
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

fn send_net_active_window(conn: &RustConnection, atoms: &HostAtoms, root: Window, win: Window) {
    if let Some(active_atom) = atoms.net_active_window {
        let ev = ClientMessageEvent {
            response_type: CLIENT_MESSAGE_EVENT,
            format: 32,
            sequence: 0,
            window: win,
            type_: active_atom,
            data: [2, x11rb::CURRENT_TIME, 0, 0, 0].into(),
        };
        let _ = conn.send_event(
            false,
            root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            ev,
        );
    }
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

pub fn run_x11_host_with_updated_from(
    settings_mgr: SettingsManager,
    db: Arc<DatabaseService>,
    start_silent: bool,
    ipc_rx: Option<std::sync::mpsc::Receiver<IpcCommand>>,
    updated_from: Option<String>,
) -> Result<(), String> {
    let (conn_raw, screen_num) =
        x11rb::connect(None).map_err(|e| format!("X11 connect failed: {e}"))?;
    let conn = Arc::new(conn_raw);
    let screen = &conn.setup().roots[screen_num];
    let root = screen.root;
    let (depth, visual_id, _has_argb) = pick_argb_visual(&conn, screen_num);
    let dpi_scale = detect_x11_dpi_scale(&conn, root);

    let atoms = HostAtoms::intern_all(&conn);
    let mut keymap = X11KeymapCache::load(&conn);
    let mut driver = LinuxAppDriver::new(settings_mgr, db, ipc_rx, dpi_scale, LinuxClipboardMode::X11)?;
    if let Some(prev) = updated_from.as_deref() {
        driver.notify_updated_from(prev);
    }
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
                | EventMask::LEAVE_WINDOW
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

    apply_frameless_hints(&conn, &atoms, win);
    let wm_delete = atoms.wm_delete_window;
    if let (Some(wp), Some(wd)) = (atoms.wm_protocols, wm_delete) {
        let _ = conn.change_property32(PropMode::REPLACE, win, wp, AtomEnum::ATOM, &[wd]);
    }

    let wants_taskbar = || {
        driver.state.settings_mgr.settings.is_centered_mode()
            && driver.state.settings_mgr.settings.centered_show_in_taskbar
    };
    apply_wm_state_hints(&conn, &atoms, root, win, wants_taskbar(), false);
    apply_x11_backdrop_blur(
        &conn,
        &atoms,
        win,
        &driver.state.settings_mgr.settings.backdrop_material,
    );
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
    let mut shown_at = Instant::now();
    let mut outside_hover_started_at: Option<Instant> = None;
    let mut pointer_entered_after_show = false;
    let mut cached_monitors = monitors;
    let mut last_mon_refresh = Instant::now();
    let mut slide_anim: Option<SlideAnim> = None;
    let mut focus_out_grace_until: Option<Instant> = None;
    let x11_fd = conn.stream().as_raw_fd();

    let show_now = |conn: &RustConnection,
                    driver: &mut LinuxAppDriver,
                    subwins: &crate::linux_host::x11_subwindows::X11SubWindowManager,
                    surface: &mut SkiaSurface,
                    bgra_buf: &mut Vec<u8>,
                    cur_rect: &mut ScreenRect,
                    win_w: &mut u32,
                    win_h: &mut u32,
                    mapped: &mut bool,
                    cached_monitors: &mut Vec<copybox_platform::types::MonitorBounds>,
                    last_mon_refresh: &mut Instant,
                    slide_anim: &mut Option<SlideAnim>,
                    focus_out_grace_until: &mut Option<Instant>,
                    shown_at: &mut Instant,
                    outside_hover_started_at: &mut Option<Instant>,
                    pointer_entered_after_show: &mut bool| {
        // Capture current foreground window BEFORE stealing focus to CopyBox.
        let fg = get_foreground_window_info(conn, root);
        let fg_win = fg.handle.raw() as Window;
        if fg.handle.is_valid() && fg_win != win && !subwins.owns_window(fg_win) {
            driver.state.target_window = fg.handle;
        }
        *cached_monitors = query_monitors(conn, screen_num);
        *last_mon_refresh = Instant::now();
        let ptr = query_pointer_pos(conn, root);
        *cur_rect = driver.compute_target_rect(cached_monitors, ptr);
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
            apply_wm_state_hints(conn, &atoms, root, win, st, false);
            let _ = conn.map_window(win);
            *mapped = true;
            driver.on_shown();
            driver.render_surface(surface, *win_w, *win_h);
            present_surface_chunked(conn, win, gc, depth, surface, bgra_buf);
            *slide_anim = Some(SlideAnim {
                start_x: sx,
                start_y: sy,
                target: *cur_rect,
                started_at: Instant::now(),
                duration: Duration::from_millis(120),
            });
        } else {
            *slide_anim = None;
            apply_geometry(conn, win, *cur_rect);
            if !*mapped {
                apply_wm_state_hints(conn, &atoms, root, win, st, false);
                let _ = conn.map_window(win);
                *mapped = true;
            }
            driver.on_shown();
            driver.render_surface(surface, *win_w, *win_h);
            present_surface_chunked(conn, win, gc, depth, surface, bgra_buf);
        }
        apply_wm_state_hints(conn, &atoms, root, win, st, true);
        send_net_active_window(conn, &atoms, root, win);
        let _ = conn.set_input_focus(
            x11rb::protocol::xproto::InputFocus::POINTER_ROOT,
            win,
            x11rb::CURRENT_TIME,
        );
        *focus_out_grace_until = Some(Instant::now() + Duration::from_millis(220));
        *shown_at = Instant::now();
        *outside_hover_started_at = None;
        *pointer_entered_after_show = false;
        let _ = conn.flush();
    };

    let hide_now = |conn: &RustConnection,
                    driver: &mut LinuxAppDriver,
                    mapped: &mut bool,
                    slide_anim: &mut Option<SlideAnim>,
                    outside_hover_started_at: &mut Option<Instant>,
                    pointer_entered_after_show: &mut bool| {
        *slide_anim = None;
        *outside_hover_started_at = None;
        *pointer_entered_after_show = false;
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
            &subwins,
            &mut surface,
            &mut bgra_buf,
            &mut cur_rect,
            &mut win_w,
            &mut win_h,
            &mut mapped,
            &mut cached_monitors,
            &mut last_mon_refresh,
            &mut slide_anim,
            &mut focus_out_grace_until,
            &mut shown_at,
            &mut outside_hover_started_at,
            &mut pointer_entered_after_show,
        );
    }

    let apply_directive = |dir: HostDirective,
                           conn: &RustConnection,
                           driver: &mut LinuxAppDriver,
                           subwins: &crate::linux_host::x11_subwindows::X11SubWindowManager,
                           hk_mgr: &mut X11HotkeyManager,
                           hk_table: &mut Vec<(i32, HotkeyAction)>,
                           surface: &mut SkiaSurface,
                           bgra_buf: &mut Vec<u8>,
                           cur_rect: &mut ScreenRect,
                           win_w: &mut u32,
                           win_h: &mut u32,
                           mapped: &mut bool,
                           cached_monitors: &mut Vec<copybox_platform::types::MonitorBounds>,
                           last_mon_refresh: &mut Instant,
                           slide_anim: &mut Option<SlideAnim>,
                           focus_out_grace_until: &mut Option<Instant>,
                           shown_at: &mut Instant,
                           outside_hover_started_at: &mut Option<Instant>,
                           pointer_entered_after_show: &mut bool| {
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
            apply_x11_backdrop_blur(
                conn,
                &atoms,
                win,
                &driver.state.settings_mgr.settings.backdrop_material,
            );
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
                *focus_out_grace_until = Some(Instant::now() + Duration::from_millis(220));
                driver.dirty = true;
            }
        }
        if dir.reconfigure_geometry {
            *slide_anim = None;
            *cached_monitors = query_monitors(conn, screen_num);
            *last_mon_refresh = Instant::now();
            *cur_rect = driver.compute_target_rect(cached_monitors, query_pointer_pos(conn, root));
            *win_w = cur_rect.width().max(240) as u32;
            *win_h = cur_rect.height().max(240) as u32;
            apply_geometry(conn, win, *cur_rect);
            driver.dirty = true;
        }
        if dir.reconfigure_taskbar {
            let st = driver.state.settings_mgr.settings.is_centered_mode()
                && driver.state.settings_mgr.settings.centered_show_in_taskbar;
            apply_wm_state_hints(conn, &atoms, root, win, st, *mapped);
        }
        if dir.start_move_drag && *mapped {
            *slide_anim = None;
            initiate_window_move_drag(conn, &atoms, root, win);
            *focus_out_grace_until = Some(Instant::now() + Duration::from_millis(220));
        }
        if let Some(edge) = dir.start_resize_drag {
            if *mapped {
                *slide_anim = None;
                initiate_window_resize_drag(conn, &atoms, root, win, edge);
                *focus_out_grace_until = Some(Instant::now() + Duration::from_millis(220));
            }
        }
        if dir.show && !*mapped {
            show_now(
                conn,
                driver,
                subwins,
                surface,
                bgra_buf,
                cur_rect,
                win_w,
                win_h,
                mapped,
                cached_monitors,
                last_mon_refresh,
                slide_anim,
                focus_out_grace_until,
                shown_at,
                outside_hover_started_at,
                pointer_entered_after_show,
            );
        } else if dir.hide && *mapped {
            hide_now(
                conn,
                driver,
                mapped,
                slide_anim,
                outside_hover_started_at,
                pointer_entered_after_show,
            );
        }
    };

    while !driver.should_quit {
        let bg_dir = driver.poll_background_events();
        apply_directive(
            bg_dir,
            &conn,
            &mut driver,
            &subwins,
            &mut hk_mgr,
            &mut hk_table,
            &mut surface,
            &mut bgra_buf,
            &mut cur_rect,
            &mut win_w,
            &mut win_h,
            &mut mapped,
            &mut cached_monitors,
            &mut last_mon_refresh,
            &mut slide_anim,
            &mut focus_out_grace_until,
            &mut shown_at,
            &mut outside_hover_started_at,
            &mut pointer_entered_after_show,
        );
        if driver.should_quit {
            break;
        }

        let mut pending_dir = HostDirective::default();
        let mut pending_motion: Option<(f32, f32)> = None;
        let mut pending_cfg: Option<(u32, u32)> = None;
        let flush_pending_motion = |pm: &mut Option<(f32, f32)>,
                                    driver: &mut LinuxAppDriver,
                                    pending_dir: &mut HostDirective| {
            if let Some((mx, my)) = pm.take() {
                let d = driver.on_mouse_move(mx, my);
                pending_dir.merge(d);
            }
        };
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
                        Event::MappingNotify(_) => {
                            keymap.refresh(&conn);
                            hk_mgr.handle_mapping_notify();
                        }
                        Event::ConfigureNotify(cfg) if cfg.window == win => {
                            pending_cfg =
                                Some(((cfg.width as u32).max(240), (cfg.height as u32).max(240)));
                        }
                        Event::MotionNotify(m) => {
                            let sc = driver.effective_scale();
                            pending_motion = Some((m.event_x as f32 / sc, m.event_y as f32 / sc));
                        }
                        Event::LeaveNotify(ln)
                            if ln.event == win && ln.mode == NotifyMode::NORMAL =>
                        {
                            flush_pending_motion(&mut pending_motion, &mut driver, &mut pending_dir);
                            let d = driver.on_pointer_leave();
                            pending_dir.merge(d);
                        }
                        Event::ButtonPress(b) => {
                            flush_pending_motion(&mut pending_motion, &mut driver, &mut pending_dir);
                            let sc = driver.effective_scale();
                            let dx = b.event_x as f32 / sc;
                            let dy = b.event_y as f32 / sc;
                            match b.detail {
                                1 | 3 => {
                                    let d = driver.on_mouse_down(dx, dy, b.detail);
                                    pending_dir.merge(d);
                                }
                                2 => {
                                    let d = driver.on_middle_click(dx, dy);
                                    pending_dir.merge(d);
                                }
                                4 => driver.on_mouse_wheel(1.2),
                                5 => driver.on_mouse_wheel(-1.2),
                                _ => {}
                            }
                        }
                        Event::ButtonRelease(b) => {
                            flush_pending_motion(&mut pending_motion, &mut driver, &mut pending_dir);
                            let sc = driver.effective_scale();
                            let dx = b.event_x as f32 / sc;
                            let dy = b.event_y as f32 / sc;
                            if b.detail == 1 || b.detail == 3 {
                                let d = driver.on_mouse_up(dx, dy, b.detail);
                                pending_dir.merge(d);
                            }
                        }
                        Event::KeyPress(k) => {
                            flush_pending_motion(&mut pending_motion, &mut driver, &mut pending_dir);
                            if let Some(id) = hk_mgr.match_key_press(k.detail, k.state.into()) {
                                if let Some((_, act)) = hk_table.iter().find(|(hid, _)| *hid == id)
                                {
                                    let fg = get_foreground_window_info(&conn, root);
                                    let d = driver.trigger_global_hotkey(*act, fg.handle);
                                    pending_dir.merge(d);
                                    continue;
                                }
                            }
                            let (ctrl, alt, shift, win_mod) = x11_state_to_mods(k.state.into());
                            if let Some(ks) = keymap.lookup(k.detail, shift) {
                                let vk = keysym_to_vk(ks).unwrap_or(0);
                                let ch = keysym_to_char(ks);
                                let d = driver.on_key_down(vk, ctrl, alt, shift, win_mod, ch);
                                pending_dir.merge(d);
                            }
                        }
                        Event::FocusOut(f)
                            if mapped
                                && f.event == win
                                && f.mode == NotifyMode::NORMAL
                                && !matches!(
                                    f.detail,
                                    NotifyDetail::INFERIOR | NotifyDetail::POINTER
                                ) =>
                        {
                            let in_grace =
                                focus_out_grace_until.is_some_and(|t| Instant::now() < t);
                            if !in_grace
                                && driver.state.settings_mgr.settings.hide_on_deactivate
                                && !driver.state.is_pinned
                            {
                                let keep_open = conn
                                    .get_input_focus()
                                    .ok()
                                    .and_then(|c| c.reply().ok())
                                    .is_some_and(|r| {
                                        r.focus == win || subwins.owns_window(r.focus)
                                    });
                                if !keep_open {
                                    driver.stop_middle_autoscroll();
                                    pending_dir.hide = true;
                                }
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
        flush_pending_motion(&mut pending_motion, &mut driver, &mut pending_dir);
        if let Some((nw, nh)) = pending_cfg {
            if slide_anim.is_none() {
                if let Ok(tc) = conn.translate_coordinates(win, root, 0, 0) {
                    if let Ok(tr) = tc.reply() {
                        let nx = tr.dst_x as i32;
                        let ny = tr.dst_y as i32;
                        driver.last_window_pos = (nx, ny);
                        cur_rect.left = nx;
                        cur_rect.top = ny;
                        cur_rect.right = nx + nw as i32;
                        cur_rect.bottom = ny + nh as i32;
                        if driver.state.picking_cursor_custom_pos {
                            driver.state.picking_cursor_pos_live = (nx, ny);
                            driver.dirty = true;
                        }
                    }
                }
            }
            if nw != win_w || nh != win_h {
                win_w = nw;
                win_h = nh;
                driver.on_window_resized_px(nw, nh);
                driver.dirty = true;
            }
        }

        apply_directive(
            pending_dir,
            &conn,
            &mut driver,
            &subwins,
            &mut hk_mgr,
            &mut hk_table,
            &mut surface,
            &mut bgra_buf,
            &mut cur_rect,
            &mut win_w,
            &mut win_h,
            &mut mapped,
            &mut cached_monitors,
            &mut last_mon_refresh,
            &mut slide_anim,
            &mut focus_out_grace_until,
            &mut shown_at,
            &mut outside_hover_started_at,
            &mut pointer_entered_after_show,
        );

        // Non-blocking slide-in animation tick
        if let Some(ref anim) = slide_anim {
            let t = (anim.started_at.elapsed().as_secs_f32() / anim.duration.as_secs_f32())
                .clamp(0.0, 1.0);
            if t >= 1.0 {
                let target = anim.target;
                slide_anim = None;
                apply_geometry(&conn, win, target);
            } else {
                let p = ease_out_cubic(t);
                let cx = anim.start_x as f32 + (anim.target.left - anim.start_x) as f32 * p;
                let cy = anim.start_y as f32 + (anim.target.top - anim.start_y) as f32 * p;
                let _ = conn.configure_window(
                    win,
                    &ConfigureWindowAux::new()
                        .x(cx.round() as i32)
                        .y(cy.round() as i32),
                );
                let _ = conn.flush();
            }
        }

        if mapped && driver.dirty && last_present.elapsed() >= Duration::from_millis(8) {
            driver.render_surface(&mut surface, win_w, win_h);
            present_surface_chunked(&conn, win, gc, depth, &surface, &mut bgra_buf);
            last_present = Instant::now();
        }

        let sub_cmds = driver.take_subwindow_commands();
        let need_edge_poll = !mapped
            && driver.state.settings_mgr.settings.is_sidebar_mode()
            && driver.state.settings_mgr.settings.sidebar_edge_delay_ms > 0
            && !driver.state.settings_mgr.settings.is_manual_dnd_mode;
        if (mapped || need_edge_poll || !sub_cmds.is_empty())
            && last_mon_refresh.elapsed() >= Duration::from_secs(2)
        {
            cached_monitors = query_monitors(&conn, screen_num);
            last_mon_refresh = Instant::now();
        }

        if !sub_cmds.is_empty() {
            subwins.set_dpi_scale(driver.effective_scale());
            subwins.set_system_is_light(driver.state.system_is_light_theme);
            subwins.execute(
                &conn,
                sub_cmds,
                &driver.gfx,
                &mut driver.thumbs,
                cur_rect,
                &cached_monitors,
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
                                    &subwins,
                                    &mut surface,
                                    &mut bgra_buf,
                                    &mut cur_rect,
                                    &mut win_w,
                                    &mut win_h,
                                    &mut mapped,
                                    &mut cached_monitors,
                                    &mut last_mon_refresh,
                                    &mut slide_anim,
                                    &mut focus_out_grace_until,
                                    &mut shown_at,
                                    &mut outside_hover_started_at,
                                    &mut pointer_entered_after_show,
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
            if slide_anim.is_none()
                && driver.can_auto_retract_sidebar()
                && shown_at.elapsed() >= Duration::from_millis(260)
            {
                if edge_poll_at.elapsed() >= Duration::from_millis(45) {
                    edge_poll_at = Instant::now();
                    if let Some(ptr) = query_pointer_pos(&conn, root) {
                        let inside = ptr.x >= cur_rect.left
                            && ptr.x <= cur_rect.right
                            && ptr.y >= cur_rect.top
                            && ptr.y <= cur_rect.bottom;
                        if inside {
                            pointer_entered_after_show = true;
                            outside_hover_started_at = None;
                        } else if pointer_entered_after_show {
                            let dock_edge = driver.state.settings_mgr.settings.dock_edge.as_str();
                            let moved_outside = if dock_edge.eq_ignore_ascii_case("Top") {
                                let in_top_x =
                                    ptr.x >= cur_rect.left - 16 && ptr.x <= cur_rect.right + 16;
                                let on_top_edge = in_top_x && ptr.y <= cur_rect.top + 8;
                                let y_out = ptr.y > cur_rect.bottom + 28
                                    || (!on_top_edge && ptr.y < cur_rect.top - 28);
                                let x_out = !on_top_edge
                                    && (ptr.x < cur_rect.left - 28
                                        || ptr.x > cur_rect.right + 28);
                                x_out || y_out
                            } else {
                                let dock_left = dock_edge.eq_ignore_ascii_case("Left");
                                let on_edge = if dock_left {
                                    ptr.x <= cur_rect.left + 8 && ptr.x >= cur_rect.left - 4
                                } else {
                                    ptr.x >= cur_rect.right - 8 && ptr.x <= cur_rect.right + 4
                                };
                                let x_out =
                                    ptr.x < cur_rect.left - 28 || ptr.x > cur_rect.right + 28;
                                let y_out = !on_edge
                                    && (ptr.y < cur_rect.top - 28
                                        || ptr.y > cur_rect.bottom + 28);
                                x_out || y_out
                            };
                            if moved_outside {
                                let since =
                                    *outside_hover_started_at.get_or_insert_with(Instant::now);
                                let hide_delay = driver
                                    .state
                                    .settings_mgr
                                    .settings
                                    .effective_sidebar_hide_delay_ms()
                                    as u64;
                                if since.elapsed() >= Duration::from_millis(hide_delay) {
                                    hide_now(
                                        &conn,
                                        &mut driver,
                                        &mut mapped,
                                        &mut slide_anim,
                                        &mut outside_hover_started_at,
                                        &mut pointer_entered_after_show,
                                    );
                                }
                            } else {
                                outside_hover_started_at = None;
                            }
                        }
                    }
                }
            } else {
                outside_hover_started_at = None;
            }
        }

        let wait_ms = if slide_anim.is_some() {
            6
        } else if mapped && (driver.dirty || driver.has_active_middle_scroll()) {
            8
        } else if mapped {
            20
        } else if driver.state.settings_mgr.settings.is_sidebar_mode()
            && driver.state.settings_mgr.settings.sidebar_edge_delay_ms > 0
        {
            35
        } else {
            50
        };
        let mut pfd = libc::pollfd {
            fd: x11_fd,
            events: libc::POLLIN,
            revents: 0,
        };
        unsafe {
            let _ = libc::poll(&mut pfd, 1, wait_ms);
        }
        if (pfd.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL)) != 0 {
            driver.should_quit = true;
        }
    }

    subwins.destroy_all(&conn);

    hk_mgr.unregister_all();
    let _ = conn.free_gc(gc);
    let _ = conn.destroy_window(win);
    let _ = conn.free_colormap(cmap);
    let _ = conn.flush();
    Ok(())
}
