//! Pure-Rust X11 subwindow host managing independent Pin-to-Screen floating windows,
//! hover preview popup (`override_redirect`), and bottom sequential queue HUD overlay.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use copybox_core::theme::get_spec_with_system;
use copybox_linux::x11_window_info::intern_atom;
use copybox_platform::traits::ClipboardBackend;
use copybox_platform::types::{MonitorBounds, ScreenRect};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::xproto::{
    AtomEnum, ClientMessageEvent, Colormap, ConfigureWindowAux, ConnectionExt, CreateWindowAux,
    EventMask, ImageFormat, PropMode, Visualid, Window, WindowClass, CLIENT_MESSAGE_EVENT,
};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use crate::gfx::{GfxContext, SkiaSurface, ThumbCache};
use crate::linux_host::subwindows::{
    compute_hover_preview_rect, compute_hud_rect, render_hover_preview, render_pin_window,
    render_queue_hud, PinCardSpec, PinWindowState, QueueHudSpec, SubWindowCommand,
};

const NET_WM_STATE_ADD: u32 = 1;
const NET_WM_MOVERESIZE_MOVE: u32 = 8;

struct X11PinWindow {
    win: Window,
    gc: u32,
    width: u32,
    height: u32,
    surface: SkiaSurface,
    bgra: Vec<u8>,
    state: PinWindowState,
    dirty: bool,
    last_click: Option<Instant>,
}

struct X11FloatingSurface {
    win: Window,
    gc: u32,
    width: u32,
    height: u32,
    surface: SkiaSurface,
    bgra: Vec<u8>,
    mapped: bool,
}

pub struct X11SubWindowManager {
    screen_root: Window,
    depth: u8,
    visual_id: Visualid,
    cmap: Colormap,
    dpi_scale: f32,
    system_is_light: bool,
    pins: HashMap<Window, X11PinWindow>,
    preview: Option<X11FloatingSurface>,
    hud: Option<X11FloatingSurface>,
    hud_hide_at: Option<Instant>,
    wm_delete: Option<u32>,
    next_pin_offset: i32,
}

