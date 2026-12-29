use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use copybox_core::card_meta::{classify_text_item_type, try_format_json};
use copybox_core::database::DatabaseService;
use copybox_core::hotkeys::{format_tray_tooltip, match_in_app_hotkey, set_binding, HotkeyAction};
use copybox_core::i18n::tr;
use copybox_core::lan_crypto::sha256_hex;
use copybox_core::models::{FileOutputMode, RichOutputMode};
use copybox_core::settings::SettingsManager;
use copybox_core::text_transform::{clean_url_tracking_params, merge_pdf_broken_lines};
use copybox_core::updater::{UpdateCheckError, UpdateCheckOutcome};
use copybox_linux::clipboard_wayland::{WaylandClipboardBackend, WaylandClipboardService};
use copybox_linux::clipboard_x11::{
    start_clipboard_watcher, X11ClipboardBackend, X11ClipboardService,
};
use copybox_linux::paste_x11::X11PasteBackend;
use copybox_linux::single_instance::IpcCommand;
use copybox_linux::sys_ctrl::{
    check_latest_release, execute_custom_action, get_formatted_memory_usage, open_url_or_path,
    reveal_in_file_manager, set_start_with_linux, trim_working_set,
};
use copybox_linux::tray::{LinuxTray, TrayEvent};
use copybox_platform::clipboard::{ClipboardCaptureResult, ClipboardGuard};
use copybox_platform::traits::{ClipboardBackend, PasteBackend, TrayBackend};
use copybox_platform::types::{MonitorBounds, NativeWindowHandle, ScreenPoint, ScreenRect};

use crate::centered_view::render_centered;
use crate::controller::try_dispatch_pure_action;
use crate::gfx::{GfxContext, SkiaSurface, ThumbCache};
use crate::minimal_view::render_minimal;
use crate::sidebar_view::render_sidebar;
use crate::state::{
    ActiveOverlay, AppState, FocusedField, PendingDeleteConfirm, SidebarView, UiAction,
};

/// Imperative window-manager follow-ups emitted by `LinuxAppDriver` to `x11_host` / `wayland_host`.
#[derive(Debug, Default, Clone, Copy)]
pub struct HostDirective {
    pub show: bool,
    pub hide: bool,
    pub reconfigure_geometry: bool,
    pub reconfigure_taskbar: bool,
    pub rebind_hotkeys: bool,
    pub start_move_drag: bool,
    pub quit: bool,
}

