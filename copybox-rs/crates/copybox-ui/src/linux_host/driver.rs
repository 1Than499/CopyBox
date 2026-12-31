use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use copybox_core::auto_rules::{evaluate_auto_rules, validate_rule_regex, AutoRuleItem};
use copybox_core::card_meta::{classify_text_item_type, format_file_size};
use copybox_core::database::DatabaseService;
use copybox_core::ditto_import::{import_ditto_db, DittoImportReport};
use copybox_core::full_data_backup::{
    export_full_data_archive, import_full_data_archive, merge_imported_full_data_settings,
    serialize_settings_json, FullDataExportReport, FullDataImportReport,
};
use copybox_core::hotkeys::{format_tray_tooltip, match_in_app_hotkey, set_binding, HotkeyAction};
use copybox_core::i18n::{tr, tr_fmt1, tr_fmt2};
use copybox_core::lan_crypto::sha256_hex;
use copybox_core::lan_sync::{
    generate_random_lan_token, validate_lan_fixed_token, LanEvent, LanSyncServer, LanTokenError,
    DEFAULT_HTTP_PORT,
};
use copybox_core::macros::{expand_macros, has_input_prompts, extract_input_prompts};
use copybox_core::text_transform::apply_text_transform;
use copybox_core::models::{
    ClipboardItem, CustomActionItem, CustomCategoryDef, DoubleTapWakeMode, FileOutputMode,
    MouseWakeMode, RichOutputMode, SnippetItem, CUSTOM_CATEGORY_PREFIX,
};
use copybox_core::profile_backup::{
    build_backup_package, is_encrypted_backup_file, read_and_decrypt_backup_package,
    write_backup_package_to_file, ProfileBackupPackage,
};
use copybox_core::qrcode::{encode_to_matrix, encode_to_matrix_checked};
use copybox_core::quick_share::{QuickShareServer, SharedFileEntry, MAX_QUICK_SHARE_FILES};
use copybox_core::sensitive::inspect_if_sensitive;
use copybox_core::settings::SettingsManager;
use copybox_core::updater::{UpdateCheckError, UpdateCheckOutcome};
use copybox_core::webdav::{parse_webdav_url, WebDavError, WebDavOpKind, WebDavSyncScope};
use copybox_linux::clipboard_wayland::{WaylandClipboardBackend, WaylandClipboardService};
use copybox_linux::clipboard_x11::{
    start_clipboard_watcher, X11ClipboardBackend, X11ClipboardService,
};
use copybox_linux::file_dialog::{pick_directory, pick_open_file, pick_save_file, FileDialogOutcome};
use copybox_linux::input_hooks::LinuxInputHookEvent;
use copybox_linux::input_hooks_linux::{
    probe_evdev_readable, start_evdev_input_hook, start_x11_input_hook, InputHookConfig,
    LinuxInputHookHandle,
};
use copybox_linux::ocr::{extract_image_text, is_tesseract_available, OcrOutcome};
use copybox_linux::optional_tools::find_executable_in_path;
use copybox_linux::paste_wayland::WaylandPasteBackend;
use copybox_linux::paste_x11::{trigger_paste_with_backspaces, X11PasteBackend};
use copybox_linux::quick_actions::{
    control_media, get_brightness, get_volume_and_mute, open_bluetooth_settings,
    open_system_settings, open_wifi_settings, query_media_info, set_brightness,
    set_master_volume, toggle_mic_mute, toggle_system_theme, toggle_volume_mute,
    trigger_screenshot,
};
use copybox_linux::single_instance::IpcCommand;
use copybox_linux::sound::{
    play_capture_cue, play_capture_cue_preview, play_copy_cue, play_paste_cue, play_pop_cue,
};
use copybox_linux::sys_ctrl::{
    check_latest_release, detect_platform_capabilities, execute_custom_action, get_best_lan_ip,
    get_formatted_memory_usage, is_system_light_theme, open_url_or_path,
    resolve_app_icon_nonblocking, reveal_in_file_manager, set_start_with_linux, trim_working_set,
};
use copybox_linux::tray::{LinuxTray, TrayEvent};
use copybox_linux::updater::{
    download_and_stage_self_update, is_portable_writable_fast, launch_updated_copybox,
    SelfUpdateError, SelfUpdateProgress,
};
use copybox_linux::util::{
    compute_border_resize_scale_pct, hit_test_window_resize_edge, ExternalDragPayload, ResizeEdge,
};
use copybox_linux::webdav::{
    execute_webdav_sync, protect_secret, unprotect_secret, WebDavConnectionConfig,
    WebDavExecOutput,
};
use copybox_platform::capabilities::DisplayServerKind;
use copybox_platform::clipboard::{ClipboardCaptureResult, ClipboardGuard};
use copybox_platform::media::{MediaAction, MediaInfo};
use copybox_platform::traits::{ClipboardBackend, PasteBackend, TrayBackend};
use copybox_platform::types::{MonitorBounds, NativeWindowHandle, ScreenPoint, ScreenRect};

use crate::linux_host::overlays::{
    build_assign_tag_menu, build_card_context_menu, build_minimal_tag_menu,
    build_minimal_tools_menu, build_snippet_context_menu, LinuxMenuAction, LinuxPopupMenu,
    MenuClick, MenuKeyOutcome, ModalEventOutcome, TemplateInputModal,
};
use crate::linux_host::subwindows::{HudTone, PinCardSpec, SubWindowCommand};
use crate::centered_view::render_centered;
use crate::controller::try_dispatch_pure_action;
use crate::gfx::{GfxContext, SkiaSurface, ThumbCache};
use crate::minimal_view::render_minimal;
use crate::sidebar_view::render_sidebar;
use crate::state::{
    ActiveOverlay, AppState, CardReorderDrag, FocusedField, PendingDeleteConfirm, ScrollbarTarget,
    SidebarView, UiAction,
};

/// Imperative window-manager follow-ups emitted by `LinuxAppDriver` to `x11_host` / `wayland_host`.
#[derive(Debug, Default, Clone)]
pub struct HostDirective {
    pub show: bool,
    pub hide: bool,
    pub reconfigure_geometry: bool,
    pub reconfigure_taskbar: bool,
    pub reconfigure_backdrop: bool,
    pub rebind_hotkeys: bool,
    pub start_move_drag: bool,
    pub start_resize_drag: Option<ResizeEdge>,
    pub start_external_drag: Option<ExternalDragPayload>,
    pub quit: bool,
}

impl HostDirective {
    pub fn merge(&mut self, other: HostDirective) {
        self.show |= other.show;
        self.hide |= other.hide;
        self.reconfigure_geometry |= other.reconfigure_geometry;
        self.reconfigure_taskbar |= other.reconfigure_taskbar;
        self.reconfigure_backdrop |= other.reconfigure_backdrop;
        self.rebind_hotkeys |= other.rebind_hotkeys;
        self.start_move_drag |= other.start_move_drag;
        if other.start_resize_drag.is_some() {
            self.start_resize_drag = other.start_resize_drag;
        }
        if other.start_external_drag.is_some() {
            self.start_external_drag = other.start_external_drag;
        }
        self.quit |= other.quit;
    }
}