fn present_chunked(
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

fn apply_pin_wm_hints(conn: &RustConnection, root: Window, win: Window) {
    if let Some(motif) = intern_atom(conn, "_MOTIF_WM_HINTS") {
        let hints: [u32; 5] = [2, 0, 0, 0, 0];
        let _ = conn.change_property32(PropMode::REPLACE, win, motif, motif, &hints);
    }
    let _ = conn.change_property8(
        PropMode::REPLACE,
        win,
        AtomEnum::WM_NAME,
        AtomEnum::STRING,
        b"CopyBox Pin",
    );
    let _ = conn.change_property8(
        PropMode::REPLACE,
        win,
        AtomEnum::WM_CLASS,
        AtomEnum::STRING,
        b"copybox-pin\0CopyBox\0",
    );
    if let Some(win_type) = intern_atom(conn, "_NET_WM_WINDOW_TYPE") {
        if let Some(util) = intern_atom(conn, "_NET_WM_WINDOW_TYPE_UTILITY") {
            let _ = conn.change_property32(PropMode::REPLACE, win, win_type, AtomEnum::ATOM, &[util]);
        }
    }
    if let Some(net_wm_state) = intern_atom(conn, "_NET_WM_STATE") {
        let mut atoms = Vec::with_capacity(3);
        for name in [
            "_NET_WM_STATE_ABOVE",
            "_NET_WM_STATE_SKIP_TASKBAR",
            "_NET_WM_STATE_SKIP_PAGER",
        ] {
            if let Some(a) = intern_atom(conn, name) {
                atoms.push(a);
            }
        }
        if !atoms.is_empty() {
            let _ = conn.change_property32(
                PropMode::REPLACE,
                win,
                net_wm_state,
                AtomEnum::ATOM,
                &atoms,
            );
            for a in atoms {
                let ev = ClientMessageEvent {
                    response_type: CLIENT_MESSAGE_EVENT,
                    format: 32,
                    sequence: 0,
                    window: win,
                    type_: net_wm_state,
                    data: [NET_WM_STATE_ADD, a, 0, 1, 0].into(),
                };
                let _ = conn.send_event(
                    false,
                    root,
                    EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
                    ev,
                );
            }
        }
    }
}

impl X11SubWindowManager {
    pub fn new(
        conn: &RustConnection,
        root: Window,
        depth: u8,
        visual_id: Visualid,
        cmap: Colormap,
        dpi_scale: f32,
    ) -> Self {
        Self {
            screen_root: root,
            depth,
            visual_id,
            cmap,
            dpi_scale: dpi_scale.clamp(0.75, 4.0),
            system_is_light: false,
            pins: HashMap::new(),
            preview: None,
            hud: None,
            hud_hide_at: None,
            wm_delete: intern_atom(conn, "WM_DELETE_WINDOW"),
            next_pin_offset: 0,
        }
    }

    pub fn set_dpi_scale(&mut self, scale: f32) {
        let next = scale.clamp(0.75, 4.0);
        if (self.dpi_scale - next).abs() > 0.005 {
            self.dpi_scale = next;
            for pin in self.pins.values_mut() {
                pin.dirty = true;
            }
        }
    }

    pub fn set_system_is_light(&mut self, is_light: bool) {
        self.system_is_light = is_light;
    }

    pub fn owns_window(&self, win: Window) -> bool {
        if self.pins.contains_key(&win) {
            return true;
        }
        if self.preview.as_ref().is_some_and(|ov| ov.win == win) {
            return true;
        }
        if self.hud.as_ref().is_some_and(|ov| ov.win == win) {
            return true;
        }
        false
    }

    fn ensure_floating_surface<'a>(
        slot: &'a mut Option<X11FloatingSurface>,
        conn: &RustConnection,
        root: Window,
        depth: u8,
        visual_id: Visualid,
        cmap: Colormap,
        w: u32,
        h: u32,
    ) -> Option<&'a mut X11FloatingSurface> {
        if slot.is_none() {
            let win = conn.generate_id().ok()?;
            let aux = CreateWindowAux::new()
                .colormap(cmap)
                .background_pixel(0)
                .border_pixel(0)
                .override_redirect(1)
                .event_mask(EventMask::EXPOSURE);
            conn.create_window(
                depth,
                win,
                root,
                -4000,
                -4000,
                w as u16,
                h as u16,
                0,
                WindowClass::INPUT_OUTPUT,
                visual_id,
                &aux,
            )
            .ok()?;
            let Ok(gc) = conn.generate_id() else {
                let _ = conn.destroy_window(win);
                return None;
            };
            if conn.create_gc(gc, win, &Default::default()).is_err() {
                let _ = conn.destroy_window(win);
                return None;
            }
            let Ok(surface) = SkiaSurface::new(w, h) else {
                let _ = conn.free_gc(gc);
                let _ = conn.destroy_window(win);
                return None;
            };
            *slot = Some(X11FloatingSurface {
                win,
                gc,
                width: w,
                height: h,
                surface,
                bgra: Vec::new(),
                mapped: false,
            });
        }
        slot.as_mut()
    }

    pub fn execute(
        &mut self,
        conn: &RustConnection,
        cmds: Vec<SubWindowCommand>,
        gfx: &GfxContext,
        thumbs: &mut ThumbCache,
        main_rect: ScreenRect,
        monitors: &[MonitorBounds],
    ) {
        let mon_work = monitors
            .iter()
            .find(|m| m.monitor_rect.contains(main_rect.left + 8, main_rect.top + 8))
            .or_else(|| monitors.first())
            .map(|m| m.work_rect)
            .unwrap_or(ScreenRect {
                left: 0,
                top: 0,
                right: 1280,
                bottom: 760,
            });

        for cmd in cmds {
            match cmd {
                SubWindowCommand::PinCard(card) => {
                    self.spawn_pin_window(conn, card, mon_work, gfx, thumbs);
                }
                SubWindowCommand::ShowHoverPreview {
                    item,
                    storage_dir,
                    card_rect_px,
                    theme_mode,
                    lang,
                    auto_mask,
                    revealed,
                } => {
                    let dip_w = if item.is_image() { 380.0 } else { 360.0 };
                    let dip_h = if item.is_image() {
                        280.0
                    } else if item.is_file() {
                        160.0
                    } else {
                        let lines = item.content.lines().count().clamp(3, 14);
                        (76.0 + lines as f32 * 18.0).clamp(130.0, 320.0)
                    };
                    let pw = (dip_w * self.dpi_scale).round() as u32;
                    let ph = (dip_h * self.dpi_scale).round() as u32;
                    let rect =
                        compute_hover_preview_rect(main_rect, card_rect_px, pw as i32, ph as i32, mon_work);
                    let spec = get_spec_with_system(&theme_mode, self.system_is_light);
                    if let Some(ov) = Self::ensure_floating_surface(
                        &mut self.preview,
                        conn,
                        self.screen_root,
                        self.depth,
                        self.visual_id,
                        self.cmap,
                        pw,
                        ph,
                    ) {
                        ov.width = pw;
                        ov.height = ph;
                        let _ = conn.configure_window(
                            ov.win,
                            &ConfigureWindowAux::new()
                                .x(rect.left)
                                .y(rect.top)
                                .width(pw)
                                .height(ph),
                        );
                        render_hover_preview(
                            &mut ov.surface,
                            gfx,
                            thumbs,
                            &item,
                            &storage_dir,
                            spec,
                            &lang,
                            auto_mask,
                            revealed,
                            pw,
                            ph,
                            self.dpi_scale,
                        );
                        if !ov.mapped {
                            let _ = conn.map_window(ov.win);
                            ov.mapped = true;
                        }
                        present_chunked(conn, ov.win, ov.gc, self.depth, &ov.surface, &mut ov.bgra);
                    }
                }
                SubWindowCommand::HideHoverPreview => {
                    if let Some(ref mut ov) = self.preview {
                        if ov.mapped {
                            let _ = conn.unmap_window(ov.win);
                            let _ = conn.flush();
                            ov.mapped = false;
                        }
                    }
                }
                SubWindowCommand::ShowHud {
                    tone,
                    title,
                    subtitle,
                    theme_mode,
                    persistent,
                } => {
                    let dip_w = 370.0;
                    let dip_h = 60.0;
                    let hw = (dip_w * self.dpi_scale).round() as u32;
                    let hh = (dip_h * self.dpi_scale).round() as u32;
                    let rect = compute_hud_rect(mon_work, hw as i32, hh as i32);
                    let spec = get_spec_with_system(&theme_mode, self.system_is_light);
                    let hud_spec = QueueHudSpec {
                        tone,
                        title,
                        subtitle,
                    };
                    if let Some(ov) = Self::ensure_floating_surface(
                        &mut self.hud,
                        conn,
                        self.screen_root,
                        self.depth,
                        self.visual_id,
                        self.cmap,
                        hw,
                        hh,
                    ) {
                        ov.width = hw;
                        ov.height = hh;
                        let _ = conn.configure_window(
                            ov.win,
                            &ConfigureWindowAux::new()
                                .x(rect.left)
                                .y(rect.top)
                                .width(hw)
                                .height(hh),
                        );
                        render_queue_hud(
                            &mut ov.surface,
                            gfx,
                            thumbs,
                            &hud_spec,
                            spec,
                            hw,
                            hh,
                            self.dpi_scale,
                        );
                        if !ov.mapped {
                            let _ = conn.map_window(ov.win);
                            ov.mapped = true;
                        }
                        present_chunked(conn, ov.win, ov.gc, self.depth, &ov.surface, &mut ov.bgra);
                        self.hud_hide_at = if persistent {
                            None
                        } else {
                            Some(Instant::now() + Duration::from_millis(2600))
                        };
                    }
                }
                SubWindowCommand::HideHud => {
                    self.hud_hide_at = None;
                    if let Some(ref mut ov) = self.hud {
                        if ov.mapped {
                            let _ = conn.unmap_window(ov.win);
                            let _ = conn.flush();
                            ov.mapped = false;
                        }
                    }
                }
            }
        }
    }

    fn spawn_pin_window(
        &mut self,
        conn: &RustConnection,
        card: PinCardSpec,
        mon_work: ScreenRect,
        gfx: &GfxContext,
        thumbs: &mut ThumbCache,
    ) {
        let (dw, dh) = card.initial_dip_size();
        let w = (dw * self.dpi_scale).round() as u32;
        let h = (dh * self.dpi_scale).round() as u32;
        let cascade = (self.next_pin_offset % 6) * 28;
        self.next_pin_offset += 1;
        let x = (mon_work.left + (mon_work.width() - w as i32) / 2 + cascade)
            .clamp(mon_work.left, (mon_work.right - w as i32).max(mon_work.left));
        let y = (mon_work.top + (mon_work.height() - h as i32) / 2 + cascade)
            .clamp(mon_work.top, (mon_work.bottom - h as i32).max(mon_work.top));

        let Ok(win) = conn.generate_id() else {
            return;
        };
        let aux = CreateWindowAux::new()
            .colormap(self.cmap)
            .background_pixel(0)
            .border_pixel(0)
            .event_mask(
                EventMask::EXPOSURE
                    | EventMask::POINTER_MOTION
                    | EventMask::LEAVE_WINDOW
                    | EventMask::ENTER_WINDOW
                    | EventMask::BUTTON_PRESS
                    | EventMask::KEY_PRESS
                    | EventMask::STRUCTURE_NOTIFY,
            );
        if conn
            .create_window(
                self.depth,
                win,
                self.screen_root,
                x as i16,
                y as i16,
                w as u16,
                h as u16,
                0,
                WindowClass::INPUT_OUTPUT,
                self.visual_id,
                &aux,
            )
            .is_err()
        {
            return;
        }
        let Ok(gc) = conn.generate_id() else {
            let _ = conn.destroy_window(win);
            return;
        };
        if conn.create_gc(gc, win, &Default::default()).is_err() {
            let _ = conn.destroy_window(win);
            return;
        }
        let Ok(surface) = SkiaSurface::new(w, h) else {
            let _ = conn.free_gc(gc);
            let _ = conn.destroy_window(win);
            return;
        };

        apply_pin_wm_hints(conn, self.screen_root, win);
        if let (Some(wp), Some(wd)) = (intern_atom(conn, "WM_PROTOCOLS"), self.wm_delete) {
            let _ = conn.change_property32(PropMode::REPLACE, win, wp, AtomEnum::ATOM, &[wd]);
        }
        let _ = conn.map_window(win);
        let mut pin = X11PinWindow {
            win,
            gc,
            width: w,
            height: h,
            surface,
            bgra: Vec::new(),
            state: PinWindowState::new(card),
            dirty: false,
            last_click: None,
        };
        render_pin_window(
            &mut pin.surface,
            gfx,
            thumbs,
            &mut pin.state,
            pin.width,
            pin.height,
            self.dpi_scale,
        );
        present_chunked(conn, pin.win, pin.gc, self.depth, &pin.surface, &mut pin.bgra);
        self.pins.insert(win, pin);
    }

    fn copy_pin_to_clipboard(pin: &mut X11PinWindow, clipboard: Option<&dyn ClipboardBackend>) {
        let Some(clip) = clipboard else {
            return;
        };
        let ok = if let Some(img_path) = pin.state.image_path() {
            clip.set_image_file(img_path).is_some()
        } else if let Some(txt) = pin.state.copy_payload_text() {
            clip.set_text(&txt)
        } else {
            false
        };
        if ok {
            pin.state.copied_flash_until = Some(Instant::now() + Duration::from_millis(1200));
            pin.dirty = true;
        }
    }

    pub fn handle_event(
        &mut self,
        conn: &RustConnection,
        event: &Event,
        clipboard: Option<&dyn ClipboardBackend>,
    ) -> bool {
        let target_win = match event {
            Event::Expose(e) => e.window,
            Event::MotionNotify(e) => e.event,
            Event::EnterNotify(e) => e.event,
            Event::LeaveNotify(e) => e.event,
            Event::ButtonPress(e) => e.event,
            Event::KeyPress(e) => e.event,
            Event::ConfigureNotify(e) => e.window,
            Event::ClientMessage(e) => e.window,
            _ => return false,
        };

        if let Some(ref mut ov) = self.preview {
            if ov.win == target_win {
                if matches!(event, Event::Expose(_)) {
                    present_chunked(conn, ov.win, ov.gc, self.depth, &ov.surface, &mut ov.bgra);
                }
                return true;
            }
        }
        if let Some(ref mut ov) = self.hud {
            if ov.win == target_win {
                if matches!(event, Event::Expose(_)) {
                    present_chunked(conn, ov.win, ov.gc, self.depth, &ov.surface, &mut ov.bgra);
                }
                return true;
            }
        }

        let mut remove = false;
        if let Some(pin) = self.pins.get_mut(&target_win) {
            match event {
                Event::Expose(_) => pin.dirty = true,
                Event::EnterNotify(_) => {
                    pin.state.hovered = true;
                    pin.dirty = true;
                }
                Event::LeaveNotify(_) => {
                    pin.state.hovered = false;
                    pin.dirty = true;
                }
                Event::ConfigureNotify(c) => {
                    let nw = c.width.max(120) as u32;
                    let nh = c.height.max(80) as u32;
                    if nw != pin.width || nh != pin.height {
                        pin.width = nw;
                        pin.height = nh;
                        pin.dirty = true;
                    }
                }
                Event::ButtonPress(b) => {
                    let dx = b.event_x as f32 / self.dpi_scale;
                    let dy = b.event_y as f32 / self.dpi_scale;
                    let ctrl = u16::from(b.state) & 0x0004 != 0;
                    match b.detail {
                        1 => {
                            if pin.state.close_btn_rect.contains(dx, dy) {
                                remove = true;
                            } else if pin.state.copy_btn_rect.contains(dx, dy) {
                                Self::copy_pin_to_clipboard(pin, clipboard);
                            } else if pin.state.mask_btn_rect.contains(dx, dy) {
                                pin.state.is_masked = !pin.state.is_masked;
                                pin.dirty = true;
                            } else {
                                let is_double = pin
                                    .last_click
                                    .is_some_and(|t| t.elapsed() < Duration::from_millis(360));
                                pin.last_click = Some(Instant::now());
                                if is_double {
                                    Self::copy_pin_to_clipboard(pin, clipboard);
                                } else if let Some(mover) = intern_atom(conn, "_NET_WM_MOVERESIZE")
                                {
                                    let _ = conn.ungrab_pointer(x11rb::CURRENT_TIME);
                                    let ev = ClientMessageEvent {
                                        response_type: CLIENT_MESSAGE_EVENT,
                                        format: 32,
                                        sequence: 0,
                                        window: pin.win,
                                        type_: mover,
                                        data: [
                                            b.root_x as u32,
                                            b.root_y as u32,
                                            NET_WM_MOVERESIZE_MOVE,
                                            1,
                                            1,
                                        ]
                                        .into(),
                                    };
                                    let _ = conn.send_event(
                                        false,
                                        self.screen_root,
                                        EventMask::SUBSTRUCTURE_REDIRECT
                                            | EventMask::SUBSTRUCTURE_NOTIFY,
                                        ev,
                                    );
                                    let _ = conn.flush();
                                }
                            }
                        }
                        3 => {
                            Self::copy_pin_to_clipboard(pin, clipboard);
                        }
                        4 | 5 => {
                            let sign = if b.detail == 4 { 1.0 } else { -1.0 };
                            if ctrl {
                                let (nw_dip, nh_dip) = pin.state.adjust_zoom(0.12 * sign);
                                let nw = (nw_dip * self.dpi_scale).round() as u32;
                                let nh = (nh_dip * self.dpi_scale).round() as u32;
                                pin.width = nw;
                                pin.height = nh;
                                let _ = conn.configure_window(
                                    pin.win,
                                    &ConfigureWindowAux::new().width(nw).height(nh),
                                );
                                pin.dirty = true;
                            } else {
                                pin.state.adjust_opacity(0.06 * sign);
                                pin.dirty = true;
                            }
                        }
                        _ => {}
                    }
                }
                Event::KeyPress(k) => {
                    // X11 Escape keycode is commonly 9; check keysym safely for Escape/Ctrl+C
                    if let Ok(cookie) = conn.get_keyboard_mapping(k.detail, 1) {
                        if let Ok(reply) = cookie.reply() {
                            if let Some(&ks) = reply.keysyms.first() {
                                let ctrl = u16::from(k.state) & 0x0004 != 0;
                                if ks == 0xFF1B {
                                    remove = true;
                                } else if ctrl && (ks == b'c' as u32 || ks == b'C' as u32) {
                                    Self::copy_pin_to_clipboard(pin, clipboard);
                                }
                            }
                        }
                    }
                }
                Event::ClientMessage(cm) => {
                    if let Some(wd) = self.wm_delete {
                        if cm.data.as_data32()[0] == wd {
                            remove = true;
                        }
                    }
                }
                _ => {}
            }
            if remove {
                let old = self.pins.remove(&target_win);
                if let Some(p) = old {
                    let _ = conn.free_gc(p.gc);
                    let _ = conn.destroy_window(p.win);
                    let _ = conn.flush();
                }
            }
            return true;
        }
        false
    }

    pub fn tick(&mut self, conn: &RustConnection, gfx: &GfxContext, thumbs: &mut ThumbCache) {
        if let Some(hide_at) = self.hud_hide_at {
            if Instant::now() >= hide_at {
                self.hud_hide_at = None;
                if let Some(ref mut ov) = self.hud {
                    if ov.mapped {
                        let _ = conn.unmap_window(ov.win);
                        let _ = conn.flush();
                        ov.mapped = false;
                    }
                }
            }
        }
        for pin in self.pins.values_mut() {
            if let Some(until) = pin.state.copied_flash_until {
                if Instant::now() >= until {
                    pin.state.copied_flash_until = None;
                    pin.dirty = true;
                }
            }
            if pin.dirty {
                pin.dirty = false;
                render_pin_window(
                    &mut pin.surface,
                    gfx,
                    thumbs,
                    &mut pin.state,
                    pin.width,
                    pin.height,
                    self.dpi_scale,
                );
                present_chunked(conn, pin.win, pin.gc, self.depth, &pin.surface, &mut pin.bgra);
            }
        }
    }

    pub fn destroy_all(&mut self, conn: &RustConnection) {
        for (_, p) in self.pins.drain() {
            let _ = conn.free_gc(p.gc);
            let _ = conn.destroy_window(p.win);
        }
        if let Some(ov) = self.preview.take() {
            let _ = conn.free_gc(ov.gc);
            let _ = conn.destroy_window(ov.win);
        }
        if let Some(ov) = self.hud.take() {
            let _ = conn.free_gc(ov.gc);
            let _ = conn.destroy_window(ov.win);
        }
        let _ = conn.flush();
    }
}