impl HostDirective {
    pub fn merge(&mut self, other: HostDirective) {
        self.show |= other.show;
        self.hide |= other.hide;
        self.reconfigure_geometry |= other.reconfigure_geometry;
        self.reconfigure_taskbar |= other.reconfigure_taskbar;
        self.rebind_hotkeys |= other.rebind_hotkeys;
        self.start_move_drag |= other.start_move_drag;
        self.quit |= other.quit;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinuxClipboardMode {
    X11,
    Wayland,
}

pub struct LinuxAppDriver {
    pub state: AppState,
    pub gfx: GfxContext,
    pub thumbs: ThumbCache,
    pub clipboard_svc: Option<Arc<X11ClipboardService>>,
    pub wl_clipboard_svc: Option<Arc<WaylandClipboardService>>,
    pub clipboard: Option<Box<dyn ClipboardBackend>>,
    pub paste: X11PasteBackend,
    pub tray: Option<LinuxTray>,
    pub tray_rx: Option<mpsc::Receiver<TrayEvent>>,
    pub ipc_rx: Option<mpsc::Receiver<IpcCommand>>,
    pub clip_changed: Arc<AtomicBool>,
    pub clip_watch_stop: Arc<AtomicBool>,
    pub update_rx: Option<mpsc::Receiver<Result<UpdateCheckOutcome, UpdateCheckError>>>,
    pub hover_dip: Option<(f32, f32)>,
    pub visible: bool,
    pub should_quit: bool,
    pub dirty: bool,
    pub monitor_dpi_scale: f32,
    pub last_dip_size: (f32, f32),
    last_mem_refresh: Instant,
    last_click_card: Option<(i64, Instant)>,
}

impl LinuxAppDriver {
    pub fn new(
        settings_mgr: SettingsManager,
        db: Arc<DatabaseService>,
        ipc_rx: Option<mpsc::Receiver<IpcCommand>>,
        dpi_scale: f32,
        clip_mode: LinuxClipboardMode,
    ) -> Result<Self, String> {
        let guard = Arc::new(ClipboardGuard::new());
        let mut state = AppState::new(settings_mgr, db, Arc::clone(&guard));
        state.memory_text = get_formatted_memory_usage();

        let mut gfx = GfxContext::new().map_err(|e| format!("GfxContext init failed: {e}"))?;
        let mode = state.settings_mgr.settings.effective_scale_mode();
        gfx.apply_scale_mode(state.settings_mgr.settings.font_size_percent, mode);

        let clip_changed = Arc::new(AtomicBool::new(false));
        let clip_watch_stop = Arc::new(AtomicBool::new(false));

        let (clipboard_svc, wl_clipboard_svc, clipboard): (
            Option<Arc<X11ClipboardService>>,
            Option<Arc<WaylandClipboardService>>,
            Option<Box<dyn ClipboardBackend>>,
        ) = match clip_mode {
            LinuxClipboardMode::X11 => {
                let svc = Arc::new(X11ClipboardService::start());
                let backend: Box<dyn ClipboardBackend> =
                    Box::new(X11ClipboardBackend::new(Arc::clone(&svc), Arc::clone(&guard)));
                let changed_flag = Arc::clone(&clip_changed);
                let _ = start_clipboard_watcher(Arc::clone(&clip_watch_stop), move || {
                    changed_flag.store(true, Ordering::SeqCst);
                });
                (Some(svc), None, Some(backend))
            }
            LinuxClipboardMode::Wayland => {
                let changed_flag = Arc::clone(&clip_changed);
                let svc = Arc::new(WaylandClipboardService::start(move || {
                    changed_flag.store(true, Ordering::SeqCst);
                }));
                if svc.is_available() {
                    let backend: Box<dyn ClipboardBackend> = Box::new(
                        WaylandClipboardBackend::new(Arc::clone(&svc), Arc::clone(&guard)),
                    );
                    (None, Some(svc), Some(backend))
                } else {
                    (None, None, None)
                }
            }
        };

        let tooltip = format_tray_tooltip(
            state.lang(),
            &state.settings_mgr.settings,
            state.external_batch_active,
            state.external_batch_items.len(),
            state.clip_guard.is_paused.load(Ordering::Relaxed),
        );
        let (tray, tray_rx) = if state.settings_mgr.settings.effective_tray_icon_mode() != "Never" {
            let (t, rx) = LinuxTray::spawn(&tooltip);
            (Some(t), Some(rx))
        } else {
            (None, None)
        };

        Ok(Self {
            state,
            gfx,
            thumbs: ThumbCache::new(),
            clipboard_svc,
            wl_clipboard_svc,
            clipboard,
            paste: X11PasteBackend::new(),
            tray,
            tray_rx,
            ipc_rx,
            clip_changed,
            clip_watch_stop,
            update_rx: None,
            hover_dip: None,
            visible: false,
            should_quit: false,
            dirty: true,
            monitor_dpi_scale: dpi_scale.clamp(1.0, 3.0),
            last_dip_size: (360.0, 680.0),
            last_mem_refresh: Instant::now(),
            last_click_card: None,
        })
    }

    pub fn effective_scale(&self) -> f32 {
        let zoom = self.state.settings_mgr.settings.effective_ui_zoom();
        (self.monitor_dpi_scale * zoom).clamp(0.75, 4.0)
    }

    fn save_settings(&self) {
        let _ = self.state.settings_mgr.save();
    }

    fn sync_font_scales(&mut self) {
        let mode = self.state.settings_mgr.settings.effective_scale_mode();
        self.gfx
            .apply_scale_mode(self.state.settings_mgr.settings.font_size_percent, mode);
    }

    fn refresh_tray_tooltip(&self) {
        if let Some(ref tray) = self.tray {
            let paused = self.state.clip_guard.is_paused.load(Ordering::Relaxed);
            tray.set_paused(paused);
            let tooltip = format_tray_tooltip(
                self.state.lang(),
                &self.state.settings_mgr.settings,
                self.state.external_batch_active,
                self.state.external_batch_items.len(),
                paused,
            );
            tray.update_tooltip(&tooltip);
        }
    }

    pub fn compute_target_rect(
        &self,
        monitors: &[MonitorBounds],
        pointer: Option<ScreenPoint>,
    ) -> ScreenRect {
        let s = &self.state.settings_mgr.settings;
        let default_mon = MonitorBounds {
            monitor_rect: ScreenRect {
                left: 0,
                top: 0,
                right: 1280,
                bottom: 800,
            },
            work_rect: ScreenRect {
                left: 0,
                top: 0,
                right: 1280,
                bottom: 760,
            },
            dpi_scale: self.monitor_dpi_scale,
        };
        let mon = if let Some(pt) = pointer {
            monitors
                .iter()
                .find(|m| m.monitor_rect.contains(pt.x, pt.y))
                .copied()
                .unwrap_or_else(|| monitors.first().copied().unwrap_or(default_mon))
        } else {
            monitors.first().copied().unwrap_or(default_mon)
        };
        let wr = mon.work_rect;
        let dpr = self.monitor_dpi_scale;

        let clamp_pos = |x: i32, y: i32, w: i32, h: i32| -> ScreenRect {
            let cw = w.min(wr.width().max(260)).max(240);
            let ch = h.min(wr.height().max(260)).max(240);
            let cx = x.clamp(wr.left, (wr.right - cw).max(wr.left));
            let cy = y.clamp(wr.top, (wr.bottom - ch).max(wr.top));
            ScreenRect {
                left: cx,
                top: cy,
                right: cx + cw,
                bottom: cy + ch,
            }
        };

        if s.is_centered_mode() {
            let w = (s.centered_width_dip.clamp(560, 1400) as f32 * dpr).round() as i32;
            let h = (s.centered_height_dip.clamp(400, 1000) as f32 * dpr).round() as i32;
            let x = wr.left + (wr.width() - w) / 2;
            let y = wr.top + (wr.height() - h) / 2;
            return clamp_pos(x, y, w, h);
        }

        if s.is_cursor_mode() {
            let (dip_w, dip_h) = if s.cursor_uses_wide() {
                (
                    s.cursor_wide_width_dip.clamp(420, 1400),
                    s.cursor_wide_height_dip.clamp(340, 1000),
                )
            } else {
                (
                    s.cursor_compact_width_dip.clamp(280, 620),
                    s.cursor_compact_height_dip.clamp(340, 960),
                )
            };
            let w = (dip_w as f32 * dpr).round() as i32;
            let h = (dip_h as f32 * dpr).round() as i32;
            let (px, py) = if let Some((cx, cy)) = s.cursor_custom_pos() {
                if s.is_cursor_custom_anchor() {
                    (cx, cy)
                } else {
                    let pt = pointer.unwrap_or(ScreenPoint {
                        x: wr.left + wr.width() / 2,
                        y: wr.top + wr.height() / 2,
                    });
                    (pt.x, pt.y)
                }
            } else {
                let pt = pointer.unwrap_or(ScreenPoint {
                    x: wr.left + wr.width() / 2,
                    y: wr.top + wr.height() / 2,
                });
                (pt.x, pt.y)
            };
            let x = if px + w + 12 > wr.right {
                px - w - 8
            } else {
                px + 8
            };
            let y = if py + h + 12 > wr.bottom {
                py - h - 8
            } else {
                py + 8
            };
            return clamp_pos(x, y, w, h);
        }

        // Sidebar / Top-dock mode
        if s.is_sidebar_top_dock() {
            let w = ((wr.width() as f32) * 0.72).round() as i32;
            let h = (320.0 * dpr).round() as i32;
            let x = wr.left + (wr.width() - w) / 2;
            return clamp_pos(x, wr.top, w, h);
        }

        let dip_w = s.sidebar_width_dip.clamp(280, 560) as f32;
        let w = (dip_w * dpr).round() as i32;
        let pct = (s.sidebar_height_percent.clamp(45, 100) as f32) / 100.0;
        let h = (wr.height() as f32 * pct).round() as i32;
        let align = s.sidebar_vertical_align.to_ascii_lowercase();
        let y = if align == "top" {
            wr.top
        } else if align == "bottom" {
            wr.bottom - h
        } else {
            wr.top + (wr.height() - h) / 2
        };
        let x = if s.dock_edge.eq_ignore_ascii_case("Left") {
            wr.left
        } else {
            wr.right - w
        };
        clamp_pos(x, y, w, h)
    }

    pub fn render_surface(&mut self, surface: &mut SkiaSurface, px_w: u32, px_h: u32) {
        let _ = surface.ensure_size(px_w, px_h);
        let eff_scale = self.effective_scale();
        let dip_w = (px_w as f32 / eff_scale).max(200.0);
        let dip_h = (py_safe(px_h) / eff_scale).max(200.0);
        self.last_dip_size = (dip_w, dip_h);

        let hover = self.hover_dip;
        let st = &mut self.state;
        let is_minimal = st.settings_mgr.settings.uses_minimal_layout();
        let is_wide = st.settings_mgr.settings.uses_wide_layout();

        surface.render(&self.gfx, &mut self.thumbs, eff_scale, |c| {
            if is_minimal {
                render_minimal(c, st, dip_w, dip_h, hover);
            } else if is_wide {
                render_centered(c, st, dip_w, dip_h, hover);
            } else {
                render_sidebar(c, st, dip_w, dip_h, hover);
            }
        });
        self.dirty = false;
    }

    pub fn poll_background_events(&mut self) -> HostDirective {
        let mut dir = HostDirective::default();

        // 1. Clipboard change captured by background XFixes watcher
        if self.clip_changed.swap(false, Ordering::SeqCst) {
            self.capture_clipboard_now();
        }

        // 2. System tray events (drain first to release immutable borrow on `self.tray_rx`)
        let mut tray_events = Vec::new();
        if let Some(ref rx) = self.tray_rx {
            while let Ok(ev) = rx.try_recv() {
                tray_events.push(ev);
            }
        }
        for ev in tray_events {
            match ev {
                TrayEvent::ToggleWindow => {
                    if self.visible {
                        dir.hide = true;
                    } else {
                        dir.show = true;
                    }
                }
                TrayEvent::TogglePause => {
                    let d = self.dispatch_action(UiAction::TogglePauseMonitoring);
                    dir.merge(d);
                }
                TrayEvent::OpenSettings => {
                    dir.show = true;
                    let d = self.dispatch_action(UiAction::OpenSettings);
                    dir.merge(d);
                }
                TrayEvent::Quit => {
                    self.should_quit = true;
                    dir.quit = true;
                }
            }
        }

        // 3. Single-instance IPC commands (`CopyBox --toggle`, `--show`, `--hide`, `--quit`)
        if let Some(ref rx) = self.ipc_rx {
            while let Ok(cmd) = rx.try_recv() {
                match cmd {
                    IpcCommand::Toggle => {
                        if self.visible {
                            dir.hide = true;
                        } else {
                            dir.show = true;
                        }
                    }
                    IpcCommand::Show => dir.show = true,
                    IpcCommand::Hide => dir.hide = true,
                    IpcCommand::Quit => {
                        self.should_quit = true;
                        dir.quit = true;
                    }
                }
            }
        }

        // 4. Async GitHub update checker response
        let mut update_done = false;
        if let Some(ref rx) = self.update_rx {
            if let Ok(res) = rx.try_recv() {
                update_done = true;
                self.state.update_checking = false;
                let lang = self.state.lang().to_string();
                match res {
                    Ok(UpdateCheckOutcome::UpdateAvailable(info)) => {
                        self.state.available_update = Some(info);
                        self.state.update_banner_dismissed = false;
                        self.state.set_toast(tr(&lang, "ToastUpdateAvailable"));
                    }
                    Ok(UpdateCheckOutcome::UpToDate { .. }) => {
                        self.state.available_update = None;
                        self.state.set_toast(tr(&lang, "ToastUpdateUpToDate"));
                    }
                    Err(_) => {
                        self.state.set_toast(tr(&lang, "ToastUpdateCheckFailed"));
                    }
                }
                self.dirty = true;
            }
        }
        if update_done {
            self.update_rx = None;
        }

        // 5. Periodic RSS telemetry refresh (every 4s)
        if self.last_mem_refresh.elapsed() >= Duration::from_secs(4) {
            self.last_mem_refresh = Instant::now();
            let mem = get_formatted_memory_usage();
            if mem != self.state.memory_text {
                self.state.memory_text = mem;
                if self.visible {
                    self.dirty = true;
                }
            }
        }

        dir
    }

    fn capture_clipboard_now(&mut self) {
        let Some(ref backend) = self.clipboard else {
            return;
        };
        let images_dir = self.state.settings_mgr.storage_dir().join("images");
        let res = backend.capture_current(&self.state.settings_mgr.settings, &images_dir);
        match res {
            ClipboardCaptureResult::Captured(mut item) => {
                if item.item_type == "Link"
                    && self.state.settings_mgr.settings.auto_clean_url_tracking
                {
                    if let Some(cleaned) = clean_url_tracking_params(&item.content) {
                        item.content = cleaned;
                    }
                } else if item.item_type == "Text"
                    && self.state.settings_mgr.settings.auto_merge_pdf_lines
                {
                    if let Some(merged) = merge_pdf_broken_lines(&item.content) {
                        item.content = merged;
                    }
                }
                item.char_count = item.content.chars().count() as i64;
                if self.state.db.insert_item(&mut item).is_ok() {
                    self.state.reload_all();
                    self.dirty = true;
                }
            }
            ClipboardCaptureResult::SkippedTooLarge { .. } => {
                let lang = self.state.lang().to_string();
                self.state.set_toast(tr(&lang, "ToastClipTooLarge"));
                self.dirty = true;
            }
            ClipboardCaptureResult::None => {}
        }
    }

    pub fn on_shown(&mut self) {
        self.visible = true;
        if self.state.settings_mgr.settings.reset_view_on_show {
            let _ = self.state.reset_to_default_view();
        }
        self.state.reload_all();
        self.dirty = true;
    }

    pub fn on_hidden(&mut self) {
        self.visible = false;
        self.hover_dip = None;
        self.state.reclaim_light_idle_caches();
        self.thumbs.clear();
        trim_working_set();
    }

    pub fn on_mouse_move(&mut self, dip_x: f32, dip_y: f32) {
        self.hover_dip = Some((dip_x, dip_y));
        self.dirty = true;
    }

    pub fn on_mouse_down(&mut self, dip_x: f32, dip_y: f32, button: u8) -> HostDirective {
        self.hover_dip = Some((dip_x, dip_y));
        if button != 1 {
            return HostDirective::default();
        }
        let Some((_, zone)) = self.state.hit_test(dip_x, dip_y) else {
            self.state.focused = FocusedField::None;
            self.dirty = true;
            return HostDirective::default();
        };
        let action = zone.action.clone();
        self.dirty = true;
        self.dispatch_action(action)
    }

    pub fn on_mouse_wheel(&mut self, delta_lines: f32) {
        let step = delta_lines * 42.0;
        if self.state.overlay == ActiveOverlay::CenteredSettings
            || self.state.sidebar_view == SidebarView::Settings
        {
            self.state.settings_scroll_y = (self.state.settings_scroll_y - step)
                .clamp(0.0, self.state.settings_max_scroll);
        } else if self.state.overlay == ActiveOverlay::CenteredHotkeys
            || self.state.sidebar_view == SidebarView::Hotkeys
        {
            self.state.hotkeys_scroll_y = (self.state.hotkeys_scroll_y - step)
                .clamp(0.0, self.state.hotkeys_max_scroll);
        } else if self.state.sidebar_view == SidebarView::Snippets {
            self.state.snippet_scroll_y = (self.state.snippet_scroll_y - step)
                .clamp(0.0, self.state.snippet_max_scroll);
        } else {
            self.state.list_scroll_y =
                (self.state.list_scroll_y - step).clamp(0.0, self.state.list_max_scroll);
        }
        self.dirty = true;
    }

    pub fn on_key_down(
        &mut self,
        vk: u32,
        ctrl: bool,
        alt: bool,
        shift: bool,
        win: bool,
        typed_char: Option<char>,
    ) -> HostDirective {
        // 1. Live global hotkey recording mode
        if let Some(target_action) = self.state.recording_hotkey {
            if vk == 0x1B {
                self.state.recording_hotkey = None;
                self.dirty = true;
                return HostDirective::default();
            }
            if let Some(gesture) =
                copybox_core::hotkeys::format_gesture(ctrl, alt, shift, win, vk)
            {
                set_binding(&mut self.state.settings_mgr.settings, target_action, &gesture);
                self.state.recording_hotkey = None;
                self.save_settings();
                self.refresh_tray_tooltip();
                self.dirty = true;
                return HostDirective {
                    rebind_hotkeys: true,
                    ..HostDirective::default()
                };
            }
            return HostDirective::default();
        }

        // 2. Escape dismisses overlay/view or hides main window
        if vk == 0x1B {
            if self.state.overlay != ActiveOverlay::None {
                self.state.overlay = ActiveOverlay::None;
                self.dirty = true;
                return HostDirective::default();
            }
            if self.state.sidebar_view == SidebarView::Settings
                || self.state.sidebar_view == SidebarView::Hotkeys
            {
                self.state.sidebar_view = SidebarView::Clipboard;
                self.dirty = true;
                return HostDirective::default();
            }
            return HostDirective {
                hide: true,
                ..HostDirective::default()
            };
        }

        // 3. Multiline editor input
        if self.state.focused == FocusedField::EditCardBody
            && self.state.overlay == ActiveOverlay::EditCard
        {
            match vk {
                0x08 => {
                    self.state.edit_body_input.backspace();
                    self.dirty = true;
                    return HostDirective::default();
                }
                0x2E => {
                    self.state.edit_body_input.delete();
                    self.dirty = true;
                    return HostDirective::default();
                }
                0x0D => {
                    if !ctrl {
                        self.state.edit_body_input.insert_str("\n");
                        self.dirty = true;
                        return HostDirective::default();
                    }
                }
                _ => {}
            }
            if ctrl && vk == b'A' as u32 {
                self.state.edit_body_input.select_all();
                self.dirty = true;
                return HostDirective::default();
            }
            if !ctrl && !alt && !win {
                if let Some(ch) = typed_char.filter(|c| !c.is_control()) {
                    let mut buf = [0u8; 4];
                    self.state
                        .edit_body_input
                        .insert_str(ch.encode_utf8(&mut buf));
                    self.dirty = true;
                    return HostDirective::default();
                }
            }
        }

        // 4. Focused single-line text field editing
        if self.state.focused != FocusedField::None && self.state.focused != FocusedField::EditCardBody
        {
            let focused_kind = self.state.focused;
            let mut changed = false;
            if ctrl && vk == b'A' as u32 {
                if let Some(tf) = self.state.active_text_field_mut() {
                    tf.select_all();
                    self.dirty = true;
                }
                return HostDirective::default();
            }
            if ctrl && vk == b'V' as u32 {
                if let Some(txt) = self.clipboard.as_ref().and_then(|c| c.get_text()) {
                    let single = txt.replace(['\r', '\n'], " ");
                    if let Some(tf) = self.state.active_text_field_mut() {
                        tf.insert_str(&single);
                        changed = true;
                    }
                }
            } else if ctrl && vk == b'C' as u32 {
                if let Some(tf) = self.state.active_text_field_mut() {
                    if let Some(sel) = tf.selected_text() {
                        let s = sel.to_string();
                        if let Some(ref c) = self.clipboard {
                            c.set_text(&s);
                        }
                    }
                }
                return HostDirective::default();
            } else {
                match vk {
                    0x08 => {
                        if let Some(tf) = self.state.active_text_field_mut() {
                            changed = tf.backspace();
                        }
                    }
                    0x2E => {
                        if let Some(tf) = self.state.active_text_field_mut() {
                            changed = tf.delete();
                        }
                    }
                    0x25 => {
                        if let Some(tf) = self.state.active_text_field_mut() {
                            tf.move_left_ext(shift);
                            self.dirty = true;
                        }
                        return HostDirective::default();
                    }
                    0x27 => {
                        if let Some(tf) = self.state.active_text_field_mut() {
                            tf.move_right_ext(shift);
                            self.dirty = true;
                        }
                        return HostDirective::default();
                    }
                    0x24 => {
                        if let Some(tf) = self.state.active_text_field_mut() {
                            tf.move_home_ext(shift);
                            self.dirty = true;
                        }
                        return HostDirective::default();
                    }
                    0x23 => {
                        if let Some(tf) = self.state.active_text_field_mut() {
                            tf.move_end_ext(shift);
                            self.dirty = true;
                        }
                        return HostDirective::default();
                    }
                    0x0D => {
                        if focused_kind == FocusedField::Search && !self.state.cards.is_empty() {
                            let idx = self.state.selected_index.min(self.state.cards.len() - 1);
                            let id = self.state.cards[idx].id;
                            return self.paste_card(id, shift);
                        }
                    }
                    _ => {
                        if !ctrl && !alt && !win {
                            if let Some(ch) = typed_char.filter(|c| !c.is_control()) {
                                if let Some(tf) = self.state.active_text_field_mut() {
                                    changed = tf.insert_char(ch);
                                }
                            }
                        }
                    }
                }
            }
            if changed {
                self.on_text_field_changed(focused_kind);
                self.dirty = true;
                return HostDirective::default();
            }
        }

        // 5. Navigation arrows for clipboard cards
        if vk == 0x26 && !self.state.cards.is_empty() {
            self.state.selected_index = self.state.selected_index.saturating_sub(1);
            self.dirty = true;
            return HostDirective::default();
        }
        if vk == 0x28 && !self.state.cards.is_empty() {
            self.state.selected_index =
                (self.state.selected_index + 1).min(self.state.cards.len() - 1);
            self.dirty = true;
            return HostDirective::default();
        }

        // 6. Configured in-app hotkeys
        if let Some(act) =
            match_in_app_hotkey(&self.state.settings_mgr.settings, ctrl, alt, shift, win, vk)
        {
            match act {
                HotkeyAction::InAppSearch => {
                    self.state.focused = FocusedField::Search;
                    self.dirty = true;
                }
                HotkeyAction::InAppPaste => {
                    if let Some(it) = self.state.cards.get(self.state.selected_index) {
                        return self.paste_card(it.id, false);
                    }
                }
                HotkeyAction::InAppPastePlain => {
                    if let Some(it) = self.state.cards.get(self.state.selected_index) {
                        return self.paste_card(it.id, true);
                    }
                }
                HotkeyAction::InAppCopy => {
                    if let Some(it) = self.state.cards.get(self.state.selected_index) {
                        self.copy_card(it.id, false);
                    }
                }
                HotkeyAction::InAppPin => {
                    if let Some(it) = self.state.cards.get(self.state.selected_index) {
                        let _ = self.state.db.toggle_pin(it.id);
                        self.state.reload_all();
                        self.dirty = true;
                    }
                }
                HotkeyAction::InAppDelete => {
                    if let Some(it) = self.state.cards.get(self.state.selected_index) {
                        return self.request_delete_card(it.id);
                    }
                }
                HotkeyAction::InAppSelectAll => {
                    self.state.toggle_select_all_visible_cards();
                    self.dirty = true;
                }
                HotkeyAction::InAppToggleMulti => {
                    return self.dispatch_action(UiAction::ToggleMultiSelectMode);
                }
                HotkeyAction::InAppQuickTheme => {
                    return self.dispatch_action(UiAction::QuickToggleTheme);
                }
                HotkeyAction::InAppOpenSettings => {
                    return self.dispatch_action(UiAction::OpenSettings);
                }
                HotkeyAction::InAppTogglePinWindow => {
                    return self.dispatch_action(UiAction::TogglePinWindow);
                }
                _ => {}
            }
        }

        HostDirective::default()
    }

    fn on_text_field_changed(&mut self, field: FocusedField) {
        match field {
            FocusedField::Search => {
                self.state.list_scroll_y = 0.0;
                if self
                    .state
                    .settings_mgr
                    .settings
                    .link_clipboard_and_snippets_search
                {
                    let q = self.state.search_input.text.clone();
                    self.state.snippet_search_input.set_text(q);
                    self.state.refresh_snippets();
                }
                self.state.refresh_cards();
            }
            FocusedField::SnippetSearch => {
                self.state.snippet_scroll_y = 0.0;
                if self
                    .state
                    .settings_mgr
                    .settings
                    .link_clipboard_and_snippets_search
                {
                    let q = self.state.snippet_search_input.text.clone();
                    self.state.search_input.set_text(q);
                    self.state.refresh_cards();
                }
                self.state.refresh_snippets();
            }
            FocusedField::SettingsSearch => {
                self.state.settings_scroll_y = 0.0;
            }
            _ => {}
        }
    }

    pub fn trigger_global_hotkey(
        &mut self,
        action: HotkeyAction,
        fg_window: NativeWindowHandle,
    ) -> HostDirective {
        if fg_window.is_valid() {
            self.state.target_window = fg_window;
        }
        match action {
            HotkeyAction::ToggleWindow => {
                if self.visible {
                    HostDirective {
                        hide: true,
                        ..HostDirective::default()
                    }
                } else {
                    HostDirective {
                        show: true,
                        ..HostDirective::default()
                    }
                }
            }
            HotkeyAction::PastePlainLatest => {
                if let Some(first) = self.state.cards.first() {
                    self.paste_card(first.id, true)
                } else {
                    HostDirective::default()
                }
            }
            HotkeyAction::PasteNextQueue => self.dispatch_action(UiAction::PasteNextQueue),
            HotkeyAction::StepBackQueue => self.dispatch_action(UiAction::StepBackQueue),
            HotkeyAction::PasteAllQueue => self.dispatch_action(UiAction::PasteAllQueue),
            HotkeyAction::ToggleWindowMode => self.dispatch_action(UiAction::CycleWindowMode),
            HotkeyAction::TogglePause => self.dispatch_action(UiAction::TogglePauseMonitoring),
            HotkeyAction::OpenSettings => {
                let mut d = self.dispatch_action(UiAction::OpenSettings);
                d.show = true;
                d
            }
            HotkeyAction::SysClearClipboard => self.dispatch_action(UiAction::SysClearClipboard),
            _ => HostDirective::default(),
        }
    }

    fn copy_card(&mut self, id: i64, force_plain: bool) -> bool {
        let Ok(Some(item)) = self.state.db.get_item_by_id(id) else {
            return false;
        };
        let Some(ref clip) = self.clipboard else {
            return false;
        };
        let ok = match item.item_type.as_str() {
            "Image" => clip.set_image_file(&PathBuf::from(&item.content)).is_some(),
            "File" => {
                let mode = self.state.effective_file_mode(id);
                let paths: Vec<String> = item
                    .content
                    .lines()
                    .map(|l| l.trim().to_string())
                    .filter(|l| !l.is_empty())
                    .collect();
                match mode {
                    FileOutputMode::Path => clip.set_text(&item.content),
                    FileOutputMode::Both => clip.set_file_drop_and_text(&paths, &item.content),
                    _ => clip.set_file_drop(&paths),
                }
            }
            _ => {
                let mode = if force_plain {
                    RichOutputMode::Plain
                } else {
                    self.state.effective_rich_mode(id)
                };
                if mode == RichOutputMode::Rich && item.rich_format_mask != 0 {
                    if let Ok(rich) = self.state.db.get_item_rich_formats(id) {
                        clip.set_text_with_rich_formats(&item.content, &rich)
                    } else {
                        clip.set_text(&item.content)
                    }
                } else {
                    clip.set_text(&item.content)
                }
            }
        };
        if ok {
            let lang = self.state.lang().to_string();
            self.state.set_toast(tr(&lang, "ToastCopied"));
            self.dirty = true;
        }
        ok
    }

    fn paste_card(&mut self, id: i64, force_plain: bool) -> HostDirective {
        if !self.copy_card(id, force_plain) {
            return HostDirective::default();
        }
        let target = self.state.target_window;
        if self.state.capabilities.supports_auto_paste && target.is_valid() {
            let _ = self.paste.trigger_paste(target, force_plain);
        }
        if !self.state.is_pinned {
            HostDirective {
                hide: true,
                ..HostDirective::default()
            }
        } else {
            HostDirective::default()
        }
    }

    fn request_delete_card(&mut self, id: i64) -> HostDirective {
        if let Some(item) = self.state.cards.iter().find(|c| c.id == id).cloned() {
            if item.is_pinned {
                self.state.pending_delete_confirm = Some(PendingDeleteConfirm::PinnedCard {
                    id,
                    preview: item.content.chars().take(60).collect(),
                });
                self.state.overlay = ActiveOverlay::ConfirmDelete;
                self.dirty = true;
                return HostDirective::default();
            }
        }
        if let Ok(backups) = self.state.db.delete_items_with_backup(&[id]) {
            self.state.set_undo_delete(backups);
        }
        self.state.reload_all();
        self.dirty = true;
        HostDirective::default()
    }

    pub fn dispatch_action(&mut self, action: UiAction) -> HostDirective {
        let pure = try_dispatch_pure_action(&mut self.state, &action);
        if pure.handled {
            if pure.save_settings {
                self.save_settings();
            }
            self.dirty = true;
            return HostDirective::default();
        }

        let mut dir = HostDirective::default();
        match action {
            UiAction::SwitchTab(tab) => {
                self.state.sidebar_view = tab;
                if tab == SidebarView::Snippets && !self.state.snippets_loaded {
                    self.state.refresh_snippets();
                }
            }
            UiAction::OpenSettings => {
                if self.state.settings_mgr.settings.uses_wide_layout() {
                    self.state.overlay = ActiveOverlay::CenteredSettings;
                } else {
                    self.state.sidebar_view = SidebarView::Settings;
                }
                self.state.refresh_startup_diagnostics();
                self.state.refresh_storage_usage();
            }
            UiAction::CloseSettings => {
                if self.state.overlay == ActiveOverlay::CenteredSettings {
                    self.state.overlay = ActiveOverlay::None;
                } else {
                    self.state.sidebar_view = SidebarView::Clipboard;
                }
            }
            UiAction::TogglePinWindow => {
                self.state.is_pinned = !self.state.is_pinned;
            }
            UiAction::QuickToggleTheme => {
                let next = if self
                    .state
                    .settings_mgr
                    .settings
                    .theme_mode
                    .eq_ignore_ascii_case("Dark")
                {
                    "Light"
                } else {
                    "Dark"
                };
                self.state.settings_mgr.settings.theme_mode = next.to_string();
                self.save_settings();
            }
            UiAction::MinimizeWindow | UiAction::CloseWindow => {
                dir.hide = true;
            }
            UiAction::DragWindowHeader => {
                dir.start_move_drag = true;
            }
            UiAction::FocusField(f) => {
                self.state.focused = f;
            }
            UiAction::SelectCategory(cat) => {
                self.state.active_category = cat;
                self.state.list_scroll_y = 0.0;
                self.state.refresh_cards();
            }
            UiAction::SelectCard(idx) => {
                self.state.selected_index = idx;
                if let Some(item) = self.state.cards.get(idx).cloned() {
                    let is_double = self
                        .last_click_card
                        .is_some_and(|(lid, at)| lid == item.id && at.elapsed() < Duration::from_millis(380));
                    self.last_click_card = Some((item.id, Instant::now()));
                    if self.state.settings_mgr.settings.single_click_paste || is_double {
                        return self.paste_card(item.id, false);
                    }
                    self.copy_card(item.id, false);
                }
            }
            UiAction::CardCopy(id) => {
                self.copy_card(id, false);
            }
            UiAction::CardTogglePin(id) => {
                let _ = self.state.db.toggle_pin(id);
                self.state.reload_all();
            }
            UiAction::CardDelete(id) => {
                return self.request_delete_card(id);
            }
            UiAction::CardOpenUrl(id) => {
                if let Ok(Some(it)) = self.state.db.get_item_by_id(id) {
                    let _ = open_url_or_path(it.content.trim());
                }
            }
            UiAction::CardOpenFile(id) => {
                if let Ok(Some(it)) = self.state.db.get_item_by_id(id) {
                    if let Some(first) = it.content.lines().next() {
                        let _ = open_url_or_path(first.trim());
                    }
                }
            }
            UiAction::CardRevealFile(id) => {
                if let Ok(Some(it)) = self.state.db.get_item_by_id(id) {
                    if let Some(first) = it.content.lines().next() {
                        let _ = reveal_in_file_manager(first.trim());
                    }
                }
            }
            UiAction::CardCopyFilePath(id) => {
                if let Ok(Some(it)) = self.state.db.get_item_by_id(id) {
                    if let Some(ref clip) = self.clipboard {
                        clip.set_text(&it.content);
                    }
                }
            }
            UiAction::SetCardFileMode(id, mode) => {
                self.state.file_card_modes.insert(id, mode);
            }
            UiAction::SetCardRichMode(id, mode) => {
                self.state.rich_card_modes.insert(id, mode);
            }
            UiAction::CardEdit(id) => {
                if let Ok(Some(it)) = self.state.db.get_item_by_id(id) {
                    self.state.edit_card_id = Some(id);
                    self.state.edit_card_is_code = it.item_type == "Code";
                    self.state.edit_orig_content = it.content.clone();
                    self.state.edit_orig_summary = it.summary.clone();
                    self.state.edit_summary_input.set_text(it.summary);
                    self.state.edit_body_input.set_text(it.content);
                    self.state.overlay = ActiveOverlay::EditCard;
                    self.state.focused = FocusedField::EditCardBody;
                }
            }
            UiAction::EditCardSave => {
                if let Some(id) = self.state.edit_card_id.take() {
                    let body = self.state.edit_body_input.text.clone();
                    let summary = self.state.edit_summary_input.text.clone();
                    let item_type = classify_text_item_type(&body);
                    let hash = sha256_hex(body.as_bytes());
                    let _ = self.state.db.update_item_content_and_summary(
                        id, item_type, &body, &summary, &hash,
                    );
                    self.state.overlay = ActiveOverlay::None;
                    self.state.focused = FocusedField::None;
                    self.state.reload_all();
                }
            }
            UiAction::EditCardFormatJson => {
                let raw = self.state.edit_body_input.text.clone();
                if let Some(pretty) = try_format_json(&raw) {
                    self.state.edit_body_input.set_text(pretty);
                }
            }
            UiAction::OverlayCancel => {
                self.state.overlay = ActiveOverlay::None;
                self.state.focused = FocusedField::None;
                self.state.pending_delete_confirm = None;
            }
            UiAction::ConfirmDeleteProceedAll => {
                if let Some(pending) = self.state.pending_delete_confirm.take() {
                    match pending {
                        PendingDeleteConfirm::PinnedCard { id, .. } => {
                            if let Ok(backups) = self.state.db.delete_items_with_backup(&[id]) {
                                self.state.set_undo_delete(backups);
                            }
                            self.state.reload_all();
                        }
                        PendingDeleteConfirm::Snippet { id, .. } => {
                            let _ = self.state.db.delete_snippet(id);
                            self.state.refresh_snippets();
                        }
                        PendingDeleteConfirm::BatchCards { all_ids, .. } => {
                            if let Ok(backups) = self.state.db.delete_items_with_backup(&all_ids) {
                                self.state.set_undo_delete(backups);
                            }
                            self.state.clear_multi_select();
                            self.state.reload_all();
                        }
                    }
                }
                self.state.overlay = ActiveOverlay::None;
            }
            UiAction::ConfirmDeleteProceedUnpinnedOnly => {
                if let Some(PendingDeleteConfirm::BatchCards { unpinned_ids, .. }) =
                    self.state.pending_delete_confirm.take()
                {
                    if !unpinned_ids.is_empty() {
                        if let Ok(backups) = self.state.db.delete_items_with_backup(&unpinned_ids) {
                            self.state.set_undo_delete(backups);
                        }
                    }
                    self.state.clear_multi_select();
                    self.state.reload_all();
                }
                self.state.overlay = ActiveOverlay::None;
            }
            UiAction::UndoLastDelete => {
                if let Some(backups) = self.state.take_undo_delete() {
                    let _ = self.state.db.restore_deleted_backups(&backups);
                    self.state.reload_all();
                }
            }
            UiAction::MultiCopyMerged => {
                let items = self.state.selected_multi_items();
                let sep = self.state.settings_mgr.settings.multi_copy_separator.clone();
                let merged = items
                    .iter()
                    .map(|i| i.content.as_str())
                    .collect::<Vec<_>>()
                    .join(&sep);
                if let Some(ref clip) = self.clipboard {
                    clip.set_text(&merged);
                }
                self.state.clear_multi_select();
            }
            UiAction::MultiPasteMerged => {
                let items = self.state.selected_multi_items();
                let sep = self.state.settings_mgr.settings.multi_copy_separator.clone();
                let merged = items
                    .iter()
                    .map(|i| i.content.as_str())
                    .collect::<Vec<_>>()
                    .join(&sep);
                if let Some(ref clip) = self.clipboard {
                    clip.set_text(&merged);
                }
                self.state.clear_multi_select();
                if self.state.capabilities.supports_auto_paste && self.state.target_window.is_valid()
                {
                    let _ = self.paste.trigger_paste(self.state.target_window, false);
                }
                if !self.state.is_pinned {
                    dir.hide = true;
                }
            }
            UiAction::MultiDeleteSelected => {
                let ids = self.state.selected_card_ids.clone();
                if !ids.is_empty() {
                    if let Ok(backups) = self.state.db.delete_items_with_backup(&ids) {
                        self.state.set_undo_delete(backups);
                    }
                    self.state.clear_multi_select();
                    self.state.reload_all();
                }
            }
            UiAction::PasteNextQueue => {
                if let Some(next) = self.state.paste_queue.take_next() {
                    return self.paste_card(
                        next.item.id,
                        self.state.settings_mgr.settings.queue_plain_text_only,
                    );
                }
            }
            UiAction::StepBackQueue => {
                self.state.paste_queue.step_back();
            }
            UiAction::SkipNextQueue => {
                let _ = self.state.paste_queue.skip_next();
            }
            UiAction::PasteAllQueue => {
                let all = self.state.paste_queue.take_all_in_order();
                let sep = if self.state.settings_mgr.settings.queue_batch_uses_enter() {
                    "\n"
                } else {
                    "\t"
                };
                let joined = all
                    .iter()
                    .map(|i| i.content.as_str())
                    .collect::<Vec<_>>()
                    .join(sep);
                if !joined.is_empty() {
                    if let Some(ref clip) = self.clipboard {
                        clip.set_text(&joined);
                    }
                    if self.state.capabilities.supports_auto_paste
                        && self.state.target_window.is_valid()
                    {
                        let _ = self.paste.trigger_paste(self.state.target_window, false);
                    }
                    if !self.state.is_pinned {
                        dir.hide = true;
                    }
                }
            }
            UiAction::SetWindowMode(mode) => {
                self.state.settings_mgr.settings.window_mode = mode.to_string();
                self.save_settings();
                dir.reconfigure_geometry = true;
                dir.reconfigure_taskbar = true;
            }
            UiAction::CycleWindowMode => {
                let next = match self.state.settings_mgr.settings.window_mode.as_str() {
                    "Sidebar" => "Centered",
                    "Centered" => "Cursor",
                    _ => "Sidebar",
                };
                self.state.settings_mgr.settings.window_mode = next.to_string();
                self.save_settings();
                dir.reconfigure_geometry = true;
                dir.reconfigure_taskbar = true;
            }
            UiAction::ToggleCenteredShowInTaskbar => {
                let next = !self.state.settings_mgr.settings.centered_show_in_taskbar;
                self.state.settings_mgr.settings.centered_show_in_taskbar = next;
                self.save_settings();
                dir.reconfigure_taskbar = true;
            }
            UiAction::SetCursorPanelStyle(style) => {
                self.state.settings_mgr.settings.cursor_panel_style = style.to_string();
                self.save_settings();
                dir.reconfigure_geometry = true;
            }
            UiAction::ToggleCursorPanelStyle => {
                let next = if self.state.settings_mgr.settings.cursor_uses_wide() {
                    "Compact"
                } else {
                    "Wide"
                };
                self.state.settings_mgr.settings.cursor_panel_style = next.to_string();
                self.save_settings();
                dir.reconfigure_geometry = true;
            }
            UiAction::ToggleMinimalUiMode => {
                self.state.settings_mgr.settings.minimal_ui_mode =
                    !self.state.settings_mgr.settings.minimal_ui_mode;
                self.state.invalidate_minimal_layout();
                self.save_settings();
                dir.reconfigure_geometry = true;
            }
            UiAction::SetDockEdge(edge) => {
                self.state.settings_mgr.settings.dock_edge = edge.to_string();
                self.save_settings();
                dir.reconfigure_geometry = true;
            }
            UiAction::SetSidebarHeight(pct) => {
                self.state.settings_mgr.settings.sidebar_height_percent = pct.clamp(45, 100);
                self.save_settings();
                dir.reconfigure_geometry = true;
            }
            UiAction::SetSidebarVerticalAlign(align) => {
                self.state.settings_mgr.settings.sidebar_vertical_align = align.to_string();
                self.save_settings();
                dir.reconfigure_geometry = true;
            }
            UiAction::SetTheme(theme) => {
                self.state.settings_mgr.settings.theme_mode = theme.to_string();
                self.save_settings();
            }
            UiAction::SetLanguage(lang) => {
                self.state.settings_mgr.settings.language = lang.to_string();
                self.save_settings();
                self.refresh_tray_tooltip();
            }
            UiAction::SetFontSizePercent(pct) => {
                self.state.settings_mgr.settings.font_size_percent = pct.clamp(85, 140);
                self.sync_font_scales();
                self.state.invalidate_minimal_layout();
                self.save_settings();
            }
            UiAction::SetUiScaleMode(mode) => {
                self.state.settings_mgr.settings.set_scale_mode(mode);
                self.sync_font_scales();
                self.state.invalidate_minimal_layout();
                self.save_settings();
            }
            UiAction::TogglePauseMonitoring => {
                let cur = self.state.clip_guard.is_paused.load(Ordering::Relaxed);
                self.state.clip_guard.is_paused.store(!cur, Ordering::Relaxed);
                self.refresh_tray_tooltip();
            }
            UiAction::ToggleSingleClickPaste => {
                self.state.settings_mgr.settings.single_click_paste =
                    !self.state.settings_mgr.settings.single_click_paste;
                self.save_settings();
            }
            UiAction::ToggleHideOnDeactivate => {
                self.state.settings_mgr.settings.hide_on_deactivate =
                    !self.state.settings_mgr.settings.hide_on_deactivate;
                self.save_settings();
            }
            UiAction::ToggleStartWithWindows => {
                let next = !self.state.settings_mgr.settings.start_with_windows;
                if set_start_with_linux(next) {
                    self.state.settings_mgr.settings.start_with_windows = next;
                    self.save_settings();
                }
                self.state.refresh_startup_diagnostics();
            }
            UiAction::RepairStartupNow => {
                if set_start_with_linux(true) {
                    self.state.settings_mgr.settings.start_with_windows = true;
                    self.save_settings();
                }
                self.state.refresh_startup_diagnostics();
            }
            UiAction::ToggleAutoMask => {
                self.state.settings_mgr.settings.auto_mask_sensitive_data =
                    !self.state.settings_mgr.settings.auto_mask_sensitive_data;
                self.save_settings();
            }
            UiAction::ToggleIgnorePwdManagers => {
                self.state.settings_mgr.settings.ignore_password_managers =
                    !self.state.settings_mgr.settings.ignore_password_managers;
                self.save_settings();
            }
            UiAction::ToggleDeduplicate => {
                self.state.settings_mgr.settings.deduplicate_on_copy =
                    !self.state.settings_mgr.settings.deduplicate_on_copy;
                self.save_settings();
            }
            UiAction::SetMaxHistory(n) => {
                self.state.settings_mgr.settings.max_history_count = n.max(50);
                self.save_settings();
            }
            UiAction::SetTrayIconMode(mode) => {
                self.state.settings_mgr.settings.tray_icon_mode = mode.to_string();
                self.save_settings();
                if let Some(ref mut tray) = self.tray {
                    tray.set_visible(mode != "Never", "CopyBox");
                }
            }
            UiAction::SysClearClipboard => {
                if let Some(ref clip) = self.clipboard {
                    clip.clear();
                }
            }
            UiAction::RunCustomAction(idx) => {
                if let Some(act) = self.state.settings_mgr.settings.custom_actions.get(idx) {
                    let _ = execute_custom_action(act);
                }
            }
            UiAction::SnippetActivate(id) | UiAction::SnippetPaste(id) => {
                if let Some(sn) = self.state.snippets.iter().find(|s| s.id == id).cloned() {
                    if let Some(ref clip) = self.clipboard {
                        clip.set_text(&sn.content);
                    }
                    if self.state.capabilities.supports_auto_paste
                        && self.state.target_window.is_valid()
                    {
                        let _ = self.paste.trigger_paste(self.state.target_window, false);
                    }
                    if !self.state.is_pinned {
                        dir.hide = true;
                    }
                }
            }
            UiAction::SnippetCopy(id) => {
                if let Some(sn) = self.state.snippets.iter().find(|s| s.id == id).cloned() {
                    if let Some(ref clip) = self.clipboard {
                        clip.set_text(&sn.content);
                    }
                }
            }
            UiAction::SnippetDelete(id) => {
                let _ = self.state.db.delete_snippet(id);
                self.state.refresh_snippets();
            }
            UiAction::ClearHistoryConfirm => {
                let _ = self.state.db.clear_all();
                self.state.reload_all();
            }
            UiAction::VacuumDatabaseNow => {
                let _ = self.state.db.vacuum_database();
                self.state.refresh_storage_usage();
            }
            UiAction::OpenGithubReleases => {
                let _ = open_url_or_path(copybox_core::GITHUB_RELEASES_URL);
            }
            UiAction::OpenGithubRepo => {
                let _ = open_url_or_path(copybox_core::GITHUB_REPO_URL);
            }
            UiAction::OpenHotkeysView => {
                if self.state.settings_mgr.settings.uses_wide_layout() {
                    self.state.overlay = ActiveOverlay::CenteredHotkeys;
                } else {
                    self.state.sidebar_view = SidebarView::Hotkeys;
                }
            }
            UiAction::CloseHotkeysView => {
                if self.state.overlay == ActiveOverlay::CenteredHotkeys {
                    self.state.overlay = ActiveOverlay::None;
                } else {
                    self.state.sidebar_view = SidebarView::Settings;
                }
            }
            UiAction::StartRecordHotkey(hk) => {
                self.state.recording_hotkey = Some(hk);
            }
            UiAction::ClearHotkey(hk) => {
                set_binding(&mut self.state.settings_mgr.settings, hk, "");
                self.save_settings();
                dir.rebind_hotkeys = true;
            }
            UiAction::ResetAllHotkeys => {
                copybox_core::hotkeys::reset_all_bindings(&mut self.state.settings_mgr.settings);
                self.save_settings();
                dir.rebind_hotkeys = true;
            }
            UiAction::CheckForUpdatesManual => {
                if !self.state.update_checking {
                    self.state.update_checking = true;
                    let (tx, rx) = mpsc::channel();
                    self.update_rx = Some(rx);
                    let _ = std::thread::Builder::new()
                        .name("copybox-update-check".to_string())
                        .spawn(move || {
                            let _ = tx.send(check_latest_release());
                        });
                }
            }
            UiAction::OpenUpdateOverlay => {
                if self.state.available_update.is_some() {
                    self.state.overlay = ActiveOverlay::UpdateAvailable;
                }
            }
            UiAction::DismissUpdateBanner => {
                self.state.update_banner_dismissed = true;
            }
            UiAction::OpenUpdateDownloadUrl => {
                if let Some(ref info) = self.state.available_update {
                    let _ = open_url_or_path(&info.html_url);
                }
            }
            UiAction::ExitApp => {
                self.should_quit = true;
                dir.quit = true;
            }
            _ => {}
        }

        self.dirty = true;
        dir
    }
}

#[inline]
fn py_safe(px_h: u32) -> f32 {
    px_h.max(1) as f32
}

impl Drop for LinuxAppDriver {
    fn drop(&mut self) {
        self.clip_watch_stop.store(true, Ordering::Relaxed);
    }
}