struct PendingCardPress {
    item_id: i64,
    action: UiAction,
    start_dip: (f32, f32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinuxClipboardMode {
    X11,
    Wayland,
}

enum BackupJobResult {
    ExportOk {
        tags: usize,
        snips: usize,
        encrypted: bool,
    },
    ExportErr,
    ImportOk(ProfileBackupPackage),
    ImportWrongPwd,
    ImportInvalidFile,
}

enum FullDataJobResult {
    ExportOk(FullDataExportReport),
    ImportOk(FullDataImportReport),
    Err(String),
}

enum OcrJobResult {
    Single {
        item_id: i64,
        silent: bool,
        outcome: OcrOutcome,
    },
    BackfillProgress {
        done: usize,
        total: usize,
    },
    BackfillDone {
        updated: usize,
    },
}

struct QuickActionsSnapshot {
    media: MediaInfo,
    volume: i32,
    vol_muted: bool,
    brightness: Option<i32>,
}

pub struct LinuxAppDriver {
    pub state: AppState,
    pub gfx: GfxContext,
    pub thumbs: ThumbCache,
    pub clipboard_svc: Option<Arc<X11ClipboardService>>,
    pub wl_clipboard_svc: Option<Arc<WaylandClipboardService>>,
    pub clipboard: Option<Box<dyn ClipboardBackend>>,
    pub paste: X11PasteBackend,
    pub wl_paste: WaylandPasteBackend,
    pub clip_mode: LinuxClipboardMode,
    pub tray: Option<LinuxTray>,
    pub tray_rx: Option<mpsc::Receiver<TrayEvent>>,
    pub ipc_rx: Option<mpsc::Receiver<IpcCommand>>,
    pub clip_changed: Arc<AtomicBool>,
    pub clip_watch_stop: Arc<AtomicBool>,
    pub update_rx: Option<mpsc::Receiver<Result<UpdateCheckOutcome, UpdateCheckError>>>,
    webdav_rx: Option<mpsc::Receiver<(WebDavOpKind, Result<WebDavExecOutput, WebDavError>)>>,
    webdav_silent_op: bool,
    startup_webdav_due: Option<Instant>,
    font_input_dirty_at: Option<Instant>,
    self_update_rx: Option<mpsc::Receiver<Result<PathBuf, SelfUpdateError>>>,
    self_update_progress: Arc<Mutex<Option<SelfUpdateProgress>>>,
    self_update_cancel: Arc<AtomicBool>,
    active_middle_scroll: Option<(f32, f32, Instant)>,
    backup_rx: Option<mpsc::Receiver<BackupJobResult>>,
    full_data_rx: Option<mpsc::Receiver<FullDataJobResult>>,
    ditto_rx: Option<mpsc::Receiver<Result<DittoImportReport, String>>>,
    ocr_single_rx: Option<mpsc::Receiver<OcrJobResult>>,
    ocr_backfill_rx: Option<mpsc::Receiver<OcrJobResult>>,
    qa_rx: Option<mpsc::Receiver<QuickActionsSnapshot>>,
    icon_refresh_at: Option<Instant>,
    lan_queue: Arc<Mutex<Vec<LanEvent>>>,
    active_slider: Option<UiAction>,
    active_scrollbar: Option<(ScrollbarTarget, f32, f32)>,
    pending_card_press: Option<PendingCardPress>,
    resize_start_snapshot: Option<(ResizeEdge, u32, u32, i32, Instant)>,
    last_resize_save_at: Option<Instant>,
    pub last_window_pos: (i32, i32),
    last_px_size: (u32, u32),
    input_hooks: Option<LinuxInputHookHandle>,
    pending_vv_erase: u8,
    vv_erase_armed_for_next_show: bool,
    pub popup_menu: Option<LinuxPopupMenu>,
    pub template_modal: Option<TemplateInputModal>,
    pending_subwindows: Vec<SubWindowCommand>,
    hover_card_since: Option<(i64, Instant)>,
    hover_preview_shown_id: Option<i64>,
    pub hover_dip: Option<(f32, f32)>,
    last_hover_sig: Option<(Option<usize>, Option<ScrollbarTarget>)>,
    pub visible: bool,
    pub should_quit: bool,
    pub dirty: bool,
    db_dirty: bool,
    hidden_since: Option<Instant>,
    pub monitor_dpi_scale: f32,
    pub last_dip_size: (f32, f32),
    last_mem_refresh: Instant,
    last_burn_check: Instant,
    has_pending_burn_hint: bool,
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
        // Calibrate capabilities to match the actually selected backend (prevents XWayland mismatch).
        if clip_mode == LinuxClipboardMode::X11 {
            let mut caps = detect_platform_capabilities();
            caps.display_server = DisplayServerKind::X11;
            caps.supports_global_hotkeys = true;
            caps.supports_arbitrary_positioning = true;
            caps.supports_edge_dock = true;
            caps.supports_background_clipboard = true;
            caps.supports_auto_paste = true;
            caps.supports_mouse_wake_hook = true;
            caps.supports_text_expander_hook = true;
            caps.supports_system_backdrop = true;
            state.capabilities = caps;
        }

        let mut gfx = GfxContext::new().map_err(|e| format!("GfxContext init failed: {e}"))?;
        let mode = state.settings_mgr.settings.effective_scale_mode();
        gfx.apply_scale_mode(state.settings_mgr.settings.font_size_percent, mode);
        gfx.set_font_families(
            &state.settings_mgr.settings.custom_font_family,
            &state.settings_mgr.settings.fallback_font_family,
        );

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
        let (tray, tray_rx) = if state.settings_mgr.settings.effective_tray_icon_mode() != "Hide" {
            let (t, rx) = LinuxTray::spawn(&tooltip);
            (Some(t), Some(rx))
        } else {
            (None, None)
        };

        let init_hook_cfg = build_input_hook_config(&state);
        let input_hooks = match clip_mode {
            LinuxClipboardMode::X11 => start_x11_input_hook(init_hook_cfg, false),
            LinuxClipboardMode::Wayland => {
                if probe_evdev_readable() {
                    start_evdev_input_hook(init_hook_cfg, false)
                } else {
                    None
                }
            }
        };

        let has_pending_burn_hint = state.db.has_pending_burn_items();
        let startup_webdav_due = if state.settings_mgr.settings.webdav_enabled
            && state.settings_mgr.settings.webdav_auto_sync_on_startup
            && !state.settings_mgr.settings.webdav_url.trim().is_empty()
        {
            Some(Instant::now() + Duration::from_millis(2500))
        } else {
            None
        };
        Ok(Self {
            state,
            gfx,
            thumbs: ThumbCache::new(),
            clipboard_svc,
            wl_clipboard_svc,
            clipboard,
            paste: X11PasteBackend::new(),
            wl_paste: WaylandPasteBackend::new(),
            clip_mode,
            tray,
            tray_rx,
            ipc_rx,
            clip_changed,
            clip_watch_stop,
            update_rx: None,
            webdav_rx: None,
            webdav_silent_op: false,
            startup_webdav_due,
            font_input_dirty_at: None,
            self_update_rx: None,
            self_update_progress: Arc::new(Mutex::new(None)),
            self_update_cancel: Arc::new(AtomicBool::new(false)),
            active_middle_scroll: None,
            backup_rx: None,
            full_data_rx: None,
            ditto_rx: None,
            ocr_single_rx: None,
            ocr_backfill_rx: None,
            qa_rx: None,
            icon_refresh_at: None,
            lan_queue: Arc::new(Mutex::new(Vec::new())),
            active_slider: None,
            active_scrollbar: None,
            pending_card_press: None,
            resize_start_snapshot: None,
            last_resize_save_at: None,
            last_window_pos: (0, 0),
            last_px_size: (360, 680),
            input_hooks,
            pending_vv_erase: 0,
            vv_erase_armed_for_next_show: false,
            popup_menu: None,
            template_modal: None,
            pending_subwindows: Vec::new(),
            hover_card_since: None,
            hover_preview_shown_id: None,
            hover_dip: None,
            last_hover_sig: None,
            visible: false,
            should_quit: false,
            dirty: true,
            db_dirty: false,
            hidden_since: None,
            monitor_dpi_scale: dpi_scale.clamp(1.0, 3.0),
            last_dip_size: (360.0, 680.0),
            last_mem_refresh: Instant::now(),
            last_burn_check: Instant::now(),
            has_pending_burn_hint,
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
        self.gfx.set_font_families(
            &self.state.settings_mgr.settings.custom_font_family,
            &self.state.settings_mgr.settings.fallback_font_family,
        );
    }

    fn sync_font_inputs_from_settings(&mut self) {
        let cf = self.state.settings_mgr.settings.custom_font_family.clone();
        let ff = self.state.settings_mgr.settings.fallback_font_family.clone();
        self.state.custom_font_input.set_text(cf);
        self.state.fallback_font_input.set_text(ff);
    }

    fn clear_qr_share_state(&mut self) {
        self.state.qr_share_server = None;
        self.state.qr_is_lan_share = false;
        self.state.qr_is_file_share = false;
        self.state.qr_preview_label.clear();
        self.state.qr_matrix = None;
        self.state.qr_text.clear();
        self.state.qr_truncated = false;
        self.state.qr_source_card_id = None;
    }

    pub fn notify_updated_from(&mut self, prev_version: &str) {
        let lang = self.state.lang().to_string();
        self.state.set_toast(tr_fmt2(
            &lang,
            "ToastUpdateInstalledFmt",
            prev_version,
            copybox_core::APP_VERSION,
        ));
        self.dirty = true;
    }

    fn flush_pending_font_input(&mut self) {
        if self.font_input_dirty_at.take().is_none() {
            return;
        }
        let norm_cf = copybox_core::models::AppSettings::sanitize_font_family(
            &self.state.custom_font_input.text,
        );
        let norm_fb = copybox_core::models::AppSettings::sanitize_font_family(
            &self.state.fallback_font_input.text,
        );
        let changed = self.state.settings_mgr.settings.custom_font_family != norm_cf
            || self.state.settings_mgr.settings.fallback_font_family != norm_fb;
        if changed {
            self.state.settings_mgr.settings.custom_font_family = norm_cf;
            self.state.settings_mgr.settings.fallback_font_family = norm_fb;
            self.save_settings();
            self.sync_font_scales();
            self.state.invalidate_minimal_layout();
            self.dirty = true;
        }
    }

    pub fn has_active_middle_scroll(&self) -> bool {
        self.active_middle_scroll.is_some()
    }

    pub fn can_auto_retract_sidebar(&self) -> bool {
        self.visible
            && self.state.settings_mgr.settings.is_sidebar_mode()
            && self.state.settings_mgr.settings.sidebar_edge_delay_ms > 0
            && !self.state.is_pinned
            && self.state.sidebar_view != SidebarView::Settings
            && self.state.sidebar_view != SidebarView::Hotkeys
            && self.state.overlay == ActiveOverlay::None
            && self.popup_menu.is_none()
            && self.template_modal.is_none()
            && self.state.focused == FocusedField::None
            && self.active_slider.is_none()
            && self.active_scrollbar.is_none()
            && self.active_middle_scroll.is_none()
            && self.state.card_reorder.is_none()
            && self.hover_preview_shown_id.is_none()
    }

    pub fn stop_middle_autoscroll(&mut self) {
        if self.active_middle_scroll.take().is_some() {
            self.dirty = true;
        }
    }

    pub fn on_middle_click(&mut self, dip_x: f32, dip_y: f32) -> HostDirective {
        if self.active_middle_scroll.is_some() {
            self.stop_middle_autoscroll();
        } else {
            self.active_middle_scroll = Some((dip_x, dip_y, Instant::now()));
            self.hover_dip = Some((dip_x, dip_y));
            self.dirty = true;
        }
        HostDirective::default()
    }

    fn uses_wide_layout(&self) -> bool {
        self.state.settings_mgr.settings.uses_wide_layout()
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
        let mon = if s.monitor_strategy.eq_ignore_ascii_case("PrimaryOnly") {
            monitors.first().copied().unwrap_or(default_mon)
        } else if s.is_cursor_mode() && s.is_cursor_custom_anchor() {
            if let Some((cx, cy)) = s.cursor_custom_pos() {
                monitors
                    .iter()
                    .find(|m| m.monitor_rect.contains(cx, cy))
                    .copied()
                    .unwrap_or_else(|| monitors.first().copied().unwrap_or(default_mon))
            } else if let Some(pt) = pointer {
                monitors
                    .iter()
                    .find(|m| m.monitor_rect.contains(pt.x, pt.y))
                    .copied()
                    .unwrap_or_else(|| monitors.first().copied().unwrap_or(default_mon))
            } else {
                monitors.first().copied().unwrap_or(default_mon)
            }
        } else if let Some(pt) = pointer {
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
            let anchor = s.cursor_anchor.to_ascii_lowercase();
            let (x, y) = if anchor == "rightcenterofcursor" {
                (px + 14, py - h / 2)
            } else if anchor == "centeroncursor" {
                (px - w / 2, py - h / 2)
            } else if anchor == "customposition" && s.cursor_custom_pos().is_some() {
                (px, py)
            } else {
                let lx = if px + w + 12 > wr.right {
                    px - w - 8
                } else {
                    px + 8
                };
                let ly = if py + h + 12 > wr.bottom {
                    py - h - 8
                } else {
                    py + 8
                };
                (lx, ly)
            };
            return clamp_pos(x, y, w, h);
        }

        if s.is_sidebar_top_dock() {
            let w = ((wr.width() as f32) * 0.72).round() as i32;
            let h = (s.sidebar_top_height_dip.clamp(220, 640) as f32 * dpr).round() as i32;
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

    pub fn take_subwindow_commands(&mut self) -> Vec<SubWindowCommand> {
        std::mem::take(&mut self.pending_subwindows)
    }

    fn emit_hud(&mut self, tone: HudTone, title: impl Into<String>, subtitle: impl Into<String>) {
        if !self.state.settings_mgr.settings.enable_queue_hud {
            return;
        }
        let persistent = self.state.settings_mgr.settings.queue_hud_persistent;
        self.pending_subwindows.push(SubWindowCommand::ShowHud {
            tone,
            title: title.into(),
            subtitle: subtitle.into(),
            theme_mode: self.state.settings_mgr.settings.theme_mode.clone(),
            persistent,
        });
    }

    fn hide_hover_preview(&mut self) {
        self.hover_card_since = None;
        if self.hover_preview_shown_id.take().is_some() {
            self.pending_subwindows.push(SubWindowCommand::HideHoverPreview);
        }
    }

    pub fn render_surface(&mut self, surface: &mut SkiaSurface, px_w: u32, px_h: u32) {
        let _ = surface.ensure_size(px_w, px_h);
        self.last_px_size = (px_w, px_h);
        let eff_scale = self.effective_scale();
        let dip_w = (px_w as f32 / eff_scale).max(200.0);
        let dip_h = (py_safe(px_h) / eff_scale).max(200.0);
        self.last_dip_size = (dip_w, dip_h);

        let hover = self.hover_dip;
        let st = &mut self.state;
        let s = &st.settings_mgr.settings;
        st.has_right_resize_edge =
            !s.is_sidebar_mode() || (s.dock_edge.eq_ignore_ascii_case("Left") && !s.is_sidebar_top_dock());
        let is_minimal = s.uses_minimal_layout();
        let is_wide = s.uses_wide_layout();
        let popup_menu = &mut self.popup_menu;
        let template_modal = &mut self.template_modal;

        surface.render(&self.gfx, &mut self.thumbs, eff_scale, |c| {
            if is_minimal {
                render_minimal(c, st, dip_w, dip_h, hover);
            } else if is_wide {
                render_centered(c, st, dip_w, dip_h, hover);
            } else {
                render_sidebar(c, st, dip_w, dip_h, hover);
            }
            if popup_menu.is_some() || template_modal.is_some() {
                let th = crate::widgets::ThemeRuntime::from_state(st);
                let lang = st.lang().to_string();
                if let Some(ref mut menu) = popup_menu {
                    menu.render(c, &th, dip_w, dip_h, hover);
                }
                if let Some(ref mut modal) = template_modal {
                    modal.render(c, &th, &lang, dip_w, dip_h, hover);
                }
            }
        });
        self.dirty = false;
    }

    fn sync_input_hook_config(&self) {
        if let Some(ref handle) = self.input_hooks {
            handle.update_config(build_input_hook_config(&self.state));
        }
    }

    fn ensure_tray_for_mode(&mut self, mode: &str) {
        if mode != "Hide" && self.tray.is_none() {
            let tooltip = format_tray_tooltip(
                self.state.lang(),
                &self.state.settings_mgr.settings,
                self.state.external_batch_active,
                self.state.external_batch_items.len(),
                self.state.clip_guard.is_paused.load(Ordering::Relaxed),
            );
            let (t, rx) = LinuxTray::spawn(&tooltip);
            self.tray = Some(t);
            self.tray_rx = Some(rx);
        }
        if let Some(ref mut tray) = self.tray {
            let show = match mode {
                "Hide" => false,
                "HideWhenForeground" => !self.visible,
                _ => true,
            };
            tray.set_visible(show, "CopyBox");
        }
    }

    fn build_drag_payload_for_item(&self, item_id: i64) -> Option<ExternalDragPayload> {
        if self.state.selected_card_ids.len() >= 2
            && self.state.selected_card_ids.contains(&item_id)
        {
            let multi = self.state.selected_multi_items();
            if multi.len() >= 2 {
                let all_files = multi.iter().all(|it| it.item_type == "File");
                if all_files {
                    let mut paths = Vec::new();
                    for it in &multi {
                        for line in it.content.lines() {
                            let t = line.trim();
                            if !t.is_empty() && !paths.iter().any(|p: &String| p == t) {
                                paths.push(t.to_string());
                            }
                        }
                    }
                    let joined = paths.join("\n");
                    let valid: Vec<String> = paths
                        .iter()
                        .filter(|p| std::path::Path::new(p).exists())
                        .cloned()
                        .collect();
                    let mode = self.state.effective_file_mode(item_id);
                    let p = match mode {
                        FileOutputMode::Path => ExternalDragPayload {
                            text: Some(joined),
                            ..Default::default()
                        },
                        FileOutputMode::Both => ExternalDragPayload {
                            text: Some(joined),
                            uri_paths: valid,
                            image_png: None,
                        },
                        _ if !valid.is_empty() => ExternalDragPayload {
                            uri_paths: valid,
                            ..Default::default()
                        },
                        _ => ExternalDragPayload {
                            text: Some(joined),
                            ..Default::default()
                        },
                    };
                    return (!p.is_empty()).then_some(p);
                }
                let merged = multi
                    .iter()
                    .filter_map(|it| {
                        let t = it.content.trim();
                        if t.is_empty() {
                            None
                        } else {
                            Some(t)
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                if !merged.is_empty() {
                    return Some(ExternalDragPayload {
                        text: Some(merged),
                        ..Default::default()
                    });
                }
            }
        }

        let item = self.state.db.get_item_by_id(item_id).ok().flatten()?;
        if item.item_type == "Image" {
            let path_str = if !item.full_image_path.is_empty() {
                &item.full_image_path
            } else {
                &item.content
            };
            let png = std::fs::read(path_str).ok().filter(|b| !b.is_empty());
            let uris = if std::path::Path::new(path_str).exists() {
                vec![path_str.to_string()]
            } else {
                Vec::new()
            };
            let p = ExternalDragPayload {
                text: None,
                uri_paths: uris,
                image_png: png,
            };
            return (!p.is_empty()).then_some(p);
        }
        if item.item_type == "File" {
            let paths: Vec<String> = item
                .content
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect();
            let valid: Vec<String> = paths
                .iter()
                .filter(|p| std::path::Path::new(p).exists())
                .cloned()
                .collect();
            let mode = self.state.effective_file_mode(item_id);
            let p = match mode {
                FileOutputMode::Path => ExternalDragPayload {
                    text: Some(item.content),
                    ..Default::default()
                },
                FileOutputMode::Both => ExternalDragPayload {
                    text: Some(item.content),
                    uri_paths: valid,
                    image_png: None,
                },
                _ => {
                    if valid.is_empty() {
                        ExternalDragPayload {
                            text: Some(item.content),
                            ..Default::default()
                        }
                    } else {
                        ExternalDragPayload {
                            uri_paths: valid,
                            ..Default::default()
                        }
                    }
                }
            };
            return (!p.is_empty()).then_some(p);
        }
        let p = ExternalDragPayload {
            text: Some(item.content),
            ..Default::default()
        };
        (!p.is_empty()).then_some(p)
    }

    fn execute_text_expander_trigger(
        &mut self,
        snippet_id: i64,
        backspace_count: usize,
    ) -> HostDirective {
        let Ok(Some(sn)) = self.state.db.get_snippet_by_id(snippet_id) else {
            return HostDirective::default();
        };
        let _ = self.state.db.increment_snippet_use_count(snippet_id);
        let lang = self.state.lang().to_string();
        if has_input_prompts(&sn.content) {
            let prompts = extract_input_prompts(&sn.content);
            self.template_modal = Some(TemplateInputModal::new(
                sn.id,
                true,
                sn.content,
                prompts,
            ));
            self.dirty = true;
            return HostDirective {
                show: true,
                ..HostDirective::default()
            };
        }
        let expanded = self.expand_snippet_text(&sn.content);
        if let Some(ref clip) = self.clipboard {
            let _ = clip.set_text(&expanded);
        }
        match self.clip_mode {
            LinuxClipboardMode::X11 => {
                // Pass NONE so expander pastes into whichever window currently holds X11 focus.
                let _ = trigger_paste_with_backspaces(
                    NativeWindowHandle::NONE,
                    false,
                    backspace_count,
                );
                play_paste_cue(&self.state.settings_mgr.settings);
            }
            LinuxClipboardMode::Wayland => {
                if self.wl_paste.is_available() {
                    let _ = self
                        .wl_paste
                        .trigger_paste_with_backspaces(false, backspace_count);
                    play_paste_cue(&self.state.settings_mgr.settings);
                } else {
                    play_copy_cue(&self.state.settings_mgr.settings);
                    self.state.set_toast(tr(&lang, "ToastExpanderNeedWaylandPaste"));
                    self.dirty = true;
                }
            }
        }
        HostDirective::default()
    }

    /// Ingests an inbound external drop (files, PNG image, or text) into clipboard history.
    pub fn ingest_external_drop(&mut self, payload: ExternalDragPayload) {
        const MAX_DROP_IMG_BYTES: usize = 32 * 1024 * 1024;
        const MAX_DROP_IMG_PIXELS: u64 = 36_000_000;
        const MAX_DROP_TEXT_BYTES: usize = 4 * 1024 * 1024;
        const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

        if payload.is_empty() {
            return;
        }
        let storage_dir = self.state.settings_mgr.storage_dir();
        let images_dir = storage_dir.join("images");
        let lang = self.state.lang().to_string();
        let mut item = ClipboardItem::default();
        item.source_app = "DragDrop".to_string();
        item.source_process = "dragdrop".to_string();
        let mut wrote_new_img: Option<PathBuf> = None;
        let toast_msg;
        let valid_uris: Vec<String> = {
            let mut seen = std::collections::HashSet::new();
            payload
                .uri_paths
                .iter()
                .map(|p| p.trim())
                .filter(|p| !p.is_empty() && std::path::Path::new(p).exists())
                .filter(|p| seen.insert(*p))
                .map(|p| p.to_string())
                .collect()
        };
        if !valid_uris.is_empty() {
            let count = valid_uris.len();
            let joined = valid_uris.join("\n");
            item.item_type = "File".to_string();
            item.content = joined.clone();
            item.char_count = joined.chars().count() as i64;
            item.sha256 = sha256_hex(joined.as_bytes());
            item.summary = item.default_auto_summary();
            toast_msg = tr_fmt1(&lang, "ToastDroppedFiles", count.to_string());
        } else if let Some(ref png) = payload.image_png {
            if png.is_empty() || png.len() > MAX_DROP_IMG_BYTES || !png.starts_with(PNG_MAGIC) {
                return;
            }
            let dims_ok = image::ImageReader::new(std::io::Cursor::new(png))
                .with_guessed_format()
                .ok()
                .and_then(|r| r.into_dimensions().ok())
                .is_some_and(|(w, h)| {
                    w > 0 && h > 0 && (w as u64).saturating_mul(h as u64) <= MAX_DROP_IMG_PIXELS
                });
            if !dims_ok {
                return;
            }
            let _ = std::fs::create_dir_all(&images_dir);
            let hash = sha256_hex(png);
            let filename = format!("{}.png", &hash[..hash.len().min(24)]);
            let full_path = images_dir.join(&filename);
            if !full_path.exists() {
                if std::fs::write(&full_path, png).is_err() {
                    return;
                }
                wrote_new_img = Some(full_path.clone());
            }
            item.item_type = "Image".to_string();
            item.content = full_path.to_string_lossy().into_owned();
            item.full_image_path = item.content.clone();
            item.char_count = png.len() as i64;
            item.sha256 = hash;
            item.summary = item.default_auto_summary();
            toast_msg = tr_fmt1(&lang, "ToastDroppedFiles", "1");
        } else if let Some(ref txt) = payload.text {
            let trimmed = txt.trim_end_matches('\0');
            if trimmed.is_empty() || trimmed.len() > MAX_DROP_TEXT_BYTES {
                return;
            }
            item.item_type = classify_text_item_type(trimmed).to_string();
            item.content = trimmed.to_string();
            item.char_count = trimmed.chars().count() as i64;
            item.sha256 = sha256_hex(trimmed.as_bytes());
            item.summary = item.default_auto_summary();
            toast_msg = tr(&lang, "ToastDroppedText").to_string();
        } else {
            return;
        }

        let rule_out = evaluate_auto_rules(&self.state.settings_mgr.settings, &item);
        if let Some(cleaned) = rule_out.cleaned_content {
            item.content = cleaned.clone();
            if !item.is_image() && !item.is_file() {
                item.item_type = classify_text_item_type(&cleaned).to_string();
            }
            item.char_count = cleaned.chars().count() as i64;
            item.sha256 = sha256_hex(cleaned.as_bytes());
            item.summary = item.default_auto_summary();
        }
        if let Some(tag) = rule_out.auto_tag {
            let _ = self.state.db.add_custom_tag(&tag, "🏷️");
            item.custom_tag = tag;
        }
        if rule_out.should_pin {
            item.is_pinned = true;
        }
        let inserted_id = if self.state.settings_mgr.settings.deduplicate_on_copy {
            match self
                .state
                .db
                .promote_duplicate_by_hash(&item.sha256, &item.source_app, &item.source_process)
            {
                Ok(Some(promoted)) => Some(promoted.id),
                _ => self.state.db.insert_item(&mut item).ok(),
            }
        } else {
            self.state.db.insert_item(&mut item).ok()
        };
        if let Some(id) = inserted_id {
            let burn_mins = self.state.settings_mgr.settings.sensitive_burn_after_mins;
            if burn_mins > 0 && !item.is_image() && !item.is_file() {
                let mut end = item.content.len().min(65_536);
                while end > 0 && !item.content.is_char_boundary(end) {
                    end -= 1;
                }
                if inspect_if_sensitive(&item.content[..end]).is_some() {
                    let exp = chrono::Local::now()
                        + chrono::Duration::minutes(burn_mins.clamp(1, 1440) as i64);
                    let _ = self.state.db.set_item_expires_at(id, &exp.to_rfc3339());
                    self.has_pending_burn_hint = true;
                }
            }
            let _ = self
                .state
                .db
                .prune_old_items_and_orphan_images(self.state.settings_mgr.settings.max_history_count);
            self.state.reload_all();
            self.state.set_toast(toast_msg);
            play_capture_cue(&self.state.settings_mgr.settings);
            self.dirty = true;
        } else if let Some(tmp) = wrote_new_img {
            let _ = std::fs::remove_file(tmp);
        }
    }

    /// Updates saved window dimensions (and live UI scale when `resize_scales_ui` is enabled).
    pub fn on_window_resized_px(&mut self, px_w: u32, px_h: u32) {
        let dpr = self.monitor_dpi_scale.max(0.75);
        let dip_w_f = (px_w as f32) / dpr;
        let dip_h_f = (px_h as f32) / dpr;
        let dip_w = dip_w_f.round() as i32;
        let dip_h = dip_h_f.round() as i32;
        self.last_px_size = (px_w, px_h);
        let mut need_font_sync = false;
        let s = &mut self.state.settings_mgr.settings;
        if s.resize_scales_ui {
            if let Some((edge, sw_px, sh_px, start_pct, _)) = self.resize_start_snapshot {
                let sw = (sw_px as f32) / dpr;
                let sh = (sh_px as f32) / dpr;
                let next_pct =
                    compute_border_resize_scale_pct(edge, sw, sh, dip_w_f, dip_h_f, start_pct);
                if next_pct != s.font_size_percent {
                    s.font_size_percent = next_pct;
                    need_font_sync = true;
                }
            }
        }
        let minimal = s.minimal_ui_mode;
        if s.is_sidebar_top_dock() {
            s.sidebar_top_height_dip = dip_h.clamp(220, 640);
        } else if s.is_sidebar_mode() {
            s.sidebar_width_dip = dip_w.clamp(if minimal { 300 } else { 320 }, 560);
        } else if s.is_centered_mode() {
            s.centered_width_dip = dip_w.clamp(420, 1400);
            s.centered_height_dip = dip_h.clamp(380, 1050);
        } else if s.cursor_uses_wide() {
            s.cursor_wide_width_dip = dip_w.clamp(420, 1400);
            s.cursor_wide_height_dip = dip_h.clamp(340, 1000);
        } else {
            s.cursor_compact_width_dip = dip_w.clamp(280, 620);
            s.cursor_compact_height_dip = dip_h.clamp(340, 960);
        }
        if need_font_sync {
            self.sync_font_scales();
        }
        self.last_resize_save_at = Some(Instant::now());
        self.dirty = true;
    }

    fn handoff_reorder_to_external_drag(&mut self) -> HostDirective {
        let Some(drag) = self.state.card_reorder.take() else {
            return HostDirective::default();
        };
        let item_id = drag.item_id;
        self.state.cards = drag.orig_cards;
        self.state.bump_cards_version();
        self.state.selected_index = drag.orig_index;
        self.dirty = true;
        if let Some(payload) = self.build_drag_payload_for_item(item_id) {
            HostDirective {
                start_external_drag: Some(payload),
                ..HostDirective::default()
            }
        } else {
            HostDirective::default()
        }
    }

    /// Hands an in-progress card reorder drag off to native external drag when leaving the window.
    pub fn on_pointer_leave(&mut self) -> HostDirective {
        self.hover_dip = None;
        self.last_hover_sig = None;
        self.hide_hover_preview();
        if self.state.card_reorder.is_some() {
            return self.handoff_reorder_to_external_drag();
        }
        HostDirective::default()
    }

    pub fn poll_background_events(&mut self) -> HostDirective {
        let mut dir = HostDirective::default();

        if self
            .font_input_dirty_at
            .is_some_and(|at| at.elapsed() >= Duration::from_millis(400))
        {
            self.flush_pending_font_input();
        }

        if self
            .startup_webdav_due
            .is_some_and(|due| Instant::now() >= due)
        {
            self.startup_webdav_due = None;
            let s = &self.state.settings_mgr.settings;
            if s.webdav_enabled
                && s.webdav_auto_sync_on_startup
                && !s.webdav_url.trim().is_empty()
                && self.webdav_rx.is_none()
            {
                self.start_webdav_op(WebDavOpKind::SyncNow, false, true);
            }
        }

        if let Some(at) = self.last_resize_save_at {
            if at.elapsed() >= Duration::from_millis(350) {
                self.last_resize_save_at = None;
                self.resize_start_snapshot = None;
                self.save_settings();
            }
        } else if let Some((_, _, _, _, snap_at)) = self.resize_start_snapshot {
            if snap_at.elapsed() >= Duration::from_millis(1200) {
                self.resize_start_snapshot = None;
            }
        }

        // Deferred idle memory reclaim after staying hidden for 5s (keeps quick re-open instant).
        if !self.visible {
            if let Some(since) = self.hidden_since {
                if since.elapsed() >= Duration::from_secs(5) {
                    self.hidden_since = None;
                    self.state.reclaim_light_idle_caches();
                    self.thumbs.clear_and_shrink();
                    self.gfx.trim_caches();
                    trim_working_set();
                }
            }
        }

        // 0b. Browser-style middle-button auto-scroll tick (#41)
        if let Some((origin_x, origin_y, mut last_tick)) = self.active_middle_scroll {
            let now = Instant::now();
            let dt = now.duration_since(last_tick).as_secs_f32().clamp(0.0, 0.1);
            if dt >= 0.012 {
                last_tick = now;
                self.active_middle_scroll = Some((origin_x, origin_y, last_tick));
                if let Some((_, hy)) = self.hover_dip {
                    let dy = hy - origin_y;
                    let dead_zone = 12.0f32;
                    if dy.abs() > dead_zone {
                        let mag = (dy.abs() - dead_zone).min(240.0);
                        let speed = (mag * mag * 0.055 + mag * 1.8).min(1400.0);
                        let delta_lines = -(dy.signum() * speed * dt) / 42.0;
                        self.scroll_active_viewport_by(delta_lines);
                        self.dirty = true;
                    }
                }
            }
        }

        // 0. Global input hook events (XInput2 on X11 / optional evdev on Wayland)
        let mut hook_events = Vec::new();
        if let Some(ref handle) = self.input_hooks {
            while let Ok(ev) = handle.rx.try_recv() {
                hook_events.push(ev);
            }
        }
        for ev in hook_events {
            match ev {
                LinuxInputHookEvent::DoubleTapWake { vv_erase_backspaces } => {
                    if self.visible {
                        if self.state.settings_mgr.settings.effective_double_tap_wake_mode()
                            != DoubleTapWakeMode::DoubleV
                        {
                            dir.hide = true;
                        }
                    } else {
                        self.pending_vv_erase = vv_erase_backspaces;
                        self.vv_erase_armed_for_next_show = true;
                        dir.show = true;
                    }
                }
                LinuxInputHookEvent::MouseWakeToggle => {
                    if self.visible {
                        dir.hide = true;
                    } else {
                        dir.show = true;
                    }
                }
                LinuxInputHookEvent::TextExpand {
                    snippet_id,
                    backspace_count,
                } => {
                    let d = self.execute_text_expander_trigger(snippet_id, backspace_count);
                    dir.merge(d);
                }
            }
        }

        // 1. Clipboard change captured by background X11/Wayland watcher
        if self.clip_changed.swap(false, Ordering::SeqCst) {
            self.capture_clipboard_now();
        }

        // 2. System tray events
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
                        self.state.set_toast(tr_fmt1(
                            &lang,
                            "UpdateStatusUpToDateFmt",
                            copybox_core::APP_VERSION,
                        ));
                    }
                    Err(UpdateCheckError::RateLimited) => {
                        self.state.set_toast(tr(&lang, "UpdateStatusRateLimited"));
                    }
                    Err(_) => {
                        self.state.set_toast(tr(&lang, "UpdateStatusFailedNet"));
                    }
                }
                self.dirty = true;
            }
        }
        if update_done {
            self.update_rx = None;
        }

        // 4b. Async Linux portable self-update progress & completion
        if matches!(
            self.state.self_update_state,
            crate::state::SelfUpdateUiState::Downloading { .. }
                | crate::state::SelfUpdateUiState::Verifying
                | crate::state::SelfUpdateUiState::Installing
        ) {
            if let Ok(mut g) = self.self_update_progress.lock() {
                if let Some(p) = g.take() {
                    self.state.self_update_state = match p {
                        SelfUpdateProgress::Downloading { downloaded, total } => {
                            crate::state::SelfUpdateUiState::Downloading { downloaded, total }
                        }
                        SelfUpdateProgress::Verifying => crate::state::SelfUpdateUiState::Verifying,
                        SelfUpdateProgress::Installing => {
                            crate::state::SelfUpdateUiState::Installing
                        }
                    };
                    self.dirty = true;
                }
            }
        }
        let mut self_upd_done = None;
        if let Some(ref rx) = self.self_update_rx {
            if let Ok(res) = rx.try_recv() {
                self_upd_done = Some(res);
            }
        }
        if let Some(res) = self_upd_done {
            self.self_update_rx = None;
            let lang = self.state.lang().to_string();
            match res {
                Ok(exe_path) => match launch_updated_copybox(&exe_path, copybox_core::APP_VERSION) {
                    Ok(()) => {
                        self.should_quit = true;
                        dir.quit = true;
                    }
                    Err(e) => {
                        self.state.self_update_state =
                            crate::state::SelfUpdateUiState::Error(e.to_string());
                        self.state.set_toast(tr(&lang, "UpdateSelfFailedNet"));
                    }
                },
                Err(SelfUpdateError::Cancelled) => {
                    self.state.self_update_state = crate::state::SelfUpdateUiState::Idle;
                    self.state.set_toast(tr(&lang, "UpdateSelfCancelled"));
                }
                Err(SelfUpdateError::DirNotWritable(_)) => {
                    self.state.self_update_state = crate::state::SelfUpdateUiState::Idle;
                    if let Some(ref info) = self.state.available_update {
                        let _ = open_url_or_path(&info.html_url);
                    }
                    self.state.set_toast(tr(&lang, "ToastLinuxUpdateDebHint"));
                }
                Err(e) => {
                    self.state.self_update_state =
                        crate::state::SelfUpdateUiState::Error(e.to_string());
                    self.state.set_toast(format!("{}: {e}", tr(&lang, "UpdateSelfFailedNet")));
                }
            }
            self.dirty = true;
        }

        // 4c. Async WebDAV sync completion
        let mut webdav_done = None;
        if let Some(ref rx) = self.webdav_rx {
            if let Ok(res) = rx.try_recv() {
                webdav_done = Some(res);
            }
        }
        if let Some((kind, res)) = webdav_done {
            self.webdav_rx = None;
            self.state.webdav_busy = false;
            let silent = self.webdav_silent_op;
            self.webdav_silent_op = false;
            let lang = self.state.lang().to_string();
            match res {
                Ok(WebDavExecOutput::TestOk { dir_exists }) => {
                    let msg = tr(
                        &lang,
                        if dir_exists {
                            "WebDavStatusTestOk"
                        } else {
                            "WebDavStatusTestOkNoDir"
                        },
                    )
                    .to_string();
                    self.state.webdav_status_msg = msg.clone();
                    self.state.webdav_status_is_err = false;
                    if !silent {
                        self.state.set_toast(msg);
                        play_pop_cue(&self.state.settings_mgr.settings);
                    }
                }
                Ok(WebDavExecOutput::PushOk {
                    bytes,
                    images_uploaded,
                }) => {
                    self.state.settings_mgr.settings.webdav_last_sync_at =
                        copybox_core::models::now_iso_string();
                    self.save_settings();
                    let kb = ((bytes as f64) / 1024.0).max(0.1);
                    let msg = if images_uploaded > 0 {
                        format!(
                            "{} · +{images_uploaded} img",
                            tr_fmt1(&lang, "WebDavStatusPushOkFmt", format!("{kb:.1}"))
                        )
                    } else {
                        tr_fmt1(&lang, "WebDavStatusPushOkFmt", format!("{kb:.1}"))
                    };
                    self.state.webdav_status_msg = msg.clone();
                    self.state.webdav_status_is_err = false;
                    if !silent {
                        self.state.set_toast(msg);
                        play_pop_cue(&self.state.settings_mgr.settings);
                    }
                }
                Ok(WebDavExecOutput::PullOk {
                    stats,
                    merged_settings,
                })
                | Ok(WebDavExecOutput::SyncOk {
                    stats,
                    merged_settings,
                    ..
                }) => {
                    if let Some(new_s) = merged_settings {
                        self.state.settings_mgr.settings = *new_s;
                        self.state.settings_mgr.settings.sanitize();
                        self.sync_font_inputs_from_settings();
                        self.sync_font_scales();
                        self.sync_input_hook_config();
                        dir.reconfigure_geometry = true;
                        dir.reconfigure_taskbar = true;
                        dir.rebind_hotkeys = true;
                    }
                    self.state.settings_mgr.settings.webdav_last_sync_at =
                        copybox_core::models::now_iso_string();
                    self.save_settings();
                    self.state.invalidate_minimal_layout();
                    self.state.reload_all();
                    let msg = tr_fmt2(
                        &lang,
                        if kind == WebDavOpKind::Pull {
                            "WebDavStatusPullOkFmt"
                        } else {
                            "WebDavStatusSyncOkFmt"
                        },
                        stats.items_added,
                        stats.tags_synced,
                    );
                    self.state.webdav_status_msg = msg.clone();
                    self.state.webdav_status_is_err = false;
                    if !silent {
                        self.state.set_toast(msg);
                        play_pop_cue(&self.state.settings_mgr.settings);
                    }
                }
                Err(err) => {
                    let msg = match err {
                        WebDavError::InvalidUrl => tr(&lang, "WebDavErrInvalidUrl").to_string(),
                        WebDavError::MissingCredentials => {
                            tr(&lang, "WebDavErrMissingCreds").to_string()
                        }
                        WebDavError::AuthFailed => tr(&lang, "WebDavErrAuth").to_string(),
                        WebDavError::NotFound => tr(&lang, "WebDavErrNotFound").to_string(),
                        WebDavError::PayloadTooLarge => {
                            tr(&lang, "WebDavErrTooLarge").to_string()
                        }
                        WebDavError::WrongE2ePassword => {
                            tr(&lang, "WebDavErrWrongE2e").to_string()
                        }
                        WebDavError::CorruptPayload => tr(&lang, "WebDavErrCorrupt").to_string(),
                        WebDavError::ServerStatus(c) => {
                            tr_fmt1(&lang, "WebDavErrStatusFmt", c)
                        }
                        WebDavError::Network(m) => {
                            if m.contains("curl not found") {
                                tr(&lang, "ToastLinuxCurlMissing").to_string()
                            } else {
                                tr_fmt1(&lang, "WebDavErrNetworkFmt", m)
                            }
                        }
                    };
                    self.state.webdav_status_msg = msg.clone();
                    self.state.webdav_status_is_err = true;
                    if !silent {
                        self.state.set_toast(msg);
                    }
                }
            }
            self.dirty = true;
        }

        // 5. Async encrypted/plain backup job result
        let mut backup_done = false;
        if let Some(ref rx) = self.backup_rx {
            if let Ok(res) = rx.try_recv() {
                backup_done = true;
                self.state.backup_pwd_busy = false;
                let lang = self.state.lang().to_string();
                match res {
                    BackupJobResult::ExportOk {
                        tags,
                        snips,
                        encrypted,
                    } => {
                        self.state.overlay = ActiveOverlay::None;
                        self.state.focused = FocusedField::None;
                        self.state.backup_pwd_input.clear();
                        let key = if encrypted {
                            "BackupExportEncryptedDone"
                        } else {
                            "BackupExportDone"
                        };
                        self.state.set_toast(tr_fmt2(&lang, key, tags, snips));
                        play_pop_cue(&self.state.settings_mgr.settings);
                    }
                    BackupJobResult::ExportErr => {
                        self.state.set_toast(tr(&lang, "ToastBackupExportFailed"));
                    }
                    BackupJobResult::ImportOk(pkg) => {
                        self.state.overlay = ActiveOverlay::None;
                        self.state.focused = FocusedField::None;
                        self.state.backup_pwd_input.clear();
                        match copybox_core::profile_backup::apply_backup_package(
                            pkg,
                            &mut self.state.settings_mgr,
                            &self.state.db,
                        ) {
                            Ok((tags, snips, _)) => {
                                self.sync_font_inputs_from_settings();
                                self.sync_font_scales();
                                self.state.invalidate_minimal_layout();
                                self.state.reload_all();
                                self.sync_input_hook_config();
                                self.has_pending_burn_hint = self.state.db.has_pending_burn_items();
                                dir.reconfigure_geometry = true;
                                dir.reconfigure_taskbar = true;
                                dir.rebind_hotkeys = true;
                                self.state
                                    .set_toast(tr_fmt2(&lang, "BackupImportDone", tags, snips));
                                play_pop_cue(&self.state.settings_mgr.settings);
                            }
                            Err(_) => {
                                self.state.set_toast(tr(&lang, "ToastBackupInvalidFile"));
                            }
                        }
                    }
                    BackupJobResult::ImportWrongPwd => {
                        self.state.set_toast(tr(&lang, "ToastBackupWrongPwd"));
                    }
                    BackupJobResult::ImportInvalidFile => {
                        self.state.set_toast(tr(&lang, "ToastBackupInvalidFile"));
                    }
                }
                self.dirty = true;
            }
        }
        if backup_done {
            self.backup_rx = None;
        }

        // 6. Async full-data ZIP backup/restore job result
        let mut fd_done = false;
        if let Some(ref rx) = self.full_data_rx {
            if let Ok(res) = rx.try_recv() {
                fd_done = true;
                self.state.full_data_busy = false;
                let lang = self.state.lang().to_string();
                match res {
                    FullDataJobResult::ExportOk(rep) => {
                        self.state.set_toast(tr_fmt2(
                            &lang,
                            "ToastFullDataExportDoneFmt",
                            rep.item_count,
                            rep.image_count,
                        ));
                        play_pop_cue(&self.state.settings_mgr.settings);
                    }
                    FullDataJobResult::ImportOk(rep) => {
                        if let Some(ref parsed) = rep.imported_settings {
                            merge_imported_full_data_settings(
                                &mut self.state.settings_mgr.settings,
                                parsed,
                            );
                            self.save_settings();
                        }
                        self.sync_font_inputs_from_settings();
                        self.sync_font_scales();
                        self.state.invalidate_minimal_layout();
                        self.state.reload_all();
                        self.state.refresh_storage_usage();
                        self.sync_input_hook_config();
                        self.has_pending_burn_hint = self.state.db.has_pending_burn_items();
                        dir.reconfigure_geometry = true;
                        dir.reconfigure_taskbar = true;
                        dir.rebind_hotkeys = true;
                        self.state.set_toast(tr_fmt2(
                            &lang,
                            "ToastFullDataImportDoneFmt",
                            rep.items_added,
                            rep.images_copied,
                        ));
                        play_pop_cue(&self.state.settings_mgr.settings);
                    }
                    FullDataJobResult::Err(e) => {
                        self.state.set_toast(format!("Backup error: {e}"));
                    }
                }
                self.dirty = true;
            }
        }
        if fd_done {
            self.full_data_rx = None;
        }

        // 7. Async Ditto import result
        let mut ditto_done = false;
        if let Some(ref rx) = self.ditto_rx {
            if let Ok(res) = rx.try_recv() {
                ditto_done = true;
                self.state.ditto_import_busy = false;
                let lang = self.state.lang().to_string();
                match res {
                    Ok(rep) => {
                        self.state.reload_all();
                        self.state.refresh_storage_usage();
                        self.state.set_toast(tr_fmt2(
                            &lang,
                            "ToastDittoImportDoneFmt",
                            rep.imported,
                            rep.skipped_duplicate,
                        ));
                    }
                    Err(e) => {
                        self.state.set_toast(format!("Ditto import error: {e}"));
                    }
                }
                self.dirty = true;
            }
        }
        if ditto_done {
            self.ditto_rx = None;
        }

        // 8. Async OCR results (separate single vs. backfill channels to avoid clobbering)
        let mut ocr_single_done = false;
        let mut ocr_single_msgs = Vec::new();
        if let Some(ref rx) = self.ocr_single_rx {
            while let Ok(msg) = rx.try_recv() {
                ocr_single_msgs.push(msg);
            }
        }
        for msg in ocr_single_msgs {
            let lang = self.state.lang().to_string();
            if let OcrJobResult::Single {
                item_id,
                silent,
                outcome,
            } = msg
            {
                match outcome {
                    OcrOutcome::Text(txt) => {
                        let chars = txt.chars().count();
                        let _ = self.state.db.update_item_ocr_text(item_id, &txt);
                        if self.visible {
                            self.state.reload_all();
                        } else {
                            self.db_dirty = true;
                        }
                        if !silent {
                            self.state
                                .set_toast(tr_fmt1(&lang, "ToastOcrExtractedFmt", chars));
                        }
                    }
                    OcrOutcome::Empty => {
                        if !silent {
                            self.state.set_toast(tr(&lang, "ToastOcrNoText"));
                        }
                    }
                    OcrOutcome::NoToolAvailable => {
                        if !silent {
                            self.state.set_toast(tr(&lang, "ToastNeedOcrTool"));
                        }
                    }
                    OcrOutcome::Failed(e) => {
                        if !silent {
                            self.state.set_toast(format!("OCR error: {e}"));
                        }
                    }
                }
                ocr_single_done = true;
                self.dirty = true;
            }
        }
        if ocr_single_done {
            self.ocr_single_rx = None;
        }

        let mut ocr_backfill_done = false;
        let mut ocr_backfill_msgs = Vec::new();
        if let Some(ref rx) = self.ocr_backfill_rx {
            while let Ok(msg) = rx.try_recv() {
                ocr_backfill_msgs.push(msg);
            }
        }
        for msg in ocr_backfill_msgs {
            let lang = self.state.lang().to_string();
            match msg {
                OcrJobResult::BackfillProgress { done, total } => {
                    self.state.ocr_backfill_progress = Some((done, total));
                    self.dirty = true;
                }
                OcrJobResult::BackfillDone { updated } => {
                    self.state.ocr_backfill_progress = None;
                    if self.visible {
                        self.state.reload_all();
                    } else {
                        self.db_dirty = true;
                    }
                    self.state
                        .set_toast(tr_fmt1(&lang, "ToastOcrBackfillDoneFmt", updated));
                    ocr_backfill_done = true;
                    self.dirty = true;
                }
                OcrJobResult::Single { .. } => {}
            }
        }
        if ocr_backfill_done {
            self.ocr_backfill_rx = None;
        }

        // 9. LAN sync events received from mobile browsers
        let lan_events: Vec<LanEvent> = self
            .lan_queue
            .lock()
            .map(|mut q| std::mem::take(&mut *q))
            .unwrap_or_default();
        if !lan_events.is_empty() {
            let lang = self.state.lang().to_string();
            let mut changed = false;
            for ev in lan_events {
                match ev {
                    LanEvent::TextReceived { mut item, text } => {
                        let _ = self.state.db.insert_item(&mut item);
                        if let Some(ref clip) = self.clipboard {
                            let _ = clip.set_text(&text);
                        }
                        self.state.set_toast(tr(&lang, "ToastLanReceivedText"));
                        changed = true;
                    }
                    LanEvent::ImageReceived {
                        mut item,
                        full_path,
                        ..
                    } => {
                        let _ = self.state.db.insert_item(&mut item);
                        if let Some(ref clip) = self.clipboard {
                            let _ = clip.set_image_file(&PathBuf::from(&full_path));
                        }
                        self.state.set_toast(tr(&lang, "ToastLanReceivedImage"));
                        changed = true;
                    }
                    LanEvent::Status(s) => {
                        self.state.lan_status = s;
                        self.dirty = true;
                    }
                }
            }
            if changed {
                if self.visible {
                    self.state.reload_all();
                } else {
                    self.db_dirty = true;
                }
                play_capture_cue(&self.state.settings_mgr.settings);
                self.dirty = true;
            }
        }

        // 10. Periodic burn-after-reading expiry sweep (every 5s, skipped when no pending items)
        if self.last_burn_check.elapsed() >= Duration::from_secs(5) {
            self.last_burn_check = Instant::now();
            if self.has_pending_burn_hint {
                if let Ok(purged) = self.state.db.purge_expired_items_detailed() {
                    if !purged.is_empty() {
                        let img_dir = self.state.settings_mgr.storage_dir().join("images");
                        for (_, p) in purged {
                            if !p.is_empty() {
                                let fp = if PathBuf::from(&p).is_absolute() {
                                    PathBuf::from(&p)
                                } else {
                                    img_dir.join(&p)
                                };
                                let _ = std::fs::remove_file(fp);
                            }
                        }
                        if self.visible {
                            self.state.reload_all();
                        } else {
                            self.db_dirty = true;
                        }
                        self.dirty = true;
                    }
                }
                self.has_pending_burn_hint = self.state.db.has_pending_burn_items();
            }
        }

        // 11. Hover preview dwell check (320ms over a clipboard card with no overlay/menu)
        if self.visible
            && self.state.settings_mgr.settings.enable_hover_preview
            && self.popup_menu.is_none()
            && self.template_modal.is_none()
            && self.state.overlay == ActiveOverlay::None
            && self.state.sidebar_view == SidebarView::Clipboard
        {
            let hovered_id = self
                .state
                .hovered_card_idx
                .and_then(|idx| self.state.cards.get(idx))
                .map(|c| c.id);
            match (hovered_id, self.hover_card_since) {
                (Some(hid), Some((sid, since))) if hid == sid => {
                    if self.hover_preview_shown_id != Some(hid)
                        && since.elapsed() >= Duration::from_millis(320)
                    {
                        if let (Some(item), Some(rect_dip)) = (
                            self.state.cards.iter().find(|c| c.id == hid).cloned(),
                            self.state.hovered_card_rect,
                        ) {
                            let sc = self.effective_scale();
                            let card_rect_px = ScreenRect {
                                left: (rect_dip.x * sc).round() as i32,
                                top: (rect_dip.y * sc).round() as i32,
                                right: ((rect_dip.x + rect_dip.w) * sc).round() as i32,
                                bottom: ((rect_dip.y + rect_dip.h) * sc).round() as i32,
                            };
                            self.hover_preview_shown_id = Some(hid);
                            let revealed = self.state.revealed_masks.contains(&hid);
                            self.pending_subwindows.push(SubWindowCommand::ShowHoverPreview {
                                item,
                                storage_dir: self.state.settings_mgr.storage_dir(),
                                card_rect_px,
                                theme_mode: self.state.settings_mgr.settings.theme_mode.clone(),
                                lang: self.state.lang().to_string(),
                                auto_mask: self.state.settings_mgr.settings.auto_mask_sensitive_data,
                                revealed,
                            });
                        }
                    }
                }
                (Some(hid), _) => {
                    self.hide_hover_preview();
                    self.hover_card_since = Some((hid, Instant::now()));
                }
                (None, _) => {
                    self.hide_hover_preview();
                }
            }
        } else if self.hover_preview_shown_id.is_some() {
            self.hide_hover_preview();
        }

        // 12. Async Quick Actions snapshot (media/volume/brightness)
        let mut qa_done = false;
        if let Some(ref rx) = self.qa_rx {
            if let Ok(snap) = rx.try_recv() {
                qa_done = true;
                self.state.media = snap.media;
                self.state.volume = snap.volume;
                self.state.vol_muted = snap.vol_muted;
                if let Some(b) = snap.brightness {
                    self.state.brightness = b;
                }
                self.dirty = true;
            }
        }
        if qa_done {
            self.qa_rx = None;
        }

        // 13. Delayed refresh after background `.desktop` app icon scan finishes
        if let Some(at) = self.icon_refresh_at {
            if Instant::now() >= at {
                self.icon_refresh_at = None;
                self.state.clear_local_app_icon_cache();
                self.dirty = true;
            }
        }

        // 14. Periodic RSS telemetry refresh (every 4s while visible)
        if self.visible && self.last_mem_refresh.elapsed() >= Duration::from_secs(4) {
            self.last_mem_refresh = Instant::now();
            let mem = get_formatted_memory_usage();
            if mem != self.state.memory_text {
                self.state.memory_text = mem;
                self.dirty = true;
            }
        }

        dir
    }

    fn capture_clipboard_now(&mut self) {
        let Some(ref backend) = self.clipboard else {
            return;
        };
        let storage_dir = self.state.settings_mgr.storage_dir();
        let images_dir = storage_dir.join("images");
        let res = backend.capture_current(&self.state.settings_mgr.settings, &images_dir);
        match res {
            ClipboardCaptureResult::Captured(mut item) => {
                // Warm desktop app icon cache asynchronously and schedule quick UI refresh
                if !item.source_process.is_empty() {
                    if resolve_app_icon_nonblocking(&storage_dir, &item.source_process).is_none() {
                        self.icon_refresh_at = Some(Instant::now() + Duration::from_millis(450));
                    }
                }

                // Evaluate full auto-rules engine (URL clean, PDF merge, custom regex/tag/pin)
                let rule_out = evaluate_auto_rules(&self.state.settings_mgr.settings, &item);
                if let Some(cleaned) = rule_out.cleaned_content {
                    item.content = cleaned.clone();
                    if !item.is_image() && !item.is_file() {
                        item.item_type = classify_text_item_type(&cleaned).to_string();
                    }
                    item.char_count = cleaned.chars().count() as i64;
                    item.sha256 = sha256_hex(cleaned.as_bytes());
                    item.summary = item.default_auto_summary();
                    item.pending_rich_formats.clear();
                    item.rich_format_mask = 0;
                    item.rich_total_bytes = 0;
                    self.state.clip_guard.suppress_internal(1200);
                    if let Some(ref clip) = self.clipboard {
                        let _ = clip.set_text(&cleaned);
                    }
                }

                // Privacy guard: scan bounded 64KB slice once and reuse for rich stripping & burn expiry
                let is_sensitive = if self.state.settings_mgr.settings.auto_mask_sensitive_data
                    || self.state.settings_mgr.settings.sensitive_burn_after_mins > 0
                {
                    if !item.is_image() && !item.is_file() {
                        let mut end = item.content.len().min(65_536);
                        while end > 0 && !item.content.is_char_boundary(end) {
                            end -= 1;
                        }
                        inspect_if_sensitive(&item.content[..end]).is_some()
                    } else {
                        false
                    }
                } else {
                    false
                };
                if !item.pending_rich_formats.is_empty()
                    && self.state.settings_mgr.settings.auto_mask_sensitive_data
                    && is_sensitive
                {
                    item.pending_rich_formats.clear();
                    item.rich_format_mask = 0;
                    item.rich_total_bytes = 0;
                }

                if let Some(tag) = rule_out.auto_tag {
                    let _ = self.state.db.add_custom_tag(&tag, "🏷️");
                    item.custom_tag = tag;
                }
                if rule_out.should_pin {
                    item.is_pinned = true;
                }

                // External batch collection hook
                if self.state.external_batch_active && !item.content.trim().is_empty() {
                    self.state.external_batch_items.push(item.clone());
                    self.refresh_tray_tooltip();
                }

                let inserted_id = if self.state.settings_mgr.settings.deduplicate_on_copy {
                    if let Ok(Some(promoted)) = self.state.db.promote_duplicate_by_hash(
                        &item.sha256,
                        &item.source_app,
                        &item.source_process,
                    ) {
                        Some(promoted.id)
                    } else {
                        self.state.db.insert_item(&mut item).ok()
                    }
                } else {
                    self.state.db.insert_item(&mut item).ok()
                };

                if let Some(id) = inserted_id {
                    // Save rich formats if present and allowed
                    if !item.pending_rich_formats.is_empty()
                        && self.state.settings_mgr.settings.preserve_rich_text
                    {
                        let _ = self
                            .state
                            .db
                            .save_item_rich_formats(id, &item.pending_rich_formats);
                        let _ = self.state.db.prune_excess_rich_formats(
                            self.state.settings_mgr.settings.rich_text_max_items,
                        );
                    }

                    // Burn-after-reading expiry for sensitive text
                    let burn_mins = self.state.settings_mgr.settings.sensitive_burn_after_mins;
                    if burn_mins > 0 && is_sensitive {
                        let exp = chrono::Local::now()
                            + chrono::Duration::minutes(burn_mins.clamp(1, 1440) as i64);
                        let _ = self.state.db.set_item_expires_at(id, &exp.to_rfc3339());
                        self.has_pending_burn_hint = true;
                    }

                    // Auto background OCR when image captured and optional `tesseract` is installed
                    if item.is_image() && is_tesseract_available() && self.ocr_single_rx.is_none() {
                        let img_path = if PathBuf::from(&item.content).is_absolute() {
                            PathBuf::from(&item.content)
                        } else {
                            images_dir.join(&item.content)
                        };
                        self.spawn_single_ocr(id, img_path, true);
                    }

                    let _ = self
                        .state
                        .db
                        .prune_old_items_and_orphan_images(self.state.settings_mgr.settings.max_history_count);
                    if self.visible {
                        self.state.reload_all();
                        self.dirty = true;
                    } else {
                        self.db_dirty = true;
                    }
                    play_capture_cue(&self.state.settings_mgr.settings);
                }
            }
            ClipboardCaptureResult::SkippedTooLarge { .. } => {
                let lang = self.state.lang().to_string();
                self.state
                    .set_toast(tr(&lang, "ToastClipboardTooLargeSkipped"));
                self.dirty = true;
            }
            ClipboardCaptureResult::None => {}
        }
    }

    fn spawn_single_ocr(&mut self, item_id: i64, image_path: PathBuf, silent: bool) {
        let (tx, rx) = mpsc::channel();
        self.ocr_single_rx = Some(rx);
        let _ = std::thread::Builder::new()
            .name("copybox-ocr".to_string())
            .spawn(move || {
                let outcome = extract_image_text(&image_path);
                let _ = tx.send(OcrJobResult::Single {
                    item_id,
                    silent,
                    outcome,
                });
            });
    }

    pub fn on_shown(&mut self) {
        self.visible = true;
        self.hidden_since = None;
        if let Some(ref handle) = self.input_hooks {
            handle.set_visible(true);
        }
        if self.vv_erase_armed_for_next_show {
            self.vv_erase_armed_for_next_show = false;
        } else {
            self.pending_vv_erase = 0;
        }
        if self.state.settings_mgr.settings.effective_tray_icon_mode() == "HideWhenForeground" {
            if let Some(ref mut tray) = self.tray {
                tray.set_visible(false, "CopyBox");
            }
        }
        let need_refresh = if self.state.settings_mgr.settings.reset_view_on_show {
            self.state.reset_to_default_view()
        } else {
            false
        };
        if self.db_dirty || self.state.cards.is_empty() {
            self.db_dirty = false;
            self.state.reload_all();
        } else if need_refresh {
            self.state.refresh_cards();
        }
        self.dirty = true;
    }

    pub fn on_hidden(&mut self) {
        self.visible = false;
        self.hidden_since = Some(Instant::now());
        if let Some(ref handle) = self.input_hooks {
            handle.set_visible(false);
        }
        if self.state.settings_mgr.settings.effective_tray_icon_mode() == "HideWhenForeground" {
            if let Some(ref mut tray) = self.tray {
                tray.set_visible(true, "CopyBox");
            }
        }
        self.pending_vv_erase = 0;
        self.vv_erase_armed_for_next_show = false;
        self.state.picking_cursor_custom_pos = false;
        self.resize_start_snapshot = None;
        self.hover_dip = None;
        self.last_hover_sig = None;
        self.active_slider = None;
        self.active_scrollbar = None;
        self.pending_card_press = None;
        if let Some(drag) = self.state.card_reorder.take() {
            self.state.cards = drag.orig_cards;
            self.state.bump_cards_version();
            self.state.selected_index = drag.orig_index;
        }
        self.flush_pending_font_input();
        self.stop_middle_autoscroll();
        if self.state.overlay == ActiveOverlay::CardQrCode {
            self.state.overlay = ActiveOverlay::None;
            self.clear_qr_share_state();
        }
        self.popup_menu = None;
        self.template_modal = None;
        self.hide_hover_preview();
    }

    fn apply_slider_at(&mut self, action: &UiAction, dip_x: f32) -> HostDirective {
        let track = self.state.slider_track_rect;
        if track.w <= 1.0 {
            return HostDirective::default();
        }
        let ratio = ((dip_x - track.x) / track.w).clamp(0.0, 1.0);
        let mut dir = HostDirective::default();
        match action {
            UiAction::SliderOpacity => {
                // Slider ratio represents transparency (0.0 = opaque 1.0, 1.0 = fully transparent 0.0)
                let v = (1.0 - ratio).clamp(0.0, 1.0) as f64;
                self.state.settings_mgr.settings.window_opacity = (v * 100.0).round() / 100.0;
                self.dirty = true;
            }
            UiAction::SliderSidebarHideDelay => {
                let ms = (ratio * 2000.0).round() as i32;
                self.state.settings_mgr.settings.sidebar_hide_delay_ms = ms.clamp(0, 2000);
                self.dirty = true;
            }
            UiAction::SliderFontSize => {
                let pct = (85.0 + ratio * 55.0).round() as i32;
                self.state.settings_mgr.settings.font_size_percent = pct.clamp(85, 140);
                self.sync_font_scales();
                self.state.invalidate_minimal_layout();
                self.dirty = true;
            }
            UiAction::SliderSidebarHeight => {
                let pct = (45.0 + ratio * 55.0).round() as i32;
                self.state.settings_mgr.settings.sidebar_height_percent = pct.clamp(45, 100);
                dir.reconfigure_geometry = true;
                self.dirty = true;
            }
            UiAction::SliderSidebarEdgeDelay => {
                let ms = (ratio * 1500.0).round() as i32;
                self.state.settings_mgr.settings.sidebar_edge_delay_ms = ms.clamp(0, 1500);
                self.dirty = true;
            }
            UiAction::SliderVolume => {
                let pct = (ratio * 100.0).round() as i32;
                self.state.volume = pct.clamp(0, 100);
                self.state.vol_muted = self.state.volume == 0;
                self.dirty = true;
            }
            UiAction::SliderBrightness => {
                let pct = (ratio * 100.0).round() as i32;
                self.state.brightness = pct.clamp(5, 100);
                self.dirty = true;
            }
            _ => {}
        }
        dir
    }

    fn set_scroll_for_target(&mut self, target: ScrollbarTarget, val: f32) {
        match target {
            ScrollbarTarget::CardList => {
                self.state.list_scroll_y = val.clamp(0.0, self.state.list_max_scroll);
            }
            ScrollbarTarget::SnippetList => {
                self.state.snippet_scroll_y = val.clamp(0.0, self.state.snippet_max_scroll);
            }
            ScrollbarTarget::Settings => {
                self.state.settings_scroll_y = val.clamp(0.0, self.state.settings_max_scroll);
            }
            ScrollbarTarget::Hotkeys => {
                self.state.hotkeys_scroll_y = val.clamp(0.0, self.state.hotkeys_max_scroll);
            }
            ScrollbarTarget::EditCardBody => {
                self.state.edit_body_input.scroll_y = val.max(0.0);
            }
            ScrollbarTarget::ManageModal => {
                self.state.manage_modal_scroll_y =
                    val.clamp(0.0, self.state.manage_modal_max_scroll);
            }
            ScrollbarTarget::UpdateModal => {
                self.state.update_modal_scroll_y =
                    val.clamp(0.0, self.state.update_modal_max_scroll);
            }
            ScrollbarTarget::WebDavModal => {
                self.state.webdav_modal_scroll_y =
                    val.clamp(0.0, self.state.webdav_modal_max_scroll);
            }
        }
    }

    fn current_scroll_for_target(&self, target: ScrollbarTarget) -> f32 {
        match target {
            ScrollbarTarget::CardList => self.state.list_scroll_y,
            ScrollbarTarget::SnippetList => self.state.snippet_scroll_y,
            ScrollbarTarget::Settings => self.state.settings_scroll_y,
            ScrollbarTarget::Hotkeys => self.state.hotkeys_scroll_y,
            ScrollbarTarget::EditCardBody => self.state.edit_body_input.scroll_y,
            ScrollbarTarget::ManageModal => self.state.manage_modal_scroll_y,
            ScrollbarTarget::UpdateModal => self.state.update_modal_scroll_y,
            ScrollbarTarget::WebDavModal => self.state.webdav_modal_scroll_y,
        }
    }

    pub fn on_mouse_move(&mut self, dip_x: f32, dip_y: f32) -> HostDirective {
        self.hover_dip = Some((dip_x, dip_y));
        if self.template_modal.is_some() {
            let sig = (self.state.hit_test(dip_x, dip_y).map(|(i, _)| i), None);
            if self.last_hover_sig != Some(sig) {
                self.last_hover_sig = Some(sig);
                self.dirty = true;
            }
            return HostDirective::default();
        }
        if let Some(ref mut menu) = self.popup_menu {
            if menu.on_mouse_move(dip_x, dip_y) {
                self.dirty = true;
            }
            return HostDirective::default();
        }
        if let Some(ref slider) = self.active_slider.clone() {
            let _ = self.apply_slider_at(slider, dip_x);
            return HostDirective::default();
        }
        if let Some((target, grab_y, start_scroll)) = self.active_scrollbar {
            if let Some(sb) = self
                .state
                .active_scrollbars
                .iter()
                .find(|g| g.target == target)
                .copied()
            {
                let travel = (sb.track.h - sb.thumb_rect.h).max(1.0);
                let delta = ((dip_y - grab_y) / travel) * sb.max_scroll;
                self.set_scroll_for_target(target, start_scroll + delta);
            }
            self.dirty = true;
            return HostDirective::default();
        }
        if self.state.card_reorder.is_some() {
            let (w, h) = self.last_dip_size;
            if dip_x < -8.0 || dip_x > w + 8.0 || dip_y < -8.0 || dip_y > h + 8.0 {
                return self.handoff_reorder_to_external_drag();
            }
            let pinned_count = self.state.cards.iter().take_while(|c| c.is_pinned).count();
            let total_cards = self.state.cards.len();
            let is_pinned = self
                .state
                .card_reorder
                .as_ref()
                .map(|d| d.is_pinned)
                .unwrap_or(false);
            let group_bounds = if is_pinned {
                (pinned_count > 0).then_some((0usize, pinned_count - 1))
            } else {
                (pinned_count < total_cards).then_some((pinned_count, total_cards - 1))
            };
            let hovered_idx = self
                .state
                .card_rects
                .iter()
                .find(|(_, r)| r.contains(dip_x, dip_y))
                .map(|(i, _)| *i);
            if let (Some((group_lo, group_hi)), Some(ref mut drag)) =
                (group_bounds, &mut self.state.card_reorder)
            {
                drag.cursor_dip = (dip_x, dip_y);
                if let Some(hi) = hovered_idx {
                    let hovered_id = self.state.cards.get(hi).map(|c| c.id);
                    let suppressed = drag.suppress_swap_with_id.is_some()
                        && hovered_id == drag.suppress_swap_with_id;
                    if !suppressed {
                        drag.suppress_swap_with_id = None;
                        drag.blocked_cross_pin = hi < group_lo || hi > group_hi;
                        let target_idx = hi.clamp(group_lo, group_hi);
                        if target_idx != drag.current_index
                            && drag.current_index < self.state.cards.len()
                        {
                            let displaced_id = self.state.cards.get(target_idx).map(|c| c.id);
                            let moved = self.state.cards.remove(drag.current_index);
                            self.state.cards.insert(target_idx, moved);
                            self.state.cards_version =
                                self.state.cards_version.wrapping_add(1).max(1);
                            self.state.selected_index = target_idx;
                            drag.current_index = target_idx;
                            drag.suppress_swap_with_id = displaced_id;
                            drag.last_swap_cursor_dip = (dip_x, dip_y);
                        }
                    }
                } else {
                    drag.blocked_cross_pin = false;
                }
            }
            self.dirty = true;
            return HostDirective::default();
        }
        if let Some(ref press) = self.pending_card_press {
            let dx = dip_x - press.start_dip.0;
            let dy = dip_y - press.start_dip.1;
            if dx * dx + dy * dy >= 49.0 {
                let item_id = press.item_id;
                let action = press.action.clone();
                let start_dip = press.start_dip;
                self.pending_card_press = None;
                self.hide_hover_preview();

                let can_reorder = !self.state.multi_select_mode
                    && self.state.overlay == ActiveOverlay::None
                    && (self.state.settings_mgr.settings.minimal_ui_mode
                        || self.uses_wide_layout()
                        || self.state.sidebar_view == SidebarView::Clipboard)
                    && matches!(action, UiAction::SelectCard(_) | UiAction::CardCopy(_))
                    && !self.state.card_rects.is_empty();
                if can_reorder {
                    if let Some(orig_idx) = self.state.cards.iter().position(|c| c.id == item_id) {
                        let is_pinned = self.state.cards[orig_idx].is_pinned;
                        let (rx, ry, rw, rh) = self
                            .state
                            .card_rects
                            .iter()
                            .find(|(i, _)| *i == orig_idx)
                            .map(|(_, r)| (r.x, r.y, r.w, r.h))
                            .unwrap_or((start_dip.0, start_dip.1, 240.0, 64.0));
                        self.state.card_reorder = Some(CardReorderDrag {
                            item_id,
                            is_pinned,
                            orig_cards: self.state.cards.clone(),
                            orig_index: orig_idx,
                            current_index: orig_idx,
                            cursor_dip: (dip_x, dip_y),
                            grab_offset_dip: (start_dip.0 - rx, start_dip.1 - ry),
                            card_size_dip: (rw, rh),
                            suppress_swap_with_id: None,
                            last_swap_cursor_dip: (dip_x, dip_y),
                            last_swap_move_dir: (0.0, 0.0),
                            blocked_cross_pin: false,
                        });
                        self.dirty = true;
                        return HostDirective::default();
                    }
                }

                if let Some(payload) = self.build_drag_payload_for_item(item_id) {
                    self.dirty = true;
                    return HostDirective {
                        start_external_drag: Some(payload),
                        ..HostDirective::default()
                    };
                }
            }
        }
        let zone_hit = self.state.hit_test(dip_x, dip_y).map(|(i, _)| i);
        let sb_hit = self.state.hit_test_scrollbar(dip_x, dip_y).map(|s| s.target);
        let sig = (zone_hit, sb_hit);
        if self.last_hover_sig != Some(sig) {
            self.last_hover_sig = Some(sig);
            self.dirty = true;
        }
        HostDirective::default()
    }

    pub fn on_mouse_down(&mut self, dip_x: f32, dip_y: f32, button: u8) -> HostDirective {
        self.hover_dip = Some((dip_x, dip_y));
        self.hide_hover_preview();
        if self.active_middle_scroll.is_some() && (button == 1 || button == 3) {
            self.stop_middle_autoscroll();
            return HostDirective::default();
        }

        // 1. Active TemplateInputModal intercepts pointer events first
        if let Some(ref mut modal) = self.template_modal {
            if button == 1 {
                match modal.on_mouse_down(dip_x, dip_y) {
                    ModalEventOutcome::Consumed => {
                        self.dirty = true;
                    }
                    ModalEventOutcome::Cancelled => {
                        self.template_modal = None;
                        self.dirty = true;
                    }
                    ModalEventOutcome::Confirmed(values) => {
                        let raw = modal.raw_template.clone();
                        let paste_after = modal.paste_after;
                        self.template_modal = None;
                        return self.finish_snippet_with_values(&raw, Some(&values), paste_after);
                    }
                }
            }
            return HostDirective::default();
        }

        // 2. Active popup menu intercepts pointer events
        if let Some(ref menu) = self.popup_menu {
            match menu.hit_test(dip_x, dip_y) {
                MenuClick::Triggered(act) => {
                    self.popup_menu = None;
                    self.dirty = true;
                    return self.execute_menu_action(act, (dip_x, dip_y));
                }
                MenuClick::InsideMenu => {
                    return HostDirective::default();
                }
                MenuClick::Outside => {
                    self.popup_menu = None;
                    self.dirty = true;
                    if button == 1 {
                        return HostDirective::default();
                    }
                }
            }
        }

        // 3. Right-click opens themed context menu for cards or snippets
        if button == 3 {
            if let Some((_, zone)) = self.state.hit_test(dip_x, dip_y) {
                match zone.action.clone() {
                    UiAction::SelectCard(idx) => {
                        if let Some(item) = self.state.cards.get(idx).cloned() {
                            self.open_card_context_menu(&item, (dip_x, dip_y));
                            return HostDirective::default();
                        }
                    }
                    UiAction::CardCopy(id)
                    | UiAction::CardContextMenu(id)
                    | UiAction::PinnedFavContextMenu(id) => {
                        if let Ok(Some(item)) = self.state.db.get_item_by_id(id) {
                            self.open_card_context_menu(&item, (dip_x, dip_y));
                            return HostDirective::default();
                        }
                    }
                    UiAction::SnippetActivate(id)
                    | UiAction::SnippetPaste(id)
                    | UiAction::SnippetCopy(id)
                    | UiAction::SnippetContextMenu(id) => {
                        if let Ok(Some(sn)) = self.state.db.get_snippet_by_id(id) {
                            self.popup_menu = Some(build_snippet_context_menu(
                                &sn,
                                (dip_x, dip_y),
                                self.state.lang(),
                            ));
                            self.dirty = true;
                            return HostDirective::default();
                        }
                    }
                    _ => {}
                }
            }
            return HostDirective::default();
        }

        if button != 1 {
            return HostDirective::default();
        }
        // Check active scrollbar tracks first
        if let Some(sb) = self.state.hit_test_scrollbar(dip_x, dip_y) {
            let cur = self.current_scroll_for_target(sb.target);
            if sb.thumb_rect.contains(dip_x, dip_y) {
                self.active_scrollbar = Some((sb.target, dip_y, cur));
            } else {
                let ratio = ((dip_y - sb.track.y) / sb.track.h.max(1.0)).clamp(0.0, 1.0);
                self.set_scroll_for_target(sb.target, ratio * sb.max_scroll);
                self.active_scrollbar = Some((
                    sb.target,
                    dip_y,
                    self.current_scroll_for_target(sb.target),
                ));
            }
            self.dirty = true;
            return HostDirective::default();
        }
        // Check frameless window resize borders/corners (never steal edge buttons)
        let hit_interactive_btn = self
            .state
            .hit_test(dip_x, dip_y)
            .is_some_and(|(_, z)| !matches!(z.action, UiAction::SelectCard(_) | UiAction::CardCopy(_)));
        if self.state.overlay == ActiveOverlay::None
            && !self.state.picking_cursor_custom_pos
            && !hit_interactive_btn
        {
            let s = &self.state.settings_mgr.settings;
            if let Some(edge) = hit_test_window_resize_edge(
                dip_x,
                dip_y,
                self.last_dip_size.0,
                self.last_dip_size.1,
                s.is_sidebar_mode(),
                &s.dock_edge,
                s.minimal_ui_mode,
            ) {
                self.resize_start_snapshot = Some((
                    edge,
                    self.last_px_size.0,
                    self.last_px_size.1,
                    s.font_size_percent.clamp(85, 140),
                    Instant::now(),
                ));
                return HostDirective {
                    start_resize_drag: Some(edge),
                    ..HostDirective::default()
                };
            }
        }
        self.resize_start_snapshot = None;
        let Some((_, zone)) = self.state.hit_test(dip_x, dip_y) else {
            self.state.focused = FocusedField::None;
            self.dirty = true;
            return HostDirective::default();
        };
        let action = zone.action.clone();
        if matches!(
            action,
            UiAction::SliderOpacity
                | UiAction::SliderFontSize
                | UiAction::SliderSidebarHeight
                | UiAction::SliderSidebarEdgeDelay
                | UiAction::SliderSidebarHideDelay
                | UiAction::SliderVolume
                | UiAction::SliderBrightness
        ) {
            let d = self.apply_slider_at(&action, dip_x);
            self.active_slider = Some(action);
            self.dirty = true;
            return d;
        }
        let drag_item_id = match action {
            UiAction::SelectCard(idx) => {
                let id_opt = self.state.cards.get(idx).map(|c| c.id);
                if self.state.multi_select_mode {
                    id_opt.filter(|id| {
                        self.state.selected_card_ids.len() >= 2
                            && self.state.selected_card_ids.contains(id)
                    })
                } else {
                    id_opt
                }
            }
            UiAction::CardCopy(id) | UiAction::PinnedFavActivate(id) => Some(id),
            _ => None,
        };
        if let Some(item_id) = drag_item_id {
            self.pending_card_press = Some(PendingCardPress {
                item_id,
                action,
                start_dip: (dip_x, dip_y),
            });
            self.dirty = true;
            return HostDirective::default();
        }
        self.dirty = true;
        self.dispatch_action(action)
    }

    pub fn on_mouse_up(&mut self, _dip_x: f32, _dip_y: f32, button: u8) -> HostDirective {
        if button != 1 {
            return HostDirective::default();
        }
        if let Some(drag) = self.state.card_reorder.take() {
            let lang = self.state.lang().to_string();
            if drag.current_index != drag.orig_index {
                let group_ids: Vec<i64> = self
                    .state
                    .cards
                    .iter()
                    .filter(|c| c.is_pinned == drag.is_pinned)
                    .map(|c| c.id)
                    .collect();
                let _ = self.state.db.reorder_items_order(&group_ids);
                self.state.selected_index = drag.current_index;
                self.state.set_toast(tr(&lang, "ToastCardReordered"));
            } else if drag.blocked_cross_pin {
                self.state
                    .set_toast(tr(&lang, "ToastCardReorderPinBoundary"));
            }
            self.dirty = true;
            return HostDirective::default();
        }
        if let Some(press) = self.pending_card_press.take() {
            self.dirty = true;
            let action = if matches!(press.action, UiAction::SelectCard(_)) {
                if let Some(pos) = self.state.cards.iter().position(|c| c.id == press.item_id) {
                    UiAction::SelectCard(pos)
                } else {
                    return HostDirective::default();
                }
            } else {
                press.action
            };
            return self.dispatch_action(action);
        }
        if let Some(slider) = self.active_slider.take() {
            match slider {
                UiAction::SliderVolume => {
                    let _ = set_master_volume(self.state.volume as f32 / 100.0);
                }
                UiAction::SliderBrightness => {
                    if !set_brightness(self.state.brightness as f32 / 100.0) {
                        let lang = self.state.lang().to_string();
                        self.state.set_toast(tr(&lang, "ToastNeedBrightnessTool"));
                    }
                }
                _ => {
                    self.save_settings();
                }
            }
            self.dirty = true;
        }
        if self.active_scrollbar.take().is_some() {
            self.dirty = true;
        }
        HostDirective::default()
    }

    pub fn is_text_input_focused(&self) -> bool {
        self.template_modal.is_some() || self.state.focused != FocusedField::None
    }

    /// Commits a UTF-8 text string from Wayland `zwp_text_input_v3` IME or XIM directly
    /// into the currently focused field (supports CJK words and multi-character commits).
    pub fn on_commit_text(&mut self, text: &str) -> HostDirective {
        if text.is_empty() {
            return HostDirective::default();
        }
        if let Some(ref mut modal) = self.template_modal {
            if let Some(tf) = modal.fields.get_mut(modal.focused_idx) {
                tf.insert_str(text);
                self.dirty = true;
            }
            return HostDirective::default();
        }
        if self.state.focused == FocusedField::EditCardBody
            && matches!(
                self.state.overlay,
                ActiveOverlay::EditCard | ActiveOverlay::EditSnippet
            )
        {
            self.state.edit_body_input.insert_str(text);
            self.dirty = true;
            return HostDirective::default();
        }
        if self.state.focused != FocusedField::None {
            let focused_kind = self.state.focused;
            let single = text.replace(['\r', '\n'], " ");
            if let Some(tf) = self.state.active_text_field_mut() {
                tf.insert_str(&single);
                self.on_text_field_changed(focused_kind);
                self.dirty = true;
            }
        }
        HostDirective::default()
    }

    pub fn on_mouse_wheel(&mut self, delta_lines: f32) {
        self.stop_middle_autoscroll();
        self.hide_hover_preview();
        self.scroll_active_viewport_by(delta_lines);
    }

    fn scroll_active_viewport_by(&mut self, delta_lines: f32) {
        if let Some(ref mut menu) = self.popup_menu {
            menu.on_mouse_wheel(delta_lines);
            self.dirty = true;
            return;
        }
        let step = delta_lines * 42.0;
        if self.state.focused == FocusedField::EditCardBody
            && matches!(
                self.state.overlay,
                ActiveOverlay::EditCard | ActiveOverlay::EditSnippet
            )
        {
            self.state.edit_body_input.scroll_y = (self.state.edit_body_input.scroll_y - step)
                .clamp(0.0, self.state.edit_body_input.max_scroll_y.max(0.0));
        } else if self.state.overlay == ActiveOverlay::UpdateAvailable {
            self.state.update_modal_scroll_y = (self.state.update_modal_scroll_y - step)
                .clamp(0.0, self.state.update_modal_max_scroll);
        } else if self.state.overlay == ActiveOverlay::WebDavSync {
            self.state.webdav_modal_scroll_y = (self.state.webdav_modal_scroll_y - step)
                .clamp(0.0, self.state.webdav_modal_max_scroll);
        } else if matches!(
            self.state.overlay,
            ActiveOverlay::ManageCategories | ActiveOverlay::ManageToolbarButtons
        ) {
            self.state.manage_modal_scroll_y = (self.state.manage_modal_scroll_y - step)
                .clamp(0.0, self.state.manage_modal_max_scroll);
        } else if self.state.overlay == ActiveOverlay::CenteredSettings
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
        // 0. Active TemplateInputModal / LinuxPopupMenu keyboard routing
        if let Some(ref mut modal) = self.template_modal {
            let clip_txt = self.clipboard.as_ref().and_then(|c| c.get_text());
            match modal.on_key_down(vk, ctrl, shift, typed_char, clip_txt) {
                ModalEventOutcome::Consumed => {
                    self.dirty = true;
                    return HostDirective::default();
                }
                ModalEventOutcome::Cancelled => {
                    self.template_modal = None;
                    self.dirty = true;
                    return HostDirective::default();
                }
                ModalEventOutcome::Confirmed(values) => {
                    let raw = modal.raw_template.clone();
                    let paste_after = modal.paste_after;
                    self.template_modal = None;
                    return self.finish_snippet_with_values(&raw, Some(&values), paste_after);
                }
            }
        }
        if let Some(ref mut menu) = self.popup_menu {
            match menu.on_key_down(vk) {
                MenuKeyOutcome::Consumed => {
                    self.dirty = true;
                    return HostDirective::default();
                }
                MenuKeyOutcome::Dismissed => {
                    self.popup_menu = None;
                    self.dirty = true;
                    return HostDirective::default();
                }
                MenuKeyOutcome::Confirmed(act) => {
                    let anchor = menu.anchor_dip;
                    self.popup_menu = None;
                    self.dirty = true;
                    return self.execute_menu_action(act, anchor);
                }
            }
        }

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

        // 2. Escape dismisses picker/overlay/view or hides main window
        if vk == 0x1B {
            if self.state.picking_cursor_custom_pos {
                self.state.picking_cursor_custom_pos = false;
                self.dirty = true;
                return HostDirective::default();
            }
            if self.state.overlay != ActiveOverlay::None {
                return self.dispatch_action(UiAction::OverlayCancel);
            }
            if self.state.multi_select_mode || !self.state.selected_card_ids.is_empty() {
                self.state.clear_multi_select();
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

        // 3. Multiline editor input (EditCard & EditSnippet)
        if self.state.focused == FocusedField::EditCardBody
            && matches!(
                self.state.overlay,
                ActiveOverlay::EditCard | ActiveOverlay::EditSnippet
            )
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
                    if ctrl {
                        let act = if self.state.overlay == ActiveOverlay::EditSnippet {
                            UiAction::SnippetSave
                        } else {
                            UiAction::EditCardSave
                        };
                        return self.dispatch_action(act);
                    }
                    self.state.edit_body_input.insert_str("\n");
                    self.dirty = true;
                    return HostDirective::default();
                }
                _ => {}
            }
            if ctrl && vk == b'A' as u32 {
                self.state.edit_body_input.select_all();
                self.dirty = true;
                return HostDirective::default();
            }
            if ctrl && vk == b'V' as u32 {
                if let Some(txt) = self.clipboard.as_ref().and_then(|c| c.get_text()) {
                    self.state.edit_body_input.insert_str(&txt);
                    self.dirty = true;
                }
                return HostDirective::default();
            }
            if ctrl && vk == b'C' as u32 {
                let sel = self.state.edit_body_input.selected_text();
                if !sel.is_empty() {
                    if let Some(ref c) = self.clipboard {
                        c.set_text(&sel);
                    }
                }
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

        // 4. Focused single-line text field editing (consume editing/nav keys so they never leak to cards)
        if self.state.focused != FocusedField::None
            && self.state.focused != FocusedField::EditCardBody
        {
            let focused_kind = self.state.focused;
            let mut changed = false;
            let mut consumed = false;
            if ctrl && vk == b'A' as u32 {
                if let Some(tf) = self.state.active_text_field_mut() {
                    tf.select_all();
                    self.dirty = true;
                }
                return HostDirective::default();
            }
            if ctrl && vk == b'V' as u32 {
                consumed = true;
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
                        consumed = true;
                        if let Some(tf) = self.state.active_text_field_mut() {
                            changed = tf.backspace();
                        }
                    }
                    0x2E => {
                        consumed = true;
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
                    0x0D => match self.state.overlay {
                        ActiveOverlay::RenameCard => {
                            return self.dispatch_action(UiAction::RenameCardSave);
                        }
                        ActiveOverlay::AddTag => {
                            return self.dispatch_action(UiAction::AddTagSave);
                        }
                        ActiveOverlay::AddAction => {
                            return self.dispatch_action(UiAction::AddActionSave);
                        }
                        ActiveOverlay::AddAutoRule => {
                            return self.dispatch_action(UiAction::RuleSave);
                        }
                        ActiveOverlay::EditCategory => {
                            return self.dispatch_action(UiAction::CategoryModalSave);
                        }
                        ActiveOverlay::BackupPassword => {
                            return self.dispatch_action(UiAction::BackupPasswordSubmitEncrypted);
                        }
                        _ => {
                            if matches!(
                                focused_kind,
                                FocusedField::CustomFontFamily | FocusedField::FallbackFontFamily
                            ) {
                                self.flush_pending_font_input();
                                self.state.focused = FocusedField::None;
                                self.dirty = true;
                                return HostDirective::default();
                            }
                            if focused_kind == FocusedField::Search && !self.state.cards.is_empty()
                            {
                                let idx =
                                    self.state.selected_index.min(self.state.cards.len() - 1);
                                let id = self.state.cards[idx].id;
                                return self.paste_card(id, shift);
                            }
                            consumed = true;
                        }
                    },
                    _ => {
                        if !ctrl && !alt && !win {
                            if let Some(ch) = typed_char.filter(|c| !c.is_control()) {
                                consumed = true;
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
            if consumed {
                return HostDirective::default();
            }
        }

        // 5. Undo delete via Ctrl+Z
        if ctrl && !alt && !shift && vk == b'Z' as u32 && self.state.undo_delete.is_some() {
            return self.dispatch_action(UiAction::UndoLastDelete);
        }

        // 6. Quick paste 1..=9 when no input field or overlay is active
        if self.state.focused == FocusedField::None
            && self.state.overlay == ActiveOverlay::None
            && self.state.sidebar_view == SidebarView::Clipboard
            && !ctrl
            && !alt
            && !win
            && (b'1' as u32..=b'9' as u32).contains(&vk)
        {
            let idx = (vk - b'1' as u32) as usize;
            if let Some(it) = self.state.cards.get(idx) {
                return self.paste_card(it.id, shift);
            }
        }

        // 7. Navigation arrows for clipboard cards (never interfere with modal overlays)
        if self.state.overlay == ActiveOverlay::None
            && matches!(
                self.state.focused,
                FocusedField::None | FocusedField::Search
            )
            && self.state.sidebar_view == SidebarView::Clipboard
        {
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
        }

        // 8. Configured in-app hotkeys (guard card-mutating hotkeys behind no overlay/focus)
        if let Some(act) =
            match_in_app_hotkey(&self.state.settings_mgr.settings, ctrl, alt, shift, win, vk)
        {
            let card_actions_allowed = self.state.overlay == ActiveOverlay::None
                && self.state.focused == FocusedField::None;
            match act {
                HotkeyAction::InAppSearch => {
                    self.state.focused = FocusedField::Search;
                    self.dirty = true;
                }
                HotkeyAction::InAppPaste if card_actions_allowed => {
                    if let Some(it) = self.state.cards.get(self.state.selected_index) {
                        return self.paste_card(it.id, false);
                    }
                }
                HotkeyAction::InAppPastePlain if card_actions_allowed => {
                    if let Some(it) = self.state.cards.get(self.state.selected_index) {
                        return self.paste_card(it.id, true);
                    }
                }
                HotkeyAction::InAppCopy if card_actions_allowed => {
                    if let Some(it) = self.state.cards.get(self.state.selected_index) {
                        self.copy_card(it.id, false);
                    }
                }
                HotkeyAction::InAppPin if card_actions_allowed => {
                    if let Some(it) = self.state.cards.get(self.state.selected_index) {
                        let _ = self.state.db.toggle_pin(it.id);
                        self.state.reload_all();
                        self.dirty = true;
                    }
                }
                HotkeyAction::InAppDelete if card_actions_allowed => {
                    if let Some(it) = self.state.cards.get(self.state.selected_index) {
                        return self.request_delete_card(it.id);
                    }
                }
                HotkeyAction::InAppSelectAll if card_actions_allowed => {
                    self.state.toggle_select_all_visible_cards();
                    self.dirty = true;
                }
                HotkeyAction::InAppToggleMulti if card_actions_allowed => {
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
                HotkeyAction::TogglePasteFormatMode => {
                    return self.dispatch_action(UiAction::ToggleRichDefaultOutputMode);
                }
                HotkeyAction::QuickFavoriteLatest => {
                    let lang = self.state.lang().to_string();
                    let latest = self
                        .state
                        .db
                        .get_most_recently_copied_item()
                        .ok()
                        .flatten()
                        .or_else(|| self.state.cards.first().cloned());
                    let Some(it) = latest else {
                        self.state.set_toast(tr(&lang, "ToastQuickFavoriteEmpty"));
                        self.dirty = true;
                        return HostDirective::default();
                    };
                    if it.content.trim().is_empty() {
                        self.state.set_toast(tr(&lang, "ToastQuickFavoriteEmpty"));
                        self.dirty = true;
                        return HostDirective::default();
                    }
                    let stype = if it.is_image() {
                        "Image"
                    } else if it.is_file() {
                        "File"
                    } else {
                        "Text"
                    };
                    if self.state.db.snippet_exists_with_content(stype, &it.content) {
                        self.state.set_toast(tr(&lang, "ToastQuickFavoriteExists"));
                    } else {
                        let title = if it.summary.trim().is_empty() {
                            it.default_auto_summary()
                        } else {
                            it.summary.trim().to_string()
                        };
                        let is_sensitive =
                            stype == "Text" && inspect_if_sensitive(&it.content).is_some();
                        let mut snip = SnippetItem {
                            snippet_type: stype.to_string(),
                            title,
                            content: it.content.clone(),
                            folder: it.custom_tag.trim().to_string(),
                            is_pinned: false,
                            is_sensitive,
                            ..Default::default()
                        };
                        if self.state.db.insert_snippet(&mut snip).is_ok() {
                            self.state.refresh_snippets();
                            self.state.set_toast(tr(&lang, "ToastQuickFavoriteAdded"));
                            play_pop_cue(&self.state.settings_mgr.settings);
                        }
                    }
                    self.dirty = true;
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
            FocusedField::Scratchpad => {
                self.state.settings_mgr.settings.scratchpad_content =
                    self.state.scratchpad_input.text.clone();
                self.save_settings();
            }
            FocusedField::Blacklist => {
                self.state.settings_mgr.settings.custom_privacy_blacklist =
                    self.state.blacklist_input.text.clone();
                self.save_settings();
            }
            FocusedField::ExpanderPrefix => {
                self.state.settings_mgr.settings.text_expander_prefix =
                    self.state.expander_prefix_input.text.clone();
                self.save_settings();
                self.sync_input_hook_config();
            }
            FocusedField::CustomFontFamily | FocusedField::FallbackFontFamily => {
                self.font_input_dirty_at = Some(Instant::now());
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

    fn copy_text_with_feedback(&mut self, text: &str) -> bool {
        let Some(ref clip) = self.clipboard else {
            return false;
        };
        let ok = clip.set_text(text);
        if ok {
            play_copy_cue(&self.state.settings_mgr.settings);
            let lang = self.state.lang().to_string();
            self.state.set_toast(tr(&lang, "ToastCopied"));
            self.dirty = true;
        }
        ok
    }

    fn trigger_paste_with_hint(&mut self, force_plain: bool) -> bool {
        let lang = self.state.lang().to_string();
        match self.clip_mode {
            LinuxClipboardMode::X11 => {
                let target = self.state.target_window;
                if self.state.capabilities.supports_auto_paste && target.is_valid() {
                    let ok = self.paste.trigger_paste(target, force_plain);
                    if ok {
                        play_paste_cue(&self.state.settings_mgr.settings);
                    }
                    ok
                } else {
                    play_copy_cue(&self.state.settings_mgr.settings);
                    false
                }
            }
            LinuxClipboardMode::Wayland => {
                if self.wl_paste.is_available() {
                    let ok = self.wl_paste.trigger_paste(force_plain);
                    if ok {
                        play_paste_cue(&self.state.settings_mgr.settings);
                    }
                    ok
                } else {
                    play_copy_cue(&self.state.settings_mgr.settings);
                    self.state.set_toast(tr(&lang, "ToastWaylandManualPasteHint"));
                    false
                }
            }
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
            play_copy_cue(&self.state.settings_mgr.settings);
            let lang = self.state.lang().to_string();
            self.state.set_toast(tr(&lang, "ToastCopied"));
            self.dirty = true;
        }
        ok
    }

    fn paste_card(&mut self, id: i64, force_plain: bool) -> HostDirective {
        let erase_n = std::mem::take(&mut self.pending_vv_erase) as usize;
        self.vv_erase_armed_for_next_show = false;
        if !self.copy_card(id, force_plain) {
            return HostDirective::default();
        }
        if self.state.settings_mgr.settings.move_to_top_after_paste {
            let _ = self.state.db.promote_item_sort_order_to_top(id);
            self.state.reload_all();
            self.dirty = true;
        }
        let lang = self.state.lang().to_string();
        match self.clip_mode {
            LinuxClipboardMode::X11 => {
                let target = self.state.target_window;
                if self.state.capabilities.supports_auto_paste && target.is_valid() {
                    if trigger_paste_with_backspaces(target, force_plain, erase_n) {
                        play_paste_cue(&self.state.settings_mgr.settings);
                    }
                } else if erase_n > 0 {
                    let _ = trigger_paste_with_backspaces(
                        NativeWindowHandle::NONE,
                        force_plain,
                        erase_n,
                    );
                    play_paste_cue(&self.state.settings_mgr.settings);
                } else {
                    play_copy_cue(&self.state.settings_mgr.settings);
                }
            }
            LinuxClipboardMode::Wayland => {
                if self.wl_paste.is_available() {
                    if self.wl_paste.trigger_paste_with_backspaces(force_plain, erase_n) {
                        play_paste_cue(&self.state.settings_mgr.settings);
                    }
                } else {
                    play_copy_cue(&self.state.settings_mgr.settings);
                    self.state.set_toast(tr(&lang, "ToastWaylandManualPasteHint"));
                }
            }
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

    fn expand_snippet_text(&self, raw: &str) -> String {
        let clip_txt = self
            .clipboard
            .as_ref()
            .and_then(|c| c.get_text())
            .unwrap_or_default();
        expand_macros(raw, Some(&clip_txt), None, self.state.lang())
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

    fn save_snippet_from_modal(&mut self, paste_after: bool) -> HostDirective {
        let lang = self.state.lang().to_string();
        let body = self.state.edit_body_input.text.clone();
        if body.trim().is_empty() {
            self.state.set_toast(tr(&lang, "ToastSnippetNeedBody"));
            self.state.focused = FocusedField::EditCardBody;
            return HostDirective::default();
        }
        let title = self.state.edit_snippet_title.text.trim().to_string();
        let folder = self.state.edit_snippet_folder.text.trim().to_string();
        let alias = self
            .state
            .normalize_snippet_alias(&self.state.edit_snippet_alias.text);
        if let Some(conflict_name) = self
            .state
            .find_conflicting_snippet_alias(&alias, self.state.edit_snippet_id)
            .map(|s| s.to_string())
        {
            self.state.set_toast(tr_fmt1(
                &lang,
                "ToastSnippetAliasConflictFmt",
                conflict_name,
            ));
            self.state.focused = FocusedField::SnippetAlias;
            return HostDirective::default();
        }
        if let Some(id) = self.state.edit_snippet_id {
            let is_sensitive = self.state.edit_snippet_is_sensitive;
            let _ = self
                .state
                .db
                .update_snippet(id, &title, &body, &folder, &alias, is_sensitive);
            self.state.set_toast(tr(&lang, "ToastSnippetUpdated"));
        } else {
            let is_sensitive = self.state.edit_snippet_is_sensitive;
            let mut item = SnippetItem {
                title,
                content: body.clone(),
                folder,
                shortcut_alias: alias,
                is_sensitive,
                ..Default::default()
            };
            let _ = self.state.db.insert_snippet(&mut item);
            self.state.set_toast(tr(&lang, "ToastSnippetSaved"));
        }
        self.state.overlay = ActiveOverlay::None;
        self.state.focused = FocusedField::None;
        self.state.edit_snippet_id = None;
        self.state.clear_editor_buffers();
        self.state.refresh_snippets();
        self.sync_input_hook_config();
        if paste_after {
            let expanded = self.expand_snippet_text(&body);
            if self.copy_text_with_feedback(&expanded) {
                let _ = self.trigger_paste_with_hint(false);
                if !self.state.is_pinned {
                    return HostDirective {
                        hide: true,
                        ..HostDirective::default()
                    };
                }
            }
        }
        HostDirective::default()
    }

    fn save_edited_card(&mut self, as_new: bool, paste_after: bool) -> HostDirective {
        let body = self.state.edit_body_input.text.clone();
        let summary = self.state.edit_summary_input.text.clone();
        let item_type = classify_text_item_type(&body);
        let hash = sha256_hex(body.as_bytes());
        let saved_id = if as_new {
            let mut item = ClipboardItem::default();
            item.item_type = item_type.to_string();
            item.content = body.clone();
            item.summary = summary;
            item.source_app = "CopyBox".to_string();
            item.char_count = body.chars().count() as i64;
            item.sha256 = hash;
            self.state.db.insert_item(&mut item).ok()
        } else if let Some(id) = self.state.edit_card_id.take() {
            let _ = self
                .state
                .db
                .update_item_content_and_summary(id, item_type, &body, &summary, &hash);
            Some(id)
        } else {
            None
        };
        self.state.overlay = ActiveOverlay::None;
        self.state.focused = FocusedField::None;
        self.state.edit_card_id = None;
        self.state.clear_editor_buffers();
        self.state.reload_all();
        if paste_after {
            if let Some(id) = saved_id {
                return self.paste_card(id, false);
            }
        }
        HostDirective::default()
    }

    fn save_renamed_card(&mut self, clear: bool) {
        let lang = self.state.lang().to_string();
        if let Some(id) = self.state.rename_card_id.take() {
            if let Ok(Some(it)) = self.state.db.get_item_by_id(id) {
                let trimmed = if clear {
                    ""
                } else {
                    self.state.rename_card_input.text.trim()
                };
                if trimmed.is_empty() {
                    let def_sum = it.default_auto_summary();
                    let _ = self.state.db.update_item_summary(id, &def_sum);
                    self.state.set_toast(tr(&lang, "ToastCardRenameCleared"));
                } else {
                    let _ = self.state.db.update_item_summary(id, trimmed);
                    self.state.set_toast(tr(&lang, "ToastCardRenamed"));
                }
            }
        }
        self.state.overlay = ActiveOverlay::None;
        self.state.focused = FocusedField::None;
        self.state.reload_all();
        play_copy_cue(&self.state.settings_mgr.settings);
    }

    fn toggle_lan_server(&mut self) {
        if let Some(ref srv) = self.state.lan_server {
            if self.state.overlay == ActiveOverlay::LanSync {
                self.state.overlay = ActiveOverlay::None;
                self.state.focused = FocusedField::None;
            } else {
                let tok = srv.session_token.clone();
                self.state.lan_token_input.set_text(&tok);
                self.state.overlay = ActiveOverlay::LanSync;
            }
            return;
        }
        let ip = get_best_lan_ip();
        let db = self.state.db.clone();
        let auto_mask = self.state.settings_mgr.settings.auto_mask_sensitive_data;
        let fixed_token = self.state.settings_mgr.settings.lan_fixed_token.clone();
        let fixed_opt = if fixed_token.is_empty() {
            None
        } else {
            Some(fixed_token.as_str())
        };
        let q = self.lan_queue.clone();
        let cb: Arc<dyn Fn(LanEvent) + Send + Sync> = Arc::new(move |ev| {
            if let Ok(mut guard) = q.lock() {
                guard.push(ev);
            }
        });
        match LanSyncServer::start_with_token(db, ip, DEFAULT_HTTP_PORT, auto_mask, fixed_opt, cb) {
            Ok(srv) => {
                let url = srv.pairing_url();
                let tok = srv.session_token.clone();
                self.state.lan_qr = Some(encode_to_matrix(&url));
                self.state.lan_status = url;
                self.state.lan_token_input.set_text(&tok);
                self.state.lan_server = Some(srv);
                self.state.overlay = ActiveOverlay::LanSync;
            }
            Err(e) => {
                self.state.set_toast(format!("LAN Error: {e}"));
            }
        }
    }

    fn open_qr_overlay_for_text(&mut self, text: &str, source_card_id: Option<i64>) {
        if text.trim().is_empty() {
            return;
        }
        self.clear_qr_share_state();
        let mat = encode_to_matrix(text);
        self.state.qr_truncated = text.len() > 1000;
        self.state.qr_matrix = Some(mat);
        self.state.qr_text = text.to_string();
        self.state.qr_source_card_id = source_card_id;
        self.state.overlay = ActiveOverlay::CardQrCode;
    }

    fn resolve_lan_ip_for_share(&mut self) -> Option<String> {
        let ip = get_best_lan_ip();
        let t = ip.trim();
        if t.is_empty() || t == "127.0.0.1" || t == "::1" || t.eq_ignore_ascii_case("localhost") {
            let lang = self.state.lang().to_string();
            self.state.set_toast(tr(&lang, "QrErrNoLanIp"));
            return None;
        }
        Some(t.to_string())
    }

    fn open_qr_overlay_for_image(
        &mut self,
        image_path: &str,
        display_name: &str,
        ocr_text: &str,
        source_card_id: Option<i64>,
    ) {
        let lang = self.state.lang().to_string();
        let path = PathBuf::from(image_path.trim());
        let Ok(meta) = std::fs::metadata(&path) else {
            self.state.set_toast(tr(&lang, "QrErrImageMissing"));
            return;
        };
        if !meta.is_file() {
            self.state.set_toast(tr(&lang, "QrErrImageMissing"));
            return;
        }
        let Some(lan_ip) = self.resolve_lan_ip_for_share() else {
            return;
        };
        self.clear_qr_share_state();
        let label_name = if display_name.trim().is_empty() {
            path.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "image.png".to_string())
        } else {
            display_name.trim().to_string()
        };
        match QuickShareServer::start_image(lan_ip, path, label_name.clone(), ocr_text.to_string())
        {
            Ok(srv) => {
                let url = srv.share_url();
                let qr_res = encode_to_matrix_checked(&url);
                self.state.qr_share_server = Some(srv);
                self.state.qr_is_lan_share = true;
                self.state.qr_is_file_share = false;
                let short_n: String = label_name.chars().take(26).collect();
                self.state.qr_preview_label = tr_fmt2(
                    &lang,
                    "QrShareSummaryImageFmt",
                    short_n,
                    format_file_size(meta.len()),
                );
                self.state.qr_matrix = Some(qr_res.matrix);
                self.state.qr_text = url;
                self.state.qr_truncated = false;
                self.state.qr_source_card_id = source_card_id;
                self.state.overlay = ActiveOverlay::CardQrCode;
                self.state.focused = FocusedField::None;
            }
            Err(e) => {
                self.state
                    .set_toast(tr_fmt1(&lang, "QrErrShareStartFailed", e));
            }
        }
    }

    fn open_qr_overlay_for_files(&mut self, raw_paths: &str, source_card_id: Option<i64>) {
        let lang = self.state.lang().to_string();
        let mut files: Vec<SharedFileEntry> = Vec::new();
        let mut skipped_dirs = 0usize;
        let mut missing_count = 0usize;
        let mut truncated_count = 0usize;
        let mut seen = std::collections::HashSet::new();
        for (line_idx, line) in raw_paths.lines().enumerate() {
            if line_idx >= 2000 {
                truncated_count = truncated_count.saturating_add(1);
                break;
            }
            let trimmed = line.trim().trim_matches('"');
            if trimmed.is_empty() || !seen.insert(trimmed.to_string()) {
                continue;
            }
            if files.len() >= MAX_QUICK_SHARE_FILES {
                truncated_count += 1;
                continue;
            }
            let p = PathBuf::from(trimmed);
            match std::fs::metadata(&p) {
                Ok(m) if m.is_file() => {
                    let file_name = p
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "file".to_string());
                    files.push(SharedFileEntry {
                        path: p,
                        file_name,
                        size: m.len(),
                    });
                }
                Ok(m) if m.is_dir() => skipped_dirs += 1,
                _ => missing_count += 1,
            }
        }
        if files.is_empty() {
            self.state.set_toast(tr(&lang, "QrErrNoShareableFiles"));
            return;
        }
        let Some(lan_ip) = self.resolve_lan_ip_for_share() else {
            return;
        };
        let total_sz: u64 = files.iter().map(|f| f.size).sum();
        let file_cnt = files.len();
        let single_name: String = files[0].file_name.chars().take(26).collect();
        self.clear_qr_share_state();
        match QuickShareServer::start_files(
            lan_ip,
            files,
            skipped_dirs,
            missing_count,
            truncated_count,
        ) {
            Ok(srv) => {
                let url = srv.share_url();
                let qr_res = encode_to_matrix_checked(&url);
                self.state.qr_share_server = Some(srv);
                self.state.qr_is_lan_share = true;
                self.state.qr_is_file_share = true;
                self.state.qr_preview_label = if file_cnt == 1 {
                    tr_fmt2(
                        &lang,
                        "QrShareSummaryImageFmt",
                        single_name,
                        format_file_size(total_sz),
                    )
                } else {
                    tr_fmt2(
                        &lang,
                        "QrShareSummaryFilesFmt",
                        file_cnt,
                        format_file_size(total_sz),
                    )
                };
                self.state.qr_matrix = Some(qr_res.matrix);
                self.state.qr_text = url;
                self.state.qr_truncated = false;
                self.state.qr_source_card_id = source_card_id;
                self.state.overlay = ActiveOverlay::CardQrCode;
                self.state.focused = FocusedField::None;
            }
            Err(e) => {
                self.state
                    .set_toast(tr_fmt1(&lang, "QrErrShareStartFailed", e));
            }
        }
    }

    fn resolve_webdav_config(
        &self,
        use_modal_inputs: bool,
    ) -> Result<WebDavConnectionConfig, String> {
        let lang = self.state.lang();
        let s = &self.state.settings_mgr.settings;
        let url = if use_modal_inputs {
            self.state.webdav_url_input.text.trim().to_string()
        } else {
            s.webdav_url.trim().to_string()
        };
        let username = if use_modal_inputs {
            self.state.webdav_user_input.text.trim().to_string()
        } else {
            s.webdav_username.trim().to_string()
        };
        let parsed = parse_webdav_url(&url).map_err(|_| tr(lang, "WebDavErrInvalidUrl").to_string())?;
        if parsed.is_insecure_remote_http() {
            return Err(tr(lang, "WebDavErrInsecureHttp").to_string());
        }
        let password = if use_modal_inputs && !self.state.webdav_pass_input.text.is_empty() {
            self.state.webdav_pass_input.text.clone()
        } else {
            unprotect_secret(&s.webdav_password_protected).unwrap_or_default()
        };
        if username.is_empty() || password.is_empty() {
            return Err(tr(lang, "WebDavErrMissingCreds").to_string());
        }
        let e2e_password = if use_modal_inputs && !self.state.webdav_e2e_input.text.is_empty() {
            self.state.webdav_e2e_input.text.clone()
        } else {
            unprotect_secret(&s.webdav_e2e_password_protected).unwrap_or_default()
        };
        Ok(WebDavConnectionConfig {
            url,
            username,
            password,
            e2e_password,
        })
    }

    fn save_webdav_config_from_modal(&mut self) -> Result<(), String> {
        let lang = self.state.lang().to_string();
        let url = self.state.webdav_url_input.text.trim().to_string();
        let username = self.state.webdav_user_input.text.trim().to_string();
        let tag_filter = self.state.webdav_tag_filter_input.text.trim().to_string();
        if !url.is_empty() {
            let parsed = parse_webdav_url(&url)
                .map_err(|_| tr(&lang, "WebDavErrInvalidUrl").to_string())?;
            if parsed.is_insecure_remote_http() {
                return Err(tr(&lang, "WebDavErrInsecureHttp").to_string());
            }
        }
        let new_pass = self.state.webdav_pass_input.text.clone();
        let new_e2e = self.state.webdav_e2e_input.text.clone();
        {
            let s = &mut self.state.settings_mgr.settings;
            s.webdav_url = url;
            s.webdav_username = username;
            s.webdav_sync_tag_filter = tag_filter;
            if !new_pass.is_empty() {
                s.webdav_password_protected = protect_secret(&new_pass)?;
            }
            if !new_e2e.is_empty() {
                s.webdav_e2e_password_protected = protect_secret(&new_e2e)?;
            }
            s.webdav_enabled = !s.webdav_url.is_empty()
                && !s.webdav_username.is_empty()
                && !s.webdav_password_protected.is_empty();
        }
        self.save_settings();
        self.state.webdav_pass_input.clear();
        self.state.webdav_e2e_input.clear();
        self.state.webdav_has_saved_pass = !self
            .state
            .settings_mgr
            .settings
            .webdav_password_protected
            .is_empty();
        self.state.webdav_has_saved_e2e = !self
            .state
            .settings_mgr
            .settings
            .webdav_e2e_password_protected
            .is_empty();
        Ok(())
    }

    fn start_webdav_op(&mut self, kind: WebDavOpKind, use_modal_inputs: bool, silent: bool) {
        let lang = self.state.lang().to_string();
        if self.state.webdav_busy {
            if !silent {
                let msg = tr(&lang, "WebDavStatusBusy").to_string();
                self.state.webdav_status_msg = msg.clone();
                self.state.webdav_status_is_err = false;
                self.state.set_toast(msg);
            }
            return;
        }
        if find_executable_in_path("curl").is_none() {
            let msg = tr(&lang, "ToastLinuxCurlMissing").to_string();
            self.state.webdav_status_msg = msg.clone();
            self.state.webdav_status_is_err = true;
            if !silent {
                self.state.set_toast(msg);
            }
            return;
        }
        let cfg = match self.resolve_webdav_config(use_modal_inputs) {
            Ok(c) => c,
            Err(err_msg) => {
                self.state.webdav_status_msg = err_msg.clone();
                self.state.webdav_status_is_err = true;
                if !silent {
                    self.state.set_toast(err_msg);
                }
                return;
            }
        };
        let mut scope = WebDavSyncScope::from_settings(&self.state.settings_mgr.settings);
        if use_modal_inputs {
            scope.tag_filter = self.state.webdav_tag_filter_input.text.trim().to_string();
        }
        if kind != WebDavOpKind::Test && !scope.has_any_enabled() {
            let msg = tr(&lang, "WebDavErrScopeEmpty").to_string();
            self.state.webdav_status_msg = msg.clone();
            self.state.webdav_status_is_err = true;
            if !silent {
                self.state.set_toast(msg);
            }
            return;
        }
        self.state.webdav_busy = true;
        self.webdav_silent_op = silent;
        self.state.webdav_status_msg = tr(
            &lang,
            if kind == WebDavOpKind::Test {
                "WebDavStatusTesting"
            } else {
                "WebDavStatusBusy"
            },
        )
        .to_string();
        self.state.webdav_status_is_err = false;
        let settings_snap = self.state.settings_mgr.settings.clone();
        let db = Arc::clone(&self.state.db);
        let (tx, rx) = mpsc::channel();
        self.webdav_rx = Some(rx);
        let _ = std::thread::Builder::new()
            .name("copybox-webdav".to_string())
            .spawn(move || {
                let res = execute_webdav_sync(kind, &cfg, &scope, &settings_snap, &db);
                let _ = tx.send((kind, res));
            });
    }

    fn submit_backup_password(&mut self, use_password: bool) {
        if self.state.backup_pwd_busy {
            return;
        }
        let lang = self.state.lang().to_string();
        let path_str = self.state.backup_pwd_target_path.clone();
        if path_str.is_empty() {
            self.state.overlay = ActiveOverlay::None;
            self.state.focused = FocusedField::None;
            return;
        }
        let pwd = self.state.backup_pwd_input.text.trim().to_string();
        if use_password && pwd.is_empty() {
            self.state.set_toast(tr(&lang, "ToastBackupPwdRequired"));
            return;
        }
        let pwd_opt = if use_password { Some(pwd) } else { None };
        let path_buf = PathBuf::from(&path_str);
        let (tx, rx) = mpsc::channel();
        self.backup_rx = Some(rx);
        self.state.backup_pwd_busy = true;
        self.state.set_toast(tr(&lang, "ToastBackupWorking"));
        if self.state.backup_pwd_mode_export {
            let pkg_opt = build_backup_package(&self.state.settings_mgr, &self.state.db).ok();
            let encrypted = pwd_opt.is_some();
            std::thread::spawn(move || {
                let outcome = match pkg_opt {
                    Some(pkg) => {
                        match write_backup_package_to_file(&path_buf, &pkg, pwd_opt.as_deref()) {
                            Ok((tags, snips, _)) => BackupJobResult::ExportOk {
                                tags,
                                snips,
                                encrypted,
                            },
                            Err(_) => BackupJobResult::ExportErr,
                        }
                    }
                    None => BackupJobResult::ExportErr,
                };
                let _ = tx.send(outcome);
            });
        } else {
            std::thread::spawn(move || {
                let outcome = match read_and_decrypt_backup_package(&path_buf, pwd_opt.as_deref()) {
                    Ok(pkg) => BackupJobResult::ImportOk(pkg),
                    Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                        BackupJobResult::ImportWrongPwd
                    }
                    Err(_) => BackupJobResult::ImportInvalidFile,
                };
                let _ = tx.send(outcome);
            });
        }
    }

    fn open_card_context_menu(&mut self, item: &ClipboardItem, anchor: (f32, f32)) {
        let in_q = self.state.paste_queue.contains_card_id(item.id);
        let auto_m = self.state.settings_mgr.settings.auto_mask_sensitive_data;
        let rev = self.state.revealed_masks.contains(&item.id);
        self.popup_menu = Some(build_card_context_menu(
            item,
            anchor,
            in_q,
            auto_m,
            rev,
            self.state.lang(),
        ));
        self.dirty = true;
    }

    fn finish_snippet_with_values(
        &mut self,
        raw: &str,
        values: Option<&std::collections::HashMap<String, String>>,
        paste_after: bool,
    ) -> HostDirective {
        let clip_txt = self
            .clipboard
            .as_ref()
            .and_then(|c| c.get_text())
            .unwrap_or_default();
        let expanded = expand_macros(raw, Some(&clip_txt), values, self.state.lang());
        if self.copy_text_with_feedback(&expanded) && paste_after {
            let _ = self.trigger_paste_with_hint(false);
            if !self.state.is_pinned {
                return HostDirective {
                    hide: true,
                    ..HostDirective::default()
                };
            }
        }
        HostDirective::default()
    }

    fn execute_menu_action(&mut self, act: LinuxMenuAction, anchor: (f32, f32)) -> HostDirective {
        match act {
            LinuxMenuAction::CardCopy(id) => self.dispatch_action(UiAction::CardCopy(id)),
            LinuxMenuAction::CardPastePlain(id) => self.paste_card(id, true),
            LinuxMenuAction::CardEdit(id) => self.dispatch_action(UiAction::CardEdit(id)),
            LinuxMenuAction::CardRename(id) => self.dispatch_action(UiAction::CardRename(id)),
            LinuxMenuAction::CardOpenUrl(id) => self.dispatch_action(UiAction::CardOpenUrl(id)),
            LinuxMenuAction::CardOpenFile(id) => self.dispatch_action(UiAction::CardOpenFile(id)),
            LinuxMenuAction::CardRevealFile(id) => {
                self.dispatch_action(UiAction::CardRevealFile(id))
            }
            LinuxMenuAction::CardCopyFilePath(id) => {
                self.dispatch_action(UiAction::CardCopyFilePath(id))
            }
            LinuxMenuAction::CardFormatJson(id) => {
                if let Ok(Some(it)) = self.state.db.get_item_by_id(id) {
                    if let Some(pretty) = copybox_core::card_meta::try_format_json(&it.content) {
                        let _ = self.copy_text_with_feedback(&pretty);
                    } else {
                        let lang = self.state.lang().to_string();
                        self.state.set_toast(tr(&lang, "ToastJsonInvalid"));
                    }
                }
                HostDirective::default()
            }
            LinuxMenuAction::CardTransform(id, kind) => {
                if let Ok(Some(it)) = self.state.db.get_item_by_id(id) {
                    if let Some(out) = apply_text_transform(&it.content, kind) {
                        let _ = self.copy_text_with_feedback(&out);
                    }
                }
                HostDirective::default()
            }
            LinuxMenuAction::CardPinScreen(id) => self.dispatch_action(UiAction::CardPinScreen(id)),
            LinuxMenuAction::CardExtractOcr(id) => {
                self.dispatch_action(UiAction::CardExtractOcr(id))
            }
            LinuxMenuAction::CardToggleMask(id) => {
                self.dispatch_action(UiAction::CardToggleMask(id))
            }
            LinuxMenuAction::CardToggleQueue(id) => {
                if let Ok(Some(it)) = self.state.db.get_item_by_id(id) {
                    let added = self.state.paste_queue.toggle_card_by_id(it.clone());
                    let qlen = self.state.paste_queue.len();
                    let prev = copybox_core::queue::format_queue_preview(&it, true, 48);
                    if qlen == 0 {
                        self.pending_subwindows.push(SubWindowCommand::HideHud);
                    } else {
                        self.emit_hud(
                            if added {
                                HudTone::Collect
                            } else {
                                HudTone::Neutral
                            },
                            format!("粘贴队列 · {qlen}"),
                            prev,
                        );
                    }
                    play_pop_cue(&self.state.settings_mgr.settings);
                    self.dirty = true;
                }
                HostDirective::default()
            }
            LinuxMenuAction::CardTogglePin(id) => self.dispatch_action(UiAction::CardTogglePin(id)),
            LinuxMenuAction::CardSaveToSnippets(id) => {
                self.dispatch_action(UiAction::SaveCardToSnippets(id))
            }
            LinuxMenuAction::CardShowQrCode(id) => {
                self.dispatch_action(UiAction::ShowCardQrCode(id))
            }
            LinuxMenuAction::CardOpenAssignTag(id) => {
                if let Ok(Some(it)) = self.state.db.get_item_by_id(id) {
                    self.popup_menu = Some(build_assign_tag_menu(
                        id,
                        &it.custom_tag,
                        &self.state.custom_tags,
                        anchor,
                        self.state.lang(),
                    ));
                    self.dirty = true;
                }
                HostDirective::default()
            }
            LinuxMenuAction::CardAssignTag(id, tag) => {
                let _ = self.state.db.set_item_custom_tag(id, &tag);
                self.state.reload_all();
                play_pop_cue(&self.state.settings_mgr.settings);
                HostDirective::default()
            }
            LinuxMenuAction::CardClearTag(id) => {
                let _ = self.state.db.set_item_custom_tag(id, "");
                self.state.reload_all();
                HostDirective::default()
            }
            LinuxMenuAction::OpenNewTag => self.dispatch_action(UiAction::OpenAddTagOverlay),
            LinuxMenuAction::CardDelete(id) => self.dispatch_action(UiAction::CardDelete(id)),

            LinuxMenuAction::SnippetPaste(id) => self.dispatch_action(UiAction::SnippetPaste(id)),
            LinuxMenuAction::SnippetCopy(id) => self.dispatch_action(UiAction::SnippetCopy(id)),
            LinuxMenuAction::SnippetEdit(id) => {
                self.dispatch_action(UiAction::OpenEditSnippetOverlay(id))
            }
            LinuxMenuAction::SnippetPinScreen(id) => {
                self.dispatch_action(UiAction::SnippetPinScreen(id))
            }
            LinuxMenuAction::SnippetTogglePin(id) => {
                self.dispatch_action(UiAction::SnippetTogglePin(id))
            }
            LinuxMenuAction::SnippetMove(id, delta) => {
                self.dispatch_action(UiAction::SnippetMoveOrder(id, delta))
            }
            LinuxMenuAction::SnippetEnqueue(id) => {
                self.dispatch_action(UiAction::SnippetEnqueue(id))
            }
            LinuxMenuAction::SnippetShowQrCode(id) => {
                self.dispatch_action(UiAction::ShowSnippetQrCode(id))
            }
            LinuxMenuAction::SnippetDelete(id) => self.dispatch_action(UiAction::SnippetDelete(id)),

            LinuxMenuAction::SelectCategory(cat) => {
                self.dispatch_action(UiAction::SelectCategory(cat))
            }
            LinuxMenuAction::ToggleDensity => self.dispatch_action(UiAction::ToggleCompactListMode),
            LinuxMenuAction::ToggleMultiSelect => {
                self.dispatch_action(UiAction::ToggleMultiSelectMode)
            }
            LinuxMenuAction::ToggleExternalBatch => {
                self.dispatch_action(UiAction::ToggleExternalBatch)
            }
            LinuxMenuAction::ToggleScratchpad => self.dispatch_action(UiAction::ToggleScratchpad),
            LinuxMenuAction::TogglePause => self.dispatch_action(UiAction::TogglePauseMonitoring),
            LinuxMenuAction::ToggleManualDnd => self.dispatch_action(UiAction::ToggleManualDnd),
            LinuxMenuAction::OpenLanSync => self.dispatch_action(UiAction::ToggleLanOverlay),
            LinuxMenuAction::OpenManageCategories => {
                self.dispatch_action(UiAction::OpenManageCategoriesOverlay)
            }
            LinuxMenuAction::OpenManageToolbar => {
                self.dispatch_action(UiAction::OpenManageToolbarButtonsOverlay)
            }
            LinuxMenuAction::ExitMinimalMode => self.dispatch_action(UiAction::ToggleMinimalUiMode),
            LinuxMenuAction::OpenSettings => self.dispatch_action(UiAction::OpenSettings),
        }
    }

    fn spawn_quick_actions_refresh(&mut self) {
        let (tx, rx) = mpsc::channel();
        self.qa_rx = Some(rx);
        let _ = std::thread::Builder::new()
            .name("copybox-qa-refresh".to_string())
            .spawn(move || {
                let media = query_media_info();
                let (vol_f, vol_muted) = get_volume_and_mute();
                let brightness = get_brightness().map(|b| (b * 100.0).round() as i32);
                let _ = tx.send(QuickActionsSnapshot {
                    media,
                    volume: (vol_f * 100.0).round().clamp(0.0, 100.0) as i32,
                    vol_muted,
                    brightness,
                });
            });
    }

    pub fn dispatch_action(&mut self, action: UiAction) -> HostDirective {
        let pure = try_dispatch_pure_action(&mut self.state, &action);
        if pure.handled {
            if pure.save_settings {
                self.save_settings();
            }
            if pure.play_pop_cue {
                play_pop_cue(&self.state.settings_mgr.settings);
            }
            match action {
                UiAction::ClearQueue => {
                    self.pending_subwindows.push(SubWindowCommand::HideHud);
                }
                UiAction::MultiAddToQueue => {
                    let qlen = self.state.paste_queue.len();
                    if qlen > 0 {
                        self.emit_hud(
                            HudTone::Collect,
                            format!("已加入粘贴队列 · 共 {qlen} 条"),
                            "按队列快捷键依次粘贴".to_string(),
                        );
                    }
                }
                _ => {}
            }
            self.dirty = true;
            return HostDirective::default();
        }

        let mut dir = HostDirective::default();
        let lang = self.state.lang().to_string();
        match action {
            // Navigation & Chrome
            UiAction::SwitchTab(tab) => {
                self.state.sidebar_view = tab;
                if tab == SidebarView::Snippets && !self.state.snippets_loaded {
                    self.state.refresh_snippets();
                } else if tab == SidebarView::Actions {
                    self.spawn_quick_actions_refresh();
                }
            }
            UiAction::ToggleShowActionsModule => {
                let next = !self.state.settings_mgr.settings.enable_legacy_system_actions;
                self.state.settings_mgr.settings.enable_legacy_system_actions = next;
                self.state.settings_mgr.settings.show_actions_module = next;
                self.save_settings();
                if next {
                    self.spawn_quick_actions_refresh();
                } else if self.state.sidebar_view == SidebarView::Actions {
                    self.state.sidebar_view = SidebarView::Clipboard;
                }
            }
            UiAction::MediaPrev => {
                if !control_media(MediaAction::Previous) {
                    self.state.set_toast(tr(&lang, "ToastNeedMediaTool"));
                } else {
                    self.spawn_quick_actions_refresh();
                }
            }
            UiAction::MediaPlayPause => {
                if !control_media(MediaAction::TogglePlayPause) {
                    self.state.set_toast(tr(&lang, "ToastNeedMediaTool"));
                } else {
                    self.state.media.is_playing = !self.state.media.is_playing;
                    self.spawn_quick_actions_refresh();
                }
            }
            UiAction::MediaNext => {
                if !control_media(MediaAction::Next) {
                    self.state.set_toast(tr(&lang, "ToastNeedMediaTool"));
                } else {
                    self.spawn_quick_actions_refresh();
                }
            }
            UiAction::ToggleVolumeMute => {
                if let Some(muted) = toggle_volume_mute() {
                    self.state.vol_muted = muted;
                }
            }
            UiAction::SysToggleMicMute => {
                if let Some(muted) = toggle_mic_mute() {
                    self.state.set_toast(if muted {
                        "麦克风已静音"
                    } else {
                        "麦克风已取消静音"
                    });
                }
            }
            UiAction::SysOpenWifi => {
                if !open_wifi_settings() {
                    self.state.set_toast("未找到 Wi-Fi 设置面板");
                }
            }
            UiAction::SysOpenBluetooth => {
                if !open_bluetooth_settings() {
                    self.state.set_toast("未找到蓝牙设置面板");
                }
            }
            UiAction::SysOpenSettings => {
                if !open_system_settings() {
                    self.state.set_toast("未找到系统设置面板");
                }
            }
            UiAction::SysToggleWinTheme => {
                if let Some(is_dark) = toggle_system_theme() {
                    self.state.system_is_light_theme = !is_dark;
                    self.state.set_toast(if is_dark {
                        "已切换系统深色主题"
                    } else {
                        "已切换系统浅色主题"
                    });
                } else {
                    let _ = is_system_light_theme();
                    self.state.set_toast("当前桌面不支持自动切换系统主题");
                }
            }
            UiAction::SysOpenSnip => {
                if !trigger_screenshot() {
                    self.state.set_toast(tr(&lang, "ToastNeedScreenshotTool"));
                } else if !self.state.is_pinned {
                    dir.hide = true;
                }
            }
            UiAction::SetSidebarEdgeDelay(ms) => {
                self.state.settings_mgr.settings.sidebar_edge_delay_ms = ms.clamp(0, 1500);
                self.save_settings();
            }
            UiAction::SetMonitorStrategy(strat) => {
                self.state.settings_mgr.settings.monitor_strategy = strat.to_string();
                self.save_settings();
                dir.reconfigure_geometry = true;
            }
            UiAction::SetCursorAnchor(anchor) => {
                self.state.settings_mgr.settings.cursor_anchor = anchor.to_string();
                self.save_settings();
                dir.reconfigure_geometry = true;
            }
            UiAction::StartPickCursorCustomPos => {
                if self.clip_mode == LinuxClipboardMode::Wayland
                    && !self.state.capabilities.supports_arbitrary_positioning
                {
                    let is_en = lang.to_ascii_lowercase().starts_with("en");
                    self.state.set_toast(if is_en {
                        "Custom window position is not supported by this Wayland compositor"
                    } else {
                        "当前 Wayland 会话不支持自定义窗口呼出坐标"
                    });
                } else {
                    self.state.picking_cursor_custom_pos = true;
                    self.state.picking_cursor_pos_live = self.last_window_pos;
                }
            }
            UiAction::SaveCurrentAsCursorCustomPos | UiAction::ConfirmPickCursorCustomPos => {
                if self.clip_mode == LinuxClipboardMode::Wayland
                    && !self.state.capabilities.supports_arbitrary_positioning
                {
                    self.state.picking_cursor_custom_pos = false;
                    let is_en = lang.to_ascii_lowercase().starts_with("en");
                    self.state.set_toast(if is_en {
                        "Custom window position is not supported by this Wayland compositor"
                    } else {
                        "当前 Wayland 会话不支持自定义窗口呼出坐标"
                    });
                } else {
                    let (x, y) = self.last_window_pos;
                    let s = &mut self.state.settings_mgr.settings;
                    s.cursor_anchor = "CustomPosition".to_string();
                    s.cursor_custom_x = Some(x);
                    s.cursor_custom_y = Some(y);
                    self.state.picking_cursor_custom_pos = false;
                    self.save_settings();
                    self.state.set_toast(tr_fmt2(
                        &lang,
                        "ToastCursorCustomPosSaved",
                        x.to_string(),
                        y.to_string(),
                    ));
                }
            }
            UiAction::ClearSettingsSearch => {
                self.state.settings_search_input.clear();
                self.state.settings_scroll_y = 0.0;
            }
            UiAction::JumpSettingsSection(idx) => {
                if !self.state.settings_search_input.text.is_empty() {
                    self.state.settings_search_input.clear();
                }
                self.state.settings_active_tab = idx.min(5);
                self.state.settings_scroll_y = 0.0;
            }
            UiAction::SettingsHelpTip(_) => {}
            UiAction::SetCustomFontFamily(fam) => {
                self.font_input_dirty_at = None;
                let clean = copybox_core::models::AppSettings::sanitize_font_family(fam);
                self.state.settings_mgr.settings.custom_font_family = clean.clone();
                self.state.custom_font_input.set_text(clean);
                self.save_settings();
                self.sync_font_scales();
                self.state.invalidate_minimal_layout();
            }
            UiAction::SetFallbackFontFamily(fam) => {
                self.font_input_dirty_at = None;
                let clean = copybox_core::models::AppSettings::sanitize_font_family(fam);
                self.state.settings_mgr.settings.fallback_font_family = clean.clone();
                self.state.fallback_font_input.set_text(clean);
                self.save_settings();
                self.sync_font_scales();
                self.state.invalidate_minimal_layout();
            }
            UiAction::SliderSidebarHideDelay => {
                // Handled continuously during pointer drag
            }
            UiAction::SetSidebarHideDelay(ms) => {
                self.state.settings_mgr.settings.sidebar_hide_delay_ms = ms.clamp(0, 2000);
                self.save_settings();
            }
            UiAction::ToggleMoveToTopAfterPaste => {
                self.state.settings_mgr.settings.move_to_top_after_paste =
                    !self.state.settings_mgr.settings.move_to_top_after_paste;
                self.save_settings();
            }
            UiAction::TogglePreferTextCaret => {
                self.state.settings_mgr.settings.prefer_text_caret =
                    !self.state.settings_mgr.settings.prefer_text_caret;
                self.save_settings();
            }
            UiAction::SnippetToggleMask(id) => {
                if !self.state.revealed_snippet_masks.remove(&id) {
                    self.state.revealed_snippet_masks.insert(id);
                }
            }
            UiAction::EditSnippetToggleSensitive => {
                self.state.edit_snippet_is_sensitive = !self.state.edit_snippet_is_sensitive;
            }
            UiAction::SwitchStartupToTaskScheduler | UiAction::SwitchStartupToRegistry => {
                let ok = set_start_with_linux(true);
                self.state.settings_mgr.settings.start_with_windows = ok;
                self.save_settings();
            }
            UiAction::RestartAsAdmin => {
                // Not applicable on Linux desktop sessions; safe no-op
            }
            UiAction::SetMainHotkey(mods, key) => {
                self.state.recording_hotkey = None;
                set_binding(
                    &mut self.state.settings_mgr.settings,
                    HotkeyAction::ToggleWindow,
                    &format!("{mods}+{key}"),
                );
                self.save_settings();
                dir.rebind_hotkeys = true;
                self.refresh_tray_tooltip();
            }
            UiAction::SetExternalBatchMode(mode) => {
                self.state.settings_mgr.settings.external_batch_mode = mode.to_string();
                self.save_settings();
            }
            UiAction::ToggleShowTrayIcon => {
                let next_mode = if self.state.settings_mgr.settings.effective_tray_icon_mode()
                    == "Hide"
                {
                    "Always"
                } else {
                    "Hide"
                };
                self.state.settings_mgr.settings.set_tray_icon_mode(next_mode);
                self.save_settings();
                self.ensure_tray_for_mode(next_mode);
            }
            UiAction::CancelPickCursorCustomPos => {
                self.state.picking_cursor_custom_pos = false;
            }
            UiAction::OpenSettings => {
                if self.uses_wide_layout() {
                    self.state.overlay = ActiveOverlay::CenteredSettings;
                } else {
                    self.state.sidebar_view = SidebarView::Settings;
                }
                self.state.refresh_startup_diagnostics();
                self.state.refresh_linux_env_diagnostics();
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
            UiAction::ToggleLanOverlay => self.toggle_lan_server(),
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
                if f != self.state.focused
                    && matches!(
                        self.state.focused,
                        FocusedField::CustomFontFamily | FocusedField::FallbackFontFamily
                    )
                {
                    self.flush_pending_font_input();
                }
                self.state.focused = f;
            }
            UiAction::SelectCategory(cat) => {
                self.state.active_category = cat;
                self.state.list_scroll_y = 0.0;
                self.state.refresh_cards();
            }

            // Scratchpad & External batch
            UiAction::ToggleScratchpad => {
                self.state.scratchpad_expanded = !self.state.scratchpad_expanded;
                if self.state.scratchpad_expanded {
                    self.state.scratchpad_input.set_text(
                        self.state.settings_mgr.settings.scratchpad_content.clone(),
                    );
                    self.state.focused = FocusedField::Scratchpad;
                }
            }
            UiAction::CopyScratchpad => {
                let txt = self.state.scratchpad_input.text.clone();
                if !txt.is_empty() {
                    let _ = self.copy_text_with_feedback(&txt);
                }
            }
            UiAction::ToggleExternalBatch => {
                if self.state.external_batch_active {
                    self.state.external_batch_active = false;
                } else {
                    self.state.external_batch_active = true;
                    self.state.external_batch_items.clear();
                }
                self.refresh_tray_tooltip();
            }
            UiAction::ExternalBatchToggleMode => {
                let next = if self
                    .state
                    .settings_mgr
                    .settings
                    .external_batch_mode
                    .eq_ignore_ascii_case("Queue")
                {
                    "Merge"
                } else {
                    "Queue"
                };
                self.state.settings_mgr.settings.external_batch_mode = next.to_string();
                self.save_settings();
            }
            UiAction::ExternalBatchUndoLast => {
                let _ = self.state.external_batch_items.pop();
                self.refresh_tray_tooltip();
            }
            UiAction::ExternalBatchCopyMerged => {
                let sep = self.state.settings_mgr.settings.multi_copy_separator.clone();
                let merged = self
                    .state
                    .external_batch_items
                    .iter()
                    .map(|i| i.content.as_str())
                    .collect::<Vec<_>>()
                    .join(&sep);
                if !merged.is_empty() {
                    let _ = self.copy_text_with_feedback(&merged);
                }
                self.state.external_batch_active = false;
                self.state.external_batch_items.clear();
                self.refresh_tray_tooltip();
            }
            UiAction::ExternalBatchQueue => {
                let items = std::mem::take(&mut self.state.external_batch_items);
                for it in items {
                    self.state.paste_queue.push_back(it);
                }
                self.state.external_batch_active = false;
                self.refresh_tray_tooltip();
            }
            UiAction::ExternalBatchStop => {
                self.state.external_batch_active = false;
                self.state.external_batch_items.clear();
                self.refresh_tray_tooltip();
            }

            // Clipboard Cards
            UiAction::SelectCard(idx) => {
                self.state.selected_index = idx;
                if let Some(item) = self.state.cards.get(idx).cloned() {
                    if self.state.multi_select_mode {
                        self.last_click_card = None;
                        if let Some(pos) = self
                            .state
                            .selected_card_ids
                            .iter()
                            .position(|&sid| sid == item.id)
                        {
                            self.state.selected_card_ids.remove(pos);
                        } else {
                            self.state.selected_card_ids.push(item.id);
                        }
                        return HostDirective::default();
                    }
                    let is_double = self.last_click_card.is_some_and(|(lid, at)| {
                        lid == item.id && at.elapsed() < Duration::from_millis(380)
                    });
                    if self.state.settings_mgr.settings.single_click_paste {
                        self.last_click_card = None;
                        return self.paste_card(item.id, false);
                    }
                    if is_double {
                        self.last_click_card = None;
                        if self
                            .state
                            .settings_mgr
                            .settings
                            .double_click_action
                            .eq_ignore_ascii_case("PasteAndHide")
                        {
                            return self.paste_card(item.id, false);
                        }
                        self.copy_card(item.id, false);
                    } else {
                        self.last_click_card = Some((item.id, Instant::now()));
                        self.copy_card(item.id, false);
                    }
                }
            }
            UiAction::CardCopy(id) => {
                self.copy_card(id, false);
            }
            UiAction::CardTogglePin(id) => {
                let _ = self.state.db.toggle_pin(id);
                self.state.reload_all();
                play_pop_cue(&self.state.settings_mgr.settings);
            }
            UiAction::CardDelete(id) => {
                return self.request_delete_card(id);
            }
            UiAction::CardExtractOcr(id) => {
                if !is_tesseract_available() {
                    self.state.set_toast(tr(&lang, "ToastNeedOcrTool"));
                } else if let Ok(Some(it)) = self.state.db.get_item_by_id(id) {
                    let img_dir = self.state.settings_mgr.storage_dir().join("images");
                    let path = if PathBuf::from(&it.content).is_absolute() {
                        PathBuf::from(&it.content)
                    } else {
                        img_dir.join(&it.content)
                    };
                    self.spawn_single_ocr(id, path, false);
                }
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
                    let _ = self.copy_text_with_feedback(&it.content);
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
            UiAction::CardRename(id) => {
                if let Ok(Some(it)) = self.state.db.get_item_by_id(id) {
                    self.state.rename_card_id = Some(id);
                    self.state.rename_card_input.set_text(it.summary);
                    self.state.overlay = ActiveOverlay::RenameCard;
                    self.state.focused = FocusedField::RenameCardInput;
                }
            }
            UiAction::RenameCardSave => self.save_renamed_card(false),
            UiAction::RenameCardClear => self.save_renamed_card(true),
            UiAction::EditCardSave => return self.save_edited_card(false, false),
            UiAction::EditCardSaveAsNew => return self.save_edited_card(true, false),
            UiAction::EditCardSaveAndPaste => return self.save_edited_card(false, true),
            UiAction::EditCardFormatJson => {
                if self.state.edit_body_input.apply_format_json() {
                    self.state.edit_card_is_code = true;
                } else {
                    self.state.set_toast(tr(&lang, "ToastJsonInvalid"));
                }
            }
            UiAction::EditCardStripBlanks => {
                let _ = self.state.edit_body_input.apply_strip_blank_lines();
            }
            UiAction::EditCardTrimLines => {
                let _ = self.state.edit_body_input.apply_trim_lines();
            }
            UiAction::EditCardRestore => {
                let orig = self.state.edit_orig_content.clone();
                let sum = self.state.edit_orig_summary.clone();
                let _ = self.state.edit_body_input.restore_text(&orig);
                self.state.edit_summary_input.set_text(sum);
            }
            UiAction::ShowCardQrCode(id) => {
                if let Ok(Some(it)) = self.state.db.get_item_by_id(id) {
                    if it.is_image() {
                        let title = if it.summary.trim().is_empty() {
                            it.default_auto_summary()
                        } else {
                            it.summary.trim().to_string()
                        };
                        self.open_qr_overlay_for_image(&it.full_image_path, &title, &it.ocr_text, Some(id));
                    } else if it.is_file() {
                        self.open_qr_overlay_for_files(&it.content, Some(id));
                    } else {
                        self.open_qr_overlay_for_text(&it.content, Some(id));
                    }
                }
            }

            // Snippets & Favorites Workbench
            UiAction::OpenNewSnippetOverlay => {
                self.state.edit_snippet_id = None;
                self.state.edit_snippet_title.clear();
                self.state.edit_snippet_folder.clear();
                self.state.edit_snippet_alias.clear();
                self.state.edit_snippet_is_sensitive = false;
                self.state.edit_body_input.clear_and_shrink();
                self.state.overlay = ActiveOverlay::EditSnippet;
                self.state.focused = FocusedField::EditCardBody;
            }
            UiAction::OpenEditSnippetOverlay(id) => {
                if let Ok(Some(sn)) = self.state.db.get_snippet_by_id(id) {
                    self.state.edit_snippet_id = Some(id);
                    self.state.edit_snippet_title.set_text(sn.title);
                    self.state.edit_snippet_folder.set_text(sn.folder);
                    self.state.edit_snippet_alias.set_text(sn.shortcut_alias);
                    self.state.edit_snippet_is_sensitive = sn.is_sensitive;
                    self.state.edit_body_input.set_text(sn.content);
                    self.state.overlay = ActiveOverlay::EditSnippet;
                    self.state.focused = FocusedField::EditCardBody;
                }
            }
            UiAction::SaveCardToSnippets(id) => {
                if let Ok(Some(it)) = self.state.db.get_item_by_id(id) {
                    self.state.edit_snippet_id = None;
                    self.state.edit_snippet_title.set_text(it.summary);
                    self.state.edit_snippet_folder.clear();
                    self.state.edit_snippet_alias.clear();
                    self.state.edit_snippet_is_sensitive = inspect_if_sensitive(&it.content).is_some();
                    self.state.edit_body_input.set_text(it.content);
                    self.state.overlay = ActiveOverlay::EditSnippet;
                    self.state.focused = FocusedField::SnippetTitle;
                }
            }
            UiAction::SeedStarterSnippets => {
                let _ = self.state.db.insert_starter_snippets(&lang);
                self.state.refresh_snippets();
                self.sync_input_hook_config();
                play_pop_cue(&self.state.settings_mgr.settings);
            }
            UiAction::SnippetActivate(id) | UiAction::SnippetPaste(id) => {
                if let Some(sn) = self
                    .state
                    .snippets
                    .iter()
                    .find(|s| s.id == id)
                    .cloned()
                    .or_else(|| self.state.db.get_snippet_by_id(id).ok().flatten())
                {
                    if has_input_prompts(&sn.content) {
                        let prompts = extract_input_prompts(&sn.content);
                        self.template_modal = Some(TemplateInputModal::new(
                            sn.id,
                            true,
                            sn.content,
                            prompts,
                        ));
                    } else {
                        return self.finish_snippet_with_values(&sn.content, None, true);
                    }
                }
            }
            UiAction::SnippetCopy(id) => {
                if let Some(sn) = self
                    .state
                    .snippets
                    .iter()
                    .find(|s| s.id == id)
                    .cloned()
                    .or_else(|| self.state.db.get_snippet_by_id(id).ok().flatten())
                {
                    if has_input_prompts(&sn.content) {
                        let prompts = extract_input_prompts(&sn.content);
                        self.template_modal = Some(TemplateInputModal::new(
                            sn.id,
                            false,
                            sn.content,
                            prompts,
                        ));
                    } else {
                        return self.finish_snippet_with_values(&sn.content, None, false);
                    }
                }
            }
            UiAction::CardPinScreen(id) => {
                if let Ok(Some(it)) = self.state.db.get_item_by_id(id) {
                    let rev = self.state.revealed_masks.contains(&id);
                    if let Some(spec) = PinCardSpec::from_item_with_system(
                        &it,
                        &self.state.settings_mgr.storage_dir(),
                        &self.state.settings_mgr.settings,
                        rev,
                        self.state.system_is_light_theme,
                    ) {
                        self.pending_subwindows.push(SubWindowCommand::PinCard(spec));
                        play_pop_cue(&self.state.settings_mgr.settings);
                    }
                }
            }
            UiAction::SnippetPinScreen(id) => {
                if let Ok(Some(sn)) = self.state.db.get_snippet_by_id(id) {
                    if let Some(spec) = PinCardSpec::from_snippet_with_system(
                        &sn,
                        &self.state.settings_mgr.settings,
                        self.state.system_is_light_theme,
                    ) {
                        self.pending_subwindows.push(SubWindowCommand::PinCard(spec));
                        play_pop_cue(&self.state.settings_mgr.settings);
                    }
                }
            }
            UiAction::CardContextMenu(id) | UiAction::PinnedFavContextMenu(id) => {
                if let Ok(Some(it)) = self.state.db.get_item_by_id(id) {
                    let anchor = self.hover_dip.unwrap_or((100.0, 120.0));
                    self.open_card_context_menu(&it, anchor);
                }
            }
            UiAction::CardAssignTagMenu(id) => {
                if let Ok(Some(it)) = self.state.db.get_item_by_id(id) {
                    let anchor = self.hover_dip.unwrap_or((100.0, 120.0));
                    self.popup_menu = Some(build_assign_tag_menu(
                        id,
                        &it.custom_tag,
                        &self.state.custom_tags,
                        anchor,
                        self.state.lang(),
                    ));
                }
            }
            UiAction::SnippetContextMenu(id) => {
                if let Ok(Some(sn)) = self.state.db.get_snippet_by_id(id) {
                    let anchor = self.hover_dip.unwrap_or((100.0, 120.0));
                    self.popup_menu = Some(build_snippet_context_menu(
                        &sn,
                        anchor,
                        self.state.lang(),
                    ));
                }
            }
            UiAction::OpenMinimalTagFilterMenu => {
                let anchor = self.hover_dip.unwrap_or((44.0, 120.0));
                self.popup_menu = Some(build_minimal_tag_menu(&self.state, anchor));
            }
            UiAction::OpenMinimalQuickToolsMenu => {
                let anchor = self.hover_dip.unwrap_or((44.0, 320.0));
                self.popup_menu = Some(build_minimal_tools_menu(&self.state, anchor));
            }
            UiAction::ToggleQueueHud => {
                self.state.settings_mgr.settings.enable_queue_hud =
                    !self.state.settings_mgr.settings.enable_queue_hud;
                self.save_settings();
                if !self.state.settings_mgr.settings.enable_queue_hud {
                    self.pending_subwindows.push(SubWindowCommand::HideHud);
                }
            }
            UiAction::ToggleQueueHudPersistent => {
                self.state.settings_mgr.settings.queue_hud_persistent =
                    !self.state.settings_mgr.settings.queue_hud_persistent;
                self.save_settings();
            }
            UiAction::SetDoubleClickAction(a) => {
                self.state.settings_mgr.settings.double_click_action = a.to_string();
                self.save_settings();
            }
            UiAction::ToggleFollowAppDir => {
                self.state.settings_mgr.settings.follow_app_directory =
                    !self.state.settings_mgr.settings.follow_app_directory;
                self.save_settings();
            }
            UiAction::SnippetTogglePin(id) => {
                let _ = self.state.db.toggle_snippet_pin(id);
                self.state.refresh_snippets();
            }
            UiAction::SnippetMoveOrder(id, delta) => {
                let _ = self.state.db.move_snippet_order(id, delta);
                self.state.refresh_snippets();
            }
            UiAction::SnippetEnqueue(id) => {
                if let Some(sn) = self
                    .state
                    .snippets
                    .iter()
                    .find(|s| s.id == id)
                    .cloned()
                    .or_else(|| self.state.db.get_snippet_by_id(id).ok().flatten())
                {
                    for step in sn.queue_steps() {
                        let mut it = ClipboardItem::default();
                        it.item_type = "Text".to_string();
                        it.content = self.expand_snippet_text(&step);
                        it.summary = it.default_auto_summary();
                        it.source_app = "Snippet".to_string();
                        self.state.paste_queue.push_back(it);
                    }
                    play_pop_cue(&self.state.settings_mgr.settings);
                }
            }
            UiAction::SnippetInsertMacro(token) => {
                let _ = self.state.edit_body_input.insert_str(token);
                self.state.focused = FocusedField::EditCardBody;
            }
            UiAction::SnippetSave => return self.save_snippet_from_modal(false),
            UiAction::SnippetSaveAndPaste => return self.save_snippet_from_modal(true),
            UiAction::SnippetDelete(id) => {
                if let Some(sn) = self.state.snippets.iter().find(|s| s.id == id).cloned() {
                    self.state.pending_delete_confirm = Some(PendingDeleteConfirm::Snippet {
                        id,
                        title: if sn.title.trim().is_empty() {
                            sn.content.chars().take(40).collect()
                        } else {
                            sn.title
                        },
                    });
                    self.state.overlay = ActiveOverlay::ConfirmDelete;
                }
            }
            UiAction::ShowSnippetQrCode(id) => {
                if let Ok(Some(sn)) = self.state.db.get_snippet_by_id(id) {
                    if sn.is_image() {
                        self.open_qr_overlay_for_image(&sn.full_image_path, &sn.title, "", None);
                    } else if sn.is_file() {
                        self.open_qr_overlay_for_files(&sn.content, None);
                    } else {
                        let txt = if sn.is_queue_group() {
                            sn.queue_steps().join("\n")
                        } else {
                            sn.content
                        };
                        self.open_qr_overlay_for_text(&txt, None);
                    }
                }
            }
            UiAction::QrCopyContent => {
                let txt = self.state.qr_text.clone();
                if !txt.is_empty() {
                    let _ = self.copy_text_with_feedback(&txt);
                }
            }
            UiAction::PinnedFavActivate(id) | UiAction::LinkedClipActivate(id) => {
                if self.state.settings_mgr.settings.single_click_paste {
                    return self.paste_card(id, false);
                }
                self.copy_card(id, false);
            }
            UiAction::PinnedFavCopy(id) => {
                self.copy_card(id, false);
            }
            UiAction::PinnedFavUnpin(id) => {
                let _ = self.state.db.toggle_pin(id);
                self.state.reload_all();
            }
            UiAction::JumpLinkedSnippets => {
                let q = self.state.search_input.text.clone();
                self.state.snippet_search_input.set_text(&q);
                self.state.snippet_filter = "all".to_string();
                self.state.snippet_scroll_y = 0.0;
                self.state.sidebar_view = SidebarView::Snippets;
                self.state.focused = FocusedField::None;
                self.state.refresh_snippets();
            }

            // Overlays, Tags, Actions, Rules, Categories, Toolbar
            UiAction::OverlayCancel => {
                let was_webdav = self.state.overlay == ActiveOverlay::WebDavSync;
                self.state.webdav_pass_input.clear();
                self.state.webdav_e2e_input.clear();
                if was_webdav && std::mem::take(&mut self.state.webdav_return_to_centered_settings) {
                    self.state.overlay = ActiveOverlay::CenteredSettings;
                } else {
                    self.state.webdav_return_to_centered_settings = false;
                    self.state.overlay = ActiveOverlay::None;
                }
                self.state.focused = FocusedField::None;
                self.state.pending_delete_confirm = None;
                self.state.edit_card_id = None;
                self.state.edit_snippet_id = None;
                self.state.rename_card_id = None;
                self.state.edit_auto_rule_idx = None;
                self.state.edit_cat_target_id = None;
                self.state.backup_pwd_input.clear();
                self.state.backup_pwd_target_path.clear();
                self.state.backup_pwd_busy = false;
                self.clear_qr_share_state();
            }
            UiAction::OpenAddTagOverlay => {
                self.state.add_tag_name.clear();
                self.state.add_tag_icon.clear();
                self.state.add_tag_template.clear();
                self.state.overlay = ActiveOverlay::AddTag;
                self.state.focused = FocusedField::AddTagName;
            }
            UiAction::AddTagSave => {
                let name = self.state.add_tag_name.text.trim().to_string();
                let icon = self.state.add_tag_icon.text.trim().to_string();
                let tpl = self.state.add_tag_template.text.trim().to_string();
                if !name.is_empty() {
                    let _ = self.state.db.add_custom_tag(&name, &icon);
                    if !tpl.is_empty() {
                        let mut it = ClipboardItem::default();
                        it.item_type = "Text".to_string();
                        it.content = tpl.clone();
                        it.summary = tpl.chars().take(60).collect();
                        it.source_app = "Template".to_string();
                        it.custom_tag = name;
                        it.char_count = tpl.chars().count() as i64;
                        it.sha256 = sha256_hex(tpl.as_bytes());
                        let _ = self.state.db.insert_item(&mut it);
                    }
                    self.state.reload_all();
                }
                self.state.overlay = ActiveOverlay::None;
                self.state.focused = FocusedField::None;
            }
            UiAction::OpenAddActionOverlay => {
                self.state.add_action_name.clear();
                self.state.add_action_cmd.clear();
                self.state.add_action_hotkey.clear();
                self.state.add_action_activate = false;
                self.state.overlay = ActiveOverlay::AddAction;
                self.state.focused = FocusedField::AddActionName;
            }
            UiAction::AddActionToggleActivate => {
                self.state.add_action_activate = !self.state.add_action_activate;
            }
            UiAction::AddActionSave => {
                let name = self.state.add_action_name.text.trim().to_string();
                let cmd = self.state.add_action_cmd.text.trim().to_string();
                let hk = self.state.add_action_hotkey.text.trim().to_string();
                if !name.is_empty() && !cmd.is_empty() {
                    let mut item = CustomActionItem::default();
                    item.name = name;
                    item.command_or_path = cmd;
                    item.hotkey = hk;
                    item.activate_existing_instance = self.state.add_action_activate;
                    self.state.settings_mgr.settings.custom_actions.push(item);
                    self.save_settings();
                    dir.rebind_hotkeys = true;
                }
                self.state.overlay = ActiveOverlay::None;
                self.state.focused = FocusedField::None;
            }
            UiAction::DeleteCustomAction(idx) => {
                if idx < self.state.settings_mgr.settings.custom_actions.len() {
                    self.state.settings_mgr.settings.custom_actions.remove(idx);
                    self.save_settings();
                    dir.rebind_hotkeys = true;
                }
            }
            UiAction::OpenAddAutoRuleOverlay => {
                self.state.edit_auto_rule_idx = None;
                self.state.add_rule_name.clear();
                self.state.add_rule_proc.clear();
                self.state.add_rule_keyword.clear();
                self.state.add_rule_tag.clear();
                self.state.add_rule_regex = false;
                self.state.add_rule_clean_url = false;
                self.state.add_rule_pin = false;
                self.state.overlay = ActiveOverlay::AddAutoRule;
                self.state.focused = FocusedField::RuleName;
            }
            UiAction::OpenEditAutoRuleOverlay(idx) => {
                if let Some(r) = self
                    .state
                    .settings_mgr
                    .settings
                    .custom_auto_rules
                    .get(idx)
                    .cloned()
                {
                    self.state.edit_auto_rule_idx = Some(idx);
                    self.state.add_rule_name.set_text(r.name);
                    self.state.add_rule_proc.set_text(r.match_process);
                    self.state.add_rule_keyword.set_text(r.match_keyword);
                    self.state.add_rule_tag.set_text(r.action_tag);
                    self.state.add_rule_regex = r.is_regex;
                    self.state.add_rule_clean_url = r.action_clean_url;
                    self.state.add_rule_pin = r.action_pin;
                    self.state.overlay = ActiveOverlay::AddAutoRule;
                    self.state.focused = FocusedField::RuleName;
                }
            }
            UiAction::RuleToggleRegex => {
                self.state.add_rule_regex = !self.state.add_rule_regex;
            }
            UiAction::RuleToggleCleanUrl => {
                self.state.add_rule_clean_url = !self.state.add_rule_clean_url;
            }
            UiAction::RuleTogglePin => {
                self.state.add_rule_pin = !self.state.add_rule_pin;
            }
            UiAction::RuleSave => {
                let kw = self.state.add_rule_keyword.text.trim().to_string();
                if self.state.add_rule_regex && !kw.is_empty() && validate_rule_regex(&kw).is_err() {
                    self.state.set_toast(tr(&lang, "ToastRuleInvalidRegex"));
                    self.dirty = true;
                    return HostDirective::default();
                }
                let rule = AutoRuleItem {
                    enabled: true,
                    name: self.state.add_rule_name.text.trim().to_string(),
                    match_process: self.state.add_rule_proc.text.trim().to_string(),
                    match_keyword: kw,
                    is_regex: self.state.add_rule_regex,
                    action_clean_url: self.state.add_rule_clean_url,
                    action_tag: self.state.add_rule_tag.text.trim().to_string(),
                    action_pin: self.state.add_rule_pin,
                    ..AutoRuleItem::default()
                };
                if let Some(idx) = self.state.edit_auto_rule_idx.take() {
                    if let Some(slot) = self
                        .state
                        .settings_mgr
                        .settings
                        .custom_auto_rules
                        .get_mut(idx)
                    {
                        let orig_id = slot.id.clone();
                        let orig_enabled = slot.enabled;
                        *slot = rule;
                        slot.id = orig_id;
                        slot.enabled = orig_enabled;
                    }
                } else {
                    self.state
                        .settings_mgr
                        .settings
                        .custom_auto_rules
                        .push(rule);
                }
                self.save_settings();
                self.state.overlay = if self.uses_wide_layout() {
                    ActiveOverlay::CenteredSettings
                } else {
                    ActiveOverlay::None
                };
                self.state.focused = FocusedField::None;
            }
            UiAction::ToggleAutoRuleEnabled(idx) => {
                if let Some(r) = self
                    .state
                    .settings_mgr
                    .settings
                    .custom_auto_rules
                    .get_mut(idx)
                {
                    r.enabled = !r.enabled;
                    self.save_settings();
                }
            }
            UiAction::DeleteAutoRule(idx) => {
                if idx < self.state.settings_mgr.settings.custom_auto_rules.len() {
                    self.state
                        .settings_mgr
                        .settings
                        .custom_auto_rules
                        .remove(idx);
                    self.save_settings();
                }
            }
            UiAction::OpenManageToolbarButtonsOverlay => {
                self.state.manage_modal_scroll_y = 0.0;
                self.state.overlay = ActiveOverlay::ManageToolbarButtons;
                self.state.focused = FocusedField::None;
            }
            UiAction::ToggleSearchToolbarButton(id) => {
                self.state
                    .settings_mgr
                    .settings
                    .toggle_search_toolbar_button(id);
                self.save_settings();
            }
            UiAction::MoveSearchToolbarButton(id, delta) => {
                if self
                    .state
                    .settings_mgr
                    .settings
                    .move_search_toolbar_button(id, delta)
                {
                    self.save_settings();
                }
            }
            UiAction::ResetSearchToolbarButtons => {
                self.state
                    .settings_mgr
                    .settings
                    .reset_search_toolbar_buttons();
                self.save_settings();
                self.state.set_toast(tr(&lang, "ToastCustomizeReset"));
            }
            UiAction::OpenManageCategoriesOverlay => {
                self.state.manage_modal_scroll_y = 0.0;
                self.state.overlay = ActiveOverlay::ManageCategories;
                self.state.focused = FocusedField::None;
            }
            UiAction::ToggleVisibleCategory(id) => {
                self.state
                    .settings_mgr
                    .settings
                    .toggle_visible_category(&id);
                self.save_settings();
            }
            UiAction::ToggleMinimalRailCategory(id) => {
                self.state
                    .settings_mgr
                    .settings
                    .toggle_minimal_rail_category(&id);
                self.save_settings();
            }
            UiAction::MoveVisibleCategory(id, delta) => {
                if self
                    .state
                    .settings_mgr
                    .settings
                    .move_visible_category(&id, delta)
                {
                    self.save_settings();
                }
            }
            UiAction::OpenAddCategoryOverlay => {
                self.state.edit_cat_target_id = None;
                self.state.edit_cat_is_builtin = false;
                self.state.edit_cat_return_to_manage =
                    self.state.overlay == ActiveOverlay::ManageCategories;
                self.state.edit_cat_name.clear();
                self.state.edit_cat_base_type = "all".to_string();
                self.state.edit_cat_keywords.clear();
                self.state.edit_cat_apps.clear();
                self.state.edit_cat_tag.clear();
                self.state.overlay = ActiveOverlay::EditCategory;
                self.state.focused = FocusedField::CategoryName;
            }
            UiAction::OpenEditCategoryOverlay(id) => {
                self.state.edit_cat_return_to_manage =
                    self.state.overlay == ActiveOverlay::ManageCategories;
                if id.starts_with(CUSTOM_CATEGORY_PREFIX) {
                    if let Some(cat) = self
                        .state
                        .settings_mgr
                        .settings
                        .custom_categories
                        .iter()
                        .find(|c| c.id == id)
                        .cloned()
                    {
                        self.state.edit_cat_target_id = Some(cat.id);
                        self.state.edit_cat_is_builtin = false;
                        self.state.edit_cat_name.set_text(cat.name);
                        self.state.edit_cat_base_type = cat.base_type;
                        self.state.edit_cat_keywords.set_text(cat.match_keywords);
                        self.state.edit_cat_apps.set_text(cat.match_apps);
                        self.state.edit_cat_tag.set_text(cat.match_tag);
                    }
                } else {
                    let cur = self
                        .state
                        .settings_mgr
                        .settings
                        .category_custom_labels
                        .get(&id)
                        .cloned()
                        .unwrap_or_default();
                    self.state.edit_cat_target_id = Some(id);
                    self.state.edit_cat_is_builtin = true;
                    self.state.edit_cat_name.set_text(cur);
                }
                self.state.overlay = ActiveOverlay::EditCategory;
                self.state.focused = FocusedField::CategoryName;
            }
            UiAction::DeleteCustomCategory(id) => {
                if self
                    .state
                    .settings_mgr
                    .settings
                    .delete_custom_category(&id)
                {
                    self.save_settings();
                    if self.state.active_category == id {
                        self.state.active_category = "all".to_string();
                        self.state.refresh_cards();
                    }
                    self.state.set_toast(tr(&lang, "ToastCategoryDeleted"));
                }
            }
            UiAction::CategoryModalSetBaseType(bt) => {
                self.state.edit_cat_base_type = bt.to_string();
            }
            UiAction::CategoryModalSave => {
                if self.state.edit_cat_is_builtin {
                    if let Some(bid) = self.state.edit_cat_target_id.clone() {
                        let custom = self.state.edit_cat_name.text.clone();
                        self.state
                            .settings_mgr
                            .settings
                            .set_builtin_category_label(&bid, &custom);
                        self.save_settings();
                        self.state.set_toast(tr(&lang, "ToastCategorySaved"));
                    }
                } else {
                    let name = self.state.edit_cat_name.text.trim().to_string();
                    if name.is_empty() {
                        self.state.set_toast(tr(&lang, "ToastCategoryNeedName"));
                        self.dirty = true;
                        return HostDirective::default();
                    }
                    let def = CustomCategoryDef {
                        id: self.state.edit_cat_target_id.clone().unwrap_or_default(),
                        name,
                        base_type: self.state.edit_cat_base_type.clone(),
                        match_keywords: self.state.edit_cat_keywords.text.clone(),
                        match_apps: self.state.edit_cat_apps.text.clone(),
                        match_tag: self.state.edit_cat_tag.text.clone(),
                    };
                    self.state
                        .settings_mgr
                        .settings
                        .upsert_custom_category(def);
                    self.save_settings();
                    self.state.refresh_cards();
                    self.state.set_toast(tr(&lang, "ToastCategorySaved"));
                }
                let ret = self.state.edit_cat_return_to_manage;
                self.state.edit_cat_target_id = None;
                self.state.edit_cat_is_builtin = false;
                self.state.edit_cat_return_to_manage = false;
                self.state.overlay = if ret {
                    ActiveOverlay::ManageCategories
                } else if self.uses_wide_layout() {
                    ActiveOverlay::CenteredSettings
                } else {
                    ActiveOverlay::None
                };
                self.state.focused = FocusedField::None;
            }
            UiAction::ResetVisibleCategories => {
                self.state.settings_mgr.settings.reset_visible_categories();
                self.save_settings();
                self.state.set_toast(tr(&lang, "ToastCustomizeReset"));
            }

            // LAN Sync modal controls
            UiAction::LanCopyUrl => {
                let url = self.state.lan_status.clone();
                if !url.is_empty() {
                    let _ = self.copy_text_with_feedback(&url);
                }
            }
            UiAction::LanSaveFixedToken => {
                let raw = self.state.lan_token_input.text.clone();
                match validate_lan_fixed_token(&raw) {
                    Ok(None) => {
                        self.state.settings_mgr.settings.lan_fixed_token.clear();
                        self.save_settings();
                        let rnd = generate_random_lan_token();
                        self.state.lan_token_input.set_text(&rnd);
                        if let Some(ref mut srv) = self.state.lan_server {
                            let _ = srv.set_session_token(&rnd);
                            let url = srv.pairing_url();
                            self.state.lan_qr = Some(encode_to_matrix(&url));
                            self.state.lan_status = url;
                        }
                    }
                    Ok(Some(tok)) => {
                        self.state.settings_mgr.settings.lan_fixed_token = tok.clone();
                        self.save_settings();
                        if let Some(ref mut srv) = self.state.lan_server {
                            let _ = srv.set_session_token(&tok);
                            let url = srv.pairing_url();
                            self.state.lan_qr = Some(encode_to_matrix(&url));
                            self.state.lan_status = url;
                        }
                        self.state.set_toast(tr(&lang, "ToastLanTokenFixed"));
                    }
                    Err(LanTokenError::TooShort) => {
                        self.state.set_toast(tr(&lang, "ToastLanTokenTooShort"));
                    }
                    Err(LanTokenError::TooLong) => {
                        self.state.set_toast(tr(&lang, "ToastLanTokenTooLong"));
                    }
                    Err(LanTokenError::InvalidChars) => {
                        self.state.set_toast(tr(&lang, "ToastLanTokenInvalidChar"));
                    }
                }
            }
            UiAction::LanResetRandomToken => {
                self.state.settings_mgr.settings.lan_fixed_token.clear();
                self.save_settings();
                let rnd = generate_random_lan_token();
                self.state.lan_token_input.set_text(&rnd);
                if let Some(ref mut srv) = self.state.lan_server {
                    let _ = srv.set_session_token(&rnd);
                    let url = srv.pairing_url();
                    self.state.lan_qr = Some(encode_to_matrix(&url));
                    self.state.lan_status = url;
                }
            }
            UiAction::LanHideOverlay => {
                self.state.overlay = ActiveOverlay::None;
                self.state.focused = FocusedField::None;
            }
            UiAction::LanStopService => {
                if let Some(mut srv) = self.state.lan_server.take() {
                    srv.stop();
                }
                self.state.lan_qr = None;
                self.state.overlay = ActiveOverlay::None;
                self.state.focused = FocusedField::None;
            }

            // Confirm delete & undo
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
                            self.sync_input_hook_config();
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

            // Multi-select & Sequential Paste Queue
            UiAction::MultiCopyMerged => {
                let items = self.state.selected_multi_items();
                let sep = self.state.settings_mgr.settings.multi_copy_separator.clone();
                let merged = items
                    .iter()
                    .map(|i| i.content.as_str())
                    .collect::<Vec<_>>()
                    .join(&sep);
                let _ = self.copy_text_with_feedback(&merged);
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
                self.state.clear_multi_select();
                if self.copy_text_with_feedback(&merged) {
                    let _ = self.trigger_paste_with_hint(false);
                    if !self.state.is_pinned {
                        dir.hide = true;
                    }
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
                    let rem = self.state.paste_queue.len();
                    let prev = copybox_core::queue::format_queue_preview(&next.item, true, 48);
                    self.emit_hud(
                        if rem == 0 { HudTone::Done } else { HudTone::Paste },
                        format!("顺序粘贴 · 剩余 {rem}"),
                        prev,
                    );
                    return self.paste_card(
                        next.item.id,
                        self.state.settings_mgr.settings.queue_plain_text_only,
                    );
                } else {
                    self.emit_hud(HudTone::Warn, "粘贴队列已空", "请先加入条目再粘贴");
                }
            }
            UiAction::QueueJumpPasteSlot(idx) => {
                if let Some(res) = self.state.paste_queue.take_display_slot(idx) {
                    return self.paste_card(
                        res.item.id,
                        self.state.settings_mgr.settings.queue_plain_text_only,
                    );
                }
            }
            UiAction::StepBackQueue => {
                self.state.paste_queue.step_back();
            }
            UiAction::UndoLastQueue => {
                self.state.paste_queue.step_back();
            }
            UiAction::DismissStepBackBanner => {
                self.state.paste_queue.clear();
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
                if !joined.is_empty() && self.copy_text_with_feedback(&joined) {
                    let _ = self.trigger_paste_with_hint(false);
                    if !self.state.is_pinned {
                        dir.hide = true;
                    }
                }
            }
            UiAction::SaveQueueAsSnippetGroup => {
                let steps: Vec<String> = self
                    .state
                    .paste_queue
                    .display_order_raw_indices()
                    .into_iter()
                    .filter_map(|ri| self.state.paste_queue.items().get(ri))
                    .map(|i| i.content.clone())
                    .collect();
                if !steps.is_empty() {
                    let mut sn = SnippetItem {
                        title: format!("Queue ({})", steps.len()),
                        content: steps.join("\n---\n"),
                        folder: "Queue".to_string(),
                        ..Default::default()
                    };
                    let _ = self.state.db.insert_snippet(&mut sn);
                    self.state.refresh_snippets();
                    self.sync_input_hook_config();
                    self.state.set_toast(tr(&lang, "ToastSnippetSaved"));
                }
            }

            // Window layout, theme, scale & settings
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
                self.state.settings_mgr.settings.centered_show_in_taskbar =
                    !self.state.settings_mgr.settings.centered_show_in_taskbar;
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
            UiAction::ToggleMinimalSearch => {
                self.state.minimal_search_open = !self.state.minimal_search_open;
                if self.state.minimal_search_open {
                    self.state.focused = FocusedField::Search;
                }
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
            UiAction::SetLanguage(lang_str) => {
                self.state.settings_mgr.settings.language = lang_str.to_string();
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
            UiAction::SetResizeScalesUi(val) => {
                self.state.settings_mgr.settings.resize_scales_ui = val;
                self.save_settings();
            }
            UiAction::TogglePauseMonitoring => {
                let cur = self.state.clip_guard.is_paused.load(Ordering::Relaxed);
                self.state
                    .clip_guard
                    .is_paused
                    .store(!cur, Ordering::Relaxed);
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
            UiAction::ToggleHidePinnedInList => {
                self.state.settings_mgr.settings.hide_pinned_in_clipboard_list =
                    !self.state.settings_mgr.settings.hide_pinned_in_clipboard_list;
                self.save_settings();
                self.state.refresh_cards();
            }
            UiAction::ToggleHoverPreview => {
                self.state.settings_mgr.settings.enable_hover_preview =
                    !self.state.settings_mgr.settings.enable_hover_preview;
                self.save_settings();
            }
            UiAction::ToggleAutoFocusSearch => {
                self.state.settings_mgr.settings.auto_focus_search_on_open =
                    !self.state.settings_mgr.settings.auto_focus_search_on_open;
                self.save_settings();
            }
            UiAction::ToggleResetViewOnShow => {
                self.state.settings_mgr.settings.reset_view_on_show =
                    !self.state.settings_mgr.settings.reset_view_on_show;
                self.save_settings();
            }
            UiAction::ToggleWindowAnimations => {
                self.state.settings_mgr.settings.enable_window_animations =
                    !self.state.settings_mgr.settings.enable_window_animations;
                self.save_settings();
            }
            UiAction::ResetWindowSizes => {
                let d = copybox_core::models::AppSettings::default();
                let s = &mut self.state.settings_mgr.settings;
                s.sidebar_width_dip = d.sidebar_width_dip;
                s.sidebar_top_height_dip = d.sidebar_top_height_dip;
                s.centered_width_dip = d.centered_width_dip;
                s.centered_height_dip = d.centered_height_dip;
                s.cursor_compact_width_dip = d.cursor_compact_width_dip;
                s.cursor_compact_height_dip = d.cursor_compact_height_dip;
                s.cursor_wide_width_dip = d.cursor_wide_width_dip;
                s.cursor_wide_height_dip = d.cursor_wide_height_dip;
                self.save_settings();
                dir.reconfigure_geometry = true;
            }
            UiAction::ToggleSoundEffects => {
                self.state.settings_mgr.settings.enable_sound_effects =
                    !self.state.settings_mgr.settings.enable_sound_effects;
                self.save_settings();
                play_pop_cue(&self.state.settings_mgr.settings);
            }
            UiAction::ToggleCopyCaptureSound => {
                let next = !self.state.settings_mgr.settings.copy_capture_sound;
                self.state.settings_mgr.settings.copy_capture_sound = next;
                self.save_settings();
                if next {
                    play_capture_cue_preview(&self.state.settings_mgr.settings);
                }
            }
            UiAction::ToggleFullscreenDnd => {
                self.state.settings_mgr.settings.enable_fullscreen_dnd =
                    !self.state.settings_mgr.settings.enable_fullscreen_dnd;
                self.save_settings();
                self.sync_input_hook_config();
            }
            UiAction::ToggleManualDnd => {
                self.state.settings_mgr.settings.is_manual_dnd_mode =
                    !self.state.settings_mgr.settings.is_manual_dnd_mode;
                self.save_settings();
                self.sync_input_hook_config();
            }
            UiAction::ToggleAutoCleanUrl => {
                self.state.settings_mgr.settings.auto_clean_url_tracking =
                    !self.state.settings_mgr.settings.auto_clean_url_tracking;
                self.save_settings();
            }
            UiAction::ToggleAutoMergePdf => {
                self.state.settings_mgr.settings.auto_merge_pdf_lines =
                    !self.state.settings_mgr.settings.auto_merge_pdf_lines;
                self.save_settings();
            }
            UiAction::ToggleAutoTagApp => {
                self.state.settings_mgr.settings.auto_tag_by_source_app =
                    !self.state.settings_mgr.settings.auto_tag_by_source_app;
                self.save_settings();
            }
            UiAction::SetSensitiveBurnMins(m) => {
                self.state.settings_mgr.settings.sensitive_burn_after_mins = m.max(0);
                self.save_settings();
            }
            UiAction::SetCloseAction(a) => {
                self.state.settings_mgr.settings.close_action = a.to_string();
                self.save_settings();
            }
            UiAction::SetDefaultFileOutputMode(m) => {
                self.state.settings_mgr.settings.default_file_output_mode = m.to_string();
                self.save_settings();
            }
            UiAction::ToggleDetectTextFilePaths => {
                self.state.settings_mgr.settings.detect_text_file_paths =
                    !self.state.settings_mgr.settings.detect_text_file_paths;
                self.save_settings();
            }
            UiAction::TogglePreserveRichText => {
                self.state.settings_mgr.settings.preserve_rich_text =
                    !self.state.settings_mgr.settings.preserve_rich_text;
                self.save_settings();
            }
            UiAction::SetDefaultRichOutputMode(m) => {
                self.state.settings_mgr.settings.default_rich_output_mode = m.to_string();
                self.save_settings();
            }
            UiAction::ToggleRichDefaultOutputMode => {
                let next = if self
                    .state
                    .settings_mgr
                    .settings
                    .default_rich_output_mode
                    .eq_ignore_ascii_case("Plain")
                {
                    "Rich"
                } else {
                    "Plain"
                };
                self.state.settings_mgr.settings.default_rich_output_mode = next.to_string();
                self.save_settings();
            }
            UiAction::ToggleCardSourceDisplayQuick => {
                let next = if self
                    .state
                    .settings_mgr
                    .settings
                    .is_card_source_icon_mode()
                {
                    "Text"
                } else {
                    "Icon"
                };
                self.state
                    .settings_mgr
                    .settings
                    .set_card_source_display_mode(next);
                self.state.bump_cards_version();
                self.save_settings();
            }
            UiAction::SetRichMaxItemMb(mb) => {
                self.state.settings_mgr.settings.rich_text_max_item_mb = mb.clamp(1, 64);
                self.save_settings();
            }
            UiAction::SetRichMaxItems(n) => {
                self.state.settings_mgr.settings.rich_text_max_items = n.clamp(10, 5000);
                self.save_settings();
            }
            UiAction::CleanRichCacheNow => {
                let _ = self.state.db.clear_all_rich_formats();
                self.state.refresh_storage_usage();
                self.state.reload_all();
                play_pop_cue(&self.state.settings_mgr.settings);
            }
            UiAction::ToggleQueuePlainText => {
                self.state.settings_mgr.settings.queue_plain_text_only =
                    !self.state.settings_mgr.settings.queue_plain_text_only;
                self.save_settings();
            }
            UiAction::ToggleQueueTrimNewline => {
                self.state.settings_mgr.settings.queue_trim_trailing_newline =
                    !self.state.settings_mgr.settings.queue_trim_trailing_newline;
                self.save_settings();
            }
            UiAction::SetQueueOrder(rev) => {
                self.state.settings_mgr.settings.queue_paste_reverse = rev;
                self.save_settings();
            }
            UiAction::SetQueueBatchSep(sep) => {
                self.state.settings_mgr.settings.queue_batch_paste_separator = sep.to_string();
                self.save_settings();
            }
            UiAction::SetQueueBatchSpeed(sp) => {
                self.state.settings_mgr.settings.queue_batch_speed = sp.to_string();
                self.save_settings();
            }
            UiAction::SetQueueAutoAdvance(adv) => {
                self.state.settings_mgr.settings.queue_single_auto_advance = adv.to_string();
                self.save_settings();
            }
            UiAction::ToggleQueuePersistLoop => {
                self.state.settings_mgr.settings.queue_persist_in_loop =
                    !self.state.settings_mgr.settings.queue_persist_in_loop;
                self.save_settings();
            }
            UiAction::ToggleLinkClipboardSnippetsSearch => {
                let next = !self
                    .state
                    .settings_mgr
                    .settings
                    .link_clipboard_and_snippets_search;
                self.state
                    .settings_mgr
                    .settings
                    .link_clipboard_and_snippets_search = next;
                self.save_settings();
                if next {
                    let q = self.state.search_input.text.clone();
                    self.state.snippet_search_input.set_text(q);
                    self.state.refresh_snippets();
                } else {
                    self.state.linked_snippet_hits.clear();
                    self.state.linked_clipboard_hits.clear();
                }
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
                self.state.settings_mgr.settings.set_tray_icon_mode(mode);
                let eff = self.state.settings_mgr.settings.effective_tray_icon_mode();
                self.save_settings();
                self.ensure_tray_for_mode(eff);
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

            // Optional Linux tools diagnostics card actions
            UiAction::RefreshLinuxOptionalTools => {
                self.state.capabilities = detect_platform_capabilities();
                self.state.refresh_linux_env_diagnostics();
                if self.clip_mode == LinuxClipboardMode::Wayland
                    && self.input_hooks.is_none()
                    && probe_evdev_readable()
                {
                    let cfg = build_input_hook_config(&self.state);
                    self.input_hooks = start_evdev_input_hook(cfg, self.visible);
                }
                self.sync_input_hook_config();
                self.state.set_toast(tr(&lang, "ToastLinuxToolsRefreshed"));
            }
            UiAction::ToggleTakeoverWinV => {
                let next = !self.state.settings_mgr.settings.takeover_win_v;
                self.state.settings_mgr.settings.takeover_win_v = next;
                self.save_settings();
                dir.rebind_hotkeys = true;
                self.state.set_toast(tr(
                    &lang,
                    if next {
                        "TakeoverSuperVOnToast"
                    } else {
                        "TakeoverSuperVOffToast"
                    },
                ));
            }
            UiAction::SetDoubleTapWakeMode(mode) => {
                self.state.settings_mgr.settings.double_tap_wake_mode = mode.as_str().to_string();
                self.save_settings();
                self.sync_input_hook_config();
                if mode.is_enabled() && self.input_hooks.is_none() {
                    self.state.set_toast(tr(&lang, "ToastWaylandNeedInputGroup"));
                } else {
                    let key = match mode {
                        DoubleTapWakeMode::Off => "ToastDoubleTapOff",
                        DoubleTapWakeMode::DoubleV => "ToastDoubleTapV",
                        DoubleTapWakeMode::DoubleCtrl => "ToastDoubleTapCtrl",
                        DoubleTapWakeMode::DoubleAlt => "ToastDoubleTapAlt",
                    };
                    self.state.set_toast(tr(&lang, key));
                }
            }
            UiAction::SetDoubleTapIntervalMs(ms) => {
                self.state.settings_mgr.settings.double_tap_interval_ms = ms.clamp(150, 550);
                self.save_settings();
                self.sync_input_hook_config();
            }
            UiAction::ToggleVvAutoEraseChar => {
                let s = &mut self.state.settings_mgr.settings;
                s.vv_auto_erase_char = !s.vv_auto_erase_char;
                self.save_settings();
                self.sync_input_hook_config();
            }
            UiAction::SetMouseWakeMode(mode) => {
                self.state.settings_mgr.settings.mouse_wake_mode = mode.as_str().to_string();
                self.save_settings();
                self.sync_input_hook_config();
                if mode.is_enabled() && self.input_hooks.is_none() {
                    self.state.set_toast(tr(&lang, "ToastWaylandNeedInputGroup"));
                } else {
                    let key = match mode {
                        MouseWakeMode::Off => "ToastMouseWakeOff",
                        MouseWakeMode::MiddleHold => "ToastMouseWakeMiddleHold",
                        MouseWakeMode::MiddleDouble => "ToastMouseWakeMiddleDouble",
                        MouseWakeMode::XButton1Hold => "ToastMouseWakeX1Hold",
                        MouseWakeMode::XButton2Hold => "ToastMouseWakeX2Hold",
                    };
                    self.state.set_toast(tr(&lang, key));
                }
            }
            UiAction::SetMouseWakeHoldMs(ms) => {
                self.state.settings_mgr.settings.mouse_wake_hold_ms = ms.clamp(200, 700);
                self.save_settings();
                self.sync_input_hook_config();
            }
            UiAction::ToggleTextExpander => {
                let next = !self.state.settings_mgr.settings.enable_text_expander;
                self.state.settings_mgr.settings.enable_text_expander = next;
                self.save_settings();
                self.sync_input_hook_config();
                if next && self.input_hooks.is_none() {
                    self.state.set_toast(tr(&lang, "ToastWaylandNeedInputGroup"));
                } else if next {
                    let pref = self.state.effective_expander_prefix().to_string();
                    self.state
                        .set_toast(tr_fmt1(&lang, "ToastExpanderEnabledFmt", &pref));
                }
            }
            UiAction::SetTextExpanderPrefix(pref) => {
                self.state.settings_mgr.settings.text_expander_prefix = pref.to_string();
                self.state.expander_prefix_input.set_text(pref);
                self.save_settings();
                self.sync_input_hook_config();
                self.state
                    .set_toast(tr_fmt1(&lang, "ToastExpanderPrefixUpdatedFmt", pref));
            }
            UiAction::CycleTextExpanderPrefix => {
                let cur = self.state.effective_expander_prefix();
                let next = match cur {
                    ";;" => "//",
                    "//" => "::",
                    "::" => ",,",
                    _ => ";;",
                };
                self.state.settings_mgr.settings.text_expander_prefix = next.to_string();
                self.state.expander_prefix_input.set_text(next);
                self.save_settings();
                self.sync_input_hook_config();
                self.state
                    .set_toast(tr_fmt1(&lang, "ToastExpanderPrefixUpdatedFmt", next));
            }
            UiAction::SetBackdrop(mat) => {
                self.state.settings_mgr.settings.backdrop_material = mat.to_string();
                self.save_settings();
                dir.reconfigure_backdrop = true;
            }
            UiAction::CopyLinuxToolInstallCmd(tool_id) => {
                if let Some(tool) = self.state.linux_env_diag.find_tool(tool_id) {
                    let cmd = self
                        .state
                        .linux_env_diag
                        .recommended_install_cmd(tool)
                        .to_string();
                    if let Some(ref clip) = self.clipboard {
                        if clip.set_text(&cmd) {
                            play_copy_cue(&self.state.settings_mgr.settings);
                        }
                    }
                    self.state
                        .set_toast(tr_fmt1(&lang, "ToastInstallCmdCopiedFmt", &cmd));
                }
            }

            // File-dialog-backed workflows (gracefully report optional `zenity`/`kdialog` when absent)
            UiAction::BrowseWallpaper => {
                match pick_open_file(
                    "Select Wallpaper",
                    "Images",
                    &["*.png", "*.jpg", "*.jpeg", "*.webp", "*.bmp"],
                ) {
                    FileDialogOutcome::Selected(p) => {
                        self.state.settings_mgr.settings.custom_background_image_path =
                            p.to_string_lossy().into_owned();
                        self.state.settings_mgr.settings.theme_mode = "Custom".to_string();
                        self.thumbs.clear();
                        self.save_settings();
                    }
                    FileDialogOutcome::NoToolAvailable => {
                        self.state.set_toast(tr(&lang, "ToastNeedFileDialogTool"));
                    }
                    FileDialogOutcome::Cancelled => {}
                }
            }
            UiAction::BrowseStorageDir => match pick_directory("Select CopyBox Storage Directory") {
                FileDialogOutcome::Selected(p) => {
                    self.state.settings_mgr.settings.storage_directory =
                        p.to_string_lossy().into_owned();
                    self.save_settings();
                    self.state.set_toast(tr(&lang, "ToastStorageDirChangedRestart"));
                }
                FileDialogOutcome::NoToolAvailable => {
                    self.state.set_toast(tr(&lang, "ToastNeedFileDialogTool"));
                }
                FileDialogOutcome::Cancelled => {}
            },
            UiAction::ExportBackup => {
                match pick_save_file(
                    "Export CopyBox Backup",
                    "copybox-backup.copybox.json",
                    "CopyBox Backup",
                    &["*.copybox.json", "*.json"],
                ) {
                    FileDialogOutcome::Selected(p) => {
                        self.state.backup_pwd_mode_export = true;
                        self.state.backup_pwd_target_path = p.to_string_lossy().into_owned();
                        self.state.backup_pwd_input.clear();
                        self.state.overlay = ActiveOverlay::BackupPassword;
                        self.state.focused = FocusedField::BackupPassword;
                    }
                    FileDialogOutcome::NoToolAvailable => {
                        self.state.set_toast(tr(&lang, "ToastNeedFileDialogTool"));
                    }
                    FileDialogOutcome::Cancelled => {}
                }
            }
            UiAction::ImportBackup => {
                match pick_open_file(
                    "Import CopyBox Backup",
                    "CopyBox Backup",
                    &["*.copybox.json", "*.json"],
                ) {
                    FileDialogOutcome::Selected(p) => {
                        if is_encrypted_backup_file(&p) {
                            self.state.backup_pwd_mode_export = false;
                            self.state.backup_pwd_target_path = p.to_string_lossy().into_owned();
                            self.state.backup_pwd_input.clear();
                            self.state.overlay = ActiveOverlay::BackupPassword;
                            self.state.focused = FocusedField::BackupPassword;
                        } else {
                            match copybox_core::profile_backup::import_package_with_password(
                                &p,
                                &mut self.state.settings_mgr,
                                &self.state.db,
                                None,
                            ) {
                                Ok((tags, snips, _)) => {
                                    self.sync_font_scales();
                                    self.state.invalidate_minimal_layout();
                                    self.state.reload_all();
                                    self.sync_input_hook_config();
                                    self.has_pending_burn_hint = self.state.db.has_pending_burn_items();
                                    dir.reconfigure_geometry = true;
                                    dir.reconfigure_taskbar = true;
                                    dir.rebind_hotkeys = true;
                                    self.state.set_toast(tr_fmt2(
                                        &lang,
                                        "BackupImportDone",
                                        tags,
                                        snips,
                                    ));
                                }
                                Err(_) => {
                                    self.state.set_toast(tr(&lang, "ToastBackupInvalidFile"));
                                }
                            }
                        }
                    }
                    FileDialogOutcome::NoToolAvailable => {
                        self.state.set_toast(tr(&lang, "ToastNeedFileDialogTool"));
                    }
                    FileDialogOutcome::Cancelled => {}
                }
            }
            UiAction::BackupPasswordSubmitPlain => self.submit_backup_password(false),
            UiAction::BackupPasswordSubmitEncrypted => self.submit_backup_password(true),
            UiAction::ExportFullData => {
                if self.state.full_data_busy {
                    self.state.set_toast(tr(&lang, "ToastFullDataBusy"));
                } else {
                    let date_tag = chrono::Local::now().format("%Y%m%d").to_string();
                    let def_name = format!("CopyBox-FullData-{date_tag}.zip");
                    match pick_save_file(
                        "Export CopyBox Full Data",
                        &def_name,
                        "ZIP Archive",
                        &["*.zip"],
                    ) {
                        FileDialogOutcome::Selected(dest) => {
                            let (tx, rx) = mpsc::channel();
                            self.full_data_rx = Some(rx);
                            self.state.full_data_busy = true;
                            self.state.set_toast(tr(&lang, "ToastFullDataExporting"));
                            let db_c = self.state.db.clone();
                            let s_json = serialize_settings_json(&self.state.settings_mgr.settings);
                            std::thread::spawn(move || {
                                let res = match export_full_data_archive(&dest, &db_c, &s_json) {
                                    Ok(rep) => FullDataJobResult::ExportOk(rep),
                                    Err(e) => FullDataJobResult::Err(e),
                                };
                                let _ = tx.send(res);
                            });
                        }
                        FileDialogOutcome::NoToolAvailable => {
                            self.state.set_toast(tr(&lang, "ToastNeedFileDialogTool"));
                        }
                        FileDialogOutcome::Cancelled => {}
                    }
                }
            }
            UiAction::ImportFullData => {
                if self.state.full_data_busy {
                    self.state.set_toast(tr(&lang, "ToastFullDataBusy"));
                } else {
                    match pick_open_file("Import CopyBox Full Data", "ZIP Archive", &["*.zip"]) {
                        FileDialogOutcome::Selected(src) => {
                            let (tx, rx) = mpsc::channel();
                            self.full_data_rx = Some(rx);
                            self.state.full_data_busy = true;
                            self.state.set_toast(tr(&lang, "ToastFullDataImporting"));
                            let db_c = self.state.db.clone();
                            std::thread::spawn(move || {
                                let res = match import_full_data_archive(&src, &db_c) {
                                    Ok(rep) => FullDataJobResult::ImportOk(rep),
                                    Err(e) => FullDataJobResult::Err(e),
                                };
                                let _ = tx.send(res);
                            });
                        }
                        FileDialogOutcome::NoToolAvailable => {
                            self.state.set_toast(tr(&lang, "ToastNeedFileDialogTool"));
                        }
                        FileDialogOutcome::Cancelled => {}
                    }
                }
            }
            UiAction::ImportDitto => {
                if self.state.ditto_import_busy {
                    self.state.set_toast(tr(&lang, "ToastDittoImportBusy"));
                } else {
                    match pick_open_file("Import Ditto Database", "Ditto DB", &["*.db"]) {
                        FileDialogOutcome::Selected(path) => {
                            let (tx, rx) = mpsc::channel();
                            self.ditto_rx = Some(rx);
                            self.state.ditto_import_busy = true;
                            self.state.set_toast(tr(&lang, "ToastDittoImporting"));
                            let db_c = self.state.db.clone();
                            std::thread::spawn(move || {
                                let outcome = import_ditto_db(&path, &db_c, |_dib| None)
                                    .map_err(|e| format!("{e:?}"));
                                let _ = tx.send(outcome);
                            });
                        }
                        FileDialogOutcome::NoToolAvailable => {
                            self.state.set_toast(tr(&lang, "ToastNeedFileDialogTool"));
                        }
                        FileDialogOutcome::Cancelled => {}
                    }
                }
            }
            UiAction::StartBackfillOcr => {
                if self.state.ocr_backfill_progress.is_some() {
                    self.state.ocr_backfill_cancel.store(true, Ordering::SeqCst);
                } else if !is_tesseract_available() {
                    self.state.set_toast(tr(&lang, "ToastNeedOcrTool"));
                } else {
                    let missing = self.state.db.get_images_missing_ocr(200).unwrap_or_default();
                    if missing.is_empty() {
                        self.state.set_toast(tr(&lang, "BackfillOcrNone"));
                    } else {
                        let total = missing.len();
                        self.state.ocr_backfill_cancel.store(false, Ordering::SeqCst);
                        self.state.ocr_backfill_progress = Some((0, total));
                        self.state
                            .set_toast(tr_fmt1(&lang, "ToastOcrBackfillStartedFmt", total));
                        let (tx, rx) = mpsc::channel();
                        self.ocr_backfill_rx = Some(rx);
                        let db_c = self.state.db.clone();
                        let cancel = self.state.ocr_backfill_cancel.clone();
                        let img_dir = self.state.settings_mgr.storage_dir().join("images");
                        std::thread::spawn(move || {
                            let mut updated = 0usize;
                            for (i, item) in missing.into_iter().enumerate() {
                                if cancel.load(Ordering::Relaxed) {
                                    break;
                                }
                                let p = if PathBuf::from(&item.content).is_absolute() {
                                    PathBuf::from(&item.content)
                                } else {
                                    img_dir.join(&item.content)
                                };
                                if let OcrOutcome::Text(txt) = extract_image_text(&p) {
                                    if db_c.update_item_ocr_text(item.id, &txt).is_ok() {
                                        updated += 1;
                                    }
                                }
                                let _ = tx.send(OcrJobResult::BackfillProgress {
                                    done: i + 1,
                                    total,
                                });
                            }
                            let _ = tx.send(OcrJobResult::BackfillDone { updated });
                        });
                    }
                }
            }

            // Maintenance & Updates
            UiAction::CleanOldImages => {
                if let Ok((cnt, bytes)) = self.state.db.clean_old_unpinned_images(30) {
                    self.state.refresh_storage_usage();
                    self.state.reload_all();
                    self.state.set_toast(tr_fmt2(
                        &lang,
                        "ToastCleanedImagesFmt",
                        cnt,
                        format_file_size(bytes),
                    ));
                }
            }
            UiAction::ClearHistoryConfirm => {
                let _ = self.state.db.clear_all();
                self.state.reload_all();
            }
            UiAction::VacuumDatabaseNow => {
                if let Ok((before, after)) = self.state.db.vacuum_database() {
                    self.state.refresh_storage_usage();
                    play_pop_cue(&self.state.settings_mgr.settings);
                    self.state.set_toast(tr_fmt2(
                        &lang,
                        "ToastVacuumDone",
                        format_file_size(before),
                        format_file_size(after),
                    ));
                }
            }
            UiAction::TrimMemoryNow => {
                self.thumbs.clear();
                self.state.reclaim_light_idle_caches();
                self.state.db.shrink_memory();
                trim_working_set();
                self.state.memory_text = get_formatted_memory_usage();
                self.state.set_toast(self.state.memory_text.clone());
            }
            UiAction::ScrollToTop(target) => {
                self.set_scroll_for_target(target, 0.0);
                if target == ScrollbarTarget::CardList {
                    self.state.selected_index = 0;
                } else if target == ScrollbarTarget::SnippetList {
                    self.state.snippet_selected_idx = 0;
                }
            }
            UiAction::OpenGithubReleases => {
                let _ = open_url_or_path(copybox_core::GITHUB_RELEASES_URL);
            }
            UiAction::OpenGithubRepo => {
                let _ = open_url_or_path(copybox_core::GITHUB_REPO_URL);
            }
            UiAction::OpenHotkeysView => {
                if self.uses_wide_layout() {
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
            UiAction::ToggleAutoCheckUpdates => {
                self.state.settings_mgr.settings.auto_check_updates =
                    !self.state.settings_mgr.settings.auto_check_updates;
                self.save_settings();
            }
            UiAction::SkipAvailableUpdate => {
                if let Some(info) = self.state.available_update.take() {
                    self.state.settings_mgr.settings.ignored_update_version = info.version;
                    self.save_settings();
                }
                self.state.overlay = ActiveOverlay::None;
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
            UiAction::StartSelfUpdate => {
                if matches!(
                    self.state.self_update_state,
                    crate::state::SelfUpdateUiState::Downloading { .. }
                        | crate::state::SelfUpdateUiState::Verifying
                        | crate::state::SelfUpdateUiState::Installing
                ) {
                    self.dirty = true;
                    return dir;
                }
                let Some(info) = self.state.available_update.clone() else {
                    return dir;
                };
                let cur_exe = std::env::current_exe().ok();
                let is_portable = cur_exe
                    .as_ref()
                    .is_some_and(|p| is_portable_writable_fast(p));
                if !is_portable || !info.is_linux_tarball_asset() || info.download_url.is_none() {
                    let _ = open_url_or_path(&info.html_url);
                    self.state.set_toast(tr(&lang, "ToastLinuxUpdateDebHint"));
                    self.dirty = true;
                    return dir;
                }
                if find_executable_in_path("curl").is_none() {
                    self.state.set_toast(tr(&lang, "ToastLinuxCurlMissing"));
                    self.dirty = true;
                    return dir;
                }
                let exe_path = cur_exe.unwrap();
                self.self_update_cancel = Arc::new(AtomicBool::new(false));
                if let Ok(mut g) = self.self_update_progress.lock() {
                    *g = Some(SelfUpdateProgress::Downloading {
                        downloaded: 0,
                        total: info.asset_size,
                    });
                }
                self.state.self_update_state = crate::state::SelfUpdateUiState::Downloading {
                    downloaded: 0,
                    total: info.asset_size,
                };
                let cancel_flag = Arc::clone(&self.self_update_cancel);
                let prog_slot = Arc::clone(&self.self_update_progress);
                let (tx, rx) = mpsc::channel();
                self.self_update_rx = Some(rx);
                let _ = std::thread::Builder::new()
                    .name("copybox-self-update".to_string())
                    .spawn(move || {
                        let res = download_and_stage_self_update(&info, &exe_path, cancel_flag, |p| {
                            if let Ok(mut g) = prog_slot.lock() {
                                *g = Some(p);
                            }
                        });
                        let _ = tx.send(res);
                    });
            }
            UiAction::CancelSelfUpdate => {
                self.self_update_cancel.store(true, Ordering::Relaxed);
            }
            UiAction::OpenWebDavModal => {
                let s = &self.state.settings_mgr.settings;
                self.state.webdav_return_to_centered_settings =
                    self.state.overlay == ActiveOverlay::CenteredSettings;
                self.state.webdav_url_input.set_text(&s.webdav_url);
                self.state.webdav_user_input.set_text(&s.webdav_username);
                self.state.webdav_pass_input.clear();
                self.state.webdav_e2e_input.clear();
                self.state
                    .webdav_tag_filter_input
                    .set_text(&s.webdav_sync_tag_filter);
                self.state.webdav_has_saved_pass = !s.webdav_password_protected.is_empty();
                self.state.webdav_has_saved_e2e = !s.webdav_e2e_password_protected.is_empty();
                if !self.state.webdav_busy {
                    self.state.webdav_status_msg.clear();
                    self.state.webdav_status_is_err = false;
                }
                self.state.webdav_modal_scroll_y = 0.0;
                self.state.overlay = ActiveOverlay::WebDavSync;
                self.state.focused = FocusedField::WebDavUrl;
            }
            UiAction::WebDavTestConnection => {
                self.start_webdav_op(WebDavOpKind::Test, true, false);
            }
            UiAction::WebDavPush => {
                self.start_webdav_op(WebDavOpKind::Push, true, false);
            }
            UiAction::WebDavPull => {
                self.start_webdav_op(WebDavOpKind::Pull, true, false);
            }
            UiAction::WebDavSaveConfig => {
                match self.save_webdav_config_from_modal() {
                    Ok(()) => {
                        let msg = tr(&lang, "WebDavStatusSaved").to_string();
                        self.state.webdav_status_msg = msg.clone();
                        self.state.webdav_status_is_err = false;
                        play_pop_cue(&self.state.settings_mgr.settings);
                        self.state.set_toast(msg);
                    }
                    Err(err_msg) => {
                        self.state.webdav_status_msg = err_msg.clone();
                        self.state.webdav_status_is_err = true;
                        self.state.set_toast(err_msg);
                    }
                }
            }
            UiAction::WebDavSyncNow => {
                if self.state.overlay == ActiveOverlay::WebDavSync {
                    if let Err(err_msg) = self.save_webdav_config_from_modal() {
                        self.state.webdav_status_msg = err_msg.clone();
                        self.state.webdav_status_is_err = true;
                        self.state.set_toast(err_msg);
                        self.dirty = true;
                        return dir;
                    }
                }
                self.start_webdav_op(WebDavOpKind::SyncNow, false, false);
            }
            UiAction::ToggleWebDavSyncSnippets => {
                self.state.settings_mgr.settings.webdav_sync_snippets =
                    !self.state.settings_mgr.settings.webdav_sync_snippets;
                self.save_settings();
            }
            UiAction::ToggleWebDavSyncTags => {
                self.state.settings_mgr.settings.webdav_sync_tags =
                    !self.state.settings_mgr.settings.webdav_sync_tags;
                self.save_settings();
            }
            UiAction::ToggleWebDavSyncSettings => {
                self.state.settings_mgr.settings.webdav_sync_settings =
                    !self.state.settings_mgr.settings.webdav_sync_settings;
                self.save_settings();
            }
            UiAction::ToggleWebDavSyncPinned => {
                self.state.settings_mgr.settings.webdav_sync_pinned_items =
                    !self.state.settings_mgr.settings.webdav_sync_pinned_items;
                self.save_settings();
            }
            UiAction::ToggleWebDavSyncAllHistory => {
                self.state.settings_mgr.settings.webdav_sync_all_history =
                    !self.state.settings_mgr.settings.webdav_sync_all_history;
                self.save_settings();
            }
            UiAction::ToggleWebDavSyncImages => {
                self.state.settings_mgr.settings.webdav_sync_images =
                    !self.state.settings_mgr.settings.webdav_sync_images;
                self.save_settings();
            }
            UiAction::WebDavScopeSelectAll => {
                let s = &mut self.state.settings_mgr.settings;
                s.webdav_sync_snippets = true;
                s.webdav_sync_tags = true;
                s.webdav_sync_settings = true;
                s.webdav_sync_pinned_items = true;
                s.webdav_sync_all_history = true;
                s.webdav_sync_images = true;
                self.save_settings();
            }
            UiAction::WebDavScopeClearAll => {
                let s = &mut self.state.settings_mgr.settings;
                s.webdav_sync_snippets = false;
                s.webdav_sync_tags = false;
                s.webdav_sync_settings = false;
                s.webdav_sync_pinned_items = false;
                s.webdav_sync_all_history = false;
                s.webdav_sync_images = false;
                self.save_settings();
            }
            UiAction::ToggleWebDavAutoSyncStartup => {
                self.state.settings_mgr.settings.webdav_auto_sync_on_startup =
                    !self.state.settings_mgr.settings.webdav_auto_sync_on_startup;
                self.save_settings();
            }
            UiAction::WebDavClearConfig => {
                let s = &mut self.state.settings_mgr.settings;
                s.webdav_enabled = false;
                s.webdav_url.clear();
                s.webdav_username.clear();
                s.webdav_password_protected.clear();
                s.webdav_e2e_password_protected.clear();
                s.webdav_sync_tag_filter.clear();
                s.webdav_auto_sync_on_startup = false;
                s.webdav_last_sync_at.clear();
                self.save_settings();
                self.state.webdav_url_input.clear();
                self.state.webdav_user_input.clear();
                self.state.webdav_pass_input.clear();
                self.state.webdav_e2e_input.clear();
                self.state.webdav_tag_filter_input.clear();
                self.state.webdav_has_saved_pass = false;
                self.state.webdav_has_saved_e2e = false;
                self.state.webdav_status_msg.clear();
                self.state.webdav_status_is_err = false;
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

fn build_input_hook_config(state: &AppState) -> InputHookConfig {
    let s = &state.settings_mgr.settings;
    let aliases = if s.enable_text_expander {
        state
            .db
            .get_all_snippets()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|sn| {
                let a = sn.shortcut_alias.trim().to_string();
                if a.is_empty() {
                    None
                } else {
                    Some((sn.id, a))
                }
            })
            .collect()
    } else {
        Vec::new()
    };
    InputHookConfig {
        double_tap_mode: s.effective_double_tap_wake_mode(),
        double_tap_interval_ms: s.effective_double_tap_interval_ms(),
        vv_auto_erase_char: s.vv_auto_erase_char,
        mouse_wake_mode: s.effective_mouse_wake_mode(),
        mouse_wake_hold_ms: s.effective_mouse_wake_hold_ms(),
        enable_text_expander: s.enable_text_expander,
        text_expander_prefix: state.effective_expander_prefix().to_string(),
        text_expander_aliases: aliases,
        enable_fullscreen_dnd: s.enable_fullscreen_dnd,
        is_manual_dnd_mode: s.is_manual_dnd_mode,
    }
}

impl Drop for LinuxAppDriver {
    fn drop(&mut self) {
        self.clip_watch_stop.store(true, Ordering::Relaxed);
        self.self_update_cancel.store(true, Ordering::Relaxed);
        self.state.qr_share_server = None;
    }
}
