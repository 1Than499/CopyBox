use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::atomic::{
    AtomicBool, AtomicI32, AtomicIsize, AtomicU16, AtomicU32, AtomicU8, Ordering,
};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use copybox_core::auto_rules::{evaluate_auto_rules, validate_rule_regex, AutoRuleItem};
use copybox_core::card_meta::{
    analyze_card_meta, classify_text_item_type, format_file_size, try_format_json,
};
use copybox_core::database::DatabaseService;
use copybox_core::ditto_import::{
    find_default_ditto_db_path, import_ditto_db, recommended_history_limit_after_import,
    DittoImportError, DittoImportReport,
};
use copybox_core::expander::{vk_to_expander_key, ExpanderKey, TextExpanderBuffer};
use copybox_core::full_data_backup::{
    export_full_data_archive, import_full_data_archive, serialize_settings_json,
    FullDataExportReport, FullDataImportReport,
};
use copybox_core::hotkeys::{
    effective_binding, find_conflict, format_gesture, format_tray_tooltip, is_modifier_vk,
    is_valid_for_scope, match_in_app_hotkey, parse_gesture, reset_all_bindings, set_binding,
    HotkeyAction, HotkeyScope,
};
use copybox_core::i18n::{tr, tr_fmt1, tr_fmt2, tr_fmt3};
use copybox_core::lan_crypto::sha256_hex;
use copybox_core::lan_sync::{
    generate_random_lan_token, validate_lan_fixed_token, LanEvent, LanSyncServer, LanTokenError,
    DEFAULT_HTTP_PORT,
};
use copybox_core::macros::{
    expand_macros, expand_macros_with_cursor, extract_input_prompts, has_input_prompts,
};
use copybox_core::models::{
    ClipboardItem, CustomActionItem, DoubleTapWakeMode, FileOutputMode, MouseWakeMode,
    RichFormatPayload, RichOutputMode, SnippetItem, UiScaleMode,
};
use copybox_core::sensitive::inspect_if_sensitive;
use copybox_core::profile_backup::{
    apply_backup_package, build_backup_package, import_package_with_password,
    is_encrypted_backup_file, read_and_decrypt_backup_package, write_backup_package_to_file,
    ProfileBackupPackage,
};
use copybox_core::qrcode::{encode_to_matrix, encode_to_matrix_checked};
use copybox_core::queue::format_queue_preview;
use copybox_core::settings::SettingsManager;
use copybox_core::text_transform::{
    apply_text_transform, TextTransformKind, MAX_TABLE_TRANSFORM_BYTES, MAX_TEXT_TRANSFORM_BYTES,
};
use copybox_core::theme::{
    get_spec_with_system, is_light_theme_with_system, normalize_window_opacity,
};
use copybox_core::updater::{UpdateCheckError, UpdateCheckOutcome};
use copybox_core::{GITHUB_RELEASES_URL, GITHUB_REPO_URL};
use copybox_win::app_icon::{
    acknowledge_icon_ready_notification, clear_icon_cache, register_icon_ready_notifier,
};
use copybox_win::clipboard::{
    attach_clipboard_listener, capture_current_clipboard_ex, clear_system_clipboard,
    detach_clipboard_listener, dib_bytes_to_png, get_clipboard_text, is_process_blacklisted,
    set_clipboard_text, ClipboardCaptureResult, ClipboardGuard,
};
use copybox_win::hotkey::{
    register_hotkey, register_win_v_hotkey, resolve_vk_layout_aware, try_parse_hotkey_gesture,
    unregister_hotkey, BUILTIN_GLOBAL_HOTKEY_BASE, CUSTOM_ACTION_HOTKEY_BASE, WIN_V_HOTKEY_ID,
};
use copybox_win::media::{control_media, query_current_media, MediaAction, MediaInfo};
use copybox_win::memory::{get_formatted_memory_usage, trim_working_set};
use copybox_win::ocr::{backfill_missing_ocr, recognize_image_file};
use copybox_win::ole_dnd::{
    register_drop_target, revoke_drop_target, start_ole_drag_ex, DropTargetEvent, DroppedPayload,
};
use copybox_win::paste::{
    collect_multi_file_paths, copy_item_to_clipboard_with_mode,
    copy_item_to_clipboard_with_mode_and_rich, copy_multiple_items_to_clipboard,
    copy_multiple_items_to_clipboard_with_mode, drop_paste_at_cursor_with_followup_guarded,
    erase_trigger_text_at_caret, expand_text_inline_at_caret_for_hwnd,
    is_current_process_foreground, merge_items_text,
    paste_item_to_target_with_mode_and_rich_ex, paste_multiple_items_to_target_with_mode,
    paste_plain_text_direct_to_target_ex, paste_queue_all_sequentially, paste_queue_item_serial,
    prepare_queue_item_for_paste, record_foreground_window, send_win_menu_mask_key,
    BatchAbortReason, QueueAutoAdvance, QueueBatchSeparator,
};
use copybox_win::sound::{play_capture_cue, play_capture_cue_preview, play_copy_cue, play_pop_cue};
use copybox_win::sys_ctrl::{
    check_window_uipi_mismatch, enable_task_scheduler_startup_for, execute_custom_action,
    get_best_lan_ip, get_master_volume, get_screen_brightness, has_runasadmin_compat_flag,
    is_current_process_elevated, is_uac_split_token_active, is_windows_apps_light_theme,
    open_file_in_shell, open_url_or_uri, restart_as_administrator, reveal_file_in_explorer,
    set_screen_brightness, set_start_with_windows_for, switch_startup_to_registry_for,
    toggle_master_mute, toggle_mic_mute, toggle_windows_theme, StartupHealth, UipiMismatch,
};
use copybox_win::tray::{
    TrayIcon, TRAY_CMD_CLEAR, TRAY_CMD_CLEAR_SYS_CLIP, TRAY_CMD_DND, TRAY_CMD_ELEVATE,
    TRAY_CMD_EXIT, TRAY_CMD_EXT_BATCH, TRAY_CMD_GITHUB_RELEASES, TRAY_CMD_MINIMAL_MODE,
    TRAY_CMD_PAUSE, TRAY_CMD_SETTINGS, TRAY_CMD_SHOW, WM_TRAY_ICON,
};
use copybox_win::updater::check_latest_github_release;
use copybox_win::window_fx::{
    apply_window_backdrop, compute_cursor_custom_popup_rect, compute_cursor_popup_rect,
    compute_cursor_popup_rect_for_anchor, compute_wheel_scroll_step_dip,
    does_rect_intersect_other_monitor, get_cursor_pos, get_foreground_window_info,
    get_monitor_bounds_at_point, get_monitor_bounds_for_window, get_system_wheel_scroll_lines,
    get_target_monitor_bounds, get_window_class_ascii_stack, get_window_long_ptr,
    get_window_process_name_only, get_window_rect, set_window_long_ptr,
    is_foreground_explorer_text_input, is_foreground_fullscreen_or_game,
    is_foreground_transient_popup, is_vv_leading_backspace_safe_target,
    resolve_cursor_wakeup_anchor_ex, supports_win11_system_backdrop, CursorAnchorMode,
    MonitorBounds,
};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U;
use windows::Win32::Graphics::Direct2D::ID2D1HwndRenderTarget;
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmFlush, DwmGetWindowAttribute, DWMWA_CLOAKED,
};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, ValidateRect, PAINTSTRUCT};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{
    CoCreateInstance, CoFreeUnusedLibraries, CoInitializeEx, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, ReleaseCapture, SendInput, SetCapture, SetFocus,
    TrackMouseEvent, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP,
    MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, MOUSEINPUT, TME_LEAVE, TRACKMOUSEEVENT, VK_BACK,
    VK_CAPITAL, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F2, VK_HOME, VK_LBUTTON,
    VK_LCONTROL, VK_LEFT, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MBUTTON, VK_MENU, VK_NEXT, VK_PRIOR,
    VK_RBUTTON, VK_RCONTROL, VK_RETURN, VK_RIGHT, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT,
    VK_SPACE, VK_TAB, VK_UP, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetAncestor,
    GetClientRect, GetForegroundWindow, GetMessageW, GetSystemMetrics, GetWindow,
    GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, KillTimer,
    LoadCursorW, LoadImageW, PostMessageW, PostQuitMessage, RegisterClassW,
    RegisterWindowMessageW, SendMessageW, SetCursor, SetForegroundWindow, SetTimer,
    SetWindowPos, SetWindowsHookExW, ShowWindow, TranslateMessage,
    UnhookWindowsHookEx, WindowFromPoint, CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW, GA_ROOT,
    GWLP_USERDATA, GWL_EXSTYLE, GWL_STYLE, GW_HWNDPREV, HCURSOR, HHOOK, HICON, HTBOTTOM,
    HTBOTTOMLEFT,
    HTBOTTOMRIGHT, HTCLIENT, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT,
    HWND_NOTOPMOST, HWND_TOP, HWND_TOPMOST, ICON_BIG, ICON_SMALL, IDC_ARROW, IDC_CROSS, IDC_HAND,
    IDC_IBEAM, IDC_NO, IDC_SIZEALL, IDC_SIZENESW, IDC_SIZENS, IDC_SIZENWSE, IDC_SIZEWE, IMAGE_ICON,
    KBDLLHOOKSTRUCT,
    LLKHF_ALTDOWN, LLKHF_INJECTED, LR_DEFAULTSIZE, LR_SHARED, MA_ACTIVATE, MA_NOACTIVATE,
    MINMAXINFO, MSG,
    MSLLHOOKSTRUCT, SC_KEYMENU, SIZE_MINIMIZED, SM_CXICON, SM_CXSMICON, SM_CYICON, SM_CYSMICON,
    SM_SWAPBUTTON, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    SW_HIDE, SW_MINIMIZE, SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE, WA_INACTIVE, WH_KEYBOARD_LL,
    WH_MOUSE_LL, WM_ACTIVATE, WM_APP, WM_CAPTURECHANGED, WM_CHAR, WM_CLIPBOARDUPDATE, WM_CLOSE,
    WM_DESTROY, WM_DPICHANGED, WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE, WM_GETMINMAXINFO, WM_HOTKEY,
    WM_IME_STARTCOMPOSITION, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_NCHITTEST, WM_NCLBUTTONDOWN, WM_NCRBUTTONDOWN, WM_PAINT, WM_RBUTTONDOWN, WM_RBUTTONUP,
    WM_SETCURSOR, WM_SETICON, WM_SETTINGCHANGE, WM_SIZE, WM_SIZING, WM_SYSCOMMAND, WM_SYSKEYDOWN,
    WM_SYSKEYUP, WM_TIMER, WM_XBUTTONDOWN, WM_XBUTTONUP, WNDCLASSW, WS_EX_APPWINDOW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
    WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU,
};

use crate::centered_view::{compute_wide_grid_cols, render_centered};
use crate::context_menu::{
    confirm_dialog, pick_folder, pick_open_file, pick_open_file_with_dir, pick_save_file,
    show_card_context_menu, show_minimal_quick_tools_menu, show_minimal_tag_filter_menu,
    show_snippet_context_menu,
    show_tag_assign_menu, show_tag_delete_menu, show_tray_context_menu, CardMenuChoice,
    SnippetMenuChoice,
};
use crate::gfx::{FontRole, GfxContext, LayeredSurface, RectF, ThumbCache};
use crate::hud_window::{HudTone, QueueHudWindow};
use crate::minimal_view::render_minimal;
use crate::popup_menu;
use crate::pin_window::{
    build_pin_spec_from_card, build_pin_spec_from_snippet, close_all_pin_windows,
    close_pin_windows_for_card, refresh_all_pin_window_themes, spawn_pin_window,
};
use crate::preview_window::PreviewPopup;
use crate::sidebar_view::render_sidebar;
use crate::state::{
    ActiveOverlay, AppState, CardReorderDrag, FocusedField, MiddleAutoScrollDir,
    MiddleAutoScrollVisual, MiddleScrollAxis, PendingDeleteConfirm, ScrollbarGeometry,
    ScrollbarTarget, SidebarView, UiAction,
};
use crate::template_dialog::show_template_input_dialog;
use crate::text_input::position_ime_window;
use crate::widgets::{custom_card_title, draw_middle_autoscroll_anchor};

const MAIN_CLASS_NAME: PCWSTR = w!("CopyBoxMainHostWindow");

const WM_APP_OCR_DONE: u32 = WM_APP + 10;
const WM_APP_BACKFILL_PROGRESS: u32 = WM_APP + 11;
const WM_APP_BACKFILL_DONE: u32 = WM_APP + 12;
const WM_APP_LAN_EVENT: u32 = WM_APP + 13;
const WM_APP_HARDWARE_SYNC: u32 = WM_APP + 14;
const WM_APP_OUTSIDE_CLICK: u32 = WM_APP + 15;
const WM_APP_ANIM_TICK: u32 = WM_APP + 16;
const WM_APP_NOACT_KEY: u32 = WM_APP + 17;
const WM_APP_DROP_EVENT: u32 = WM_APP + 18;
const WM_APP_WIN_V_TOGGLE: u32 = WM_APP + 19;
const WM_APP_MAIN_HK_TOGGLE: u32 = WM_APP + 20;
const WM_APP_QUEUE_BATCH_DONE: u32 = WM_APP + 21;
const WM_APP_QUEUE_NEXT_HOLD: u32 = WM_APP + 22;
const WM_APP_TEXT_EXPAND: u32 = WM_APP + 23;
const WM_APP_BACKUP_DONE: u32 = WM_APP + 24;
const WM_APP_DITTO_IMPORT_DONE: u32 = WM_APP + 25;
const WM_APP_APP_ICON_READY: u32 = WM_APP + 26;
const WM_APP_DOUBLE_TAP_WAKE: u32 = WM_APP + 27;
const WM_APP_DOUBLE_TAP_PRECHECK: u32 = WM_APP + 28;
const WM_APP_RECORD_KEY: u32 = WM_APP + 29;
const WM_APP_FULL_DATA_DONE: u32 = WM_APP + 30;
const WM_APP_UPDATE_CHECK_DONE: u32 = WM_APP + 31;
const WM_APP_MOUSE_WAKE_ARM: u32 = WM_APP + 32;
const WM_APP_MOUSE_WAKE_REPLAY: u32 = WM_APP + 33;
const WM_APP_MOUSE_WAKE_TRIGGER: u32 = WM_APP + 34;
const WM_APP_CANCEL_MIDDLE_SCROLL: u32 = WM_APP + 35;

/// 32/64-bit safe `dwExtraInfo` signature ("CBMW") stamped onto replayed `SendInput` mouse events.
const COPYBOX_SYNTH_MOUSE_EXTRA: usize = 0x4342_4D57;
const LLMHF_INJECTED_FLAG: u32 = 0x0000_0001;

const MOUSE_REPLAY_CLICK: usize = 1;
const MOUSE_REPLAY_DOWN_ONLY: usize = 2;

const MOUSE_WAKE_PHASE_IDLE: u8 = 0;
const MOUSE_WAKE_PHASE_HOLD_PENDING: u8 = 1;
const MOUSE_WAKE_PHASE_SWALLOW_UP: u8 = 2;
const MOUSE_WAKE_PHASE_DOUBLE_WAIT: u8 = 3;
const MOUSE_WAKE_PHASE_DOUBLE_FIRST_DOWN: u8 = 4;
const MOUSE_WAKE_PHASE_PENDING_REPLAY_DOWN: u8 = 5;

const MOUSE_WAKE_DOUBLE_WINDOW_MS: u64 = 320;
const MOUSE_WAKE_DOUBLE_MAX_DOWN_MS: u64 = 240;

static OUTSIDE_MOUSE_HOOK_ARMED: AtomicBool = AtomicBool::new(false);
static MOUSE_WAKE_MODE: AtomicU8 = AtomicU8::new(0);
static MOUSE_WAKE_HOLD_MS: AtomicU32 = AtomicU32::new(350);
static MOUSE_WAKE_DEADZONE_PX: AtomicI32 = AtomicI32::new(8);
static MOUSE_WAKE_DND_MANUAL: AtomicBool = AtomicBool::new(false);
static MOUSE_WAKE_HWND: AtomicIsize = AtomicIsize::new(0);
static MOUSE_WAKE_PHASE: AtomicU8 = AtomicU8::new(MOUSE_WAKE_PHASE_IDLE);
static HOST_VISIBLE_FOR_HOOK: AtomicBool = AtomicBool::new(false);
static MIDDLE_AUTOSCROLL_LOCKED: AtomicBool = AtomicBool::new(false);
static SWALLOW_NEXT_MID_UP: AtomicBool = AtomicBool::new(false);
/// Real-time physical pressed bitmask updated in `low_level_mouse_proc` (bit0=Mid, bit1=X1, bit2=X2)
/// so deferred `MOUSE_REPLAY_DOWN_ONLY` NEVER injects an orphaned DOWN after physical UP!
static MOUSE_PHYS_DOWN_MASK: AtomicU8 = AtomicU8::new(0);
/// Wrapping relative-ms deadline (against `DOUBLE_TAP_EPOCH`) for 2s fullscreen/blacklist bypass.
static MOUSE_WAKE_BYPASS_UNTIL_MS: AtomicU32 = AtomicU32::new(0);
static MOUSE_WAKE_STATE: OnceLock<Mutex<MouseWakeState>> = OnceLock::new();
static EXPANDER_PENDING_QUEUE: OnceLock<Mutex<VecDeque<(i64, usize)>>> = OnceLock::new();

fn expander_pending_queue() -> &'static Mutex<VecDeque<(i64, usize)>> {
    EXPANDER_PENDING_QUEUE.get_or_init(|| Mutex::new(VecDeque::new()))
}

fn mouse_wake_state() -> &'static Mutex<MouseWakeState> {
    MOUSE_WAKE_STATE.get_or_init(|| Mutex::new(MouseWakeState::new()))
}

fn mouse_wake_is_bypassed(now_ms: u64) -> bool {
    let until = MOUSE_WAKE_BYPASS_UNTIL_MS.load(Ordering::Relaxed);
    if until == 0 {
        return false;
    }
    let now32 = now_ms as u32;
    let remaining = until.wrapping_sub(now32);
    remaining > 0 && remaining <= 10_000
}

fn arm_mouse_wake_bypass_2s() {
    let until = (double_tap_now_ms() as u32).wrapping_add(2000);
    MOUSE_WAKE_BYPASS_UNTIL_MS.store(if until == 0 { 1 } else { until }, Ordering::Relaxed);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MouseWakeButton {
    Middle,
    X1,
    X2,
}

impl MouseWakeButton {
    const fn to_lparam(self) -> isize {
        match self {
            Self::Middle => 1,
            Self::X1 => 2,
            Self::X2 => 3,
        }
    }

    const fn phys_bit(self) -> u8 {
        match self {
            Self::Middle => 1 << 0,
            Self::X1 => 1 << 1,
            Self::X2 => 1 << 2,
        }
    }

    const fn from_lparam(v: isize) -> Option<Self> {
        match v {
            1 => Some(Self::Middle),
            2 => Some(Self::X1),
            3 => Some(Self::X2),
            _ => None,
        }
    }

    const fn target_for_mode(mode: MouseWakeMode) -> Option<Self> {
        match mode {
            MouseWakeMode::Off => None,
            MouseWakeMode::MiddleHold | MouseWakeMode::MiddleDouble => Some(Self::Middle),
            MouseWakeMode::XButton1Hold => Some(Self::X1),
            MouseWakeMode::XButton2Hold => Some(Self::X2),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MouseWakeStage {
    Idle,
    HoldPending {
        button: MouseWakeButton,
        down_x: i32,
        down_y: i32,
        down_ms: u64,
        seq: u32,
    },
    /// Drag/chord/DND canceled HoldPending and asked the main thread to replay DOWN_ONLY;
    /// if physical UP arrives BEFORE main thread replays DOWN, upgrades safely to REPLAY_CLICK
    /// so the OS can NEVER receive an orphaned DOWN causing stuck-middle-button!
    PendingReplayDown {
        button: MouseWakeButton,
        seq: u32,
        armed_at_ms: u64,
    },
    SwallowUp {
        button: MouseWakeButton,
        armed_at_ms: u64,
    },
    DoubleFirstDown {
        down_x: i32,
        down_y: i32,
        down_ms: u64,
    },
    DoubleWaitSecond {
        up_x: i32,
        up_y: i32,
        first_up_ms: u64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MouseWakeDecision {
    PassThrough,
    SwallowOnly,
    SwallowAndArmHold {
        seq: u32,
        button: MouseWakeButton,
    },
    SwallowAndReplayClick {
        button: MouseWakeButton,
    },
    PassAndReplayDown {
        seq: u32,
        button: MouseWakeButton,
    },
    SwallowAndTriggerDouble {
        button: MouseWakeButton,
    },
}

struct MouseWakeState {
    stage: MouseWakeStage,
    next_seq: u32,
}

impl MouseWakeState {
    const fn new() -> Self {
        Self {
            stage: MouseWakeStage::Idle,
            next_seq: 1,
        }
    }

    fn alloc_seq(&mut self) -> u32 {
        // Keep within 24 bits (1..=0x00FF_FFFF) so `(seq << 8) | kind` fits 32-bit WPARAM cleanly!
        let s = self.next_seq;
        let next = s.wrapping_add(1) & 0x00FF_FFFF;
        self.next_seq = if next == 0 { 1 } else { next };
        s
    }

    fn phase_code(&self) -> u8 {
        match self.stage {
            MouseWakeStage::Idle => MOUSE_WAKE_PHASE_IDLE,
            MouseWakeStage::HoldPending { .. } => MOUSE_WAKE_PHASE_HOLD_PENDING,
            MouseWakeStage::PendingReplayDown { .. } => MOUSE_WAKE_PHASE_PENDING_REPLAY_DOWN,
            MouseWakeStage::SwallowUp { .. } => MOUSE_WAKE_PHASE_SWALLOW_UP,
            MouseWakeStage::DoubleFirstDown { .. } => MOUSE_WAKE_PHASE_DOUBLE_FIRST_DOWN,
            MouseWakeStage::DoubleWaitSecond { .. } => MOUSE_WAKE_PHASE_DOUBLE_WAIT,
        }
    }

    fn reset(&mut self) {
        self.stage = MouseWakeStage::Idle;
    }

    fn classify_button_event(msg: u32, mouse_data: u32) -> Option<(MouseWakeButton, bool)> {
        match msg {
            WM_MBUTTONDOWN => Some((MouseWakeButton::Middle, true)),
            WM_MBUTTONUP => Some((MouseWakeButton::Middle, false)),
            WM_XBUTTONDOWN | WM_XBUTTONUP => {
                let xbtn = ((mouse_data >> 16) & 0xFFFF) as u16;
                let btn = match xbtn {
                    1 => MouseWakeButton::X1,
                    2 => MouseWakeButton::X2,
                    _ => return None,
                };
                Some((btn, msg == WM_XBUTTONDOWN))
            }
            _ => None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn feed_event(
        &mut self,
        mode: MouseWakeMode,
        hold_ms: u32,
        deadzone_px: i32,
        msg: u32,
        mouse_data: u32,
        x: i32,
        y: i32,
        other_keys_down: bool,
        now_ms: u64,
    ) -> MouseWakeDecision {
        // 1. Defensive stale-state watchdog so missed UP across UAC/elevated apps never wedges input.
        match self.stage {
            MouseWakeStage::SwallowUp { armed_at_ms, .. }
                if now_ms.saturating_sub(armed_at_ms) > 4000 =>
            {
                self.stage = MouseWakeStage::Idle;
            }
            MouseWakeStage::PendingReplayDown { armed_at_ms, .. }
                if now_ms.saturating_sub(armed_at_ms) > 600 =>
            {
                self.stage = MouseWakeStage::Idle;
            }
            MouseWakeStage::HoldPending { down_ms, .. }
                if now_ms.saturating_sub(down_ms) > hold_ms as u64 + 3000 =>
            {
                self.stage = MouseWakeStage::Idle;
            }
            MouseWakeStage::DoubleFirstDown { down_ms, .. }
                if now_ms.saturating_sub(down_ms) > MOUSE_WAKE_DOUBLE_MAX_DOWN_MS + 500 =>
            {
                self.stage = MouseWakeStage::Idle;
            }
            MouseWakeStage::DoubleWaitSecond { first_up_ms, .. }
                if now_ms.saturating_sub(first_up_ms) > MOUSE_WAKE_DOUBLE_WINDOW_MS =>
            {
                self.stage = MouseWakeStage::Idle;
            }
            _ => {}
        }

        let Some(target_btn) = MouseWakeButton::target_for_mode(mode) else {
            self.stage = MouseWakeStage::Idle;
            return MouseWakeDecision::PassThrough;
        };
        let dz = deadzone_px.clamp(6, 24) as i64;
        let dz_sq = dz * dz;
        let dbl_dz = (dz + 4).max(12);
        let dbl_dz_sq = dbl_dz * dbl_dz;

        // 1b. PendingReplayDown: physical UP arrived BEFORE main thread pumped WM_APP_MOUSE_WAKE_REPLAY(DOWN_ONLY).
        // Swallow this UP and upgrade cleanly to a paired DOWN+UP click; the stale DOWN_ONLY is ignored!
        if let MouseWakeStage::PendingReplayDown { button, .. } = self.stage {
            if let Some((ev_btn, is_down)) = Self::classify_button_event(msg, mouse_data) {
                if ev_btn == button {
                    self.stage = MouseWakeStage::Idle;
                    if !is_down {
                        return MouseWakeDecision::SwallowAndReplayClick { button };
                    }
                    // Fresh DOWN -> fall through to Idle handling
                } else {
                    return MouseWakeDecision::PassThrough;
                }
            } else {
                return MouseWakeDecision::PassThrough;
            }
        }

        // 2. SwallowUp stage: absorb the paired UP after a triggered hold/double wake.
        if let MouseWakeStage::SwallowUp { button, .. } = self.stage {
            if let Some((ev_btn, is_down)) = Self::classify_button_event(msg, mouse_data) {
                if ev_btn == button {
                    if !is_down {
                        self.stage = MouseWakeStage::Idle;
                        return MouseWakeDecision::SwallowOnly;
                    }
                    self.stage = MouseWakeStage::Idle;
                } else {
                    return MouseWakeDecision::PassThrough;
                }
            } else {
                return MouseWakeDecision::PassThrough;
            }
        }

        // 3. HoldPending stage (only active during Hold modes while target button is pressed).
        if let MouseWakeStage::HoldPending {
            button,
            down_x,
            down_y,
            seq,
            ..
        } = self.stage
        {
            if msg == WM_MOUSEMOVE {
                let dx = (x - down_x) as i64;
                let dy = (y - down_y) as i64;
                if dx * dx + dy * dy > dz_sq {
                    self.stage = MouseWakeStage::PendingReplayDown {
                        button,
                        seq,
                        armed_at_ms: now_ms,
                    };
                    return MouseWakeDecision::PassAndReplayDown { seq, button };
                }
                return MouseWakeDecision::PassThrough;
            }
            if let Some((ev_btn, is_down)) = Self::classify_button_event(msg, mouse_data) {
                if ev_btn == button {
                    if !is_down {
                        self.stage = MouseWakeStage::Idle;
                        return MouseWakeDecision::SwallowAndReplayClick { button };
                    }
                    return MouseWakeDecision::SwallowOnly;
                }
                if is_down {
                    self.stage = MouseWakeStage::PendingReplayDown {
                        button,
                        seq,
                        armed_at_ms: now_ms,
                    };
                    return MouseWakeDecision::PassAndReplayDown { seq, button };
                }
            }
            if msg == WM_LBUTTONDOWN
                || msg == WM_RBUTTONDOWN
                || msg == WM_MOUSEWHEEL
                || msg == WM_MOUSEHWHEEL
            {
                self.stage = MouseWakeStage::PendingReplayDown {
                    button,
                    seq,
                    armed_at_ms: now_ms,
                };
                return MouseWakeDecision::PassAndReplayDown { seq, button };
            }
            return MouseWakeDecision::PassThrough;
        }

        // 4. Double-click Middle mode (zero latency on 1st click, swallow 2nd click + trigger).
        if mode == MouseWakeMode::MiddleDouble {
            match self.stage {
                MouseWakeStage::DoubleFirstDown {
                    down_x,
                    down_y,
                    down_ms,
                } => {
                    if let Some((ev_btn, is_down)) = Self::classify_button_event(msg, mouse_data) {
                        if ev_btn == MouseWakeButton::Middle && !is_down {
                            let dx = (x - down_x) as i64;
                            let dy = (y - down_y) as i64;
                            if now_ms.saturating_sub(down_ms) <= MOUSE_WAKE_DOUBLE_MAX_DOWN_MS
                                && dx * dx + dy * dy <= dbl_dz_sq
                            {
                                self.stage = MouseWakeStage::DoubleWaitSecond {
                                    up_x: x,
                                    up_y: y,
                                    first_up_ms: now_ms,
                                };
                            } else {
                                self.stage = MouseWakeStage::Idle;
                            }
                            return MouseWakeDecision::PassThrough;
                        }
                    }
                    if msg == WM_LBUTTONDOWN
                        || msg == WM_RBUTTONDOWN
                        || msg == WM_MOUSEWHEEL
                        || msg == WM_MOUSEHWHEEL
                    {
                        self.stage = MouseWakeStage::Idle;
                    }
                    return MouseWakeDecision::PassThrough;
                }
                MouseWakeStage::DoubleWaitSecond {
                    up_x,
                    up_y,
                    first_up_ms,
                } => {
                    if let Some((ev_btn, is_down)) = Self::classify_button_event(msg, mouse_data) {
                        if ev_btn == MouseWakeButton::Middle && is_down {
                            let dx = (x - up_x) as i64;
                            let dy = (y - up_y) as i64;
                            if !other_keys_down
                                && now_ms.saturating_sub(first_up_ms) <= MOUSE_WAKE_DOUBLE_WINDOW_MS
                                && dx * dx + dy * dy <= dbl_dz_sq
                            {
                                self.stage = MouseWakeStage::SwallowUp {
                                    button: MouseWakeButton::Middle,
                                    armed_at_ms: now_ms,
                                };
                                return MouseWakeDecision::SwallowAndTriggerDouble {
                                    button: MouseWakeButton::Middle,
                                };
                            }
                            if !other_keys_down {
                                self.stage = MouseWakeStage::DoubleFirstDown {
                                    down_x: x,
                                    down_y: y,
                                    down_ms: now_ms,
                                };
                            } else {
                                self.stage = MouseWakeStage::Idle;
                            }
                            return MouseWakeDecision::PassThrough;
                        }
                    }
                    if msg == WM_LBUTTONDOWN
                        || msg == WM_RBUTTONDOWN
                        || msg == WM_MOUSEWHEEL
                        || msg == WM_MOUSEHWHEEL
                    {
                        self.stage = MouseWakeStage::Idle;
                    }
                    return MouseWakeDecision::PassThrough;
                }
                MouseWakeStage::Idle => {
                    if let Some((ev_btn, is_down)) = Self::classify_button_event(msg, mouse_data) {
                        if ev_btn == MouseWakeButton::Middle && is_down && !other_keys_down {
                            self.stage = MouseWakeStage::DoubleFirstDown {
                                down_x: x,
                                down_y: y,
                                down_ms: now_ms,
                            };
                        }
                    }
                    return MouseWakeDecision::PassThrough;
                }
                _ => return MouseWakeDecision::PassThrough,
            }
        }

        // 5. Idle + Hold modes (MiddleHold / XButton1Hold / XButton2Hold).
        if let Some((ev_btn, is_down)) = Self::classify_button_event(msg, mouse_data) {
            if ev_btn == target_btn && is_down && !other_keys_down {
                let seq = self.alloc_seq();
                self.stage = MouseWakeStage::HoldPending {
                    button: target_btn,
                    down_x: x,
                    down_y: y,
                    down_ms: now_ms,
                    seq,
                };
                return MouseWakeDecision::SwallowAndArmHold {
                    seq,
                    button: target_btn,
                };
            }
        }
        MouseWakeDecision::PassThrough
    }

    /// Consumes a matching `PendingReplayDown(seq)` right before the main thread replays `DOWN_ONLY`.
    /// Returns `Some(button)` ONLY if physical `UP` has NOT already arrived and upgraded it to CLICK.
    fn consume_pending_replay_down(&mut self, seq: u32) -> Option<MouseWakeButton> {
        if let MouseWakeStage::PendingReplayDown {
            button,
            seq: cur_seq,
            ..
        } = self.stage
        {
            if cur_seq == seq {
                self.stage = MouseWakeStage::Idle;
                return Some(button);
            }
        }
        None
    }

    fn on_arm_dnd_abort(&mut self, seq: u32) -> Option<MouseWakeButton> {
        if let MouseWakeStage::HoldPending {
            button,
            seq: cur_seq,
            ..
        } = self.stage
        {
            if cur_seq == seq {
                self.stage = MouseWakeStage::Idle;
                return Some(button);
            }
        }
        None
    }

    fn on_hold_timer_fired(&mut self, seq: u32, now_ms: u64) -> Option<MouseWakeButton> {
        if let MouseWakeStage::HoldPending {
            button,
            seq: cur_seq,
            ..
        } = self.stage
        {
            if cur_seq == seq {
                self.stage = MouseWakeStage::SwallowUp {
                    button,
                    armed_at_ms: now_ms,
                };
                return Some(button);
            }
        }
        None
    }

    /// Clears `SwallowUp` when a `MiddleDouble` wake was aborted on the main thread (DND/blacklist)
    /// so we can cleanly replay the swallowed 2nd click instead of black-holing it.
    fn clear_swallow_up_for(&mut self, button: MouseWakeButton) -> bool {
        if let MouseWakeStage::SwallowUp { button: b, .. } = self.stage {
            if b == button {
                self.stage = MouseWakeStage::Idle;
                return true;
            }
        }
        false
    }
}

fn are_chord_mouse_or_mod_keys_down(mode: MouseWakeMode) -> bool {
    unsafe {
        let down = |vk: i32| ((GetAsyncKeyState(vk) as u16) & 0x8000) != 0;
        if down(VK_CONTROL.0 as i32)
            || down(VK_MENU.0 as i32)
            || down(VK_SHIFT.0 as i32)
            || down(VK_LWIN.0 as i32)
            || down(VK_RWIN.0 as i32)
            || down(VK_LBUTTON.0 as i32)
            || down(VK_RBUTTON.0 as i32)
        {
            return true;
        }
        if matches!(
            mode,
            MouseWakeMode::XButton1Hold | MouseWakeMode::XButton2Hold
        ) && down(VK_MBUTTON.0 as i32)
        {
            return true;
        }
        false
    }
}

fn replay_synthetic_mouse_button(button: MouseWakeButton, replay_kind: usize) {
    let (down_flag, up_flag, data) = match button {
        MouseWakeButton::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0u32),
        MouseWakeButton::X1 => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 1u32),
        MouseWakeButton::X2 => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 2u32),
    };
    let make_mi = |flags, mouse_data| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: mouse_data,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: COPYBOX_SYNTH_MOUSE_EXTRA,
            },
        },
    };
    unsafe {
        if replay_kind == MOUSE_REPLAY_CLICK {
            let inputs = [make_mi(down_flag, data), make_mi(up_flag, data)];
            let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        } else if replay_kind == MOUSE_REPLAY_DOWN_ONLY {
            let inputs = [make_mi(down_flag, data)];
            let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        }
    }
}

static WM_TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

enum FullDataJobResult {
    ExportOk(FullDataExportReport),
    ImportOk(FullDataImportReport),
    Err(String),
}

enum BackupJobResult {
    ExportOk { tags: usize, snips: usize, encrypted: bool },
    ExportErr,
    ImportOk(ProfileBackupPackage),
    ImportWrongPwd,
    ImportInvalidFile,
}

struct ExpanderRuntime {
    prefix: String,
    aliases: Vec<(i64, String)>,
    buffer: TextExpanderBuffer,
}

static EXPANDER_ENABLED: AtomicBool = AtomicBool::new(false);
static EXPANDER_RUNTIME: OnceLock<Mutex<ExpanderRuntime>> = OnceLock::new();

static DOUBLE_TAP_MODE: AtomicU8 = AtomicU8::new(0);
static DOUBLE_TAP_INTERVAL_MS: AtomicU32 = AtomicU32::new(300);
static DOUBLE_TAP_DND_FULLSCREEN: AtomicBool = AtomicBool::new(true);
static DOUBLE_TAP_DND_MANUAL: AtomicBool = AtomicBool::new(false);
static DOUBLE_TAP_HIDING_ANIM: AtomicBool = AtomicBool::new(false);
static DOUBLE_TAP_PRECHECK_HWND: AtomicIsize = AtomicIsize::new(0);
static DOUBLE_TAP_PRECHECK_BLOCKED: AtomicBool = AtomicBool::new(false);
static DOUBLE_TAP_EPOCH: OnceLock<Instant> = OnceLock::new();
static DOUBLE_TAP_STATE: OnceLock<Mutex<DoubleTapState>> = OnceLock::new();

fn double_tap_now_ms() -> u64 {
    DOUBLE_TAP_EPOCH
        .get_or_init(Instant::now)
        .elapsed()
        .as_millis() as u64
}

fn double_tap_state() -> &'static Mutex<DoubleTapState> {
    DOUBLE_TAP_STATE.get_or_init(|| Mutex::new(DoubleTapState::new()))
}

fn reset_double_tap_state_nonblocking() {
    if DOUBLE_TAP_MODE.load(Ordering::Relaxed) != 0 {
        if let Ok(mut dt) = double_tap_state().try_lock() {
            dt.stage = DoubleTapStage::Idle;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DoubleTapDecision {
    PassThrough,
    /// DoubleV 1st V released cleanly: ask UI thread asynchronously to precheck fullscreen DND /
    /// password-manager blacklist / modal dialog so the 2nd V can decide in O(1) with ZERO hook RPC!
    PrecheckVv,
    /// DoubleV 2nd V KeyDown matched: swallow 2nd V so target/IME only ever receives 1 'v', and wake CopyBox.
    TriggerSwallow,
    /// Paired KeyUp (or repeat KeyDown) of a swallowed 2nd V: swallow cleanly.
    SwallowOnly,
    /// DoubleAlt 2nd Alt KeyDown matched: inject `0xE8` menu mask BEFORE Alt release to prevent menu bar focus.
    MaskAlt,
    /// DoubleCtrl / DoubleAlt 2nd bare release matched: pass KeyUp normally and toggle CopyBox.
    TriggerPass,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DoubleTapStage {
    Idle,
    FirstDown {
        down_ms: u64,
        fg_hwnd: isize,
        vk: u16,
        repeated: bool,
    },
    WaitingSecond {
        up_ms: u64,
        fg_hwnd: isize,
        vk: u16,
    },
    SecondDown {
        down_ms: u64,
        fg_hwnd: isize,
        vk: u16,
        repeated: bool,
    },
}

#[derive(Debug)]
struct DoubleTapState {
    stage: DoubleTapStage,
    prev_was_word_char: bool,
    last_word_ms: u64,
    last_fg_hwnd: isize,
    swallow_v_up: bool,
    swallow_v_up_ms: u64,
}

impl DoubleTapState {
    const MAX_TAP_HOLD_MS: u64 = 380;
    const WORD_BOUNDARY_MS: u64 = 600;
    const SWALLOW_UP_TIMEOUT_MS: u64 = 600;

    fn new() -> Self {
        Self {
            stage: DoubleTapStage::Idle,
            prev_was_word_char: false,
            last_word_ms: 0,
            last_fg_hwnd: 0,
            swallow_v_up: false,
            swallow_v_up_ms: 0,
        }
    }

    fn reset(&mut self) {
        self.stage = DoubleTapStage::Idle;
        self.prev_was_word_char = false;
        self.last_word_ms = 0;
        self.swallow_v_up = false;
        self.swallow_v_up_ms = 0;
    }

    fn reset_on_mouse_click(&mut self) {
        self.stage = DoubleTapStage::Idle;
        self.prev_was_word_char = false;
        self.last_word_ms = 0;
    }

    fn cancel_vv_swallow(&mut self) {
        self.swallow_v_up = false;
        self.swallow_v_up_ms = 0;
    }

    /// Word-boundary character classifier for `DoubleV`.
    /// Intentionally excludes main-row digits `0-9` so picking a Chinese IME candidate with `1..9`
    /// allows immediate `vv` wakeup right after committing a phrase!
    fn is_word_char_vk(vk: u16) -> bool {
        (0x41..=0x5A).contains(&vk) || vk == 0xBD
    }

    fn is_modifier_only_vk(vk: u16) -> bool {
        vk == VK_CONTROL.0
            || vk == VK_LCONTROL.0
            || vk == VK_RCONTROL.0
            || vk == VK_MENU.0
            || vk == VK_LMENU.0
            || vk == VK_RMENU.0
            || vk == VK_SHIFT.0
            || vk == VK_LSHIFT.0
            || vk == VK_RSHIFT.0
            || vk == VK_LWIN.0
            || vk == VK_RWIN.0
    }

    #[allow(clippy::too_many_arguments)]
    fn feed_key(
        &mut self,
        mode: DoubleTapWakeMode,
        interval_ms: u64,
        msg: u32,
        vk: u16,
        ctrl: bool,
        alt: bool,
        shift: bool,
        win: bool,
        caps_lock: bool,
        fg_hwnd: isize,
        copybox_visible: bool,
        now_ms: u64,
    ) -> DoubleTapDecision {
        let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
        let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
        if !is_down && !is_up {
            return DoubleTapDecision::PassThrough;
        }

        // Expire any orphaned swallow_v_up guard (e.g. UAC / lock screen lost the KeyUp)
        if self.swallow_v_up
            && now_ms.saturating_sub(self.swallow_v_up_ms) > Self::SWALLOW_UP_TIMEOUT_MS
        {
            self.swallow_v_up = false;
            self.swallow_v_up_ms = 0;
        }

        // Always consume the paired KeyUp (and any held key-repeat) of a swallowed 2nd 'V'
        if self.swallow_v_up && vk == VK_V.0 {
            if is_up {
                self.swallow_v_up = false;
                self.swallow_v_up_ms = 0;
            }
            return DoubleTapDecision::SwallowOnly;
        }

        if fg_hwnd != self.last_fg_hwnd {
            self.stage = DoubleTapStage::Idle;
            self.prev_was_word_char = false;
            self.last_word_ms = 0;
            self.last_fg_hwnd = fg_hwnd;
        }

        match mode {
            DoubleTapWakeMode::Off => {
                self.stage = DoubleTapStage::Idle;
                self.prev_was_word_char = false;
                DoubleTapDecision::PassThrough
            }
            DoubleTapWakeMode::DoubleV => self.feed_double_v(
                interval_ms,
                is_down,
                is_up,
                vk,
                ctrl,
                alt,
                shift,
                win,
                caps_lock,
                fg_hwnd,
                copybox_visible,
                now_ms,
            ),
            DoubleTapWakeMode::DoubleCtrl => self.feed_double_modifier(
                interval_ms,
                is_down,
                is_up,
                vk,
                vk == VK_CONTROL.0 || vk == VK_LCONTROL.0 || vk == VK_RCONTROL.0,
                alt || shift || win,
                false,
                fg_hwnd,
                now_ms,
            ),
            DoubleTapWakeMode::DoubleAlt => self.feed_double_modifier(
                interval_ms,
                is_down,
                is_up,
                vk,
                vk == VK_MENU.0 || vk == VK_LMENU.0 || vk == VK_RMENU.0,
                ctrl || shift || win,
                true,
                fg_hwnd,
                now_ms,
            ),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn feed_double_v(
        &mut self,
        interval_ms: u64,
        is_down: bool,
        is_up: bool,
        vk: u16,
        ctrl: bool,
        alt: bool,
        shift: bool,
        win: bool,
        caps_lock: bool,
        fg_hwnd: isize,
        copybox_visible: bool,
        now_ms: u64,
    ) -> DoubleTapDecision {
        // Never intercept 'V' while CopyBox itself is open (searching "vv", editing cards, etc.)
        if copybox_visible {
            self.stage = DoubleTapStage::Idle;
            self.prev_was_word_char = false;
            return DoubleTapDecision::PassThrough;
        }

        let any_mod = ctrl || alt || shift || win;
        if vk == VK_V.0 {
            if is_down {
                if any_mod || caps_lock {
                    self.stage = DoubleTapStage::Idle;
                    if (shift || caps_lock) && !ctrl && !alt && !win {
                        // Uppercase 'V' typed (e.g. "VVIP" with CapsLock or Shift+V)
                        self.prev_was_word_char = true;
                        self.last_word_ms = now_ms;
                    } else {
                        // Ctrl+V / Alt+V / Win+V -> fresh boundary afterwards
                        self.prev_was_word_char = false;
                    }
                    return DoubleTapDecision::PassThrough;
                }

                match self.stage {
                    DoubleTapStage::Idle => {
                        let in_word = self.prev_was_word_char
                            && now_ms.saturating_sub(self.last_word_ms) < Self::WORD_BOUNDARY_MS;
                        if in_word {
                            // Mid-word 'v' (e.g. "savvy", pinyin "lv"/"nv"): stay Idle & keep word guard active!
                            self.prev_was_word_char = true;
                            self.last_word_ms = now_ms;
                        } else {
                            self.stage = DoubleTapStage::FirstDown {
                                down_ms: now_ms,
                                fg_hwnd,
                                vk,
                                repeated: false,
                            };
                        }
                    }
                    DoubleTapStage::FirstDown { .. } => {
                        // Long-press hardware auto-repeat of 'V' is NEVER a double-tap!
                        self.stage = DoubleTapStage::Idle;
                        self.prev_was_word_char = true;
                        self.last_word_ms = now_ms;
                    }
                    DoubleTapStage::WaitingSecond {
                        up_ms,
                        fg_hwnd: saved_fg,
                        ..
                    } => {
                        let gap = now_ms.saturating_sub(up_ms);
                        if fg_hwnd == saved_fg && gap <= interval_ms {
                            self.stage = DoubleTapStage::Idle;
                            self.prev_was_word_char = false;
                            self.swallow_v_up = true;
                            self.swallow_v_up_ms = now_ms;
                            return DoubleTapDecision::TriggerSwallow;
                        } else if gap >= Self::WORD_BOUNDARY_MS {
                            self.stage = DoubleTapStage::FirstDown {
                                down_ms: now_ms,
                                fg_hwnd,
                                vk,
                                repeated: false,
                            };
                        } else {
                            self.stage = DoubleTapStage::Idle;
                            self.prev_was_word_char = true;
                            self.last_word_ms = now_ms;
                        }
                    }
                    DoubleTapStage::SecondDown { .. } => {
                        self.stage = DoubleTapStage::Idle;
                    }
                }
            } else if is_up {
                if let DoubleTapStage::FirstDown {
                    down_ms,
                    fg_hwnd: saved_fg,
                    repeated,
                    ..
                } = self.stage
                {
                    if !any_mod
                        && !caps_lock
                        && !repeated
                        && fg_hwnd == saved_fg
                        && now_ms.saturating_sub(down_ms) <= Self::MAX_TAP_HOLD_MS
                    {
                        self.stage = DoubleTapStage::WaitingSecond {
                            up_ms: now_ms,
                            fg_hwnd,
                            vk,
                        };
                        return DoubleTapDecision::PrecheckVv;
                    } else {
                        self.stage = DoubleTapStage::Idle;
                        self.prev_was_word_char = true;
                        self.last_word_ms = now_ms;
                    }
                }
            }
            return DoubleTapDecision::PassThrough;
        }

        // Any other key cancels pending VV sequence and updates word-boundary context
        if is_down {
            self.stage = DoubleTapStage::Idle;
            if Self::is_modifier_only_vk(vk) {
                // Pressing standalone modifier does not start a word
            } else if ctrl || alt || win {
                // Shortcuts (Ctrl+C, Ctrl+A, etc.) clear word context
                self.prev_was_word_char = false;
            } else if Self::is_word_char_vk(vk) {
                self.prev_was_word_char = true;
                self.last_word_ms = now_ms;
            } else {
                // Space, Enter, Tab, Backspace, digits (IME candidate pick), arrows, punctuation -> clean boundary
                self.prev_was_word_char = false;
            }
        }
        DoubleTapDecision::PassThrough
    }

    #[allow(clippy::too_many_arguments)]
    fn feed_double_modifier(
        &mut self,
        interval_ms: u64,
        is_down: bool,
        is_up: bool,
        vk: u16,
        is_target_mod: bool,
        other_mod_down: bool,
        is_alt_mode: bool,
        fg_hwnd: isize,
        now_ms: u64,
    ) -> DoubleTapDecision {
        if !is_target_mod {
            // Any non-target key (e.g. C/V/A/Tab/Shift) immediately aborts the double-tap sequence!
            self.stage = DoubleTapStage::Idle;
            return DoubleTapDecision::PassThrough;
        }

        if other_mod_down {
            // Combinations like Ctrl+Shift (IME switch) or Ctrl+Alt never count as bare taps
            self.stage = DoubleTapStage::Idle;
            return DoubleTapDecision::PassThrough;
        }

        if is_down {
            match self.stage {
                DoubleTapStage::Idle => {
                    self.stage = DoubleTapStage::FirstDown {
                        down_ms: now_ms,
                        fg_hwnd,
                        vk,
                        repeated: false,
                    };
                }
                DoubleTapStage::FirstDown {
                    down_ms,
                    fg_hwnd: saved_fg,
                    vk: first_vk,
                    ..
                } => {
                    if vk == first_vk {
                        // Long-press key repeat -> mark repeated so release will NOT advance to WaitingSecond
                        self.stage = DoubleTapStage::FirstDown {
                            down_ms,
                            fg_hwnd: saved_fg,
                            vk: first_vk,
                            repeated: true,
                        };
                    } else {
                        // Opposite side modifier pressed simultaneously -> abort cleanly
                        self.stage = DoubleTapStage::Idle;
                    }
                }
                DoubleTapStage::WaitingSecond {
                    up_ms,
                    fg_hwnd: saved_fg,
                    vk: first_vk,
                } => {
                    if vk == first_vk
                        && fg_hwnd == saved_fg
                        && now_ms.saturating_sub(up_ms) <= interval_ms
                    {
                        self.stage = DoubleTapStage::SecondDown {
                            down_ms: now_ms,
                            fg_hwnd,
                            vk,
                            repeated: false,
                        };
                        if is_alt_mode {
                            return DoubleTapDecision::MaskAlt;
                        }
                    } else {
                        self.stage = DoubleTapStage::FirstDown {
                            down_ms: now_ms,
                            fg_hwnd,
                            vk,
                            repeated: false,
                        };
                    }
                }
                DoubleTapStage::SecondDown {
                    down_ms,
                    fg_hwnd: saved_fg,
                    vk: second_vk,
                    ..
                } => {
                    if vk == second_vk {
                        self.stage = DoubleTapStage::SecondDown {
                            down_ms,
                            fg_hwnd: saved_fg,
                            vk: second_vk,
                            repeated: true,
                        };
                    } else {
                        self.stage = DoubleTapStage::Idle;
                    }
                }
            }
        } else if is_up {
            match self.stage {
                DoubleTapStage::FirstDown {
                    down_ms,
                    fg_hwnd: saved_fg,
                    vk: first_vk,
                    repeated,
                } => {
                    if vk == first_vk
                        && !repeated
                        && fg_hwnd == saved_fg
                        && now_ms.saturating_sub(down_ms) <= Self::MAX_TAP_HOLD_MS
                    {
                        self.stage = DoubleTapStage::WaitingSecond {
                            up_ms: now_ms,
                            fg_hwnd,
                            vk: first_vk,
                        };
                    } else {
                        self.stage = DoubleTapStage::Idle;
                    }
                }
                DoubleTapStage::SecondDown {
                    down_ms,
                    fg_hwnd: saved_fg,
                    vk: second_vk,
                    repeated,
                } => {
                    self.stage = DoubleTapStage::Idle;
                    if vk == second_vk
                        && !repeated
                        && fg_hwnd == saved_fg
                        && now_ms.saturating_sub(down_ms) <= Self::MAX_TAP_HOLD_MS
                    {
                        return DoubleTapDecision::TriggerPass;
                    }
                }
                _ => {
                    self.stage = DoubleTapStage::Idle;
                }
            }
        }
        DoubleTapDecision::PassThrough
    }
}

/// Checks whether sending 1 leading Backspace before Ctrl+V is safe for `fg` after a VV wake.
/// Delegates to zero-heap-allocation shell/dialog focus inspection in `copybox_win::window_fx`.
fn is_vv_erase_safe_target(fg: HWND) -> bool {
    is_vv_leading_backspace_safe_target(fg)
}

fn expander_runtime() -> &'static Mutex<ExpanderRuntime> {
    EXPANDER_RUNTIME.get_or_init(|| {
        Mutex::new(ExpanderRuntime {
            prefix: ";;".to_string(),
            aliases: Vec::new(),
            buffer: TextExpanderBuffer::new(),
        })
    })
}

static ACTIVE_HOOK_HWND: AtomicIsize = AtomicIsize::new(0);
static ACTIVE_KB_HOOK_HWND: AtomicIsize = AtomicIsize::new(0);
static HOST_ABOVE_FOREGROUND: AtomicBool = AtomicBool::new(true);
static KB_HOOK_ARMED: AtomicBool = AtomicBool::new(false);
static KB_HOOK_STICKY: AtomicBool = AtomicBool::new(false);
static KB_HOOK_MULTI_SELECT: AtomicBool = AtomicBool::new(false);
static KB_HOOK_FROM_HOTKEY: AtomicBool = AtomicBool::new(false);
static KB_HOOK_SEARCH_ACTIVE: AtomicBool = AtomicBool::new(false);
static KB_HOOK_WIDE_GRID: AtomicBool = AtomicBool::new(false);
static RECORD_HK_ARMED: AtomicBool = AtomicBool::new(false);
// 256-bit lock-free bitmap of non-modifier VKs whose WM_KEYDOWN was swallowed by no-activate
// navigation/search, using `[AtomicU32; 8]` so 32-bit x86 emits single-instruction native atomics
// (no `lock cmpxchg8b` loop!) and matching WM_KEYUP events are cleanly consumed without leaking.
static KB_SEARCH_SWALLOWED_UP: [AtomicU32; 8] = [
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
];
static KB_SWALLOWED_LAST_MS: AtomicU32 = AtomicU32::new(0);
const NOACT_MOD_CAPS: isize = 1 << 4;
const NOACT_MOD_SEARCH: isize = 1 << 5;

#[inline]
fn nonzero_now_ms32() -> u32 {
    let t = double_tap_now_ms() as u32;
    if t == 0 { 1 } else { t }
}

fn expire_stale_swallowed_vks_if_needed() {
    let last = KB_SWALLOWED_LAST_MS.load(Ordering::Relaxed);
    if last == 0 {
        return;
    }
    let now = nonzero_now_ms32();
    if now.wrapping_sub(last) > 650 {
        clear_all_swallowed_vks();
    }
}

fn mark_search_swallowed_vk(vk: u16) {
    if vk < 256 {
        let word = (vk >> 5) as usize;
        let bit = 1u32 << (vk & 31);
        KB_SEARCH_SWALLOWED_UP[word].fetch_or(bit, Ordering::Relaxed);
        KB_SWALLOWED_LAST_MS.store(nonzero_now_ms32(), Ordering::Relaxed);
    }
}

fn is_search_swallowed_vk(vk: u16) -> bool {
    expire_stale_swallowed_vks_if_needed();
    if vk < 256 {
        let word = (vk >> 5) as usize;
        let bit = 1u32 << (vk & 31);
        (KB_SEARCH_SWALLOWED_UP[word].load(Ordering::Relaxed) & bit) != 0
    } else {
        false
    }
}

fn take_search_swallowed_vk(vk: u16) -> bool {
    expire_stale_swallowed_vks_if_needed();
    if vk < 256 {
        let word = (vk >> 5) as usize;
        let bit = 1u32 << (vk & 31);
        (KB_SEARCH_SWALLOWED_UP[word].fetch_and(!bit, Ordering::Relaxed) & bit) != 0
    } else {
        false
    }
}

fn has_any_swallowed_vk() -> bool {
    expire_stale_swallowed_vks_if_needed();
    KB_SEARCH_SWALLOWED_UP
        .iter()
        .any(|s| s.load(Ordering::Relaxed) != 0)
}

fn clear_all_swallowed_vks() {
    for slot in &KB_SEARCH_SWALLOWED_UP {
        slot.store(0, Ordering::Relaxed);
    }
    KB_SWALLOWED_LAST_MS.store(0, Ordering::Relaxed);
}
static WIN_V_HOOK_ARMED: AtomicBool = AtomicBool::new(false);
static WIN_V_HELD: AtomicBool = AtomicBool::new(false);
static WIN_V_SUPPRESS_START: AtomicBool = AtomicBool::new(false);
// Track-2 fallback for main ToggleWindow hotkey (e.g. Alt+V) if RegisterHotKey was occupied by another app
static MAIN_HK_HOOK_ARMED: AtomicBool = AtomicBool::new(false);
static MAIN_HK_MODS: AtomicU32 = AtomicU32::new(0); // bit0=ctrl, bit1=alt, bit2=shift, bit3=win
static MAIN_HK_VK: AtomicU32 = AtomicU32::new(0);
static MAIN_HK_HELD: AtomicBool = AtomicBool::new(false);
// Menu-mask guard for registered Alt/Win hotkeys (e.g. default Alt+V via RegisterHotKey):
// prevents releasing Alt from sending a bare Alt tap (SC_KEYMENU / Ribbon KeyTips) into Excel's AutoFilter popup!
static REG_ALT_MASK_ARMED: AtomicBool = AtomicBool::new(false);
static REG_ALT_MASK_MODS: AtomicU32 = AtomicU32::new(0);
static REG_ALT_MASK_VK: AtomicU32 = AtomicU32::new(0);
static REG_ALT_MASK_SENT: AtomicBool = AtomicBool::new(false);
// Per-side hardware physical modifier bitmap (bits: 0=LCtrl,1=RCtrl,2=LAlt,3=RAlt,4=LShift,5=RShift,6=LWin,7=RWin)
// + recent synthetic queue-paste timestamp. Only overrides OS logical mods within a 1000ms window
// right after a synthetic queue paste so missed KEYUP across Win+L / UAC / Admin windows can NEVER
// wedge modifiers and swallow normal typing!
static PHYS_MOD_BITS: AtomicU16 = AtomicU16::new(0);
static LAST_SYNTH_QUEUE_PASTE_MS: AtomicU32 = AtomicU32::new(0);

fn phys_mod_mask_if_recent_queue_paste() -> u32 {
    let ts = LAST_SYNTH_QUEUE_PASTE_MS.load(Ordering::Relaxed);
    if ts == 0 {
        return 0;
    }
    let now = nonzero_now_ms32();
    if now.wrapping_sub(ts) > 1000 {
        return 0;
    }
    let bits = PHYS_MOD_BITS.load(Ordering::Relaxed);
    let ctrl = (bits & 0x03) != 0;
    let alt = (bits & 0x0C) != 0;
    let shift = (bits & 0x30) != 0;
    let win = (bits & 0xC0) != 0;
    u32::from(ctrl) | (u32::from(alt) << 1) | (u32::from(shift) << 2) | (u32::from(win) << 3)
}

fn mark_recent_synth_queue_paste() {
    LAST_SYNTH_QUEUE_PASTE_MS.store(nonzero_now_ms32(), Ordering::Relaxed);
}

static QUEUE_NEXT_HK_ARMED: AtomicBool = AtomicBool::new(false);
static QUEUE_NEXT_HK_MODS: AtomicU32 = AtomicU32::new(0);
static QUEUE_NEXT_HK_VK: AtomicU32 = AtomicU32::new(0);
static QUEUE_NEXT_ACTIVE: AtomicBool = AtomicBool::new(false);
static QUEUE_NEXT_HOLD_SWALLOW_UP: AtomicBool = AtomicBool::new(false);
static PENDING_BRIGHTNESS: AtomicI32 = AtomicI32::new(-1);
static PENDING_VOLUME: AtomicI32 = AtomicI32::new(-1);
static HW_SLIDER_WORKER_RUNNING: AtomicBool = AtomicBool::new(false);
// 32-bit generation counter (never wraps to wildcard 0; 100% lossless in 32-bit WPARAM!).
static ANIM_PACER_GEN: AtomicU32 = AtomicU32::new(0);

fn next_anim_gen() -> u32 {
    loop {
        let cur = ANIM_PACER_GEN.load(Ordering::Relaxed);
        let next = cur.wrapping_add(1);
        let next = if next == 0 { 1 } else { next };
        if ANIM_PACER_GEN
            .compare_exchange(cur, next, Ordering::SeqCst, Ordering::Relaxed)
            .is_ok()
        {
            return next;
        }
    }
}

fn start_vsync_anim_pacer(hwnd: HWND) -> u32 {
    let gen = next_anim_gen();
    unsafe {
        // Guaranteed Win32 timer safety net in case DwmFlush() stalls on fullscreen/UAC/display switch
        let _ = SetTimer(hwnd, TIMER_ANIM_WATCHDOG, 16, None);
    }
    let raw = hwnd.0 as isize;
    std::thread::spawn(move || {
        while ANIM_PACER_GEN.load(Ordering::Acquire) == gen {
            let flushed = unsafe { DwmFlush().is_ok() };
            if !flushed {
                std::thread::sleep(Duration::from_millis(8));
            }
            if ANIM_PACER_GEN.load(Ordering::Acquire) != gen {
                break;
            }
            unsafe {
                let _ = PostMessageW(
                    HWND(raw as *mut _),
                    WM_APP_ANIM_TICK,
                    WPARAM(gen as usize),
                    LPARAM(0),
                );
            }
        }
    });
    gen
}

fn stop_vsync_anim_pacer(hwnd: HWND) {
    let _ = next_anim_gen();
    if !hwnd.0.is_null() {
        unsafe {
            let _ = KillTimer(hwnd, TIMER_ANIM_WATCHDOG);
        }
    }
}

struct ScopedComInit(bool);
impl Drop for ScopedComInit {
    fn drop(&mut self) {
        if self.0 {
            unsafe {
                CoUninitialize();
            }
        }
    }
}

fn kick_hw_slider_worker() {
    if HW_SLIDER_WORKER_RUNNING
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    std::thread::spawn(|| {
        let _com_guard = ScopedComInit(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() });
        // Keep WASAPI endpoint alive for the drag burst (<0.1ms per tick instead of 30ms COM activation!)
        let ep_vol: Option<IAudioEndpointVolume> = unsafe {
            CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .ok()
                .and_then(|e| e.GetDefaultAudioEndpoint(eRender, eConsole).ok())
                .and_then(|d| d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok())
        };

        let mut idle_loops = 0u32;
        loop {
            let mut did_work = false;
            let vol = PENDING_VOLUME.swap(-1, Ordering::SeqCst);
            if vol >= 0 {
                did_work = true;
                if let Some(ref ep) = ep_vol {
                    let scalar = (vol.clamp(0, 100) as f32) / 100.0;
                    unsafe {
                        let _ = ep.SetMasterVolumeLevelScalar(scalar, std::ptr::null());
                        if vol > 0 {
                            let _ = ep.SetMute(false, std::ptr::null());
                        }
                    }
                }
            }

            let br = PENDING_BRIGHTNESS.swap(-1, Ordering::SeqCst);
            if br >= 0 {
                did_work = true;
                set_screen_brightness(br);
            }

            if did_work {
                idle_loops = 0;
                // Coalesce ultra-rapid mouse drag bursts cleanly at ~60Hz hardware write cadence
                std::thread::sleep(Duration::from_millis(16));
            } else {
                idle_loops += 1;
                if idle_loops >= 15 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(16));
            }
        }

        drop(ep_vol);
        drop(_com_guard);
        HW_SLIDER_WORKER_RUNNING.store(false, Ordering::SeqCst);
        // Re-check race: if a new slider value arrived just as we exited, re-kick immediately
        if PENDING_BRIGHTNESS.load(Ordering::SeqCst) >= 0
            || PENDING_VOLUME.load(Ordering::SeqCst) >= 0
        {
            kick_hw_slider_worker();
        }
    });
}

fn resolve_client_click_after_anim_snap(
    snapped: bool,
    lparam_x: i32,
    lparam_y: i32,
    cursor_screen: Option<POINT>,
    win_rect: Option<RECT>,
) -> (i32, i32) {
    if snapped {
        if let (Some(pt), Some(wr)) = (cursor_screen, win_rect) {
            return (pt.x - wr.left, pt.y - wr.top);
        }
    }
    (lparam_x, lparam_y)
}

fn card_drag_threshold_px(monitor_dpi_scale: f32) -> i32 {
    (8.0 * monitor_dpi_scale.max(1.0)).round().clamp(8.0, 24.0) as i32
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MiddleHookRoute {
    NormalWake,
    BypassInWindow { reset_double_wait: bool },
    CancelLockedOutside,
}

fn eval_middle_hook_route(
    mode: MouseWakeMode,
    phase: u8,
    msg: u32,
    inside_visible_host: bool,
    locked_middle_scroll: bool,
) -> MiddleHookRoute {
    if locked_middle_scroll && msg == WM_MBUTTONDOWN && !inside_visible_host {
        return MiddleHookRoute::CancelLockedOutside;
    }
    if inside_visible_host
        && matches!(mode, MouseWakeMode::MiddleHold | MouseWakeMode::MiddleDouble)
        && matches!(msg, WM_MBUTTONDOWN | WM_MBUTTONUP)
    {
        if phase == MOUSE_WAKE_PHASE_IDLE {
            return MiddleHookRoute::BypassInWindow {
                reset_double_wait: false,
            };
        }
        if phase == MOUSE_WAKE_PHASE_DOUBLE_WAIT && msg == WM_MBUTTONDOWN {
            return MiddleHookRoute::BypassInWindow {
                reset_double_wait: true,
            };
        }
    }
    MiddleHookRoute::NormalWake
}

unsafe extern "system" fn low_level_mouse_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code >= 0 {
        let msg = wparam.0 as u32;
        // Ultra-fast zero-lock path for 1000Hz–4000Hz WM_MOUSEMOVE:
        // Only inspect mouse motion while a hold-wake button is physically pressed (~0–350ms).
        if msg == WM_MOUSEMOVE
            && MOUSE_WAKE_PHASE.load(Ordering::Relaxed) != MOUSE_WAKE_PHASE_HOLD_PENDING
        {
            return CallNextHookEx(None, code, wparam, lparam);
        }

        // 1. Optional one-handed Mouse Quick-Wake state machine (runs BEFORE outside-click check
        // so swallowing a hold-down on an already-open window never double-toggles it).
        let mw_mode_u8 = MOUSE_WAKE_MODE.load(Ordering::Relaxed);
        let cur_phase = MOUSE_WAKE_PHASE.load(Ordering::Relaxed);
        let mut mid_bypass_wake = false;
        // Track real-time physical Middle/X1/X2 pressed state so deferred DOWN_ONLY replays can
        // never inject an orphaned DOWN after physical UP!
        if lparam.0 != 0
            && matches!(
                msg,
                WM_MBUTTONDOWN | WM_MBUTTONUP | WM_XBUTTONDOWN | WM_XBUTTONUP
            )
        {
            let ms_phys = &*(lparam.0 as *const MSLLHOOKSTRUCT);
            let is_synth_phys = ms_phys.dwExtraInfo == COPYBOX_SYNTH_MOUSE_EXTRA
                || (ms_phys.flags & LLMHF_INJECTED_FLAG) != 0;
            if !is_synth_phys {
                if let Some((btn, is_down)) =
                    MouseWakeState::classify_button_event(msg, ms_phys.mouseData)
                {
                    let bit = btn.phys_bit();
                    if is_down {
                        MOUSE_PHYS_DOWN_MASK.fetch_or(bit, Ordering::Relaxed);
                    } else {
                        MOUSE_PHYS_DOWN_MASK.fetch_and(!bit, Ordering::Relaxed);
                    }
                }
                if msg == WM_MBUTTONDOWN {
                    // Defensive reset: if a prior swallowed UP was lost across UAC/elevated apps,
                    // never let the next physical middle click drop its UP event.
                    SWALLOW_NEXT_MID_UP.store(false, Ordering::Relaxed);
                }
                if msg == WM_MBUTTONUP && SWALLOW_NEXT_MID_UP.swap(false, Ordering::SeqCst) {
                    return LRESULT(1);
                }
                if matches!(msg, WM_MBUTTONDOWN | WM_MBUTTONUP) {
                    let locked_mid = MIDDLE_AUTOSCROLL_LOCKED.load(Ordering::Relaxed);
                    let mut host_raw = MOUSE_WAKE_HWND.load(Ordering::Relaxed);
                    if host_raw == 0 {
                        host_raw = ACTIVE_HOOK_HWND.load(Ordering::Relaxed);
                    }
                    let inside_visible_host = HOST_VISIBLE_FOR_HOOK.load(Ordering::Relaxed)
                        && !popup_menu::is_active()
                        && host_raw != 0
                        && get_window_rect(HWND(host_raw as *mut _))
                            .map(|wr| {
                                ms_phys.pt.x >= wr.left
                                    && ms_phys.pt.x <= wr.right
                                    && ms_phys.pt.y >= wr.top
                                    && ms_phys.pt.y <= wr.bottom
                            })
                            .unwrap_or(false);
                    let mw_mode = MouseWakeMode::from_u8(mw_mode_u8);
                    match eval_middle_hook_route(
                        mw_mode,
                        cur_phase,
                        msg,
                        inside_visible_host,
                        locked_mid,
                    ) {
                        MiddleHookRoute::CancelLockedOutside => {
                            if host_raw != 0 {
                                let _ = PostMessageW(
                                    HWND(host_raw as *mut _),
                                    WM_APP_CANCEL_MIDDLE_SCROLL,
                                    WPARAM(0),
                                    LPARAM(0),
                                );
                            }
                            if mw_mode_u8 != 0 && cur_phase == MOUSE_WAKE_PHASE_DOUBLE_WAIT {
                                if let Ok(mut st) = mouse_wake_state().try_lock() {
                                    st.reset();
                                    MOUSE_WAKE_PHASE.store(st.phase_code(), Ordering::Relaxed);
                                }
                            }
                            SWALLOW_NEXT_MID_UP.store(true, Ordering::SeqCst);
                            return LRESULT(1);
                        }
                        MiddleHookRoute::BypassInWindow { reset_double_wait } => {
                            if reset_double_wait {
                                if let Ok(mut st) = mouse_wake_state().try_lock() {
                                    st.reset();
                                    MOUSE_WAKE_PHASE.store(st.phase_code(), Ordering::Relaxed);
                                }
                            }
                            mid_bypass_wake = true;
                        }
                        MiddleHookRoute::NormalWake => {}
                    }
                }
            }
        }
        let popup_blocks_new_wake = popup_menu::is_active() && cur_phase == MOUSE_WAKE_PHASE_IDLE;
        if mw_mode_u8 != 0
            && !mid_bypass_wake
            && !MOUSE_WAKE_DND_MANUAL.load(Ordering::Relaxed)
            && !popup_blocks_new_wake
            && lparam.0 != 0
        {
            let ms = &*(lparam.0 as *const MSLLHOOKSTRUCT);
            let is_synth = ms.dwExtraInfo == COPYBOX_SYNTH_MOUSE_EXTRA
                || (ms.flags & LLMHF_INJECTED_FLAG) != 0;
            if !is_synth {
                let now_ms = double_tap_now_ms();
                let bypassed =
                    cur_phase == MOUSE_WAKE_PHASE_IDLE && mouse_wake_is_bypassed(now_ms);
                if !bypassed {
                    let mw_mode = MouseWakeMode::from_u8(mw_mode_u8);
                    let relevant = msg == WM_MOUSEMOVE
                        || msg == WM_MBUTTONDOWN
                        || msg == WM_MBUTTONUP
                        || msg == WM_XBUTTONDOWN
                        || msg == WM_XBUTTONUP
                        || (cur_phase != MOUSE_WAKE_PHASE_IDLE
                            && (msg == WM_LBUTTONDOWN
                                || msg == WM_RBUTTONDOWN
                                || msg == WM_MOUSEWHEEL
                                || msg == WM_MOUSEHWHEEL));
                    if relevant {
                        let is_target_down = matches!(
                            (mw_mode, msg),
                            (
                                MouseWakeMode::MiddleHold | MouseWakeMode::MiddleDouble,
                                WM_MBUTTONDOWN
                            ) | (
                                MouseWakeMode::XButton1Hold | MouseWakeMode::XButton2Hold,
                                WM_XBUTTONDOWN
                            )
                        );
                        let other_down = if is_target_down {
                            are_chord_mouse_or_mod_keys_down(mw_mode)
                        } else {
                            false
                        };
                        let decision = if let Ok(mut st) = mouse_wake_state().try_lock() {
                            let d = st.feed_event(
                                mw_mode,
                                MOUSE_WAKE_HOLD_MS.load(Ordering::Relaxed),
                                MOUSE_WAKE_DEADZONE_PX.load(Ordering::Relaxed),
                                msg,
                                ms.mouseData,
                                ms.pt.x,
                                ms.pt.y,
                                other_down,
                                now_ms,
                            );
                            MOUSE_WAKE_PHASE.store(st.phase_code(), Ordering::Relaxed);
                            d
                        } else {
                            MouseWakeDecision::PassThrough
                        };
                        let host_raw = MOUSE_WAKE_HWND.load(Ordering::Relaxed);
                        match decision {
                            MouseWakeDecision::PassThrough => {}
                            MouseWakeDecision::SwallowOnly => {
                                return LRESULT(1);
                            }
                            MouseWakeDecision::SwallowAndArmHold { seq, button } => {
                                if host_raw != 0 {
                                    let _ = PostMessageW(
                                        HWND(host_raw as *mut _),
                                        WM_APP_MOUSE_WAKE_ARM,
                                        WPARAM(seq as usize),
                                        LPARAM(button.to_lparam()),
                                    );
                                }
                                return LRESULT(1);
                            }
                            MouseWakeDecision::SwallowAndReplayClick { button } => {
                                if host_raw != 0 {
                                    let _ = PostMessageW(
                                        HWND(host_raw as *mut _),
                                        WM_APP_MOUSE_WAKE_REPLAY,
                                        WPARAM(MOUSE_REPLAY_CLICK),
                                        LPARAM(button.to_lparam()),
                                    );
                                }
                                return LRESULT(1);
                            }
                            MouseWakeDecision::PassAndReplayDown { seq, button } => {
                                if host_raw != 0 {
                                    let packed = ((seq as usize) << 8) | MOUSE_REPLAY_DOWN_ONLY;
                                    let _ = PostMessageW(
                                        HWND(host_raw as *mut _),
                                        WM_APP_MOUSE_WAKE_REPLAY,
                                        WPARAM(packed),
                                        LPARAM(button.to_lparam()),
                                    );
                                }
                            }
                            MouseWakeDecision::SwallowAndTriggerDouble { button } => {
                                if host_raw != 0 {
                                    let _ = PostMessageW(
                                        HWND(host_raw as *mut _),
                                        WM_APP_MOUSE_WAKE_TRIGGER,
                                        WPARAM(0),
                                        LPARAM(button.to_lparam()),
                                    );
                                }
                                return LRESULT(1);
                            }
                        }
                    }
                }
            }
        }

        // 2. Existing click-outside dismiss & expander/double-tap caret-move reset
        let skip_outside_mid_for_double = msg == WM_MBUTTONDOWN
            && mw_mode_u8 == MouseWakeMode::MiddleDouble.as_u8()
            && !MOUSE_WAKE_DND_MANUAL.load(Ordering::Relaxed);
        if msg == WM_LBUTTONDOWN
            || msg == WM_RBUTTONDOWN
            || (msg == WM_MBUTTONDOWN && !skip_outside_mid_for_double)
            || msg == WM_NCLBUTTONDOWN
            || msg == WM_NCRBUTTONDOWN
        {
            // Moving caret via mouse click resets Text Expander buffer and VV word-boundary guard!
            if msg == WM_LBUTTONDOWN {
                if EXPANDER_ENABLED.load(Ordering::Relaxed) {
                    if let Ok(mut rt) = expander_runtime().try_lock() {
                        rt.buffer.clear();
                    }
                }
                if DOUBLE_TAP_MODE.load(Ordering::Relaxed) != 0 {
                    if let Ok(mut dt) = double_tap_state().try_lock() {
                        dt.reset_on_mouse_click();
                    }
                }
            }
            if !OUTSIDE_MOUSE_HOOK_ARMED.load(Ordering::Relaxed) {
                return CallNextHookEx(None, code, wparam, lparam);
            }
            // While our own D2D popup menu is open (and possibly overhanging main_hwnd), NEVER post
            // WM_APP_OUTSIDE_CLICK or the main window would dismiss right after a menu choice!
            if popup_menu::is_active() {
                return CallNextHookEx(None, code, wparam, lparam);
            }
            let raw_hwnd = ACTIVE_HOOK_HWND.load(Ordering::Relaxed);
            if raw_hwnd != 0 && lparam.0 != 0 {
                let hwnd = HWND(raw_hwnd as *mut _);
                let pt = (*(lparam.0 as *const MSLLHOOKSTRUCT)).pt;
                if let Some(wr) = get_window_rect(hwnd) {
                    let inside =
                        pt.x >= wr.left && pt.x <= wr.right && pt.y >= wr.top && pt.y <= wr.bottom;
                    if !inside {
                        // NEVER call WindowFromPoint() inside WH_MOUSE_LL (it sends synchronous
                        // cross-process WM_NCHITTEST and can freeze the global mouse on hung apps!).
                        // Post raw screen coordinates to our STA window proc to classify taskbar safely.
                        let _ = PostMessageW(
                            hwnd,
                            WM_APP_OUTSIDE_CLICK,
                            WPARAM(pt.x as u32 as usize),
                            LPARAM(pt.y as isize),
                        );
                    }
                }
            }
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WinVAction {
    PassThrough,
    SwallowOnly,
    SwallowAndToggle,
    PassWithMaskKey,
}

fn eval_win_v_hook_event(
    msg: u32,
    vk: u16,
    injected: bool,
    win_down: bool,
    ctrl: bool,
    alt: bool,
    shift: bool,
    held: &AtomicBool,
    suppress_start: &AtomicBool,
) -> WinVAction {
    if injected {
        return WinVAction::PassThrough;
    }
    let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
    let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;

    if vk == b'V' as u16 {
        if is_down {
            if win_down && !ctrl && !alt && !shift {
                if !held.swap(true, Ordering::SeqCst) {
                    suppress_start.store(true, Ordering::SeqCst);
                    return WinVAction::SwallowAndToggle;
                }
                return WinVAction::SwallowOnly;
            }
        } else if is_up && held.swap(false, Ordering::SeqCst) {
            return WinVAction::SwallowOnly;
        }
        return WinVAction::PassThrough;
    }

    if (vk == VK_LWIN.0 || vk == VK_RWIN.0) && is_up {
        held.store(false, Ordering::SeqCst);
        if suppress_start.swap(false, Ordering::SeqCst) {
            return WinVAction::PassWithMaskKey;
        }
    }

    WinVAction::PassThrough
}

/// Decides whether a registered global hotkey containing Alt/Win (e.g. default `Alt+V`)
/// needs a `0xE8` menu-mask key injected on keydown so releasing `Alt` never sends a bare
/// `Alt` tap (`WM_SYSCOMMAND(SC_KEYMENU)`) that immediately closes Excel's AutoFilter popup!
fn eval_registered_alt_hotkey_mask(
    msg: u32,
    vk: u16,
    injected: bool,
    cur_mods: u32,
    target_mods: u32,
    target_vk: u16,
    mask_sent: &AtomicBool,
) -> bool {
    if injected || target_vk == 0 || (target_mods & ((1 << 1) | (1 << 3))) == 0 {
        return false;
    }
    let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
    let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
    if vk == target_vk && is_down && cur_mods == target_mods {
        mask_sent.store(true, Ordering::SeqCst);
        return true;
    }
    if is_up
        && (vk == VK_MENU.0
            || vk == VK_LMENU.0
            || vk == VK_RMENU.0
            || vk == VK_LWIN.0
            || vk == VK_RWIN.0)
    {
        mask_sent.store(false, Ordering::SeqCst);
    }
    false
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HoldQueueNextDecision {
    PassThrough,
    SwallowAndTrigger,
    SwallowOnly,
}

/// Pure state machine for holding `Ctrl+Alt` while rapidly tapping `V, V, V` for sequential paste:
/// - Tap #1: `phys_mods == target_mods` AND `os_mods == target_mods` -> PassThrough so `RegisterHotKey`
///   fires cleanly with zero duplication.
/// - Tap #2+: after synthetic `Ctrl+V` lifted OS logical Alt/Ctrl (`os_mods != target_mods`) while the
///   user's fingers are STILL physically pressing `Ctrl+Alt` (`phys_mods == target_mods`), swallow `V`
///   down/up and fire `PasteNextQueue` directly so no stray `'v'` is ever typed!
fn eval_hold_queue_next_hook(
    msg: u32,
    vk: u16,
    injected: bool,
    queue_active: bool,
    phys_mods: u32,
    os_mods: u32,
    target_mods: u32,
    target_vk: u16,
    swallow_up: &AtomicBool,
) -> HoldQueueNextDecision {
    if injected || !queue_active || target_vk == 0 || target_mods == 0 || vk != target_vk {
        return HoldQueueNextDecision::PassThrough;
    }
    let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
    let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
    if is_down && phys_mods == target_mods && os_mods != target_mods {
        if !swallow_up.swap(true, Ordering::SeqCst) {
            return HoldQueueNextDecision::SwallowAndTrigger;
        }
        return HoldQueueNextDecision::SwallowOnly;
    }
    if is_up && swallow_up.swap(false, Ordering::SeqCst) {
        return HoldQueueNextDecision::SwallowOnly;
    }
    HoldQueueNextDecision::PassThrough
}

/// Decides whether CopyBox's `WH_KEYBOARD_LL` hook should intercept a keystroke while CopyBox
/// is visibly open in `WS_EX_NOACTIVATE` mode (`GetForegroundWindow()` is an external app or Desktop).
///
/// Critical safety invariant:
/// - When CopyBox is an unpinned popup (`!sticky`), OR the mouse cursor is hovering inside CopyBox
///   (`cursor_inside`), OR Multi-Select mode is active (`multi_select`), destructive/management keys
///   (`Ctrl+A`, `Delete`, `Shift+Delete`, `Ctrl+X`, `Ctrl+C`, `Ctrl+M`, `P`, plus `Esc`, `↑/↓`,
///   `Enter`, `F2`, `1~9`, `Ctrl+F`) MUST be captured by CopyBox and NEVER leaked through to the
///   background Windows Desktop (`Progman`/`WorkerW`) or File Explorer!
/// - When CopyBox is pinned/sticky (`sticky == true`) and the cursor is OUTSIDE CopyBox with
///   Multi-Select inactive, ALL keys pass straight through to the user's external application.
/// Pure policy decision for whether the no-activate `WH_KEYBOARD_LL` navigation/shortcut guard
/// may be armed when CopyBox is visible without foreground focus.
/// NEVER arm while an in-app modal overlay (e.g. `EditSnippet`, `EditCard`, `ManageCategories`)
/// or compact Settings/Hotkeys view is open: switching to another window while editing a snippet
/// must surrender 100% of external shortcuts/keys immediately!
pub(crate) fn should_arm_noactivate_kb_hook(
    in_modal_dialog: bool,
    overlay: ActiveOverlay,
    sidebar_view: SidebarView,
    is_compact: bool,
) -> bool {
    if in_modal_dialog || overlay != ActiveOverlay::None {
        return false;
    }
    if is_compact && matches!(sidebar_view, SidebarView::Settings | SidebarView::Hotkeys) {
        return false;
    }
    true
}

#[cfg(test)]
fn eval_noactivate_kb_capture(
    vk: u16,
    ctrl: bool,
    alt: bool,
    shift: bool,
    win: bool,
    sticky: bool,
    cursor_inside: bool,
    multi_select: bool,
    external_inline_edit: bool,
    from_hotkey: bool,
) -> bool {
    eval_noactivate_kb_capture_ex(
        vk,
        ctrl,
        alt,
        shift,
        win,
        sticky,
        cursor_inside,
        multi_select,
        external_inline_edit,
        from_hotkey,
        false,
    )
}

#[allow(clippy::too_many_arguments)]
fn eval_noactivate_kb_capture_ex(
    vk: u16,
    ctrl: bool,
    alt: bool,
    shift: bool,
    win: bool,
    sticky: bool,
    cursor_inside: bool,
    multi_select: bool,
    external_inline_edit: bool,
    from_hotkey: bool,
    wide_grid: bool,
) -> bool {
    if sticky && !cursor_inside && !multi_select {
        return false;
    }
    let is_lr = wide_grid && (vk == VK_LEFT.0 || vk == VK_RIGHT.0);
    // While File Explorer / Desktop has an active inline file-rename Edit box and cursor is OUTSIDE CopyBox:
    // NEVER steal typing/editing/focus-taking keys (F2, P, Ctrl+A, Delete, Ctrl+C, Ctrl+X, Ctrl+M)!
    // Allow pure keyboard pick/cancel (Esc, Up/Down, Enter, 1~9) and focus-preserving Ctrl+F search if summoned by hotkey.
    if external_inline_edit && !cursor_inside && !multi_select {
        if !from_hotkey {
            return false;
        }
        return (vk == VK_ESCAPE.0 && !ctrl && !alt && !shift && !win)
            || ((vk == VK_UP.0 || vk == VK_DOWN.0) && !ctrl && !alt && !win)
            || (vk == VK_RETURN.0 && !ctrl && !alt && !win)
            || ((b'1' as u16..=b'9' as u16).contains(&vk) && !ctrl && !alt && !win)
            || (vk == b'F' as u16 && ctrl && !alt && !shift && !win);
    }
    // F2 (opens CopyBox inline card editor & calls SetForegroundWindow!) MUST NEVER hijack File Explorer's
    // F2 rename shortcut when the mouse cursor is outside CopyBox!
    if vk == VK_F2.0 && !ctrl && !alt && !shift && !win {
        return cursor_inside;
    }
    (vk == VK_ESCAPE.0 && !ctrl && !alt && !shift && !win)
        || ((vk == VK_UP.0 || vk == VK_DOWN.0 || is_lr) && !ctrl && !alt && !win)
        || ((vk == VK_PRIOR.0 || vk == VK_NEXT.0 || vk == VK_HOME.0 || vk == VK_END.0)
            && !ctrl
            && !alt
            && !shift
            && !win)
        || (vk == VK_RETURN.0 && !ctrl && !alt && !win)
        || ((b'1' as u16..=b'9' as u16).contains(&vk) && !ctrl && !alt && !win)
        || (vk == b'F' as u16 && ctrl && !alt && !shift && !win)
        || (vk == b'A' as u16 && ctrl && !alt && !shift && !win)
        || (vk == VK_DELETE.0 && !ctrl && !alt && !win)
        || (vk == b'X' as u16 && ctrl && !alt && !shift && !win)
        || (vk == b'C' as u16 && ctrl && !alt && !shift && !win)
        || (vk == b'M' as u16 && ctrl && !alt && !shift && !win)
        || (vk == b'Z' as u16 && ctrl && !alt && !shift && !win)
        || (vk == b'P' as u16 && !ctrl && !alt && !shift && !win)
        || (vk == b'S' as u16 && !ctrl && !alt && !shift && !win)
}

/// Pure, side-effect-free US/ASCII virtual-key to character mapper for focus-preserving
/// no-activate search (`WH_KEYBOARD_LL`). Supports Pinyin initials, English, digits,
/// `@app`, `#tag`, `/regex/`, numpad keys, and exact `Shift ^ CapsLock` letter casing.
fn vk_to_noactivate_search_char(vk: u16, shift: bool, caps_lock: bool) -> Option<char> {
    match vk {
        0x20 => Some(' '),
        0x30 => Some(if shift { ')' } else { '0' }),
        0x31 => Some(if shift { '!' } else { '1' }),
        0x32 => Some(if shift { '@' } else { '2' }),
        0x33 => Some(if shift { '#' } else { '3' }),
        0x34 => Some(if shift { '$' } else { '4' }),
        0x35 => Some(if shift { '%' } else { '5' }),
        0x36 => Some(if shift { '^' } else { '6' }),
        0x37 => Some(if shift { '&' } else { '7' }),
        0x38 => Some(if shift { '*' } else { '8' }),
        0x39 => Some(if shift { '(' } else { '9' }),
        0x41..=0x5A => {
            let base = if shift ^ caps_lock { b'A' } else { b'a' };
            Some((base + (vk - 0x41) as u8) as char)
        }
        0x60..=0x69 => Some((b'0' + (vk - 0x60) as u8) as char),
        0x6A => Some('*'),
        0x6B => Some('+'),
        0x6D => Some('-'),
        0x6E => Some('.'),
        0x6F => Some('/'),
        0xBA => Some(if shift { ':' } else { ';' }),
        0xBB => Some(if shift { '+' } else { '=' }),
        0xBC => Some(if shift { '<' } else { ',' }),
        0xBD => Some(if shift { '_' } else { '-' }),
        0xBE => Some(if shift { '>' } else { '.' }),
        0xBF => Some(if shift { '?' } else { '/' }),
        0xC0 => Some(if shift { '~' } else { '`' }),
        0xDB => Some(if shift { '{' } else { '[' }),
        0xDC => Some(if shift { '|' } else { '\\' }),
        0xDD => Some(if shift { '}' } else { ']' }),
        0xDE => Some(if shift { '"' } else { '\'' }),
        0xE2 => Some(if shift { '|' } else { '\\' }),
        _ => None,
    }
}

/// Pure decision gate for `WH_KEYBOARD_LL` while focus-preserving no-activate search is active
/// (e.g. during Explorer `F2` inline rename or Excel/WPS AutoFilter popup).
/// - NEVER intercepts modifier/lock keys, `Alt+*`, `Win+*`, `F1..F24`, or unrelated `Ctrl+*` combos,
///   so global hotkeys (`Alt+V`, `Win+V`, `Ctrl+Alt+C/V`) and modifier releases stay 100% intact.
/// - Captures printable search keys, editing keys (`Backspace/Delete/Left/Right/Home/End`),
///   search clipboard shortcuts (`Ctrl+A/C/X/V/F`), list navigation (`Up/Down`), `Enter`/`Shift+Enter`,
///   and `Esc`.
fn eval_noactivate_search_key_capture(
    vk: u16,
    ctrl: bool,
    alt: bool,
    shift: bool,
    win: bool,
) -> bool {
    if alt || win {
        return false;
    }
    // Never capture pure modifier/lock keys or F1..F24 function keys
    if matches!(
        vk,
        0x10..=0x14 | 0x5B..=0x5D | 0x70..=0x87 | 0x90..=0x91 | 0xA0..=0xA5
    ) {
        return false;
    }
    if ctrl {
        return !shift
            && matches!(
                vk,
                v if v == b'A' as u16
                    || v == b'C' as u16
                    || v == b'X' as u16
                    || v == b'V' as u16
                    || v == b'F' as u16
            );
    }
    if vk == VK_ESCAPE.0 {
        return !shift;
    }
    if vk == VK_UP.0 || vk == VK_DOWN.0 {
        return !shift;
    }
    if vk == VK_RETURN.0
        || vk == VK_BACK.0
        || vk == VK_DELETE.0
        || vk == VK_LEFT.0
        || vk == VK_RIGHT.0
        || vk == VK_HOME.0
        || vk == VK_END.0
    {
        return true;
    }
    vk_to_noactivate_search_char(vk, shift, false).is_some()
}

unsafe extern "system" fn low_level_keyboard_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code >= 0 && lparam.0 != 0 {
        let msg = wparam.0 as u32;
        let kb = *(lparam.0 as *const KBDLLHOOKSTRUCT);
        let injected = (kb.flags.0 & LLKHF_INJECTED.0) != 0;

        // Track per-side hardware modifier bitmap (strictly `!injected`) so rapid hold-Ctrl+Alt
        // sequential pasting works right after synthetic Ctrl+V without getting stuck after Win+L/UAC!
        if !injected {
            let vk = kb.vkCode as u16;
            let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
            let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
            if is_down || is_up {
                let bit: u16 = match vk {
                    v if v == VK_LCONTROL.0 => 1 << 0,
                    v if v == VK_RCONTROL.0 => 1 << 1,
                    v if v == VK_CONTROL.0 => 0x03,
                    v if v == VK_LMENU.0 => 1 << 2,
                    v if v == VK_RMENU.0 => 1 << 3,
                    v if v == VK_MENU.0 => 0x0C,
                    v if v == VK_LSHIFT.0 => 1 << 4,
                    v if v == VK_RSHIFT.0 => 1 << 5,
                    v if v == VK_SHIFT.0 => 0x30,
                    v if v == VK_LWIN.0 => 1 << 6,
                    v if v == VK_RWIN.0 => 1 << 7,
                    _ => 0,
                };
                if bit != 0 {
                    if is_down {
                        PHYS_MOD_BITS.fetch_or(bit, Ordering::Relaxed);
                    } else {
                        PHYS_MOD_BITS.fetch_and(!bit, Ordering::Relaxed);
                    }
                }
            }
        }

        let vk = kb.vkCode as u16;
        // Per-event lazy caches: eliminates 15-25 redundant GetAsyncKeyState / GetForegroundWindow syscalls per key!
        let mut mods_cache: Option<(bool, bool, bool, bool)> = None;
        let get_mods = |cache: &mut Option<(bool, bool, bool, bool)>| -> (bool, bool, bool, bool) {
            if let Some(m) = *cache {
                return m;
            }
            let ctrl = (GetAsyncKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
            let shift = (GetAsyncKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
            let alt = ((GetAsyncKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0)
                || ((kb.flags.0 & LLKHF_ALTDOWN.0) != 0);
            let win = ((GetAsyncKeyState(VK_LWIN.0 as i32) | GetAsyncKeyState(VK_RWIN.0 as i32))
                as u16
                & 0x8000)
                != 0;
            let m = (ctrl, alt, shift, win);
            *cache = Some(m);
            m
        };
        let mut fg_cache: Option<HWND> = None;
        let get_fg = |cache: &mut Option<HWND>| -> HWND {
            if let Some(h) = *cache {
                return h;
            }
            let h = GetForegroundWindow();
            *cache = Some(h);
            h
        };

        // Low-level shortcut recorder interceptor (Issue #32-5):
        // Captures physical keys like `Ctrl+\`` BEFORE Chinese IME / Windows turns them into
        // `VK_PROCESSKEY (0xE5)` or swallows them for punctuation/layout toggles!
        if !injected && RECORD_HK_ARMED.load(Ordering::Relaxed) {
            let raw_hwnd = ACTIVE_KB_HOOK_HWND.load(Ordering::Relaxed);
            if raw_hwnd != 0 {
                let rec_hwnd = HWND(raw_hwnd as *mut _);
                if get_fg(&mut fg_cache) == rec_hwnd {
                    let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
                    let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
                    if is_up && take_search_swallowed_vk(vk) {
                        return LRESULT(1);
                    }
                    if is_down && !is_modifier_vk(vk as u32) {
                        let (ctrl, alt, shift, win) = get_mods(&mut mods_cache);
                        // Never hijack OS window-switch shortcuts (Alt+Tab / Alt+Esc) during recording
                        if alt && !ctrl && !win && (vk == VK_TAB.0 || vk == VK_ESCAPE.0) {
                            return CallNextHookEx(None, code, wparam, lparam);
                        }
                        if is_search_swallowed_vk(vk) {
                            return LRESULT(1);
                        }
                        let ext = (kb.flags.0 & 1) != 0;
                        let real_vk =
                            resolve_vk_layout_aware(vk as u32, kb.scanCode as u8, ext);
                        if win || alt {
                            // Suppress Windows Start Menu / system menu bar on Win/Alt release
                            send_win_menu_mask_key();
                        }
                        let mods: isize = isize::from(ctrl)
                            | (isize::from(alt) << 1)
                            | (isize::from(shift) << 2)
                            | (isize::from(win) << 3);
                        mark_search_swallowed_vk(vk);
                        let _ = PostMessageW(
                            rec_hwnd,
                            WM_APP_RECORD_KEY,
                            WPARAM(real_vk as usize),
                            LPARAM(mods),
                        );
                        return LRESULT(1);
                    }
                }
            }
        }

        // Prevent key-repeat leak right after shortcut recording finishes while finger is still held
        if !injected && (msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN) && is_search_swallowed_vk(vk) {
            return LRESULT(1);
        }

        // Hold-Ctrl+Alt + rapid V-tap sequential paste catcher (fires ONLY when logical OS mods
        // were temporarily cleared by our own synthetic Ctrl+V while fingers are STILL holding mods!)
        if !injected
            && QUEUE_NEXT_HK_ARMED.load(Ordering::Relaxed)
            && QUEUE_NEXT_ACTIVE.load(Ordering::Relaxed)
        {
            let target_vk = QUEUE_NEXT_HK_VK.load(Ordering::Relaxed) as u16;
            if vk == target_vk {
                let target_mods = QUEUE_NEXT_HK_MODS.load(Ordering::Relaxed);
                let phys_mods = phys_mod_mask_if_recent_queue_paste();
                let (os_ctrl, os_alt, os_shift, os_win) = get_mods(&mut mods_cache);
                let os_mods = u32::from(os_ctrl)
                    | (u32::from(os_alt) << 1)
                    | (u32::from(os_shift) << 2)
                    | (u32::from(os_win) << 3);
                match eval_hold_queue_next_hook(
                    msg,
                    vk,
                    injected,
                    true,
                    phys_mods,
                    os_mods,
                    target_mods,
                    target_vk,
                    &QUEUE_NEXT_HOLD_SWALLOW_UP,
                ) {
                    HoldQueueNextDecision::SwallowAndTrigger => {
                        reset_double_tap_state_nonblocking();
                        let raw_hwnd = ACTIVE_KB_HOOK_HWND.load(Ordering::Relaxed);
                        if raw_hwnd != 0 {
                            let _ = PostMessageW(
                                HWND(raw_hwnd as *mut _),
                                WM_APP_QUEUE_NEXT_HOLD,
                                WPARAM(0),
                                LPARAM(0),
                            );
                        }
                        return LRESULT(1);
                    }
                    HoldQueueNextDecision::SwallowOnly => {
                        reset_double_tap_state_nonblocking();
                        return LRESULT(1);
                    }
                    HoldQueueNextDecision::PassThrough => {}
                }
            }
        }

        // Track 2 of Scheme C: Optional Win + V takeover (works whether CopyBox has focus or not!)
        if !injected && WIN_V_HOOK_ARMED.load(Ordering::Relaxed) {
            if vk == b'V' as u16 || vk == VK_LWIN.0 || vk == VK_RWIN.0 {
                let raw_hwnd = ACTIVE_KB_HOOK_HWND.load(Ordering::Relaxed);
                if raw_hwnd != 0 {
                    let (ctrl, alt, shift, win_down) = get_mods(&mut mods_cache);
                    match eval_win_v_hook_event(
                        msg,
                        vk,
                        injected,
                        win_down,
                        ctrl,
                        alt,
                        shift,
                        &WIN_V_HELD,
                        &WIN_V_SUPPRESS_START,
                    ) {
                        WinVAction::SwallowAndToggle => {
                            reset_double_tap_state_nonblocking();
                            let hwnd = HWND(raw_hwnd as *mut _);
                            let _ = PostMessageW(hwnd, WM_APP_WIN_V_TOGGLE, WPARAM(0), LPARAM(0));
                            return LRESULT(1);
                        }
                        WinVAction::SwallowOnly => {
                            reset_double_tap_state_nonblocking();
                            return LRESULT(1);
                        }
                        WinVAction::PassWithMaskKey => {
                            send_win_menu_mask_key();
                        }
                        WinVAction::PassThrough => {}
                    }
                }
            }
        }

        // Track 2 fallback for the configured main ToggleWindow hotkey (e.g. Alt+V or Ctrl+`) ONLY when
        // RegisterHotKey failed because another app already claimed that combo.
        if !injected && MAIN_HK_HOOK_ARMED.load(Ordering::Relaxed) {
            let target_vk = MAIN_HK_VK.load(Ordering::Relaxed) as u16;
            let ext = (kb.flags.0 & 1) != 0;
            let hook_vk = resolve_vk_layout_aware(vk as u32, kb.scanCode as u8, ext) as u16;
            if target_vk != 0 && hook_vk == target_vk {
                let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
                let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
                let raw_hwnd = ACTIVE_KB_HOOK_HWND.load(Ordering::Relaxed);
                if raw_hwnd != 0 {
                    if is_down {
                        let (ctrl, alt, shift, win_down) = get_mods(&mut mods_cache);
                        let cur_mods = u32::from(ctrl)
                            | (u32::from(alt) << 1)
                            | (u32::from(shift) << 2)
                            | (u32::from(win_down) << 3);
                        if cur_mods == MAIN_HK_MODS.load(Ordering::Relaxed) {
                            reset_double_tap_state_nonblocking();
                            if win_down || alt {
                                send_win_menu_mask_key();
                            }
                            if !MAIN_HK_HELD.swap(true, Ordering::SeqCst) {
                                let hwnd = HWND(raw_hwnd as *mut _);
                                let _ = PostMessageW(
                                    hwnd,
                                    WM_APP_MAIN_HK_TOGGLE,
                                    WPARAM(0),
                                    LPARAM(0),
                                );
                            }
                            return LRESULT(1);
                        }
                    } else if is_up && MAIN_HK_HELD.swap(false, Ordering::SeqCst) {
                        reset_double_tap_state_nonblocking();
                        return LRESULT(1);
                    }
                }
            } else if (vk == VK_MENU.0
                || vk == VK_LMENU.0
                || vk == VK_RMENU.0
                || vk == VK_LWIN.0
                || vk == VK_RWIN.0)
                && (msg == WM_KEYUP || msg == WM_SYSKEYUP)
            {
                if MAIN_HK_HELD.swap(false, Ordering::SeqCst) {
                    reset_double_tap_state_nonblocking();
                    send_win_menu_mask_key();
                }
            }
        }

        // Menu-mask guard for RegisterHotKey(MOD_ALT/MOD_WIN, vk) — e.g. default Alt+V!
        // Uses layout-aware VK resolution (preventing IME/keyboard-layout mismatches) and injects
        // 0xE8 right behind V-down while Alt is still physically held (zero race condition against
        // Win10 File Explorer Ribbon KeyTips & Excel AutoFilter!) while passing V-down through
        // CallNextHookEx so RegisterHotKey fires WM_HOTKEY normally.
        if !injected && REG_ALT_MASK_ARMED.load(Ordering::Relaxed) {
            let target_vk = REG_ALT_MASK_VK.load(Ordering::Relaxed) as u16;
            let target_mods = REG_ALT_MASK_MODS.load(Ordering::Relaxed);
            let ext = (kb.flags.0 & 1) != 0;
            let hook_vk = resolve_vk_layout_aware(vk as u32, kb.scanCode as u8, ext) as u16;
            let is_mod_up = (msg == WM_KEYUP || msg == WM_SYSKEYUP)
                && (vk == VK_MENU.0
                    || vk == VK_LMENU.0
                    || vk == VK_RMENU.0
                    || vk == VK_LWIN.0
                    || vk == VK_RWIN.0);
            if hook_vk == target_vk || vk == target_vk || is_mod_up {
                let matched_vk = if hook_vk == target_vk { target_vk } else { vk };
                let cur_mods =
                    if matched_vk == target_vk && (msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN) {
                        let (ctrl, alt, shift, win_down) = get_mods(&mut mods_cache);
                        u32::from(ctrl)
                            | (u32::from(alt) << 1)
                            | (u32::from(shift) << 2)
                            | (u32::from(win_down) << 3)
                    } else {
                        0
                    };
                if eval_registered_alt_hotkey_mask(
                    msg,
                    matched_vk,
                    injected,
                    cur_mods,
                    target_mods,
                    target_vk,
                    &REG_ALT_MASK_SENT,
                ) {
                    send_win_menu_mask_key();
                }
            }
        }

        // v5.1.1 Double-Tap Wakeup (VV mode / Double-Ctrl / Double-Alt) — STRICTLY ZERO cross-process RPC inside WH_KEYBOARD_LL!
        let dt_mode_u8 = DOUBLE_TAP_MODE.load(Ordering::Relaxed);
        if !injected
            && dt_mode_u8 != 0
            && !DOUBLE_TAP_DND_MANUAL.load(Ordering::Relaxed)
            && !popup_menu::is_active()
        {
            let raw_hwnd = ACTIVE_KB_HOOK_HWND.load(Ordering::Relaxed);
            if raw_hwnd != 0 {
                let dt_mode = DoubleTapWakeMode::from_u8(dt_mode_u8);
                let (ctrl, alt, shift, win) = get_mods(&mut mods_cache);
                let hwnd = HWND(raw_hwnd as *mut _);
                let fg = get_fg(&mut fg_cache);
                let (copybox_visible, caps_lock) = if dt_mode == DoubleTapWakeMode::DoubleV {
                    // ZERO cross-process DWM/GW_HWNDPREV RPC inside WH_KEYBOARD_LL:
                    // read UI-thread-maintained atomic visibility/z-order flag to guarantee <1ms hook time.
                    let vis = !DOUBLE_TAP_HIDING_ANIM.load(Ordering::Relaxed)
                        && IsWindowVisible(hwnd).as_bool()
                        && !IsIconic(hwnd).as_bool()
                        && (fg == hwnd || HOST_ABOVE_FOREGROUND.load(Ordering::Relaxed));
                    let caps = (GetKeyState(VK_CAPITAL.0 as i32) & 1) != 0;
                    (vis, caps)
                } else {
                    (false, false)
                };
                let interval_ms = DOUBLE_TAP_INTERVAL_MS.load(Ordering::Relaxed) as u64;
                let now_ms = double_tap_now_ms();
                let decision = if let Ok(mut st) = double_tap_state().try_lock() {
                    st.feed_key(
                        dt_mode,
                        interval_ms,
                        msg,
                        vk,
                        ctrl,
                        alt,
                        shift,
                        win,
                        caps_lock,
                        fg.0 as isize,
                        copybox_visible,
                        now_ms,
                    )
                } else {
                    DoubleTapDecision::PassThrough
                };
                match decision {
                    DoubleTapDecision::PrecheckVv => {
                        let _ = PostMessageW(
                            hwnd,
                            WM_APP_DOUBLE_TAP_PRECHECK,
                            WPARAM(0),
                            LPARAM(fg.0 as isize),
                        );
                    }
                    DoubleTapDecision::TriggerSwallow => {
                        // O(1) lock-free lookup of async precheck (fullscreen game / password manager / modal dialog)
                        let blocked_by_precheck = DOUBLE_TAP_PRECHECK_HWND.load(Ordering::Relaxed)
                            == fg.0 as isize
                            && DOUBLE_TAP_PRECHECK_BLOCKED.load(Ordering::Relaxed);
                        if blocked_by_precheck {
                            if let Ok(mut st) = double_tap_state().try_lock() {
                                st.cancel_vv_swallow();
                            }
                        } else {
                            let _ = PostMessageW(
                                hwnd,
                                WM_APP_DOUBLE_TAP_WAKE,
                                WPARAM(dt_mode_u8 as usize),
                                LPARAM(fg.0 as isize),
                            );
                            return LRESULT(1);
                        }
                    }
                    DoubleTapDecision::SwallowOnly => {
                        return LRESULT(1);
                    }
                    DoubleTapDecision::MaskAlt => {
                        // Inject 0xE8 while 2nd Alt is physically DOWN (BEFORE Alt release!) to suppress menu focus
                        send_win_menu_mask_key();
                    }
                    DoubleTapDecision::TriggerPass => {
                        let _ = PostMessageW(
                            hwnd,
                            WM_APP_DOUBLE_TAP_WAKE,
                            WPARAM(dt_mode_u8 as usize),
                            LPARAM(fg.0 as isize),
                        );
                    }
                    DoubleTapDecision::PassThrough => {}
                }
            }
        }

        if !injected && (msg == WM_KEYUP || msg == WM_SYSKEYUP) {
            if take_search_swallowed_vk(vk) {
                return LRESULT(1);
            }
        }

        if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
            // If a CopyBox D2D popup menu is open while an elevated window holds foreground lock,
            // forward menu navigation keys directly to the popup so Esc / Arrows / Enter ALWAYS work!
            if !injected {
                if let Some(popup_hwnd) = popup_menu::active_root_hwnd() {
                    let fg = get_fg(&mut fg_cache);
                    if fg != popup_hwnd {
                        if matches!(
                            vk,
                            v if v == VK_ESCAPE.0
                                || v == VK_UP.0
                                || v == VK_DOWN.0
                                || v == VK_LEFT.0
                                || v == VK_RIGHT.0
                                || v == VK_RETURN.0
                                || v == VK_SPACE.0
                        ) {
                            let _ = PostMessageW(
                                popup_hwnd,
                                WM_KEYDOWN,
                                WPARAM(vk as usize),
                                LPARAM(0),
                            );
                            return LRESULT(1);
                        }
                    }
                }
            }

            // NEVER intercept synthetic SendInput keys (e.g. our own Ctrl+V paste!)
            if !injected && KB_HOOK_ARMED.load(Ordering::Relaxed) && !popup_menu::is_active() {
                let raw_hwnd = ACTIVE_KB_HOOK_HWND.load(Ordering::Relaxed);
                if raw_hwnd != 0 {
                    let hwnd = HWND(raw_hwnd as *mut _);
                    // Only intercept when CopyBox is genuinely visible & unminimized and foreground
                    // belongs to ANOTHER process (when CopyBox or its own modal dialog is foreground,
                    // native WM_KEYDOWN handles everything cleanly!).
                    if IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool() {
                        let fg = get_fg(&mut fg_cache);
                        let mut fg_pid = 0u32;
                        if !fg.0.is_null() {
                            GetWindowThreadProcessId(fg, Some(&mut fg_pid));
                        }
                        if fg_pid != GetCurrentProcessId() {
                            let (ctrl, alt, shift, win) = get_mods(&mut mods_cache);

                            if KB_HOOK_SEARCH_ACTIVE.load(Ordering::Relaxed) {
                                if eval_noactivate_search_key_capture(vk, ctrl, alt, shift, win) {
                                    let caps = (GetKeyState(VK_CAPITAL.0 as i32) & 1) != 0;
                                    mark_search_swallowed_vk(vk);
                                    let mods: isize = (isize::from(ctrl))
                                        | (isize::from(alt) << 1)
                                        | (isize::from(shift) << 2)
                                        | (isize::from(win) << 3)
                                        | (if caps { NOACT_MOD_CAPS } else { 0 })
                                        | NOACT_MOD_SEARCH;
                                    let _ = PostMessageW(
                                        hwnd,
                                        WM_APP_NOACT_KEY,
                                        WPARAM(vk as usize),
                                        LPARAM(mods),
                                    );
                                    return LRESULT(1);
                                }
                            } else {
                                let sticky = KB_HOOK_STICKY.load(Ordering::Relaxed);
                                let multi = KB_HOOK_MULTI_SELECT.load(Ordering::Relaxed);
                                let from_hotkey = KB_HOOK_FROM_HOTKEY.load(Ordering::Relaxed);
                                let cursor_inside = get_cursor_pos()
                                    .zip(get_window_rect(hwnd))
                                    .map(|(pt, wr)| {
                                        pt.x >= wr.left
                                            && pt.x <= wr.right
                                            && pt.y >= wr.top
                                            && pt.y <= wr.bottom
                                    })
                                    .unwrap_or(false);
                                // Fast-path short-circuit: when pinned/sticky with cursor outside & no multi-select,
                                // skip Explorer GUIThreadInfo probing completely!
                                let skip_sticky = sticky && !cursor_inside && !multi;
                                let external_inline_edit = if !skip_sticky && !cursor_inside && !multi {
                                    is_foreground_explorer_text_input(fg)
                                } else {
                                    false
                                };

                                let wide_grid = KB_HOOK_WIDE_GRID.load(Ordering::Relaxed);
                                if !skip_sticky
                                    && eval_noactivate_kb_capture_ex(
                                        vk,
                                        ctrl,
                                        alt,
                                        shift,
                                        win,
                                        sticky,
                                        cursor_inside,
                                        multi,
                                        external_inline_edit,
                                        from_hotkey,
                                        wide_grid,
                                    )
                                {
                                    mark_search_swallowed_vk(vk);
                                    let mods: isize = (isize::from(ctrl))
                                        | (isize::from(alt) << 1)
                                        | (isize::from(shift) << 2)
                                        | (isize::from(win) << 3);
                                    let _ = PostMessageW(
                                        hwnd,
                                        WM_APP_NOACT_KEY,
                                        WPARAM(vk as usize),
                                        LPARAM(mods),
                                    );
                                    return LRESULT(1);
                                }
                            }
                        }
                    }
                }
            }

            // v5.0.0 Global Text Expander (`;;alias ` -> inline expand without opening CopyBox!)
            if !injected && EXPANDER_ENABLED.load(Ordering::Relaxed) {
                let raw_hwnd = ACTIVE_KB_HOOK_HWND.load(Ordering::Relaxed);
                if raw_hwnd != 0 {
                    let fg = get_fg(&mut fg_cache);
                    let mut fg_pid = 0u32;
                    if !fg.0.is_null() {
                        GetWindowThreadProcessId(fg, Some(&mut fg_pid));
                    }
                    if fg_pid != 0 && fg_pid != GetCurrentProcessId() {
                        let (ctrl, alt, shift, win) = get_mods(&mut mods_cache);
                        if let Ok(mut rt) = expander_runtime().try_lock() {
                            let ExpanderRuntime {
                                prefix,
                                aliases,
                                buffer,
                            } = &mut *rt;
                            buffer.sync_foreground(fg.0 as isize);
                            if ctrl || alt || win {
                                buffer.clear();
                            } else {
                                let key = vk_to_expander_key(vk as u32, shift);
                                if key != ExpanderKey::Ignore {
                                    if let Some(trig) = buffer.feed_key(key, prefix, aliases) {
                                        if let Ok(mut q) = expander_pending_queue().try_lock() {
                                            if q.len() < 16 {
                                                q.push_back((trig.snippet_id, trig.backspace_count));
                                            }
                                        }
                                        let _ = PostMessageW(
                                            HWND(raw_hwnd as *mut _),
                                            WM_APP_TEXT_EXPAND,
                                            WPARAM(0),
                                            LPARAM(0),
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

pub(crate) fn is_ignorable_system_overlay_class(cls: &str) -> bool {
    cls.eq_ignore_ascii_case("Shell_TrayWnd")
        || cls.eq_ignore_ascii_case("Shell_SecondaryTrayWnd")
        || cls.eq_ignore_ascii_case("NotifyIconOverflowWindow")
        || cls.eq_ignore_ascii_case("TopLevelWindowForOverflowXamlIsland")
        || cls.eq_ignore_ascii_case("IME")
        || cls.eq_ignore_ascii_case("MSCTFIME UI")
        || cls.eq_ignore_ascii_case("tooltips_class32")
        || cls.eq_ignore_ascii_case("Windows.UI.Core.CoreWindow")
        || cls.eq_ignore_ascii_case("XamlExplorerHostIslandWindow")
        || cls.eq_ignore_ascii_case("EdgeUiInputTopWndClass")
        || cls.eq_ignore_ascii_case("MultitaskingViewFrame")
        || cls.eq_ignore_ascii_case("TaskListThumbnailWnd")
}

pub(crate) fn is_same_process_hwnd(hwnd: HWND) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        pid != 0 && pid == GetCurrentProcessId()
    }
}

pub(crate) fn is_hwnd_topmost(hwnd: HWND) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    unsafe {
        IsWindow(hwnd).as_bool()
            && ((get_window_long_ptr(hwnd, GWL_EXSTYLE) as u32) & WS_EX_TOPMOST.0) != 0
    }
}

/// Pure anti-fight state machine for topmost Z-order re-assertion.
/// Re-asserts at most TWICE per distinct external foreground window (`cur_fg`):
/// 1. Immediately when a newly focused external window covers us (e.g. KeePass master password
///    topmost dialog, Task Manager, or modal utility popups);
/// 2. At most ONE follow-up >= 150ms later to catch WinForms/KeePass/Electron dialogs that
///    re-promote themselves asynchronously after `WM_ACTIVATE`.
/// Never loops indefinitely, eliminating Z-order fighting, flicker, and CPU spin!
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TopmostGuardAction {
    None,
    Reassert,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn eval_topmost_reassert_needed(
    cur_fg: isize,
    self_hwnd: isize,
    cur_fg_is_self_pid: bool,
    cur_fg_is_taskbar: bool,
    is_covered_by_external: bool,
    last_fg: &mut isize,
    reassert_count: &mut u8,
    elapsed_since_last_ms: u128,
) -> TopmostGuardAction {
    if cur_fg == 0 || cur_fg == self_hwnd || cur_fg_is_self_pid || cur_fg_is_taskbar {
        if cur_fg == self_hwnd || cur_fg_is_self_pid {
            *last_fg = cur_fg;
            *reassert_count = 0;
        }
        return TopmostGuardAction::None;
    }
    if cur_fg != *last_fg {
        *last_fg = cur_fg;
        *reassert_count = 0;
    }
    if !is_covered_by_external {
        return TopmostGuardAction::None;
    }
    if *reassert_count == 0 {
        *reassert_count = 1;
        return TopmostGuardAction::Reassert;
    }
    if *reassert_count == 1 && elapsed_since_last_ms >= 150 {
        *reassert_count = 2;
        return TopmostGuardAction::Reassert;
    }
    TopmostGuardAction::None
}

/// Scans the Z-order strictly above `hwnd` (`GW_HWNDPREV`) and returns `Some(blocker_hwnd)` when
/// any visible, non-cloaked external window (excluding our own process windows, Taskbar, IME, and
/// click-through overlays) actually overlaps `hwnd` OR is the active external `WS_EX_TOPMOST` foreground window.
pub(crate) fn is_external_window_covering(hwnd: HWND, cur_fg: HWND) -> Option<HWND> {
    unsafe {
        let my_rect = get_window_rect(hwnd)?;
        let self_pid = GetCurrentProcessId();
        let mut cur = GetWindow(hwnd, GW_HWNDPREV).unwrap_or_default();
        let mut steps = 0u32;
        let mut stack_buf = [0u8; 128];
        while !cur.0.is_null() && steps < 96 {
            if IsWindowVisible(cur).as_bool() && !IsIconic(cur).as_bool() {
                let mut pid = 0u32;
                GetWindowThreadProcessId(cur, Some(&mut pid));
                if pid != 0 && pid != self_pid {
                    let ex = get_window_long_ptr(cur, GWL_EXSTYLE) as u32;
                    let is_click_through =
                        (ex & (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0))
                            == (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0);
                    if !is_click_through {
                        let ignore_cls = get_window_class_ascii_stack(cur, &mut stack_buf)
                            .is_some_and(is_ignorable_system_overlay_class);
                        if !ignore_cls {
                            let mut cloaked = 0u32;
                            let _ = DwmGetWindowAttribute(
                                cur,
                                DWMWA_CLOAKED,
                                (&mut cloaked as *mut u32).cast(),
                                std::mem::size_of::<u32>() as u32,
                            );
                            if cloaked == 0 {
                                if let Some(r) = get_window_rect(cur) {
                                    let non_empty =
                                        (r.right - r.left) >= 40 && (r.bottom - r.top) >= 30;
                                    if non_empty {
                                        let overlaps = r.left < my_rect.right
                                            && r.right > my_rect.left
                                            && r.top < my_rect.bottom
                                            && r.bottom > my_rect.top;
                                        let is_active_topmost_fg = !cur_fg.0.is_null()
                                            && cur == cur_fg
                                            && (ex & WS_EX_TOPMOST.0) != 0;
                                        if overlaps || is_active_topmost_fg {
                                            return Some(cur);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            cur = GetWindow(cur, GW_HWNDPREV).unwrap_or_default();
            steps += 1;
        }
        None
    }
}

fn is_window_above_foreground(hwnd: HWND) -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() || fg == hwnd {
            return true;
        }
        // When the Taskbar, a minimized window, or a WS_EX_TOPMOST utility window (e.g. KeePass
        // password dialog, pinned card, or always-on-top Task Manager) holds focus:
        // - First check whether an external topmost foreground window (`fg`) literally sits above
        //   and overlaps `hwnd` — if so, we ARE buried underneath it so hotkey should RAISE us!
        // - Otherwise check whether any visible non-topmost normal app window overlaps `hwnd`.
        let fg_is_topmost = (get_window_long_ptr(fg, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0) != 0;
        if is_taskbar_window(fg) || IsIconic(fg).as_bool() || fg_is_topmost {
            let Some(my_rect) = get_window_rect(hwnd) else {
                return true;
            };
            let self_pid = GetCurrentProcessId();
            let fg_is_external_topmost = fg_is_topmost
                && !is_taskbar_window(fg)
                && !IsIconic(fg).as_bool()
                && !is_same_process_hwnd(fg);
            let mut cur = GetWindow(hwnd, GW_HWNDPREV).unwrap_or_default();
            let mut steps = 0u32;
            while !cur.0.is_null() && steps < 512 {
                if IsWindowVisible(cur).as_bool() && !IsIconic(cur).as_bool() {
                    if fg_is_external_topmost && cur == fg {
                        if let Some(r) = get_window_rect(cur) {
                            let non_empty = (r.right - r.left) >= 40 && (r.bottom - r.top) >= 30;
                            let overlaps = r.left < my_rect.right
                                && r.right > my_rect.left
                                && r.top < my_rect.bottom
                                && r.bottom > my_rect.top;
                            if non_empty && overlaps {
                                return false;
                            }
                        }
                    }
                    let ex = get_window_long_ptr(cur, GWL_EXSTYLE) as u32;
                    let is_topmost_or_tool = (ex & (WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0)) != 0;
                    if !is_topmost_or_tool && !is_taskbar_window(cur) {
                        let mut pid = 0u32;
                        GetWindowThreadProcessId(cur, Some(&mut pid));
                        if pid != 0 && pid != self_pid {
                            let mut cloaked = 0u32;
                            let _ = DwmGetWindowAttribute(
                                cur,
                                DWMWA_CLOAKED,
                                (&mut cloaked as *mut u32).cast(),
                                std::mem::size_of::<u32>() as u32,
                            );
                            if cloaked == 0 {
                                if let Some(r) = get_window_rect(cur) {
                                    let non_empty = (r.right - r.left) >= 40 && (r.bottom - r.top) >= 40;
                                    let overlaps = r.left < my_rect.right
                                        && r.right > my_rect.left
                                        && r.top < my_rect.bottom
                                        && r.bottom > my_rect.top;
                                    if non_empty && overlaps {
                                        return false;
                                    }
                                }
                            }
                        }
                    }
                }
                cur = GetWindow(cur, GW_HWNDPREV).unwrap_or_default();
                steps += 1;
            }
            return true;
        }
        let mut cur = GetWindow(fg, GW_HWNDPREV).unwrap_or_default();
        let mut steps = 0u32;
        while !cur.0.is_null() && steps < 2048 {
            if cur == hwnd {
                return true;
            }
            cur = GetWindow(cur, GW_HWNDPREV).unwrap_or_default();
            steps += 1;
        }
        false
    }
}

/// Pure decision helper for Centered mode's foreground-change watcher:
/// returns `true` when the user switched foreground to a DIFFERENT non-taskbar external app
/// (e.g. opened File Explorer via Taskbar / Win+E, Alt+Tab, or clicked an elevated UIPI app)
/// so CopyBox auto-minimizes cleanly onto the Taskbar instead of lingering behind the new window.
fn eval_centered_fg_switch_should_dismiss(
    initial_fg: isize,
    current_fg: isize,
    self_hwnd: isize,
    current_fg_is_taskbar: bool,
    current_fg_is_self_pid: bool,
) -> bool {
    if current_fg == 0 || current_fg == self_hwnd || current_fg_is_self_pid || current_fg_is_taskbar
    {
        return false;
    }
    if initial_fg == 0 || initial_fg == self_hwnd {
        return true;
    }
    current_fg != initial_fg
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ToggleDecision {
    Show,
    Hide,
    MinimizeCentered,
}

/// Pure, deterministic visibility toggle resolver reconciling internal state, real OS window
/// visibility (`IsWindowVisible`), minimized state (`IsIconic`), active open/close animations,
/// and Centered Z-order. Eliminates "stuck invisible (won't open)" and "stuck visible (won't close)"!
fn decide_toggle_action(
    is_centered: bool,
    state_visible: bool,
    os_visible: bool,
    iconic: bool,
    anim_hiding: bool,
    anim_showing: bool,
    above_foreground: bool,
) -> ToggleDecision {
    if anim_hiding {
        return ToggleDecision::Show;
    }
    if anim_showing {
        return if is_centered {
            ToggleDecision::MinimizeCentered
        } else {
            ToggleDecision::Hide
        };
    }
    // If Windows hid the window (e.g. Win+D Show Desktop or style reset), ALWAYS Show even if state_visible drifted true.
    // Conversely, if the OS window is genuinely visible & unminimized (even if state_visible drifted false), Hide/Minimize!
    let _ = state_visible;
    if !os_visible || iconic {
        return ToggleDecision::Show;
    }
    if is_centered {
        if above_foreground {
            ToggleDecision::MinimizeCentered
        } else {
            ToggleDecision::Show
        }
    } else {
        ToggleDecision::Hide
    }
}

unsafe fn is_primary_mouse_down() -> bool {
    let vk = if GetSystemMetrics(SM_SWAPBUTTON) != 0 {
        VK_RBUTTON.0 as i32
    } else {
        VK_LBUTTON.0 as i32
    };
    (GetAsyncKeyState(vk) as u16 & 0x8000) != 0
}

unsafe fn is_secondary_mouse_down() -> bool {
    let vk = if GetSystemMetrics(SM_SWAPBUTTON) != 0 {
        VK_LBUTTON.0 as i32
    } else {
        VK_RBUTTON.0 as i32
    };
    (GetAsyncKeyState(vk) as u16 & 0x8000) != 0
}

unsafe fn is_any_mouse_button_down() -> bool {
    ((GetAsyncKeyState(VK_LBUTTON.0 as i32) | GetAsyncKeyState(VK_RBUTTON.0 as i32)) as u16
        & 0x8000)
        != 0
}

unsafe fn is_middle_mouse_down() -> bool {
    (GetAsyncKeyState(VK_MBUTTON.0 as i32) as u16 & 0x8000) != 0
}

/// Returns true ONLY when the current foreground window belongs to a strictly higher-integrity
/// process (e.g. an elevated Administrator app when CopyBox is Medium integrity), so Windows UIPI
/// masks `GetAsyncKeyState` / cross-window capture.
/// NEVER guess UIPI from `!is_primary_mouse_down()` — quick clicks or touchpad taps can release
/// `VK_LBUTTON` before `WM_MOUSEACTIVATE` / `WM_LBUTTONDOWN` runs, which would falsely steal focus
/// from normal apps like File Explorer's inline file rename!
unsafe fn is_foreground_uipi_blocking_input(self_hwnd: HWND) -> bool {
    let fg = GetForegroundWindow();
    if fg == self_hwnd || fg.0.is_null() {
        return false;
    }
    check_window_uipi_mismatch(fg) == UipiMismatch::TargetHigher
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DragTickAction {
    Continue,
    Commit,
    Cancel,
}

fn eval_drag_track_tick(
    uipi_no_async_key: bool,
    primary_down: bool,
    esc_down: bool,
    secondary_down: bool,
) -> DragTickAction {
    if !uipi_no_async_key {
        if !primary_down {
            return DragTickAction::Commit;
        }
        if esc_down || secondary_down {
            return DragTickAction::Cancel;
        }
    }
    DragTickAction::Continue
}

const TIMER_EDGE_POLL: usize = 1;
const TIMER_MEM_REFRESH: usize = 2;
const TIMER_HW_SYNC: usize = 3;
const TIMER_IDLE_TRIM: usize = 5;
const TIMER_CLICK_OUTSIDE: usize = 6;
const TIMER_HOVER_PREVIEW: usize = 7;
const TIMER_RESIZE_BADGE: usize = 8;
const TIMER_DRAG_AUTOSCROLL: usize = 9;
const TIMER_RESIZE_FLUSH: usize = 10;
const TIMER_DRAG_TRACK: usize = 11;
const TIMER_ANIM_WATCHDOG: usize = 12;
const TIMER_HUD_HIDE: usize = 13;
const TIMER_UNDO_EXPIRE: usize = 14;
const TIMER_BURN_CHECK: usize = 15;
const TIMER_TRAY_RETRY: usize = 16;
const TIMER_DEEP_IDLE_RECLAIM: usize = 17;
const TIMER_TRAY_VISIBILITY: usize = 18;
const TIMER_AUTO_UPDATE_CHECK: usize = 19;
const TIMER_MOUSE_WAKE_HOLD: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HostWindowMode {
    Sidebar,
    Centered,
    Cursor,
}

#[derive(Default)]
struct HwSnapshot {
    brightness: i32,
    volume: i32,
    vol_muted: bool,
    media: MediaInfo,
    busy: bool,
}

#[derive(Clone, Copy)]
struct ActiveResize {
    edge: u32,
    start_cursor: POINT,
    start_rect: RECT,
    last_rect: RECT,
    pending_rect: Option<RECT>,
    last_paint: Instant,
    uipi_no_async_key: bool,
    scale_ui: bool,
    start_font_pct: i32,
    start_scale_mode: UiScaleMode,
}

/// Computes the updated UI/font scale percentage (`85..=140`) when `resize_scales_ui` is enabled
/// and the user drags a window border or corner from `start_rect` to `cur_rect`.
fn compute_border_resize_scale_pct(
    edge: u32,
    start_rect: RECT,
    cur_rect: RECT,
    start_pct: i32,
) -> i32 {
    let sw = (start_rect.right - start_rect.left).max(1) as f32;
    let sh = (start_rect.bottom - start_rect.top).max(1) as f32;
    let cw = (cur_rect.right - cur_rect.left).max(1) as f32;
    let ch = (cur_rect.bottom - cur_rect.top).max(1) as f32;
    let rw = cw / sw;
    let rh = ch / sh;
    let ratio = match edge {
        HTLEFT | HTRIGHT => rw,
        HTTOP | HTBOTTOM => rh,
        HTTOPLEFT | HTTOPRIGHT | HTBOTTOMLEFT | HTBOTTOMRIGHT => (rw * rh).sqrt(),
        _ => (rw * rh).sqrt(),
    };
    let base = start_pct.clamp(85, 140) as f32;
    (base * ratio).round().clamp(85.0, 140.0) as i32
}

#[derive(Clone, Copy)]
struct ActiveWindowMove {
    start_cursor: POINT,
    start_pos: POINT,
    last_pos: POINT,
    moved: bool,
    uipi_no_async_key: bool,
}

#[derive(Clone, Copy)]
struct ActiveScrollbarDrag {
    target: ScrollbarTarget,
    track: RectF,
    thumb_h: f32,
    grab_offset_y: f32,
    max_scroll: f32,
    start_scroll_y: f32,
    uipi_no_async_key: bool,
}

const MIDDLE_AUTOSCROLL_DEADZONE_DIP: f32 = 10.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MiddleScrollTarget {
    Vertical(ScrollbarTarget),
    PillsX,
    TagsX,
    SnippetPillsX,
}

#[derive(Clone, Copy)]
struct ActiveMiddleAutoScroll {
    target: MiddleScrollTarget,
    axis: MiddleScrollAxis,
    anchor_screen: POINT,
    anchor_dip: (f32, f32),
    dragged_beyond_deadzone: bool,
    locked: bool,
    uipi_no_async_key: bool,
    last_tick: Instant,
    last_paint: Instant,
    accum_dip: f32,
}

fn compute_middle_autoscroll_velocity_dip_per_sec(
    offset_dip: f32,
    axis: MiddleScrollAxis,
) -> f32 {
    let abs_off = offset_dip.abs();
    if abs_off <= MIDDLE_AUTOSCROLL_DEADZONE_DIP {
        return 0.0;
    }
    let dist = abs_off - MIDDLE_AUTOSCROLL_DEADZONE_DIP;
    let speed = match axis {
        MiddleScrollAxis::Vertical => (35.0 + dist * 4.2 + dist * dist * 0.028).min(3600.0),
        MiddleScrollAxis::Horizontal => (30.0 + dist * 3.0 + dist * dist * 0.014).min(1800.0),
    };
    if offset_dip < 0.0 {
        -speed
    } else {
        speed
    }
}

/// Computes the new clamped vertical scroll offset for an interactive scrollbar drag.
fn compute_scrollbar_scroll_y(
    track_y: f32,
    track_h: f32,
    thumb_h: f32,
    max_scroll: f32,
    cursor_dip_y: f32,
    grab_offset_y: f32,
) -> f32 {
    if max_scroll <= 0.0 {
        return 0.0;
    }
    let travel = (track_h - thumb_h).max(0.0);
    if travel <= 0.5 {
        return 0.0;
    }
    let new_thumb_y = (cursor_dip_y - grab_offset_y).clamp(track_y, track_y + travel);
    (((new_thumb_y - track_y) / travel) * max_scroll).clamp(0.0, max_scroll)
}

/// Resolves a mouse-down on a scrollbar:
/// - Clicking directly on the thumb grabs it in-place (`immediate_jump = None`) with zero jump.
/// - Clicking on the track above/below the thumb immediately centers the thumb at the click point
///   (`immediate_jump = Some(scroll_y)`) and arms continuous drag scrubbing.
fn resolve_scrollbar_mousedown(sb: &ScrollbarGeometry, dip_y: f32) -> (f32, Option<f32>) {
    let thumb_h = sb.thumb_rect.h;
    if dip_y >= sb.thumb_rect.y - 2.0 && dip_y <= sb.thumb_rect.y + thumb_h + 2.0 {
        ((dip_y - sb.thumb_rect.y).clamp(0.0, thumb_h), None)
    } else {
        let grab_offset_y = thumb_h * 0.5;
        let jump_scroll = compute_scrollbar_scroll_y(
            sb.track.y,
            sb.track.h,
            thumb_h,
            sb.max_scroll,
            dip_y,
            grab_offset_y,
        );
        (grab_offset_y, Some(jump_scroll))
    }
}

/// Unified `WM_NCHITTEST` border/corner hit-test resolver.
/// Interactive scrollbars ALWAYS take precedence (`HTCLIENT`) over window-edge resize (`HTRIGHT`),
/// so hovering or dragging a vertical scrollbar never hijacks the cursor into horizontal width resize.
fn hit_test_window_nc_ex(
    wr: RECT,
    sx: i32,
    sy: i32,
    dpi_scale: f32,
    is_sidebar: bool,
    active_dock_left: bool,
    sidebar_top_dock: bool,
    on_scrollbar: bool,
) -> u32 {
    if on_scrollbar {
        return HTCLIENT;
    }
    let edge = (8.0 * dpi_scale).round().max(7.0) as i32;
    let corner = (15.0 * dpi_scale).round().max(13.0) as i32;

    if is_sidebar {
        if sidebar_top_dock {
            if wr.bottom - sy <= edge && sy <= wr.bottom {
                return HTBOTTOM;
            }
            return HTCLIENT;
        }
        if active_dock_left {
            if wr.right - sx <= edge && sx <= wr.right {
                return HTRIGHT;
            }
        } else if sx - wr.left <= edge && sx >= wr.left {
            return HTLEFT;
        }
        return HTCLIENT;
    }

    let on_l = sx - wr.left <= edge;
    let on_r = wr.right - sx <= edge;
    let on_t = sy - wr.top <= edge;
    let on_b = wr.bottom - sy <= edge;
    let near_l = sx - wr.left <= corner;
    let near_r = wr.right - sx <= corner;
    let near_t = sy - wr.top <= corner;
    let near_b = wr.bottom - sy <= corner;

    if near_l && near_t && (on_l || on_t) {
        return HTTOPLEFT;
    }
    if near_r && near_t && (on_r || on_t) {
        return HTTOPRIGHT;
    }
    if near_l && near_b && (on_l || on_b) {
        return HTBOTTOMLEFT;
    }
    if near_r && near_b && (on_r || on_b) {
        return HTBOTTOMRIGHT;
    }
    if on_l {
        return HTLEFT;
    }
    if on_r {
        return HTRIGHT;
    }
    if on_t {
        return HTTOP;
    }
    if on_b {
        return HTBOTTOM;
    }
    HTCLIENT
}

#[cfg(test)]
fn hit_test_window_nc(
    wr: RECT,
    sx: i32,
    sy: i32,
    dpi_scale: f32,
    is_sidebar: bool,
    active_dock_left: bool,
    on_scrollbar: bool,
) -> u32 {
    hit_test_window_nc_ex(
        wr,
        sx,
        sy,
        dpi_scale,
        is_sidebar,
        active_dock_left,
        false,
        on_scrollbar,
    )
}

fn is_resize_ht(ht: u32) -> bool {
    matches!(
        ht,
        HTLEFT | HTRIGHT | HTTOP | HTBOTTOM | HTTOPLEFT | HTTOPRIGHT | HTBOTTOMLEFT | HTBOTTOMRIGHT
    )
}

#[derive(Clone, Copy)]
struct CachedCursors {
    arrow: HCURSOR,
    hand: HCURSOR,
    ibeam: HCURSOR,
    size_all: HCURSOR,
    size_we: HCURSOR,
    size_ns: HCURSOR,
    size_nwse: HCURSOR,
    size_nesw: HCURSOR,
    no: HCURSOR,
    cross: HCURSOR,
}

impl CachedCursors {
    fn load() -> Self {
        unsafe {
            let arrow = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
            Self {
                arrow,
                hand: LoadCursorW(None, IDC_HAND).unwrap_or(arrow),
                ibeam: LoadCursorW(None, IDC_IBEAM).unwrap_or(arrow),
                size_all: LoadCursorW(None, IDC_SIZEALL).unwrap_or(arrow),
                size_we: LoadCursorW(None, IDC_SIZEWE).unwrap_or(arrow),
                size_ns: LoadCursorW(None, IDC_SIZENS).unwrap_or(arrow),
                size_nwse: LoadCursorW(None, IDC_SIZENWSE).unwrap_or(arrow),
                size_nesw: LoadCursorW(None, IDC_SIZENESW).unwrap_or(arrow),
                no: LoadCursorW(None, IDC_NO).unwrap_or(arrow),
                cross: LoadCursorW(None, IDC_CROSS).unwrap_or(arrow),
            }
        }
    }

    #[inline]
    fn for_resize_ht(&self, ht: u32) -> HCURSOR {
        match ht {
            HTLEFT | HTRIGHT => self.size_we,
            HTTOP | HTBOTTOM => self.size_ns,
            HTTOPLEFT | HTBOTTOMRIGHT => self.size_nwse,
            HTTOPRIGHT | HTBOTTOMLEFT => self.size_nesw,
            _ => self.arrow,
        }
    }
}

/// Computes Sidebar `(y, height)` within `work_rect` so both geometry layout and edge-wake
/// vertical hit-band stay 100% consistent (prevents waking outside a <100% height drawer).
fn compute_sidebar_vertical_span_dpi(
    work_rect: RECT,
    height_percent: i32,
    vertical_align: &str,
    dpi_scale: f32,
) -> (i32, i32) {
    let work_h = (work_rect.bottom - work_rect.top).max(240);
    let pct = height_percent.clamp(45, 100);
    let min_h = ((320.0 * dpi_scale.max(0.85)).round() as i32).min(work_h);
    let h = ((work_h as f32 * pct as f32 / 100.0).round() as i32).clamp(min_h, work_h);
    let y = if vertical_align.eq_ignore_ascii_case("Top") {
        work_rect.top
    } else if vertical_align.eq_ignore_ascii_case("Bottom") {
        work_rect.bottom - h
    } else {
        work_rect.top + (work_h - h) / 2
    };
    (y, h)
}

#[cfg(test)]
fn compute_sidebar_vertical_span(
    work_rect: RECT,
    height_percent: i32,
    vertical_align: &str,
) -> (i32, i32) {
    compute_sidebar_vertical_span_dpi(work_rect, height_percent, vertical_align, 1.0)
}

/// Computes Top-Docked Sidebar `(x, width)` within `work_rect` (symmetric to `compute_sidebar_vertical_span_dpi`).
/// Reuses `sidebar_height_percent` as width percentage and `sidebar_vertical_align` ("Top"=Left, "Center"=Center, "Bottom"=Right).
fn compute_sidebar_horizontal_span_dpi(
    work_rect: RECT,
    width_percent: i32,
    align: &str,
    dpi_scale: f32,
) -> (i32, i32) {
    let work_w = (work_rect.right - work_rect.left).max(360);
    let pct = width_percent.clamp(45, 100);
    let min_w = ((560.0 * dpi_scale.max(0.85)).round() as i32).min(work_w);
    let w = ((work_w as f32 * pct as f32 / 100.0).round() as i32).clamp(min_w, work_w);
    let x = if align.eq_ignore_ascii_case("Top") || align.eq_ignore_ascii_case("Left") {
        work_rect.left
    } else if align.eq_ignore_ascii_case("Bottom") || align.eq_ignore_ascii_case("Right") {
        work_rect.right - w
    } else {
        work_rect.left + (work_w - w) / 2
    };
    (x, w)
}

/// Hysteresis gate for Top-Docked Sidebar top-edge re-arming after a hide.
fn eval_top_edge_rearm_hysteresis(
    suppressed: &mut bool,
    cursor_y: i32,
    monitor_top: i32,
    rearm_margin_px: i32,
) -> bool {
    if !*suppressed {
        return true;
    }
    if cursor_y > monitor_top + rearm_margin_px {
        *suppressed = false;
        return true;
    }
    false
}

/// Hysteresis gate for Sidebar screen-edge re-arming after a hide.
/// Once hidden, the cursor must move at least `rearm_margin_px` inward from the monitor edge
/// before edge-hover can trigger again, completely preventing "pop -> hide -> pop" bounce loops.
fn eval_edge_rearm_hysteresis(
    suppressed: &mut bool,
    cursor_x: i32,
    monitor_left: i32,
    monitor_right: i32,
    rearm_margin_px: i32,
) -> bool {
    if !*suppressed {
        return true;
    }
    if cursor_x > monitor_left + rearm_margin_px && cursor_x < monitor_right - rearm_margin_px {
        *suppressed = false;
        return true;
    }
    false
}

#[derive(Clone, Copy)]
enum WindowAnim {
    SidebarSlide {
        start_x: i32,
        target_x: i32,
        start_y: i32,
        target_y: i32,
        started_at: Instant,
        duration_ms: f32,
        hide_on_finish: bool,
    },
    PopoverFade {
        x: i32,
        start_y: i32,
        target_y: i32,
        start_alpha: u8,
        target_alpha: u8,
        started_at: Instant,
        duration_ms: f32,
        hide_on_finish: bool,
    },
}

pub(crate) fn is_taskbar_window(hwnd: HWND) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    let mut stack_buf = [0u8; 128];
    if let Some(cls) = get_window_class_ascii_stack(hwnd, &mut stack_buf) {
        return cls.eq_ignore_ascii_case("Shell_TrayWnd")
            || cls.eq_ignore_ascii_case("Shell_SecondaryTrayWnd")
            || cls.eq_ignore_ascii_case("NotifyIconOverflowWindow")
            || cls.eq_ignore_ascii_case("TopLevelWindowForOverflowXamlIsland");
    }
    false
}

/// Evaluates whether the CopyBox window counts as "active foreground / in use"
/// for `TrayIconMode::HideWhenForeground` (#38):
/// - Hidden, animating-to-hide, or minimized => `false` (background -> show tray icon)
/// - Native OS foreground belongs to CopyBox (or its owned popup/dialog) => `true` (hide tray icon)
/// - Visible topmost window (Sidebar / Cursor / Pinned) unobstructed by another window => `true`
/// - Visible unpinned Centered window freshly opened above foreground (`host_above_foreground &&
///   above_foreground`) => `true`; once unfocused or covered by another window => `false`
fn is_window_foreground_for_tray(
    visible_and_not_minimized: bool,
    anim_hiding: bool,
    fg_is_self_or_owned: bool,
    window_is_topmost: bool,
    above_foreground: bool,
    host_above_foreground: bool,
) -> bool {
    if !visible_and_not_minimized || anim_hiding {
        return false;
    }
    if fg_is_self_or_owned {
        return true;
    }
    if window_is_topmost {
        return above_foreground;
    }
    host_above_foreground && above_foreground
}

/// Pure tray-icon visibility policy (#25 + #38):
/// returns `(effective_show_tray, fell_back_for_safety)`.
/// - `"Always"`: always visible
/// - `"HideWhenForeground"`: hidden while window is in active foreground/topmost use; automatically
///   shown whenever window is hidden, minimized, unfocused, or occluded (never risks lockout)
/// - `"Hide"`: hidden unless NO global wake path is active, in which case falls back to visible
fn resolve_tray_icon_visibility_for_mode(
    mode: &str,
    window_in_foreground: bool,
    has_wake_path: bool,
) -> (bool, bool) {
    if mode.eq_ignore_ascii_case("HideWhenForeground") {
        return (!window_in_foreground, false);
    }
    if mode.eq_ignore_ascii_case("Hide") {
        return if has_wake_path {
            (false, false)
        } else {
            (true, true)
        };
    }
    (true, false)
}

/// Legacy boolean helper preserved for unit tests & backwards compatibility (#25).
#[cfg(test)]
fn resolve_tray_icon_visibility(
    setting_show_tray: bool,
    has_wake_path: bool,
) -> (bool, bool) {
    resolve_tray_icon_visibility_for_mode(
        if setting_show_tray { "Always" } else { "Hide" },
        false,
        has_wake_path,
    )
}

struct WindowHost {
    hwnd: HWND,
    gfx: Option<GfxContext>,
    rt: Option<ID2D1HwndRenderTarget>,
    layered: Option<LayeredSurface>,
    thumbs: ThumbCache,
    state: AppState,
    tray: Option<TrayIcon>,
    tray_icon_handle: Option<HICON>,
    tray_retry_count: u8,
    in_tray_menu: bool,
    tray_vis_timer_active: bool,
    tray_bg_pending_since: Option<Instant>,
    tray_vis_last_fg: isize,
    tray_vis_stable_ticks: u8,
    is_self_test: bool,
    wheel_scroll_lines: u32,
    styled_mode: HostWindowMode,
    styled_centered_taskbar: bool,
    surface_is_layered: bool,
    last_layered_ok: bool,

    visible: bool,
    in_modal_dialog: bool,
    suppress_wm_size_paint: bool,
    pending_icon_repaint: bool,
    sizemove_start_rect: Option<RECT>,
    sizemove_start_font_pct: Option<i32>,
    sizemove_start_scale_mode: Option<UiScaleMode>,
    active_resize: Option<ActiveResize>,
    active_window_move: Option<ActiveWindowMove>,
    active_scrollbar: Option<ActiveScrollbarDrag>,
    active_middle_scroll: Option<ActiveMiddleAutoScroll>,
    suppress_esc_until: Option<Instant>,
    suppress_next_rbutton_up: bool,
    drag_restore_fg: Option<HWND>,
    monitor_dpi_scale: f32,
    dpi_scale: f32,
    slider_drag_px_track: Option<(f32, f32)>,
    slider_drag_uipi: bool,
    slider_drag_start_font_pct: Option<i32>,
    cursors: CachedCursors,
    hover_hand_cursor: bool,
    hover_ibeam_cursor: bool,
    hover_pt: Option<(f32, f32)>,
    last_hover_sig: Option<(Option<usize>, Option<UiAction>, Option<ScrollbarTarget>)>,
    tracking_mouse: bool,
    drag_candidate: Option<(usize, i32, i32, RectF)>,
    snippet_drag_candidate: Option<(i64, bool, i32, i32)>,
    pending_snippet_click: Option<(i64, bool)>,
    pending_snippet_dblclk: Option<(i64, bool)>,
    has_pending_burns: bool,
    pending_backup_rx: Option<std::sync::mpsc::Receiver<BackupJobResult>>,
    pending_ditto_rx: Option<std::sync::mpsc::Receiver<Result<DittoImportReport, DittoImportError>>>,
    pending_full_data_rx: Option<std::sync::mpsc::Receiver<FullDataJobResult>>,
    pending_update_rx:
        Option<std::sync::mpsc::Receiver<(bool, Result<UpdateCheckOutcome, UpdateCheckError>)>>,
    pending_update_manual: bool,
    alt_drag_paste: Option<usize>,
    pending_multi_toggle: Option<usize>,
    pending_single_click_paste: Option<usize>,
    pending_dblclk_paste: Option<usize>,
    pending_vv_erase: Option<(HWND, Instant)>,
    edge_hover_started_at: Option<(bool, Instant)>,
    suppress_edge_wake_until_exit: bool,
    outside_hover_ticks: u8,
    mouse_entered_after_show: bool,
    last_edge_poll_pt: Option<(i32, i32)>,
    edge_poll_timer_running: bool,
    last_hide_at: Instant,
    last_toggle_at: Instant,
    last_slider_change: Instant,
    registered_custom_hotkeys: usize,
    main_hotkey_via_reg: bool,
    win_v_via_reg: bool,
    db_dirty: bool,
    chrome_dirty: bool,
    shown_at: Instant,
    centered_open_fg: HWND,
    centered_was_minimized: bool,
    last_zorder_fg: isize,
    last_zorder_fg_reasserts: u8,
    last_zorder_reassert_at: Instant,
    last_zorder_probe_at: Instant,
    uipi_topmost_hint_pid: u32,
    prev_mouse_down: bool,
    mouse_wake_armed_seq: u32,
    mouse_hook: Option<HHOOK>,
    kb_hook: Option<HHOOK>,

    window_anim: Option<WindowAnim>,
    anim_gen: u32,
    active_dock_left: bool,
    preview_popup: PreviewPopup,
    queue_hud: QueueHudWindow,
    boot_at: Instant,
    last_merge_collect_hash: String,
    last_merge_collect_ms: u64,
    pending_preview_card_id: Option<i64>,
    pending_preview_idx: Option<usize>,
    lan_queue: Arc<Mutex<Vec<LanEvent>>>,
    drop_queue: Arc<Mutex<Vec<DropTargetEvent>>>,
    batch_done_result: Arc<Mutex<Option<(usize, BatchAbortReason, Vec<ClipboardItem>)>>>,
    hw_snap: Arc<Mutex<HwSnapshot>>,
}

impl WindowHost {
    fn window_mode(&self) -> HostWindowMode {
        let s = &self.state.settings_mgr.settings;
        if s.is_centered_mode() {
            HostWindowMode::Centered
        } else if s.is_cursor_mode() {
            HostWindowMode::Cursor
        } else {
            HostWindowMode::Sidebar
        }
    }

    fn is_sidebar_mode(&self) -> bool {
        self.window_mode() == HostWindowMode::Sidebar
    }

    fn is_centered_mode(&self) -> bool {
        self.window_mode() == HostWindowMode::Centered
    }

    /// True when Centered mode is configured to display a Windows Taskbar icon (`WS_EX_APPWINDOW`).
    /// When `false`, Centered mode uses `WS_EX_TOOLWINDOW` and hides directly to background like Sidebar/Cursor.
    fn centered_uses_taskbar(&self) -> bool {
        self.is_centered_mode() && self.state.settings_mgr.settings.centered_show_in_taskbar
    }

    fn is_cursor_mode(&self) -> bool {
        self.window_mode() == HostWindowMode::Cursor
    }

    fn is_sidebar_top_dock(&self) -> bool {
        self.state.settings_mgr.settings.is_sidebar_top_dock()
    }

    fn uses_minimal_layout(&self) -> bool {
        self.state.settings_mgr.settings.uses_minimal_layout()
    }

    fn sync_effective_dpi_scale(&mut self) {
        let zoom = self.state.settings_mgr.settings.effective_ui_zoom();
        self.dpi_scale = (self.monitor_dpi_scale.max(1.0) * zoom).max(0.85);
    }

    fn compute_wide_cols_for_render_dip(&self, render_dip_w: f32) -> Option<usize> {
        if !self.uses_wide_layout() {
            return None;
        }
        let is_single_line = self.state.settings_mgr.settings.is_single_line_mode();
        Some(compute_wide_grid_cols(
            render_dip_w,
            is_single_line,
            self.is_sidebar_top_dock(),
        ))
    }

    fn sync_border_resize_ui_scale(&mut self, rz: ActiveResize, next: RECT) -> Option<i32> {
        if !rz.scale_ui {
            return None;
        }
        let next_pct =
            compute_border_resize_scale_pct(rz.edge, rz.start_rect, next, rz.start_font_pct);
        let target_mode = if rz.start_scale_mode == UiScaleMode::UiOnly {
            UiScaleMode::UiOnly
        } else {
            UiScaleMode::UiAndText
        };
        let s = &mut self.state.settings_mgr.settings;
        if s.font_size_percent != next_pct || s.effective_scale_mode() != target_mode {
            s.font_size_percent = next_pct;
            s.set_scale_mode(target_mode);
            self.sync_effective_dpi_scale();
            if let Some(ref mut gfx) = self.gfx {
                gfx.apply_scale_mode(next_pct, target_mode);
            }
            if let Some(ref rt) = self.rt {
                let d = 96.0 * self.dpi_scale;
                unsafe {
                    rt.SetDpi(d, d);
                }
            }
            self.state.sidebar_layout_ver = 0;
            self.state.wide_layout_ver = 0;
            self.state.invalidate_minimal_layout();
        }
        Some(next_pct)
    }

    fn uses_compact_layout(&self) -> bool {
        self.state.settings_mgr.settings.uses_compact_layout()
    }

    fn uses_wide_layout(&self) -> bool {
        !self.uses_minimal_layout() && self.state.settings_mgr.settings.uses_wide_layout()
    }

    /// Min/max resize DIP bounds `(min_w, max_w, min_h, max_h)` for the active mode & style.
    fn resize_dip_limits(&self) -> (i32, i32, i32, i32) {
        if self.is_sidebar_top_dock() {
            return (560, 2400, 220, 640);
        }
        if self.uses_minimal_layout() {
            return match self.window_mode() {
                HostWindowMode::Sidebar => (300, 560, 320, 4000),
                HostWindowMode::Centered | HostWindowMode::Cursor => (300, 560, 360, 980),
            };
        }
        match self.window_mode() {
            HostWindowMode::Sidebar => (320, 560, 320, 4000),
            HostWindowMode::Centered => (420, 1400, 380, 1050),
            HostWindowMode::Cursor => {
                if self.uses_wide_layout() {
                    (420, 1400, 360, 1050)
                } else {
                    (320, 560, 360, 980)
                }
            }
        }
    }

    /// Returns true when the window renders via 32bpp premultiplied per-pixel alpha
    /// (`UpdateLayeredWindow(ULW_ALPHA)`) so background translucency NEVER fades foreground text/icons.
    /// Centered, Cursor & Top-Docked Sidebar modes ALWAYS use LayeredSurface for 12px R-corners + 120FPS alpha micro-animations.
    /// Only Win11 native DWM Mica/Acrylic at 0% transparency on Left/Right Sidebar uses `ID2D1HwndRenderTarget`.
    fn uses_layered_surface(&self) -> bool {
        if !self.is_sidebar_mode() || self.is_sidebar_top_dock() {
            return true;
        }
        // Windows 10 (including Enterprise LTSC 2019 Build 17763) lacks DWMWA_SYSTEMBACKDROP_TYPE:
        // always stay on stable per-pixel WS_EX_LAYERED without needless DWM surface toggling.
        if !supports_win11_system_backdrop() {
            return true;
        }
        let s = &self.state.settings_mgr.settings;
        let op = normalize_window_opacity(s.window_opacity);
        let use_dwm_backdrop = (s.backdrop_material.eq_ignore_ascii_case("Mica")
            || s.backdrop_material.eq_ignore_ascii_case("Acrylic"))
            && op >= 0.99;
        !use_dwm_backdrop
    }

    fn invalidate(&self) {
        unsafe {
            let _ = InvalidateRect(self.hwnd, None, false);
        }
    }

    fn sync_window_mode_styles(&mut self, keep_visible: bool) {
        let want_mode = self.window_mode();
        let want_layered = self.uses_layered_surface();
        let want_centered_taskbar = self.state.settings_mgr.settings.centered_show_in_taskbar;
        let same_centered_live = self.styled_mode == HostWindowMode::Centered
            && want_mode == HostWindowMode::Centered
            && keep_visible
            && self.visible
            && !unsafe { IsIconic(self.hwnd).as_bool() };
        let preserved_rect = if same_centered_live {
            get_window_rect(self.hwnd).filter(|r| (r.right - r.left) >= 240 && (r.bottom - r.top) >= 200)
        } else {
            None
        };
        let was_fg = same_centered_live && unsafe { GetForegroundWindow() == self.hwnd };
        let prev_modal = self.in_modal_dialog;
        self.in_modal_dialog = true;

        self.window_anim = None;
        stop_vsync_anim_pacer(self.hwnd);
        self.state.picking_cursor_return_settings = false;
        self.cancel_pick_cursor_custom_pos();

        // Release render targets so bitmaps are cleanly created for the active surface pipeline
        self.thumbs.clear();
        self.rt = None;
        self.layered = None;
        self.styled_mode = want_mode;
        self.styled_centered_taskbar = want_centered_taskbar;
        self.surface_is_layered = want_layered;
        self.chrome_dirty = true;
        self.last_zorder_fg = 0;
        self.last_zorder_fg_reasserts = 0;
        self.last_zorder_reassert_at = Instant::now() - Duration::from_secs(10);
        self.last_zorder_probe_at = Instant::now() - Duration::from_secs(10);

        let (_, _, mut tx, mut y, mut w, mut h) = self.compute_target_geometry();
        if let Some(rc) = preserved_rect {
            tx = rc.left;
            y = rc.top;
            w = rc.right - rc.left;
            h = rc.bottom - rc.top;
        }

        unsafe {
            // Hide briefly so Explorer Taskbar immediately adds/removes the Taskbar button
            // AND clearing WS_EX_LAYERED cleanly resets Windows's layered surface state!
            let _ = ShowWindow(self.hwnd, SW_HIDE);

            let base_ex = get_window_long_ptr(self.hwnd, GWL_EXSTYLE);
            let cleared_ex = base_ex
                & !((WS_EX_LAYERED.0
                    | WS_EX_TOOLWINDOW.0
                    | WS_EX_APPWINDOW.0
                    | WS_EX_TOPMOST.0
                    | WS_EX_NOACTIVATE.0) as isize);
            set_window_long_ptr(self.hwnd, GWL_EXSTYLE, cleared_ex);

            match want_mode {
                HostWindowMode::Centered => {
                    // Centered mode: Taskbar app window (`WS_EX_APPWINDOW`) when enabled, OR
                    // Taskbar-hidden tool window (`WS_EX_TOOLWINDOW`, matching Sidebar & Cursor) when disabled.
                    // Always uses per-pixel alpha ULW + `WS_EX_NOACTIVATE` to avoid stealing external focus.
                    // Keep `WS_EX_TOPMOST` when pinned or hovering over a topmost foreground window (e.g. KeePass).
                    let want_topmost = self.should_keep_window_topmost();
                    let (style, tb_flag) = if want_centered_taskbar {
                        ((WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU).0 as isize, WS_EX_APPWINDOW.0)
                    } else {
                        (WS_POPUP.0 as isize, WS_EX_TOOLWINDOW.0)
                    };
                    set_window_long_ptr(self.hwnd, GWL_STYLE, style);
                    let topmost_flag = if want_topmost { WS_EX_TOPMOST.0 } else { 0 };
                    let ex = cleared_ex
                        | ((tb_flag | WS_EX_LAYERED.0 | WS_EX_NOACTIVATE.0 | topmost_flag)
                            as isize);
                    set_window_long_ptr(self.hwnd, GWL_EXSTYLE, ex);
                    let _ = SetWindowPos(
                        self.hwnd,
                        if want_topmost {
                            HWND_TOPMOST
                        } else {
                            HWND_NOTOPMOST
                        },
                        tx,
                        y,
                        w,
                        h,
                        SWP_FRAMECHANGED | SWP_NOACTIVATE,
                    );
                }
                HostWindowMode::Cursor => {
                    // Cursor Follow mode: floating topmost tool-popover hidden from Taskbar, per-pixel alpha ULW, 0 focus theft
                    let style = WS_POPUP.0 as isize;
                    set_window_long_ptr(self.hwnd, GWL_STYLE, style);
                    let ex = cleared_ex
                        | ((WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_NOACTIVATE).0
                            as isize);
                    set_window_long_ptr(self.hwnd, GWL_EXSTYLE, ex);
                    let _ = SetWindowPos(
                        self.hwnd,
                        HWND_TOPMOST,
                        tx,
                        y,
                        w,
                        h,
                        SWP_FRAMECHANGED | SWP_NOACTIVATE,
                    );
                }
                HostWindowMode::Sidebar => {
                    // Sidebar mode: topmost edge drawer hidden from Taskbar; WS_EX_NOACTIVATE preserves target window input focus!
                    let style = WS_POPUP.0 as isize;
                    set_window_long_ptr(self.hwnd, GWL_STYLE, style);
                    let layered_flag = if want_layered { WS_EX_LAYERED.0 } else { 0 };
                    let ex = cleared_ex
                        | ((WS_EX_TOOLWINDOW.0
                            | WS_EX_TOPMOST.0
                            | WS_EX_NOACTIVATE.0
                            | layered_flag) as isize);
                    set_window_long_ptr(self.hwnd, GWL_EXSTYLE, ex);
                    let _ = SetWindowPos(
                        self.hwnd,
                        HWND_TOPMOST,
                        tx,
                        y,
                        w,
                        h,
                        SWP_FRAMECHANGED | SWP_NOACTIVATE,
                    );
                }
            }

            self.apply_visual_chrome();
            self.sync_edge_poll_timer();

            if want_mode == HostWindowMode::Centered && !keep_visible {
                let _ = KillTimer(self.hwnd, TIMER_CLICK_OUTSIDE);
                self.uninstall_outside_mouse_hook();
            }

            if keep_visible {
                self.visible = true;
                let exact_pos = Some(POINT { x: tx, y });
                let exact_sz = Some((w.max(1) as u32, h.max(1) as u32));
                match want_mode {
                    HostWindowMode::Centered => {
                        self.centered_was_minimized = false;
                        let fg = GetForegroundWindow();
                        self.centered_open_fg = if !fg.0.is_null() && !is_taskbar_window(fg) {
                            fg
                        } else {
                            HWND::default()
                        };
                        self.paint_with_opts(exact_pos, exact_sz, 255, false);
                        let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                        self.raise_centered_above_foreground(tx, y, w, h);
                        if was_fg && self.state.focused != FocusedField::None {
                            self.activate_for_input();
                        }
                        let _ = ValidateRect(self.hwnd, None);
                        self.sync_centered_dismiss_guards();
                    }
                    HostWindowMode::Cursor => {
                        self.paint_with_opts(exact_pos, exact_sz, 255, false);
                        let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                        let _ = SetWindowPos(
                            self.hwnd,
                            HWND_TOPMOST,
                            tx,
                            y,
                            w,
                            h,
                            SWP_NOACTIVATE,
                        );
                        let _ = ValidateRect(self.hwnd, None);
                        let _ = SetTimer(self.hwnd, TIMER_CLICK_OUTSIDE, 25, None);
                        self.install_outside_mouse_hook();
                    }
                    HostWindowMode::Sidebar => {
                        if self.uses_layered_surface() {
                            self.paint_with_opts(exact_pos, exact_sz, 255, false);
                            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                        } else {
                            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                            self.paint();
                        }
                        let _ = ValidateRect(self.hwnd, None);
                        let _ = SetTimer(self.hwnd, TIMER_CLICK_OUTSIDE, 25, None);
                        // Sidebar uses TIMER_CLICK_OUTSIDE + mouse-away retract (no global WH_MOUSE_LL hook!)
                        self.uninstall_outside_mouse_hook();
                    }
                }
                // Reset click/grace timers so the click that switched mode NEVER auto-hides the new window!
                self.shown_at = Instant::now();
                self.outside_hover_ticks = 0;
                self.mouse_entered_after_show = false;
                self.prev_mouse_down = true;
            } else {
                self.visible = false;
            }
        }

        self.in_modal_dialog = prev_modal;
        self.sync_tray_icon_visibility(false);
    }

    fn apply_visual_chrome(&mut self) {
        self.chrome_dirty = false;
        let dark = !is_light_theme_with_system(
            &self.state.settings_mgr.settings.theme_mode,
            self.state.system_is_light_theme,
        );
        let backdrop = self.state.settings_mgr.settings.backdrop_material.clone();
        let want_layered = self.uses_layered_surface();
        let mut surface_changed = false;

        unsafe {
            let cur_ex = get_window_long_ptr(self.hwnd, GWL_EXSTYLE);
            let has_layered = (cur_ex & (WS_EX_LAYERED.0 as isize)) != 0;

            if want_layered {
                // Per-pixel 32bpp premultiplied alpha via UpdateLayeredWindow(ULW_ALPHA):
                // Background opacity scales freely while text, icons & images stay 100% opaque (alpha=255).
                // NEVER call SetLayeredWindowAttributes(LWA_ALPHA) here!
                let zero = MARGINS {
                    cxLeftWidth: 0,
                    cxRightWidth: 0,
                    cyTopHeight: 0,
                    cyBottomHeight: 0,
                };
                let _ = DwmExtendFrameIntoClientArea(self.hwnd, &zero);
                apply_window_backdrop(self.hwnd, "Default", dark, false);

                if !self.surface_is_layered || !has_layered {
                    self.thumbs.clear();
                    self.rt = None;
                    self.layered = None;
                    let next_ex = cur_ex | (WS_EX_LAYERED.0 as isize);
                    set_window_long_ptr(self.hwnd, GWL_EXSTYLE, next_ex);
                    let _ = SetWindowPos(
                        self.hwnd,
                        None,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED | SWP_NOACTIVATE,
                    );
                    self.surface_is_layered = true;
                    surface_changed = true;
                }
            } else {
                // Win11 native Mica / Acrylic backdrop at 0% transparency on Sidebar (ID2D1HwndRenderTarget)
                if self.surface_is_layered || has_layered {
                    self.thumbs.clear();
                    self.rt = None;
                    self.layered = None;
                    let next_ex = cur_ex & !(WS_EX_LAYERED.0 as isize);
                    set_window_long_ptr(self.hwnd, GWL_EXSTYLE, next_ex);
                    let _ = SetWindowPos(
                        self.hwnd,
                        None,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED | SWP_NOACTIVATE,
                    );
                    self.surface_is_layered = false;
                    surface_changed = true;
                }
                let margins = MARGINS {
                    cxLeftWidth: -1,
                    cxRightWidth: -1,
                    cyTopHeight: -1,
                    cyBottomHeight: -1,
                };
                let _ = DwmExtendFrameIntoClientArea(self.hwnd, &margins);
                apply_window_backdrop(self.hwnd, &backdrop, dark, false);
            }
        }

        if surface_changed && self.visible {
            self.paint();
            unsafe {
                let _ = ValidateRect(self.hwnd, None);
            }
        }
        self.sync_pin_window_theme();
    }

    fn sync_pin_window_theme(&self) {
        let s = &self.state.settings_mgr.settings;
        let spec = get_spec_with_system(&s.theme_mode, self.state.system_is_light_theme);
        refresh_all_pin_window_themes(
            spec,
            s.font_size_percent,
            s.effective_scale_mode(),
            self.state.lang(),
        );
    }

    fn pin_card_to_screen(&mut self, item: &ClipboardItem) -> bool {
        if item.is_file() {
            return false;
        }
        // Only resolve full DB content for moderately sized truncated cards so pinning a massive
        // legacy Excel row never duplicates tens of megabytes into a floating pin window.
        let resolved = if item.content_truncated && item.char_count <= 262_144 {
            self.resolve_full_item(item)
        } else {
            std::borrow::Cow::Borrowed(item)
        };
        let item = resolved.as_ref();
        let s = &self.state.settings_mgr.settings;
        let spec = get_spec_with_system(&s.theme_mode, self.state.system_is_light_theme);
        let lang = self.state.lang().to_string();
        let is_masked = s.auto_mask_sensitive_data && !self.state.revealed_masks.contains(&item.id);
        let Some(pin_spec) =
            build_pin_spec_from_card(item, is_masked, spec, &lang, s.font_size_percent)
                .map(|p| {
                    p.with_scale_mode(s.effective_scale_mode())
                        .with_clip_suppressor(self.state.clip_guard.suppressor())
                })
        else {
            return false;
        };
        if spawn_pin_window(pin_spec) {
            self.state.set_toast(tr(&lang, "ToastPinOpened"));
            true
        } else {
            false
        }
    }

    fn pin_snippet_to_screen(&mut self, snip: &SnippetItem) -> bool {
        if snip.is_file() {
            return false;
        }
        let s = &self.state.settings_mgr.settings;
        let spec = get_spec_with_system(&s.theme_mode, self.state.system_is_light_theme);
        let lang = self.state.lang().to_string();
        let expanded = if snip.is_image() {
            None
        } else if snip.is_queue_group() {
            Some(snip.queue_steps().join("\n"))
        } else {
            let prior = get_clipboard_text();
            Some(expand_macros(&snip.content, prior.as_deref(), None, &lang))
        };
        let is_masked = (snip.is_sensitive || s.auto_mask_sensitive_data)
            && !self.state.revealed_snippet_masks.contains(&snip.id);
        let Some(pin_spec) =
            build_pin_spec_from_snippet(snip, expanded, is_masked, spec, &lang, s.font_size_percent)
                .map(|p| {
                    p.with_scale_mode(s.effective_scale_mode())
                        .with_clip_suppressor(self.state.clip_guard.suppressor())
                })
        else {
            return false;
        };
        if spawn_pin_window(pin_spec) {
            self.state.set_toast(tr(&lang, "ToastPinOpened"));
            true
        } else {
            false
        }
    }

    fn unregister_all_hotkeys(&mut self) {
        unregister_hotkey(self.hwnd, WIN_V_HOTKEY_ID);
        self.win_v_via_reg = false;
        self.main_hotkey_via_reg = false;
        WIN_V_HOOK_ARMED.store(false, Ordering::SeqCst);
        WIN_V_HELD.store(false, Ordering::SeqCst);
        WIN_V_SUPPRESS_START.store(false, Ordering::SeqCst);
        MAIN_HK_HOOK_ARMED.store(false, Ordering::SeqCst);
        MAIN_HK_MODS.store(0, Ordering::SeqCst);
        MAIN_HK_VK.store(0, Ordering::SeqCst);
        MAIN_HK_HELD.store(false, Ordering::SeqCst);
        REG_ALT_MASK_ARMED.store(false, Ordering::SeqCst);
        REG_ALT_MASK_MODS.store(0, Ordering::SeqCst);
        REG_ALT_MASK_VK.store(0, Ordering::SeqCst);
        REG_ALT_MASK_SENT.store(false, Ordering::SeqCst);
        QUEUE_NEXT_HK_ARMED.store(false, Ordering::SeqCst);
        QUEUE_NEXT_HK_MODS.store(0, Ordering::SeqCst);
        QUEUE_NEXT_HK_VK.store(0, Ordering::SeqCst);
        QUEUE_NEXT_HOLD_SWALLOW_UP.store(false, Ordering::SeqCst);
        DOUBLE_TAP_MODE.store(0, Ordering::SeqCst);
        if let Ok(mut dt) = double_tap_state().lock() {
            dt.reset();
        }
        MOUSE_WAKE_MODE.store(0, Ordering::SeqCst);
        MOUSE_WAKE_PHASE.store(MOUSE_WAKE_PHASE_IDLE, Ordering::SeqCst);
        MOUSE_WAKE_BYPASS_UNTIL_MS.store(0, Ordering::Relaxed);
        self.mouse_wake_armed_seq = 0;
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_MOUSE_WAKE_HOLD);
        }
        if let Ok(mut mw) = mouse_wake_state().lock() {
            mw.reset();
        }
        for i in 0..HotkeyAction::ALL_GLOBAL.len() {
            unregister_hotkey(self.hwnd, BUILTIN_GLOBAL_HOTKEY_BASE + i as i32);
        }
        for i in 0..self.registered_custom_hotkeys {
            unregister_hotkey(self.hwnd, CUSTOM_ACTION_HOTKEY_BASE + i as i32);
        }
        self.registered_custom_hotkeys = 0;
        self.sync_kb_hook();
        self.sync_mouse_hook();
        self.update_tray_tooltip();
    }

    fn register_all_hotkeys(&mut self) {
        self.unregister_all_hotkeys();

        let s = &self.state.settings_mgr.settings;
        let want_win_v = s.takeover_win_v;
        for (i, &act) in HotkeyAction::ALL_GLOBAL.iter().enumerate() {
            let g_str = effective_binding(s, act);
            if let Some(g) = parse_gesture(&g_str) {
                if is_valid_for_scope(g, HotkeyScope::Global) {
                    let ok = register_hotkey(
                        self.hwnd,
                        BUILTIN_GLOBAL_HOTKEY_BASE + i as i32,
                        g.win32_mods(),
                        g.vk,
                    );
                    if act == HotkeyAction::ToggleWindow {
                        let mods_mask = u32::from(g.ctrl)
                            | (u32::from(g.alt) << 1)
                            | (u32::from(g.shift) << 2)
                            | (u32::from(g.win) << 3);
                        if ok {
                            self.main_hotkey_via_reg = true;
                            MAIN_HK_HOOK_ARMED.store(false, Ordering::SeqCst);
                            if g.alt || g.win {
                                REG_ALT_MASK_MODS.store(mods_mask, Ordering::SeqCst);
                                REG_ALT_MASK_VK.store(g.vk, Ordering::SeqCst);
                                REG_ALT_MASK_SENT.store(false, Ordering::SeqCst);
                                REG_ALT_MASK_ARMED.store(true, Ordering::SeqCst);
                            } else {
                                REG_ALT_MASK_ARMED.store(false, Ordering::SeqCst);
                            }
                        } else {
                            // Dual-track fallback: if another app claimed Alt+V (or custom main hotkey),
                            // arm lightweight WH_KEYBOARD_LL fallback so toggling NEVER silently breaks!
                            self.main_hotkey_via_reg = false;
                            REG_ALT_MASK_ARMED.store(false, Ordering::SeqCst);
                            MAIN_HK_MODS.store(mods_mask, Ordering::SeqCst);
                            MAIN_HK_VK.store(g.vk, Ordering::SeqCst);
                            MAIN_HK_HELD.store(false, Ordering::SeqCst);
                            MAIN_HK_HOOK_ARMED.store(true, Ordering::SeqCst);
                        }
                    } else if act == HotkeyAction::PasteNextQueue {
                        let mods_mask = u32::from(g.ctrl)
                            | (u32::from(g.alt) << 1)
                            | (u32::from(g.shift) << 2)
                            | (u32::from(g.win) << 3);
                        QUEUE_NEXT_HK_MODS.store(mods_mask, Ordering::SeqCst);
                        QUEUE_NEXT_HK_VK.store(g.vk, Ordering::SeqCst);
                        QUEUE_NEXT_HOLD_SWALLOW_UP.store(false, Ordering::SeqCst);
                        QUEUE_NEXT_HK_ARMED.store(mods_mask != 0 && g.vk != 0, Ordering::SeqCst);
                    }
                }
            }
        }

        if s.enable_legacy_system_actions {
            for (i, act) in s.custom_actions.iter().enumerate() {
                if let Some((cm, cvk)) = try_parse_hotkey_gesture(&act.hotkey) {
                    let _ =
                        register_hotkey(self.hwnd, CUSTOM_ACTION_HOTKEY_BASE + i as i32, cm, cvk);
                }
                self.registered_custom_hotkeys = i + 1;
            }
        }

        // Scheme C dual-track Win + V takeover:
        // Track 1: try standard RegisterHotKey first (zero-hook & works even over Admin windows if released).
        // Track 2: fall back cleanly to lightweight WH_KEYBOARD_LL + 0xE8 Start-Menu mask key.
        if want_win_v {
            if register_win_v_hotkey(self.hwnd) {
                self.win_v_via_reg = true;
                WIN_V_HOOK_ARMED.store(false, Ordering::SeqCst);
            } else {
                self.win_v_via_reg = false;
                WIN_V_HOOK_ARMED.store(true, Ordering::SeqCst);
            }
        }
        self.sync_double_tap_config();
        self.sync_mouse_wake_config();
        self.sync_kb_hook();
        self.sync_tray_icon_visibility(false);
        self.update_tray_tooltip();
    }

    fn sync_double_tap_config(&mut self) {
        let s = &self.state.settings_mgr.settings;
        let mode = if self.state.recording_hotkey.is_some() {
            DoubleTapWakeMode::Off
        } else {
            s.effective_double_tap_wake_mode()
        };
        let prev = DOUBLE_TAP_MODE.swap(mode.as_u8(), Ordering::SeqCst);
        DOUBLE_TAP_INTERVAL_MS.store(s.effective_double_tap_interval_ms() as u32, Ordering::SeqCst);
        DOUBLE_TAP_DND_FULLSCREEN.store(s.enable_fullscreen_dnd, Ordering::SeqCst);
        DOUBLE_TAP_DND_MANUAL.store(s.is_manual_dnd_mode, Ordering::SeqCst);
        if prev != mode.as_u8() || mode == DoubleTapWakeMode::Off {
            if let Ok(mut dt) = double_tap_state().lock() {
                dt.reset();
            }
        }
    }

    fn sync_mouse_wake_config(&mut self) {
        let s = &self.state.settings_mgr.settings;
        let mode = if self.state.recording_hotkey.is_some() || self.is_self_test {
            MouseWakeMode::Off
        } else {
            s.effective_mouse_wake_mode()
        };
        let prev = MOUSE_WAKE_MODE.swap(mode.as_u8(), Ordering::SeqCst);
        MOUSE_WAKE_HOLD_MS.store(s.effective_mouse_wake_hold_ms(), Ordering::SeqCst);
        // Scale deadzone strictly by physical monitor DPI (not in-app font zoom!)
        let dz = (8.0 * self.monitor_dpi_scale.max(1.0)).round().clamp(8.0, 20.0) as i32;
        MOUSE_WAKE_DEADZONE_PX.store(dz, Ordering::Relaxed);
        MOUSE_WAKE_DND_MANUAL.store(s.is_manual_dnd_mode, Ordering::SeqCst);
        MOUSE_WAKE_BYPASS_UNTIL_MS.store(0, Ordering::Relaxed);
        if prev != mode.as_u8() || mode == MouseWakeMode::Off || s.is_manual_dnd_mode {
            self.mouse_wake_armed_seq = 0;
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_MOUSE_WAKE_HOLD);
            }
            if let Ok(mut mw) = mouse_wake_state().lock() {
                mw.reset();
                MOUSE_WAKE_PHASE.store(mw.phase_code(), Ordering::SeqCst);
            }
        }
        self.sync_mouse_hook();
    }

    fn is_mouse_wake_blocked_by_fg_dnd(&self, check_cursor_uipi: bool) -> bool {
        if self.state.recording_hotkey.is_some() || self.in_modal_dialog {
            return true;
        }
        let s = &self.state.settings_mgr.settings;
        if s.is_manual_dnd_mode {
            return true;
        }
        // When CopyBox is medium-integrity and the user is clicking over an elevated (UIPI) window,
        // never swallow-and-replay because Windows UIPI would silently drop replayed SendInput!
        if check_cursor_uipi {
            if let Some(pt) = get_cursor_pos() {
                let under = unsafe {
                    let w = WindowFromPoint(pt);
                    if w.0.is_null() {
                        HWND::default()
                    } else {
                        let root = GetAncestor(w, GA_ROOT);
                        if root.0.is_null() { w } else { root }
                    }
                };
                if !under.0.is_null()
                    && under != self.hwnd
                    && !is_same_process_hwnd(under)
                    && matches!(
                        check_window_uipi_mismatch(under),
                        UipiMismatch::TargetHigher
                    )
                {
                    return true;
                }
            }
        }
        if !self.is_effectively_visible() {
            if s.enable_fullscreen_dnd && is_foreground_fullscreen_or_game() {
                return true;
            }
            let fg = unsafe { GetForegroundWindow() };
            let proc_name = get_window_process_name_only(fg);
            if !proc_name.is_empty() && is_process_blacklisted(&proc_name, s) {
                return true;
            }
        }
        false
    }

    fn fire_mouse_wake_toggle(&mut self, from_double_btn: Option<MouseWakeButton>) {
        if popup_menu::is_active() {
            popup_menu::dismiss_active_popup_menu();
            return;
        }
        if self.is_mouse_wake_blocked_by_fg_dnd(false) {
            arm_mouse_wake_bypass_2s();
            // Never black-hole a swallowed 2nd double-click when DND/blacklist blocked the wake!
            if let Some(btn) = from_double_btn {
                let cleared = if let Ok(mut mw) = mouse_wake_state().lock() {
                    let ok = mw.clear_swallow_up_for(btn);
                    MOUSE_WAKE_PHASE.store(mw.phase_code(), Ordering::SeqCst);
                    ok
                } else {
                    false
                };
                if cleared {
                    replay_synthetic_mouse_button(btn, MOUSE_REPLAY_CLICK);
                }
            }
            return;
        }
        self.toggle_window(true);
    }

    fn has_active_wake_path(&self) -> bool {
        let hook_live = self.kb_hook.is_some();
        let main_hook_live = hook_live && MAIN_HK_HOOK_ARMED.load(Ordering::Relaxed);
        let win_v_hook_live = hook_live && WIN_V_HOOK_ARMED.load(Ordering::Relaxed);
        let double_tap_hook_live = hook_live
            && DOUBLE_TAP_MODE.load(Ordering::Relaxed) != 0
            && !DOUBLE_TAP_DND_MANUAL.load(Ordering::Relaxed);
        let mouse_wake_hook_live = self.mouse_hook.is_some()
            && MOUSE_WAKE_MODE.load(Ordering::Relaxed) != 0
            && !MOUSE_WAKE_DND_MANUAL.load(Ordering::Relaxed);
        let sidebar_edge_live =
            self.is_sidebar_mode() && !self.state.settings_mgr.settings.is_manual_dnd_mode;
        self.main_hotkey_via_reg
            || self.win_v_via_reg
            || main_hook_live
            || win_v_hook_live
            || double_tap_hook_live
            || mouse_wake_hook_live
            || sidebar_edge_live
    }

    /// True grid column count for keyboard navigation, scroll-into-view, and drag-reorder
    /// (covers both Wide modes AND Top-Docked Minimal 2–4 column grids!).
    fn effective_card_grid_cols(&self) -> usize {
        if self.uses_compact_layout() && !(self.uses_minimal_layout() && self.is_sidebar_top_dock())
        {
            1
        } else {
            self.state.wide_cols.max(1)
        }
    }

    /// True ONLY when CopyBox is genuinely visible on screen (not hidden and not minimized to taskbar).
    fn is_effectively_visible(&self) -> bool {
        self.visible && unsafe { IsWindowVisible(self.hwnd).as_bool() && !IsIconic(self.hwnd).as_bool() }
    }

    /// Computes `(window_in_foreground, is_definitively_hidden_or_minimized)` for
    /// `TrayIconMode::HideWhenForeground` (#38).
    fn compute_tray_foreground_state(&self) -> (bool, bool) {
        let anim_hiding = matches!(
            self.window_anim,
            Some(
                WindowAnim::SidebarSlide {
                    hide_on_finish: true,
                    ..
                } | WindowAnim::PopoverFade {
                    hide_on_finish: true,
                    ..
                }
            )
        );
        let os_visible_unminimized =
            unsafe { IsWindowVisible(self.hwnd).as_bool() && !IsIconic(self.hwnd).as_bool() };
        let centered_minimized = self.centered_uses_taskbar() && self.centered_was_minimized;
        let visible_and_not_minimized =
            self.visible && !anim_hiding && os_visible_unminimized && !centered_minimized;
        if !visible_and_not_minimized {
            return (false, true);
        }
        let fg = unsafe { GetForegroundWindow() };
        let fg_is_self_or_owned = fg == self.hwnd || is_same_process_hwnd(fg);
        let window_is_topmost = self.should_keep_window_topmost();
        let above_fg = if fg_is_self_or_owned {
            true
        } else {
            is_window_above_foreground(self.hwnd)
        };
        if !window_is_topmost && !fg_is_self_or_owned && !above_fg {
            HOST_ABOVE_FOREGROUND.store(false, Ordering::Relaxed);
        }
        let in_fg = is_window_foreground_for_tray(
            true,
            false,
            fg_is_self_or_owned,
            window_is_topmost,
            above_fg,
            HOST_ABOVE_FOREGROUND.load(Ordering::Relaxed),
        );
        (in_fg, false)
    }

    /// Runs a lightweight 180ms foreground/occlusion watcher ONLY while `HideWhenForeground`
    /// is enabled AND the main window is currently visible (0 wakeups while hidden/minimized!).
    fn sync_tray_visibility_timer(&mut self, window_visible_unminimized: bool) {
        let want_timer = !self.is_self_test
            && window_visible_unminimized
            && self.state.settings_mgr.settings.effective_tray_icon_mode()
                == "HideWhenForeground";
        if want_timer && !self.tray_vis_timer_active {
            unsafe {
                let _ = SetTimer(self.hwnd, TIMER_TRAY_VISIBILITY, 180, None);
            }
            self.tray_vis_timer_active = true;
        } else if !want_timer && self.tray_vis_timer_active {
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_TRAY_VISIBILITY);
            }
            self.tray_vis_timer_active = false;
        }
    }

    /// Synchronizes system tray icon presence live according to `TrayIconMode` (#25 + #38),
    /// with automatic anti-lockout fallback whenever `"Hide"` has no active global wake path.
    fn sync_tray_icon_visibility(&mut self, notify_toast: bool) {
        if self.is_self_test {
            self.tray = None;
            self.sync_tray_visibility_timer(false);
            return;
        }
        // Never remove or recreate the tray icon while its own context menu is open!
        if self.in_tray_menu {
            return;
        }
        let mode = self.state.settings_mgr.settings.effective_tray_icon_mode();
        let (window_in_fg, hidden_or_minimized) = if mode == "HideWhenForeground" {
            self.compute_tray_foreground_state()
        } else {
            (false, true)
        };
        self.sync_tray_visibility_timer(!hidden_or_minimized);

        let (mut effective_show, fell_back) =
            resolve_tray_icon_visibility_for_mode(mode, window_in_fg, self.has_active_wake_path());

        // Anti-flicker debounce (120ms) ONLY when the window is still visibly on screen and
        // just lost focus / became occluded in `HideWhenForeground` mode; hiding or minimizing
        // restores the tray icon with 0ms latency!
        if mode == "HideWhenForeground" && !notify_toast {
            if effective_show && !hidden_or_minimized && self.tray.is_none() {
                match self.tray_bg_pending_since {
                    None => {
                        self.tray_bg_pending_since = Some(Instant::now());
                        effective_show = false;
                    }
                    Some(since) if since.elapsed() < Duration::from_millis(120) => {
                        effective_show = false;
                    }
                    Some(_) => {
                        self.tray_bg_pending_since = None;
                    }
                }
            } else {
                self.tray_bg_pending_since = None;
            }
        } else {
            self.tray_bg_pending_since = None;
        }

        if effective_show {
            if self.tray.is_none() {
                let s = &self.state.settings_mgr.settings;
                let batch_cnt = if s.external_batch_auto_queue() {
                    self.state.paste_queue.len()
                } else {
                    self.state.external_batch_items.len()
                };
                let is_paused = self.state.clip_guard.is_paused.load(Ordering::Relaxed);
                let tooltip = format_tray_tooltip(
                    self.state.lang(),
                    s,
                    self.state.external_batch_active,
                    batch_cnt,
                    is_paused,
                );
                self.tray = Some(TrayIcon::add(self.hwnd, self.tray_icon_handle, &tooltip));
                self.schedule_tray_retry_if_needed();
            }
            if notify_toast {
                let lang = self.state.lang().to_string();
                if fell_back {
                    self.state.set_toast(tr(&lang, "ToastTrayFallbackShown"));
                } else if mode == "Always" {
                    self.state.set_toast(tr(&lang, "ToastTrayAlwaysHint"));
                } else if mode == "HideWhenForeground" {
                    self.state.set_toast(tr(&lang, "ToastTrayBgOnlyHint"));
                }
            }
        } else {
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_TRAY_RETRY);
            }
            self.tray_retry_count = 0;
            let removed = self.tray.take().is_some();
            if notify_toast {
                let lang = self.state.lang().to_string();
                if mode == "HideWhenForeground" {
                    self.state.set_toast(tr(&lang, "ToastTrayBgOnlyHint"));
                } else if removed || mode == "Hide" {
                    self.state.set_toast(tr(&lang, "ToastTrayHiddenHint"));
                }
            }
        }
    }

    fn schedule_tray_retry_if_needed(&mut self) {
        if self.is_self_test {
            return;
        }
        let needs_retry = self.tray.as_ref().is_some_and(|t| !t.is_active());
        unsafe {
            if needs_retry {
                self.tray_retry_count = 0;
                let _ = SetTimer(self.hwnd, TIMER_TRAY_RETRY, 1500, None);
            } else {
                let _ = KillTimer(self.hwnd, TIMER_TRAY_RETRY);
                self.tray_retry_count = 0;
            }
        }
    }

    fn tick_tray_retry(&mut self) {
        if self.is_self_test {
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_TRAY_RETRY);
            }
            return;
        }
        let already_ok = self.tray.as_ref().map(|t| t.is_active()).unwrap_or(true);
        if already_ok {
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_TRAY_RETRY);
            }
            self.tray_retry_count = 0;
            return;
        }
        self.tray_retry_count = self.tray_retry_count.saturating_add(1);
        let s = &self.state.settings_mgr.settings;
        let batch_cnt = if s.external_batch_auto_queue() {
            self.state.paste_queue.len()
        } else {
            self.state.external_batch_items.len()
        };
        let is_paused = self.state.clip_guard.is_paused.load(Ordering::Relaxed);
        let tooltip = format_tray_tooltip(
            self.state.lang(),
            s,
            self.state.external_batch_active,
            batch_cnt,
            is_paused,
        );
        let icon_handle = self.tray_icon_handle;
        let active_now = if let Some(ref mut tray) = self.tray {
            tray.re_add(icon_handle, &tooltip);
            tray.is_active()
        } else {
            true
        };
        if active_now || self.tray_retry_count >= 30 {
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_TRAY_RETRY);
            }
        }
    }

    fn start_recording_hotkey(&mut self, action: HotkeyAction) {
        if self.state.recording_hotkey == Some(action) {
            self.cancel_recording_hotkey();
            return;
        }
        self.state.recording_hotkey = Some(action);
        self.state.focused = FocusedField::None;
        self.activate_for_input();
        // Temporarily unregister global hotkeys so pressing e.g. Alt+V or Ctrl+Alt+C
        // is captured directly instead of firing WM_HOTKEY, and arm low-level hook capture
        // so IME-intercepted shortcuts like `Ctrl+\`` are captured reliably!
        self.unregister_all_hotkeys();
        RECORD_HK_ARMED.store(true, Ordering::SeqCst);
        self.sync_kb_hook();
    }

    fn cancel_recording_hotkey(&mut self) {
        RECORD_HK_ARMED.store(false, Ordering::SeqCst);
        if self.state.recording_hotkey.take().is_some() {
            self.register_all_hotkeys();
        }
    }

    fn handle_record_key_event(
        &mut self,
        vk: u16,
        ctrl: bool,
        alt: bool,
        shift: bool,
        win: bool,
    ) -> bool {
        let Some(action) = self.state.recording_hotkey else {
            return false;
        };
        if vk == VK_ESCAPE.0 && !ctrl && !alt && !shift && !win {
            self.cancel_recording_hotkey();
            self.invalidate();
            return true;
        }
        if is_modifier_vk(vk as u32) {
            return true;
        }
        let Some(gesture_str) = format_gesture(ctrl, alt, shift, win, vk as u32) else {
            return true;
        };
        let Some(parsed) = parse_gesture(&gesture_str) else {
            return true;
        };
        let lang = self.state.lang().to_string();

        if !is_valid_for_scope(parsed, action.scope()) {
            self.state.set_toast(tr(&lang, "HotkeysGlobalNeedMod"));
            self.invalidate();
            return true;
        }

        if let Some(conflict) =
            find_conflict(&self.state.settings_mgr.settings, action, &gesture_str)
        {
            let conflict_name = tr(&lang, conflict.i18n_key());
            self.state
                .set_toast(tr_fmt1(&lang, "HotkeysConflictToast", conflict_name));
            self.invalidate();
            return true;
        }

        let mut used_hook_fallback = false;
        if action.scope() == HotkeyScope::Global {
            let is_os_reserved = (parsed.alt && !parsed.ctrl && !parsed.win && matches!(parsed.vk, 0x09 | 0x1B))
                || (parsed.win && !parsed.ctrl && !parsed.alt && parsed.vk == b'L' as u32)
                || (parsed.ctrl && parsed.alt && parsed.vk == 0x2E);
            if is_os_reserved {
                self.state.set_toast(tr(&lang, "HotkeysRegFailedToast"));
                self.invalidate();
                return true;
            }
            let probe_id = BUILTIN_GLOBAL_HOTKEY_BASE;
            let ok = register_hotkey(self.hwnd, probe_id, parsed.win32_mods(), parsed.vk);
            if !ok {
                if action == HotkeyAction::ToggleWindow {
                    // ToggleWindow already has dual-track WH_KEYBOARD_LL fallback (`MAIN_HK_HOOK_ARMED`),
                    // so shortcuts occupied by terminals/IMEs (e.g. `Ctrl+\``) still work seamlessly!
                    used_hook_fallback = true;
                } else {
                    self.state.set_toast(tr(&lang, "HotkeysRegFailedToast"));
                    self.invalidate();
                    return true;
                }
            } else {
                unregister_hotkey(self.hwnd, probe_id);
            }
        }

        set_binding(&mut self.state.settings_mgr.settings, action, &gesture_str);
        let _ = self.state.settings_mgr.save();
        self.state.recording_hotkey = None;
        RECORD_HK_ARMED.store(false, Ordering::SeqCst);
        self.register_all_hotkeys();
        self.update_tray_tooltip();
        let toast_key = if used_hook_fallback {
            "HotkeysSavedViaHookToast"
        } else {
            "HotkeysSavedToast"
        };
        self.state.set_toast(tr_fmt1(&lang, toast_key, &gesture_str));
        self.invalidate();
        true
    }

    fn execute_global_hotkey(&mut self, action: HotkeyAction) {
        match action {
            HotkeyAction::ToggleWindow => self.toggle_window(true),
            HotkeyAction::ExternalBatch => self.toggle_external_batch(),
            HotkeyAction::PasteNextQueue => self.execute_paste_next_queue(true),
            HotkeyAction::StepBackQueue => self.execute_step_back_queue(true),
            HotkeyAction::PasteAllQueue => self.execute_paste_all_queue(true),
            HotkeyAction::PastePlainLatest => {
                if !self.visible {
                    let fg = record_foreground_window();
                    if !fg.0.is_null() && fg != self.hwnd {
                        self.state.target_hwnd = fg;
                    }
                }
                if self.db_dirty {
                    self.state.reload_all();
                    self.db_dirty = false;
                }
                // Priority 1: Strip formatting from live Windows clipboard text right now!
                // (Works even if you just copied formatted text in WPS/Chrome/Word and have pinned cards or active filters!)
                if let Some(live_txt) = get_clipboard_text().filter(|t| !t.trim().is_empty()) {
                    let target = self.state.target_hwnd;
                    let settings = self.state.settings_mgr.settings.clone();
                    let guard = self.state.clip_guard.clone();
                    let keep_open = self.state.is_pinned;
                    // Sample self-foreground BEFORE hiding so target restoration never mis-routes!
                    let was_self_fg = is_current_process_foreground();
                    if self.visible && !keep_open {
                        self.dismiss_window(false);
                    }
                    if paste_plain_text_direct_to_target_ex(
                        &live_txt,
                        target,
                        was_self_fg,
                        &settings,
                        &guard,
                    ) && self.visible
                        && keep_open
                    {
                        let msg = tr(self.state.lang(), "ToastPlainPasted").to_string();
                        self.state.set_toast(msg);
                        self.invalidate();
                    }
                } else {
                    // Fallback: genuinely most recently copied item from SQLite (never biased by pinned cards)
                    let latest = self
                        .state
                        .db
                        .get_most_recently_copied_item()
                        .ok()
                        .flatten()
                        .or_else(|| self.state.cards.first().cloned());
                    if let Some(it) = latest {
                        self.paste_item(&it, true);
                    }
                }
            }
            HotkeyAction::ToggleWindowMode => {
                let next = match self.window_mode() {
                    HostWindowMode::Sidebar => "Centered",
                    HostWindowMode::Centered => "Cursor",
                    HostWindowMode::Cursor => "Sidebar",
                };
                self.dispatch_action(UiAction::SetWindowMode(next), 0.0);
            }
            HotkeyAction::ToggleDnd => {
                let next = !self.state.settings_mgr.settings.is_manual_dnd_mode;
                self.state.settings_mgr.settings.is_manual_dnd_mode = next;
                let _ = self.state.settings_mgr.save();
                self.sync_double_tap_config();
                self.sync_mouse_wake_config();
                self.sync_tray_icon_visibility(false);
                play_pop_cue(&self.state.settings_mgr.settings);
                if self.is_effectively_visible() {
                    self.invalidate();
                }
            }
            HotkeyAction::TogglePause => {
                let cur = self.state.clip_guard.is_paused.load(Ordering::Relaxed);
                self.state.clip_guard.is_paused.store(!cur, Ordering::SeqCst);
                play_pop_cue(&self.state.settings_mgr.settings);
                self.update_tray_tooltip();
            }
            HotkeyAction::OpenScratchpad => {
                self.state.scratchpad_expanded = true;
                self.state.sidebar_view = SidebarView::Clipboard;
                self.state.overlay = ActiveOverlay::None;
                if !self.is_effectively_visible() {
                    self.show_window(false);
                }
                self.state.focused = FocusedField::Scratchpad;
                self.activate_for_input();
                self.invalidate();
            }
            HotkeyAction::OpenLanSync => {
                if !self.is_effectively_visible() {
                    self.show_window(false);
                }
                self.toggle_lan_server();
            }
            HotkeyAction::OpenSettings => self.show_window(true),
            HotkeyAction::PinLatestImage => {
                let latest_img = self
                    .state
                    .db
                    .get_recent_items("", "image", 1)
                    .ok()
                    .and_then(|mut v| v.pop());
                if let Some(img) = latest_img {
                    if self.pin_card_to_screen(&img) {
                        play_pop_cue(&self.state.settings_mgr.settings);
                        if self.visible {
                            self.invalidate();
                        }
                    }
                }
            }
            HotkeyAction::OcrLatestImage => {
                let latest_img = self
                    .state
                    .db
                    .get_recent_items("", "image", 1)
                    .ok()
                    .and_then(|mut v| v.pop());
                if let Some(img) = latest_img {
                    self.run_single_ocr(&img);
                }
            }
            HotkeyAction::SysSnip => {
                let _ = open_url_or_uri("ms-screenclip:");
            }
            HotkeyAction::SysToggleTheme => {
                self.dispatch_action(UiAction::SysToggleWinTheme, 0.0);
            }
            HotkeyAction::SysMicMute => {
                self.dispatch_action(UiAction::SysToggleMicMute, 0.0);
            }
            HotkeyAction::SysClearClipboard => {
                self.dispatch_action(UiAction::SysClearClipboard, 0.0);
            }
            _ => {}
        }
    }

    /// Resolves unified Snippets workbench navigation index across Section A (`snippets`) and
    /// Section B (`pinned_favorites`) according to `snippet_filter`.
    fn snippets_nav_target(&self, nav_idx: usize) -> Option<(i64, bool)> {
        let show_snips = !self.state.snippet_filter.eq_ignore_ascii_case("pinned");
        let show_pinned = self.state.snippet_filter.eq_ignore_ascii_case("all")
            || self.state.snippet_filter.eq_ignore_ascii_case("pinned");
        let sn_count = if show_snips {
            self.state.snippets.len()
        } else {
            0
        };
        if show_snips && nav_idx < sn_count {
            return self.state.snippets.get(nav_idx).map(|s| (s.id, false));
        }
        if show_pinned {
            let p_idx = nav_idx.saturating_sub(sn_count);
            return self
                .state
                .pinned_favorites
                .get(p_idx)
                .map(|c| (c.id, true));
        }
        None
    }

    fn paste_snippets_nav_idx(&mut self, nav_idx: usize, plain: bool) {
        if let Some((id, is_fav)) = self.snippets_nav_target(nav_idx) {
            if is_fav {
                if let Some(it) = self.find_pinned_fav_by_id(id) {
                    self.paste_item(&it, plain);
                }
            } else {
                self.paste_snippet_by_id_ex(id, plain);
            }
        }
    }

    fn move_snippets_nav_selection(&mut self, vk: u16) -> bool {
        let total = self.state.snippets_nav_total();
        if total == 0 {
            return false;
        }
        let cols = self.effective_card_grid_cols();
        let row_pitch = 100.0;
        if vk == VK_DOWN.0 {
            self.state.snippet_selected_idx =
                (self.state.snippet_selected_idx + cols).min(total - 1);
            let est_y = (self.state.snippet_selected_idx / cols) as f32 * row_pitch;
            if est_y > self.state.snippet_scroll_y + 360.0 {
                self.state.snippet_scroll_y =
                    (est_y - 300.0).clamp(0.0, self.state.snippet_max_scroll);
            }
            self.invalidate();
            true
        } else if vk == VK_UP.0 {
            self.state.snippet_selected_idx = self.state.snippet_selected_idx.saturating_sub(cols);
            let est_y = (self.state.snippet_selected_idx / cols) as f32 * row_pitch;
            if est_y < self.state.snippet_scroll_y {
                self.state.snippet_scroll_y = est_y.clamp(0.0, self.state.snippet_max_scroll);
            }
            self.invalidate();
            true
        } else if vk == VK_RIGHT.0 && cols > 1 {
            self.state.snippet_selected_idx = (self.state.snippet_selected_idx + 1).min(total - 1);
            self.invalidate();
            true
        } else if vk == VK_LEFT.0 && cols > 1 {
            self.state.snippet_selected_idx = self.state.snippet_selected_idx.saturating_sub(1);
            self.invalidate();
            true
        } else {
            false
        }
    }

    fn execute_in_app_hotkey(&mut self, action: HotkeyAction) -> bool {
        match action {
            HotkeyAction::InAppSearch => {
                let in_settings = (self.uses_compact_layout()
                    && self.state.sidebar_view == SidebarView::Settings)
                    || self.state.overlay == ActiveOverlay::CenteredSettings;
                let target_field = if in_settings {
                    FocusedField::SettingsSearch
                } else if self.state.sidebar_view == SidebarView::Snippets {
                    self.state.overlay = ActiveOverlay::None;
                    FocusedField::SnippetSearch
                } else {
                    if self.uses_compact_layout() {
                        self.state.sidebar_view = SidebarView::Clipboard;
                    }
                    if self.uses_minimal_layout() {
                        self.state.minimal_search_open = true;
                    }
                    self.state.overlay = ActiveOverlay::None;
                    FocusedField::Search
                };
                self.focus_field_smart(target_field);
                self.invalidate();
                true
            }
            HotkeyAction::InAppPaste => {
                if self.state.sidebar_view == SidebarView::Snippets {
                    self.paste_snippets_nav_idx(self.state.snippet_selected_idx, false);
                } else if !self.state.selected_card_ids.is_empty() {
                    self.dispatch_action(UiAction::MultiPasteMerged, 0.0);
                } else if let Some(it) = self.state.cards.get(self.state.selected_index).cloned() {
                    self.paste_item(&it, false);
                }
                true
            }
            HotkeyAction::InAppPastePlain => {
                if self.state.sidebar_view == SidebarView::Snippets {
                    self.paste_snippets_nav_idx(self.state.snippet_selected_idx, true);
                } else if let Some(it) = self.state.cards.get(self.state.selected_index).cloned() {
                    self.paste_item(&it, true);
                }
                true
            }
            HotkeyAction::InAppCopy => {
                if self.state.sidebar_view == SidebarView::Snippets {
                    if let Some((id, is_fav)) =
                        self.snippets_nav_target(self.state.snippet_selected_idx)
                    {
                        if is_fav {
                            if let Some(it) = self.find_pinned_fav_by_id(id) {
                                self.copy_item(&it, false);
                            }
                        } else {
                            self.copy_snippet_by_id(id);
                            self.invalidate();
                        }
                    }
                } else if !self.state.selected_card_ids.is_empty() {
                    self.dispatch_action(UiAction::MultiCopyMerged, 0.0);
                } else if let Some(it) = self.state.cards.get(self.state.selected_index).cloned() {
                    self.copy_item(&it, false);
                }
                true
            }
            HotkeyAction::InAppPin => {
                if self.state.sidebar_view == SidebarView::Snippets {
                    if let Some((id, is_fav)) =
                        self.snippets_nav_target(self.state.snippet_selected_idx)
                    {
                        if is_fav {
                            self.dispatch_action(UiAction::PinnedFavUnpin(id), 0.0);
                        } else {
                            self.dispatch_action(UiAction::SnippetTogglePin(id), 0.0);
                        }
                    }
                } else if let Some(id) = self.state.cards.get(self.state.selected_index).map(|c| c.id)
                {
                    self.dispatch_action(UiAction::CardTogglePin(id), 0.0);
                }
                true
            }
            HotkeyAction::InAppDelete => {
                if self.state.sidebar_view == SidebarView::Snippets {
                    if let Some((id, is_fav)) =
                        self.snippets_nav_target(self.state.snippet_selected_idx)
                    {
                        if is_fav {
                            self.dispatch_action(UiAction::CardDelete(id), 0.0);
                        } else {
                            self.dispatch_action(UiAction::SnippetDelete(id), 0.0);
                        }
                    }
                } else if !self.state.selected_card_ids.is_empty() {
                    self.dispatch_action(UiAction::MultiDeleteSelected, 0.0);
                } else if let Some(id) = self.state.cards.get(self.state.selected_index).map(|c| c.id)
                {
                    self.dispatch_action(UiAction::CardDelete(id), 0.0);
                }
                true
            }
            HotkeyAction::InAppSelectAll => {
                if !self.state.cards.is_empty() {
                    self.state.select_all_visible_cards();
                    self.invalidate();
                }
                true
            }
            HotkeyAction::InAppToggleMulti => {
                self.dispatch_action(UiAction::ToggleMultiSelectMode, 0.0);
                true
            }
            HotkeyAction::InAppEnqueue => {
                if let Some(it) = self.state.cards.get(self.state.selected_index).cloned() {
                    self.state.paste_queue.toggle_card_by_id(it);
                    self.sync_queue_runtime_state();
                    self.invalidate();
                }
                true
            }
            HotkeyAction::InAppToggleMask => {
                if self.state.sidebar_view == SidebarView::Snippets {
                    if let Some((id, is_fav)) =
                        self.snippets_nav_target(self.state.snippet_selected_idx)
                    {
                        if is_fav {
                            self.dispatch_action(UiAction::CardToggleMask(id), 0.0);
                        } else {
                            self.dispatch_action(UiAction::SnippetToggleMask(id), 0.0);
                        }
                    }
                } else if let Some(id) =
                    self.state.cards.get(self.state.selected_index).map(|c| c.id)
                {
                    self.dispatch_action(UiAction::CardToggleMask(id), 0.0);
                }
                true
            }
            HotkeyAction::InAppPinScreen => {
                if self.state.sidebar_view == SidebarView::Snippets {
                    if let Some((id, is_fav)) =
                        self.snippets_nav_target(self.state.snippet_selected_idx)
                    {
                        if is_fav {
                            self.dispatch_action(UiAction::CardPinScreen(id), 0.0);
                        } else {
                            self.dispatch_action(UiAction::SnippetPinScreen(id), 0.0);
                        }
                    }
                } else if let Some(id) = self.state.cards.get(self.state.selected_index).map(|c| c.id)
                {
                    self.dispatch_action(UiAction::CardPinScreen(id), 0.0);
                }
                true
            }
            HotkeyAction::InAppOcr => {
                if let Some(id) = self.state.cards.get(self.state.selected_index).map(|c| c.id) {
                    self.dispatch_action(UiAction::CardExtractOcr(id), 0.0);
                }
                true
            }
            HotkeyAction::InAppToggleScratchpad => {
                if self.state.sidebar_view == SidebarView::Snippets
                    && self.state.overlay == ActiveOverlay::None
                {
                    self.dispatch_action(UiAction::OpenNewSnippetOverlay, 0.0);
                } else {
                    self.dispatch_action(UiAction::ToggleScratchpad, 0.0);
                }
                true
            }
            HotkeyAction::InAppTogglePinWindow => {
                self.dispatch_action(UiAction::TogglePinWindow, 0.0);
                true
            }
            HotkeyAction::InAppQuickTheme => {
                self.dispatch_action(UiAction::QuickToggleTheme, 0.0);
                true
            }
            HotkeyAction::InAppSwitchTab => {
                let tabs = self.state.visible_main_tabs();
                if !tabs.is_empty() {
                    let cur_pos = tabs
                        .iter()
                        .position(|&v| v == self.state.sidebar_view)
                        .unwrap_or(0);
                    let next = tabs[(cur_pos + 1) % tabs.len()];
                    self.dispatch_action(UiAction::SwitchTab(next), 0.0);
                }
                true
            }
            HotkeyAction::InAppOpenSettings => {
                self.dispatch_action(UiAction::OpenSettings, 0.0);
                true
            }
            HotkeyAction::InAppEditCard => {
                if self.state.sidebar_view == SidebarView::Snippets {
                    if let Some((id, is_fav)) =
                        self.snippets_nav_target(self.state.snippet_selected_idx)
                    {
                        if is_fav {
                            if let Some(it) = self.find_pinned_fav_by_id(id) {
                                if !it.is_image() && !it.is_file() {
                                    self.open_card_editor(&it);
                                } else {
                                    self.open_card_rename_dialog(&it);
                                }
                                return true;
                            }
                        } else if let Some(snip) = self.find_snippet_by_id(id) {
                            self.open_snippet_editor(Some(&snip));
                            return true;
                        }
                    }
                    return false;
                }
                if let Some(it) = self.state.cards.get(self.state.selected_index).cloned() {
                    if !it.is_image() && !it.is_file() {
                        self.open_card_editor(&it);
                    } else {
                        self.open_card_rename_dialog(&it);
                    }
                    return true;
                }
                false
            }
            _ => false,
        }
    }

    fn update_tray_tooltip(&self) {
        let Some(ref t) = self.tray else { return };
        let lang = self.state.lang();
        let s = &self.state.settings_mgr.settings;
        let batch_cnt = if s.external_batch_auto_queue() {
            self.state.paste_queue.len()
        } else {
            self.state.external_batch_items.len()
        };
        let is_paused = self.state.clip_guard.is_paused.load(Ordering::Relaxed);
        let tip = format_tray_tooltip(
            lang,
            s,
            self.state.external_batch_active,
            batch_cnt,
            is_paused,
        );
        t.update_tooltip(&tip);
    }

    fn show_queue_hud(
        &mut self,
        tone: HudTone,
        badge: &str,
        title: &str,
        subtitle: &str,
        duration_ms: u32,
    ) {
        if !self.state.settings_mgr.settings.enable_queue_hud {
            return;
        }
        let Some(ref gfx) = self.gfx else {
            return;
        };
        let mon = get_target_monitor_bounds(&self.state.settings_mgr.settings.monitor_strategy);
        let dpi = ((mon.dpi_scale_x as f32).max(1.0)
            * self.state.settings_mgr.settings.effective_ui_zoom())
        .max(0.85);
        self.queue_hud
            .show(gfx, &self.state, tone, badge, title, subtitle, &mon, dpi);
        unsafe {
            let _ = SetTimer(self.hwnd, TIMER_HUD_HIDE, duration_ms, None);
        }
    }

    fn finalize_external_batch_into_queue_if_needed(&mut self) {
        if !self.state.external_batch_active {
            return;
        }
        let auto_queue = self.state.settings_mgr.settings.external_batch_auto_queue();
        if !auto_queue && !self.state.external_batch_items.is_empty() {
            let items = self.state.external_batch_items.clone();
            for it in items {
                self.state.paste_queue.push_back(it);
            }
        }
        self.state.external_batch_active = false;
        self.update_tray_tooltip();
    }

    fn sync_queue_runtime_state(&mut self) {
        let active = !self.state.paste_queue.is_empty() || self.state.external_batch_active;
        QUEUE_NEXT_ACTIVE.store(active, Ordering::SeqCst);
        let s = &mut self.state.settings_mgr.settings;
        if s.queue_persist_in_loop && s.queue_loop_mode {
            let ids = self.state.paste_queue.persisted_ids();
            if s.persisted_queue_ids != ids {
                s.persisted_queue_ids = ids;
                let _ = self.state.settings_mgr.save();
            }
        }
    }

    fn refresh_persistent_queue_hud(&mut self) {
        self.sync_queue_runtime_state();
        let s = &self.state.settings_mgr.settings;
        if !s.enable_queue_hud || !s.queue_hud_persistent {
            self.queue_hud.hide();
            return;
        }
        let Some(ref gfx) = self.gfx else {
            return;
        };
        let lang = self.state.lang().to_string();
        let mask_sens = s.auto_mask_sensitive_data;
        let mon = get_target_monitor_bounds(&s.monitor_strategy);
        let dpi = ((mon.dpi_scale_x as f32).max(1.0) * s.effective_ui_zoom()).max(0.85);
        if self.state.external_batch_active {
            let n = if s.external_batch_auto_queue() {
                self.state.paste_queue.len()
            } else {
                self.state.external_batch_items.len()
            };
            let badge = tr_fmt1(&lang, "QueueMiniHudCollect", n);
            let preview = self
                .state
                .external_batch_items
                .last()
                .map(|it| format_queue_preview(it, mask_sens, 26))
                .unwrap_or_else(|| "Ctrl+C".to_string());
            self.queue_hud
                .show_mini_persistent(gfx, &self.state, HudTone::Collect, &badge, &preview, &mon, dpi);
        } else if !self.state.paste_queue.is_empty() {
            let n = self.state.paste_queue.len();
            let badge = tr_fmt1(&lang, "QueueMiniHudCount", n);
            let preview = self
                .state
                .paste_queue
                .peek_next()
                .map(|it| tr_fmt1(&lang, "QueueNextPrefix", &format_queue_preview(it, mask_sens, 24)))
                .unwrap_or_default();
            self.queue_hud
                .show_mini_persistent(gfx, &self.state, HudTone::Paste, &badge, &preview, &mon, dpi);
        } else {
            self.queue_hud.hide();
        }
    }

    fn restore_persisted_loop_queue(&mut self) {
        let s = &self.state.settings_mgr.settings;
        if !s.queue_persist_in_loop || !s.queue_loop_mode || s.persisted_queue_ids.is_empty() {
            return;
        }
        let ids = s.persisted_queue_ids.clone();
        for id in ids {
            if let Some(it) = self.state.cards.iter().find(|c| c.id == id).cloned() {
                self.state.paste_queue.push_back(it);
            }
        }
        self.refresh_persistent_queue_hud();
    }

    fn dispatch_serial_queue_paste(&mut self, item: &ClipboardItem) {
        let target = self.state.target_hwnd;
        let live_uipi_target = unsafe {
            let fg = GetForegroundWindow();
            if !fg.0.is_null() {
                let mut fg_pid = 0u32;
                GetWindowThreadProcessId(fg, Some(&mut fg_pid));
                if fg_pid != 0 && fg_pid != GetCurrentProcessId() {
                    fg
                } else {
                    target
                }
            } else {
                target
            }
        };
        let settings = self.state.settings_mgr.settings.clone();
        let guard = self.state.clip_guard.clone();
        let keep_open = self.state.is_pinned;
        let file_mode = self.state.effective_file_mode(item.id);
        let plain = settings.queue_plain_text_only;
        let auto_adv = QueueAutoAdvance::from_setting(&settings.queue_single_auto_advance);

        if check_window_uipi_mismatch(live_uipi_target) == UipiMismatch::TargetHigher {
            if copy_item_to_clipboard_with_mode(item, &settings, &guard, None, plain, file_mode) {
                play_copy_cue(&settings);
                let msg = tr(self.state.lang(), "ToastPasteBlockedByUipi").to_string();
                self.state.set_toast(msg);
            }
            return;
        }
        let _ = paste_queue_item_serial(
            item.clone(),
            target,
            &settings,
            guard,
            plain,
            file_mode,
            auto_adv,
            || {
                if !keep_open {
                    self.dismiss_window(false);
                }
            },
        );
    }

    fn execute_step_back_queue(&mut self, from_global_hotkey: bool) {
        let lang = self.state.lang().to_string();
        if let Some(restored) = self.state.paste_queue.step_back() {
            let mask_sens = self.state.settings_mgr.settings.auto_mask_sensitive_data;
            let title = tr(&lang, "QueueStepBackHudTitle").to_string();
            let prev = format_queue_preview(&restored, mask_sens, 34);
            let sub = tr_fmt1(&lang, "QueueNextPrefix", &prev);
            self.show_queue_hud(HudTone::Paste, "↩ 回退", &title, &sub, 1600);
            self.sync_queue_runtime_state();
            if self.visible {
                self.state.set_toast(title);
                self.invalidate();
            }
        } else if from_global_hotkey {
            let msg = tr(&lang, "QueueEmptyToast").to_string();
            self.show_queue_hud(HudTone::Neutral, "队列", &msg, "", 1200);
        }
    }

    fn execute_jump_paste_queue_slot(&mut self, disp_idx: usize) {
        let lang = self.state.lang().to_string();
        if let Some(res) = self.state.paste_queue.take_display_slot(disp_idx) {
            let trim_nl = self.state.settings_mgr.settings.queue_trim_trailing_newline;
            let mask_sens = self.state.settings_mgr.settings.auto_mask_sensitive_data;
            let full_item = self.resolve_full_item(&res.item);
            let cleaned = prepare_queue_item_for_paste(full_item.as_ref(), trim_nl);
            mark_recent_synth_queue_paste();
            self.dispatch_serial_queue_paste(&cleaned);
            self.sync_queue_runtime_state();
            if res.remaining == 0 {
                let title = tr_fmt1(&lang, "QueueDoneHudTitle", res.session_total);
                let sub = tr(&lang, "QueueDoneHudSub").to_string();
                self.show_queue_hud(HudTone::Done, "完成", &title, &sub, 1800);
                self.state.queue_expanded = false;
            } else {
                let badge = format!("{}/{}", res.seq_num, res.session_total);
                let title = tr_fmt2(&lang, "QueuePastedHudTitle", res.seq_num, res.session_total);
                let sub = res
                    .next_item
                    .as_ref()
                    .map(|n| tr_fmt1(&lang, "QueueNextPrefix", &format_queue_preview(n, mask_sens, 34)))
                    .unwrap_or_default();
                self.show_queue_hud(HudTone::Paste, &badge, &title, &sub, 1600);
            }
            if self.visible {
                self.invalidate();
            }
        }
    }

    fn execute_paste_next_queue(&mut self, from_global_hotkey: bool) {
        self.finalize_external_batch_into_queue_if_needed();
        let lang = self.state.lang().to_string();
        if self.state.paste_queue.is_empty() {
            let msg = tr(&lang, "QueueEmptyToast").to_string();
            if from_global_hotkey {
                self.show_queue_hud(HudTone::Neutral, "队列", &msg, "", 1300);
            }
            self.state.set_toast(msg);
            if self.visible {
                self.invalidate();
            }
            return;
        }
        if !self.is_effectively_visible() {
            let fg = record_foreground_window();
            if !fg.0.is_null() && fg != self.hwnd {
                self.state.target_hwnd = fg;
            }
        }
        if let Some(res) = self.state.paste_queue.take_next() {
            let trim_nl = self.state.settings_mgr.settings.queue_trim_trailing_newline;
            let mask_sens = self.state.settings_mgr.settings.auto_mask_sensitive_data;
            let full_item = self.resolve_full_item(&res.item);
            let cleaned = prepare_queue_item_for_paste(full_item.as_ref(), trim_nl);
            mark_recent_synth_queue_paste();
            self.dispatch_serial_queue_paste(&cleaned);
            self.sync_queue_runtime_state();

            if res.remaining == 0 {
                let title = tr_fmt1(&lang, "QueueDoneHudTitle", res.session_total);
                let sub = tr(&lang, "QueueDoneHudSub").to_string();
                self.show_queue_hud(HudTone::Done, "完成", &title, &sub, 1800);
                self.state.queue_expanded = false;
            } else {
                let badge = if res.wrapped_loop {
                    format!("↻ {}/{}", res.seq_num, res.session_total)
                } else {
                    format!("{}/{}", res.seq_num, res.session_total)
                };
                let title = tr_fmt2(&lang, "QueuePastedHudTitle", res.seq_num, res.session_total);
                let sub = if let Some(ref nxt) = res.next_item {
                    let prev = format_queue_preview(nxt, mask_sens, 34);
                    if res.wrapped_loop {
                        tr_fmt1(&lang, "QueueLoopWrapHudSub", &prev)
                    } else {
                        tr_fmt1(&lang, "QueueNextPrefix", &prev)
                    }
                } else {
                    String::new()
                };
                self.show_queue_hud(HudTone::Paste, &badge, &title, &sub, 1700);
            }
            if self.visible {
                self.invalidate();
            }
        }
    }

    fn execute_paste_all_queue(&mut self, from_global_hotkey: bool) {
        self.finalize_external_batch_into_queue_if_needed();
        let lang = self.state.lang().to_string();
        if self.state.paste_queue.is_empty() {
            let msg = tr(&lang, "QueueEmptyToast").to_string();
            if from_global_hotkey {
                self.show_queue_hud(HudTone::Neutral, "队列", &msg, "", 1300);
            }
            self.state.set_toast(msg);
            if self.visible {
                self.invalidate();
            }
            return;
        }
        if !self.is_effectively_visible() {
            let fg = record_foreground_window();
            if !fg.0.is_null() && fg != self.hwnd {
                self.state.target_hwnd = fg;
            }
        }
        let items: Vec<ClipboardItem> = self
            .state
            .paste_queue
            .take_all_in_order()
            .into_iter()
            .map(|it| self.resolve_full_item(&it).into_owned())
            .collect();
        let total = items.len();
        if self.state.paste_queue.is_empty() {
            self.state.queue_expanded = false;
        }
        self.sync_queue_runtime_state();
        let target = self.state.target_hwnd;
        let settings = self.state.settings_mgr.settings.clone();
        let guard = self.state.clip_guard.clone();
        let keep_open = self.state.is_pinned;
        let sep = QueueBatchSeparator::from_setting(&settings.queue_batch_paste_separator);
        let hwnd_raw = self.hwnd.0 as isize;
        let done_slot = self.batch_done_result.clone();

        let title = tr_fmt1(&lang, "QueueBatchAllHudTitle", total);
        let sub = tr(&lang, "QueueBatchAllHudSub").to_string();
        self.show_queue_hud(HudTone::Paste, &format!("×{total}"), &title, &sub, 2500);

        paste_queue_all_sequentially(
            items,
            target,
            &settings,
            guard,
            sep,
            || {
                if !keep_open {
                    self.dismiss_window(false);
                }
            },
            move |pasted, abort, remaining| {
                *done_slot.lock().unwrap() = Some((pasted, abort, remaining));
                unsafe {
                    let _ = PostMessageW(
                        HWND(hwnd_raw as *mut _),
                        WM_APP_QUEUE_BATCH_DONE,
                        WPARAM(pasted),
                        LPARAM(0),
                    );
                }
            },
        );
        if self.visible {
            self.invalidate();
        }
    }

    fn toggle_external_batch(&mut self) {
        let lang = self.state.lang().to_string();
        let auto_queue = self.state.settings_mgr.settings.external_batch_auto_queue();
        let mask_sens = self.state.settings_mgr.settings.auto_mask_sensitive_data;
        if self.state.external_batch_active {
            self.state.external_batch_active = false;
            play_copy_cue(&self.state.settings_mgr.settings);
            self.state.set_toast(tr(&lang, "ExtBatchOffToast"));
            if auto_queue {
                let n = self.state.paste_queue.len();
                let title = tr_fmt1(&lang, "ExtBatchOffQueueHudTitle", n);
                let sub = if let Some(nxt) = self.state.paste_queue.peek_next() {
                    let prev = format_queue_preview(nxt, mask_sens, 32);
                    tr_fmt1(&lang, "ExtBatchOffQueueHudSub", &prev)
                } else {
                    String::new()
                };
                self.show_queue_hud(HudTone::Done, "就绪", &title, &sub, 2000);
            } else {
                let n = self.state.external_batch_items.len();
                let title = tr_fmt1(&lang, "ExtBatchOffMergeHudTitle", n);
                let sub = tr(&lang, "ExtBatchOffMergeHudSub").to_string();
                self.show_queue_hud(HudTone::Done, "就绪", &title, &sub, 1800);
            }
        } else {
            self.state.external_batch_items.clear();
            self.last_merge_collect_hash.clear();
            self.last_merge_collect_ms = 0;
            if auto_queue {
                self.state.paste_queue.clear();
                self.state.queue_expanded = false;
            }
            self.state.external_batch_active = true;
            play_pop_cue(&self.state.settings_mgr.settings);
            self.state.set_toast(tr(&lang, "ExtBatchOnToast"));
            if auto_queue {
                let title = tr(&lang, "ExtBatchOnQueueHudTitle").to_string();
                let sub = tr(&lang, "ExtBatchOnQueueHudSub").to_string();
                self.show_queue_hud(HudTone::Collect, "连抄", &title, &sub, 2200);
            } else {
                let title = tr(&lang, "ExtBatchOnMergeHudTitle").to_string();
                let sub = tr(&lang, "ExtBatchOnMergeHudSub").to_string();
                self.show_queue_hud(HudTone::Collect, "合并", &title, &sub, 2200);
            }
        }
        self.sync_queue_runtime_state();
        self.update_tray_tooltip();
        if self.visible {
            self.invalidate();
        }
    }

    fn collect_external_batch_item(&mut self, item: ClipboardItem) {
        if !self.state.external_batch_active {
            return;
        }
        let now_ms = self.boot_at.elapsed().as_millis() as u64;
        let auto_queue = self.state.settings_mgr.settings.external_batch_auto_queue();
        let mask_sens = self.state.settings_mgr.settings.auto_mask_sensitive_data;
        let lang = self.state.lang().to_string();

        if auto_queue {
            if !self.state.paste_queue.push_sequential(item.clone(), now_ms) {
                return;
            }
            self.state.external_batch_items.push(item.clone());
            let n = self.state.paste_queue.len();
            play_copy_cue(&self.state.settings_mgr.settings);
            let title = tr_fmt1(&lang, "ExtBatchCollectedHudTitle", n);
            let sub = format_queue_preview(&item, mask_sens, 36);
            self.show_queue_hud(HudTone::Collect, &format!("#{n}"), &title, &sub, 1500);
            self.sync_queue_runtime_state();
            self.update_tray_tooltip();
            if self.visible {
                self.state.set_toast(title);
                self.invalidate();
            }
            return;
        }

        // Merge mode: preserve intentional A -> B -> A while debouncing <600ms identical Ctrl+C
        if !item.sha256.is_empty()
            && self.last_merge_collect_hash == item.sha256
            && now_ms.saturating_sub(self.last_merge_collect_ms) < 600
        {
            return;
        }
        self.last_merge_collect_hash = item.sha256.clone();
        self.last_merge_collect_ms = now_ms;
        self.state.external_batch_items.push(item.clone());
        let n = self.state.external_batch_items.len();
        if n >= 2 {
            let (ok, _) = copy_multiple_items_to_clipboard(
                &self.state.external_batch_items,
                &self.state.settings_mgr.settings,
                &self.state.clip_guard,
            );
            if ok {
                play_copy_cue(&self.state.settings_mgr.settings);
            }
        } else {
            play_copy_cue(&self.state.settings_mgr.settings);
        }
        let title = tr_fmt1(&lang, "ExtBatchCollectedHudTitle", n);
        let sub = format_queue_preview(&item, mask_sens, 36);
        self.show_queue_hud(HudTone::Collect, &format!("#{n}"), &title, &sub, 1500);
        self.update_tray_tooltip();
        if self.visible {
            self.state.set_toast(tr_fmt1(&lang, "ExtBatchMergedToast", n));
            self.invalidate();
        }
    }

    fn resolve_dock_left_for_cursor(&mut self, mon: &MonitorBounds) -> bool {
        let edge = &self.state.settings_mgr.settings.dock_edge;
        if edge.eq_ignore_ascii_case("Left") {
            self.active_dock_left = true;
        } else if edge.eq_ignore_ascii_case("Auto") {
            if let Some(pt) = get_cursor_pos() {
                let mid_x = (mon.monitor_rect.left + mon.monitor_rect.right) / 2;
                self.active_dock_left = pt.x < mid_x;
            }
        } else {
            self.active_dock_left = false;
        }
        self.active_dock_left
    }

    fn compute_target_geometry(&mut self) -> (MonitorBounds, i32, i32, i32, i32, i32) {
        let s = self.state.settings_mgr.settings.clone();
        match self.window_mode() {
            HostWindowMode::Sidebar => {
                let mon = get_target_monitor_bounds(&s.monitor_strategy);
                self.monitor_dpi_scale = mon.dpi_scale_x.max(1.0) as f32;
                self.sync_effective_dpi_scale();
                let mon_dpi = self.monitor_dpi_scale.max(1.0);
                let wr = mon.work_rect;
                if s.is_sidebar_top_dock() {
                    let work_h = (wr.bottom - wr.top).max(260);
                    let (target_x, w) = compute_sidebar_horizontal_span_dpi(
                        wr,
                        s.sidebar_height_percent,
                        &s.sidebar_vertical_align,
                        mon_dpi,
                    );
                    let top_h_dip = s.sidebar_top_height_dip.clamp(220, 640) as f32;
                    let max_top_px = ((work_h as f32) * 0.70).round().max(220.0) as i32;
                    let min_top_px = ((220.0 * mon_dpi).round() as i32).min(max_top_px);
                    let h = ((top_h_dip * mon_dpi).round() as i32).clamp(min_top_px, max_top_px);
                    self.active_dock_left = false;
                    return (mon, target_x, target_x, wr.top, w, h);
                }
                let work_w = (wr.right - wr.left).max(320);
                let sb_min_w = if s.minimal_ui_mode { 300 } else { 320 };
                let sb_w_dip = s.sidebar_width_dip.clamp(sb_min_w, 560) as f32;
                let max_sb_px = ((work_w as f32) * 0.62).round().max(320.0) as i32;
                let w = ((sb_w_dip * mon_dpi).round() as i32).min(max_sb_px);
                let (y, h) = compute_sidebar_vertical_span_dpi(
                    wr,
                    s.sidebar_height_percent,
                    &s.sidebar_vertical_align,
                    mon_dpi,
                );

                if s.dock_edge.eq_ignore_ascii_case("Left") {
                    self.active_dock_left = true;
                } else if !s.dock_edge.eq_ignore_ascii_case("Auto") {
                    self.active_dock_left = false;
                }
                let is_left = self.active_dock_left;
                let target_x = if is_left { wr.left } else { wr.right - w };
                let off_x = if is_left { wr.left - w } else { wr.right };
                (mon, off_x, target_x, y, w, h)
            }
            HostWindowMode::Centered => {
                let mon = get_target_monitor_bounds(&s.monitor_strategy);
                self.monitor_dpi_scale = mon.dpi_scale_x.max(1.0) as f32;
                self.sync_effective_dpi_scale();
                let mon_dpi = self.monitor_dpi_scale.max(1.0);
                let wr = mon.work_rect;
                let work_w = (wr.right - wr.left).max(420);
                let work_h = (wr.bottom - wr.top).max(380);
                let (dip_w, dip_h) = if s.minimal_ui_mode {
                    (
                        s.cursor_compact_width_dip.clamp(300, 560) as f32,
                        s.cursor_compact_height_dip.clamp(360, 980) as f32,
                    )
                } else {
                    (
                        s.centered_width_dip.clamp(420, 1400) as f32,
                        s.centered_height_dip.clamp(380, 1050) as f32,
                    )
                };
                let w = ((dip_w * mon_dpi).round() as i32).min((work_w - 16).max(300));
                let h = ((dip_h * mon_dpi).round() as i32).min((work_h - 16).max(300));
                let x = wr.left + (work_w - w) / 2;
                let y = wr.top + (work_h - h) / 2;
                (mon, x, x, y, w, h)
            }
            HostWindowMode::Cursor => {
                let (dip_w, dip_h) = if s.cursor_uses_wide() && !s.minimal_ui_mode {
                    (
                        s.cursor_wide_width_dip.clamp(420, 1400) as f32,
                        s.cursor_wide_height_dip.clamp(360, 1050) as f32,
                    )
                } else {
                    let min_w = if s.minimal_ui_mode { 300 } else { 320 };
                    (
                        s.cursor_compact_width_dip.clamp(min_w, 560) as f32,
                        s.cursor_compact_height_dip.clamp(360, 980) as f32,
                    )
                };
                let anchor_mode = CursorAnchorMode::from_setting(&s.cursor_anchor);
                let (mon, x, y, w, h) = if anchor_mode == CursorAnchorMode::CustomPosition {
                    if let Some((cx, cy)) = s.cursor_custom_pos() {
                        compute_cursor_custom_popup_rect(POINT { x: cx, y: cy }, dip_w, dip_h)
                    } else {
                        let (anchor, caret_h) = resolve_cursor_wakeup_anchor_ex(s.prefer_text_caret);
                        compute_cursor_popup_rect_for_anchor(
                            anchor,
                            caret_h,
                            dip_w,
                            dip_h,
                            CursorAnchorMode::NearCursor,
                        )
                    }
                } else {
                    let (anchor, caret_h) = resolve_cursor_wakeup_anchor_ex(s.prefer_text_caret);
                    compute_cursor_popup_rect_for_anchor(
                        anchor,
                        caret_h,
                        dip_w,
                        dip_h,
                        anchor_mode,
                    )
                };
                self.monitor_dpi_scale = mon.dpi_scale_x.max(1.0) as f32;
                self.sync_effective_dpi_scale();
                (mon, x, x, y, w, h)
            }
        }
    }

    /// Repositions and resizes the currently visible window cleanly on its ACTUAL monitor,
    /// preserving `CustomPosition` in Cursor mode, matching per-monitor DPI, and keeping
    /// Centered mode cleanly above the active foreground window.
    fn reposition_visible_window_live(&mut self) {
        if !self.is_effectively_visible() {
            return;
        }
        self.cancel_hover_preview();
        self.snap_open_anim_if_active();
        let s = self.state.settings_mgr.settings.clone();
        match self.window_mode() {
            HostWindowMode::Sidebar => {
                let mon = get_monitor_bounds_for_window(self.hwnd);
                self.monitor_dpi_scale = mon.dpi_scale_x.max(1.0) as f32;
                self.sync_effective_dpi_scale();
                if let Some(ref rt) = self.rt {
                    let d = 96.0 * self.dpi_scale;
                    unsafe {
                        rt.SetDpi(d, d);
                    }
                }
                let mon_dpi = self.monitor_dpi_scale.max(1.0);
                let wr = mon.work_rect;
                let (tx, y, w, h) = if s.is_sidebar_top_dock() {
                    let work_h = (wr.bottom - wr.top).max(260);
                    let (target_x, w_px) = compute_sidebar_horizontal_span_dpi(
                        wr,
                        s.sidebar_height_percent,
                        &s.sidebar_vertical_align,
                        mon_dpi,
                    );
                    let top_h_dip = s.sidebar_top_height_dip.clamp(220, 640) as f32;
                    let max_top_px = ((work_h as f32) * 0.70).round().max(220.0) as i32;
                    let min_top_px = ((220.0 * mon_dpi).round() as i32).min(max_top_px);
                    let h_px = ((top_h_dip * mon_dpi).round() as i32).clamp(min_top_px, max_top_px);
                    self.active_dock_left = false;
                    (target_x, wr.top, w_px, h_px)
                } else {
                    let work_w = (wr.right - wr.left).max(320);
                    let sb_min_w = if s.minimal_ui_mode { 300 } else { 320 };
                    let sb_w_dip = s.sidebar_width_dip.clamp(sb_min_w, 560) as f32;
                    let max_sb_px = ((work_w as f32) * 0.62).round().max(300.0) as i32;
                    let w_px = ((sb_w_dip * mon_dpi).round() as i32).min(max_sb_px);
                    let (y_px, h_px) = compute_sidebar_vertical_span_dpi(
                        wr,
                        s.sidebar_height_percent,
                        &s.sidebar_vertical_align,
                        mon_dpi,
                    );
                    if s.dock_edge.eq_ignore_ascii_case("Left") {
                        self.active_dock_left = true;
                    } else if !s.dock_edge.eq_ignore_ascii_case("Auto") {
                        self.active_dock_left = false;
                    }
                    let tx_px = if self.active_dock_left {
                        wr.left
                    } else {
                        wr.right - w_px
                    };
                    (tx_px, y_px, w_px, h_px)
                };
                unsafe {
                    let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, tx, y, w, h, SWP_NOACTIVATE);
                }
                self.paint_with_opts(
                    Some(POINT { x: tx, y }),
                    Some((w.max(1) as u32, h.max(1) as u32)),
                    255,
                    false,
                );
                unsafe {
                    let _ = ValidateRect(self.hwnd, None);
                }
            }
            HostWindowMode::Centered => {
                let mon = get_monitor_bounds_for_window(self.hwnd);
                self.monitor_dpi_scale = mon.dpi_scale_x.max(1.0) as f32;
                self.sync_effective_dpi_scale();
                if let Some(ref rt) = self.rt {
                    let d = 96.0 * self.dpi_scale;
                    unsafe {
                        rt.SetDpi(d, d);
                    }
                }
                let mon_dpi = self.monitor_dpi_scale.max(1.0);
                let wr = mon.work_rect;
                let work_w = (wr.right - wr.left).max(320);
                let work_h = (wr.bottom - wr.top).max(300);
                let (dip_w, dip_h) = if s.minimal_ui_mode {
                    (
                        s.cursor_compact_width_dip.clamp(300, 560) as f32,
                        s.cursor_compact_height_dip.clamp(360, 980) as f32,
                    )
                } else {
                    (
                        s.centered_width_dip.clamp(420, 1400) as f32,
                        s.centered_height_dip.clamp(380, 1050) as f32,
                    )
                };
                let w = ((dip_w * mon_dpi).round() as i32).min((work_w - 16).max(260));
                let h = ((dip_h * mon_dpi).round() as i32).min((work_h - 16).max(260));
                let x = wr.left + (work_w - w) / 2;
                let y = wr.top + (work_h - h) / 2;
                self.paint_with_opts(
                    Some(POINT { x, y }),
                    Some((w.max(1) as u32, h.max(1) as u32)),
                    255,
                    false,
                );
                self.raise_centered_above_foreground(x, y, w, h);
                unsafe {
                    let _ = ValidateRect(self.hwnd, None);
                }
            }
            HostWindowMode::Cursor => {
                let (dip_w, dip_h) = if s.cursor_uses_wide() && !s.minimal_ui_mode {
                    (
                        s.cursor_wide_width_dip.clamp(420, 1400) as f32,
                        s.cursor_wide_height_dip.clamp(360, 1050) as f32,
                    )
                } else {
                    let min_w = if s.minimal_ui_mode { 300 } else { 320 };
                    (
                        s.cursor_compact_width_dip.clamp(min_w, 560) as f32,
                        s.cursor_compact_height_dip.clamp(360, 980) as f32,
                    )
                };
                let anchor_mode = CursorAnchorMode::from_setting(&s.cursor_anchor);
                let (mon, fx, fy, fw, fh) = if anchor_mode == CursorAnchorMode::CustomPosition {
                    if let Some((cx, cy)) = s.cursor_custom_pos() {
                        compute_cursor_custom_popup_rect(POINT { x: cx, y: cy }, dip_w, dip_h)
                    } else {
                        let center = get_window_rect(self.hwnd)
                            .map(|r| POINT {
                                x: (r.left + r.right) / 2,
                                y: (r.top + r.bottom) / 2,
                            })
                            .or_else(get_cursor_pos)
                            .unwrap_or(POINT { x: 400, y: 300 });
                        compute_cursor_popup_rect(center, dip_w, dip_h, true)
                    }
                } else {
                    let center = get_window_rect(self.hwnd)
                        .map(|r| POINT {
                            x: (r.left + r.right) / 2,
                            y: (r.top + r.bottom) / 2,
                        })
                        .or_else(get_cursor_pos)
                        .unwrap_or(POINT { x: 400, y: 300 });
                    compute_cursor_popup_rect(center, dip_w, dip_h, true)
                };
                self.monitor_dpi_scale = mon.dpi_scale_x.max(1.0) as f32;
                self.sync_effective_dpi_scale();
                if let Some(ref rt) = self.rt {
                    let d = 96.0 * self.dpi_scale;
                    unsafe {
                        rt.SetDpi(d, d);
                    }
                }
                unsafe {
                    let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, fx, fy, fw, fh, SWP_NOACTIVATE);
                }
                self.paint_with_opts(
                    Some(POINT { x: fx, y: fy }),
                    Some((fw.max(1) as u32, fh.max(1) as u32)),
                    255,
                    false,
                );
                unsafe {
                    let _ = ValidateRect(self.hwnd, None);
                }
            }
        }
        // Any live window morph/shrink (e.g. Normal Wide -> Minimal, Wide -> Compact, Reset Sizes)
        // can move the window edge inward past the user's still-held click cursor:
        // latch the held mouse button & refresh grace timers so `poll_click_outside` / `poll_edge_wake`
        // NEVER misclassify the toggle click itself as an outside click and hide the window!
        self.prev_mouse_down = unsafe { is_any_mouse_button_down() };
        self.shown_at = Instant::now();
        self.outside_hover_ticks = 0;
        self.mouse_entered_after_show = false;
    }

    fn apply_sidebar_geometry_live(&mut self) {
        if self.is_sidebar_mode() && self.visible {
            self.reposition_visible_window_live();
        }
    }

    /// Smoothly morphs the live Cursor popover between Compact <-> Wide around its current center.
    fn apply_cursor_panel_style_live(&mut self, style: &str) {
        let was_wide = self.uses_wide_layout();
        let want_wide = style.eq_ignore_ascii_case("Wide");
        if want_wide && self.state.settings_mgr.settings.minimal_ui_mode {
            self.state.settings_mgr.settings.minimal_ui_mode = false;
        }
        self.state.settings_mgr.settings.cursor_panel_style = if want_wide {
            "Wide".to_string()
        } else {
            "Compact".to_string()
        };
        let _ = self.state.settings_mgr.save();

        // Preserve active Settings / Hotkeys / Snippets / Actions view across Compact <-> Wide switch!
        if want_wide && !was_wide {
            match self.state.sidebar_view {
                SidebarView::Settings => {
                    self.state.sidebar_view = SidebarView::Clipboard;
                    self.state.overlay = ActiveOverlay::CenteredSettings;
                }
                SidebarView::Hotkeys => {
                    self.state.sidebar_view = SidebarView::Clipboard;
                    self.state.overlay = ActiveOverlay::CenteredHotkeys;
                }
                SidebarView::Snippets => {}
                SidebarView::Actions
                    if self.state.settings_mgr.settings.enable_legacy_system_actions => {}
                _ => {
                    self.state.sidebar_view = SidebarView::Clipboard;
                }
            }
        } else if !want_wide && was_wide {
            match self.state.overlay {
                ActiveOverlay::CenteredSettings => {
                    self.state.overlay = ActiveOverlay::None;
                    self.state.sidebar_view = SidebarView::Settings;
                }
                ActiveOverlay::CenteredHotkeys => {
                    self.state.overlay = ActiveOverlay::None;
                    self.state.sidebar_view = SidebarView::Hotkeys;
                }
                _ => {}
            }
        }
        self.sync_hw_timer();

        if self.is_cursor_mode() && self.visible {
            self.state.pills_scroll_x = 0.0;
            self.state.tags_scroll_x = 0.0;
            self.hover_pt = None;
            self.reposition_visible_window_live();
        }
    }

    /// Toggles Minimal Stream Mode live across Sidebar / Centered / Cursor while preserving the
    /// user's active Settings/Hotkeys view and restoring original wide window dimensions on exit.
    fn toggle_minimal_ui_mode_live(&mut self) {
        let was_wide = self.uses_wide_layout();
        let next_minimal = !self.state.settings_mgr.settings.minimal_ui_mode;
        self.state.settings_mgr.settings.minimal_ui_mode = next_minimal;
        let _ = self.state.settings_mgr.save();

        let now_wide = self.uses_wide_layout();
        if next_minimal {
            self.state.minimal_search_open = !self.state.search_input.text.is_empty();
            if self.state.sidebar_view == SidebarView::Actions {
                self.state.sidebar_view = SidebarView::Clipboard;
            }
            if was_wide {
                match self.state.overlay {
                    ActiveOverlay::CenteredSettings => {
                        self.state.overlay = ActiveOverlay::None;
                        self.state.sidebar_view = SidebarView::Settings;
                    }
                    ActiveOverlay::CenteredHotkeys => {
                        self.state.overlay = ActiveOverlay::None;
                        self.state.sidebar_view = SidebarView::Hotkeys;
                    }
                    _ => {}
                }
            }
        } else {
            // Returning to Standard view: if Minimal was filtering a hidden category (e.g. `color`
            // or a minimal-only rail filter), reset to "all" so the user never lands in an invisible filter!
            if !self.state.active_category.starts_with("tag:")
                && !self
                    .state
                    .settings_mgr
                    .settings
                    .is_category_visible(&self.state.active_category)
            {
                self.state.active_category = "all".to_string();
                self.state.list_scroll_y = 0.0;
                self.state.refresh_cards();
            }
            if now_wide && self.state.overlay == ActiveOverlay::None {
                match self.state.sidebar_view {
                    SidebarView::Settings => {
                        self.state.sidebar_view = SidebarView::Clipboard;
                        self.state.overlay = ActiveOverlay::CenteredSettings;
                    }
                    SidebarView::Hotkeys => {
                        self.state.sidebar_view = SidebarView::Clipboard;
                        self.state.overlay = ActiveOverlay::CenteredHotkeys;
                    }
                    _ => {}
                }
            }
        }

        let lang = self.state.lang().to_string();
        self.state.set_toast(tr(
            &lang,
            if next_minimal {
                "ToastMinimalModeOn"
            } else {
                "ToastMinimalModeOff"
            },
        ));
        self.state.list_scroll_y = 0.0;
        self.state.snippet_scroll_y = 0.0;
        self.state.sidebar_layout_ver = 0;
        self.state.wide_layout_ver = 0;
        self.state.invalidate_minimal_layout();
        self.sync_hw_timer();

        if self.visible {
            self.hover_pt = None;
            self.reposition_visible_window_live();
        }
    }

    /// Applies changes to `font_size_percent` or `ui_scale_mode` live across Direct2D DPI
    /// and DirectWrite font metrics while keeping the outer physical window frame size stationary!
    fn apply_scale_change_live(&mut self) {
        self.sync_effective_dpi_scale();
        let font_pct = self.state.settings_mgr.settings.font_size_percent;
        let scale_mode = self.state.settings_mgr.settings.effective_scale_mode();
        if let Some(ref mut gfx) = self.gfx {
            gfx.apply_scale_mode(font_pct, scale_mode);
        }
        if let Some(ref rt) = self.rt {
            let d = 96.0 * self.dpi_scale;
            unsafe {
                rt.SetDpi(d, d);
            }
        }
        self.state.sidebar_layout_ver = 0;
        self.state.wide_layout_ver = 0;
        self.state.invalidate_minimal_layout();

        if !self.visible {
            return;
        }
        self.cancel_hover_preview();
        self.snap_open_anim_if_active();

        if self.uses_layered_surface() {
            self.paint();
            unsafe {
                let _ = ValidateRect(self.hwnd, None);
            }
        } else {
            self.invalidate();
        }
    }

    fn apply_reset_window_sizes_live(&mut self) {
        self.state.settings_mgr.settings.reset_window_sizes();
        let _ = self.state.settings_mgr.save();
        let lang = self.state.lang().to_string();
        self.state.set_toast(tr(&lang, "ToastWindowSizesReset"));

        if self.visible {
            self.reposition_visible_window_live();
        }
    }

    fn persist_current_window_size(&mut self, changed_w: bool, changed_h: bool) {
        let Some(wr) = get_window_rect(self.hwnd) else {
            return;
        };
        let px_w = (wr.right - wr.left).max(1);
        let px_h = (wr.bottom - wr.top).max(1);
        let mon_dpi = self.monitor_dpi_scale.max(1.0);
        let outer_dip_w = (px_w as f32 / mon_dpi).round() as i32;
        let outer_dip_h = (px_h as f32 / mon_dpi).round() as i32;
        let render_dip_w = px_w as f32 / self.dpi_scale.max(0.85);
        let mode = self.window_mode();
        let wide = self.uses_wide_layout();
        let minimal = self.uses_minimal_layout();
        let show_scale_pct = if self.state.settings_mgr.settings.resize_scales_ui {
            Some(self.state.settings_mgr.settings.font_size_percent.clamp(85, 140))
        } else {
            None
        };
        let s = &mut self.state.settings_mgr.settings;
        match mode {
            HostWindowMode::Sidebar => {
                if s.is_sidebar_top_dock() {
                    if changed_h {
                        s.sidebar_top_height_dip = outer_dip_h.clamp(220, 640);
                    }
                } else if changed_w {
                    s.sidebar_width_dip = outer_dip_w.clamp(if minimal { 300 } else { 320 }, 560);
                }
            }
            HostWindowMode::Centered => {
                if minimal {
                    if changed_w {
                        s.cursor_compact_width_dip = outer_dip_w.clamp(300, 560);
                    }
                    if changed_h {
                        s.cursor_compact_height_dip = outer_dip_h.clamp(360, 980);
                    }
                } else {
                    if changed_w {
                        s.centered_width_dip = outer_dip_w.clamp(420, 1400);
                    }
                    if changed_h {
                        s.centered_height_dip = outer_dip_h.clamp(380, 1050);
                    }
                }
            }
            HostWindowMode::Cursor => {
                if wide {
                    if changed_w {
                        s.cursor_wide_width_dip = outer_dip_w.clamp(420, 1400);
                    }
                    if changed_h {
                        s.cursor_wide_height_dip = outer_dip_h.clamp(360, 1050);
                    }
                } else {
                    if changed_w {
                        s.cursor_compact_width_dip =
                            outer_dip_w.clamp(if minimal { 300 } else { 320 }, 560);
                    }
                    if changed_h {
                        s.cursor_compact_height_dip = outer_dip_h.clamp(360, 980);
                    }
                }
            }
        }
        let _ = self.state.settings_mgr.save();
        let cols = self.compute_wide_cols_for_render_dip(render_dip_w);
        self.state
            .set_resize_badge_with_scale(outer_dip_w, outer_dip_h, cols, show_scale_pct);
        unsafe {
            let _ = SetTimer(self.hwnd, TIMER_RESIZE_BADGE, 960, None);
        }
    }

    /// Computes the clamped destination screen `RECT` for borderless edge/corner drag resizing.
    /// Works identically across Centered, Cursor (Compact & Wide), and Sidebar without `WS_THICKFRAME`.
    fn compute_resized_rect(&self, rz: ActiveResize, cur_pt: POINT) -> RECT {
        let dx = cur_pt.x - rz.start_cursor.x;
        let dy = cur_pt.y - rz.start_cursor.y;
        let (min_dip_w, max_dip_w, min_dip_h, max_dip_h) = self.resize_dip_limits();
        let mon = get_monitor_bounds_at_point(POINT {
            x: (rz.start_rect.left + rz.start_rect.right) / 2,
            y: (rz.start_rect.top + rz.start_rect.bottom) / 2,
        });
        let mon_w = (mon.work_rect.right - mon.work_rect.left).max(320);
        let mon_h = (mon.work_rect.bottom - mon.work_rect.top).max(300);
        let mon_dpi = (mon.dpi_scale_x as f32).max(1.0);
        let is_top_dock = self.is_sidebar_top_dock();
        let eff_max_mon_w = if self.is_sidebar_mode() && !is_top_dock {
            ((mon_w as f32) * 0.62).round().max(300.0) as i32
        } else {
            mon_w
        };
        let eff_max_mon_h = if is_top_dock {
            ((mon_h as f32) * 0.70).round().max(220.0) as i32
        } else {
            mon_h
        };

        let min_w = ((min_dip_w as f32 * mon_dpi).round() as i32).min(eff_max_mon_w);
        let max_w = ((max_dip_w as f32 * mon_dpi).round() as i32)
            .min(eff_max_mon_w)
            .max(min_w);
        let min_h = ((min_dip_h as f32 * mon_dpi).round() as i32).min(eff_max_mon_h);
        let max_h = ((max_dip_h as f32 * mon_dpi).round() as i32)
            .min(eff_max_mon_h)
            .max(min_h);

        let mut l = rz.start_rect.left;
        let mut t = rz.start_rect.top;
        let mut r = rz.start_rect.right;
        let mut b = rz.start_rect.bottom;

        if !is_top_dock {
            match rz.edge {
                HTLEFT | HTTOPLEFT | HTBOTTOMLEFT => {
                    l = (rz.start_rect.left + dx).clamp(r - max_w, r - min_w);
                }
                HTRIGHT | HTTOPRIGHT | HTBOTTOMRIGHT => {
                    r = (rz.start_rect.right + dx).clamp(l + min_w, l + max_w);
                }
                _ => {}
            }
        }

        if !self.is_sidebar_mode() || is_top_dock {
            match rz.edge {
                HTTOP | HTTOPLEFT | HTTOPRIGHT if !is_top_dock => {
                    t = (rz.start_rect.top + dy).clamp(b - max_h, b - min_h);
                }
                HTBOTTOM | HTBOTTOMLEFT | HTBOTTOMRIGHT => {
                    b = (rz.start_rect.bottom + dy).clamp(t + min_h, t + max_h);
                }
                _ => {}
            }
        }

        RECT {
            left: l,
            top: t,
            right: r,
            bottom: b,
        }
    }

    fn apply_resize_rect(&mut self, next: RECT, show_badge: bool, resize_ctx: Option<ActiveResize>) {
        let new_w = (next.right - next.left).max(1);
        let new_h = (next.bottom - next.top).max(1);
        let scale_pct = resize_ctx.and_then(|rz| self.sync_border_resize_ui_scale(rz, next));
        if show_badge {
            let mon_dpi = self.monitor_dpi_scale.max(1.0);
            let outer_dip_w = (new_w as f32 / mon_dpi).round() as i32;
            let outer_dip_h = (new_h as f32 / mon_dpi).round() as i32;
            let render_dip_w = new_w as f32 / self.dpi_scale.max(0.85);
            let cols = self.compute_wide_cols_for_render_dip(render_dip_w);
            self.state
                .set_resize_badge_with_scale(outer_dip_w, outer_dip_h, cols, scale_pct);
        }
        unsafe {
            if self.uses_layered_surface() {
                // Single atomic UpdateLayeredWindow updates BOTH window position & size
                // while reusing the 256px-bucketed DIBSection + cached BindDC + cached ID2D1Layer!
                self.paint_with_opts(
                    Some(POINT {
                        x: next.left,
                        y: next.top,
                    }),
                    Some((new_w as u32, new_h as u32)),
                    255,
                    true,
                );
                let _ = ValidateRect(self.hwnd, None);
            } else {
                let _ = SetWindowPos(
                    self.hwnd,
                    None,
                    next.left,
                    next.top,
                    new_w,
                    new_h,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                self.paint();
                let _ = ValidateRect(self.hwnd, None);
            }
        }
    }

    fn reclaim_resize_surface_memory(&mut self) {
        // Software DCRenderTarget does not retain GPU/DXGI staging pools, so shrinking the
        // bucketed DIB back to exact window dimensions + trimming cold pages reclaims memory
        // immediately while keeping ThumbCache warm!
        if self.uses_layered_surface() {
            if let Some(ref mut surf) = self.layered {
                let mut rc = RECT::default();
                if unsafe { GetClientRect(self.hwnd, &mut rc).is_ok() } {
                    let w = (rc.right - rc.left).max(1) as u32;
                    let h = (rc.bottom - rc.top).max(1) as u32;
                    let _ = surf.ensure_size(w, h);
                }
            }
        }
        trim_working_set();
        self.state.memory_text = get_formatted_memory_usage();
    }

    fn finish_active_resize(&mut self, commit: bool) {
        let Some(rz) = self.active_resize.take() else {
            return;
        };
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_RESIZE_FLUSH);
            let _ = KillTimer(self.hwnd, TIMER_DRAG_TRACK);
            let _ = ReleaseCapture();
            let _ = SetCursor(self.cursors.arrow);
        }
        if commit {
            let mut final_rect = rz.last_rect;
            if let Some(pending) = rz.pending_rect {
                if pending != rz.last_rect {
                    self.apply_resize_rect(pending, true, Some(rz));
                    final_rect = pending;
                }
            }
            if final_rect != rz.start_rect {
                let changed_w = (final_rect.right - final_rect.left)
                    != (rz.start_rect.right - rz.start_rect.left);
                let changed_h = (!self.is_sidebar_mode() || self.is_sidebar_top_dock())
                    && (final_rect.bottom - final_rect.top)
                        != (rz.start_rect.bottom - rz.start_rect.top);
                if changed_w || changed_h {
                    self.persist_current_window_size(changed_w, changed_h);
                }
                if rz.scale_ui {
                    self.sync_pin_window_theme();
                }
                self.reclaim_resize_surface_memory();
                if self.uses_layered_surface() {
                    self.paint();
                    unsafe {
                        let _ = ValidateRect(self.hwnd, None);
                    }
                } else {
                    self.invalidate();
                }
            }
        } else {
            self.state.resize_badge = None;
            if rz.scale_ui {
                let s = &mut self.state.settings_mgr.settings;
                s.font_size_percent = rz.start_font_pct;
                s.set_scale_mode(rz.start_scale_mode);
                self.sync_effective_dpi_scale();
                if let Some(ref mut gfx) = self.gfx {
                    gfx.apply_scale_mode(rz.start_font_pct, rz.start_scale_mode);
                }
                if let Some(ref rt) = self.rt {
                    let d = 96.0 * self.dpi_scale;
                    unsafe {
                        rt.SetDpi(d, d);
                    }
                }
                self.state.sidebar_layout_ver = 0;
                self.state.wide_layout_ver = 0;
                self.state.invalidate_minimal_layout();
            }
            if get_window_rect(self.hwnd) != Some(rz.start_rect) {
                self.apply_resize_rect(rz.start_rect, false, None);
            }
            self.reclaim_resize_surface_memory();
            if self.uses_layered_surface() {
                self.paint();
                unsafe {
                    let _ = ValidateRect(self.hwnd, None);
                }
                trim_working_set();
            } else {
                self.invalidate();
            }
        }
        self.restore_after_uipi_drag();
        self.in_modal_dialog = false;
        self.prev_mouse_down = unsafe { is_any_mouse_button_down() };
        if self.state.picking_cursor_custom_pos {
            if let Some(wr) = get_window_rect(self.hwnd) {
                self.state.picking_cursor_pos_live = (wr.left, wr.top);
            }
            self.invalidate();
        }
    }

    fn cursor_text_input_field(&self) -> Option<FocusedField> {
        let pt = get_cursor_pos()?;
        let wr = get_window_rect(self.hwnd)?;
        let dip_x = (pt.x - wr.left) as f32 / self.dpi_scale;
        let dip_y = (pt.y - wr.top) as f32 / self.dpi_scale;
        match self.state.hit_test(dip_x, dip_y) {
            Some((_, z)) => match z.action {
                UiAction::FocusField(f) if f != FocusedField::None => Some(f),
                _ => None,
            },
            None => None,
        }
    }

    fn is_cursor_on_hotkey_record_btn(&self) -> bool {
        let Some(pt) = get_cursor_pos() else {
            return false;
        };
        let Some(wr) = get_window_rect(self.hwnd) else {
            return false;
        };
        let dip_x = (pt.x - wr.left) as f32 / self.dpi_scale;
        let dip_y = (pt.y - wr.top) as f32 / self.dpi_scale;
        matches!(
            self.state.hit_test(dip_x, dip_y),
            Some((_, z)) if matches!(z.action, UiAction::StartRecordHotkey(_))
        )
    }

    fn is_cursor_on_window_drag_or_slider_area(&self) -> bool {
        let Some(pt) = get_cursor_pos() else {
            return false;
        };
        let Some(wr) = get_window_rect(self.hwnd) else {
            return false;
        };
        let dip_x = (pt.x - wr.left) as f32 / self.dpi_scale;
        let dip_y = (pt.y - wr.top) as f32 / self.dpi_scale;
        let no_overlay = self.state.overlay == ActiveOverlay::None;
        match self.state.hit_test(dip_x, dip_y) {
            None => !self.is_sidebar_mode() && no_overlay,
            Some((_, z)) => match z.action {
                UiAction::DragWindowHeader => !self.is_sidebar_mode() && no_overlay,
                UiAction::FocusField(FocusedField::None) => !self.is_sidebar_mode() && no_overlay,
                UiAction::SliderBrightness
                | UiAction::SliderVolume
                | UiAction::SliderOpacity
                | UiAction::SliderSidebarEdgeDelay
                | UiAction::SliderSidebarHeight
                | UiAction::SliderFontSize
                | UiAction::Scrollbar(_) => true,
                _ => false,
            },
        }
    }

    /// Temporarily takes foreground during a physical drag/resize ONLY when an elevated foreground
    /// window triggers Windows UIPI masking of `GetAsyncKeyState` / cross-window capture.
    fn activate_for_uipi_drag_if_needed(&mut self) {
        unsafe {
            if !is_foreground_uipi_blocking_input(self.hwnd) {
                return;
            }
            let fg = GetForegroundWindow();
            if !fg.0.is_null() && fg != self.hwnd && self.drag_restore_fg.is_none() {
                self.drag_restore_fg = Some(fg);
            }
            let cur_ex = get_window_long_ptr(self.hwnd, GWL_EXSTYLE);
            if (cur_ex & (WS_EX_NOACTIVATE.0 as isize)) != 0 {
                set_window_long_ptr(
                    self.hwnd,
                    GWL_EXSTYLE,
                    cur_ex & !(WS_EX_NOACTIVATE.0 as isize),
                );
            }
            if GetForegroundWindow() != self.hwnd {
                let _ = SetForegroundWindow(self.hwnd);
            }
        }
    }

    /// Restores `WS_EX_NOACTIVATE` after a UIPI-assisted drag/resize/slider finishes, and in
    /// topmost modes (Cursor Follow / Sidebar) yields foreground back to the elevated app cleanly
    /// without hiding CopyBox.
    fn restore_after_uipi_drag(&mut self) {
        self.ensure_noactivate_style();
        if let Some(prev_fg) = self.drag_restore_fg.take() {
            self.shown_at = Instant::now();
            if !self.is_centered_mode() && !prev_fg.0.is_null() && prev_fg != self.hwnd {
                unsafe {
                    if IsWindow(prev_fg).as_bool() && IsWindowVisible(prev_fg).as_bool() {
                        let _ = SetForegroundWindow(prev_fg);
                    }
                }
            }
        }
    }

    fn start_window_move(&mut self, immediate: bool, fallback_client_px: (i32, i32)) {
        if self.is_sidebar_mode() {
            return;
        }
        let Some(wr) = get_window_rect(self.hwnd) else {
            return;
        };
        let start_cursor = get_cursor_pos().unwrap_or(POINT {
            x: wr.left + fallback_client_px.0,
            y: wr.top + fallback_client_px.1,
        });
        let start_pos = POINT {
            x: wr.left,
            y: wr.top,
        };
        self.snap_open_anim_if_active();
        self.cancel_hover_preview();
        let uipi_blocking = unsafe { is_foreground_uipi_blocking_input(self.hwnd) };
        self.activate_for_uipi_drag_if_needed();
        let prim_down = unsafe { is_primary_mouse_down() };
        let uipi_no_async_key = if prim_down {
            false
        } else if uipi_blocking {
            true
        } else {
            return;
        };
        self.in_modal_dialog = true;
        self.active_window_move = Some(ActiveWindowMove {
            start_cursor,
            start_pos,
            last_pos: start_pos,
            moved: immediate,
            uipi_no_async_key,
        });
        unsafe {
            let _ = SetCapture(self.hwnd);
            // WS_EX_NOACTIVATE background windows lose SetCapture outside their rect,
            // so drive smooth 125Hz kernel GetCursorPos() tracking while drag is active!
            let _ = SetTimer(self.hwnd, TIMER_DRAG_TRACK, 8, None);
            if immediate {
                let _ = SetCursor(self.cursors.size_all);
            }
        }
    }

    fn apply_window_move_pos(&mut self, cur_pt: POINT) {
        let Some(mut mv) = self.active_window_move else {
            return;
        };
        let dx = cur_pt.x - mv.start_cursor.x;
        let dy = cur_pt.y - mv.start_cursor.y;
        if !mv.moved && (dx.abs() > 3 || dy.abs() > 3) {
            mv.moved = true;
            self.active_window_move = Some(mv);
        }
        if mv.moved {
            let new_x = mv.start_pos.x + dx;
            let new_y = mv.start_pos.y + dy;
            if new_x != mv.last_pos.x || new_y != mv.last_pos.y {
                mv.last_pos = POINT { x: new_x, y: new_y };
                self.active_window_move = Some(mv);
                unsafe {
                    let _ = SetCursor(self.cursors.size_all);
                    let _ = SetWindowPos(
                        self.hwnd,
                        None,
                        new_x,
                        new_y,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                if self.state.picking_cursor_custom_pos {
                    let prev = self.state.picking_cursor_pos_live;
                    if (new_x - prev.0).abs() >= 4 || (new_y - prev.1).abs() >= 4 {
                        self.state.picking_cursor_pos_live = (new_x, new_y);
                        if self.uses_layered_surface() {
                            self.paint();
                            unsafe {
                                let _ = ValidateRect(self.hwnd, None);
                            }
                        } else {
                            self.invalidate();
                        }
                    }
                }
            }
        }
    }

    fn finish_window_move(&mut self, commit: bool) {
        let Some(mv) = self.active_window_move.take() else {
            return;
        };
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_DRAG_TRACK);
            let _ = ReleaseCapture();
            let _ = SetCursor(self.cursors.arrow);
            if !commit && mv.moved {
                let _ = SetWindowPos(
                    self.hwnd,
                    None,
                    mv.start_pos.x,
                    mv.start_pos.y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
        self.restore_after_uipi_drag();
        self.in_modal_dialog = false;
        self.prev_mouse_down = unsafe { is_any_mouse_button_down() };
        if self.state.picking_cursor_custom_pos {
            if let Some(wr) = get_window_rect(self.hwnd) {
                self.state.picking_cursor_pos_live = (wr.left, wr.top);
            }
            self.invalidate();
        }
    }

    fn start_pick_cursor_custom_pos(&mut self, prev_anchor: Option<String>) {
        let from_settings = (self.uses_compact_layout()
            && self.state.sidebar_view == SidebarView::Settings)
            || self.state.overlay == ActiveOverlay::CenteredSettings;
        if !self.is_cursor_mode() {
            self.dispatch_action(UiAction::SetWindowMode("Cursor"), 0.0);
        }
        self.cancel_recording_hotkey();
        self.cancel_hover_preview();
        self.clear_noactivate_search_mode();
        self.state.focused = FocusedField::None;
        self.ensure_noactivate_style();
        if self.uses_compact_layout() {
            self.state.sidebar_view = SidebarView::Clipboard;
        }
        self.state.overlay = ActiveOverlay::None;

        let pos = get_window_rect(self.hwnd)
            .map(|r| (r.left, r.top))
            .or_else(|| self.state.settings_mgr.settings.cursor_custom_pos())
            .unwrap_or((120, 120));
        self.state.picking_cursor_custom_pos = true;
        self.state.picking_cursor_pos_live = pos;
        self.state.picking_cursor_return_settings = from_settings;
        self.state.picking_cursor_prev_anchor = prev_anchor.unwrap_or_default();
        self.install_noactivate_kb_hook();
        self.sync_noactivate_kb_flags();
        self.invalidate();
    }

    fn save_current_as_cursor_custom_pos(&mut self) {
        let Some(wr) = get_window_rect(self.hwnd) else {
            return;
        };
        let w = (wr.right - wr.left).max(1);
        let h = (wr.bottom - wr.top).max(1);
        let center = POINT {
            x: (wr.left + wr.right) / 2,
            y: (wr.top + wr.bottom) / 2,
        };
        let mon = get_monitor_bounds_at_point(center);
        let max_x = (mon.work_rect.right - w).max(mon.work_rect.left);
        let max_y = (mon.work_rect.bottom - h).max(mon.work_rect.top);
        let x = wr.left.clamp(mon.work_rect.left, max_x);
        let y = wr.top.clamp(mon.work_rect.top, max_y);
        let s = &mut self.state.settings_mgr.settings;
        s.cursor_anchor = "CustomPosition".to_string();
        s.cursor_custom_x = Some(x);
        s.cursor_custom_y = Some(y);
        let _ = self.state.settings_mgr.save();
        let lang = self.state.lang().to_string();
        self.state
            .set_toast(tr_fmt2(&lang, "ToastCursorCustomPosSaved", x, y));
    }

    fn confirm_pick_cursor_custom_pos(&mut self) {
        self.save_current_as_cursor_custom_pos();
        let return_settings = self.state.picking_cursor_return_settings;
        self.state.picking_cursor_custom_pos = false;
        self.state.picking_cursor_return_settings = false;
        self.state.picking_cursor_prev_anchor.clear();
        self.sync_noactivate_kb_flags();
        if return_settings {
            if self.uses_compact_layout() {
                self.state.sidebar_view = SidebarView::Settings;
            } else {
                self.state.overlay = ActiveOverlay::CenteredSettings;
            }
        }
        self.invalidate();
    }

    fn cancel_pick_cursor_custom_pos(&mut self) {
        if !self.state.picking_cursor_custom_pos {
            return;
        }
        let return_settings = self.state.picking_cursor_return_settings;
        let prev_anchor = std::mem::take(&mut self.state.picking_cursor_prev_anchor);
        self.state.picking_cursor_custom_pos = false;
        self.state.picking_cursor_return_settings = false;
        self.sync_noactivate_kb_flags();
        if self.state.settings_mgr.settings.cursor_custom_pos().is_none()
            && !prev_anchor.is_empty()
        {
            self.state.settings_mgr.settings.cursor_anchor = prev_anchor;
            let _ = self.state.settings_mgr.save();
        }
        if return_settings && self.visible {
            if self.uses_compact_layout() {
                self.state.sidebar_view = SidebarView::Settings;
            } else {
                self.state.overlay = ActiveOverlay::CenteredSettings;
            }
        }
        self.invalidate();
    }

    fn update_active_resize_at(&mut self, pt: POINT) {
        let Some(mut rz) = self.active_resize else {
            return;
        };
        unsafe {
            let _ = SetCursor(self.cursors.for_resize_ht(rz.edge));
        }
        let next = self.compute_resized_rect(rz, pt);
        if next != rz.last_rect {
            if rz.last_paint.elapsed().as_millis() >= 15 {
                rz.last_rect = next;
                rz.pending_rect = None;
                rz.last_paint = Instant::now();
                self.active_resize = Some(rz);
                unsafe {
                    let _ = KillTimer(self.hwnd, TIMER_RESIZE_FLUSH);
                }
                self.apply_resize_rect(next, true, Some(rz));
            } else {
                rz.pending_rect = Some(next);
                self.active_resize = Some(rz);
                unsafe {
                    let _ = SetTimer(self.hwnd, TIMER_RESIZE_FLUSH, 16, None);
                }
            }
        }
    }

    fn start_scrollbar_drag(&mut self, target: ScrollbarTarget, dip_y: f32) {
        let Some(sb) = self.state.scrollbar_by_target(target) else {
            return;
        };
        self.snap_open_anim_if_active();
        self.cancel_hover_preview();
        let uipi_blocking = unsafe { is_foreground_uipi_blocking_input(self.hwnd) };
        self.activate_for_uipi_drag_if_needed();
        let start_scroll_y = self.state.get_scroll_y(target);
        let (grab_offset_y, immediate_jump) = resolve_scrollbar_mousedown(&sb, dip_y);
        if let Some(jump_y) = immediate_jump {
            self.state.set_scroll_y(target, jump_y);
        }
        let prim_down = unsafe { is_primary_mouse_down() };
        let uipi_no_async_key = if prim_down {
            false
        } else if uipi_blocking {
            true
        } else {
            // Quick tap on scrollbar track: apply immediate jump without entering sticky drag!
            self.invalidate();
            return;
        };
        self.in_modal_dialog = true;
        self.active_scrollbar = Some(ActiveScrollbarDrag {
            target,
            track: sb.track,
            thumb_h: sb.thumb_rect.h,
            grab_offset_y,
            max_scroll: sb.max_scroll,
            start_scroll_y,
            uipi_no_async_key,
        });
        self.state.dragging_scrollbar = Some(target);
        unsafe {
            let _ = SetCapture(self.hwnd);
            let _ = SetTimer(self.hwnd, TIMER_DRAG_TRACK, 8, None);
            let _ = SetCursor(self.cursors.arrow);
        }
        if self.uses_layered_surface() {
            self.paint();
            unsafe {
                let _ = ValidateRect(self.hwnd, None);
            }
        } else {
            self.invalidate();
        }
    }

    fn update_scrollbar_drag_at(&mut self, screen_pt: POINT) {
        let Some(sb) = self.active_scrollbar else {
            return;
        };
        let Some(wr) = get_window_rect(self.hwnd) else {
            return;
        };
        let cursor_dip_y = (screen_pt.y - wr.top) as f32 / self.dpi_scale;
        let next_y = compute_scrollbar_scroll_y(
            sb.track.y,
            sb.track.h,
            sb.thumb_h,
            sb.max_scroll,
            cursor_dip_y,
            sb.grab_offset_y,
        );
        let prev_y = self.state.get_scroll_y(sb.target);
        if (next_y - prev_y).abs() >= 0.25 {
            self.state.set_scroll_y(sb.target, next_y);
            if self.uses_layered_surface() {
                self.paint();
                unsafe {
                    let _ = ValidateRect(self.hwnd, None);
                }
            } else {
                self.invalidate();
            }
        }
    }

    fn finish_scrollbar_drag(&mut self, commit: bool) {
        let Some(sb) = self.active_scrollbar.take() else {
            return;
        };
        self.state.dragging_scrollbar = None;
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_DRAG_TRACK);
            let _ = ReleaseCapture();
        }
        if !commit {
            self.state.set_scroll_y(sb.target, sb.start_scroll_y);
        }
        self.restore_after_uipi_drag();
        self.in_modal_dialog = false;
        self.prev_mouse_down = unsafe { is_any_mouse_button_down() };
        if self.visible {
            if self.uses_layered_surface() {
                self.paint();
                unsafe {
                    let _ = ValidateRect(self.hwnd, None);
                }
            } else {
                self.invalidate();
            }
        }
    }

    fn tick_drag_track(&mut self) {
        unsafe {
            if let Some(sb) = self.active_scrollbar {
                let esc = (GetAsyncKeyState(VK_ESCAPE.0 as i32) as u16 & 0x8000) != 0;
                match eval_drag_track_tick(
                    sb.uipi_no_async_key,
                    is_primary_mouse_down(),
                    esc,
                    is_secondary_mouse_down(),
                ) {
                    DragTickAction::Commit => {
                        self.finish_scrollbar_drag(true);
                        return;
                    }
                    DragTickAction::Cancel => {
                        self.finish_scrollbar_drag(false);
                        return;
                    }
                    DragTickAction::Continue => {}
                }
                if let Some(pt) = get_cursor_pos() {
                    self.update_scrollbar_drag_at(pt);
                }
                return;
            }

            if let Some(mv) = self.active_window_move {
                let esc = (GetAsyncKeyState(VK_ESCAPE.0 as i32) as u16 & 0x8000) != 0;
                match eval_drag_track_tick(
                    mv.uipi_no_async_key,
                    is_primary_mouse_down(),
                    esc,
                    is_secondary_mouse_down(),
                ) {
                    DragTickAction::Commit => {
                        self.finish_window_move(true);
                        return;
                    }
                    DragTickAction::Cancel => {
                        self.finish_window_move(false);
                        return;
                    }
                    DragTickAction::Continue => {}
                }
                if let Some(pt) = get_cursor_pos() {
                    self.apply_window_move_pos(pt);
                }
                return;
            }

            if let Some(rz) = self.active_resize {
                let esc = (GetAsyncKeyState(VK_ESCAPE.0 as i32) as u16 & 0x8000) != 0;
                match eval_drag_track_tick(
                    rz.uipi_no_async_key,
                    is_primary_mouse_down(),
                    esc,
                    is_secondary_mouse_down(),
                ) {
                    DragTickAction::Commit => {
                        self.finish_active_resize(true);
                        return;
                    }
                    DragTickAction::Cancel => {
                        self.finish_active_resize(false);
                        return;
                    }
                    DragTickAction::Continue => {}
                }
                if let Some(pt) = get_cursor_pos() {
                    self.update_active_resize_at(pt);
                }
                return;
            }

            if let Some(sl) = self.state.dragging_slider.clone() {
                let esc = (GetAsyncKeyState(VK_ESCAPE.0 as i32) as u16 & 0x8000) != 0;
                match eval_drag_track_tick(
                    self.slider_drag_uipi,
                    is_primary_mouse_down(),
                    esc,
                    is_secondary_mouse_down(),
                ) {
                    DragTickAction::Commit => {
                        self.finish_slider_drag(true);
                        return;
                    }
                    DragTickAction::Cancel => {
                        self.finish_slider_drag(false);
                        return;
                    }
                    DragTickAction::Continue => {}
                }
                if let (Some(pt), Some(wr)) = (get_cursor_pos(), get_window_rect(self.hwnd)) {
                    let dip_x = (pt.x - wr.left) as f32 / self.dpi_scale;
                    self.handle_slider_at(&sl, dip_x);
                }
                return;
            }

            if self.active_middle_scroll.is_some() {
                self.tick_middle_autoscroll();
                return;
            }

            let _ = KillTimer(self.hwnd, TIMER_DRAG_TRACK);
        }
    }

    fn resolve_middle_scroll_target(
        &self,
        dip_x: f32,
        dip_y: f32,
    ) -> Option<(MiddleScrollTarget, MiddleScrollAxis)> {
        if self.state.picking_cursor_custom_pos
            || self.state.recording_hotkey.is_some()
            || self.active_scrollbar.is_some()
            || self.active_window_move.is_some()
            || self.active_resize.is_some()
            || self.state.dragging_slider.is_some()
            || self.state.card_reorder.is_some()
            || self.alt_drag_paste.is_some()
            || self.state.dragging_text_field.is_some()
            || self.state.edit_body_input.dragging_selection
        {
            return None;
        }
        let in_hotkeys = (self.uses_compact_layout()
            && self.state.sidebar_view == SidebarView::Hotkeys)
            || self.state.overlay == ActiveOverlay::CenteredHotkeys;
        let in_settings = (self.uses_compact_layout()
            && self.state.sidebar_view == SidebarView::Settings)
            || self.state.overlay == ActiveOverlay::CenteredSettings;
        let in_snippets = self.state.sidebar_view == SidebarView::Snippets
            && self.state.overlay == ActiveOverlay::None;

        let target = if self.state.overlay == ActiveOverlay::UpdateAvailable {
            (
                MiddleScrollTarget::Vertical(ScrollbarTarget::UpdateModal),
                MiddleScrollAxis::Vertical,
            )
        } else if matches!(
            self.state.overlay,
            ActiveOverlay::ManageToolbarButtons | ActiveOverlay::ManageCategories
        ) {
            (
                MiddleScrollTarget::Vertical(ScrollbarTarget::ManageModal),
                MiddleScrollAxis::Vertical,
            )
        } else if matches!(
            self.state.overlay,
            ActiveOverlay::EditCard | ActiveOverlay::EditSnippet
        ) {
            (
                MiddleScrollTarget::Vertical(ScrollbarTarget::EditCardBody),
                MiddleScrollAxis::Vertical,
            )
        } else if in_hotkeys {
            (
                MiddleScrollTarget::Vertical(ScrollbarTarget::Hotkeys),
                MiddleScrollAxis::Vertical,
            )
        } else if in_settings {
            (
                MiddleScrollTarget::Vertical(ScrollbarTarget::Settings),
                MiddleScrollAxis::Vertical,
            )
        } else if self.state.overlay != ActiveOverlay::None {
            return None;
        } else if in_snippets {
            if self.state.snippet_pills_rect.contains(dip_x, dip_y)
                && self.state.snippet_pills_max_scroll > 0.5
            {
                (MiddleScrollTarget::SnippetPillsX, MiddleScrollAxis::Horizontal)
            } else {
                (
                    MiddleScrollTarget::Vertical(ScrollbarTarget::SnippetList),
                    MiddleScrollAxis::Vertical,
                )
            }
        } else if self.state.pills_rect.contains(dip_x, dip_y)
            && self.state.pills_max_scroll > 0.5
        {
            (MiddleScrollTarget::PillsX, MiddleScrollAxis::Horizontal)
        } else if self.state.tags_rect.contains(dip_x, dip_y) && self.state.tags_max_scroll > 0.5 {
            (MiddleScrollTarget::TagsX, MiddleScrollAxis::Horizontal)
        } else {
            (
                MiddleScrollTarget::Vertical(ScrollbarTarget::CardList),
                MiddleScrollAxis::Vertical,
            )
        };
        let (_, max_v) = self.middle_scroll_get_and_max(target.0);
        if max_v > 0.5 {
            Some(target)
        } else {
            None
        }
    }

    fn middle_scroll_get_and_max(&self, target: MiddleScrollTarget) -> (f32, f32) {
        match target {
            MiddleScrollTarget::Vertical(st) => {
                let max_v = match st {
                    ScrollbarTarget::CardList => self.state.list_max_scroll,
                    ScrollbarTarget::SnippetList => self.state.snippet_max_scroll,
                    ScrollbarTarget::Settings => self.state.settings_max_scroll,
                    ScrollbarTarget::Hotkeys => self.state.hotkeys_max_scroll,
                    ScrollbarTarget::EditCardBody => self.state.edit_body_input.max_scroll_y,
                    ScrollbarTarget::ManageModal => self.state.manage_modal_max_scroll,
                    ScrollbarTarget::UpdateModal => self.state.update_modal_max_scroll,
                };
                (self.state.get_scroll_y(st), max_v)
            }
            MiddleScrollTarget::PillsX => (self.state.pills_scroll_x, self.state.pills_max_scroll),
            MiddleScrollTarget::TagsX => (self.state.tags_scroll_x, self.state.tags_max_scroll),
            MiddleScrollTarget::SnippetPillsX => (
                self.state.snippet_pills_scroll_x,
                self.state.snippet_pills_max_scroll,
            ),
        }
    }

    fn middle_scroll_set(&mut self, target: MiddleScrollTarget, val: f32) -> bool {
        let (prev, max_v) = self.middle_scroll_get_and_max(target);
        let next = val.clamp(0.0, max_v);
        if (next - prev).abs() < 0.15 {
            return false;
        }
        match target {
            MiddleScrollTarget::Vertical(st) => self.state.set_scroll_y(st, next),
            MiddleScrollTarget::PillsX => self.state.pills_scroll_x = next,
            MiddleScrollTarget::TagsX => self.state.tags_scroll_x = next,
            MiddleScrollTarget::SnippetPillsX => self.state.snippet_pills_scroll_x = next,
        }
        true
    }

    fn is_middle_scroll_target_valid(&self, target: MiddleScrollTarget) -> bool {
        let (_, max_v) = self.middle_scroll_get_and_max(target);
        if max_v <= 0.5 {
            return false;
        }
        let in_hotkeys = (self.uses_compact_layout()
            && self.state.sidebar_view == SidebarView::Hotkeys)
            || self.state.overlay == ActiveOverlay::CenteredHotkeys;
        let in_settings = (self.uses_compact_layout()
            && self.state.sidebar_view == SidebarView::Settings)
            || self.state.overlay == ActiveOverlay::CenteredSettings;
        let in_snippets = self.state.sidebar_view == SidebarView::Snippets
            && self.state.overlay == ActiveOverlay::None;
        match target {
            MiddleScrollTarget::Vertical(ScrollbarTarget::UpdateModal) => {
                self.state.overlay == ActiveOverlay::UpdateAvailable
            }
            MiddleScrollTarget::Vertical(ScrollbarTarget::ManageModal) => matches!(
                self.state.overlay,
                ActiveOverlay::ManageToolbarButtons | ActiveOverlay::ManageCategories
            ),
            MiddleScrollTarget::Vertical(ScrollbarTarget::EditCardBody) => matches!(
                self.state.overlay,
                ActiveOverlay::EditCard | ActiveOverlay::EditSnippet
            ),
            MiddleScrollTarget::Vertical(ScrollbarTarget::Hotkeys) => in_hotkeys,
            MiddleScrollTarget::Vertical(ScrollbarTarget::Settings) => in_settings,
            MiddleScrollTarget::Vertical(ScrollbarTarget::SnippetList)
            | MiddleScrollTarget::SnippetPillsX => in_snippets,
            MiddleScrollTarget::Vertical(ScrollbarTarget::CardList)
            | MiddleScrollTarget::PillsX
            | MiddleScrollTarget::TagsX => {
                self.state.overlay == ActiveOverlay::None
                    && self.state.sidebar_view == SidebarView::Clipboard
            }
        }
    }

    fn repaint_middle_autoscroll(&mut self) {
        if self.uses_layered_surface() {
            self.paint();
            unsafe {
                let _ = ValidateRect(self.hwnd, None);
            }
        } else {
            self.invalidate();
        }
    }

    fn start_middle_autoscroll(&mut self, dip_x: f32, dip_y: f32) {
        let Some((target, axis)) = self.resolve_middle_scroll_target(dip_x, dip_y) else {
            return;
        };
        self.snap_open_anim_if_active();
        self.cancel_hover_preview();
        let anchor_screen = get_cursor_pos().unwrap_or_else(|| {
            if let Some(wr) = get_window_rect(self.hwnd) {
                POINT {
                    x: wr.left + (dip_x * self.dpi_scale).round() as i32,
                    y: wr.top + (dip_y * self.dpi_scale).round() as i32,
                }
            } else {
                POINT { x: 0, y: 0 }
            }
        });
        let uipi_blocking = unsafe { is_foreground_uipi_blocking_input(self.hwnd) };
        let mid_down = unsafe { is_middle_mouse_down() };
        let locked = !mid_down && !uipi_blocking;
        let uipi_no_async_key = !mid_down && uipi_blocking;
        self.active_middle_scroll = Some(ActiveMiddleAutoScroll {
            target,
            axis,
            anchor_screen,
            anchor_dip: (dip_x, dip_y),
            dragged_beyond_deadzone: false,
            locked,
            uipi_no_async_key,
            last_tick: Instant::now(),
            last_paint: Instant::now(),
            accum_dip: 0.0,
        });
        self.state.middle_autoscroll_visual = Some(MiddleAutoScrollVisual {
            anchor_x_dip: dip_x,
            anchor_y_dip: dip_y,
            axis,
            dir: MiddleAutoScrollDir::Idle,
            locked,
        });
        MIDDLE_AUTOSCROLL_LOCKED.store(locked, Ordering::SeqCst);
        unsafe {
            let _ = SetTimer(self.hwnd, TIMER_DRAG_TRACK, 8, None);
            if !locked {
                let _ = SetCapture(self.hwnd);
            }
            let _ = SetCursor(match axis {
                MiddleScrollAxis::Vertical => self.cursors.size_ns,
                MiddleScrollAxis::Horizontal => self.cursors.size_we,
            });
        }
        self.repaint_middle_autoscroll();
    }

    fn on_middle_button_up(&mut self) {
        let Some(mut ms) = self.active_middle_scroll else {
            return;
        };
        if ms.locked {
            return;
        }
        if let Some(pt) = get_cursor_pos() {
            let dx = (pt.x - ms.anchor_screen.x) as f32 / self.dpi_scale.max(0.5);
            let dy = (pt.y - ms.anchor_screen.y) as f32 / self.dpi_scale.max(0.5);
            if dx * dx + dy * dy
                > MIDDLE_AUTOSCROLL_DEADZONE_DIP * MIDDLE_AUTOSCROLL_DEADZONE_DIP
            {
                ms.dragged_beyond_deadzone = true;
            }
        }
        if ms.dragged_beyond_deadzone {
            self.stop_middle_autoscroll();
        } else {
            ms.locked = true;
            ms.last_tick = Instant::now();
            ms.last_paint = Instant::now();
            ms.accum_dip = 0.0;
            self.active_middle_scroll = Some(ms);
            if let Some(ref mut vis) = self.state.middle_autoscroll_visual {
                vis.locked = true;
            }
            MIDDLE_AUTOSCROLL_LOCKED.store(true, Ordering::SeqCst);
            unsafe {
                let _ = ReleaseCapture();
            }
            self.repaint_middle_autoscroll();
        }
    }

    fn stop_middle_autoscroll(&mut self) {
        if self.active_middle_scroll.take().is_none() {
            MIDDLE_AUTOSCROLL_LOCKED.store(false, Ordering::SeqCst);
            SWALLOW_NEXT_MID_UP.store(false, Ordering::SeqCst);
            self.state.middle_autoscroll_visual = None;
            return;
        }
        MIDDLE_AUTOSCROLL_LOCKED.store(false, Ordering::SeqCst);
        self.state.middle_autoscroll_visual = None;
        self.last_hover_sig = None;
        let has_other_drag = self.active_scrollbar.is_some()
            || self.active_window_move.is_some()
            || self.active_resize.is_some()
            || self.state.dragging_slider.is_some();
        if !has_other_drag {
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_DRAG_TRACK);
                let _ = ReleaseCapture();
            }
        }
        unsafe {
            let _ = SetCursor(if self.hover_ibeam_cursor {
                self.cursors.ibeam
            } else if self.hover_hand_cursor {
                self.cursors.hand
            } else {
                self.cursors.arrow
            });
        }
        if self.visible {
            self.repaint_middle_autoscroll();
        }
    }

    fn tick_middle_autoscroll(&mut self) {
        let Some(mut ms) = self.active_middle_scroll else {
            return;
        };
        if !self.visible
            || !self.is_middle_scroll_target_valid(ms.target)
            || popup_menu::is_active()
        {
            self.stop_middle_autoscroll();
            return;
        }
        if !ms.uipi_no_async_key {
            let esc = unsafe { (GetAsyncKeyState(VK_ESCAPE.0 as i32) as u16 & 0x8000) != 0 };
            if esc {
                self.suppress_esc_until = Some(Instant::now() + Duration::from_millis(160));
                self.stop_middle_autoscroll();
                return;
            }
        }
        let Some(pt) = get_cursor_pos() else {
            return;
        };
        let dx_dip = (pt.x - ms.anchor_screen.x) as f32 / self.dpi_scale.max(0.5);
        let dy_dip = (pt.y - ms.anchor_screen.y) as f32 / self.dpi_scale.max(0.5);
        let radial_sq = dx_dip * dx_dip + dy_dip * dy_dip;
        if radial_sq > MIDDLE_AUTOSCROLL_DEADZONE_DIP * MIDDLE_AUTOSCROLL_DEADZONE_DIP {
            ms.dragged_beyond_deadzone = true;
        }

        if !ms.locked {
            if !ms.uipi_no_async_key && !unsafe { is_middle_mouse_down() } {
                self.active_middle_scroll = Some(ms);
                self.on_middle_button_up();
                return;
            }
        } else {
            let inside_win = get_window_rect(self.hwnd)
                .map(|wr| {
                    pt.x >= wr.left && pt.x <= wr.right && pt.y >= wr.top && pt.y <= wr.bottom
                })
                .unwrap_or(false);
            if !inside_win
                && !ms.uipi_no_async_key
                && unsafe {
                    is_primary_mouse_down() || is_secondary_mouse_down() || is_middle_mouse_down()
                }
            {
                self.stop_middle_autoscroll();
                return;
            }
        }

        let offset = match ms.axis {
            MiddleScrollAxis::Vertical => dy_dip,
            MiddleScrollAxis::Horizontal => dx_dip,
        };
        let vel = compute_middle_autoscroll_velocity_dip_per_sec(offset, ms.axis);
        let dt = ms.last_tick.elapsed().as_secs_f32().clamp(0.001, 0.05);
        ms.last_tick = Instant::now();
        let new_dir = if vel < -0.1 {
            MiddleAutoScrollDir::Negative
        } else if vel > 0.1 {
            MiddleAutoScrollDir::Positive
        } else {
            MiddleAutoScrollDir::Idle
        };

        let mut scrolled = false;
        if vel.abs() > 0.1 {
            let delta = vel * dt + ms.accum_dip;
            let (cur, max_v) = self.middle_scroll_get_and_max(ms.target);
            let target_val = (cur + delta).clamp(0.0, max_v);
            if (target_val - cur).abs() >= 0.25 {
                scrolled = self.middle_scroll_set(ms.target, target_val);
                ms.accum_dip = 0.0;
            } else if target_val <= 0.0 || target_val >= max_v {
                ms.accum_dip = 0.0;
            } else {
                ms.accum_dip = delta;
            }
        } else {
            ms.accum_dip = 0.0;
        }

        self.active_middle_scroll = Some(ms);
        let mut dir_changed = false;
        if let Some(ref mut vis) = self.state.middle_autoscroll_visual {
            if vis.dir != new_dir {
                vis.dir = new_dir;
                dir_changed = true;
            }
            vis.anchor_x_dip = ms.anchor_dip.0;
            vis.anchor_y_dip = ms.anchor_dip.1;
            vis.locked = ms.locked;
        }
        // Keep 125Hz input/velocity precision while throttling full ULW repaints to ~60Hz
        if dir_changed || (scrolled && ms.last_paint.elapsed() >= Duration::from_millis(15)) {
            if let Some(ref mut cur_ms) = self.active_middle_scroll {
                cur_ms.last_paint = Instant::now();
            }
            self.last_hover_sig = None;
            self.repaint_middle_autoscroll();
        }
    }

    fn finish_slider_drag(&mut self, commit: bool) {
        let Some(sl) = self.state.dragging_slider.take() else {
            return;
        };
        self.slider_drag_px_track = None;
        self.slider_drag_uipi = false;
        let orig_font = self.slider_drag_start_font_pct.take();
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_DRAG_TRACK);
            let _ = ReleaseCapture();
        }
        if !commit {
            if sl == UiAction::SliderFontSize {
                if let Some(prev_pct) = orig_font {
                    self.state.settings_mgr.settings.font_size_percent = prev_pct;
                    self.apply_scale_change_live();
                }
            }
        } else {
            if sl == UiAction::SliderOpacity
                || sl == UiAction::SliderSidebarEdgeDelay
                || sl == UiAction::SliderSidebarHeight
                || sl == UiAction::SliderFontSize
            {
                let _ = self.state.settings_mgr.save();
            }
            if sl == UiAction::SliderFontSize {
                let pct = self.state.settings_mgr.settings.font_size_percent.clamp(85, 140);
                let lang = self.state.lang().to_string();
                let toast_key = match self.state.settings_mgr.settings.effective_scale_mode() {
                    UiScaleMode::UiAndText => "UiScaleToast",
                    UiScaleMode::UiOnly => "UiOnlyScaleToast",
                    UiScaleMode::TextOnly => "FontSizeToast",
                };
                self.state.set_toast(tr_fmt1(&lang, toast_key, pct));
                self.apply_scale_change_live();
                self.sync_pin_window_theme();
            }
        }
        self.restore_after_uipi_drag();
        self.prev_mouse_down = unsafe { is_any_mouse_button_down() };
    }

    fn finish_modal_popup_guard(&mut self) {
        self.in_modal_dialog = false;
        if self.state.overlay == ActiveOverlay::ConfirmDelete {
            self.state.overlay = ActiveOverlay::None;
            self.state.pending_delete_confirm = None;
        }
        self.ensure_noactivate_style();
        self.prev_mouse_down = unsafe { is_any_mouse_button_down() };
        self.shown_at = Instant::now();
        if self.is_centered_mode() && self.visible {
            let fg = unsafe { GetForegroundWindow() };
            self.centered_open_fg = if !fg.0.is_null() && !is_taskbar_window(fg) {
                fg
            } else {
                HWND::default()
            };
        }
    }

    fn exit_search_focus_keep_layout(&mut self) {
        let was_expander_prefix = self.state.focused == FocusedField::ExpanderPrefix;
        self.clear_noactivate_search_mode();
        self.state.focused = FocusedField::None;
        if was_expander_prefix {
            let eff = self.state.effective_expander_prefix().to_string();
            if self.state.expander_prefix_input.text != eff {
                self.state.expander_prefix_input.set_text(&eff);
            }
        }
        self.ensure_noactivate_style();
    }

    fn exit_search_and_focus(&mut self) {
        self.exit_search_focus_keep_layout();
        if self.uses_minimal_layout()
            && self.state.minimal_search_open
            && self.state.search_input.text.is_empty()
        {
            self.state.minimal_search_open = false;
        }
    }

    fn cancel_hover_preview(&mut self) {
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_HOVER_PREVIEW);
        }
        self.pending_preview_card_id = None;
        self.pending_preview_idx = None;
        self.preview_popup.hide();
    }

    fn can_show_hover_preview(&self) -> bool {
        self.visible
            && self.window_anim.is_none()
            && !self.in_modal_dialog
            && !self.state.picking_cursor_custom_pos
            && self.state.settings_mgr.settings.enable_hover_preview
            && self.state.overlay == ActiveOverlay::None
            && !(self.uses_compact_layout() && self.state.sidebar_view != SidebarView::Clipboard)
            && self.state.dragging_slider.is_none()
            && self.active_scrollbar.is_none()
            && self.active_middle_scroll.is_none()
            && self.drag_candidate.is_none()
            && self.state.card_reorder.is_none()
            && self.active_window_move.is_none()
            && self.alt_drag_paste.is_none()
    }

    fn run_ole_drag_for_idx(&mut self, idx: usize) {
        let Some(card) = self.state.cards.get(idx).cloned() else {
            return;
        };
        let item = self.resolve_full_item(&card).into_owned();
        self.in_modal_dialog = true;
        unsafe {
            // Temporarily lift WS_EX_NOACTIVATE (without activating) so OLE DoDragDrop
            // tracks cross-process drop targets cleanly on Windows 10/11.
            let prev_ex = get_window_long_ptr(self.hwnd, GWL_EXSTYLE);
            let had_noact = (prev_ex & (WS_EX_NOACTIVATE.0 as isize)) != 0;
            if had_noact {
                set_window_long_ptr(
                    self.hwnd,
                    GWL_EXSTYLE,
                    prev_ex & !(WS_EX_NOACTIVATE.0 as isize),
                );
            }
            let multi_items = if self.state.selected_card_ids.len() >= 2
                && self.state.selected_card_ids.contains(&item.id)
            {
                self.state.selected_multi_items()
            } else {
                Vec::new()
            };

            let outcome = if multi_items.len() >= 2 {
                if let Some(paths) = collect_multi_file_paths(&multi_items) {
                    let mode = self.effective_multi_file_mode(&multi_items);
                    let joined = paths.join("\r\n");
                    let valid: Vec<String> = paths
                        .iter()
                        .filter(|p| p.starts_with(r"\\") || Path::new(p).exists())
                        .cloned()
                        .collect();
                    match mode {
                        FileOutputMode::Path => start_ole_drag_ex(Some(&joined), None, None),
                        FileOutputMode::Both | FileOutputMode::Sequential => {
                            if valid.is_empty() {
                                start_ole_drag_ex(Some(&joined), None, None)
                            } else {
                                start_ole_drag_ex(Some(&joined), Some(&valid), None)
                            }
                        }
                        FileOutputMode::File => {
                            if valid.is_empty() {
                                start_ole_drag_ex(Some(&joined), None, None)
                            } else {
                                // Pure Windows Explorer-identical file drag (no CF_UNICODETEXT hijacking web chat drop handlers)
                                start_ole_drag_ex(None, Some(&valid), None)
                            }
                        }
                    }
                } else {
                    let merged = merge_items_text(&multi_items, &self.state.settings_mgr.settings);
                    start_ole_drag_ex(Some(&merged), None, None)
                }
            } else if item.is_image() && Path::new(&item.full_image_path).exists() {
                let files = [item.full_image_path.clone()];
                start_ole_drag_ex(None, Some(&files), Some(Path::new(&item.full_image_path)))
            } else if item.is_file() {
                let mode = self.state.effective_file_mode(item.id);
                let files: Vec<String> = item
                    .content
                    .lines()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect();
                let joined = files.join("\r\n");
                let valid: Vec<String> = files
                    .iter()
                    .filter(|p| p.starts_with(r"\\") || Path::new(p).exists())
                    .cloned()
                    .collect();
                match mode {
                    FileOutputMode::Path => start_ole_drag_ex(Some(&joined), None, None),
                    FileOutputMode::Both | FileOutputMode::Sequential => {
                        if valid.is_empty() {
                            start_ole_drag_ex(Some(&joined), None, None)
                        } else {
                            // Dual-format IDataObject: file-aware targets receive CF_HDROP, text boxes receive CF_UNICODETEXT
                            start_ole_drag_ex(Some(&joined), Some(&valid), None)
                        }
                    }
                    FileOutputMode::File => {
                        if valid.is_empty() {
                            start_ole_drag_ex(Some(&joined), None, None)
                        } else {
                            // Pure Explorer-identical Shell file drag so Electron/Antigravity/WeChat attach files cleanly
                            start_ole_drag_ex(None, Some(&valid), None)
                        }
                    }
                }
            } else {
                start_ole_drag_ex(Some(&item.content), None, None)
            };
            if had_noact {
                self.ensure_noactivate_style();
            }
            self.in_modal_dialog = false;
            match outcome.uipi_mismatch {
                UipiMismatch::TargetHigher => {
                    let lang = self.state.lang().to_string();
                    self.state.set_toast(tr(&lang, "ToastDragBlockedByUipi"));
                    self.invalidate();
                }
                UipiMismatch::SelfHigher => {
                    let lang = self.state.lang().to_string();
                    self.state.set_toast(tr(&lang, "ToastDragBlockedReverseUipi"));
                    self.invalidate();
                }
                UipiMismatch::None => {}
            }
        }
    }

    fn run_ole_drag_for_snippet_or_fav(&mut self, id: i64, is_pinned_fav: bool) {
        let item = if is_pinned_fav {
            self.find_pinned_fav_by_id(id)
                .map(|c| self.resolve_full_item(&c).into_owned())
        } else {
            self.find_snippet_by_id(id).map(|s| {
                let mut synth = s.to_clipboard_item();
                if s.is_queue_group() {
                    synth.content = s.queue_steps().join("\r\n");
                } else if !synth.is_image() && !synth.is_file() {
                    let prior = get_clipboard_text();
                    synth.content = expand_macros(
                        &synth.content,
                        prior.as_deref(),
                        None,
                        self.state.lang(),
                    );
                }
                synth
            })
        };
        let Some(item) = item else {
            return;
        };
        self.in_modal_dialog = true;
        unsafe {
            let prev_ex = get_window_long_ptr(self.hwnd, GWL_EXSTYLE);
            let had_noact = (prev_ex & (WS_EX_NOACTIVATE.0 as isize)) != 0;
            if had_noact {
                set_window_long_ptr(
                    self.hwnd,
                    GWL_EXSTYLE,
                    prev_ex & !(WS_EX_NOACTIVATE.0 as isize),
                );
            }
            let outcome = if item.is_image() && Path::new(&item.full_image_path).exists() {
                let files = [item.full_image_path.clone()];
                start_ole_drag_ex(None, Some(&files), Some(Path::new(&item.full_image_path)))
            } else if item.is_file() {
                let mode = self.state.effective_file_mode(item.id);
                let files: Vec<String> = item
                    .content
                    .lines()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect();
                let joined = files.join("\r\n");
                let valid: Vec<String> = files
                    .iter()
                    .filter(|p| p.starts_with(r"\\") || Path::new(p).exists())
                    .cloned()
                    .collect();
                match mode {
                    FileOutputMode::Path => start_ole_drag_ex(Some(&joined), None, None),
                    FileOutputMode::Both | FileOutputMode::Sequential => {
                        if valid.is_empty() {
                            start_ole_drag_ex(Some(&joined), None, None)
                        } else {
                            start_ole_drag_ex(Some(&joined), Some(&valid), None)
                        }
                    }
                    FileOutputMode::File => {
                        if valid.is_empty() {
                            start_ole_drag_ex(Some(&joined), None, None)
                        } else {
                            start_ole_drag_ex(None, Some(&valid), None)
                        }
                    }
                }
            } else {
                start_ole_drag_ex(Some(&item.content), None, None)
            };
            if had_noact {
                self.ensure_noactivate_style();
            }
            self.in_modal_dialog = false;
            // Only increment snippet use_count when the drag actually dropped (not on Esc/cancel!)
            if !is_pinned_fav && outcome.dropped {
                let _ = self.state.db.increment_snippet_use_count(id);
                self.state.refresh_snippets();
                self.invalidate();
            }
            match outcome.uipi_mismatch {
                UipiMismatch::TargetHigher => {
                    let lang = self.state.lang().to_string();
                    self.state.set_toast(tr(&lang, "ToastDragBlockedByUipi"));
                    self.invalidate();
                }
                UipiMismatch::SelfHigher => {
                    let lang = self.state.lang().to_string();
                    self.state.set_toast(tr(&lang, "ToastDragBlockedReverseUipi"));
                    self.invalidate();
                }
                UipiMismatch::None => {}
            }
        }
    }

    fn start_card_reorder(&mut self, idx: usize, dip_x: f32, dip_y: f32, card_rect: RectF) {
        let Some(item) = self.state.cards.get(idx).cloned() else {
            return;
        };
        self.cancel_hover_preview();
        self.state.selected_index = idx;
        self.state.card_reorder = Some(CardReorderDrag {
            item_id: item.id,
            is_pinned: item.is_pinned,
            orig_cards: self.state.cards.clone(),
            orig_index: idx,
            current_index: idx,
            cursor_dip: (dip_x, dip_y),
            grab_offset_dip: (
                (dip_x - card_rect.x).clamp(0.0, card_rect.w.max(1.0)),
                (dip_y - card_rect.y).clamp(0.0, card_rect.h.max(1.0)),
            ),
            card_size_dip: (card_rect.w.max(160.0), card_rect.h.max(56.0)),
            suppress_swap_with_id: None,
            last_swap_cursor_dip: (dip_x, dip_y),
            last_swap_move_dir: (0.0, 0.0),
            blocked_cross_pin: false,
        });
        self.in_modal_dialog = true;
        unsafe {
            let _ = SetTimer(self.hwnd, TIMER_DRAG_AUTOSCROLL, 16, None);
            let _ = SetCursor(self.cursors.size_all);
        }
        self.invalidate();
    }

    /// Updates live card reorder position for `(dip_x, dip_y)`.
    /// Returns `true` if the cursor exited the window and seamlessly handed off to external OLE drag.
    fn update_card_reorder_at(
        &mut self,
        dip_x: f32,
        dip_y: f32,
        allow_external_handoff: bool,
    ) -> bool {
        if self.state.card_reorder.is_none() {
            return false;
        }
        if allow_external_handoff {
            if let (Some(pt), Some(wr)) = (get_cursor_pos(), get_window_rect(self.hwnd)) {
                let mx = (14.0 * self.dpi_scale).round() as i32;
                let my = (18.0 * self.dpi_scale).round() as i32;
                let outside = pt.x < wr.left - mx
                    || pt.x > wr.right + mx
                    || pt.y < wr.top - my
                    || pt.y > wr.bottom + my;
                if outside {
                    if let Some(drag) = self.state.card_reorder.take() {
                        unsafe {
                            let _ = KillTimer(self.hwnd, TIMER_DRAG_AUTOSCROLL);
                            let _ = ReleaseCapture();
                        }
                        self.state.cards = drag.orig_cards;
                        self.state.bump_cards_version();
                        self.state.selected_index = drag.orig_index;
                        self.in_modal_dialog = false;
                        self.paint();
                        unsafe {
                            let _ = ValidateRect(self.hwnd, None);
                        }
                        self.run_ole_drag_for_idx(drag.orig_index);
                        return true;
                    }
                }
            }
        }

        let pinned_count = self.state.cards.iter().take_while(|c| c.is_pinned).count();
        let total_cards = self.state.cards.len();
        let is_pinned = match self.state.card_reorder.as_ref() {
            Some(d) => d.is_pinned,
            None => return false,
        };
        let (group_lo, group_hi) = if is_pinned {
            if pinned_count == 0 {
                return false;
            }
            (0usize, pinned_count - 1)
        } else {
            if pinned_count >= total_cards {
                return false;
            }
            (pinned_count, total_cards - 1)
        };

        // Locate hovered card slot (direct rect hit, then nearest gap / end-of-list inside viewport)
        let mut hovered_idx = self
            .state
            .card_rects
            .iter()
            .find(|(_, r)| r.contains(dip_x, dip_y))
            .map(|(i, _)| *i);

        if hovered_idx.is_none()
            && self.state.list_viewport.contains(dip_x, dip_y)
            && !self.state.card_rects.is_empty()
        {
            let mut best: Option<(usize, f32)> = None;
            let mut bottom_most: Option<(usize, f32)> = None;
            for &(idx, r) in &self.state.card_rects {
                let cx = dip_x.clamp(r.x, r.x + r.w);
                let cy = dip_y.clamp(r.y, r.y + r.h);
                let dist = (dip_x - cx).hypot(dip_y - cy);
                if best.map(|(_, bd)| dist < bd).unwrap_or(true) {
                    best = Some((idx, dist));
                }
                let rb = r.y + r.h;
                if bottom_most.map(|(_, y)| rb > y).unwrap_or(true) {
                    bottom_most = Some((idx, rb));
                }
            }
            if let Some((bi, dist)) = best {
                if dist <= 18.0 {
                    hovered_idx = Some(bi);
                } else if let Some((last_i, last_b)) = bottom_most {
                    if dip_y > last_b {
                        hovered_idx = Some(last_i);
                    }
                }
            }
        }

        let mut swapped = false;
        let is_single_col_layout = self.effective_card_grid_cols() <= 1;
        let card_center = |idx: usize| -> Option<(f32, f32)> {
            self.state
                .card_rects
                .iter()
                .find(|(i, _)| *i == idx)
                .map(|(_, r)| (r.x + r.w * 0.5, r.y + r.h * 0.5))
        };
        if let Some(ref mut drag) = self.state.card_reorder {
            drag.cursor_dip = (dip_x, dip_y);
            if let Some(hi) = hovered_idx {
                let hovered_id = self.state.cards.get(hi).map(|c| c.id);
                let mut suppressed = false;
                if let Some(sup_id) = drag.suppress_swap_with_id {
                    if hovered_id == Some(sup_id) {
                        let (mdx, mdy) = drag.last_swap_move_dir;
                        let dx = dip_x - drag.last_swap_cursor_dip.0;
                        let dy = dip_y - drag.last_swap_cursor_dip.1;
                        let fwd = dx * mdx + dy * mdy;
                        if fwd > 0.0 {
                            // User kept moving in the original drag direction -> advance anchor, keep suppressed
                            drag.last_swap_cursor_dip = (dip_x, dip_y);
                            suppressed = true;
                        } else {
                            let rev = -fwd;
                            if rev < 24.0 {
                                suppressed = true;
                            } else {
                                drag.suppress_swap_with_id = None;
                            }
                        }
                    } else {
                        drag.suppress_swap_with_id = None;
                    }
                }

                drag.blocked_cross_pin = hi < group_lo || hi > group_hi;
                if !suppressed {
                    let target_idx = hi.clamp(group_lo, group_hi);
                    let crossed_midline = if is_single_col_layout && target_idx != drag.current_index {
                        self.state
                            .card_rects
                            .iter()
                            .find(|(i, _)| *i == target_idx)
                            .map(|(_, r)| {
                                if target_idx > drag.current_index {
                                    dip_y >= r.y + r.h * 0.45
                                } else {
                                    dip_y <= r.y + r.h * 0.55
                                }
                            })
                            .unwrap_or(true)
                    } else {
                        true
                    };
                    if crossed_midline
                        && target_idx != drag.current_index
                        && drag.current_index < self.state.cards.len()
                    {
                        let move_dir = match (card_center(drag.current_index), card_center(target_idx)) {
                            (Some((x0, y0)), Some((x1, y1))) => {
                                let vx = x1 - x0;
                                let vy = y1 - y0;
                                let len = vx.hypot(vy);
                                if len > 1.0 { (vx / len, vy / len) } else { (0.0, if target_idx < drag.current_index { -1.0 } else { 1.0 }) }
                            }
                            _ => (0.0, if target_idx < drag.current_index { -1.0 } else { 1.0 }),
                        };
                        let displaced_id = self.state.cards.get(target_idx).map(|c| c.id);
                        let moved = self.state.cards.remove(drag.current_index);
                        self.state.cards.insert(target_idx, moved);
                        self.state.cards_version = self.state.cards_version.wrapping_add(1).max(1);
                        self.state.selected_index = target_idx;
                        drag.current_index = target_idx;
                        drag.suppress_swap_with_id = displaced_id;
                        drag.last_swap_cursor_dip = (dip_x, dip_y);
                        drag.last_swap_move_dir = move_dir;
                        swapped = true;
                    }
                }
            } else {
                drag.blocked_cross_pin = false;
            }
        }

        if swapped {
            // Paint synchronously on swap so `card_rects` stays 100% in sync at high mouse polling rates!
            self.paint();
            unsafe {
                let _ = ValidateRect(self.hwnd, None);
            }
        } else {
            self.invalidate();
        }
        false
    }

    fn finish_card_reorder(&mut self, commit: bool) {
        let Some(drag) = self.state.card_reorder.take() else {
            return;
        };
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_DRAG_AUTOSCROLL);
            let _ = ReleaseCapture();
            let _ = SetCursor(self.cursors.arrow);
        }
        self.in_modal_dialog = false;
        self.prev_mouse_down = false;

        if commit {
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
                let lang = self.state.lang().to_string();
                self.state.set_toast(tr(&lang, "ToastCardReordered"));
            } else if drag.blocked_cross_pin {
                let lang = self.state.lang().to_string();
                self.state.set_toast(tr(&lang, "ToastCardReorderPinBoundary"));
            }
        } else {
            self.state.cards = drag.orig_cards;
            self.state.bump_cards_version();
            self.state.selected_index = drag.orig_index;
        }

        if self.db_dirty {
            self.state.reload_all();
            self.db_dirty = false;
        }
        self.invalidate();
    }

    fn tick_drag_autoscroll(&mut self) {
        // Mode A: Single-line text-field drag selection auto-scroll when cursor is held past left/right edge
        if let Some(f) = self.state.dragging_text_field {
            let lbtn = unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0 };
            if !lbtn || self.state.focused != f {
                self.state.dragging_text_field = None;
                unsafe {
                    let _ = ReleaseCapture();
                    if self.state.card_reorder.is_none() {
                        let _ = KillTimer(self.hwnd, TIMER_DRAG_AUTOSCROLL);
                    }
                }
                return;
            }
            if let (Some(pt), Some(wr), Some(layout), Some(ref gfx)) = (
                get_cursor_pos(),
                get_window_rect(self.hwnd),
                self.state.text_field_layout(f),
                self.gfx.as_ref(),
            ) {
                if !layout.multiline {
                    let dip_x = (pt.x - wr.left) as f32 / self.dpi_scale;
                    let dip_y = (pt.y - wr.top) as f32 / self.dpi_scale;
                    let left_edge = layout.text_rect.x;
                    let right_edge = layout.text_rect.x + layout.text_rect.w;
                    let delta = if dip_x < left_edge {
                        -((left_edge - dip_x) * 0.45).clamp(6.0, 32.0)
                    } else if dip_x > right_edge {
                        ((dip_x - right_edge) * 0.45).clamp(6.0, 32.0)
                    } else {
                        0.0
                    };
                    if delta.abs() > 0.1 {
                        let measure_str: Option<String> = self.state.text_field(f).map(|tf| {
                            if f == FocusedField::BackupPassword {
                                "•".repeat(tf.text.chars().count())
                            } else {
                                tf.text.clone()
                            }
                        });
                        if let Some(s) = measure_str {
                            let total_w = gfx.measure_text_width(&s, layout.role);
                            let max_sx = (total_w - layout.text_rect.w + 6.0).max(0.0);
                            let cur_sx = self
                                .state
                                .text_field_scroll_x
                                .get(&f)
                                .copied()
                                .unwrap_or(layout.scroll_x);
                            let next_sx = (cur_sx + delta).clamp(0.0, max_sx);
                            self.state.text_field_scroll_x.insert(f, next_sx);
                            let probe_local_x = if delta < 0.0 {
                                if next_sx <= 0.5 {
                                    0.0
                                } else {
                                    (next_sx - 2.0).max(0.0)
                                }
                            } else if next_sx >= max_sx - 0.5 {
                                total_w + 16.0
                            } else {
                                next_sx + layout.text_rect.w + 2.0
                            };
                            let ci = gfx.hit_test_text_input(
                                &s,
                                layout.role,
                                probe_local_x,
                                dip_y - layout.text_rect.y,
                                layout.text_rect.w,
                                false,
                            );
                            let mut changed = (next_sx - cur_sx).abs() > 0.2;
                            if let Some(tf) = self.state.active_text_field_mut() {
                                let prev = (tf.cursor, tf.anchor);
                                tf.set_cursor(ci, true);
                                if (tf.cursor, tf.anchor) != prev {
                                    changed = true;
                                }
                            }
                            if changed {
                                self.invalidate();
                            }
                        }
                    } else if self.state.card_reorder.is_none() {
                        unsafe {
                            let _ = KillTimer(self.hwnd, TIMER_DRAG_AUTOSCROLL);
                        }
                    }
                    return;
                }
            }
            if self.state.card_reorder.is_none() {
                unsafe {
                    let _ = KillTimer(self.hwnd, TIMER_DRAG_AUTOSCROLL);
                }
            }
            return;
        }

        // Mode B: Card list drag-to-reorder vertical edge autoscroll
        if self.state.card_reorder.is_none() {
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_DRAG_AUTOSCROLL);
            }
            return;
        }
        let lbtn = unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0 };
        if !lbtn {
            self.finish_card_reorder(true);
            return;
        }
        let Some((cx, cy)) = self.state.card_reorder.as_ref().map(|d| d.cursor_dip) else {
            return;
        };
        let vp = self.state.list_viewport;
        if vp.h < 80.0 || self.state.list_max_scroll <= 0.5 {
            return;
        }
        let edge = 38.0;
        let delta = if cy < vp.y + edge && self.state.list_scroll_y > 0.0 {
            -((vp.y + edge - cy) * 0.28).clamp(3.0, 14.0)
        } else if cy > vp.y + vp.h - edge && self.state.list_scroll_y < self.state.list_max_scroll {
            ((cy - (vp.y + vp.h - edge)) * 0.28).clamp(3.0, 14.0)
        } else {
            0.0
        };
        if delta.abs() > 0.1 {
            self.state.list_scroll_y =
                (self.state.list_scroll_y + delta).clamp(0.0, self.state.list_max_scroll);
            self.paint();
            unsafe {
                let _ = ValidateRect(self.hwnd, None);
            }
            self.update_card_reorder_at(cx, cy, false);
        }
    }

    fn cancel_alt_drag_paste(&mut self, show_toast: bool) {
        if self.alt_drag_paste.take().is_some() {
            self.in_modal_dialog = false;
            unsafe {
                if let Ok(cur) = LoadCursorW(None, IDC_ARROW) {
                    let _ = SetCursor(cur);
                }
            }
            if show_toast {
                let lang = self.state.lang().to_string();
                self.state.set_toast(tr(&lang, "ToastAltDragCancelled"));
            }
            self.invalidate();
        }
    }

    /// Executes Alt+Drag Drop-Paste at the current cursor point:
    /// copies the dragged card(s) to the system clipboard, focuses & left-clicks the exact input under
    /// the mouse cursor, and sends `Ctrl+V` — working seamlessly on Antigravity chat, VS Code webviews,
    /// Windows Terminal, CMD, PowerShell, WeChat, and any window whose `onDrop` ignores text!
    fn execute_alt_drag_paste(&mut self, idx: usize) {
        let lang = self.state.lang().to_string();
        unsafe {
            let _ = SetCursor(self.cursors.arrow);
        }
        let Some(pt) = get_cursor_pos() else {
            return;
        };
        if let Some(wr) = get_window_rect(self.hwnd) {
            if pt.x >= wr.left && pt.x <= wr.right && pt.y >= wr.top && pt.y <= wr.bottom {
                self.state.set_toast(tr(&lang, "ToastAltDragCancelled"));
                self.invalidate();
                return;
            }
        }
        let target_hwnd = unsafe {
            let under = WindowFromPoint(pt);
            if under.0.is_null() {
                HWND::default()
            } else {
                let root = GetAncestor(under, GA_ROOT);
                if !root.0.is_null() { root } else { under }
            }
        };
        if target_hwnd.0.is_null() || target_hwnd == self.hwnd {
            return;
        }
        // Only upward Medium -> High UIPI blocks SendInput; High -> Medium works cleanly!
        if check_window_uipi_mismatch(target_hwnd) == UipiMismatch::TargetHigher {
            self.state.set_toast(tr(&lang, "ToastDragBlockedByUipi"));
            self.invalidate();
            return;
        }
        let Some(card) = self.state.cards.get(idx).cloned() else {
            return;
        };
        let multi_items = if self.state.selected_card_ids.len() >= 2
            && self.state.selected_card_ids.contains(&card.id)
        {
            self.state.selected_multi_items()
        } else {
            Vec::new()
        };
        let item = if multi_items.len() >= 2 {
            card
        } else {
            self.resolve_full_item(&card).into_owned()
        };

        let mut seq_followup: Option<String> = None;
        let copied = if multi_items.len() >= 2 {
            let mode = self.effective_multi_file_mode(&multi_items);
            if mode == FileOutputMode::Sequential {
                if let Some(paths) = collect_multi_file_paths(&multi_items) {
                    let valid: Vec<String> = paths
                        .iter()
                        .filter(|p| p.starts_with(r"\\") || Path::new(p).exists())
                        .cloned()
                        .collect();
                    if !valid.is_empty() {
                        self.state.clip_guard.suppress_internal(2400);
                        if copybox_win::clipboard::set_clipboard_file_drop(&valid) {
                            seq_followup = Some(paths.join("\r\n"));
                            true
                        } else {
                            false
                        }
                    } else {
                        copy_multiple_items_to_clipboard_with_mode(
                            &multi_items,
                            &self.state.settings_mgr.settings,
                            &self.state.clip_guard,
                            FileOutputMode::Path,
                        )
                        .0
                    }
                } else {
                    copy_multiple_items_to_clipboard_with_mode(
                        &multi_items,
                        &self.state.settings_mgr.settings,
                        &self.state.clip_guard,
                        mode,
                    )
                    .0
                }
            } else {
                copy_multiple_items_to_clipboard_with_mode(
                    &multi_items,
                    &self.state.settings_mgr.settings,
                    &self.state.clip_guard,
                    mode,
                )
                .0
            }
        } else {
            let mode = self.state.effective_file_mode(item.id);
            if item.is_file() && mode == FileOutputMode::Sequential {
                let files: Vec<String> = item
                    .content
                    .lines()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect();
                let valid: Vec<String> = files
                    .iter()
                    .filter(|p| p.starts_with(r"\\") || Path::new(p).exists())
                    .cloned()
                    .collect();
                if !valid.is_empty() {
                    self.state.clip_guard.suppress_internal(2400);
                    if copybox_win::clipboard::set_clipboard_file_drop(&valid) {
                        seq_followup = Some(files.join("\r\n"));
                        true
                    } else {
                        false
                    }
                } else {
                    copy_item_to_clipboard_with_mode(
                        &item,
                        &self.state.settings_mgr.settings,
                        &self.state.clip_guard,
                        None,
                        false,
                        FileOutputMode::Path,
                    )
                }
            } else {
                copy_item_to_clipboard_with_mode(
                    &item,
                    &self.state.settings_mgr.settings,
                    &self.state.clip_guard,
                    None,
                    false,
                    mode,
                )
            }
        };
        if !copied {
            if item.is_file() {
                self.state.set_toast(tr(&lang, "ToastFileMissing"));
                self.invalidate();
            }
            return;
        }
        if multi_items.len() >= 2 {
            self.state.clear_multi_select();
        }

        let keep_open = self.state.is_pinned
            || (self.is_centered_mode() && !self.state.settings_mgr.settings.hide_on_deactivate);
        if !keep_open {
            self.dismiss_window(false);
        } else {
            self.state.set_toast(tr(&lang, "ToastAltDragPasted"));
            self.invalidate();
        }
        drop_paste_at_cursor_with_followup_guarded(
            target_hwnd,
            &self.state.settings_mgr.settings,
            seq_followup,
            Some(self.state.clip_guard.clone()),
        );
    }

    fn sync_hover_preview(&mut self) {
        if !self.can_show_hover_preview() {
            self.cancel_hover_preview();
            return;
        }
        let (Some(idx), Some(_rect)) = (self.state.hovered_card_idx, self.state.hovered_card_rect) else {
            self.cancel_hover_preview();
            return;
        };
        let Some(card_id) = self.state.cards.get(idx).map(|c| c.id) else {
            self.cancel_hover_preview();
            return;
        };
        if self.preview_popup.shown_card_id() == Some(card_id) {
            return;
        }
        if self.pending_preview_card_id == Some(card_id) {
            return;
        }
        self.pending_preview_card_id = Some(card_id);
        self.pending_preview_idx = Some(idx);
        let delay_ms = if self.preview_popup.is_visible() {
            115
        } else {
            320
        };
        unsafe {
            let _ = SetTimer(self.hwnd, TIMER_HOVER_PREVIEW, delay_ms, None);
        }
    }

    fn show_pending_hover_preview(&mut self) {
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_HOVER_PREVIEW);
        }
        if !self.can_show_hover_preview() {
            self.cancel_hover_preview();
            return;
        }
        let (Some(idx), Some(card_rect)) =
            (self.state.hovered_card_idx, self.state.hovered_card_rect)
        else {
            self.cancel_hover_preview();
            return;
        };
        if self.pending_preview_idx != Some(idx) {
            return;
        }
        let Some(item) = self.state.cards.get(idx).cloned() else {
            self.cancel_hover_preview();
            return;
        };
        if self.pending_preview_card_id != Some(item.id) {
            return;
        }
        let Some(owner_rect) = get_window_rect(self.hwnd) else {
            return;
        };
        if self.gfx.is_none() {
            self.gfx = GfxContext::new().ok();
        }
        let font_pct = self.state.settings_mgr.settings.font_size_percent;
        let scale_mode = self.state.settings_mgr.settings.effective_scale_mode();
        if let Some(ref mut gfx) = self.gfx {
            gfx.apply_scale_mode(font_pct, scale_mode);
        }
        let Some(ref gfx) = self.gfx else { return };
        let mon = get_monitor_bounds_at_point(POINT {
            x: (owner_rect.left + owner_rect.right) / 2,
            y: (owner_rect.top + owner_rect.bottom) / 2,
        });
        self.preview_popup.show_for_item(
            gfx,
            &self.state,
            &item,
            owner_rect,
            card_rect,
            self.active_dock_left,
            !self.is_sidebar_mode() || self.is_sidebar_top_dock(),
            &mon,
            self.dpi_scale,
        );
    }

    fn sync_mouse_hook(&mut self) {
        let want_outside = OUTSIDE_MOUSE_HOOK_ARMED.load(Ordering::SeqCst);
        // Unhook WH_MOUSE_LL completely during Manual DND when not watching outside clicks so
        // 1000Hz–4000Hz mouse movement incurs zero cross-process hook overhead!
        let want_wake = MOUSE_WAKE_MODE.load(Ordering::SeqCst) != 0
            && !MOUSE_WAKE_DND_MANUAL.load(Ordering::SeqCst);
        let need_hook = want_outside || want_wake;
        if need_hook {
            MOUSE_WAKE_HWND.store(self.hwnd.0 as isize, Ordering::SeqCst);
            if want_outside {
                ACTIVE_HOOK_HWND.store(self.hwnd.0 as isize, Ordering::SeqCst);
            } else {
                ACTIVE_HOOK_HWND.store(0, Ordering::SeqCst);
            }
            if self.mouse_hook.is_some() {
                return;
            }
            unsafe {
                let hmod: windows::Win32::Foundation::HINSTANCE = GetModuleHandleW(None)
                    .map(Into::into)
                    .unwrap_or_default();
                if let Ok(hh) = SetWindowsHookExW(WH_MOUSE_LL, Some(low_level_mouse_proc), hmod, 0)
                {
                    self.mouse_hook = Some(hh);
                }
            }
        } else {
            ACTIVE_HOOK_HWND.store(0, Ordering::SeqCst);
            MOUSE_WAKE_HWND.store(0, Ordering::SeqCst);
            MOUSE_WAKE_PHASE.store(MOUSE_WAKE_PHASE_IDLE, Ordering::SeqCst);
            if let Some(hh) = self.mouse_hook.take() {
                unsafe {
                    let _ = UnhookWindowsHookEx(hh);
                }
            }
        }
    }

    fn install_outside_mouse_hook(&mut self) {
        OUTSIDE_MOUSE_HOOK_ARMED.store(true, Ordering::SeqCst);
        self.sync_mouse_hook();
    }

    fn uninstall_outside_mouse_hook(&mut self) {
        OUTSIDE_MOUSE_HOOK_ARMED.store(false, Ordering::SeqCst);
        self.sync_mouse_hook();
    }

    fn ensure_gfx_ready(&mut self) -> bool {
        if self.gfx.is_none() {
            self.gfx = GfxContext::new().ok();
        }
        let font_pct = self.state.settings_mgr.settings.font_size_percent;
        let scale_mode = self.state.settings_mgr.settings.effective_scale_mode();
        if let Some(ref mut gfx) = self.gfx {
            gfx.apply_scale_mode(font_pct, scale_mode);
            true
        } else {
            false
        }
    }

    fn ensure_noactivate_style(&self) {
        unsafe {
            let cur_ex = get_window_long_ptr(self.hwnd, GWL_EXSTYLE);
            if (cur_ex & (WS_EX_NOACTIVATE.0 as isize)) == 0 {
                set_window_long_ptr(
                    self.hwnd,
                    GWL_EXSTYLE,
                    cur_ex | (WS_EX_NOACTIVATE.0 as isize),
                );
            }
        }
    }

    /// Explicitly activates CopyBox ONLY when the user intentionally focuses a text input
    /// (Search, Scratchpad, AddTag, AddAction, Blacklist) or records a Hotkey, enabling full IME.
    fn activate_for_input(&mut self) {
        self.clear_noactivate_search_mode();
        self.uninstall_noactivate_kb_hook();
        unsafe {
            let cur_ex = get_window_long_ptr(self.hwnd, GWL_EXSTYLE);
            if (cur_ex & (WS_EX_NOACTIVATE.0 as isize)) != 0 {
                set_window_long_ptr(
                    self.hwnd,
                    GWL_EXSTYLE,
                    cur_ex & !(WS_EX_NOACTIVATE.0 as isize),
                );
            }
            if GetForegroundWindow() != self.hwnd {
                let _ = SetForegroundWindow(self.hwnd);
            }
            let _ = SetFocus(self.hwnd);
        }
    }

    /// Returns true when focusing `field` should stay in `WS_EX_NOACTIVATE` focus-preserving search
    /// mode so an external fragile inline editor (File Explorer `F2` rename, Excel/WPS AutoFilter,
    /// Win32 dropdown/popup) is NEVER dismissed by foreground stealing.
    fn should_use_noactivate_search(&self, field: FocusedField) -> bool {
        if !matches!(field, FocusedField::Search | FocusedField::SnippetSearch) {
            return false;
        }
        let fg = unsafe { GetForegroundWindow() };
        if fg.0.is_null() || fg == self.hwnd {
            return false;
        }
        is_foreground_transient_popup(fg)
    }

    fn enter_noactivate_search(&mut self, field: FocusedField) {
        self.state.focused = field;
        self.state.noactivate_search_mode = true;
        self.ensure_noactivate_style();
        self.install_noactivate_kb_hook();
        // In Centered mode with hide_on_deactivate=false, temporarily arm TIMER_CLICK_OUTSIDE so
        // clicking anywhere outside CopyBox immediately releases hook search capture!
        if self.is_centered_mode() && !self.state.settings_mgr.settings.hide_on_deactivate {
            self.prev_mouse_down = unsafe {
                ((GetAsyncKeyState(VK_LBUTTON.0 as i32) | GetAsyncKeyState(VK_RBUTTON.0 as i32))
                    as u16
                    & 0x8000)
                    != 0
            };
            unsafe {
                let _ = SetTimer(self.hwnd, TIMER_CLICK_OUTSIDE, 25, None);
            }
        }
    }

    fn clear_noactivate_search_mode(&mut self) {
        let was = self.state.noactivate_search_mode;
        self.state.noactivate_search_mode = false;
        KB_HOOK_SEARCH_ACTIVE.store(false, Ordering::SeqCst);
        RECORD_HK_ARMED.store(false, Ordering::SeqCst);
        // Preserve `KB_SEARCH_SWALLOWED_UP` briefly so matching KEYUPs arriving 50–120ms later
        // (e.g. Enter/Esc/1~9 release) are cleanly swallowed instead of leaking to Explorer/IME!
        if was && self.is_centered_mode() {
            self.sync_centered_dismiss_guards();
        }
    }

    /// Returns `true` when the CopyBox host window should stay in the Windows Topmost Z-order band:
    /// - Sidebar & Cursor modes: ALWAYS topmost.
    /// - Centered mode: topmost when the user pinned the window (`is_pinned`) OR when the active /
    ///   target external foreground window is itself a `WS_EX_TOPMOST` window (e.g. KeePass master
    ///   password dialog, always-on-top Task Manager, or floating password/2FA dialogs) so CopyBox
    ///   never gets buried underneath the very window the user wants to paste into.
    fn should_keep_window_topmost(&self) -> bool {
        if !self.is_centered_mode() {
            return true;
        }
        if self.state.is_pinned {
            return true;
        }
        let cur_fg = unsafe { GetForegroundWindow() };
        let ext_fg = if !cur_fg.0.is_null()
            && cur_fg != self.hwnd
            && !is_taskbar_window(cur_fg)
            && !is_same_process_hwnd(cur_fg)
        {
            cur_fg
        } else if !self.centered_open_fg.0.is_null()
            && self.centered_open_fg != self.hwnd
            && !is_taskbar_window(self.centered_open_fg)
            && !is_same_process_hwnd(self.centered_open_fg)
        {
            self.centered_open_fg
        } else if !self.state.target_hwnd.0.is_null()
            && self.state.target_hwnd != self.hwnd
            && !is_taskbar_window(self.state.target_hwnd)
            && !is_same_process_hwnd(self.state.target_hwnd)
        {
            self.state.target_hwnd
        } else {
            HWND::default()
        };
        is_hwnd_topmost(ext_fg)
    }

    /// Applies the current topmost policy (`HWND_TOPMOST` vs `HWND_NOTOPMOST`) without stealing
    /// focus, optionally resetting the anti-fight guard and notifying once if Windows UIPI blocks
    /// topmost placement over an elevated (Admin) foreground window.
    fn sync_window_topmost_zorder(&mut self, reset_guard: bool, notify_uipi: bool) {
        let want_topmost = self.should_keep_window_topmost();
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                if want_topmost {
                    HWND_TOPMOST
                } else {
                    HWND_NOTOPMOST
                },
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
        if reset_guard {
            self.last_zorder_fg = 0;
            self.last_zorder_fg_reasserts = 0;
            self.last_zorder_reassert_at = Instant::now();
            self.last_zorder_probe_at = Instant::now() - Duration::from_secs(10);
        }
        if want_topmost && notify_uipi && !self.is_self_test {
            let cur_fg = unsafe { GetForegroundWindow() };
            let target = if !cur_fg.0.is_null()
                && cur_fg != self.hwnd
                && !is_taskbar_window(cur_fg)
                && !is_same_process_hwnd(cur_fg)
            {
                cur_fg
            } else {
                self.state.target_hwnd
            };
            // Only raise UIPI toast when an external window ACTUALLY still sits above us after SetWindowPos!
            if let Some(blocker) = is_external_window_covering(self.hwnd, target) {
                HOST_ABOVE_FOREGROUND.store(false, Ordering::Relaxed);
                self.maybe_notify_topmost_uipi(blocker);
            } else {
                HOST_ABOVE_FOREGROUND.store(true, Ordering::Relaxed);
            }
        }
    }

    fn maybe_notify_topmost_uipi(&mut self, ext_hwnd: HWND) {
        if ext_hwnd.0.is_null() || ext_hwnd == self.hwnd || is_same_process_hwnd(ext_hwnd) {
            return;
        }
        if check_window_uipi_mismatch(ext_hwnd) != UipiMismatch::TargetHigher {
            return;
        }
        let mut pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(ext_hwnd, Some(&mut pid));
        }
        if pid != 0 && pid != self.uipi_topmost_hint_pid {
            self.uipi_topmost_hint_pid = pid;
            let msg = tr(self.state.lang(), "ToastTopmostBlockedByUipi").to_string();
            self.state.set_toast(msg);
            self.invalidate();
        }
    }

    /// Lightweight, zero-flicker anti-fight Z-order guard.
    /// Ensures pinned CopyBox windows (and unpinned windows opened over a `WS_EX_TOPMOST` target
    /// such as KeePass password dialogs) stay strictly above newly activated topmost dialogs
    /// without stealing input focus or entering an infinite Z-order battle.
    fn maybe_reassert_topmost_guard(&mut self) {
        if self.is_self_test
            || !self.visible
            || self.in_modal_dialog
            || popup_menu::is_active()
            || self.window_anim.is_some()
            || unsafe { IsIconic(self.hwnd).as_bool() }
        {
            return;
        }
        if !self.should_keep_window_topmost() {
            // Centered mode auto-demote: if we were temporarily promoted to TOPMOST over KeePass
            // and the user subsequently switched to a normal app while keeping CopyBox open,
            // drop cleanly back to HWND_NOTOPMOST instead of staying stuck permanently on top.
            if self.is_centered_mode() && is_hwnd_topmost(self.hwnd) {
                unsafe {
                    let _ = SetWindowPos(
                        self.hwnd,
                        HWND_NOTOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                }
                self.sync_centered_dismiss_guards();
            }
            return;
        }
        let cur_fg = unsafe { GetForegroundWindow() };
        let cur_fg_raw = cur_fg.0 as isize;
        let self_raw = self.hwnd.0 as isize;
        let cur_is_self_pid = is_same_process_hwnd(cur_fg);
        let cur_is_taskbar = is_taskbar_window(cur_fg);

        // Zero-RPC fast early-exit BEFORE walking GW_HWNDPREV / DwmGetWindowAttribute!
        if cur_fg_raw == 0 || cur_fg_raw == self_raw || cur_is_self_pid || cur_is_taskbar {
            if cur_fg_raw == self_raw || cur_is_self_pid {
                self.last_zorder_fg = cur_fg_raw;
                self.last_zorder_fg_reasserts = 0;
                HOST_ABOVE_FOREGROUND.store(true, Ordering::Relaxed);
            }
            return;
        }

        // When unpinned and auto-hide is active, ONLY guard against the window we were explicitly
        // opened over (e.g. KeePass re-asserting TopMost asynchronously 50ms after we popped up);
        // if the user deliberately switched to a DIFFERENT app, let outside-click / dismiss run!
        let persistent_topmost = if self.is_centered_mode() {
            self.state.is_pinned || !self.state.settings_mgr.settings.hide_on_deactivate
        } else {
            self.state.is_pinned || self.state.overlay != ActiveOverlay::None
        };
        let same_target_fg =
            cur_fg == self.state.target_hwnd || cur_fg == self.centered_open_fg;
        if !persistent_topmost && !same_target_fg {
            return;
        }

        let elapsed_ms = self.last_zorder_reassert_at.elapsed().as_millis();
        if cur_fg_raw == self.last_zorder_fg {
            if self.last_zorder_fg_reasserts >= 2 {
                return;
            }
            if self.last_zorder_fg_reasserts == 1 && elapsed_ms < 150 {
                return;
            }
            // Steady-state probe throttle: cap DWM Z-order scans to <= 4Hz (250ms) when uncovered
            if self.last_zorder_fg_reasserts == 0
                && self.last_zorder_probe_at.elapsed().as_millis() < 250
            {
                return;
            }
        }
        self.last_zorder_probe_at = Instant::now();

        let blocker = is_external_window_covering(self.hwnd, cur_fg);
        HOST_ABOVE_FOREGROUND.store(blocker.is_none(), Ordering::Relaxed);
        let action = eval_topmost_reassert_needed(
            cur_fg_raw,
            self_raw,
            false,
            false,
            blocker.is_some(),
            &mut self.last_zorder_fg,
            &mut self.last_zorder_fg_reasserts,
            elapsed_ms,
        );
        if action == TopmostGuardAction::Reassert {
            self.last_zorder_reassert_at = Instant::now();
            unsafe {
                let _ = SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
            // If an elevated (Admin) window still sits on top due to Windows UIPI, inform once.
            if self.last_zorder_fg_reasserts >= 2 {
                if let Some(still_blocker) = is_external_window_covering(self.hwnd, cur_fg) {
                    HOST_ABOVE_FOREGROUND.store(false, Ordering::Relaxed);
                    self.maybe_notify_topmost_uipi(still_blocker);
                } else {
                    HOST_ABOVE_FOREGROUND.store(true, Ordering::Relaxed);
                }
            } else {
                HOST_ABOVE_FOREGROUND.store(true, Ordering::Relaxed);
            }
        }
    }

    /// Reliably lifts the `WS_EX_NOACTIVATE` Centered window above the active foreground
    /// application (e.g. File Explorer / Browser / Excel / KeePass) without stealing focus.
    /// Plain `SetWindowPos(HWND_TOP, SWP_NOACTIVATE)` is silently placed *behind* the active
    /// foreground window on Windows 10/11; promoting via `HWND_TOPMOST` lifts strictly above all
    /// windows, and we only restore `HWND_NOTOPMOST` when `!should_keep_window_topmost()` (i.e.
    /// unpinned AND the active foreground app is NOT itself a `WS_EX_TOPMOST` window).
    fn raise_centered_above_foreground(&self, x: i32, y: i32, w: i32, h: i32) {
        let keep_topmost = self.should_keep_window_topmost();
        unsafe {
            let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, x, y, w, h, SWP_NOACTIVATE);
            if !keep_topmost {
                let _ = SetWindowPos(
                    self.hwnd,
                    HWND_NOTOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
    }

    /// Synchronizes Centered mode's dual external-dismiss & topmost-guard timers (`WH_MOUSE_LL` +
    /// 25ms `TIMER_CLICK_OUTSIDE` for UIPI clicks, hook-timeout fallback, foreground app switches,
    /// and Z-order topmost re-assertion when pinned or opened over a topmost window).
    fn sync_centered_dismiss_guards(&mut self) {
        if !self.is_centered_mode() {
            return;
        }
        let active_visible = self.visible && !unsafe { IsIconic(self.hwnd).as_bool() };
        let want_hide = active_visible
            && !self.state.is_pinned
            && self.state.settings_mgr.settings.hide_on_deactivate;
        let want_topmost_guard = active_visible && self.should_keep_window_topmost();
        let need_fast_poll = want_hide || (active_visible && self.state.noactivate_search_mode);
        let want_timer = need_fast_poll || want_topmost_guard;
        if want_hide {
            self.install_outside_mouse_hook();
        } else {
            self.uninstall_outside_mouse_hook();
        }
        unsafe {
            if want_timer {
                self.prev_mouse_down = ((GetAsyncKeyState(VK_LBUTTON.0 as i32)
                    | GetAsyncKeyState(VK_RBUTTON.0 as i32))
                    as u16
                    & 0x8000)
                    != 0;
                // Only poll at 40Hz when actively watching outside clicks / no-activate search;
                // drop to low-power 5Hz (200ms) when only guarding Z-order topmost!
                let interval_ms = if need_fast_poll { 25 } else { 200 };
                let _ = SetTimer(self.hwnd, TIMER_CLICK_OUTSIDE, interval_ms, None);
            } else {
                let _ = KillTimer(self.hwnd, TIMER_CLICK_OUTSIDE);
            }
        }
    }

    /// Re-arms Centered mode's timers, hooks, and foreground tracker when restored from the
    /// Windows Taskbar icon (bypassing `show_window_ex`).
    fn on_centered_restored_from_taskbar(&mut self) {
        self.centered_was_minimized = false;
        self.shown_at = Instant::now();
        self.last_zorder_fg = 0;
        self.last_zorder_fg_reasserts = 0;
        self.last_zorder_probe_at = Instant::now() - Duration::from_secs(10);
        let fg = unsafe { GetForegroundWindow() };
        self.centered_open_fg = if !fg.0.is_null() && !is_taskbar_window(fg) {
            fg
        } else {
            HWND::default()
        };
        HOST_ABOVE_FOREGROUND.store(true, Ordering::Relaxed);
        HOST_VISIBLE_FOR_HOOK.store(true, Ordering::Relaxed);
        self.sync_window_topmost_zorder(true, false);
        self.state.memory_text = get_formatted_memory_usage();
        let reset_needs_requery = self.state.settings_mgr.settings.reset_view_on_show
            && self.state.reset_to_default_view();
        if self.db_dirty {
            self.state.reload_all();
            self.db_dirty = false;
        } else if reset_needs_requery {
            self.state.refresh_cards();
        }
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_IDLE_TRIM);
            let _ = KillTimer(self.hwnd, TIMER_DEEP_IDLE_RECLAIM);
            let _ = SetTimer(self.hwnd, TIMER_MEM_REFRESH, 2000, None);
        }
        self.sync_centered_dismiss_guards();
        if fg != self.hwnd {
            self.install_noactivate_kb_hook();
        }
        self.sync_hw_timer();
        self.sync_tray_icon_visibility(false);
    }

    fn focus_field_smart(&mut self, field: FocusedField) {
        if field == FocusedField::None {
            self.clear_noactivate_search_mode();
            self.state.focused = FocusedField::None;
            self.ensure_noactivate_style();
        } else if self.should_use_noactivate_search(field) {
            self.enter_noactivate_search(field);
        } else {
            self.clear_noactivate_search_mode();
            self.state.focused = field;
            self.activate_for_input();
        }
    }

    fn sync_kb_hook(&mut self) {
        let dt_active = DOUBLE_TAP_MODE.load(Ordering::SeqCst) != 0
            && !DOUBLE_TAP_DND_MANUAL.load(Ordering::SeqCst);
        let need_hook = KB_HOOK_ARMED.load(Ordering::SeqCst)
            || RECORD_HK_ARMED.load(Ordering::SeqCst)
            || WIN_V_HOOK_ARMED.load(Ordering::SeqCst)
            || MAIN_HK_HOOK_ARMED.load(Ordering::SeqCst)
            || REG_ALT_MASK_ARMED.load(Ordering::SeqCst)
            || QUEUE_NEXT_HK_ARMED.load(Ordering::SeqCst)
            || EXPANDER_ENABLED.load(Ordering::SeqCst)
            || dt_active
            || has_any_swallowed_vk();
        if need_hook {
            ACTIVE_KB_HOOK_HWND.store(self.hwnd.0 as isize, Ordering::SeqCst);
            if self.kb_hook.is_some() {
                return;
            }
            unsafe {
                let hmod: windows::Win32::Foundation::HINSTANCE = GetModuleHandleW(None)
                    .map(Into::into)
                    .unwrap_or_default();
                if let Ok(hh) =
                    SetWindowsHookExW(WH_KEYBOARD_LL, Some(low_level_keyboard_proc), hmod, 0)
                {
                    self.kb_hook = Some(hh);
                }
            }
        } else {
            ACTIVE_KB_HOOK_HWND.store(0, Ordering::SeqCst);
            clear_all_swallowed_vks();
            if let Some(hh) = self.kb_hook.take() {
                unsafe {
                    let _ = UnhookWindowsHookEx(hh);
                }
            }
        }
    }

    fn sync_text_expander_cache(&mut self) {
        let s = &self.state.settings_mgr.settings;
        let all_snips = self.state.db.get_all_snippets().unwrap_or_default();
        let aliases: Vec<(i64, String)> = all_snips
            .into_iter()
            .filter(|sn| !sn.is_image() && !sn.is_file() && !sn.shortcut_alias.trim().is_empty())
            .map(|sn| (sn.id, sn.shortcut_alias))
            .collect();
        let enabled = s.enable_text_expander && !aliases.is_empty();
        if let Ok(mut rt) = expander_runtime().lock() {
            rt.prefix = if s.text_expander_prefix.trim().is_empty() {
                ";;".to_string()
            } else {
                s.text_expander_prefix.trim().to_string()
            };
            rt.aliases = aliases;
            if !enabled {
                rt.buffer.clear();
            }
        }
        EXPANDER_ENABLED.store(enabled, Ordering::SeqCst);
        self.sync_kb_hook();
    }

    fn sync_burn_timer(&self) {
        unsafe {
            if self.has_pending_burns {
                let _ = SetTimer(self.hwnd, TIMER_BURN_CHECK, 15_000, None);
            } else {
                let _ = KillTimer(self.hwnd, TIMER_BURN_CHECK);
            }
        }
    }

    fn execute_text_expander_trigger(&mut self, snippet_id: i64, backspaces: usize) {
        let orig_fg = unsafe { GetForegroundWindow() };
        let (_app, proc_name) = get_foreground_window_info();
        if is_process_blacklisted(&proc_name, &self.state.settings_mgr.settings) {
            return;
        }
        let Some(snip) = self
            .state
            .db
            .get_snippet_by_id(snippet_id)
            .ok()
            .flatten()
        else {
            return;
        };
        if snip.is_queue_group() {
            erase_trigger_text_at_caret(
                backspaces,
                if orig_fg.0.is_null() {
                    None
                } else {
                    Some(orig_fg)
                },
            );
            self.load_queue_group_snippet(&snip);
            return;
        }
        if snip.is_image() || snip.is_file() {
            return;
        }
        let synth = snip.to_clipboard_item();
        let had_prompts = has_input_prompts(&synth.content);
        let Some(inputs) = self.resolve_template_inputs(&synth) else {
            return;
        };
        let prior = get_clipboard_text();
        let exp = expand_macros_with_cursor(
            &snip.content,
            prior.as_deref(),
            inputs.as_ref(),
            self.state.lang(),
        );
        // Check UIPI elevation mismatch: never silently fail SendInput onto an Admin target!
        if !orig_fg.0.is_null()
            && matches!(check_window_uipi_mismatch(orig_fg), UipiMismatch::TargetHigher)
        {
            self.state.clip_guard.suppress_internal(1200);
            if set_clipboard_text(&exp.text) {
                let _ = self.state.db.increment_snippet_use_count(snippet_id);
                play_copy_cue(&self.state.settings_mgr.settings);
                let lang = self.state.lang().to_string();
                let msg = tr(&lang, "ToastExpanderUipiFallback").to_string();
                self.show_queue_hud(HudTone::Warn, "UIPI", &msg, "", 2400);
                if self.visible {
                    self.state.set_toast(msg);
                    self.invalidate();
                }
            }
            self.state.refresh_snippets();
            return;
        }

        let _ = self.state.db.increment_snippet_use_count(snippet_id);
        let restore_fg = if had_prompts && !orig_fg.0.is_null() {
            Some(orig_fg)
        } else {
            None
        };
        expand_text_inline_at_caret_for_hwnd(
            backspaces,
            exp.text,
            exp.cursor_back_steps,
            self.state.settings_mgr.settings.clone(),
            self.state.clip_guard.clone(),
            restore_fg,
        );
        self.state.refresh_snippets();
    }

    fn run_burn_expired_check(&mut self) {
        let burned = self
            .state
            .db
            .purge_expired_items_detailed()
            .unwrap_or_default();
        self.has_pending_burns = self.state.db.has_pending_burn_items();
        self.sync_burn_timer();
        if burned.is_empty() {
            return;
        }

        // Scrub every in-memory copy of burned secrets (paste queue + history, multi-select,
        // external batch, revealed masks, file modes, active edit/rename/QR/preview popups)!
        let mut queue_touched = false;
        let mut overlay_closed = false;
        for (bid, bcontent) in &burned {
            if self.state.paste_queue.contains_card_id(*bid) {
                queue_touched = true;
            }
            self.state.paste_queue.remove_by_card_id(*bid);
            self.state.selected_card_ids.retain(|id| id != bid);
            self.state.external_batch_items.retain(|it| it.id != *bid);
            self.state.revealed_masks.remove(bid);
            self.state.file_card_modes.remove(bid);
            close_pin_windows_for_card(*bid);
            if self.pending_preview_card_id == Some(*bid) {
                self.cancel_hover_preview();
            }
            if self.state.overlay == ActiveOverlay::EditCard && self.state.edit_card_id == Some(*bid)
            {
                self.state.overlay = ActiveOverlay::None;
                self.state.focused = FocusedField::None;
                self.state.edit_card_id = None;
                self.state.edit_body_input.set_text("");
                self.state.edit_summary_input.clear();
                overlay_closed = true;
            }
            if self.state.overlay == ActiveOverlay::RenameCard
                && self.state.rename_card_id == Some(*bid)
            {
                self.state.overlay = ActiveOverlay::None;
                self.state.focused = FocusedField::None;
                self.state.rename_card_id = None;
                self.state.rename_card_input.clear();
                overlay_closed = true;
            }
            if self.state.overlay == ActiveOverlay::CardQrCode
                && (self.state.qr_source_card_id == Some(*bid) || self.state.qr_text == *bcontent)
            {
                self.state.overlay = ActiveOverlay::None;
                self.state.focused = FocusedField::None;
                self.state.qr_source_card_id = None;
                self.state.qr_matrix = None;
                self.state.qr_text.clear();
                overlay_closed = true;
            }
        }
        if queue_touched {
            self.refresh_persistent_queue_hud();
        }
        if overlay_closed {
            self.ensure_noactivate_style();
        }

        // Also wipe OS system clipboard if the expired secret is still currently held there!
        if let Some(cur_clip) = get_clipboard_text() {
            if burned.iter().any(|(_, b)| b == &cur_clip) {
                self.state.clip_guard.suppress_internal(1000);
                let _ = clear_system_clipboard();
            }
        }
        let lang = self.state.lang().to_string();
        if self.visible && !self.in_modal_dialog {
            self.state.reload_all();
            self.state
                .set_toast(tr_fmt1(&lang, "ToastBurnedSensitive", burned.len()));
            self.invalidate();
        } else {
            self.db_dirty = true;
        }
    }

    fn sync_noactivate_kb_flags(&self) {
        let sticky = !self.state.picking_cursor_custom_pos
            && (self.state.is_pinned
                || (self.is_centered_mode()
                    && !self.state.settings_mgr.settings.hide_on_deactivate));
        let multi = self.state.multi_select_mode || !self.state.selected_card_ids.is_empty();
        let search_active = self.state.noactivate_search_mode
            && self.visible
            && !self.in_modal_dialog
            && self.state.overlay == ActiveOverlay::None
            && matches!(
                self.state.focused,
                FocusedField::Search | FocusedField::SnippetSearch
            );
        KB_HOOK_STICKY.store(sticky, Ordering::Relaxed);
        KB_HOOK_MULTI_SELECT.store(multi, Ordering::Relaxed);
        KB_HOOK_SEARCH_ACTIVE.store(search_active, Ordering::SeqCst);
        KB_HOOK_WIDE_GRID.store(self.effective_card_grid_cols() > 1, Ordering::Relaxed);
        // Never allow stale `KB_HOOK_ARMED` to swallow external app shortcuts while a modal
        // overlay or compact Settings/Hotkeys view is open!
        if !self.can_arm_noactivate_kb_hook() {
            KB_HOOK_ARMED.store(false, Ordering::SeqCst);
        }
    }

    fn sync_noactivate_kb_hook_policy(&mut self) {
        if !self.can_arm_noactivate_kb_hook() {
            self.uninstall_noactivate_kb_hook();
        } else if self.is_effectively_visible() {
            let fg = unsafe { GetForegroundWindow() };
            if fg != self.hwnd && !is_same_process_hwnd(fg) {
                self.install_noactivate_kb_hook();
            } else {
                self.sync_noactivate_kb_flags();
            }
        }
    }

    fn can_arm_noactivate_kb_hook(&self) -> bool {
        should_arm_noactivate_kb_hook(
            self.in_modal_dialog,
            self.state.overlay,
            self.state.sidebar_view,
            self.uses_compact_layout(),
        )
    }

    fn install_noactivate_kb_hook(&mut self) {
        if !self.can_arm_noactivate_kb_hook() {
            self.uninstall_noactivate_kb_hook();
            return;
        }
        self.sync_noactivate_kb_flags();
        KB_HOOK_ARMED.store(true, Ordering::SeqCst);
        self.sync_kb_hook();
        self.update_tray_tooltip();
    }

    fn uninstall_noactivate_kb_hook(&mut self) {
        self.state.noactivate_search_mode = false;
        KB_HOOK_ARMED.store(false, Ordering::SeqCst);
        KB_HOOK_MULTI_SELECT.store(false, Ordering::Relaxed);
        KB_HOOK_FROM_HOTKEY.store(false, Ordering::Relaxed);
        KB_HOOK_SEARCH_ACTIVE.store(false, Ordering::SeqCst);
        RECORD_HK_ARMED.store(false, Ordering::SeqCst);
        self.sync_kb_hook();
        self.update_tray_tooltip();
    }

    fn uninstall_all_kb_hooks(&mut self) {
        self.state.noactivate_search_mode = false;
        KB_HOOK_ARMED.store(false, Ordering::SeqCst);
        KB_HOOK_STICKY.store(false, Ordering::Relaxed);
        KB_HOOK_MULTI_SELECT.store(false, Ordering::Relaxed);
        KB_HOOK_FROM_HOTKEY.store(false, Ordering::Relaxed);
        KB_HOOK_SEARCH_ACTIVE.store(false, Ordering::SeqCst);
        RECORD_HK_ARMED.store(false, Ordering::SeqCst);
        clear_all_swallowed_vks();
        WIN_V_HOOK_ARMED.store(false, Ordering::SeqCst);
        WIN_V_HELD.store(false, Ordering::SeqCst);
        WIN_V_SUPPRESS_START.store(false, Ordering::SeqCst);
        MAIN_HK_HOOK_ARMED.store(false, Ordering::SeqCst);
        MAIN_HK_HELD.store(false, Ordering::SeqCst);
        REG_ALT_MASK_ARMED.store(false, Ordering::SeqCst);
        REG_ALT_MASK_SENT.store(false, Ordering::SeqCst);
        QUEUE_NEXT_HK_ARMED.store(false, Ordering::SeqCst);
        QUEUE_NEXT_ACTIVE.store(false, Ordering::SeqCst);
        QUEUE_NEXT_HOLD_SWALLOW_UP.store(false, Ordering::SeqCst);
        EXPANDER_ENABLED.store(false, Ordering::SeqCst);
        DOUBLE_TAP_MODE.store(0, Ordering::SeqCst);
        if let Ok(mut dt) = double_tap_state().lock() {
            dt.reset();
        }
        self.sync_kb_hook();
        self.update_tray_tooltip();
    }

    fn handle_noactivate_search_key(&mut self, vk: u16, ctrl: bool, shift: bool, caps: bool) {
        if !self.state.noactivate_search_mode
            || !matches!(
                self.state.focused,
                FocusedField::Search | FocusedField::SnippetSearch
            )
            || self.state.overlay != ActiveOverlay::None
        {
            self.clear_noactivate_search_mode();
            return;
        }

        if vk == VK_ESCAPE.0 && !ctrl {
            self.cancel_hover_preview();
            if self.state.focused == FocusedField::SnippetSearch
                && !self.state.snippet_search_input.text.is_empty()
            {
                self.dispatch_action(UiAction::ClearSnippetSearch, 0.0);
            } else if self.state.focused == FocusedField::Search
                && !self.state.search_input.text.is_empty()
            {
                self.dispatch_action(UiAction::ClearSearch, 0.0);
            } else if self.uses_minimal_layout() && self.state.minimal_search_open {
                self.state.minimal_search_open = false;
                self.state.focused = FocusedField::None;
                self.clear_noactivate_search_mode();
                self.invalidate();
            } else {
                self.dismiss_window(true);
            }
            return;
        }

        if ctrl {
            if vk == b'F' as u16 || vk == b'A' as u16 {
                if let Some(f) = self.state.active_text_field_mut() {
                    f.select_all();
                    self.invalidate();
                }
                return;
            }
            if vk == b'C' as u16 {
                let to_copy = self.state.active_text_field_mut().and_then(|f| {
                    let s = f.selected_text().unwrap_or(f.text.as_str());
                    if s.is_empty() {
                        None
                    } else {
                        Some(s.to_string())
                    }
                });
                if let Some(text) = to_copy {
                    self.state.clip_guard.suppress_internal(800);
                    if set_clipboard_text(&text) {
                        play_copy_cue(&self.state.settings_mgr.settings);
                        let lang = self.state.lang().to_string();
                        self.state.set_toast(tr(&lang, "ToastCopied"));
                        self.invalidate();
                    }
                }
                return;
            }
            if vk == b'X' as u16 {
                let cut_text = self.state.active_text_field_mut().and_then(|f| {
                    let sel = f.selected_text()?.to_string();
                    f.delete_selection();
                    Some(sel)
                });
                if let Some(text) = cut_text {
                    self.state.clip_guard.suppress_internal(800);
                    let _ = set_clipboard_text(&text);
                    play_copy_cue(&self.state.settings_mgr.settings);
                    self.on_text_changed();
                }
                return;
            }
            if vk == VK_V.0 {
                if let Some(clip) = get_clipboard_text() {
                    let ins = clip.replace(['\r', '\n'], " ");
                    if let Some(f) = self.state.active_text_field_mut() {
                        f.insert_str(&ins);
                    }
                    self.on_text_changed();
                }
                return;
            }
            return;
        }

        if vk == VK_RETURN.0 {
            let field = self.state.focused;
            self.clear_noactivate_search_mode();
            self.state.focused = FocusedField::None;
            match field {
                FocusedField::Search => {
                    if let Some(it) = self.state.cards.get(self.state.selected_index).cloned() {
                        self.paste_item(&it, shift);
                    } else if let Some(sn) = self.state.linked_snippet_hits.first().cloned() {
                        self.paste_snippet_by_id_ex(sn.id, shift);
                    }
                }
                FocusedField::SnippetSearch => {
                    self.paste_snippets_nav_idx(self.state.snippet_selected_idx, shift);
                }
                _ => {}
            }
            return;
        }

        if vk == VK_UP.0 || vk == VK_DOWN.0 {
            if self.state.focused == FocusedField::SnippetSearch {
                let _ = self.move_snippets_nav_selection(vk);
            } else if self.state.focused == FocusedField::Search {
                let n = self.state.cards.len();
                if n > 0 {
                    let cols = if self.uses_compact_layout() {
                        1
                    } else {
                        self.state.wide_cols.max(1)
                    };
                    if vk == VK_DOWN.0 {
                        self.state.selected_index = (self.state.selected_index + cols).min(n - 1);
                    } else {
                        self.state.selected_index = self.state.selected_index.saturating_sub(cols);
                    }
                    self.scroll_selected_card_into_view(cols);
                    self.invalidate();
                }
            }
            return;
        }

        if let Some(f) = self.state.active_text_field_mut() {
            let mut edited = false;
            if vk == VK_BACK.0 {
                edited = f.backspace();
            } else if vk == VK_DELETE.0 {
                edited = f.delete();
            } else if vk == VK_LEFT.0 {
                f.move_left_ext(shift);
            } else if vk == VK_RIGHT.0 {
                f.move_right_ext(shift);
            } else if vk == VK_HOME.0 {
                f.move_home_ext(shift);
            } else if vk == VK_END.0 {
                f.move_end_ext(shift);
            } else if let Some(ch) = vk_to_noactivate_search_char(vk, shift, caps) {
                f.insert_char(ch);
                edited = true;
            }
            if edited {
                self.on_text_changed();
            } else {
                self.invalidate();
            }
        }
    }

    fn handle_noactivate_key(&mut self, vk: u16, mods: isize) {
        if !self.visible || self.in_modal_dialog || unsafe { IsIconic(self.hwnd).as_bool() } {
            return;
        }
        self.snap_open_anim_if_active();
        let ctrl = (mods & 1) != 0;
        let shift = (mods & 4) != 0;
        let caps = (mods & NOACT_MOD_CAPS) != 0;
        if self.state.picking_cursor_custom_pos {
            if vk == VK_RETURN.0 && !ctrl {
                self.confirm_pick_cursor_custom_pos();
            } else if vk == VK_ESCAPE.0 && !ctrl {
                self.cancel_pick_cursor_custom_pos();
            }
            return;
        }
        if (mods & NOACT_MOD_SEARCH) != 0 {
            self.handle_noactivate_search_key(vk, ctrl, shift, caps);
            return;
        }

        if vk == VK_ESCAPE.0 {
            if self.active_middle_scroll.is_some() {
                self.stop_middle_autoscroll();
                return;
            }
            if self
                .suppress_esc_until
                .take()
                .is_some_and(|t| Instant::now() < t)
            {
                return;
            }
            if self.alt_drag_paste.is_some() {
                unsafe {
                    let _ = ReleaseCapture();
                }
                self.cancel_alt_drag_paste(true);
                return;
            }
            self.cancel_hover_preview();
            let in_settings = (self.uses_compact_layout()
                && self.state.sidebar_view == SidebarView::Settings)
                || self.state.overlay == ActiveOverlay::CenteredSettings;
            if in_settings && !self.state.settings_search_input.text.is_empty() {
                self.dispatch_action(UiAction::ClearSettingsSearch, 0.0);
                return;
            }
            if self.state.overlay == ActiveOverlay::CenteredHotkeys {
                self.dispatch_action(UiAction::CloseHotkeysView, 0.0);
            } else if self.state.overlay != ActiveOverlay::None {
                self.dispatch_action(UiAction::OverlayCancel, 0.0);
            } else if self.uses_compact_layout() && self.state.sidebar_view == SidebarView::Hotkeys
            {
                self.dispatch_action(UiAction::CloseHotkeysView, 0.0);
            } else if self.uses_compact_layout() && self.state.sidebar_view == SidebarView::Settings
            {
                self.dispatch_action(UiAction::CloseSettings, 0.0);
            } else if self.state.multi_select_mode || !self.state.selected_card_ids.is_empty() {
                self.state.clear_multi_select();
                self.invalidate();
            } else if self.state.sidebar_view == SidebarView::Snippets
                && !self.state.snippet_search_input.text.is_empty()
            {
                self.dispatch_action(UiAction::ClearSnippetSearch, 0.0);
            } else if self.state.sidebar_view == SidebarView::Clipboard
                && !self.state.search_input.text.is_empty()
            {
                self.dispatch_action(UiAction::ClearSearch, 0.0);
            } else if self.uses_minimal_layout() && self.state.minimal_search_open {
                self.state.minimal_search_open = false;
                self.state.focused = FocusedField::None;
                self.clear_noactivate_search_mode();
                self.invalidate();
            } else {
                self.dismiss_window(true);
            }
            return;
        }

        // Never leak list keys or Ctrl+F into modal editors/popups (only allow Ctrl+F in None / CenteredSettings)
        if self.state.overlay != ActiveOverlay::None {
            if ctrl && vk == b'F' as u16 && self.state.overlay == ActiveOverlay::CenteredSettings {
                self.focus_field_smart(FocusedField::SettingsSearch);
                self.invalidate();
            }
            return;
        }

        if ctrl && vk == b'F' as u16 {
            let in_settings =
                self.uses_compact_layout() && self.state.sidebar_view == SidebarView::Settings;
            let target_field = if in_settings {
                FocusedField::SettingsSearch
            } else if self.state.sidebar_view == SidebarView::Snippets {
                FocusedField::SnippetSearch
            } else {
                if self.state.sidebar_view != SidebarView::Clipboard {
                    self.state.sidebar_view = SidebarView::Clipboard;
                }
                if self.uses_minimal_layout() {
                    self.state.minimal_search_open = true;
                }
                FocusedField::Search
            };
            self.focus_field_smart(target_field);
            self.invalidate();
            return;
        }

        // Route NOACTIVATE keyboard flow cleanly for Snippets view (BOTH Compact & Wide!)
        if self.state.sidebar_view == SidebarView::Snippets {
            if vk == VK_DELETE.0 {
                let _ = self.execute_in_app_hotkey(HotkeyAction::InAppDelete);
                return;
            }
            if ctrl && vk == b'C' as u16 {
                let _ = self.execute_in_app_hotkey(HotkeyAction::InAppCopy);
                return;
            }
            if ctrl && vk == b'N' as u16 {
                self.dispatch_action(UiAction::OpenNewSnippetOverlay, 0.0);
                return;
            }
            if !ctrl && !shift && vk == b'P' as u16 {
                let _ = self.execute_in_app_hotkey(HotkeyAction::InAppPin);
                return;
            }
            if !ctrl && !shift && vk == b'S' as u16 {
                let _ = self.execute_in_app_hotkey(HotkeyAction::InAppPinScreen);
                return;
            }
            if vk == VK_F2.0 {
                let _ = self.execute_in_app_hotkey(HotkeyAction::InAppEditCard);
                return;
            }
            if self.move_snippets_nav_selection(vk) {
                return;
            }
            if vk == VK_RETURN.0 {
                self.paste_snippets_nav_idx(self.state.snippet_selected_idx, shift);
                return;
            }
            if (b'1' as u16..=b'9' as u16).contains(&vk) && !ctrl {
                let idx = (vk - b'1' as u16) as usize;
                self.paste_snippets_nav_idx(idx, shift);
            }
            return;
        }

        // Strictly only run clipboard list navigation/paste on the Clipboard tab (NEVER leak behind Actions/Settings!)
        if self.state.sidebar_view != SidebarView::Clipboard {
            return;
        }

        if ctrl && vk == b'A' as u16 {
            let _ = self.execute_in_app_hotkey(HotkeyAction::InAppSelectAll);
            self.sync_noactivate_kb_flags();
            return;
        }
        if vk == VK_DELETE.0 {
            // Handle both Delete and Shift+Delete safely inside CopyBox (NEVER leak to Desktop!)
            let _ = self.execute_in_app_hotkey(HotkeyAction::InAppDelete);
            self.sync_noactivate_kb_flags();
            return;
        }
        if ctrl && vk == b'C' as u16 {
            let _ = self.execute_in_app_hotkey(HotkeyAction::InAppCopy);
            return;
        }
        if ctrl && vk == b'X' as u16 {
            // Safely swallow Ctrl+X while CopyBox is active so Desktop/Explorer files are NEVER cut!
            return;
        }
        if ctrl && vk == b'M' as u16 {
            let _ = self.execute_in_app_hotkey(HotkeyAction::InAppToggleMulti);
            self.sync_noactivate_kb_flags();
            return;
        }
        if !ctrl && !shift && vk == b'P' as u16 {
            let _ = self.execute_in_app_hotkey(HotkeyAction::InAppPin);
            return;
        }
        if !ctrl && !shift && vk == b'S' as u16 {
            let _ = self.execute_in_app_hotkey(HotkeyAction::InAppPinScreen);
            return;
        }
        if ctrl && !shift && vk == b'Z' as u16 {
            if self.state.undo_delete.is_some() {
                self.undo_last_delete();
            }
            return;
        }

        let n = self.state.cards.len();
        if n == 0 {
            return;
        }
        let cols = self.effective_card_grid_cols();
        let page_items = ((self.state.list_viewport.h / 56.0).round().max(3.0) as usize) * cols;
        if vk == VK_DOWN.0 {
            self.state.selected_index = (self.state.selected_index + cols).min(n - 1);
            self.scroll_selected_card_into_view(cols);
            self.invalidate();
        } else if vk == VK_UP.0 {
            self.state.selected_index = self.state.selected_index.saturating_sub(cols);
            self.scroll_selected_card_into_view(cols);
            self.invalidate();
        } else if vk == VK_RIGHT.0 && cols > 1 {
            self.state.selected_index = (self.state.selected_index + 1).min(n - 1);
            self.scroll_selected_card_into_view(cols);
            self.invalidate();
        } else if vk == VK_LEFT.0 && cols > 1 {
            self.state.selected_index = self.state.selected_index.saturating_sub(1);
            self.scroll_selected_card_into_view(cols);
            self.invalidate();
        } else if vk == VK_NEXT.0 && !ctrl && !shift {
            self.state.selected_index = (self.state.selected_index + page_items).min(n - 1);
            self.scroll_selected_card_into_view(cols);
            self.invalidate();
        } else if vk == VK_PRIOR.0 && !ctrl && !shift {
            self.state.selected_index = self.state.selected_index.saturating_sub(page_items);
            self.scroll_selected_card_into_view(cols);
            self.invalidate();
        } else if vk == VK_HOME.0 && !ctrl && !shift {
            self.state.selected_index = 0;
            self.scroll_selected_card_into_view(cols);
            self.invalidate();
        } else if vk == VK_END.0 && !ctrl && !shift {
            self.state.selected_index = n - 1;
            self.scroll_selected_card_into_view(cols);
            self.invalidate();
        } else if vk == VK_RETURN.0 {
            if !self.state.selected_card_ids.is_empty() {
                self.dispatch_action(UiAction::MultiPasteMerged, 0.0);
            } else if let Some(it) = self.state.cards.get(self.state.selected_index).cloned() {
                self.paste_item(&it, shift);
            }
        } else if vk == VK_F2.0 {
            if let Some(it) = self.state.cards.get(self.state.selected_index).cloned() {
                if !it.is_image() && !it.is_file() {
                    self.open_card_editor(&it);
                } else {
                    self.open_card_rename_dialog(&it);
                }
            }
        } else if (b'1' as u16..=b'9' as u16).contains(&vk) {
            let idx = (vk - b'1' as u16) as usize;
            if let Some(it) = self.state.cards.get(idx).cloned() {
                self.paste_item(&it, shift);
            }
        }
    }

    fn scroll_selected_card_into_view(&mut self, cols: usize) {
        let idx = self.state.selected_index;
        let vp_h = self.state.list_viewport.h.max(120.0);
        let (item_top, item_h) = if self.uses_minimal_layout() {
            if cols > 1 && self.state.minimal_grid_cols == cols {
                let row = idx / cols;
                if let (Some(&t), Some(&h)) = (
                    self.state.minimal_grid_row_offsets.get(row),
                    self.state.minimal_grid_row_heights.get(row),
                ) {
                    (t, h)
                } else {
                    let pitch = 52.0;
                    (row as f32 * pitch, pitch)
                }
            } else if let (Some(&t), Some(&h)) = (
                self.state.minimal_row_offsets.get(idx),
                self.state.minimal_row_heights.get(idx),
            ) {
                (t, h)
            } else {
                let pitch = 52.0;
                (idx as f32 * pitch, pitch)
            }
        } else if self.uses_compact_layout() {
            if let (Some(&t), Some(&h)) = (
                self.state.sidebar_card_offsets.get(idx),
                self.state.sidebar_card_heights.get(idx),
            ) {
                (t, h)
            } else {
                let pitch = if self.state.settings_mgr.settings.is_single_line_mode() {
                    38.0
                } else {
                    76.0
                };
                (idx as f32 * pitch, pitch)
            }
        } else {
            let row = idx / cols.max(1);
            if let (Some(&t), Some(&h)) = (
                self.state.wide_row_offsets.get(row),
                self.state.wide_row_heights.get(row),
            ) {
                (t, h)
            } else {
                let pitch = if self.state.settings_mgr.settings.is_single_line_mode() {
                    40.0
                } else {
                    84.0
                };
                (row as f32 * pitch, pitch)
            }
        };
        let item_bot = item_top + item_h + 6.0;
        if item_top < self.state.list_scroll_y {
            self.state.list_scroll_y = item_top.clamp(0.0, self.state.list_max_scroll);
        } else if item_bot > self.state.list_scroll_y + vp_h {
            self.state.list_scroll_y =
                (item_bot - vp_h).clamp(0.0, self.state.list_max_scroll);
        }
    }

    fn show_window(&mut self, open_settings: bool) {
        self.show_window_ex(open_settings, false);
    }

    fn show_window_ex(&mut self, open_settings: bool, arm_kb_nav: bool) {
        // Always cancel any stale drag/resize/close animation before presenting so show NEVER stalls!
        self.window_anim = None;
        stop_vsync_anim_pacer(self.hwnd);
        self.state.picking_cursor_return_settings = false;
        self.cancel_pick_cursor_custom_pos();
        self.finish_active_resize(false);
        self.finish_window_move(true);
        self.finish_scrollbar_drag(true);
        self.cancel_alt_drag_paste(false);
        self.drag_candidate = None;
        self.snippet_drag_candidate = None;
        self.pending_snippet_click = None;
        self.pending_multi_toggle = None;
        self.pending_single_click_paste = None;
        self.pending_dblclk_paste = None;
        self.pending_vv_erase = None;
        self.in_modal_dialog = false;
        self.suppress_next_rbutton_up = false;
        popup_menu::clear_suppressed_outside_click();
        DOUBLE_TAP_HIDING_ANIM.store(false, Ordering::SeqCst);

        let was_visible = self.visible
            && unsafe { IsWindowVisible(self.hwnd).as_bool() && !IsIconic(self.hwnd).as_bool() };

        let fg = record_foreground_window();
        if !fg.0.is_null() && fg != self.hwnd {
            self.state.target_hwnd = fg;
        }
        self.last_zorder_fg = 0;
        self.last_zorder_fg_reasserts = 0;
        self.last_zorder_reassert_at = Instant::now();
        self.last_zorder_probe_at = Instant::now() - Duration::from_secs(10);
        // Issue #31: Reset to default All-Clipboard list at top strictly when transitioning
        // from hidden -> visible (never disrupts navigation while already open or opening Settings).
        let reset_needs_requery = !was_visible
            && !open_settings
            && self.state.settings_mgr.settings.reset_view_on_show
            && self.state.reset_to_default_view();
        if self.db_dirty {
            self.state.reload_all();
            self.db_dirty = false;
        } else if reset_needs_requery {
            self.state.refresh_cards();
        }
        self.state.memory_text = get_formatted_memory_usage();

        if open_settings {
            self.state.refresh_storage_usage();
            self.state.refresh_startup_diagnostics();
            if matches!(
                self.state.overlay,
                ActiveOverlay::ManageCategories | ActiveOverlay::ManageToolbarButtons
            ) {
                self.state.overlay = ActiveOverlay::None;
                self.exit_search_and_focus();
            }
            if self.uses_compact_layout() {
                self.state.sidebar_view = SidebarView::Settings;
            } else {
                self.state.overlay = ActiveOverlay::CenteredSettings;
            }
        }

        let want_mode = self.window_mode();
        if self.styled_mode != want_mode
            || (want_mode == HostWindowMode::Centered
                && self.styled_centered_taskbar
                    != self.state.settings_mgr.settings.centered_show_in_taskbar)
        {
            self.sync_window_mode_styles(false);
        }

        if want_mode == HostWindowMode::Sidebar && !self.visible {
            let strat = self.state.settings_mgr.settings.monitor_strategy.clone();
            let mon = get_target_monitor_bounds(&strat);
            self.resolve_dock_left_for_cursor(&mon);
        }

        let (mon, off_x, target_x, y, w, h) = self.compute_target_geometry();
        if self.chrome_dirty {
            self.apply_visual_chrome();
            self.sync_edge_poll_timer();
        }
        let fg_is_transient_popup = is_foreground_transient_popup(fg);
        self.clear_noactivate_search_mode();
        let auto_search_eligible = !open_settings
            && self.state.settings_mgr.settings.auto_focus_search_on_open
            && self.state.overlay == ActiveOverlay::None
            && matches!(
                self.state.sidebar_view,
                SidebarView::Clipboard | SidebarView::Snippets
            );
        let auto_search_field = if self.state.sidebar_view == SidebarView::Snippets {
            FocusedField::SnippetSearch
        } else {
            FocusedField::Search
        };
        // Normal foreground -> full activation with Chinese IME;
        // Fragile transient popup (Explorer F2 rename / Excel AutoFilter) -> stay WS_EX_NOACTIVATE
        // and arm focus-preserving keyboard-hook search so the external popup NEVER closes!
        let want_auto_focus = auto_search_eligible && !fg_is_transient_popup;
        let want_noactivate_auto_search = auto_search_eligible && fg_is_transient_popup;
        if want_auto_focus {
            if self.uses_minimal_layout() && auto_search_field == FocusedField::Search {
                self.state.minimal_search_open = true;
            }
            self.state.focused = auto_search_field;
        } else if want_noactivate_auto_search {
            if self.uses_minimal_layout() && auto_search_field == FocusedField::Search {
                self.state.minimal_search_open = true;
            }
            self.state.focused = auto_search_field;
            self.state.noactivate_search_mode = true;
        }
        self.ensure_noactivate_style();

        let anim_enabled = self.state.settings_mgr.settings.enable_window_animations;
        let exact_sz = Some((w.max(1) as u32, h.max(1) as u32));
        // Update `centered_open_fg` BEFORE `raise_centered_above_foreground` so `should_keep_window_topmost()`
        // inspects the fresh foreground window (e.g. KeePass) rather than a stale previous HWND!
        self.centered_open_fg = if want_auto_focus {
            self.hwnd
        } else if !fg.0.is_null() && fg != self.hwnd && !is_taskbar_window(fg) {
            fg
        } else {
            HWND::default()
        };
        HOST_ABOVE_FOREGROUND.store(true, Ordering::Relaxed);
        HOST_VISIBLE_FOR_HOOK.store(true, Ordering::Relaxed);

        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_IDLE_TRIM);
            let _ = KillTimer(self.hwnd, TIMER_DEEP_IDLE_RECLAIM);
            match want_mode {
                HostWindowMode::Sidebar => {
                    let is_top_dock = self.is_sidebar_top_dock();
                    let off_y = if is_top_dock {
                        mon.work_rect.top - h
                    } else {
                        y
                    };
                    let off_rect = RECT {
                        left: off_x,
                        top: off_y,
                        right: off_x + w,
                        bottom: off_y + h,
                    };
                    // Multi-monitor internal seam guard (Issue #19): if off_rect falls inside an
                    // adjacent display (horizontal OR vertical stack), NEVER slide across the bezel!
                    // Stay strictly inside `mon` and fade smoothly in-place at `(target_x, y)`.
                    let crosses_other_monitor =
                        does_rect_intersect_other_monitor(off_rect, mon.monitor_rect);
                    if !was_visible && anim_enabled && !crosses_other_monitor {
                        // Place off-screen at final size & pre-render full Direct2D frame BEFORE sliding;
                        // SW_SHOWNOACTIVATE guarantees the active foreground app NEVER loses focus!
                        let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, off_x, off_y, w, h, SWP_NOACTIVATE);
                        if self.uses_layered_surface() {
                            self.paint_with_opts(Some(POINT { x: off_x, y: off_y }), exact_sz, 255, false);
                            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                        } else {
                            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                            self.paint();
                        }
                        let _ = ValidateRect(self.hwnd, None);

                        self.window_anim = Some(WindowAnim::SidebarSlide {
                            start_x: off_x,
                            target_x,
                            start_y: off_y,
                            target_y: y,
                            started_at: Instant::now(),
                            duration_ms: 145.0,
                            hide_on_finish: false,
                        });
                        self.anim_gen = start_vsync_anim_pacer(self.hwnd);
                    } else if !was_visible
                        && anim_enabled
                        && crosses_other_monitor
                        && self.uses_layered_surface()
                    {
                        self.window_anim = None;
                        stop_vsync_anim_pacer(self.hwnd);
                        let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, target_x, y, w, h, SWP_NOACTIVATE);
                        self.paint_with_opts(Some(POINT { x: target_x, y }), exact_sz, 24, false);
                        let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                        let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, target_x, y, w, h, SWP_NOACTIVATE);
                        let _ = ValidateRect(self.hwnd, None);
                        if self.last_layered_ok && self.layered.is_some() {
                            self.window_anim = Some(WindowAnim::PopoverFade {
                                x: target_x,
                                start_y: y,
                                target_y: y,
                                start_alpha: 24,
                                target_alpha: 255,
                                started_at: Instant::now(),
                                duration_ms: 115.0,
                                hide_on_finish: false,
                            });
                            self.anim_gen = start_vsync_anim_pacer(self.hwnd);
                        } else {
                            self.paint_with_opts(Some(POINT { x: target_x, y }), exact_sz, 255, false);
                        }
                    } else {
                        self.window_anim = None;
                        stop_vsync_anim_pacer(self.hwnd);
                        let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, target_x, y, w, h, SWP_NOACTIVATE);
                        if self.uses_layered_surface() {
                            self.paint_with_opts(Some(POINT { x: target_x, y }), exact_sz, 255, false);
                            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                        } else {
                            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                            self.paint();
                        }
                        let _ = ValidateRect(self.hwnd, None);
                    }
                }
                HostWindowMode::Cursor => {
                    self.window_anim = None;
                    stop_vsync_anim_pacer(self.hwnd);
                    let lift_px = (10.0 * self.dpi_scale).round() as i32;
                    if !was_visible && anim_enabled {
                        let start_y = y + lift_px;
                        let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, target_x, start_y, w, h, SWP_NOACTIVATE);
                        // Start at subtle visible alpha=24 (never invisible 0) with exact target size
                        self.paint_with_opts(Some(POINT { x: target_x, y: start_y }), exact_sz, 24, false);
                        let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                        let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, target_x, start_y, w, h, SWP_NOACTIVATE);
                        let _ = ValidateRect(self.hwnd, None);
                        if self.last_layered_ok && self.layered.is_some() {
                            self.window_anim = Some(WindowAnim::PopoverFade {
                                x: target_x,
                                start_y,
                                target_y: y,
                                start_alpha: 24,
                                target_alpha: 255,
                                started_at: Instant::now(),
                                duration_ms: 110.0,
                                hide_on_finish: false,
                            });
                            self.anim_gen = start_vsync_anim_pacer(self.hwnd);
                        } else {
                            // Safety fallback: immediately show at full opacity if layered present failed
                            let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, target_x, y, w, h, SWP_NOACTIVATE);
                            self.paint_with_opts(Some(POINT { x: target_x, y }), exact_sz, 255, false);
                        }
                    } else {
                        let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, target_x, y, w, h, SWP_NOACTIVATE);
                        self.paint_with_opts(Some(POINT { x: target_x, y }), exact_sz, 255, false);
                        let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                        let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, target_x, y, w, h, SWP_NOACTIVATE);
                        let _ = ValidateRect(self.hwnd, None);
                    }
                }
                HostWindowMode::Centered => {
                    self.window_anim = None;
                    stop_vsync_anim_pacer(self.hwnd);
                    self.centered_was_minimized = false;
                    let was_iconic = IsIconic(self.hwnd).as_bool();
                    if was_iconic {
                        self.suppress_wm_size_paint = true;
                        let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                        self.suppress_wm_size_paint = false;
                    }
                    let lift_px = (12.0 * self.dpi_scale).round() as i32;
                    if !was_visible && anim_enabled {
                        let start_y = y + lift_px;
                        self.paint_with_opts(Some(POINT { x: target_x, y: start_y }), exact_sz, 24, false);
                        let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                        self.raise_centered_above_foreground(target_x, start_y, w, h);
                        let _ = ValidateRect(self.hwnd, None);
                        if self.last_layered_ok && self.layered.is_some() {
                            self.window_anim = Some(WindowAnim::PopoverFade {
                                x: target_x,
                                start_y,
                                target_y: y,
                                start_alpha: 24,
                                target_alpha: 255,
                                started_at: Instant::now(),
                                duration_ms: 120.0,
                                hide_on_finish: false,
                            });
                            self.anim_gen = start_vsync_anim_pacer(self.hwnd);
                        } else {
                            self.paint_with_opts(Some(POINT { x: target_x, y }), exact_sz, 255, false);
                            self.raise_centered_above_foreground(target_x, y, w, h);
                        }
                    } else {
                        self.paint_with_opts(Some(POINT { x: target_x, y }), exact_sz, 255, false);
                        let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                        self.raise_centered_above_foreground(target_x, y, w, h);
                        let _ = ValidateRect(self.hwnd, None);
                    }
                }
            }

            self.visible = true;
            self.centered_was_minimized = false;
            self.shown_at = Instant::now();
            self.outside_hover_ticks = 0;
            self.mouse_entered_after_show = false;
            self.prev_mouse_down = ((GetAsyncKeyState(VK_LBUTTON.0 as i32)
                | GetAsyncKeyState(VK_RBUTTON.0 as i32)) as u16
                & 0x8000)
                != 0;
            self.edge_hover_started_at = None;
            let _ = SetTimer(self.hwnd, TIMER_MEM_REFRESH, 2000, None);
            match want_mode {
                HostWindowMode::Sidebar => {
                    // Sidebar uses 25ms TIMER_CLICK_OUTSIDE + mouse-away auto-retract; skip WH_MOUSE_LL
                    // to guarantee ZERO OS-wide mouse hook latency/stutter (fixes Win10 1809 LTSC jitter!).
                    let _ = SetTimer(self.hwnd, TIMER_CLICK_OUTSIDE, 25, None);
                    self.uninstall_outside_mouse_hook();
                }
                HostWindowMode::Cursor => {
                    let _ = SetTimer(self.hwnd, TIMER_CLICK_OUTSIDE, 25, None);
                    self.install_outside_mouse_hook();
                }
                HostWindowMode::Centered => {
                    self.sync_centered_dismiss_guards();
                }
            }
            KB_HOOK_FROM_HOTKEY.store(arm_kb_nav, Ordering::SeqCst);
            if want_auto_focus {
                self.activate_for_input();
            } else if want_noactivate_auto_search {
                self.enter_noactivate_search(auto_search_field);
            } else if !open_settings {
                // ALWAYS arm the smart no-activate keyboard guard whenever CopyBox is shown
                // (including mouse edge-hover AND pinned modes — sticky mode only intercepts
                // when cursor is inside CopyBox or multi-select is active!), so Ctrl+A / Del
                // can NEVER leak through to the Windows Desktop behind CopyBox!
                self.install_noactivate_kb_hook();
            } else {
                self.uninstall_noactivate_kb_hook();
            }
            self.sync_hw_timer();
            self.sync_tray_icon_visibility(false);
        }

        play_pop_cue(&self.state.settings_mgr.settings);
    }

    fn hide_window(&mut self, animate: bool) {
        let os_visible = unsafe { IsWindowVisible(self.hwnd).as_bool() };
        if !self.visible && !os_visible && self.window_anim.is_none() {
            return;
        }
        // Immediately disarm no-activate keyboard capture the instant hide begins
        HOST_ABOVE_FOREGROUND.store(false, Ordering::Relaxed);
        HOST_VISIBLE_FOR_HOOK.store(false, Ordering::Relaxed);
        self.stop_middle_autoscroll();
        self.uninstall_noactivate_kb_hook();
        // Compute current alpha if interrupting an active open fade so close animation starts cleanly
        let current_alpha: u8 = match self.window_anim {
            Some(WindowAnim::PopoverFade {
                start_alpha,
                target_alpha,
                started_at,
                duration_ms,
                hide_on_finish: false,
                ..
            }) => {
                let t = (started_at.elapsed().as_secs_f32() * 1000.0 / duration_ms).clamp(0.0, 1.0);
                let eased = 1.0 - (1.0 - t).powi(3);
                (start_alpha as f32 + (target_alpha as f32 - start_alpha as f32) * eased)
                    .round()
                    .clamp(0.0, 255.0) as u8
            }
            _ => 255,
        };
        self.window_anim = None;
        stop_vsync_anim_pacer(self.hwnd);

        self.cancel_recording_hotkey();
        self.cancel_pick_cursor_custom_pos();
        self.cancel_hover_preview();
        self.finish_active_resize(false);
        self.finish_card_reorder(false);
        self.finish_window_move(true);
        self.finish_scrollbar_drag(true);
        self.cancel_alt_drag_paste(false);
        self.drag_candidate = None;
        self.snippet_drag_candidate = None;
        self.pending_snippet_click = None;
        self.pending_multi_toggle = None;
        self.in_modal_dialog = false;
        self.suppress_next_rbutton_up = false;
        popup_menu::clear_suppressed_outside_click();
        self.state.focused = FocusedField::None;
        if self.state.search_input.text.is_empty() {
            self.state.minimal_search_open = false;
        }
        self.state.dragging_slider = None;
        self.slider_drag_px_track = None;
        self.slider_drag_uipi = false;
        self.slider_drag_start_font_pct = None;
        self.state.dragging_text_field = None;
        self.state.revealed_snippet_masks.clear();
        self.hover_pt = None;
        self.hover_hand_cursor = false;
        self.hover_ibeam_cursor = false;
        self.suppress_edge_wake_until_exit = true;

        self.uninstall_outside_mouse_hook();
        self.uninstall_noactivate_kb_hook();
        self.drag_restore_fg = None;
        self.pending_single_click_paste = None;
        self.pending_dblclk_paste = None;
        self.pending_vv_erase = None;
        self.centered_was_minimized = true;
        self.ensure_noactivate_style();
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_MEM_REFRESH);
            let _ = KillTimer(self.hwnd, TIMER_HW_SYNC);
            let _ = KillTimer(self.hwnd, TIMER_CLICK_OUTSIDE);
            let _ = KillTimer(self.hwnd, TIMER_DRAG_AUTOSCROLL);
        }

        let anim_enabled =
            animate && os_visible && self.state.settings_mgr.settings.enable_window_animations;
        if anim_enabled && self.is_sidebar_mode() {
            // Always animate relative to CopyBox's ACTUAL current monitor (never compute_target_geometry,
            // which follows cursor onto another display if user moved across the seam to dismiss!).
            let cur_mon = get_monitor_bounds_for_window(self.hwnd);
            if let Some(cur_rect) = get_window_rect(self.hwnd) {
                let w = (cur_rect.right - cur_rect.left).max(1);
                let h = (cur_rect.bottom - cur_rect.top).max(1);
                let is_top_dock = self.is_sidebar_top_dock();
                let (off_x, off_y) = if is_top_dock {
                    (cur_rect.left, cur_mon.work_rect.top - h)
                } else if self.active_dock_left {
                    (cur_mon.work_rect.left - w, cur_rect.top)
                } else {
                    (cur_mon.work_rect.right, cur_rect.top)
                };
                let off_rect = RECT {
                    left: off_x,
                    top: off_y,
                    right: off_x + w,
                    bottom: off_y + h,
                };
                let crosses_other_monitor =
                    does_rect_intersect_other_monitor(off_rect, cur_mon.monitor_rect);
                if crosses_other_monitor {
                    if self.layered.is_some() && self.last_layered_ok && current_alpha > 20 {
                        self.window_anim = Some(WindowAnim::PopoverFade {
                            x: cur_rect.left,
                            start_y: cur_rect.top,
                            target_y: cur_rect.top,
                            start_alpha: current_alpha,
                            target_alpha: 0,
                            started_at: Instant::now(),
                            duration_ms: 95.0,
                            hide_on_finish: true,
                        });
                        DOUBLE_TAP_HIDING_ANIM.store(true, Ordering::SeqCst);
                        self.anim_gen = start_vsync_anim_pacer(self.hwnd);
                        self.visible = false;
                        self.sync_tray_icon_visibility(false);
                    } else {
                        self.finish_hide_cleanup();
                    }
                } else {
                    self.window_anim = Some(WindowAnim::SidebarSlide {
                        start_x: cur_rect.left,
                        target_x: off_x,
                        start_y: cur_rect.top,
                        target_y: off_y,
                        started_at: Instant::now(),
                        duration_ms: 115.0,
                        hide_on_finish: true,
                    });
                    DOUBLE_TAP_HIDING_ANIM.store(true, Ordering::SeqCst);
                    self.anim_gen = start_vsync_anim_pacer(self.hwnd);
                    self.visible = false;
                    self.sync_tray_icon_visibility(false);
                }
            } else {
                self.finish_hide_cleanup();
            }
        } else if anim_enabled
            && !self.is_sidebar_mode()
            && self.layered.is_some()
            && self.last_layered_ok
            && current_alpha > 20
        {
            if let Some(wr) = get_window_rect(self.hwnd) {
                let drop_px = (6.0 * self.dpi_scale).round() as i32;
                self.window_anim = Some(WindowAnim::PopoverFade {
                    x: wr.left,
                    start_y: wr.top,
                    target_y: wr.top + drop_px,
                    start_alpha: current_alpha,
                    target_alpha: 0,
                    started_at: Instant::now(),
                    duration_ms: 80.0,
                    hide_on_finish: true,
                });
                DOUBLE_TAP_HIDING_ANIM.store(true, Ordering::SeqCst);
                self.anim_gen = start_vsync_anim_pacer(self.hwnd);
                self.visible = false;
                self.sync_tray_icon_visibility(false);
            } else {
                self.finish_hide_cleanup();
            }
        } else {
            self.finish_hide_cleanup();
        }
    }

    fn finish_hide_cleanup(&mut self) {
        DOUBLE_TAP_HIDING_ANIM.store(false, Ordering::SeqCst);
        self.cancel_hover_preview();
        self.window_anim = None;
        stop_vsync_anim_pacer(self.hwnd);
        self.state.picking_cursor_custom_pos = false;
        self.uninstall_outside_mouse_hook();
        self.uninstall_noactivate_kb_hook();
        self.drag_restore_fg = None;
        self.pending_single_click_paste = None;
        self.pending_dblclk_paste = None;
        self.pending_vv_erase = None;
        self.in_modal_dialog = false;
        if self.state.overlay == ActiveOverlay::ConfirmDelete {
            self.state.overlay = ActiveOverlay::None;
            self.state.pending_delete_confirm = None;
        }
        self.ensure_noactivate_style();
        self.visible = false;
        self.state.dragging_text_field = None;
        self.hover_hand_cursor = false;
        self.hover_ibeam_cursor = false;
        self.suppress_edge_wake_until_exit = true;
        self.last_hide_at = Instant::now();
        self.outside_hover_ticks = 0;
        self.mouse_entered_after_show = false;
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_CLICK_OUTSIDE);
            let _ = ShowWindow(self.hwnd, SW_HIDE);
            // Debounce thumbnail eviction + working set trim by 5s so rapid reopen stays 0ms warm in RAM!
            let _ = SetTimer(self.hwnd, TIMER_IDLE_TRIM, 5000, None);
        }
        self.sync_tray_icon_visibility(false);
    }

    /// Immediately finishes an active open animation so user clicks/keys never feel delayed.
    /// Returns `true` when an active opening slide/fade animation was snapped to its target rect.
    fn snap_open_anim_if_active(&mut self) -> bool {
        let Some(anim) = self.window_anim else {
            return false;
        };
        let mut snapped = false;
        match anim {
            WindowAnim::SidebarSlide {
                target_x,
                target_y,
                hide_on_finish: false,
                ..
            } => {
                self.window_anim = None;
                stop_vsync_anim_pacer(self.hwnd);
                unsafe {
                    let _ = SetWindowPos(
                        self.hwnd,
                        HWND_TOPMOST,
                        target_x,
                        target_y,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                snapped = true;
            }
            WindowAnim::PopoverFade {
                x,
                target_y,
                target_alpha,
                hide_on_finish: false,
                ..
            } => {
                self.window_anim = None;
                stop_vsync_anim_pacer(self.hwnd);
                if let Some(ref surf) = self.layered {
                    let _ = surf.present_at(self.hwnd, Some(POINT { x, y: target_y }), target_alpha);
                } else {
                    self.paint();
                }
                if self.pending_icon_repaint {
                    self.pending_icon_repaint = false;
                    self.invalidate();
                }
                snapped = true;
            }
            _ => {}
        }
        if self.pending_icon_repaint && self.window_anim.is_none() {
            self.pending_icon_repaint = false;
            self.invalidate();
        }
        snapped
    }

    /// Minimizes Centered mode cleanly onto the Windows Taskbar (keeps the Taskbar icon alive,
    /// NEVER retracts to the system tray). When `activate_next` is false (e.g. clicking outside onto
    /// another app), uses `SW_SHOWMINNOACTIVE` so focus of the user's clicked window is never disturbed.
    fn minimize_centered_to_taskbar(&mut self, activate_next: bool) {
        if self.is_centered_mode() && !self.centered_uses_taskbar() {
            self.hide_window(true);
            return;
        }
        let os_visible = unsafe { IsWindowVisible(self.hwnd).as_bool() };
        if !self.is_centered_mode() || (!self.visible && !os_visible) {
            return;
        }
        self.window_anim = None;
        stop_vsync_anim_pacer(self.hwnd);
        self.cancel_recording_hotkey();
        self.cancel_pick_cursor_custom_pos();
        self.cancel_hover_preview();
        self.finish_active_resize(false);
        self.finish_window_move(true);
        self.finish_scrollbar_drag(true);
        self.stop_middle_autoscroll();
        self.finish_card_reorder(false);
        self.cancel_alt_drag_paste(false);
        self.suppress_next_rbutton_up = false;
        popup_menu::clear_suppressed_outside_click();
        self.state.focused = FocusedField::None;
        if self.state.search_input.text.is_empty() {
            self.state.minimal_search_open = false;
        }
        self.state.dragging_slider = None;
        self.slider_drag_px_track = None;
        self.slider_drag_uipi = false;
        self.slider_drag_start_font_pct = None;
        self.state.dragging_text_field = None;
        self.state.edit_body_input.dragging_selection = false;
        self.state.revealed_snippet_masks.clear();
        self.hover_pt = None;
        self.uninstall_outside_mouse_hook();
        self.uninstall_noactivate_kb_hook();
        self.drag_restore_fg = None;
        self.pending_single_click_paste = None;
        self.pending_dblclk_paste = None;
        self.pending_vv_erase = None;
        self.centered_was_minimized = true;
        self.ensure_noactivate_style();
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_MEM_REFRESH);
            let _ = KillTimer(self.hwnd, TIMER_HW_SYNC);
            let _ = KillTimer(self.hwnd, TIMER_CLICK_OUTSIDE);
            let _ = KillTimer(self.hwnd, TIMER_DRAG_AUTOSCROLL);
            let _ = SetTimer(self.hwnd, TIMER_IDLE_TRIM, 5000, None);
        }
        let prev_modal = self.in_modal_dialog;
        self.in_modal_dialog = true;
        HOST_ABOVE_FOREGROUND.store(false, Ordering::Relaxed);
        HOST_VISIBLE_FOR_HOOK.store(false, Ordering::Relaxed);
        unsafe {
            let cmd = if activate_next {
                SW_MINIMIZE
            } else {
                SW_SHOWMINNOACTIVE
            };
            let _ = ShowWindow(self.hwnd, cmd);
            if !self.state.is_pinned {
                let _ = SetWindowPos(
                    self.hwnd,
                    HWND_NOTOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
        self.in_modal_dialog = prev_modal;
        self.sync_tray_icon_visibility(false);
    }

    /// Context-aware soft dismiss: hides Sidebar, Cursor, and Taskbar-hidden Centered windows cleanly
    /// to background/tray, while keeping Taskbar-enabled Centered mode minimized onto the Taskbar.
    fn dismiss_window(&mut self, animate: bool) {
        if self.centered_uses_taskbar() {
            self.minimize_centered_to_taskbar(false);
        } else {
            self.hide_window(animate);
        }
    }

    fn toggle_window(&mut self, from_hotkey: bool) {
        // Filter <75ms duplicate hotkey triggers (mechanical bounce or dual-source WM_HOTKEY/hook)
        // so a single Alt+V never accidentally opens-then-immediately-closes!
        if from_hotkey && self.last_toggle_at.elapsed().as_millis() < 75 {
            return;
        }
        self.last_toggle_at = Instant::now();

        let (os_visible, iconic) = unsafe {
            (
                IsWindowVisible(self.hwnd).as_bool(),
                IsIconic(self.hwnd).as_bool(),
            )
        };
        let anim_hiding = matches!(
            self.window_anim,
            Some(WindowAnim::SidebarSlide { hide_on_finish: true, .. })
                | Some(WindowAnim::PopoverFade { hide_on_finish: true, .. })
        );
        let anim_showing = matches!(
            self.window_anim,
            Some(WindowAnim::SidebarSlide { hide_on_finish: false, .. })
                | Some(WindowAnim::PopoverFade { hide_on_finish: false, .. })
        );
        let is_centered = self.is_centered_mode();
        let above_fg = if is_centered {
            is_window_above_foreground(self.hwnd)
        } else {
            true
        };

        match decide_toggle_action(
            is_centered,
            self.visible,
            os_visible,
            iconic,
            anim_hiding,
            anim_showing,
            above_fg,
        ) {
            ToggleDecision::Show => self.show_window_ex(false, from_hotkey),
            ToggleDecision::Hide => self.hide_window(true),
            ToggleDecision::MinimizeCentered => {
                if self.centered_uses_taskbar() {
                    self.minimize_centered_to_taskbar(false);
                } else {
                    self.hide_window(true);
                }
            }
        }
    }

    fn sync_hw_timer(&mut self) {
        let need_hw = self.visible
            && self.state.settings_mgr.settings.enable_legacy_system_actions
            && self.state.sidebar_view == SidebarView::Actions;
        unsafe {
            if need_hw {
                let _ = SetTimer(self.hwnd, TIMER_HW_SYNC, 900, None);
                self.trigger_hw_poll_async();
            } else {
                let _ = KillTimer(self.hwnd, TIMER_HW_SYNC);
            }
        }
    }

    fn trigger_hw_poll_async(&self) {
        {
            let mut g = self.hw_snap.lock().unwrap();
            if g.busy {
                return;
            }
            g.busy = true;
        }
        let snap = self.hw_snap.clone();
        let hwnd_raw = self.hwnd.0 as isize;
        std::thread::spawn(move || {
            let brightness = get_screen_brightness();
            let (volume, vol_muted) = get_master_volume();
            let media = query_current_media();
            {
                let mut g = snap.lock().unwrap();
                g.brightness = brightness;
                g.volume = volume;
                g.vol_muted = vol_muted;
                g.media = media;
                g.busy = false;
            }
            unsafe {
                let _ = PostMessageW(HWND(hwnd_raw as *mut _), WM_APP_HARDWARE_SYNC, WPARAM(0), LPARAM(0));
            }
        });
    }

    fn step_window_anim(&mut self) {
        let Some(anim) = self.window_anim else {
            stop_vsync_anim_pacer(self.hwnd);
            return;
        };
        match anim {
            WindowAnim::SidebarSlide {
                start_x,
                target_x,
                start_y,
                target_y,
                started_at,
                duration_ms,
                hide_on_finish,
            } => {
                let t = (started_at.elapsed().as_secs_f32() * 1000.0 / duration_ms).clamp(0.0, 1.0);
                let eased = 1.0 - (1.0 - t).powi(3);
                let cur_x = start_x + ((target_x - start_x) as f32 * eased).round() as i32;
                let cur_y = start_y + ((target_y - start_y) as f32 * eased).round() as i32;
                unsafe {
                    let _ = SetWindowPos(
                        self.hwnd,
                        HWND_TOPMOST,
                        cur_x,
                        cur_y,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                if t >= 1.0 {
                    if hide_on_finish {
                        self.finish_hide_cleanup();
                    } else {
                        self.window_anim = None;
                        stop_vsync_anim_pacer(self.hwnd);
                        if self.should_keep_window_topmost()
                            && is_external_window_covering(
                                self.hwnd,
                                unsafe { GetForegroundWindow() },
                            )
                            .is_some()
                        {
                            unsafe {
                                let _ = SetWindowPos(
                                    self.hwnd,
                                    HWND_TOPMOST,
                                    0,
                                    0,
                                    0,
                                    0,
                                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                                );
                            }
                        }
                        if self.pending_icon_repaint {
                            self.pending_icon_repaint = false;
                            self.invalidate();
                        }
                    }
                }
            }
            WindowAnim::PopoverFade {
                x,
                start_y,
                target_y,
                start_alpha,
                target_alpha,
                started_at,
                duration_ms,
                hide_on_finish,
            } => {
                let t = (started_at.elapsed().as_secs_f32() * 1000.0 / duration_ms).clamp(0.0, 1.0);
                // Smooth ease-out cubic on open, snappy ease-in-out on close
                let eased = if hide_on_finish {
                    t * t
                } else {
                    1.0 - (1.0 - t).powi(3)
                };
                let cur_y = start_y + ((target_y - start_y) as f32 * eased).round() as i32;
                let cur_a = (start_alpha as f32
                    + (target_alpha as f32 - start_alpha as f32) * eased)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                if let Some(ref surf) = self.layered {
                    if surf
                        .present_at(self.hwnd, Some(POINT { x, y: cur_y }), cur_a)
                        .is_err()
                    {
                        if hide_on_finish {
                            self.finish_hide_cleanup();
                        } else {
                            self.window_anim = None;
                            stop_vsync_anim_pacer(self.hwnd);
                            self.pending_icon_repaint = false;
                            self.paint();
                        }
                        return;
                    }
                } else {
                    if hide_on_finish {
                        self.finish_hide_cleanup();
                    } else {
                        self.window_anim = None;
                        stop_vsync_anim_pacer(self.hwnd);
                        self.pending_icon_repaint = false;
                        self.paint();
                    }
                    return;
                }
                if t >= 1.0 {
                    if hide_on_finish {
                        self.finish_hide_cleanup();
                    } else {
                        self.window_anim = None;
                        stop_vsync_anim_pacer(self.hwnd);
                        if self.should_keep_window_topmost()
                            && is_external_window_covering(
                                self.hwnd,
                                unsafe { GetForegroundWindow() },
                            )
                            .is_some()
                        {
                            unsafe {
                                let _ = SetWindowPos(
                                    self.hwnd,
                                    HWND_TOPMOST,
                                    0,
                                    0,
                                    0,
                                    0,
                                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                                );
                            }
                        }
                        if self.pending_icon_repaint {
                            self.pending_icon_repaint = false;
                            self.invalidate();
                        }
                    }
                }
            }
        }
    }

    fn poll_click_outside(&mut self) {
        if !self.visible
            || self.in_modal_dialog
            || self.state.picking_cursor_custom_pos
            || popup_menu::is_active()
            || self.state.dragging_slider.is_some()
            || self.active_scrollbar.is_some()
            || self.active_middle_scroll.is_some_and(|m| !m.locked)
            || self.active_window_move.is_some()
            || self.active_resize.is_some()
            || self.drag_candidate.is_some()
            || self.state.dragging_text_field.is_some()
            || self.state.edit_body_input.dragging_selection
            || unsafe { IsIconic(self.hwnd).as_bool() }
        {
            return;
        }
        // Keep pinned windows (and windows opened above a WS_EX_TOPMOST dialog like KeePass)
        // cleanly on top BEFORE the `!should_auto_hide` early return!
        self.maybe_reassert_topmost_guard();

        let is_centered = self.is_centered_mode();
        let should_auto_hide = if is_centered {
            !self.state.is_pinned
                && self.state.settings_mgr.settings.hide_on_deactivate
                && self.state.overlay == ActiveOverlay::None
        } else {
            !self.state.is_pinned && self.state.overlay == ActiveOverlay::None
        };
        if !should_auto_hide && !self.state.noactivate_search_mode {
            return;
        }

        // Centered mode foreground-switch watcher: catches Taskbar launches (e.g. clicking File Explorer
        // on Taskbar), Win+E, Alt+Tab, and clicks onto elevated (UIPI) windows that mask WH_MOUSE_LL!
        if is_centered && should_auto_hide && !self.is_self_test {
            let cur_fg = unsafe { GetForegroundWindow() };
            let mut fg_pid = 0u32;
            if !cur_fg.0.is_null() {
                unsafe {
                    GetWindowThreadProcessId(cur_fg, Some(&mut fg_pid));
                }
            }
            let cur_is_self_pid = fg_pid != 0 && fg_pid == unsafe { GetCurrentProcessId() };
            let cur_is_taskbar = is_taskbar_window(cur_fg);
            if self.shown_at.elapsed().as_millis() < 180 {
                // While settling immediately after Tray/Popup close, if OS restores focus to an
                // ambient background app while `centered_open_fg` was NULL/Taskbar, latch it cleanly
                // so CopyBox doesn't self-dismiss at t=180ms without a user switch!
                if self.centered_open_fg.0.is_null()
                    && !cur_fg.0.is_null()
                    && !cur_is_taskbar
                    && !cur_is_self_pid
                {
                    self.centered_open_fg = cur_fg;
                }
            } else if eval_centered_fg_switch_should_dismiss(
                self.centered_open_fg.0 as isize,
                cur_fg.0 as isize,
                self.hwnd.0 as isize,
                cur_is_taskbar,
                cur_is_self_pid,
            ) {
                self.dismiss_window(true);
                return;
            }
        }

        let down = unsafe {
            ((GetAsyncKeyState(VK_LBUTTON.0 as i32) | GetAsyncKeyState(VK_RBUTTON.0 as i32)) as u16
                & 0x8000)
                != 0
        };
        if !eval_outside_click_poll_trigger(
            down,
            &mut self.prev_mouse_down,
            self.shown_at.elapsed().as_millis(),
        ) {
            return;
        }
        if let (Some(pt), Some(wr)) = (get_cursor_pos(), get_window_rect(self.hwnd)) {
            let inside = pt.x >= wr.left && pt.x <= wr.right && pt.y >= wr.top && pt.y <= wr.bottom;
            if !inside {
                if self.active_middle_scroll.is_some() {
                    self.stop_middle_autoscroll();
                }
                if self.centered_uses_taskbar() {
                    let clicked = unsafe { WindowFromPoint(pt) };
                    let root = if clicked.0.is_null() {
                        clicked
                    } else {
                        unsafe { GetAncestor(clicked, GA_ROOT) }
                    };
                    if is_taskbar_window(clicked) || is_taskbar_window(root) {
                        // Let Taskbar clicks run undisturbed (avoids flicker on CopyBox's own Taskbar icon);
                        // if the user launched another app from Taskbar, the foreground watcher above
                        // dismisses CopyBox the instant that app becomes foreground (~25ms)!
                        return;
                    }
                }
                if should_auto_hide {
                    self.dismiss_window(true);
                } else if self.state.noactivate_search_mode {
                    self.exit_search_and_focus();
                    self.invalidate();
                }
            }
        }
    }

    /// Keeps the 50ms edge-wake timer running ONLY in Sidebar mode — zero background timer wakeups
    /// in Centered or Cursor modes!
    fn sync_edge_poll_timer(&mut self) {
        let want = self.is_sidebar_mode();
        if want && !self.edge_poll_timer_running {
            unsafe {
                let _ = SetTimer(self.hwnd, TIMER_EDGE_POLL, 50, None);
            }
            self.edge_poll_timer_running = true;
        } else if !want && self.edge_poll_timer_running {
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_EDGE_POLL);
            }
            self.edge_poll_timer_running = false;
            self.edge_hover_started_at = None;
            self.outside_hover_ticks = 0;
            self.last_edge_poll_pt = None;
        }
    }

    fn poll_edge_wake(&mut self) {
        // Edge-hover wake & edge mouse-away retract ONLY apply to Sidebar mode — ZERO accidental triggers in Cursor or Centered!
        if !self.is_sidebar_mode()
            || self.in_modal_dialog
            || self.state.dragging_slider.is_some()
            || self.active_scrollbar.is_some()
            || self.active_middle_scroll.is_some()
            || self.drag_candidate.is_some()
            || self.state.card_reorder.is_some()
            || self.state.dragging_text_field.is_some()
            || self.state.edit_body_input.dragging_selection
        {
            self.edge_hover_started_at = None;
            self.outside_hover_ticks = 0;
            return;
        }
        let Some(pt) = get_cursor_pos() else {
            return;
        };
        // Fast stationary-cursor early exit while hidden: avoids 20Hz monitor/DPI queries & zero heap alloc!
        if !self.visible
            && self.edge_hover_started_at.is_none()
            && !self.suppress_edge_wake_until_exit
            && self.last_edge_poll_pt == Some((pt.x, pt.y))
        {
            return;
        }
        self.last_edge_poll_pt = Some((pt.x, pt.y));

        // Zero-clone borrow of scalar settings fields (never deep-clone AppSettings at 20Hz!)
        let (
            is_auto,
            cfg_left,
            cfg_top,
            is_manual_dnd,
            enable_fs_dnd,
            sb_height_pct,
            delay_ms,
        ) = {
            let s = &self.state.settings_mgr.settings;
            (
                s.dock_edge.eq_ignore_ascii_case("Auto"),
                s.dock_edge.eq_ignore_ascii_case("Left"),
                s.dock_edge.eq_ignore_ascii_case("Top"),
                s.is_manual_dnd_mode,
                s.enable_fullscreen_dnd,
                s.sidebar_height_percent,
                s.effective_sidebar_edge_delay_ms(),
            )
        };

        // Scenario 1: Hidden -> monitor screen edge hot-zone to slide out
        if !self.visible {
            self.outside_hover_ticks = 0;
            let mon = get_target_monitor_bounds(&self.state.settings_mgr.settings.monitor_strategy);
            let rearmed = if cfg_top {
                eval_top_edge_rearm_hysteresis(
                    &mut self.suppress_edge_wake_until_exit,
                    pt.y,
                    mon.monitor_rect.top,
                    16,
                )
            } else {
                eval_edge_rearm_hysteresis(
                    &mut self.suppress_edge_wake_until_exit,
                    pt.x,
                    mon.monitor_rect.left,
                    mon.monitor_rect.right,
                    16,
                )
            };
            if !rearmed {
                self.edge_hover_started_at = None;
                return;
            }
            if self.last_hide_at.elapsed().as_millis() < 350 || is_manual_dnd {
                self.edge_hover_started_at = None;
                return;
            }
            let sb_dpi = mon.dpi_scale_x.max(1.0) as f32;
            if cfg_top {
                let (sb_x, sb_w) = compute_sidebar_horizontal_span_dpi(
                    mon.work_rect,
                    sb_height_pct,
                    &self.state.settings_mgr.settings.sidebar_vertical_align,
                    sb_dpi,
                );
                // Keep 48px anti-accidental corner guards away from maximized window Close/Tab corners
                let x_min = (sb_x - 16).max(mon.work_rect.left + 48);
                let x_max = (sb_x + sb_w + 16).min(mon.work_rect.right - 48);
                let in_x = pt.x >= x_min && pt.x <= x_max;
                let at_top = pt.y <= mon.monitor_rect.top + 6 && pt.y >= mon.monitor_rect.top - 2;
                if in_x && at_top {
                    if check_edge_dwell_ready(
                        &mut self.edge_hover_started_at,
                        false,
                        delay_ms,
                        Instant::now(),
                    ) {
                        if enable_fs_dnd && is_foreground_fullscreen_or_game() {
                            return;
                        }
                        self.active_dock_left = false;
                        self.show_window(false);
                        self.mouse_entered_after_show = true;
                    }
                    return;
                }
                self.edge_hover_started_at = None;
                return;
            }
            let (sb_y, sb_h) = compute_sidebar_vertical_span_dpi(
                mon.work_rect,
                sb_height_pct,
                &self.state.settings_mgr.settings.sidebar_vertical_align,
                sb_dpi,
            );
            let y_min = (sb_y - 16).max(mon.work_rect.top + 24);
            let y_max = (sb_y + sb_h + 16).min(mon.work_rect.bottom - 24);
            let in_y = pt.y >= y_min && pt.y <= y_max;
            let at_left = pt.x <= mon.monitor_rect.left + 6 && pt.x >= mon.monitor_rect.left - 2;
            let at_right = pt.x >= mon.monitor_rect.right - 6 && pt.x <= mon.monitor_rect.right + 2;
            let triggered_side = if is_auto {
                if at_left {
                    Some(true)
                } else if at_right {
                    Some(false)
                } else {
                    None
                }
            } else if cfg_left {
                if at_left { Some(true) } else { None }
            } else if at_right {
                Some(false)
            } else {
                None
            };

            if in_y {
                if let Some(side_left) = triggered_side {
                    if check_edge_dwell_ready(
                        &mut self.edge_hover_started_at,
                        side_left,
                        delay_ms,
                        Instant::now(),
                    ) {
                        if enable_fs_dnd && is_foreground_fullscreen_or_game() {
                            return;
                        }
                        self.active_dock_left = side_left;
                        self.show_window(false);
                        // Cursor is already on the sidebar edge -> enable instant mouse-away retract!
                        self.mouse_entered_after_show = true;
                    }
                    return;
                }
            }
            self.edge_hover_started_at = None;
            return;
        }

        // Scenario 2 (matches v3.9.0 SidebarWindow.xaml.cs, works 100% even over Admin/UIPI windows!):
        // When Sidebar is visible & unpinned, retract automatically once cursor moves away from the drawer!
        self.edge_hover_started_at = None;
        if self.state.is_pinned
            || self.state.drag_drop_hover
            || self.state.sidebar_view == SidebarView::Settings
            || self.state.sidebar_view == SidebarView::Hotkeys
            || self.state.overlay != ActiveOverlay::None
            || self.shown_at.elapsed().as_millis() < 260
        {
            self.outside_hover_ticks = 0;
            return;
        }
        if let Some(wr) = get_window_rect(self.hwnd) {
            let inside = pt.x >= wr.left && pt.x <= wr.right && pt.y >= wr.top && pt.y <= wr.bottom;
            if inside {
                self.mouse_entered_after_show = true;
                self.outside_hover_ticks = 0;
            } else {
                // Check outside margins cleanly for both Left/Right and Top-docked drawers,
                // while keeping cursor parked on the active dock edge from fighting orthogonal bounds.
                let moved_outside = if cfg_top {
                    // When the Windows Taskbar is docked at the top of the screen, `work_rect.top`
                    // sits below `monitor_rect.top`; treat the top-edge/taskbar channel above the
                    // drawer (`[monitor_rect.top - 4, wr.top + 8]`) as on-edge so hovering to open
                    // never immediately auto-retracts after 350ms!
                    let mon_top = get_monitor_bounds_for_window(self.hwnd).monitor_rect.top;
                    let in_top_channel_x = pt.x >= wr.left - 16 && pt.x <= wr.right + 16;
                    let on_top_edge = in_top_channel_x
                        && pt.y <= wr.top + 8
                        && pt.y >= mon_top.min(wr.top) - 4;
                    let y_outside = pt.y > wr.bottom + 28 || (!on_top_edge && pt.y < wr.top - 28);
                    let x_outside = !on_top_edge && (pt.x < wr.left - 28 || pt.x > wr.right + 28);
                    x_outside || y_outside
                } else {
                    let x_outside = pt.x < wr.left - 28 || pt.x > wr.right + 28;
                    let on_active_edge = if self.active_dock_left {
                        pt.x <= wr.left + 8 && pt.x >= wr.left - 4
                    } else {
                        pt.x >= wr.right - 8 && pt.x <= wr.right + 4
                    };
                    let y_outside = !on_active_edge && (pt.y < wr.top - 28 || pt.y > wr.bottom + 28);
                    x_outside || y_outside
                };
                if self.mouse_entered_after_show && moved_outside {
                    self.outside_hover_ticks = self.outside_hover_ticks.saturating_add(1);
                    if self.outside_hover_ticks >= 7 {
                        // ~350ms outside drawer -> smooth auto-hide!
                        self.outside_hover_ticks = 0;
                        self.hide_window(true);
                    }
                } else {
                    self.outside_hover_ticks = 0;
                }
            }
        }
    }

    fn on_clipboard_update(&mut self) {
        let mut item = match capture_current_clipboard_ex(
            &self.state.settings_mgr.settings,
            &self.state.clip_guard,
        ) {
            ClipboardCaptureResult::Captured(it) => it,
            ClipboardCaptureResult::SkippedTooLarge { .. } => {
                let actively_shown = self.visible
                    && !self.in_modal_dialog
                    && unsafe { !IsIconic(self.hwnd).as_bool() };
                if actively_shown {
                    let lang = self.state.lang().to_string();
                    self.state
                        .set_toast(tr(&lang, "ToastClipboardTooLargeSkipped"));
                    self.invalidate();
                }
                return;
            }
            ClipboardCaptureResult::None => return,
        };
        let storage_dir = self.state.settings_mgr.storage_dir();
        copybox_win::app_icon::warm_app_icon_async(&storage_dir, &item.source_process);

        // v5.0.0 Smart Auto-Rules Engine (auto-clean URLs, merge PDF lines, auto-tag, auto-pin, burn-after-reading)
        let rule_out = evaluate_auto_rules(&self.state.settings_mgr.settings, &item);
        if let Some(cleaned) = rule_out.cleaned_content {
            item.content = cleaned.clone();
            if !item.is_image() && !item.is_file() {
                item.item_type = classify_text_item_type(&cleaned).to_string();
            }
            item.char_count = cleaned.chars().count() as i64;
            item.sha256 = sha256_hex(cleaned.as_bytes());
            item.summary = item.default_auto_summary();
            // Auto-rules rewrote plain text -> drop stale original rich payloads so paste matches cleaned text
            item.pending_rich_formats.clear();
            item.rich_format_mask = 0;
            item.rich_total_bytes = 0;
            self.state.clip_guard.suppress_internal(1200);
            let _ = set_clipboard_text(&cleaned);
        }
        // Privacy guard (Issue #33): inspect ONLY plain text (NEVER raw RTF/HTML `\pict` hex bytes!).
        // If the plain text itself genuinely contains sensitive secrets (password/API key/card) and
        // sensitive masking is active, strip rich formats so raw secrets never linger unmasked in HTML/RTF.
        if !item.pending_rich_formats.is_empty()
            && self.state.settings_mgr.settings.auto_mask_sensitive_data
            && !item.is_image()
            && !item.is_file()
        {
            let scan_limit = item.content.len().min(65_536);
            let mut end = scan_limit;
            while end > 0 && !item.content.is_char_boundary(end) {
                end -= 1;
            }
            if inspect_if_sensitive(&item.content[..end]).is_some() {
                item.pending_rich_formats.clear();
                item.rich_format_mask = 0;
                item.rich_total_bytes = 0;
            }
        }
        if let Some(tag) = rule_out.auto_tag {
            let _ = self.state.db.add_custom_tag(&tag, "🏷️");
            item.custom_tag = tag;
        }
        if rule_out.should_pin {
            item.is_pinned = true;
        }

        let actively_shown =
            self.visible && !self.in_modal_dialog && unsafe { !IsIconic(self.hwnd).as_bool() };
        let s = &self.state.settings_mgr.settings;
        if s.deduplicate_on_copy {
            if let Ok(Some(mut promoted)) = self.state.db.promote_duplicate_by_hash(
                &item.sha256,
                &item.source_app,
                &item.source_process,
            ) {
                if !item.pending_rich_formats.is_empty() {
                    if let Ok((mask, bytes)) = self
                        .state
                        .db
                        .save_item_rich_formats(promoted.id, &item.pending_rich_formats)
                    {
                        promoted.rich_format_mask = mask;
                        promoted.rich_total_bytes = bytes;
                    }
                    let _ = self
                        .state
                        .db
                        .prune_excess_rich_formats(s.effective_rich_text_max_items());
                }
                if !item.custom_tag.trim().is_empty() && promoted.custom_tag.trim().is_empty() {
                    let _ = self
                        .state
                        .db
                        .set_item_custom_tag(promoted.id, &item.custom_tag);
                    promoted.custom_tag = item.custom_tag.clone();
                }
                if rule_out.should_pin && !promoted.is_pinned {
                    let _ = self.state.db.toggle_pin(promoted.id);
                    promoted.is_pinned = true;
                }
                if rule_out.burn_after_mins > 0 && !promoted.is_pinned {
                    let exp = (chrono::Local::now()
                        + chrono::Duration::minutes(rule_out.burn_after_mins as i64))
                    .to_rfc3339_opts(chrono::SecondsFormat::AutoSi, false);
                    let _ = self.state.db.set_item_expires_at(promoted.id, &exp);
                    self.has_pending_burns = true;
                    self.sync_burn_timer();
                }
                if actively_shown && self.state.card_reorder.is_none() {
                    self.state.reload_all();
                    self.invalidate();
                } else {
                    self.db_dirty = true;
                }
                play_capture_cue(&self.state.settings_mgr.settings);
                self.collect_external_batch_item(promoted);
                return;
            }
        } else if self.state.db.get_latest_item_hash().as_deref() == Some(item.sha256.as_str()) {
            play_capture_cue(&self.state.settings_mgr.settings);
            self.collect_external_batch_item(item);
            return;
        }

        let Ok(new_id) = self.state.db.insert_item(&mut item) else {
            return;
        };
        if rule_out.burn_after_mins > 0 && !item.is_pinned {
            let exp = (chrono::Local::now()
                + chrono::Duration::minutes(rule_out.burn_after_mins as i64))
            .to_rfc3339_opts(chrono::SecondsFormat::AutoSi, false);
            let _ = self.state.db.set_item_expires_at(new_id, &exp);
            self.has_pending_burns = true;
            self.sync_burn_timer();
        }
        self.db_dirty = true;
        let _ = self
            .state
            .db
            .prune_old_items_and_orphan_images(s.max_history_count);
        if item.has_rich_formats() {
            let _ = self
                .state
                .db
                .prune_excess_rich_formats(s.effective_rich_text_max_items());
        }

        // Broadcast to LAN encrypted peers if active & text
        if !item.is_image() && !item.is_file() {
            if let Some(ref srv) = self.state.lan_server {
                srv.broadcast_text(&item.content);
            }
        }

        // Background WinRT offline OCR for newly captured screenshots
        if item.is_image() && !item.full_image_path.is_empty() {
            let db_c = self.state.db.clone();
            let path = item.full_image_path.clone();
            let hwnd_raw = self.hwnd.0 as isize;
            std::thread::spawn(move || {
                let txt = recognize_image_file(Path::new(&path));
                if !txt.is_empty() {
                    let _ = db_c.update_item_ocr_text(new_id, &txt);
                    unsafe {
                        let _ = PostMessageW(
                            HWND(hwnd_raw as *mut _),
                            WM_APP_OCR_DONE,
                            WPARAM(new_id as usize),
                            LPARAM(0),
                        );
                    }
                }
            });
        }

        if actively_shown && self.state.card_reorder.is_none() {
            self.state.reload_all();
            self.db_dirty = false;
            self.invalidate();
        }
        play_capture_cue(&self.state.settings_mgr.settings);
        self.collect_external_batch_item(item);
    }

    fn ingest_dropped_payload(&mut self, payload: DroppedPayload) {
        let lang = self.state.lang().to_string();
        let (mut item, toast_msg) = match payload {
            DroppedPayload::Files(files) => {
                if files.is_empty() {
                    return;
                }
                let content = files.join("\r\n");
                let hash = sha256_hex(content.as_bytes());
                let first_path = Path::new(&files[0]);
                let first_name = first_path
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| files[0].clone());
                let summary = if files.len() == 1 {
                    if first_path.is_dir() {
                        format!("[文件夹] {first_name}")
                    } else {
                        format!("[文件] {first_name}")
                    }
                } else {
                    format!("[文件列表] {first_name} 等 {} 项", files.len())
                };
                let it = ClipboardItem {
                    item_type: "File".to_string(),
                    char_count: content.chars().count() as i64,
                    content,
                    summary,
                    source_app: "Drag & Drop".to_string(),
                    source_process: "Drop".to_string(),
                    sha256: hash,
                    ..Default::default()
                };
                (it, tr_fmt1(&lang, "ToastDroppedFiles", files.len()))
            }
            DroppedPayload::Text(raw) => {
                let text = raw.trim().to_string();
                if text.is_empty() {
                    return;
                }
                let hash = sha256_hex(text.as_bytes());
                let itype = classify_text_item_type(&text);
                let is_code = itype == "Code";
                let mut summary: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
                if summary.chars().count() > 80 {
                    summary = summary.chars().take(80).collect::<String>() + "...";
                }
                let summary = if is_code {
                    format!("[代码] {summary}")
                } else {
                    summary
                };
                let it = ClipboardItem {
                    item_type: itype.to_string(),
                    char_count: text.chars().count() as i64,
                    content: text,
                    summary,
                    source_app: "Drag & Drop".to_string(),
                    source_process: "Drop".to_string(),
                    sha256: hash,
                    ..Default::default()
                };
                (it, tr(&lang, "ToastDroppedText").to_string())
            }
        };

        let dedup = self.state.settings_mgr.settings.deduplicate_on_copy;
        let max_hist = self.state.settings_mgr.settings.max_history_count;
        let promoted = if dedup {
            self.state
                .db
                .promote_duplicate_by_hash(&item.sha256, &item.source_app, &item.source_process)
                .ok()
                .flatten()
                .is_some()
        } else {
            false
        };
        if !promoted {
            if self.state.db.insert_item(&mut item).is_err() {
                return;
            }
            let _ = self.state.db.prune_old_items_and_orphan_images(max_hist);
        }

        play_copy_cue(&self.state.settings_mgr.settings);
        self.state.reload_all();
        self.db_dirty = false;
        self.state.set_toast(toast_msg);
        self.invalidate();
    }

    fn resolve_template_inputs(&mut self, item: &ClipboardItem) -> Option<Option<HashMap<String, String>>> {
        if item.is_image() || item.is_file() || !has_input_prompts(&item.content) {
            return Some(None);
        }
        let prompts = extract_input_prompts(&item.content);
        if prompts.is_empty() {
            return Some(None);
        }
        self.in_modal_dialog = true;
        let res = show_template_input_dialog(
            &prompts,
            &self.state.settings_mgr.settings.theme_mode,
            &self.state.settings_mgr.settings.language,
        );
        self.in_modal_dialog = false;
        res.map(Some)
    }

    fn effective_multi_file_mode(&self, items: &[ClipboardItem]) -> FileOutputMode {
        let mut modes = items
            .iter()
            .filter(|it| it.is_file())
            .map(|it| self.state.effective_file_mode(it.id));
        let Some(first) = modes.next() else {
            return self.state.settings_mgr.settings.effective_default_file_output_mode();
        };
        let mut all_same = true;
        let mut any_seq = first == FileOutputMode::Sequential;
        for m in modes {
            if m != first {
                all_same = false;
            }
            if m == FileOutputMode::Sequential {
                any_seq = true;
            }
        }
        if all_same {
            first
        } else if any_seq {
            FileOutputMode::Sequential
        } else {
            FileOutputMode::Both
        }
    }

    /// Resolves full untruncated `ClipboardItem` content on-demand from SQLite when a list
    /// card holds a lightweight truncated preview, keeping normal list RAM tiny while ensuring
    /// copy/paste/drag/transform operations stay 100% lossless.
    fn resolve_full_item<'a>(&self, item: &'a ClipboardItem) -> std::borrow::Cow<'a, ClipboardItem> {
        if item.content_truncated && item.id > 0 {
            if let Ok(Some(full)) = self.state.db.get_item_by_id(item.id) {
                return std::borrow::Cow::Owned(full);
            }
        }
        std::borrow::Cow::Borrowed(item)
    }

    fn compact_preview_snippet(text: &str, max_chars: usize) -> String {
        let mut out = String::with_capacity(max_chars.saturating_mul(3).min(256));
        let mut count = 0usize;
        let mut prev_ws = true;
        let mut truncated = false;
        for ch in text.chars() {
            if ch.is_whitespace() {
                if !prev_ws {
                    if count >= max_chars {
                        truncated = true;
                        break;
                    }
                    out.push(' ');
                    count += 1;
                    prev_ws = true;
                }
            } else {
                if count >= max_chars {
                    truncated = true;
                    break;
                }
                out.push(ch);
                count += 1;
                prev_ws = false;
            }
        }
        let trimmed_len = out.trim_end().len();
        out.truncate(trimmed_len);
        if truncated {
            out.push('…');
        }
        out
    }

    fn load_rich_formats_for_output(
        &self,
        item: &ClipboardItem,
        plain_override: bool,
    ) -> (bool, Vec<RichFormatPayload>) {
        if plain_override || !item.has_rich_formats() {
            return (plain_override, Vec::new());
        }
        if self.state.effective_rich_mode(item.id) == RichOutputMode::Plain {
            return (true, Vec::new());
        }
        let rich = self
            .state
            .db
            .get_item_rich_formats(item.id)
            .unwrap_or_default();
        (false, rich)
    }

    fn copy_item(&mut self, item: &ClipboardItem, plain: bool) {
        let resolved = self.resolve_full_item(item);
        let item = resolved.as_ref();
        let Some(inputs) = self.resolve_template_inputs(item) else {
            return;
        };
        let file_mode = self.state.effective_file_mode(item.id);
        let eff_mode = if plain {
            FileOutputMode::Path
        } else {
            file_mode
        };
        let (eff_plain, rich_payloads) = self.load_rich_formats_for_output(item, plain);
        if copy_item_to_clipboard_with_mode_and_rich(
            item,
            &self.state.settings_mgr.settings,
            &self.state.clip_guard,
            inputs.as_ref(),
            eff_plain,
            file_mode,
            if rich_payloads.is_empty() {
                None
            } else {
                Some(rich_payloads.as_slice())
            },
        ) {
            play_copy_cue(&self.state.settings_mgr.settings);
            let toast_key = if item.is_file() {
                match eff_mode {
                    FileOutputMode::Path => "ToastPathCopied",
                    FileOutputMode::Both | FileOutputMode::Sequential => "ToastCopiedFileBoth",
                    FileOutputMode::File => "ToastCopied",
                }
            } else {
                "ToastCopied"
            };
            let msg = tr(self.state.lang(), toast_key).to_string();
            self.state.set_toast(msg);
            self.invalidate();
        } else if item.is_file() && eff_mode == FileOutputMode::File {
            let msg = tr(self.state.lang(), "ToastFileMissing").to_string();
            self.state.set_toast(msg);
            self.invalidate();
        }
    }

    fn peek_pending_vv_erase(&self, live_target: HWND, can_erase: bool) -> usize {
        const VV_ERASE_TTL_SECS: u64 = 15;
        let Some((vv_hwnd, armed_at)) = self.pending_vv_erase else {
            return 0;
        };
        if !can_erase
            || !self.state.settings_mgr.settings.vv_auto_erase_char
            || armed_at.elapsed().as_secs() > VV_ERASE_TTL_SECS
        {
            return 0;
        }
        // Strictly match the LIVE paste destination window/process (NEVER match stale `target_hwnd`
        // when the user switched to a different external app in Pinned or Centered mode!).
        if live_target.0.is_null() {
            return 0;
        }
        if vv_hwnd == live_target {
            return if is_vv_leading_backspace_safe_target(live_target) {
                1
            } else {
                0
            };
        }
        unsafe {
            // Never cross-match different HWNDs inside `explorer.exe` (Desktop & all File Explorer
            // windows share one PID, so switching from Search Box to a folder list must NOT send Backspace!).
            let live_proc = get_window_process_name_only(live_target);
            if live_proc.eq_ignore_ascii_case("explorer") {
                return 0;
            }
            let mut vv_pid = 0u32;
            let mut cur_pid = 0u32;
            GetWindowThreadProcessId(vv_hwnd, Some(&mut vv_pid));
            GetWindowThreadProcessId(live_target, Some(&mut cur_pid));
            if vv_pid != 0 && vv_pid == cur_pid && is_vv_leading_backspace_safe_target(live_target)
            {
                1
            } else {
                0
            }
        }
    }

    fn paste_item(&mut self, item: &ClipboardItem, plain: bool) {
        let resolved = self.resolve_full_item(item);
        let item = resolved.as_ref();
        if self.state.noactivate_search_mode {
            // Release focus-preserving keyboard hook immediately so user's next Enter/typing
            // goes straight back into Explorer rename / Excel filter even when CopyBox is pinned!
            self.clear_noactivate_search_mode();
            self.state.focused = FocusedField::None;
        }
        let Some(inputs) = self.resolve_template_inputs(item) else {
            return;
        };
        let target = self.state.target_hwnd;
        // Prefer live external foreground window for UIPI check (important in Pinned mode or owned popups!)
        let live_uipi_target = unsafe {
            let fg = GetForegroundWindow();
            if !fg.0.is_null() {
                let mut fg_pid = 0u32;
                GetWindowThreadProcessId(fg, Some(&mut fg_pid));
                if fg_pid != 0 && fg_pid != GetCurrentProcessId() {
                    fg
                } else {
                    target
                }
            } else {
                target
            }
        };
        let settings = self.state.settings_mgr.settings.clone();
        let guard = self.state.clip_guard.clone();
        let keep_open = self.state.is_pinned;
        let uipi_higher = check_window_uipi_mismatch(live_uipi_target) == UipiMismatch::TargetHigher;
        let file_mode = self.state.effective_file_mode(item.id);
        let eff_mode = if plain {
            FileOutputMode::Path
        } else {
            file_mode
        };
        let (eff_plain, rich_payloads) = self.load_rich_formats_for_output(item, plain);
        let used_rich = !eff_plain && !rich_payloads.is_empty();
        let rich_slice = if used_rich {
            Some(rich_payloads.as_slice())
        } else {
            None
        };
        let can_erase_v = !uipi_higher && !(item.is_file() && eff_mode == FileOutputMode::File);
        let leading_backspaces = self.peek_pending_vv_erase(live_uipi_target, can_erase_v);

        let ok = if uipi_higher {
            // Windows UIPI blocks SendInput into an elevated target from a medium-integrity process;
            // still copy cleanly to clipboard and inform the user so they can press Ctrl+V immediately.
            let copied = copy_item_to_clipboard_with_mode_and_rich(
                item,
                &settings,
                &guard,
                inputs.as_ref(),
                eff_plain,
                file_mode,
                rich_slice,
            );
            if copied {
                self.pending_vv_erase = None;
                play_copy_cue(&settings);
            }
            copied
        } else {
            let pasted = paste_item_to_target_with_mode_and_rich_ex(
                item,
                live_uipi_target,
                &settings,
                &guard,
                inputs.as_ref(),
                eff_plain,
                file_mode,
                rich_slice,
                leading_backspaces,
                || {
                    if !keep_open {
                        self.dismiss_window(false);
                    }
                },
            );
            if pasted {
                self.pending_vv_erase = None;
            }
            pasted
        };
        if ok && uipi_higher {
            let msg = tr(self.state.lang(), "ToastPasteBlockedByUipi").to_string();
            self.state.set_toast(msg);
            self.invalidate();
        } else if ok && keep_open {
            let key = if eff_plain || (item.is_file() && eff_mode == FileOutputMode::Path) {
                "ToastPlainPasted"
            } else if used_rich {
                "ToastPastedRich"
            } else if item.is_file() && eff_mode == FileOutputMode::Sequential {
                "ToastPastedFileSequential"
            } else {
                "ToastPasted"
            };
            let msg = tr(self.state.lang(), key).to_string();
            self.state.set_toast(msg);
            self.invalidate();
        } else if !ok && item.is_file() && eff_mode == FileOutputMode::File {
            let msg = tr(self.state.lang(), "ToastFileMissing").to_string();
            self.state.set_toast(msg);
            self.invalidate();
        }
    }

    fn find_card_by_id(&self, id: i64) -> Option<ClipboardItem> {
        self.state
            .cards
            .iter()
            .find(|c| c.id == id)
            .cloned()
            .or_else(|| {
                self.state
                    .linked_clipboard_hits
                    .iter()
                    .find(|c| c.id == id)
                    .cloned()
            })
            .or_else(|| self.state.db.get_item_by_id(id).ok().flatten())
    }

    fn edit_body_font_role(&self) -> FontRole {
        if self.state.edit_card_is_code {
            FontRole::Mono11
        } else {
            FontRole::Ui12
        }
    }

    fn open_card_editor(&mut self, item: &ClipboardItem) {
        const MAX_INLINE_EDITOR_BYTES: usize = 256 * 1024;
        if item.is_image() || item.is_file() {
            return;
        }
        let resolved = self.resolve_full_item(item);
        let item = resolved.as_ref();
        if item.content.len() > MAX_INLINE_EDITOR_BYTES {
            let lang = self.state.lang().to_string();
            self.state.set_toast(tr(&lang, "ToastCardTooLargeToEdit"));
            self.invalidate();
            return;
        }
        self.cancel_hover_preview();
        self.cancel_recording_hotkey();
        let meta = analyze_card_meta(&item.content, false, false);
        let custom_sum = custom_card_title(item).unwrap_or("").to_string();
        self.state.edit_card_id = Some(item.id);
        self.state.edit_card_is_code = item.is_code() || meta.is_json;
        self.state.edit_orig_content = item.content.clone();
        self.state.edit_orig_summary = custom_sum.clone();
        self.state.edit_summary_input.set_text(custom_sum);
        self.state.edit_body_input.set_text(&item.content);
        self.state.overlay = ActiveOverlay::EditCard;
        self.state.focused = FocusedField::EditCardBody;
        self.activate_for_input();
        self.invalidate();
    }

    fn save_edited_card(&mut self, as_new: bool, paste_after: bool) {
        let content = self.state.edit_body_input.text.clone();
        if content.is_empty() {
            return;
        }
        let lang = self.state.lang().to_string();
        let item_type = classify_text_item_type(&content);
        let is_code = item_type == "Code";
        let custom_sum = self.state.edit_summary_input.text.trim().to_string();
        let summary = if !custom_sum.is_empty() {
            custom_sum
        } else {
            let s = Self::compact_preview_snippet(&content, 80).replace('…', "...");
            if is_code {
                format!("[代码] {s}")
            } else {
                s
            }
        };
        let sha = sha256_hex(content.as_bytes());
        let orig_id = self.state.edit_card_id;

        let saved_item: Option<ClipboardItem> = if as_new || orig_id.is_none() {
            let orig_tag = orig_id
                .and_then(|id| self.find_card_by_id(id))
                .map(|c| c.custom_tag)
                .unwrap_or_default();
            let mut new_it = ClipboardItem {
                item_type: item_type.to_string(),
                char_count: content.chars().count() as i64,
                content: content.clone(),
                summary: summary.clone(),
                source_app: "Edited".to_string(),
                source_process: "CopyBox".to_string(),
                custom_tag: orig_tag,
                sha256: sha,
                ..Default::default()
            };
            if self.state.db.insert_item(&mut new_it).is_ok() {
                let max_h = self.state.settings_mgr.settings.max_history_count;
                let _ = self.state.db.prune_old_items_and_orphan_images(max_h);
                self.state.set_toast(tr(&lang, "ToastCardSavedNew"));
                Some(new_it)
            } else {
                None
            }
        } else if let Some(id) = orig_id {
            if self
                .state
                .db
                .update_item_content_and_summary(id, item_type, &content, &summary, &sha)
                .unwrap_or(false)
            {
                self.state.set_toast(tr(&lang, "ToastCardUpdated"));
                self.state.db.get_item_by_id(id).ok().flatten()
            } else {
                None
            }
        } else {
            None
        };

        self.state.overlay = ActiveOverlay::None;
        self.state.focused = FocusedField::None;
        self.state.edit_card_id = None;
        self.state.clear_editor_buffers();
        self.state.reload_all();
        self.db_dirty = false;
        if saved_item.is_some() {
            play_copy_cue(&self.state.settings_mgr.settings);
        }

        if paste_after {
            if let Some(it) = saved_item {
                self.paste_item(&it, false);
                return;
            }
        } else {
            self.ensure_noactivate_style();
        }
        self.invalidate();
    }

    fn open_card_rename_dialog(&mut self, item: &ClipboardItem) {
        self.cancel_hover_preview();
        self.cancel_recording_hotkey();
        let cur_title = item.custom_title().unwrap_or("").to_string();
        self.state.rename_card_id = Some(item.id);
        self.state.rename_card_input.set_text(cur_title);
        self.state.overlay = ActiveOverlay::RenameCard;
        self.state.focused = FocusedField::RenameCardInput;
        self.activate_for_input();
        self.invalidate();
    }

    fn save_renamed_card(&mut self, clear: bool) {
        let Some(id) = self.state.rename_card_id else {
            self.state.overlay = ActiveOverlay::None;
            self.state.focused = FocusedField::None;
            self.invalidate();
            return;
        };
        let lang = self.state.lang().to_string();
        let target_item = self
            .find_card_by_id(id)
            .or_else(|| self.state.db.get_item_by_id(id).ok().flatten());
        if let Some(it) = target_item {
            let trimmed = if clear {
                ""
            } else {
                self.state.rename_card_input.text.trim()
            };
            if trimmed.is_empty() {
                let def_sum = it.default_auto_summary();
                if self.state.db.update_item_summary(id, &def_sum).unwrap_or(false) {
                    self.state.set_toast(tr(&lang, "ToastCardRenameCleared"));
                }
            } else if self.state.db.update_item_summary(id, trimmed).unwrap_or(false) {
                self.state.set_toast(tr(&lang, "ToastCardRenamed"));
            }
        }
        self.state.overlay = ActiveOverlay::None;
        self.state.focused = FocusedField::None;
        self.state.rename_card_id = None;
        self.state.refresh_cards();
        if self.state.sidebar_view == SidebarView::Snippets || self.state.snippets_loaded {
            self.state.refresh_snippets();
        }
        self.db_dirty = false;
        play_copy_cue(&self.state.settings_mgr.settings);
        self.ensure_noactivate_style();
        self.invalidate();
    }

    fn find_snippet_by_id(&self, id: i64) -> Option<SnippetItem> {
        self.state
            .snippets
            .iter()
            .find(|s| s.id == id)
            .cloned()
            .or_else(|| {
                self.state
                    .linked_snippet_hits
                    .iter()
                    .find(|s| s.id == id)
                    .cloned()
            })
            .or_else(|| self.state.db.get_snippet_by_id(id).ok().flatten())
    }

    fn find_pinned_fav_by_id(&self, id: i64) -> Option<ClipboardItem> {
        self.state
            .pinned_favorites
            .iter()
            .find(|c| c.id == id)
            .cloned()
            .or_else(|| self.find_card_by_id(id))
            .or_else(|| self.state.db.get_item_by_id(id).ok().flatten())
    }

    fn open_snippet_editor(&mut self, existing: Option<&SnippetItem>) {
        self.cancel_hover_preview();
        self.cancel_recording_hotkey();
        self.state.refresh_snippet_alias_index();
        self.state.edit_card_is_code = false;
        if let Some(s) = existing {
            self.state.edit_snippet_id = Some(s.id);
            self.state.edit_snippet_title.set_text(s.title.clone());
            self.state.edit_snippet_folder.set_text(s.folder.clone());
            self.state.edit_snippet_alias.set_text(s.shortcut_alias.clone());
            self.state.edit_snippet_is_sensitive = s.is_sensitive;
            self.state.edit_body_input.set_text(&s.content);
            self.state.focused = FocusedField::EditCardBody;
        } else {
            self.state.edit_snippet_id = None;
            self.state.edit_snippet_title.clear();
            let default_folder = self
                .state
                .snippet_filter
                .strip_prefix("folder:")
                .unwrap_or("")
                .to_string();
            self.state.edit_snippet_folder.set_text(default_folder);
            self.state.edit_snippet_alias.clear();
            self.state.edit_snippet_is_sensitive = false;
            self.state.edit_body_input.set_text("");
            self.state.focused = FocusedField::SnippetTitle;
        }
        self.state.overlay = ActiveOverlay::EditSnippet;
        self.activate_for_input();
        self.invalidate();
    }

    fn open_snippet_editor_from_card(&mut self, item: &ClipboardItem) {
        const MAX_INLINE_EDITOR_BYTES: usize = 256 * 1024;
        let resolved = self.resolve_full_item(item);
        let item = resolved.as_ref();
        if item.is_image() || item.is_file() {
            let lang = self.state.lang().to_string();
            let title = custom_card_title(item)
                .map(str::to_string)
                .unwrap_or_else(|| item.default_auto_summary());
            let mut snip = SnippetItem {
                snippet_type: if item.is_image() { "Image" } else { "File" }.to_string(),
                title,
                content: item.content.clone(),
                folder: item.custom_tag.trim().to_string(),
                is_pinned: false,
                ..Default::default()
            };
            if self.state.db.insert_snippet(&mut snip).is_ok() {
                self.state.refresh_snippets();
                self.sync_text_expander_cache();
                play_copy_cue(&self.state.settings_mgr.settings);
                self.state.set_toast(tr(&lang, "ToastSnippetMediaSaved"));
                self.invalidate();
            }
            return;
        }
        if item.content.len() > MAX_INLINE_EDITOR_BYTES {
            let lang = self.state.lang().to_string();
            self.state.set_toast(tr(&lang, "ToastCardTooLargeToEdit"));
            self.invalidate();
            return;
        }
        self.cancel_hover_preview();
        self.cancel_recording_hotkey();
        self.state.refresh_snippet_alias_index();
        self.state.edit_card_is_code = false;
        self.state.edit_snippet_id = None;
        let sens_hit = inspect_if_sensitive(&item.content);
        let lang = self.state.lang().to_string();
        let prefill_title = custom_card_title(item)
            .map(str::to_string)
            .unwrap_or_else(|| {
                if let Some(ref info) = sens_hit {
                    tr(&lang, info.badge_key).to_string()
                } else {
                    Self::compact_preview_snippet(&item.content, 28)
                        .trim_end_matches('…')
                        .to_string()
                }
            });
        self.state.edit_snippet_title.set_text(prefill_title);
        self.state
            .edit_snippet_folder
            .set_text(item.custom_tag.trim().to_string());
        self.state.edit_snippet_alias.clear();
        self.state.edit_snippet_is_sensitive = sens_hit.is_some();
        self.state.edit_body_input.set_text(&item.content);
        self.state.overlay = ActiveOverlay::EditSnippet;
        self.state.focused = FocusedField::SnippetTitle;
        self.activate_for_input();
        self.invalidate();
    }

    fn save_snippet_from_modal(&mut self, paste_after: bool) {
        let lang = self.state.lang().to_string();
        let body = self.state.edit_body_input.text.clone();
        if body.trim().is_empty() {
            self.state.set_toast(tr(&lang, "ToastSnippetNeedBody"));
            self.state.focused = FocusedField::EditCardBody;
            self.invalidate();
            return;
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
            self.invalidate();
            return;
        }

        let is_sensitive = self.state.edit_snippet_is_sensitive;
        let saved_id = if let Some(id) = self.state.edit_snippet_id {
            let _ = self
                .state
                .db
                .update_snippet(id, &title, &body, &folder, &alias, is_sensitive);
            id
        } else {
            let mut item = SnippetItem {
                title,
                content: body,
                folder,
                shortcut_alias: alias.clone(),
                is_sensitive,
                ..Default::default()
            };
            self.state.db.insert_snippet(&mut item).unwrap_or(0)
        };
        if saved_id > 0 {
            self.state.revealed_snippet_masks.remove(&saved_id);
        }

        // If the user explicitly configured a valid ASCII trigger alias while Global Text Expander
        // was still turned off by default, auto-enable it and confirm via Toast so `;;alias ` works immediately!
        let mut auto_enabled_expander = false;
        if copybox_core::expander::is_valid_expander_alias(&alias)
            && !self.state.settings_mgr.settings.enable_text_expander
        {
            self.state.settings_mgr.settings.enable_text_expander = true;
            let _ = self.state.settings_mgr.save();
            auto_enabled_expander = true;
        }
        if auto_enabled_expander {
            let pref = self.state.effective_expander_prefix().to_string();
            self.state.set_toast(tr_fmt2(
                &lang,
                "ToastSnippetSavedAutoExpanderFmt",
                &pref,
                &alias,
            ));
        } else if self.state.edit_snippet_id.is_some() {
            self.state.set_toast(tr(&lang, "ToastSnippetUpdated"));
        } else {
            self.state.set_toast(tr(&lang, "ToastSnippetSaved"));
        }

        self.state.overlay = ActiveOverlay::None;
        self.state.focused = FocusedField::None;
        self.state.edit_snippet_id = None;
        self.state.clear_editor_buffers();
        self.state.refresh_snippets();
        self.sync_text_expander_cache();
        play_copy_cue(&self.state.settings_mgr.settings);
        if paste_after && saved_id > 0 {
            self.paste_snippet_by_id(saved_id);
        } else {
            self.ensure_noactivate_style();
            self.invalidate();
        }
    }

    fn load_queue_group_snippet(&mut self, snip: &SnippetItem) {
        let lang = self.state.lang().to_string();
        let steps = snip.queue_steps();
        if steps.is_empty() {
            return;
        }
        let _ = self.state.db.increment_snippet_use_count(snip.id);
        let prior = get_clipboard_text();
        self.state.paste_queue.clear();
        for (i, raw_step) in steps.iter().enumerate() {
            let expanded = expand_macros(raw_step, prior.as_deref(), None, &lang);
            let mut item = ClipboardItem {
                id: -(snip.id.abs().saturating_mul(1000) + i as i64 + 1),
                item_type: "Text".to_string(),
                content: expanded.clone(),
                summary: expanded.clone(),
                source_app: snip.display_title(),
                source_process: "CopyBox".to_string(),
                char_count: expanded.chars().count() as i64,
                ..Default::default()
            };
            item.summary = item.default_auto_summary();
            self.state.paste_queue.push_back(item);
        }
        self.sync_queue_runtime_state();
        self.state.refresh_snippets();
        let msg = tr_fmt1(&lang, "ToastQueueGroupLoaded", steps.len());
        self.state.set_toast(msg.clone());
        let badge = format!("{} 步", steps.len());
        self.show_queue_hud(HudTone::Collect, &badge, &snip.display_title(), &msg, 2200);
        self.invalidate();
    }

    fn save_current_queue_as_snippet_group(&mut self) {
        let lang = self.state.lang().to_string();
        let steps: Vec<String> = self
            .state
            .paste_queue
            .items()
            .iter()
            .filter(|it| !it.is_image())
            .map(|it| self.resolve_full_item(it).content.clone())
            .collect();
        if steps.len() < 2 {
            return;
        }
        let first_preview = Self::compact_preview_snippet(&steps[0], 14)
            .trim_end_matches('…')
            .to_string();
        let title = if lang == "en-US" {
            format!("Form Group: {} ({} steps)", first_preview, steps.len())
        } else {
            format!("连贴组：{}（{} 步）", first_preview, steps.len())
        };
        let mut snip = SnippetItem {
            snippet_type: "QueueGroup".to_string(),
            title,
            content: SnippetItem::encode_queue_steps(&steps),
            folder: if lang == "en-US" { "Groups" } else { "连贴组" }.to_string(),
            ..Default::default()
        };
        if self.state.db.insert_snippet(&mut snip).is_ok() {
            self.state.refresh_snippets();
            self.sync_text_expander_cache();
            play_copy_cue(&self.state.settings_mgr.settings);
            self.state
                .set_toast(tr_fmt1(&lang, "ToastQueueGroupSaved", steps.len()));
            self.invalidate();
        }
    }

    fn open_qr_overlay_for_text(&mut self, text: &str, source_card_id: Option<i64>) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return;
        }
        // Strictly align UI truncation warning, copied payload, and QR bytes on UTF-8 boundary (up to 858 bytes / V20-L)
        let qr_res = encode_to_matrix_checked(trimmed);
        self.cancel_hover_preview();
        self.state.qr_matrix = Some(qr_res.matrix);
        self.state.qr_text = qr_res.encoded_text;
        self.state.qr_truncated = qr_res.truncated;
        self.state.qr_source_card_id = source_card_id;
        self.state.overlay = ActiveOverlay::CardQrCode;
        self.state.focused = FocusedField::None;
        self.invalidate();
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
            self.state.backup_pwd_input.clear();
            self.ensure_noactivate_style();
            self.invalidate();
            return;
        }
        let pwd_owned = self.state.backup_pwd_input.text.trim().to_string();
        if use_password && pwd_owned.is_empty() {
            // NEVER silently downgrade "Encrypt & Export" to plaintext when password box is empty!
            self.state.set_toast(tr(&lang, "ToastBackupPwdRequired"));
            self.invalidate();
            return;
        }
        let pwd_opt = if use_password { Some(pwd_owned) } else { None };
        let path_buf = std::path::PathBuf::from(&path_str);
        let hwnd_raw = self.hwnd.0 as isize;
        let (tx, rx) = std::sync::mpsc::channel::<BackupJobResult>();
        self.pending_backup_rx = Some(rx);
        self.state.backup_pwd_busy = true;
        self.state.set_toast(tr(&lang, "ToastBackupWorking"));
        self.invalidate();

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
                unsafe {
                    let _ = PostMessageW(
                        HWND(hwnd_raw as *mut _),
                        WM_APP_BACKUP_DONE,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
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
                unsafe {
                    let _ = PostMessageW(
                        HWND(hwnd_raw as *mut _),
                        WM_APP_BACKUP_DONE,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            });
        }
    }

    fn start_update_check(&mut self, manual: bool) {
        if self.is_self_test {
            return;
        }
        if self.state.update_checking {
            if manual {
                self.pending_update_manual = true;
                let lang = self.state.lang().to_string();
                self.state.set_toast(tr(&lang, "UpdateStatusChecking"));
                self.invalidate();
            }
            return;
        }
        self.state.update_checking = true;
        self.pending_update_manual = manual;
        if manual {
            let lang = self.state.lang().to_string();
            self.state.set_toast(tr(&lang, "UpdateStatusChecking"));
            self.invalidate();
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.pending_update_rx = Some(rx);
        let hwnd_raw = self.hwnd.0 as isize;
        std::thread::spawn(move || {
            let res = check_latest_github_release();
            let _ = tx.send((manual, res));
            unsafe {
                let _ = PostMessageW(
                    HWND(hwnd_raw as *mut _),
                    WM_APP_UPDATE_CHECK_DONE,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        });
    }

    fn handle_update_check_done(&mut self) {
        self.state.update_checking = false;
        let upgraded_manual = std::mem::take(&mut self.pending_update_manual);
        let Some(rx) = self.pending_update_rx.take() else {
            return;
        };
        let Ok((orig_manual, result)) = rx.try_recv() else {
            return;
        };
        let manual = orig_manual || upgraded_manual;
        let lang = self.state.lang().to_string();
        match result {
            Ok(UpdateCheckOutcome::UpdateAvailable(info)) => {
                let ver = info.version.clone();
                self.state.available_update = Some(info);
                if manual {
                    self.state.update_banner_dismissed = false;
                    self.state.update_modal_scroll_y = 0.0;
                    self.state.focused = FocusedField::None;
                    self.state.overlay = ActiveOverlay::UpdateAvailable;
                    self.activate_for_input();
                    self.sync_noactivate_kb_hook_policy();
                    play_pop_cue(&self.state.settings_mgr.settings);
                } else {
                    let ignored = self
                        .state
                        .settings_mgr
                        .settings
                        .ignored_update_version
                        .trim();
                    if !ignored.is_empty() && ignored.eq_ignore_ascii_case(&ver) {
                        return;
                    }
                    self.state.update_banner_dismissed = false;
                }
                if self.is_effectively_visible() {
                    self.invalidate();
                }
            }
            Ok(UpdateCheckOutcome::UpToDate { .. }) => {
                self.state.available_update = None;
                self.state.update_banner_dismissed = false;
                if manual {
                    self.state.set_toast(tr_fmt1(
                        &lang,
                        "UpdateStatusUpToDateFmt",
                        copybox_core::APP_VERSION,
                    ));
                    self.invalidate();
                }
            }
            Err(err) => {
                if manual {
                    let key = match err {
                        UpdateCheckError::RateLimited => "UpdateStatusRateLimited",
                        UpdateCheckError::NoRelease => "UpdateStatusUpToDateFmt",
                        UpdateCheckError::Network | UpdateCheckError::Parse => {
                            "UpdateStatusFailedNet"
                        }
                    };
                    if err == UpdateCheckError::NoRelease {
                        self.state.set_toast(tr_fmt1(
                            &lang,
                            key,
                            copybox_core::APP_VERSION,
                        ));
                    } else {
                        self.state.set_toast(tr(&lang, key));
                    }
                    self.invalidate();
                }
            }
        }
    }

    fn handle_full_data_done(&mut self) {
        self.state.full_data_busy = false;
        let Some(rx) = self.pending_full_data_rx.take() else {
            self.invalidate();
            return;
        };
        let Ok(result) = rx.try_recv() else {
            self.invalidate();
            return;
        };
        let lang = self.state.lang().to_string();
        match result {
            FullDataJobResult::ExportOk(rep) => {
                play_pop_cue(&self.state.settings_mgr.settings);
                self.state.set_toast(tr_fmt3(
                    &lang,
                    "ToastFullDataExportDone",
                    rep.item_count,
                    rep.image_count,
                    rep.snippet_count,
                ));
            }
            FullDataJobResult::ImportOk(rep) => {
                let prev_minimal = self.state.settings_mgr.settings.minimal_ui_mode;
                let prev_wide = self.uses_wide_layout();
                let mut settings_restored = false;
                if let Some(incoming) = rep.imported_settings.as_ref() {
                    copybox_core::full_data_backup::merge_imported_full_data_settings(
                        &mut self.state.settings_mgr.settings,
                        incoming,
                    );
                    settings_restored = true;
                }
                if rep.items_added > 0 {
                    let unprotected = self.state.db.count_unprotected_items();
                    let cur = self.state.settings_mgr.settings.max_history_count;
                    if let Some(new_limit) = recommended_history_limit_after_import(cur, unprotected) {
                        self.state.settings_mgr.settings.max_history_count = new_limit;
                        settings_restored = true;
                    }
                }
                if settings_restored {
                    let _ = self.state.settings_mgr.save();
                    self.apply_imported_backup_settings_live(prev_minimal, prev_wide);
                } else {
                    self.state.reload_all();
                    self.sync_text_expander_cache();
                    self.has_pending_burns = self.state.db.has_pending_burn_items();
                    self.sync_burn_timer();
                }
                self.state.refresh_storage_usage();
                play_pop_cue(&self.state.settings_mgr.settings);
                self.state.set_toast(tr_fmt3(
                    &lang,
                    "ToastFullDataImportDone",
                    rep.items_added,
                    rep.images_copied,
                    rep.snippets_added,
                ));
            }
            FullDataJobResult::Err(err) => {
                self.state
                    .set_toast(tr_fmt1(&lang, "ToastFullDataFailed", err));
            }
        }
        self.invalidate();
    }

    fn handle_ditto_import_done(&mut self) {
        self.state.ditto_import_busy = false;
        let Some(rx) = self.pending_ditto_rx.take() else {
            self.invalidate();
            return;
        };
        let Ok(result) = rx.try_recv() else {
            self.invalidate();
            return;
        };
        let lang = self.state.lang().to_string();
        match result {
            Ok(report) => {
                let raised_limit = if report.imported > 0 {
                    let unprotected = self.state.db.count_unprotected_items();
                    let cur = self.state.settings_mgr.settings.max_history_count;
                    if let Some(new_limit) = recommended_history_limit_after_import(cur, unprotected) {
                        self.state.settings_mgr.settings.max_history_count = new_limit;
                        let _ = self.state.settings_mgr.save();
                        Some(new_limit)
                    } else {
                        None
                    }
                } else {
                    None
                };
                self.state.reload_all();
                self.state.refresh_storage_usage();
                if let Some(new_limit) = raised_limit {
                    let limit_lbl = if new_limit <= 0 {
                        tr(&lang, "MaxHistoryUnlimited").to_string()
                    } else {
                        new_limit.to_string()
                    };
                    self.state.set_toast(tr_fmt2(
                        &lang,
                        "ToastDittoImportDoneLimitRaisedFmt",
                        report.imported,
                        limit_lbl,
                    ));
                } else if report.skipped_unsupported > 0 {
                    self.state.set_toast(tr_fmt3(
                        &lang,
                        "ToastDittoImportDoneWithSkippedFmt",
                        report.imported,
                        report.skipped_duplicate,
                        report.skipped_unsupported,
                    ));
                } else {
                    self.state.set_toast(tr_fmt3(
                        &lang,
                        "ToastDittoImportDoneFmt",
                        report.imported,
                        report.tags_added,
                        report.skipped_duplicate,
                    ));
                }
            }
            Err(DittoImportError::NotFound) => {
                self.state.set_toast(tr(&lang, "ToastDittoImportNotFound"));
            }
            Err(DittoImportError::InvalidDatabase) => {
                self.state.set_toast(tr(&lang, "ToastDittoImportInvalid"));
            }
            Err(_) => {
                self.state.set_toast(tr(&lang, "ToastDittoImportFailed"));
            }
        }
        self.invalidate();
    }

    fn apply_imported_backup_settings_live(&mut self, prev_minimal: bool, prev_wide: bool) {
        self.state.reload_all();
        let pref = self.state.effective_expander_prefix().to_string();
        self.state.expander_prefix_input.set_text(&pref);
        self.sync_text_expander_cache();
        self.register_all_hotkeys();
        self.update_tray_tooltip();
        self.sync_tray_icon_visibility(false);
        self.has_pending_burns = self.state.db.has_pending_burn_items();
        self.sync_burn_timer();
        if !self.state.settings_mgr.settings.lan_fixed_token.is_empty() {
            let tok = self.state.settings_mgr.settings.lan_fixed_token.clone();
            let needs_sync = self
                .state
                .lan_server
                .as_ref()
                .is_some_and(|s| s.session_token != tok);
            if needs_sync {
                self.apply_lan_session_token(&tok);
            }
        }
        let now_minimal = self.state.settings_mgr.settings.minimal_ui_mode;
        let now_wide = self.uses_wide_layout();
        if prev_minimal != now_minimal || prev_wide != now_wide {
            if now_minimal {
                self.state.minimal_search_open = !self.state.search_input.text.is_empty();
            }
            if !now_wide {
                match self.state.overlay {
                    ActiveOverlay::CenteredSettings => {
                        self.state.overlay = ActiveOverlay::None;
                        self.state.sidebar_view = SidebarView::Settings;
                    }
                    ActiveOverlay::CenteredHotkeys => {
                        self.state.overlay = ActiveOverlay::None;
                        self.state.sidebar_view = SidebarView::Hotkeys;
                    }
                    _ => {}
                }
            } else {
                match self.state.sidebar_view {
                    SidebarView::Settings => {
                        self.state.sidebar_view = SidebarView::Clipboard;
                        self.state.overlay = ActiveOverlay::CenteredSettings;
                    }
                    SidebarView::Hotkeys => {
                        self.state.sidebar_view = SidebarView::Clipboard;
                        self.state.overlay = ActiveOverlay::CenteredHotkeys;
                    }
                    _ => {}
                }
            }
        }
        self.state.list_scroll_y = 0.0;
        self.state.snippet_scroll_y = 0.0;
        self.state.sidebar_layout_ver = 0;
        self.state.wide_layout_ver = 0;
        self.state.invalidate_minimal_layout();
        if self.styled_mode != self.window_mode()
            || (self.is_centered_mode()
                && self.styled_centered_taskbar
                    != self.state.settings_mgr.settings.centered_show_in_taskbar)
        {
            self.sync_window_mode_styles(self.is_effectively_visible());
        } else {
            self.apply_visual_chrome();
            self.sync_edge_poll_timer();
            self.apply_scale_change_live();
            if self.is_effectively_visible() {
                self.reposition_visible_window_live();
            }
        }
        self.sync_pin_window_theme();
    }

    fn handle_backup_job_done(&mut self) {
        self.state.backup_pwd_busy = false;
        let Some(rx) = self.pending_backup_rx.take() else {
            return;
        };
        let Ok(result) = rx.try_recv() else {
            self.invalidate();
            return;
        };
        let lang = self.state.lang().to_string();
        match result {
            BackupJobResult::ExportOk {
                tags,
                snips,
                encrypted,
            } => {
                self.state.overlay = ActiveOverlay::None;
                self.state.focused = FocusedField::None;
                self.state.backup_pwd_input.clear();
                self.state.backup_pwd_target_path.clear();
                self.ensure_noactivate_style();
                let key = if encrypted {
                    "ToastBackupEncryptedExported"
                } else {
                    "BackupExportDone"
                };
                self.state.set_toast(tr_fmt2(&lang, key, tags, snips));
            }
            BackupJobResult::ExportErr => {
                self.state.set_toast(tr(&lang, "ToastBackupExportFailed"));
            }
            BackupJobResult::ImportOk(pkg) => {
                let prev_minimal = self.state.settings_mgr.settings.minimal_ui_mode;
                let prev_wide = self.uses_wide_layout();
                match apply_backup_package(pkg, &mut self.state.settings_mgr, &self.state.db) {
                    Ok((tags, snips, _acts)) => {
                        self.state.overlay = ActiveOverlay::None;
                        self.state.focused = FocusedField::None;
                        self.state.backup_pwd_input.clear();
                        self.state.backup_pwd_target_path.clear();
                        self.ensure_noactivate_style();
                        self.apply_imported_backup_settings_live(prev_minimal, prev_wide);
                        self.state
                            .set_toast(tr_fmt2(&lang, "BackupImportDone", tags, snips));
                    }
                    Err(_) => {
                        self.state.set_toast(tr(&lang, "ToastBackupInvalidFile"));
                    }
                }
            }
            BackupJobResult::ImportWrongPwd => {
                self.state.set_toast(tr(&lang, "ToastBackupWrongPwd"));
                self.state.backup_pwd_input.clear();
            }
            BackupJobResult::ImportInvalidFile => {
                self.state.set_toast(tr(&lang, "ToastBackupInvalidFile"));
                self.state.backup_pwd_input.clear();
            }
        }
        self.invalidate();
    }

    /// Maps a client-area DIP point inside a rendered `draw_text_input` field to the exact UTF-8
    /// char index (accounting for bullet masking on `BackupPassword` and horizontal `scroll_x`).
    fn hit_test_single_text_field(&self, field: FocusedField, dip_x: f32, dip_y: f32) -> Option<usize> {
        let gfx = self.gfx.as_ref()?;
        let layout = self.state.text_field_layout(field)?;
        let tf = self.state.text_field(field)?;
        if field == FocusedField::BackupPassword {
            let masked = "•".repeat(tf.text.chars().count());
            return Some(gfx.hit_test_text_input(
                &masked,
                layout.role,
                (dip_x - layout.text_rect.x) + layout.scroll_x,
                dip_y - layout.text_rect.y,
                layout.text_rect.w,
                layout.multiline,
            ));
        }
        Some(gfx.hit_test_text_input(
            tf.text.as_str(),
            layout.role,
            (dip_x - layout.text_rect.x) + layout.scroll_x,
            dip_y - layout.text_rect.y,
            layout.text_rect.w,
            layout.multiline,
        ))
    }

    fn save_new_auto_rule(&mut self) {
        let lang = self.state.lang().to_string();
        let proc_m = self.state.add_rule_proc.text.trim().to_string();
        let kw_m = self.state.add_rule_keyword.text.trim().to_string();
        if proc_m.is_empty() && kw_m.is_empty() {
            self.state.set_toast(tr(&lang, "ToastRuleNeedCond"));
            self.invalidate();
            return;
        }
        if self.state.add_rule_regex && !kw_m.is_empty() && validate_rule_regex(&kw_m).is_err() {
            self.state.set_toast(tr(&lang, "ToastRuleInvalidRegex"));
            self.invalidate();
            return;
        }
        let name = self.state.add_rule_name.text.trim().to_string();
        let tag = self.state.add_rule_tag.text.trim().to_string();
        if tag.is_empty() && !self.state.add_rule_clean_url && !self.state.add_rule_pin {
            self.state.set_toast(tr(&lang, "ToastRuleNeedAction"));
            self.invalidate();
            return;
        }
        let resolved_name = if name.is_empty() {
            format!("{proc_m} {kw_m}").trim().to_string()
        } else {
            name
        };
        let was_edit = if let Some(idx) = self.state.edit_auto_rule_idx {
            if let Some(existing) = self
                .state
                .settings_mgr
                .settings
                .custom_auto_rules
                .get_mut(idx)
            {
                existing.name = resolved_name.clone();
                existing.match_process = proc_m.clone();
                existing.match_keyword = kw_m.clone();
                existing.is_regex = self.state.add_rule_regex;
                existing.action_tag = tag.clone();
                existing.action_clean_url = self.state.add_rule_clean_url;
                existing.action_pin = self.state.add_rule_pin;
                true
            } else {
                false
            }
        } else {
            false
        };
        if !was_edit {
            let rule = AutoRuleItem {
                name: resolved_name,
                enabled: true,
                match_process: proc_m,
                match_keyword: kw_m,
                is_regex: self.state.add_rule_regex,
                action_tag: tag,
                action_clean_url: self.state.add_rule_clean_url,
                action_pin: self.state.add_rule_pin,
                action_burn_mins: 0,
                ..Default::default()
            };
            self.state.settings_mgr.settings.custom_auto_rules.push(rule);
        }
        let _ = self.state.settings_mgr.save();
        self.state.edit_auto_rule_idx = None;
        self.state.overlay = ActiveOverlay::None;
        self.state.focused = FocusedField::None;
        self.ensure_noactivate_style();
        self.state.set_toast(tr(
            &lang,
            if was_edit {
                "ToastRuleUpdated"
            } else {
                "ToastRuleAdded"
            },
        ));
        self.invalidate();
    }

    fn paste_snippet_by_id(&mut self, id: i64) {
        self.paste_snippet_by_id_ex(id, false);
    }

    fn paste_snippet_by_id_ex(&mut self, id: i64, plain_text_only: bool) {
        let Some(snip) = self.find_snippet_by_id(id) else {
            return;
        };
        if snip.is_queue_group() {
            self.load_queue_group_snippet(&snip);
            return;
        }
        let _ = self.state.db.increment_snippet_use_count(id);
        let synth = snip.to_clipboard_item();
        self.state.refresh_snippets();
        self.paste_item(&synth, plain_text_only);
    }

    fn copy_snippet_by_id(&mut self, id: i64) {
        let Some(snip) = self.find_snippet_by_id(id) else {
            return;
        };
        let lang = self.state.lang().to_string();
        let mut synth = snip.to_clipboard_item();
        if snip.is_queue_group() {
            synth.content = snip.queue_steps().join("\r\n");
        }
        let Some(inputs) = self.resolve_template_inputs(&synth) else {
            return;
        };
        let _ = self.state.db.increment_snippet_use_count(id);
        self.state.refresh_snippets();
        let file_mode = self
            .state
            .settings_mgr
            .settings
            .effective_default_file_output_mode();
        if copy_item_to_clipboard_with_mode(
            &synth,
            &self.state.settings_mgr.settings,
            &self.state.clip_guard,
            inputs.as_ref(),
            false,
            file_mode,
        ) {
            play_copy_cue(&self.state.settings_mgr.settings);
            self.state.set_toast(tr(&lang, "ToastSnippetCopied"));
        }
    }

    fn handle_snippet_menu_choice(&mut self, snip: &SnippetItem, choice: SnippetMenuChoice) {
        let lang = self.state.lang().to_string();
        match choice {
            SnippetMenuChoice::Paste => {
                self.paste_snippet_by_id(snip.id);
                return;
            }
            SnippetMenuChoice::Copy => {
                self.copy_snippet_by_id(snip.id);
            }
            SnippetMenuChoice::Edit => {
                self.open_snippet_editor(Some(snip));
                return;
            }
            SnippetMenuChoice::ToggleReveal => {
                if !self.state.revealed_snippet_masks.remove(&snip.id) {
                    self.state.revealed_snippet_masks.insert(snip.id);
                }
            }
            SnippetMenuChoice::ToggleSensitive => {
                let enabled = self
                    .state
                    .db
                    .toggle_snippet_sensitive(snip.id)
                    .unwrap_or(false);
                if enabled {
                    self.state.revealed_snippet_masks.remove(&snip.id);
                    self.state.set_toast(tr(&lang, "ToastSnippetMaskOn"));
                } else {
                    self.state.revealed_snippet_masks.remove(&snip.id);
                    self.state.set_toast(tr(&lang, "ToastSnippetMaskOff"));
                }
                self.state.refresh_snippets();
            }
            SnippetMenuChoice::PinScreen => {
                self.pin_snippet_to_screen(snip);
            }
            SnippetMenuChoice::TogglePin => {
                let _ = self.state.db.toggle_snippet_pin(snip.id);
                self.state.refresh_snippets();
            }
            SnippetMenuChoice::MoveUp => {
                let scope: Vec<i64> = self.state.snippets.iter().map(|s| s.id).collect();
                if self
                    .state
                    .db
                    .move_snippet_order_in_scope(snip.id, -1, Some(&scope))
                    .unwrap_or(false)
                {
                    self.state.refresh_snippets();
                }
            }
            SnippetMenuChoice::MoveDown => {
                let scope: Vec<i64> = self.state.snippets.iter().map(|s| s.id).collect();
                if self
                    .state
                    .db
                    .move_snippet_order_in_scope(snip.id, 1, Some(&scope))
                    .unwrap_or(false)
                {
                    self.state.refresh_snippets();
                }
            }
            SnippetMenuChoice::Enqueue => {
                if snip.is_queue_group() {
                    self.load_queue_group_snippet(snip);
                    return;
                }
                let mut synth = snip.to_clipboard_item();
                let prior = get_clipboard_text();
                if !synth.is_image() && !synth.is_file() {
                    synth.content = expand_macros(&synth.content, prior.as_deref(), None, &lang);
                }
                self.state.paste_queue.toggle_card_by_id(synth);
                self.refresh_persistent_queue_hud();
            }
            SnippetMenuChoice::ShowQrCode => {
                let prior = get_clipboard_text();
                let text = if snip.is_queue_group() {
                    snip.queue_steps().join("\n")
                } else {
                    expand_macros(&snip.content, prior.as_deref(), None, &lang)
                };
                self.open_qr_overlay_for_text(&text, None);
                return;
            }
            SnippetMenuChoice::Delete => {
                self.request_delete_snippet(snip.id);
            }
        }
        self.invalidate();
    }

    fn apply_lan_session_token(&mut self, new_token: &str) {
        let applied = if let Some(ref mut srv) = self.state.lan_server {
            match srv.set_session_token(new_token) {
                Ok(clean) => {
                    let url = srv.pairing_url();
                    self.state.lan_qr = Some(encode_to_matrix(&url));
                    self.state.lan_status = url;
                    clean
                }
                Err(_) => return,
            }
        } else {
            new_token.trim().to_string()
        };
        self.state.lan_token_input.set_text(&applied);
    }

    fn reset_lan_token_to_random(&mut self) {
        let lang = self.state.lang().to_string();
        self.state.settings_mgr.settings.lan_fixed_token.clear();
        let _ = self.state.settings_mgr.save();
        let tok = generate_random_lan_token();
        self.apply_lan_session_token(&tok);
        if self.state.focused == FocusedField::LanToken {
            self.state.focused = FocusedField::None;
            self.state.dragging_text_field = None;
            self.ensure_noactivate_style();
        }
        self.state.set_toast(tr(&lang, "ToastLanTokenRandom"));
    }

    fn toggle_lan_server(&mut self) {
        if let Some(ref srv) = self.state.lan_server {
            if self.state.overlay == ActiveOverlay::LanSync {
                self.state.overlay = ActiveOverlay::None;
                self.state.focused = FocusedField::None;
                self.state.dragging_text_field = None;
                self.ensure_noactivate_style();
            } else {
                let tok = srv.session_token.clone();
                self.state.lan_token_input.set_text(&tok);
                self.state.overlay = ActiveOverlay::LanSync;
            }
            self.invalidate();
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
        let hwnd_raw = self.hwnd.0 as isize;
        let cb: Arc<dyn Fn(LanEvent) + Send + Sync> = Arc::new(move |ev| {
            q.lock().unwrap().push(ev);
            unsafe {
                let _ = PostMessageW(HWND(hwnd_raw as *mut _), WM_APP_LAN_EVENT, WPARAM(0), LPARAM(0));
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
        self.invalidate();
    }

    fn handle_slider_at(&mut self, action: &UiAction, px_dip: f32) {
        let ratio = if *action == UiAction::SliderFontSize {
            if let Some((px_l, px_w)) = self.slider_drag_px_track {
                let raw_x = px_dip * self.dpi_scale;
                ((raw_x - px_l) / px_w.max(1.0)).clamp(0.0, 1.0)
            } else {
                let track = self.state.slider_track_rect;
                if track.w <= 1.0 {
                    return;
                }
                ((px_dip - track.x) / track.w).clamp(0.0, 1.0)
            }
        } else {
            let track = self.state.slider_track_rect;
            if track.w <= 1.0 {
                return;
            }
            ((px_dip - track.x) / track.w).clamp(0.0, 1.0)
        };
        match action {
            UiAction::SliderBrightness => {
                let val = (ratio * 100.0).round() as i32;
                if val != self.state.brightness {
                    self.state.brightness = val;
                    self.last_slider_change = Instant::now();
                    PENDING_BRIGHTNESS.store(val, Ordering::SeqCst);
                    kick_hw_slider_worker();
                    self.invalidate();
                }
            }
            UiAction::SliderVolume => {
                let val = (ratio * 100.0).round() as i32;
                if val != self.state.volume {
                    self.state.volume = val;
                    self.state.vol_muted = false;
                    self.last_slider_change = Instant::now();
                    PENDING_VOLUME.store(val, Ordering::SeqCst);
                    kick_hw_slider_worker();
                    self.invalidate();
                }
            }
            UiAction::SliderOpacity => {
                // ratio 0.0 -> 0% transparency (1.0 opacity); ratio 1.0 -> 85% transparency (0.15 opacity)
                let transp = (ratio * 0.85).clamp(0.0, 0.85);
                let op = (1.0 - transp as f64).clamp(0.15, 1.0);
                self.state.settings_mgr.settings.window_opacity = op;
                self.apply_visual_chrome();
            self.sync_edge_poll_timer();
                if self.visible && self.uses_layered_surface() {
                    self.paint();
                    unsafe {
                        let _ = ValidateRect(self.hwnd, None);
                    }
                } else {
                    self.invalidate();
                }
            }
            UiAction::SliderSidebarEdgeDelay => {
                // Snap cleanly to 50 ms increments across 0..=2000 ms
                let steps = (ratio * 40.0).round().clamp(0.0, 40.0) as i32;
                let ms = steps * 50;
                if ms != self.state.settings_mgr.settings.sidebar_edge_delay_ms {
                    self.state.settings_mgr.settings.sidebar_edge_delay_ms = ms;
                    self.invalidate();
                }
            }
            UiAction::SliderSidebarHeight => {
                let pct = (45.0 + ratio * 55.0).round().clamp(45.0, 100.0) as i32;
                if pct != self.state.settings_mgr.settings.sidebar_height_percent {
                    self.state.settings_mgr.settings.sidebar_height_percent = pct;
                    self.apply_sidebar_geometry_live();
                }
            }
            UiAction::SliderFontSize => {
                let pct = (85.0 + ratio * 55.0).round().clamp(85.0, 140.0) as i32;
                if pct != self.state.settings_mgr.settings.font_size_percent {
                    self.state.settings_mgr.settings.font_size_percent = pct;
                    // Outer window stays stationary while internal UI & layout reflow smoothly in real time!
                    self.apply_scale_change_live();
                }
            }
            _ => {}
        }
    }

    fn lookup_card_for_delete(&self, id: i64) -> Option<ClipboardItem> {
        self.state
            .cards
            .iter()
            .find(|c| c.id == id)
            .or_else(|| self.state.pinned_favorites.iter().find(|c| c.id == id))
            .cloned()
            .or_else(|| self.state.db.get_item_by_id(id).ok().flatten())
    }

    fn request_delete_card(&mut self, id: i64) {
        if let Some(item) = self.lookup_card_for_delete(id) {
            if item.is_pinned {
                let preview = custom_card_title(&item)
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| {
                        if !item.summary.trim().is_empty() {
                            Self::compact_preview_snippet(&item.summary, 60)
                        } else {
                            Self::compact_preview_snippet(&item.content, 60)
                        }
                    });
                self.state.pending_delete_confirm =
                    Some(PendingDeleteConfirm::PinnedCard { id, preview });
                self.state.overlay = ActiveOverlay::ConfirmDelete;
                self.state.focused = FocusedField::None;
                self.activate_for_input();
                return;
            }
        }
        self.delete_cards_with_undo(&[id]);
    }

    fn request_delete_multi_cards(&mut self, ids: Vec<i64>) {
        if ids.is_empty() {
            return;
        }
        let mut unpinned_ids = Vec::with_capacity(ids.len());
        let mut pinned_count = 0usize;
        for &id in &ids {
            let is_pinned = self
                .lookup_card_for_delete(id)
                .map(|it| it.is_pinned)
                .unwrap_or(false);
            if is_pinned {
                pinned_count += 1;
            } else {
                unpinned_ids.push(id);
            }
        }
        if pinned_count > 0 {
            self.state.pending_delete_confirm = Some(PendingDeleteConfirm::BatchCards {
                all_ids: ids,
                unpinned_ids,
                pinned_count,
            });
            self.state.overlay = ActiveOverlay::ConfirmDelete;
            self.state.focused = FocusedField::None;
            self.activate_for_input();
            return;
        }
        self.state.clear_multi_select();
        self.delete_cards_with_undo(&ids);
    }

    fn request_delete_snippet(&mut self, id: i64) {
        let Some(snip) = self.find_snippet_by_id(id) else {
            return;
        };
        let title = if !snip.title.trim().is_empty() {
            let alias = snip.shortcut_alias.trim();
            if !alias.is_empty() {
                format!("{}  ({})", snip.title.trim(), alias)
            } else {
                snip.title.trim().to_string()
            }
        } else {
            Self::compact_preview_snippet(&snip.content, 60)
        };
        self.state.pending_delete_confirm = Some(PendingDeleteConfirm::Snippet { id, title });
        self.state.overlay = ActiveOverlay::ConfirmDelete;
        self.state.focused = FocusedField::None;
        self.activate_for_input();
    }

    fn delete_cards_with_undo(&mut self, ids: &[i64]) {
        if ids.is_empty() {
            return;
        }
        let backups = self
            .state
            .db
            .delete_items_with_backup(ids)
            .unwrap_or_default();
        for id in ids {
            self.state.paste_queue.remove_by_card_id(*id);
        }
        self.state.reload_all();
        self.state.refresh_storage_usage();
        if !backups.is_empty() {
            self.state.toast = None;
            self.state.set_undo_delete(backups);
            unsafe {
                let _ = SetTimer(self.hwnd, TIMER_UNDO_EXPIRE, 5100, None);
            }
        }
    }

    fn undo_last_delete(&mut self) {
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_UNDO_EXPIRE);
        }
        let Some(backups) = self.state.take_undo_delete() else {
            return;
        };
        let lang = self.state.lang().to_string();
        let restored = self
            .state
            .db
            .restore_deleted_backups(&backups)
            .unwrap_or(0);
        if restored > 0 {
            self.state.reload_all();
            self.state.refresh_storage_usage();
            play_pop_cue(&self.state.settings_mgr.settings);
            self.state
                .set_toast(tr_fmt1(&lang, "ToastUndoRestored", restored));
        }
        self.invalidate();
    }

    fn handle_card_menu_choice(&mut self, item: &ClipboardItem, choice: CardMenuChoice) {
        let lang = self.state.lang().to_string();
        match choice {
            CardMenuChoice::Copy => self.copy_item(item, false),
            CardMenuChoice::PastePlain => self.paste_item(item, true),
            CardMenuChoice::Edit => {
                self.open_card_editor(item);
                return;
            }
            CardMenuChoice::Rename => {
                self.open_card_rename_dialog(item);
                return;
            }
            CardMenuChoice::OpenUrl => {
                if let Some(url) = analyze_card_meta(&item.content, item.is_image(), item.is_file()).extracted_url {
                    if open_url_or_uri(&url) {
                        self.state.set_toast(tr(&lang, "ToastUrlOpened"));
                    }
                }
            }
            CardMenuChoice::OpenFile => {
                if let Some(first) = item.content.lines().map(str::trim).find(|s| !s.is_empty()) {
                    if open_file_in_shell(first) {
                        self.state.set_toast(tr(&lang, "ToastFileOpened"));
                    } else {
                        self.state.set_toast(tr(&lang, "ToastFileMissing"));
                    }
                }
            }
            CardMenuChoice::RevealInExplorer => {
                if let Some(first) = item.content.lines().map(str::trim).find(|s| !s.is_empty()) {
                    if reveal_file_in_explorer(first) {
                        self.state.set_toast(tr(&lang, "ToastFileRevealed"));
                    } else {
                        self.state.set_toast(tr(&lang, "ToastFileMissing"));
                    }
                }
            }
            CardMenuChoice::CopyFilePath => {
                self.copy_item(item, true);
                return;
            }
            CardMenuChoice::FormatJson => {
                let full = self.resolve_full_item(item);
                if full.content.len() > MAX_TEXT_TRANSFORM_BYTES {
                    self.state.set_toast(tr(&lang, "ToastTransformTooLarge"));
                } else if let Some(pretty) = try_format_json(&full.content) {
                    self.state.clip_guard.suppress_internal(1200);
                    if set_clipboard_text(&pretty) {
                        play_copy_cue(&self.state.settings_mgr.settings);
                        self.state.set_toast(tr(&lang, "ToastJsonFormatted"));
                    }
                }
            }
            CardMenuChoice::Transform(kind) => {
                let full = self.resolve_full_item(item);
                let max_bytes = match kind {
                    TextTransformKind::MarkdownExcelTable => MAX_TABLE_TRANSFORM_BYTES,
                    _ => MAX_TEXT_TRANSFORM_BYTES,
                };
                if full.content.len() > max_bytes {
                    self.state.set_toast(tr(&lang, "ToastTransformTooLarge"));
                } else if let Some(transformed) = apply_text_transform(&full.content, kind) {
                    self.state.clip_guard.suppress_internal(1200);
                    if set_clipboard_text(&transformed) {
                        play_copy_cue(&self.state.settings_mgr.settings);
                        let preview = Self::compact_preview_snippet(&transformed, 28);
                        self.state
                            .set_toast(tr_fmt1(&lang, "ToastTransformedCopied", preview));
                    }
                } else {
                    self.state.set_toast(tr(&lang, "ToastTransformNoChange"));
                }
            }
            CardMenuChoice::PinScreen => {
                self.pin_card_to_screen(item);
            }
            CardMenuChoice::ExtractOcr => self.run_single_ocr(item),
            CardMenuChoice::ToggleMask => {
                if !self.state.revealed_masks.remove(&item.id) {
                    self.state.revealed_masks.insert(item.id);
                }
                self.state.invalidate_minimal_layout();
            }
            CardMenuChoice::ToggleQueue => {
                self.state.paste_queue.toggle_card_by_id(item.clone());
                self.refresh_persistent_queue_hud();
            }
            CardMenuChoice::TogglePin => {
                let clearing_burn = !item.is_pinned && !item.expires_at.trim().is_empty();
                let _ = self.state.db.toggle_pin(item.id);
                self.state.reload_all();
                if clearing_burn {
                    self.has_pending_burns = self.state.db.has_pending_burn_items();
                    self.sync_burn_timer();
                    self.state.set_toast(tr(&lang, "ToastPinnedBurnCleared"));
                }
            }
            CardMenuChoice::SaveToSnippets => {
                self.open_snippet_editor_from_card(item);
                return;
            }
            CardMenuChoice::ShowQrCode => {
                self.open_qr_overlay_for_text(&item.content, Some(item.id));
                return;
            }
            CardMenuChoice::AssignTag(tag) => {
                let _ = self.state.db.set_item_custom_tag(item.id, &tag);
                self.state.reload_all();
            }
            CardMenuChoice::ClearTag => {
                let _ = self.state.db.set_item_custom_tag(item.id, "");
                self.state.reload_all();
            }
            CardMenuChoice::CreateNewTag => {
                self.state.add_tag_name.clear();
                self.state.add_tag_icon.set_text("#");
                self.state.add_tag_template.clear();
                self.state.overlay = ActiveOverlay::AddTag;
                self.state.focused = FocusedField::AddTagName;
                self.activate_for_input();
            }
            CardMenuChoice::Delete => {
                self.request_delete_card(item.id);
            }
        }
        self.invalidate();
    }

    fn run_single_ocr(&mut self, item: &ClipboardItem) {
        if !item.is_image() {
            return;
        }
        let lang = self.state.lang().to_string();
        let text = if item.has_ocr_text() {
            item.ocr_text.clone()
        } else {
            let txt = recognize_image_file(Path::new(&item.full_image_path));
            if !txt.is_empty() {
                let _ = self.state.db.update_item_ocr_text(item.id, &txt);
                self.state.reload_all();
            }
            txt
        };
        if !text.is_empty() {
            self.state.clip_guard.suppress_internal(1200);
            let _ = set_clipboard_text(&text);
            play_copy_cue(&self.state.settings_mgr.settings);
            self.state
                .set_toast(tr_fmt1(&lang, "OcrCopiedToast", text.chars().count()));
        }
        self.invalidate();
    }

    fn dispatch_action(&mut self, action: UiAction, click_x: f32) {
        let lang = self.state.lang().to_string();
        match action {
            UiAction::SwitchTab(view) => {
                if view == SidebarView::Actions
                    && !self.state.settings_mgr.settings.enable_legacy_system_actions
                {
                    return;
                }
                let prev_view = self.state.sidebar_view;
                self.cancel_recording_hotkey();
                self.clear_noactivate_search_mode();
                self.state.sidebar_view = view;
                self.state.focused = FocusedField::None;
                let linked = self.state.settings_mgr.settings.link_clipboard_and_snippets_search;
                if view == SidebarView::Snippets {
                    if linked && prev_view != SidebarView::Snippets {
                        let q = self.state.search_input.text.clone();
                        if self.state.snippet_search_input.text != q {
                            self.state.snippet_search_input.set_text(&q);
                            self.state.snippet_scroll_y = 0.0;
                        }
                    }
                    self.state.refresh_snippets();
                } else {
                    if linked && view == SidebarView::Clipboard {
                        if prev_view == SidebarView::Snippets {
                            let q = self.state.snippet_search_input.text.clone();
                            if self.state.search_input.text != q {
                                self.state.search_input.set_text(&q);
                                self.state.list_scroll_y = 0.0;
                                self.state.selected_index = 0;
                            }
                        }
                        self.state.refresh_cards();
                    }
                    self.state.release_snippets_cache();
                }
                self.sync_hw_timer();
            }
            UiAction::OpenSettings => {
                self.cancel_recording_hotkey();
                self.exit_search_and_focus();
                self.state.settings_scroll_y = 0.0;
                self.state.refresh_storage_usage();
                self.state.refresh_startup_diagnostics();
                if self.uses_compact_layout() {
                    self.state.sidebar_view = SidebarView::Settings;
                    self.sync_hw_timer();
                } else {
                    self.state.overlay = if self.state.overlay == ActiveOverlay::CenteredSettings
                        || self.state.overlay == ActiveOverlay::CenteredHotkeys
                    {
                        ActiveOverlay::None
                    } else {
                        ActiveOverlay::CenteredSettings
                    };
                }
                self.sync_noactivate_kb_hook_policy();
            }
            UiAction::CloseSettings => {
                self.cancel_recording_hotkey();
                self.exit_search_and_focus();
                let eff_pref = self.state.effective_expander_prefix().to_string();
                self.state.expander_prefix_input.set_text(&eff_pref);
                self.state.settings_search_input.clear();
                self.state.settings_scroll_y = 0.0;
                if self.uses_compact_layout() {
                    self.state.sidebar_view = SidebarView::Clipboard;
                    if self.state.settings_mgr.settings.link_clipboard_and_snippets_search {
                        self.state.refresh_cards();
                    }
                } else if self.state.overlay == ActiveOverlay::CenteredSettings
                    || self.state.overlay == ActiveOverlay::CenteredHotkeys
                {
                    self.state.overlay = ActiveOverlay::None;
                }
                self.sync_noactivate_kb_hook_policy();
            }
            UiAction::OpenHotkeysView => {
                self.cancel_recording_hotkey();
                self.exit_search_and_focus();
                self.state.hotkeys_scroll_y = 0.0;
                if self.uses_compact_layout() {
                    self.state.sidebar_view = SidebarView::Hotkeys;
                } else {
                    self.state.overlay = ActiveOverlay::CenteredHotkeys;
                }
                self.sync_noactivate_kb_hook_policy();
            }
            UiAction::CloseHotkeysView => {
                self.cancel_recording_hotkey();
                self.exit_search_and_focus();
                if self.uses_compact_layout() {
                    self.state.sidebar_view = SidebarView::Settings;
                } else {
                    self.state.overlay = ActiveOverlay::CenteredSettings;
                }
            }
            UiAction::StartRecordHotkey(hk_act) => {
                self.start_recording_hotkey(hk_act);
            }
            UiAction::ClearHotkey(hk_act) => {
                self.cancel_recording_hotkey();
                set_binding(&mut self.state.settings_mgr.settings, hk_act, "");
                let _ = self.state.settings_mgr.save();
                self.register_all_hotkeys();
                self.update_tray_tooltip();
                self.state.set_toast(tr(&lang, "HotkeysClearedToast"));
            }
            UiAction::ResetAllHotkeys => {
                self.cancel_recording_hotkey();
                reset_all_bindings(&mut self.state.settings_mgr.settings);
                let _ = self.state.settings_mgr.save();
                self.register_all_hotkeys();
                self.update_tray_tooltip();
                self.state.set_toast(tr(&lang, "HotkeysResetDoneToast"));
            }
            UiAction::TogglePinWindow => {
                self.state.is_pinned = !self.state.is_pinned;
                self.sync_noactivate_kb_flags();
                if self.visible {
                    self.sync_window_topmost_zorder(true, self.state.is_pinned);
                    if self.is_centered_mode() {
                        self.sync_centered_dismiss_guards();
                    } else if self.state.is_pinned {
                        unsafe {
                            let _ = SetTimer(self.hwnd, TIMER_CLICK_OUTSIDE, 25, None);
                        }
                    }
                    if unsafe { GetForegroundWindow() != self.hwnd } {
                        self.install_noactivate_kb_hook();
                    }
                    self.sync_tray_icon_visibility(false);
                }
            }
            UiAction::ToggleLanOverlay => self.toggle_lan_server(),
            UiAction::QuickToggleTheme => {
                let next = if is_light_theme_with_system(
                    &self.state.settings_mgr.settings.theme_mode,
                    self.state.system_is_light_theme,
                ) {
                    "Dark"
                } else {
                    "Light"
                };
                self.state.settings_mgr.settings.theme_mode = next.to_string();
                let _ = self.state.settings_mgr.save();
                self.apply_visual_chrome();
            self.sync_edge_poll_timer();
            }
            UiAction::MinimizeWindow => {
                if self.centered_uses_taskbar() {
                    self.minimize_centered_to_taskbar(true);
                    return;
                } else {
                    self.hide_window(true);
                    return;
                }
            }
            UiAction::CloseWindow => {
                let ca = &self.state.settings_mgr.settings.close_action;
                if ca.eq_ignore_ascii_case("Exit") || ca.eq_ignore_ascii_case("ExitApp") {
                    self.request_exit();
                    return;
                } else {
                    self.hide_window(true);
                    return;
                }
            }
            UiAction::DragWindowHeader => {
                // Handled directly in WM_LBUTTONDOWN via zero-focus-steal ActiveWindowMove
                return;
            }
            UiAction::FocusField(f) => {
                self.focus_field_smart(f);
                if f != FocusedField::None {
                    if let Some(tf) = self.state.active_text_field_mut() {
                        tf.clear_selection();
                    }
                }
            }
            UiAction::ClearSearch => {
                self.state.search_input.clear();
                self.state.list_scroll_y = 0.0;
                if self.state.settings_mgr.settings.link_clipboard_and_snippets_search {
                    self.state.snippet_search_input.clear();
                    self.state.snippet_scroll_y = 0.0;
                    self.state.linked_snippet_hits.clear();
                    self.state.linked_clipboard_hits.clear();
                }
                self.state.refresh_cards();
            }
            UiAction::SelectCategory(cat) => {
                if self.uses_minimal_layout() && self.state.sidebar_view != SidebarView::Clipboard {
                    if matches!(
                        self.state.sidebar_view,
                        SidebarView::Settings | SidebarView::Hotkeys
                    ) {
                        self.cancel_recording_hotkey();
                        self.state.settings_search_input.clear();
                        self.exit_search_and_focus();
                    }
                    self.state.sidebar_view = SidebarView::Clipboard;
                    self.sync_hw_timer();
                }
                self.state.active_category = cat;
                self.state.list_scroll_y = 0.0;
                self.state.selected_index = 0;
                self.state.refresh_cards();
            }
            UiAction::DeleteCustomTag(tag) => {
                let _ = self.state.db.delete_custom_tag(&tag);
                if self.state.active_category == format!("tag:{tag}") {
                    self.state.active_category = "all".to_string();
                }
                self.state.reload_all();
            }
            UiAction::OpenAddTagOverlay => {
                self.state.add_tag_name.clear();
                self.state.add_tag_icon.set_text("#");
                self.state.add_tag_template.clear();
                self.state.overlay = ActiveOverlay::AddTag;
                self.state.focused = FocusedField::AddTagName;
                self.activate_for_input();
            }
            UiAction::ToggleCompactListMode => {
                let next = self.state.settings_mgr.settings.next_card_density();
                self.state.settings_mgr.settings.set_card_density(next);
                if next != "SingleLine" {
                    self.state.last_card_density = next;
                }
                let _ = self.state.settings_mgr.save();
                self.cancel_hover_preview();
                self.state.bump_cards_version();
                self.state.list_scroll_y = 0.0;
                let lbl_key = match next {
                    "Compact" => "CardDensityCompact",
                    "SingleLine" => "CardDensitySingleLine",
                    _ => "CardDensityComfortable",
                };
                self.state
                    .set_toast(tr_fmt1(&lang, "ToastCardDensityFmt", tr(&lang, lbl_key)));
                play_pop_cue(&self.state.settings_mgr.settings);
            }
            UiAction::SetCardDensity(density) => {
                if !density.eq_ignore_ascii_case("SingleLine") {
                    self.state.last_card_density = if density.eq_ignore_ascii_case("Compact") {
                        "Compact"
                    } else {
                        "Comfortable"
                    };
                }
                self.state.settings_mgr.settings.set_card_density(density);
                let _ = self.state.settings_mgr.save();
                self.cancel_hover_preview();
                self.state.bump_cards_version();
                self.state.list_scroll_y = 0.0;
                play_pop_cue(&self.state.settings_mgr.settings);
            }
            UiAction::SetCardSourceDisplayMode(mode) => {
                self.state
                    .settings_mgr
                    .settings
                    .set_card_source_display_mode(mode);
                let _ = self.state.settings_mgr.save();
                self.state.bump_cards_version();
                let key = if self
                    .state
                    .settings_mgr
                    .settings
                    .is_card_source_icon_mode()
                {
                    "ToastCardSourceIcon"
                } else {
                    "ToastCardSourceText"
                };
                self.state.set_toast(tr(&lang, key));
                play_pop_cue(&self.state.settings_mgr.settings);
            }
            UiAction::ToggleScratchpad => {
                self.state.scratchpad_expanded = !self.state.scratchpad_expanded;
                if self.state.scratchpad_expanded {
                    self.state.focused = FocusedField::Scratchpad;
                    self.activate_for_input();
                } else {
                    self.state.focused = FocusedField::None;
                    self.ensure_noactivate_style();
                }
            }
            UiAction::CopyScratchpad => {
                let txt = self.state.scratchpad_input.text.clone();
                if !txt.trim().is_empty() {
                    self.state.clip_guard.suppress_internal(1200);
                    let _ = set_clipboard_text(&txt);
                    play_copy_cue(&self.state.settings_mgr.settings);
                    self.state.set_toast(tr(&lang, "ToastCopied"));
                }
            }
            UiAction::ClearScratchpad => {
                self.state.scratchpad_input.clear();
                self.state.settings_mgr.settings.scratchpad_content.clear();
                let _ = self.state.settings_mgr.save();
            }
            UiAction::ToggleMultiSelectMode => {
                if self.state.multi_select_mode || !self.state.selected_card_ids.is_empty() {
                    self.state.clear_multi_select();
                } else {
                    self.state.multi_select_mode = true;
                }
            }
            UiAction::ToggleCardMultiSelect(idx) => {
                self.state.toggle_multi_select_card(idx);
            }
            UiAction::MultiToggleSelectAll => {
                self.state.toggle_select_all_visible_cards();
            }
            UiAction::MultiCopyMerged => {
                let items = self.state.selected_multi_items();
                if !items.is_empty() {
                    let count = items.len();
                    let mode = self.effective_multi_file_mode(&items);
                    let (ok, as_files) = copy_multiple_items_to_clipboard_with_mode(
                        &items,
                        &self.state.settings_mgr.settings,
                        &self.state.clip_guard,
                        mode,
                    );
                    if ok {
                        play_copy_cue(&self.state.settings_mgr.settings);
                        let key = if as_files {
                            "MultiFilesCopiedToast"
                        } else {
                            "MultiCopiedToast"
                        };
                        self.state.set_toast(tr_fmt1(&lang, key, count));
                    }
                }
            }
            UiAction::MultiPasteMerged => {
                if self.state.noactivate_search_mode {
                    self.clear_noactivate_search_mode();
                    self.state.focused = FocusedField::None;
                }
                let items = self.state.selected_multi_items();
                if !items.is_empty() {
                    let count = items.len();
                    let target = self.state.target_hwnd;
                    let settings = self.state.settings_mgr.settings.clone();
                    let guard = self.state.clip_guard.clone();
                    let keep_open = self.state.is_pinned;
                    let mode = self.effective_multi_file_mode(&items);
                    let (ok, as_files) = paste_multiple_items_to_target_with_mode(
                        &items,
                        target,
                        &settings,
                        &guard,
                        mode,
                        || {
                            if !keep_open {
                                self.dismiss_window(false);
                            }
                        },
                    );
                    if ok {
                        self.state.clear_multi_select();
                        if keep_open {
                            let key = if as_files {
                                "MultiFilesCopiedToast"
                            } else {
                                "MultiCopiedToast"
                            };
                            self.state.set_toast(tr_fmt1(&lang, key, count));
                        }
                    }
                }
            }
            UiAction::MultiAddToQueue => {
                let items = self.state.selected_multi_items();
                let added = items.len();
                for it in items {
                    self.state.paste_queue.push_back(it);
                }
                if added > 0 {
                    self.state.set_toast(tr_fmt1(&lang, "MultiQueuedToast", added));
                }
                self.state.clear_multi_select();
            }
            UiAction::MultiDeleteSelected => {
                let ids = self.state.selected_card_ids.clone();
                if !ids.is_empty() {
                    self.request_delete_multi_cards(ids);
                }
            }
            UiAction::ClearMultiSelect => {
                self.state.clear_multi_select();
            }
            UiAction::CycleMultiCopySeparator => {
                let next = match self.state.settings_mgr.settings.multi_copy_separator.as_str() {
                    "\n" => " ",
                    " " => "\t",
                    "\t" => ", ",
                    _ => "\n",
                };
                self.state.settings_mgr.settings.multi_copy_separator = next.to_string();
                let _ = self.state.settings_mgr.save();
            }
            UiAction::ToggleExternalBatch => {
                self.toggle_external_batch();
                return;
            }
            UiAction::ExternalBatchToggleMode => {
                let next = if self.state.settings_mgr.settings.external_batch_auto_queue() {
                    "Merge"
                } else {
                    "Queue"
                };
                self.state.settings_mgr.settings.external_batch_mode = next.to_string();
                let _ = self.state.settings_mgr.save();
                if next == "Queue"
                    && self.state.external_batch_active
                    && self.state.paste_queue.is_empty()
                    && !self.state.external_batch_items.is_empty()
                {
                    let items = self.state.external_batch_items.clone();
                    for it in items {
                        self.state.paste_queue.push_back(it);
                    }
                }
            }
            UiAction::ExternalBatchUndoLast => {
                let auto_queue = self.state.settings_mgr.settings.external_batch_auto_queue();
                let mut undid = false;
                if auto_queue {
                    if self.state.paste_queue.undo_last().is_some() {
                        let _ = self.state.external_batch_items.pop();
                        undid = true;
                    }
                } else if self.state.external_batch_items.pop().is_some() {
                    undid = true;
                    if !self.state.external_batch_items.is_empty() {
                        let _ = copy_multiple_items_to_clipboard(
                            &self.state.external_batch_items,
                            &self.state.settings_mgr.settings,
                            &self.state.clip_guard,
                        );
                    }
                }
                if undid {
                    self.update_tray_tooltip();
                    self.state.set_toast(tr(&lang, "QueueUndoToast"));
                }
            }
            UiAction::ExternalBatchCopyMerged => {
                let items = self.state.external_batch_items.clone();
                if !items.is_empty() {
                    let count = items.len();
                    let (ok, as_files) = copy_multiple_items_to_clipboard(
                        &items,
                        &self.state.settings_mgr.settings,
                        &self.state.clip_guard,
                    );
                    if ok {
                        play_copy_cue(&self.state.settings_mgr.settings);
                        let key = if as_files {
                            "MultiFilesCopiedToast"
                        } else {
                            "MultiCopiedToast"
                        };
                        self.state.set_toast(tr_fmt1(&lang, key, count));
                    }
                }
            }
            UiAction::ExternalBatchQueue => {
                let items = self.state.external_batch_items.clone();
                let added = items.len();
                for it in items {
                    self.state.paste_queue.push_back(it);
                }
                self.state.external_batch_active = false;
                self.update_tray_tooltip();
                if added > 0 {
                    self.state.set_toast(tr_fmt1(&lang, "MultiQueuedToast", added));
                }
            }
            UiAction::ExternalBatchStop => {
                self.state.external_batch_active = false;
                self.update_tray_tooltip();
                self.state.set_toast(tr(&lang, "ExtBatchOffToast"));
            }
            UiAction::ToggleQueueExpanded => {
                self.state.queue_expanded = !self.state.queue_expanded;
                self.state.queue_drawer_offset = 0;
            }
            UiAction::PasteNextQueue => {
                self.execute_paste_next_queue(false);
                return;
            }
            UiAction::StepBackQueue => {
                self.execute_step_back_queue(false);
                return;
            }
            UiAction::DismissStepBackBanner => {
                self.state.paste_queue.clear();
                self.refresh_persistent_queue_hud();
            }
            UiAction::SkipNextQueue => {
                if let Some((_skipped, next)) = self.state.paste_queue.skip_next() {
                    let mask_sens = self.state.settings_mgr.settings.auto_mask_sensitive_data;
                    let title = tr(&lang, "QueueSkippedHudTitle").to_string();
                    let sub = next
                        .as_ref()
                        .map(|n| tr_fmt1(&lang, "QueueNextPrefix", &format_queue_preview(n, mask_sens, 34)))
                        .unwrap_or_default();
                    self.show_queue_hud(HudTone::Neutral, "跳过", &title, &sub, 1400);
                    if self.state.paste_queue.is_empty() {
                        self.state.queue_expanded = false;
                    }
                    self.sync_queue_runtime_state();
                }
            }
            UiAction::PasteAllQueue => {
                self.execute_paste_all_queue(false);
                return;
            }
            UiAction::UndoLastQueue => {
                if self.state.paste_queue.undo_last().is_some() {
                    self.state.set_toast(tr(&lang, "QueueUndoToast"));
                    if self.state.paste_queue.is_empty() {
                        self.state.queue_expanded = false;
                    }
                    self.refresh_persistent_queue_hud();
                }
            }
            UiAction::ToggleQueueOrder => {
                let rev = self.state.paste_queue.toggle_reverse();
                self.state.settings_mgr.settings.queue_paste_reverse = rev;
                let _ = self.state.settings_mgr.save();
                self.refresh_persistent_queue_hud();
            }
            UiAction::ToggleQueueLoop => {
                let lp = self.state.paste_queue.toggle_loop_mode();
                self.state.settings_mgr.settings.queue_loop_mode = lp;
                if lp && self.state.settings_mgr.settings.queue_persist_in_loop {
                    self.state.settings_mgr.settings.persisted_queue_ids =
                        self.state.paste_queue.persisted_ids();
                }
                let _ = self.state.settings_mgr.save();
                self.refresh_persistent_queue_hud();
            }
            UiAction::ToggleQueueBatchSep => {
                let next = if self.state.settings_mgr.settings.queue_batch_uses_enter() {
                    "Tab"
                } else {
                    "Enter"
                };
                self.state.settings_mgr.settings.queue_batch_paste_separator = next.to_string();
                let _ = self.state.settings_mgr.save();
            }
            UiAction::QueueMoveSlot(disp_idx, delta) => {
                let _ = self.state.paste_queue.move_display_slot(disp_idx, delta);
                self.refresh_persistent_queue_hud();
            }
            UiAction::QueueRemoveSlot(disp_idx) => {
                let _ = self.state.paste_queue.remove_display_slot(disp_idx);
                if self.state.paste_queue.is_empty() {
                    self.state.queue_expanded = false;
                }
                self.refresh_persistent_queue_hud();
            }
            UiAction::QueueJumpPasteSlot(disp_idx) => {
                self.execute_jump_paste_queue_slot(disp_idx);
                return;
            }
            UiAction::QueueDrawerPage(delta) => {
                let total = self.state.paste_queue.len();
                let max_off = total.saturating_sub(6);
                let cur = self.state.queue_drawer_offset as isize;
                let next = (cur + delta * 6).clamp(0, max_off as isize) as usize;
                self.state.queue_drawer_offset = next;
            }
            UiAction::SaveQueueAsSnippetGroup => {
                self.save_current_queue_as_snippet_group();
                return;
            }
            UiAction::ClearQueue => {
                self.state.paste_queue.clear();
                self.state.queue_expanded = false;
                self.state.queue_drawer_offset = 0;
                self.refresh_persistent_queue_hud();
            }
            UiAction::SelectCard(idx) => {
                self.state.selected_index = idx;
                // Keep Minimal search bar height stable across mouse-down -> mouse-up so
                // clicking a card never shifts the list upward and cancels single-click paste!
                self.exit_search_focus_keep_layout();
            }
            UiAction::CardToggleMask(id) => {
                if !self.state.revealed_masks.remove(&id) {
                    self.state.revealed_masks.insert(id);
                }
                self.state.invalidate_minimal_row_by_id(id);
            }
            UiAction::CardExtractOcr(id) => {
                if let Some(it) = self.find_card_by_id(id) {
                    self.run_single_ocr(&it);
                }
            }
            UiAction::CardPinScreen(id) => {
                let target = self
                    .find_card_by_id(id)
                    .or_else(|| self.state.pinned_favorites.iter().find(|c| c.id == id).cloned());
                if let Some(it) = target {
                    self.pin_card_to_screen(&it);
                }
            }
            UiAction::CardOpenUrl(id) => {
                if let Some(it) = self.find_card_by_id(id) {
                    if let Some(u) = analyze_card_meta(&it.content, false, false).extracted_url {
                        if open_url_or_uri(&u) {
                            self.state.set_toast(tr(&lang, "ToastUrlOpened"));
                        }
                    }
                }
            }
            UiAction::CardOpenFile(id) => {
                if let Some(it) = self.find_card_by_id(id) {
                    if let Some(first) = it.content.lines().map(str::trim).find(|s| !s.is_empty()) {
                        if open_file_in_shell(first) {
                            self.state.set_toast(tr(&lang, "ToastFileOpened"));
                        } else {
                            self.state.set_toast(tr(&lang, "ToastFileMissing"));
                        }
                    }
                }
            }
            UiAction::CardRevealFile(id) => {
                if let Some(it) = self.find_card_by_id(id) {
                    if let Some(first) = it.content.lines().map(str::trim).find(|s| !s.is_empty()) {
                        if reveal_file_in_explorer(first) {
                            self.state.set_toast(tr(&lang, "ToastFileRevealed"));
                        } else {
                            self.state.set_toast(tr(&lang, "ToastFileMissing"));
                        }
                    }
                }
            }
            UiAction::CardCopyFilePath(id) => {
                if let Some(it) = self.find_card_by_id(id) {
                    self.copy_item(&it, true);
                }
            }
            UiAction::SetCardFileMode(id, mode) => {
                self.state.file_card_modes.insert(id, mode);
            }
            UiAction::SetCardRichMode(id, mode) => {
                self.state.rich_card_modes.insert(id, mode);
            }
            UiAction::CardCopy(id) => {
                if let Some(it) = self.find_card_by_id(id) {
                    self.copy_item(&it, false);
                }
            }
            UiAction::CardEdit(id) => {
                if let Some(it) = self.find_card_by_id(id) {
                    self.open_card_editor(&it);
                    return;
                }
            }
            UiAction::CardRename(id) => {
                if let Some(it) = self.find_card_by_id(id) {
                    self.open_card_rename_dialog(&it);
                    return;
                }
            }
            UiAction::CardTogglePin(id) => {
                let clearing_burn = self
                    .find_card_by_id(id)
                    .is_some_and(|it| !it.is_pinned && !it.expires_at.trim().is_empty());
                let _ = self.state.db.toggle_pin(id);
                self.state.reload_all();
                if clearing_burn {
                    self.has_pending_burns = self.state.db.has_pending_burn_items();
                    self.sync_burn_timer();
                    self.state.set_toast(tr(&lang, "ToastPinnedBurnCleared"));
                }
            }
            UiAction::CardAssignTagMenu(id) => {
                if let Some(it) = self.find_card_by_id(id) {
                    if self.ensure_gfx_ready() {
                        self.cancel_hover_preview();
                        self.in_modal_dialog = true;
                        let choice = self.gfx.as_ref().and_then(|gfx| {
                            show_tag_assign_menu(
                                gfx,
                                &self.state,
                                &lang,
                                &it,
                                &self.state.custom_tags,
                            )
                        });
                        self.finish_modal_popup_guard();
                        if let Some(ch) = choice {
                            self.handle_card_menu_choice(&it, ch);
                        }
                    }
                }
            }
            UiAction::CardContextMenu(id) => {
                if let Some(it) = self.find_card_by_id(id) {
                    if self.ensure_gfx_ready() {
                        let in_q = self.state.paste_queue.contains_card_id(id);
                        let rev = self.state.revealed_masks.contains(&id);
                        let auto_m = self.state.settings_mgr.settings.auto_mask_sensitive_data;
                        self.cancel_hover_preview();
                        self.in_modal_dialog = true;
                        let choice = self.gfx.as_ref().and_then(|gfx| {
                            show_card_context_menu(
                                gfx,
                                &self.state,
                                &lang,
                                &it,
                                &self.state.custom_tags,
                                in_q,
                                auto_m,
                                rev,
                            )
                        });
                        self.finish_modal_popup_guard();
                        if let Some(ch) = choice {
                            self.handle_card_menu_choice(&it, ch);
                        }
                    }
                }
            }
            UiAction::CardDelete(id) => {
                self.request_delete_card(id);
            }
            UiAction::ClearSnippetSearch => {
                self.state.snippet_search_input.clear();
                self.state.snippet_scroll_y = 0.0;
                if self.state.settings_mgr.settings.link_clipboard_and_snippets_search {
                    self.state.search_input.clear();
                    self.state.list_scroll_y = 0.0;
                    self.state.linked_snippet_hits.clear();
                    self.state.linked_clipboard_hits.clear();
                    self.state.refresh_cards();
                }
                self.state.refresh_snippets();
            }
            UiAction::SelectSnippetFilter(f) => {
                self.state.snippet_filter = f;
                self.state.snippet_scroll_y = 0.0;
                self.state.refresh_snippets();
            }
            UiAction::OpenNewSnippetOverlay => {
                self.open_snippet_editor(None);
                return;
            }
            UiAction::OpenEditSnippetOverlay(id) => {
                if let Some(s) = self.find_snippet_by_id(id) {
                    self.open_snippet_editor(Some(&s));
                    return;
                }
            }
            UiAction::SaveCardToSnippets(card_id) => {
                if let Some(it) = self.find_card_by_id(card_id) {
                    self.open_snippet_editor_from_card(&it);
                    return;
                }
            }
            UiAction::SeedStarterSnippets => {
                let added = self.state.db.insert_starter_snippets(&lang).unwrap_or(0);
                self.state.refresh_snippets();
                self.sync_text_expander_cache();
                if added > 0 {
                    self.state
                        .set_toast(tr_fmt1(&lang, "ToastSnippetSeeded", added));
                }
            }
            UiAction::SnippetActivate(id) => {
                if self.state.settings_mgr.settings.single_click_paste {
                    self.paste_snippet_by_id(id);
                    return;
                } else {
                    self.copy_snippet_by_id(id);
                }
            }
            UiAction::SnippetPaste(id) => {
                self.paste_snippet_by_id(id);
                return;
            }
            UiAction::SnippetCopy(id) => {
                self.copy_snippet_by_id(id);
            }
            UiAction::SnippetTogglePin(id) => {
                let _ = self.state.db.toggle_snippet_pin(id);
                self.state.refresh_snippets();
            }
            UiAction::SnippetToggleMask(id) => {
                if !self.state.revealed_snippet_masks.remove(&id) {
                    self.state.revealed_snippet_masks.insert(id);
                }
            }
            UiAction::EditSnippetToggleSensitive => {
                self.state.edit_snippet_is_sensitive = !self.state.edit_snippet_is_sensitive;
            }
            UiAction::SnippetPinScreen(id) => {
                if let Some(snip) = self.find_snippet_by_id(id) {
                    self.pin_snippet_to_screen(&snip);
                }
            }
            UiAction::SnippetDelete(id) => {
                self.request_delete_snippet(id);
            }
            UiAction::SnippetContextMenu(id) => {
                if let Some(snip) = self.find_snippet_by_id(id) {
                    if self.ensure_gfx_ready() {
                        let auto_m = self.state.settings_mgr.settings.auto_mask_sensitive_data;
                        let is_rev = self.state.revealed_snippet_masks.contains(&id);
                        self.cancel_hover_preview();
                        self.in_modal_dialog = true;
                        let choice = self.gfx.as_ref().and_then(|gfx| {
                            show_snippet_context_menu(gfx, &self.state, &lang, &snip, auto_m, is_rev)
                        });
                        self.finish_modal_popup_guard();
                        if let Some(ch) = choice {
                            self.handle_snippet_menu_choice(&snip, ch);
                            return;
                        }
                    }
                }
            }
            UiAction::SnippetMoveOrder(id, delta) => {
                if self.state.db.move_snippet_order(id, delta).unwrap_or(false) {
                    self.state.refresh_snippets();
                }
            }
            UiAction::SnippetEnqueue(id) => {
                if let Some(snip) = self.find_snippet_by_id(id) {
                    self.handle_snippet_menu_choice(&snip, SnippetMenuChoice::Enqueue);
                    return;
                }
            }
            UiAction::SnippetInsertMacro(token) => {
                let _ = self.state.edit_body_input.insert_str(token);
                let role = self.edit_body_font_role();
                if let Some(ref gfx) = self.gfx {
                    self.state.edit_body_input.ensure_caret_visible(gfx, role);
                }
                self.state.focused = FocusedField::EditCardBody;
                self.activate_for_input();
            }
            UiAction::SnippetSave => {
                self.save_snippet_from_modal(false);
                return;
            }
            UiAction::SnippetSaveAndPaste => {
                self.save_snippet_from_modal(true);
                return;
            }
            UiAction::PinnedFavActivate(id) | UiAction::LinkedClipActivate(id) => {
                if let Some(it) = self.find_pinned_fav_by_id(id) {
                    if self.state.settings_mgr.settings.single_click_paste {
                        self.paste_item(&it, false);
                        return;
                    } else {
                        self.copy_item(&it, false);
                    }
                }
            }
            UiAction::JumpLinkedSnippets => {
                let q = self.state.search_input.text.clone();
                self.state.snippet_search_input.set_text(&q);
                self.state.snippet_filter = "all".to_string();
                self.state.snippet_scroll_y = 0.0;
                self.state.sidebar_view = SidebarView::Snippets;
                self.state.focused = FocusedField::None;
                self.state.refresh_snippets();
                self.sync_hw_timer();
            }
            UiAction::PinnedFavCopy(id) => {
                if let Some(it) = self.find_pinned_fav_by_id(id) {
                    self.copy_item(&it, false);
                }
            }
            UiAction::PinnedFavUnpin(id) => {
                let _ = self.state.db.toggle_pin(id);
                self.state.reload_all();
            }
            UiAction::PinnedFavContextMenu(id) => {
                if let Some(it) = self.find_pinned_fav_by_id(id) {
                    if self.ensure_gfx_ready() {
                        let in_q = self.state.paste_queue.contains_card_id(id);
                        let rev = self.state.revealed_masks.contains(&id);
                        let auto_m = self.state.settings_mgr.settings.auto_mask_sensitive_data;
                        self.cancel_hover_preview();
                        self.in_modal_dialog = true;
                        let choice = self.gfx.as_ref().and_then(|gfx| {
                            show_card_context_menu(
                                gfx,
                                &self.state,
                                &lang,
                                &it,
                                &self.state.custom_tags,
                                in_q,
                                auto_m,
                                rev,
                            )
                        });
                        self.finish_modal_popup_guard();
                        if let Some(ch) = choice {
                            self.handle_card_menu_choice(&it, ch);
                        }
                    }
                }
            }
            UiAction::ShowCardQrCode(id) => {
                if let Some(it) = self.find_card_by_id(id) {
                    self.open_qr_overlay_for_text(&it.content, Some(it.id));
                    return;
                }
            }
            UiAction::ShowSnippetQrCode(id) => {
                if let Some(s) = self.find_snippet_by_id(id) {
                    let txt = if s.is_queue_group() {
                        s.queue_steps().join("\n")
                    } else {
                        s.content.clone()
                    };
                    self.open_qr_overlay_for_text(&txt, None);
                    return;
                }
            }
            UiAction::QrCopyContent => {
                let txt = self.state.qr_text.clone();
                if !txt.is_empty() {
                    self.state.clip_guard.suppress_internal(1200);
                    if set_clipboard_text(&txt) {
                        play_copy_cue(&self.state.settings_mgr.settings);
                        self.state.set_toast(tr(&lang, "ToastCopied"));
                    }
                }
            }
            UiAction::MediaPrev => control_media(MediaAction::Previous),
            UiAction::MediaPlayPause => {
                control_media(MediaAction::TogglePlayPause);
                self.state.media.is_playing = !self.state.media.is_playing;
            }
            UiAction::MediaNext => control_media(MediaAction::Next),
            UiAction::SysOpenWifi => {
                let _ = open_url_or_uri("ms-settings:network-wifi");
            }
            UiAction::SysOpenBluetooth => {
                let _ = open_url_or_uri("ms-settings:bluetooth");
            }
            UiAction::SysOpenSettings => {
                let _ = open_url_or_uri("ms-settings:");
            }
            UiAction::SysOpenSnip => {
                if !self.state.is_pinned {
                    self.dismiss_window(false);
                }
                let _ = open_url_or_uri("ms-screenclip:");
            }
            UiAction::SysToggleWinTheme => {
                if let Some(is_dark) = toggle_windows_theme() {
                    let key = if is_dark {
                        "ToastThemeToggledDark"
                    } else {
                        "ToastThemeToggledLight"
                    };
                    self.state.set_toast(tr(&lang, key));
                }
            }
            UiAction::SysToggleMicMute => {
                if let Some(muted) = toggle_mic_mute() {
                    let key = if muted {
                        "ToastMicMuted"
                    } else {
                        "ToastMicUnmuted"
                    };
                    self.state.set_toast(tr(&lang, key));
                }
            }
            UiAction::SysClearClipboard => {
                self.state.clip_guard.suppress_internal(1000);
                if clear_system_clipboard() {
                    self.state.set_toast(tr(&lang, "ToastClipboardCleared"));
                }
            }
            UiAction::RunCustomAction(idx) => {
                if let Some(act) = self.state.settings_mgr.settings.custom_actions.get(idx).cloned() {
                    if !self.state.is_pinned {
                        self.dismiss_window(false);
                    }
                    let _ = execute_custom_action(&act);
                }
            }
            UiAction::DeleteCustomAction(idx) => {
                if idx < self.state.settings_mgr.settings.custom_actions.len() {
                    self.state.settings_mgr.settings.custom_actions.remove(idx);
                    let _ = self.state.settings_mgr.save();
                    self.register_all_hotkeys();
                }
            }
            UiAction::OpenAddActionOverlay => {
                self.state.add_action_name.clear();
                self.state.add_action_cmd.clear();
                self.state.add_action_hotkey.clear();
                self.state.add_action_activate = true;
                self.state.overlay = ActiveOverlay::AddAction;
                self.state.focused = FocusedField::AddActionName;
                self.activate_for_input();
            }
            UiAction::SliderBrightness
            | UiAction::SliderVolume
            | UiAction::SliderOpacity
            | UiAction::SliderSidebarEdgeDelay
            | UiAction::SliderSidebarHeight
            | UiAction::SliderFontSize => {
                self.handle_slider_at(&action, click_x);
            }
            UiAction::ToggleVolumeMute => {
                self.state.vol_muted = toggle_master_mute();
            }
            UiAction::SetWindowMode(mode) => {
                if !self.state.settings_mgr.settings.window_mode.eq_ignore_ascii_case(mode) {
                    self.cancel_recording_hotkey();
                    self.state.settings_mgr.settings.window_mode = mode.to_string();
                    let _ = self.state.settings_mgr.save();
                    self.state.overlay = ActiveOverlay::None;
                    if !matches!(
                        self.state.sidebar_view,
                        SidebarView::Snippets | SidebarView::Actions
                    ) || (self.state.sidebar_view == SidebarView::Actions
                        && !self.state.settings_mgr.settings.enable_legacy_system_actions)
                    {
                        self.state.sidebar_view = SidebarView::Clipboard;
                    }
                    self.state.list_scroll_y = 0.0;
                    self.state.snippet_scroll_y = 0.0;
                    self.state.sidebar_layout_ver = 0;
                    self.state.wide_layout_ver = 0;
                    self.state.invalidate_minimal_layout();
                    self.state.pills_scroll_x = 0.0;
                    self.state.tags_scroll_x = 0.0;
                    self.hover_pt = None;
                    if self.db_dirty {
                        self.state.reload_all();
                        self.db_dirty = false;
                    }
                    self.sync_hw_timer();
                    self.sync_window_mode_styles(true);
                    if self.is_effectively_visible()
                        && self.state.overlay == ActiveOverlay::None
                        && self.state.sidebar_view == SidebarView::Clipboard
                    {
                        self.install_noactivate_kb_hook();
                    }
                    self.sync_tray_icon_visibility(false);
                    return;
                }
            }
            UiAction::SetCursorPanelStyle(style) => {
                if !self
                    .state
                    .settings_mgr
                    .settings
                    .cursor_panel_style
                    .eq_ignore_ascii_case(style)
                {
                    self.apply_cursor_panel_style_live(style);
                    return;
                }
            }
            UiAction::ToggleCursorPanelStyle => {
                let next = if self.state.settings_mgr.settings.cursor_uses_wide() {
                    "Compact"
                } else {
                    "Wide"
                };
                self.apply_cursor_panel_style_live(next);
                return;
            }
            UiAction::ToggleMinimalUiMode => {
                self.toggle_minimal_ui_mode_live();
                return;
            }
            UiAction::ToggleMinimalShowSourceIcon => {
                let next = !self.state.settings_mgr.settings.minimal_show_source_icon;
                self.state.settings_mgr.settings.minimal_show_source_icon = next;
                let _ = self.state.settings_mgr.save();
                self.state.invalidate_minimal_layout();
                self.state.set_toast(tr(
                    &lang,
                    if next {
                        "ToastMinimalSourceIconOn"
                    } else {
                        "ToastMinimalSourceIconOff"
                    },
                ));
                play_pop_cue(&self.state.settings_mgr.settings);
            }
            UiAction::ToggleCenteredShowInTaskbar => {
                let next = !self.state.settings_mgr.settings.centered_show_in_taskbar;
                self.state.settings_mgr.settings.centered_show_in_taskbar = next;
                let _ = self.state.settings_mgr.save();
                if self.is_centered_mode() {
                    self.sync_window_mode_styles(self.is_effectively_visible());
                }
                self.state.set_toast(tr(
                    &lang,
                    if next {
                        "ToastCenteredTaskbarOn"
                    } else {
                        "ToastCenteredTaskbarOff"
                    },
                ));
                play_pop_cue(&self.state.settings_mgr.settings);
            }
            UiAction::ToggleMinimalSearch => {
                if self.state.sidebar_view != SidebarView::Clipboard {
                    self.state.sidebar_view = SidebarView::Clipboard;
                    self.state.minimal_search_open = true;
                    self.focus_field_smart(FocusedField::Search);
                } else if self.state.minimal_search_open
                    || !self.state.search_input.text.is_empty()
                    || self.state.focused == FocusedField::Search
                {
                    self.state.minimal_search_open = false;
                    if !self.state.search_input.text.is_empty() {
                        self.state.search_input.clear();
                        if self.state.settings_mgr.settings.link_clipboard_and_snippets_search {
                            self.state.snippet_search_input.clear();
                            self.state.linked_clipboard_hits.clear();
                        }
                        self.state.list_scroll_y = 0.0;
                        self.state.refresh_cards();
                    }
                    self.state.focused = FocusedField::None;
                    self.clear_noactivate_search_mode();
                } else {
                    self.state.minimal_search_open = true;
                    self.focus_field_smart(FocusedField::Search);
                }
            }
            UiAction::OpenMinimalTagFilterMenu => {
                if self.ensure_gfx_ready() {
                    let tags = self.state.custom_tags.clone();
                    let active_cat = self.state.active_category.clone();
                    self.cancel_hover_preview();
                    self.in_modal_dialog = true;
                    let picked = self.gfx.as_ref().and_then(|gfx| {
                        show_minimal_tag_filter_menu(gfx, &self.state, &lang, &active_cat, &tags)
                    });
                    self.finish_modal_popup_guard();
                    if let Some(cat) = picked {
                        if cat == "__manage_categories__" {
                            self.dispatch_action(UiAction::OpenManageCategoriesOverlay, 0.0);
                        } else {
                            self.dispatch_action(UiAction::SelectCategory(cat), 0.0);
                        }
                        return;
                    }
                }
            }
            UiAction::OpenMinimalQuickToolsMenu => {
                if self.ensure_gfx_ready() {
                    self.cancel_hover_preview();
                    self.in_modal_dialog = true;
                    let picked = self
                        .gfx
                        .as_ref()
                        .and_then(|gfx| show_minimal_quick_tools_menu(gfx, &self.state, &lang));
                    self.finish_modal_popup_guard();
                    if let Some(act) = picked {
                        // Clipboard-scoped quick tools (Scratchpad / Multi-select / External batch)
                        // automatically return to the Clipboard feed if triggered from Settings/Snippets!
                        if matches!(
                            act,
                            UiAction::ToggleScratchpad
                                | UiAction::ToggleMultiSelectMode
                                | UiAction::ToggleExternalBatch
                        ) && self.state.sidebar_view != SidebarView::Clipboard
                        {
                            if matches!(
                                self.state.sidebar_view,
                                SidebarView::Settings | SidebarView::Hotkeys
                            ) {
                                self.cancel_recording_hotkey();
                                self.state.settings_search_input.clear();
                                self.exit_search_and_focus();
                            }
                            self.state.sidebar_view = SidebarView::Clipboard;
                            self.sync_hw_timer();
                        }
                        self.dispatch_action(act, 0.0);
                        return;
                    }
                }
            }
            UiAction::TogglePauseMonitoring => {
                let cur = self.state.clip_guard.is_paused.load(Ordering::Relaxed);
                let next = !cur;
                self.state.clip_guard.is_paused.store(next, Ordering::SeqCst);
                self.update_tray_tooltip();
                self.state.set_toast(tr(
                    &lang,
                    if next {
                        "ToastMonitorPaused"
                    } else {
                        "ToastMonitorResumed"
                    },
                ));
                play_pop_cue(&self.state.settings_mgr.settings);
            }
            UiAction::CycleWindowMode => {
                let next = match self.window_mode() {
                    HostWindowMode::Sidebar => "Centered",
                    HostWindowMode::Centered => "Cursor",
                    HostWindowMode::Cursor => "Sidebar",
                };
                self.dispatch_action(UiAction::SetWindowMode(next), 0.0);
                return;
            }
            UiAction::ToggleRichDefaultOutputMode => {
                let s = &mut self.state.settings_mgr.settings;
                let currently_rich = s.preserve_rich_text
                    && s.effective_default_rich_output_mode() == RichOutputMode::Rich;
                if currently_rich {
                    s.default_rich_output_mode = "Plain".to_string();
                } else {
                    s.preserve_rich_text = true;
                    s.default_rich_output_mode = "Rich".to_string();
                }
                let is_rich = !currently_rich;
                let _ = self.state.settings_mgr.save();
                self.state.bump_cards_version();
                self.state.set_toast(tr(
                    &lang,
                    if is_rich {
                        "ToastRichDefaultRich"
                    } else {
                        "ToastRichDefaultPlain"
                    },
                ));
                play_pop_cue(&self.state.settings_mgr.settings);
            }
            UiAction::ToggleCardSourceDisplayQuick => {
                if self.state.settings_mgr.settings.minimal_ui_mode {
                    self.dispatch_action(UiAction::ToggleMinimalShowSourceIcon, 0.0);
                } else {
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
                    self.dispatch_action(UiAction::SetCardSourceDisplayMode(next), 0.0);
                }
                return;
            }
            UiAction::SetCursorAnchor(anchor) => {
                if anchor.eq_ignore_ascii_case("CustomPosition") {
                    let prev = self.state.settings_mgr.settings.cursor_anchor.clone();
                    self.state.settings_mgr.settings.cursor_anchor = "CustomPosition".to_string();
                    if let Some((cx, cy)) = self.state.settings_mgr.settings.cursor_custom_pos() {
                        let _ = self.state.settings_mgr.save();
                        self.state
                            .set_toast(tr_fmt2(&lang, "CursorCustomPosSaved", cx, cy));
                    } else {
                        self.start_pick_cursor_custom_pos(Some(prev));
                        return;
                    }
                } else {
                    self.state.settings_mgr.settings.cursor_anchor = anchor.to_string();
                    let _ = self.state.settings_mgr.save();
                }
            }
            UiAction::StartPickCursorCustomPos => {
                self.start_pick_cursor_custom_pos(None);
                return;
            }
            UiAction::SaveCurrentAsCursorCustomPos => {
                self.save_current_as_cursor_custom_pos();
            }
            UiAction::ConfirmPickCursorCustomPos => {
                self.confirm_pick_cursor_custom_pos();
                return;
            }
            UiAction::CancelPickCursorCustomPos => {
                self.cancel_pick_cursor_custom_pos();
                return;
            }
            UiAction::TogglePreferTextCaret => {
                let s = &mut self.state.settings_mgr.settings;
                s.prefer_text_caret = !s.prefer_text_caret;
                let _ = self.state.settings_mgr.save();
            }
            UiAction::ToggleAutoFocusSearch => {
                let s = &mut self.state.settings_mgr.settings;
                s.auto_focus_search_on_open = !s.auto_focus_search_on_open;
                let _ = self.state.settings_mgr.save();
            }
            UiAction::ToggleResetViewOnShow => {
                let s = &mut self.state.settings_mgr.settings;
                s.reset_view_on_show = !s.reset_view_on_show;
                let _ = self.state.settings_mgr.save();
            }
            UiAction::ClearSettingsSearch => {
                self.state.settings_search_input.clear();
                self.state.settings_scroll_y = 0.0;
            }
            UiAction::JumpSettingsSection(idx) => {
                if let Some(&off) = self.state.settings_section_offsets.get(idx) {
                    self.state.settings_scroll_y = off.clamp(0.0, self.state.settings_max_scroll);
                }
            }
            UiAction::ToggleWindowAnimations => {
                let s = &mut self.state.settings_mgr.settings;
                s.enable_window_animations = !s.enable_window_animations;
                let _ = self.state.settings_mgr.save();
            }
            UiAction::ResetWindowSizes => {
                self.apply_reset_window_sizes_live();
                return;
            }
            UiAction::SetMainHotkey(mods, key) => {
                self.cancel_recording_hotkey();
                set_binding(
                    &mut self.state.settings_mgr.settings,
                    HotkeyAction::ToggleWindow,
                    &format!("{mods}+{key}"),
                );
                let _ = self.state.settings_mgr.save();
                self.register_all_hotkeys();
                self.update_tray_tooltip();
            }
            UiAction::ToggleTakeoverWinV => {
                self.cancel_recording_hotkey();
                let next = !self.state.settings_mgr.settings.takeover_win_v;
                self.state.settings_mgr.settings.takeover_win_v = next;
                let _ = self.state.settings_mgr.save();
                self.register_all_hotkeys();
                self.update_tray_tooltip();
                self.state.set_toast(tr(
                    &lang,
                    if next {
                        "TakeoverWinVOnToast"
                    } else {
                        "TakeoverWinVOffToast"
                    },
                ));
            }
            UiAction::SetDoubleTapWakeMode(mode) => {
                self.cancel_recording_hotkey();
                self.state.settings_mgr.settings.double_tap_wake_mode = mode.as_str().to_string();
                let _ = self.state.settings_mgr.save();
                self.sync_double_tap_config();
                self.sync_kb_hook();
                self.sync_tray_icon_visibility(false);
                self.update_tray_tooltip();
                let toast_key = match mode {
                    DoubleTapWakeMode::Off => "ToastDoubleTapOff",
                    DoubleTapWakeMode::DoubleV => "ToastDoubleTapV",
                    DoubleTapWakeMode::DoubleCtrl => "ToastDoubleTapCtrl",
                    DoubleTapWakeMode::DoubleAlt => "ToastDoubleTapAlt",
                };
                self.state.set_toast(tr(&lang, toast_key));
            }
            UiAction::SetDoubleTapIntervalMs(ms) => {
                self.state.settings_mgr.settings.double_tap_interval_ms = ms.clamp(150, 550);
                let _ = self.state.settings_mgr.save();
                self.sync_double_tap_config();
            }
            UiAction::ToggleVvAutoEraseChar => {
                let s = &mut self.state.settings_mgr.settings;
                s.vv_auto_erase_char = !s.vv_auto_erase_char;
                let _ = self.state.settings_mgr.save();
            }
            UiAction::SetMouseWakeMode(mode) => {
                self.cancel_recording_hotkey();
                self.state.settings_mgr.settings.mouse_wake_mode = mode.as_str().to_string();
                let _ = self.state.settings_mgr.save();
                self.sync_mouse_wake_config();
                self.sync_tray_icon_visibility(false);
                let toast_key = match mode {
                    MouseWakeMode::Off => "ToastMouseWakeOff",
                    MouseWakeMode::MiddleHold => "ToastMouseWakeMiddleHold",
                    MouseWakeMode::MiddleDouble => "ToastMouseWakeMiddleDouble",
                    MouseWakeMode::XButton1Hold => "ToastMouseWakeX1Hold",
                    MouseWakeMode::XButton2Hold => "ToastMouseWakeX2Hold",
                };
                self.state.set_toast(tr(&lang, toast_key));
            }
            UiAction::SetMouseWakeHoldMs(ms) => {
                self.state.settings_mgr.settings.mouse_wake_hold_ms = ms.clamp(200, 700);
                let _ = self.state.settings_mgr.save();
                self.sync_mouse_wake_config();
            }
            UiAction::SetLanguage(l) => {
                self.state.settings_mgr.settings.language = l.to_string();
                let _ = self.state.settings_mgr.save();
                self.state.invalidate_minimal_layout();
                self.update_tray_tooltip();
                self.sync_pin_window_theme();
            }
            UiAction::SetDockEdge(edge) => {
                let was_wide = self.uses_wide_layout();
                self.state.settings_mgr.settings.dock_edge = edge.to_string();
                let _ = self.state.settings_mgr.save();
                let now_wide = self.uses_wide_layout();
                // Preserve open Settings / Hotkeys view seamlessly when morphing between
                // Left/Right compact Sidebar <-> Top-docked wide horizontal Sidebar!
                if now_wide && !was_wide {
                    match self.state.sidebar_view {
                        SidebarView::Settings => {
                            self.state.sidebar_view = SidebarView::Clipboard;
                            self.state.overlay = ActiveOverlay::CenteredSettings;
                        }
                        SidebarView::Hotkeys => {
                            self.state.sidebar_view = SidebarView::Clipboard;
                            self.state.overlay = ActiveOverlay::CenteredHotkeys;
                        }
                        _ => {}
                    }
                } else if !now_wide && was_wide {
                    match self.state.overlay {
                        ActiveOverlay::CenteredSettings => {
                            self.state.overlay = ActiveOverlay::None;
                            self.state.sidebar_view = SidebarView::Settings;
                        }
                        ActiveOverlay::CenteredHotkeys => {
                            self.state.overlay = ActiveOverlay::None;
                            self.state.sidebar_view = SidebarView::Hotkeys;
                        }
                        _ => {}
                    }
                }
                self.state.pills_scroll_x = 0.0;
                self.state.tags_scroll_x = 0.0;
                self.state.list_scroll_y = 0.0;
                self.state.wide_layout_ver = 0;
                self.state.sidebar_layout_ver = 0;
                self.state.invalidate_minimal_layout();
                let strat = self.state.settings_mgr.settings.monitor_strategy.clone();
                let mon = get_target_monitor_bounds(&strat);
                self.resolve_dock_left_for_cursor(&mon);
                // Re-sync layered surface mode cleanly (Top-dock always requires per-pixel layered R-corners)
                if self.is_sidebar_mode() {
                    self.apply_visual_chrome();
                }
                self.apply_sidebar_geometry_live();
            }
            UiAction::SetSidebarEdgeDelay(ms) => {
                self.state.settings_mgr.settings.sidebar_edge_delay_ms = ms.clamp(0, 2000);
                let _ = self.state.settings_mgr.save();
            }
            UiAction::SetMonitorStrategy(strat) => {
                self.state.settings_mgr.settings.monitor_strategy = strat.to_string();
                let _ = self.state.settings_mgr.save();
            }
            UiAction::SetSidebarHeight(pct) => {
                self.state.settings_mgr.settings.sidebar_height_percent = pct.clamp(45, 100);
                let _ = self.state.settings_mgr.save();
                self.apply_sidebar_geometry_live();
            }
            UiAction::SetSidebarVerticalAlign(align) => {
                self.state.settings_mgr.settings.sidebar_vertical_align = align.to_string();
                let _ = self.state.settings_mgr.save();
                self.apply_sidebar_geometry_live();
            }
            UiAction::SetFontSizePercent(pct) => {
                let clamped = pct.clamp(85, 140);
                self.state.settings_mgr.settings.font_size_percent = clamped;
                let _ = self.state.settings_mgr.save();
                let toast_key = match self.state.settings_mgr.settings.effective_scale_mode() {
                    UiScaleMode::UiAndText => "UiScaleToast",
                    UiScaleMode::UiOnly => "UiOnlyScaleToast",
                    UiScaleMode::TextOnly => "FontSizeToast",
                };
                self.state.set_toast(tr_fmt1(&lang, toast_key, clamped));
                self.apply_scale_change_live();
                self.sync_pin_window_theme();
                return;
            }
            UiAction::SetUiScaleMode(mode) => {
                if self.state.settings_mgr.settings.effective_scale_mode() != mode {
                    self.state.settings_mgr.settings.set_scale_mode(mode);
                    let _ = self.state.settings_mgr.save();
                    self.state.set_toast(tr(
                        &lang,
                        match mode {
                            UiScaleMode::UiAndText => "ScaleModeUiAndTextToast",
                            UiScaleMode::UiOnly => "ScaleModeUiOnlyToast",
                            UiScaleMode::TextOnly => "ScaleModeTextOnlyToast",
                        },
                    ));
                    self.apply_scale_change_live();
                    self.sync_pin_window_theme();
                    return;
                }
            }
            UiAction::SetResizeScalesUi(enabled) => {
                let prev = self.state.settings_mgr.settings.resize_scales_ui;
                let cur_mode = self.state.settings_mgr.settings.effective_scale_mode();
                let mut need_scale_refresh = false;
                if prev != enabled || (enabled && !cur_mode.scales_ui()) {
                    self.state.settings_mgr.settings.resize_scales_ui = enabled;
                    if enabled && !cur_mode.scales_ui() {
                        self.state
                            .settings_mgr
                            .settings
                            .set_scale_mode(UiScaleMode::UiAndText);
                        need_scale_refresh = true;
                    }
                    let _ = self.state.settings_mgr.save();
                    self.state.set_toast(tr(
                        &lang,
                        if enabled {
                            "ResizeScaleUiToast"
                        } else {
                            "ResizeKeepUiFixedToast"
                        },
                    ));
                    if need_scale_refresh {
                        self.apply_scale_change_live();
                        self.sync_pin_window_theme();
                        return;
                    }
                }
            }
            UiAction::ToggleHoverPreview => {
                let s = &mut self.state.settings_mgr.settings;
                s.enable_hover_preview = !s.enable_hover_preview;
                let enabled = s.enable_hover_preview;
                let _ = self.state.settings_mgr.save();
                if !enabled {
                    self.cancel_hover_preview();
                }
                if self.state.sidebar_view != SidebarView::Settings
                    && self.state.overlay != ActiveOverlay::CenteredSettings
                {
                    self.state.set_toast(tr(
                        &lang,
                        if enabled {
                            "ToastHoverPreviewOn"
                        } else {
                            "ToastHoverPreviewOff"
                        },
                    ));
                }
            }
            UiAction::ToggleShowActionsModule => {
                let next = !self.state.settings_mgr.settings.enable_legacy_system_actions;
                self.state.settings_mgr.settings.enable_legacy_system_actions = next;
                self.state.settings_mgr.settings.show_actions_module = next;
                let _ = self.state.settings_mgr.save();
                if !next && self.state.sidebar_view == SidebarView::Actions {
                    self.state.sidebar_view = SidebarView::Clipboard;
                }
                self.sync_hw_timer();
                self.register_all_hotkeys();
            }
            UiAction::ToggleHidePinnedInList => {
                let next = !self.state.settings_mgr.settings.hide_pinned_in_clipboard_list;
                self.state.settings_mgr.settings.hide_pinned_in_clipboard_list = next;
                let _ = self.state.settings_mgr.save();
                self.state.refresh_cards();
            }
            UiAction::ToggleTextExpander => {
                let next = !self.state.settings_mgr.settings.enable_text_expander;
                self.state.settings_mgr.settings.enable_text_expander = next;
                let _ = self.state.settings_mgr.save();
                self.sync_text_expander_cache();
                if next {
                    let pref = self.state.effective_expander_prefix().to_string();
                    self.state
                        .set_toast(tr_fmt1(&lang, "ToastExpanderEnabledFmt", &pref));
                }
            }
            UiAction::SetTextExpanderPrefix(pref) => {
                self.state.settings_mgr.settings.text_expander_prefix = pref.to_string();
                self.state.expander_prefix_input.set_text(pref);
                let _ = self.state.settings_mgr.save();
                self.sync_text_expander_cache();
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
                let _ = self.state.settings_mgr.save();
                self.sync_text_expander_cache();
                self.state
                    .set_toast(tr_fmt1(&lang, "ToastExpanderPrefixUpdatedFmt", next));
            }
            UiAction::ToggleAutoCleanUrl => {
                let next = !self.state.settings_mgr.settings.auto_clean_url_tracking;
                self.state.settings_mgr.settings.auto_clean_url_tracking = next;
                let _ = self.state.settings_mgr.save();
            }
            UiAction::ToggleAutoMergePdf => {
                let next = !self.state.settings_mgr.settings.auto_merge_pdf_lines;
                self.state.settings_mgr.settings.auto_merge_pdf_lines = next;
                let _ = self.state.settings_mgr.save();
            }
            UiAction::ToggleAutoTagApp => {
                let next = !self.state.settings_mgr.settings.auto_tag_by_source_app;
                self.state.settings_mgr.settings.auto_tag_by_source_app = next;
                let _ = self.state.settings_mgr.save();
            }
            UiAction::SetSensitiveBurnMins(mins) => {
                self.state.settings_mgr.settings.sensitive_burn_after_mins = mins.max(0);
                let _ = self.state.settings_mgr.save();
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
                self.activate_for_input();
            }
            UiAction::OpenEditAutoRuleOverlay(idx) => {
                if let Some(rule) = self
                    .state
                    .settings_mgr
                    .settings
                    .custom_auto_rules
                    .get(idx)
                    .cloned()
                {
                    self.state.edit_auto_rule_idx = Some(idx);
                    self.state.add_rule_name.set_text(&rule.name);
                    self.state.add_rule_proc.set_text(&rule.match_process);
                    self.state.add_rule_keyword.set_text(&rule.match_keyword);
                    self.state.add_rule_tag.set_text(&rule.action_tag);
                    self.state.add_rule_regex = rule.is_regex;
                    self.state.add_rule_clean_url = rule.action_clean_url;
                    self.state.add_rule_pin = rule.action_pin;
                    self.state.overlay = ActiveOverlay::AddAutoRule;
                    self.state.focused = FocusedField::RuleName;
                    self.activate_for_input();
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
                self.save_new_auto_rule();
                return;
            }
            UiAction::ToggleAutoRuleEnabled(idx) => {
                if let Some(r) = self.state.settings_mgr.settings.custom_auto_rules.get_mut(idx) {
                    r.enabled = !r.enabled;
                    let _ = self.state.settings_mgr.save();
                }
            }
            UiAction::DeleteAutoRule(idx) => {
                if idx < self.state.settings_mgr.settings.custom_auto_rules.len() {
                    self.state.settings_mgr.settings.custom_auto_rules.remove(idx);
                    if self.state.edit_auto_rule_idx == Some(idx) {
                        self.state.edit_auto_rule_idx = None;
                    }
                    let _ = self.state.settings_mgr.save();
                }
            }
            UiAction::ToggleStartWithWindows => {
                let next = !self.state.settings_mgr.settings.start_with_windows;
                self.in_modal_dialog = true;
                let ok = set_start_with_windows_for(self.hwnd, next);
                self.in_modal_dialog = false;
                if ok {
                    self.state.settings_mgr.settings.start_with_windows = next;
                    let _ = self.state.settings_mgr.save();
                    self.state.refresh_startup_diagnostics();
                    let toast_key = if !next {
                        "ToastStartupDisabled"
                    } else if self.state.startup_diag.is_task_scheduler {
                        "ToastStartupTaskEnabled"
                    } else {
                        "ToastStartupRegistryEnabled"
                    };
                    self.state.set_toast(tr(&lang, toast_key));
                } else {
                    self.state.refresh_startup_diagnostics();
                    self.state.set_toast(tr(&lang, "ToastStartupFailed"));
                }
            }
            UiAction::SwitchStartupToTaskScheduler => {
                let want_highest = is_uac_split_token_active()
                    && (is_current_process_elevated()
                        || std::env::current_exe()
                            .ok()
                            .as_deref()
                            .map(has_runasadmin_compat_flag)
                            .unwrap_or(false));
                self.in_modal_dialog = true;
                let ok = enable_task_scheduler_startup_for(self.hwnd, want_highest);
                self.in_modal_dialog = false;
                if ok {
                    self.state.settings_mgr.settings.start_with_windows = true;
                    let _ = self.state.settings_mgr.save();
                    self.state.refresh_startup_diagnostics();
                    self.state.set_toast(tr(&lang, "ToastStartupTaskEnabled"));
                } else {
                    self.state.refresh_startup_diagnostics();
                    self.state.set_toast(tr(&lang, "ToastStartupFailed"));
                }
            }
            UiAction::SwitchStartupToRegistry => {
                self.in_modal_dialog = true;
                let ok = switch_startup_to_registry_for(self.hwnd);
                self.in_modal_dialog = false;
                if ok {
                    self.state.settings_mgr.settings.start_with_windows = true;
                    let _ = self.state.settings_mgr.save();
                    self.state.refresh_startup_diagnostics();
                    self.state.set_toast(tr(&lang, "ToastStartupRegistryEnabled"));
                } else {
                    self.state.refresh_startup_diagnostics();
                    self.state.set_toast(tr(&lang, "ToastStartupFailed"));
                }
            }
            UiAction::RepairStartupNow => {
                let cur_diag = self.state.startup_diag.clone();
                let uac_split = is_uac_split_token_active();
                self.in_modal_dialog = true;
                let ok = match cur_diag.health {
                    StartupHealth::BlockedByRunAsAdmin | StartupHealth::NotRegistered => {
                        let want_highest = uac_split
                            && (is_current_process_elevated() || cur_diag.has_runasadmin_compat);
                        enable_task_scheduler_startup_for(self.hwnd, want_highest)
                    }
                    StartupHealth::PathMismatchOrTaskDisabled if cur_diag.is_task_scheduler => {
                        let want_highest = cur_diag.task_highest
                            || (uac_split
                                && (is_current_process_elevated()
                                    || cur_diag.has_runasadmin_compat));
                        enable_task_scheduler_startup_for(self.hwnd, want_highest)
                    }
                    _ => set_start_with_windows_for(self.hwnd, true),
                };
                self.in_modal_dialog = false;
                if ok {
                    self.state.settings_mgr.settings.start_with_windows = true;
                    let _ = self.state.settings_mgr.save();
                    self.state.refresh_startup_diagnostics();
                    self.state.set_toast(tr(&lang, "ToastStartupRepaired"));
                } else {
                    self.state.refresh_startup_diagnostics();
                    self.state.set_toast(tr(&lang, "ToastStartupFailed"));
                }
            }
            UiAction::SetTheme(theme) => {
                if theme.eq_ignore_ascii_case("System") {
                    self.state.system_is_light_theme = is_windows_apps_light_theme();
                }
                self.state.settings_mgr.settings.theme_mode = theme.to_string();
                let _ = self.state.settings_mgr.save();
                self.apply_visual_chrome();
            self.sync_edge_poll_timer();
            }
            UiAction::BrowseWallpaper => {
                self.in_modal_dialog = true;
                let picked = pick_open_file(self.hwnd, "Images", "*.png;*.jpg;*.jpeg;*.webp;*.bmp");
                self.in_modal_dialog = false;
                if let Some(p) = picked {
                    self.state.settings_mgr.settings.custom_background_image_path =
                        p.to_string_lossy().into_owned();
                    self.state.settings_mgr.settings.theme_mode = "Custom".to_string();
                    let _ = self.state.settings_mgr.save();
                    self.thumbs.clear();
                    self.apply_visual_chrome();
            self.sync_edge_poll_timer();
                }
            }
            UiAction::SetBackdrop(mat) => {
                self.state.settings_mgr.settings.backdrop_material = mat.to_string();
                let _ = self.state.settings_mgr.save();
                self.apply_visual_chrome();
            self.sync_edge_poll_timer();
            }
            UiAction::ToggleSoundEffects => {
                let next = !self.state.settings_mgr.settings.enable_sound_effects;
                self.state.settings_mgr.settings.enable_sound_effects = next;
                let _ = self.state.settings_mgr.save();
                if self.state.sidebar_view != SidebarView::Settings
                    && self.state.overlay != ActiveOverlay::CenteredSettings
                {
                    self.state.set_toast(tr(
                        &lang,
                        if next {
                            "ToastSoundOn"
                        } else {
                            "ToastSoundOff"
                        },
                    ));
                }
            }
            UiAction::ToggleCopyCaptureSound => {
                let next = !self.state.settings_mgr.settings.copy_capture_sound;
                self.state.settings_mgr.settings.copy_capture_sound = next;
                let _ = self.state.settings_mgr.save();
                if next {
                    play_capture_cue_preview(&self.state.settings_mgr.settings);
                }
                if self.state.sidebar_view != SidebarView::Settings
                    && self.state.overlay != ActiveOverlay::CenteredSettings
                {
                    self.state.set_toast(tr(
                        &lang,
                        if next {
                            "ToastCopySoundOn"
                        } else {
                            "ToastCopySoundOff"
                        },
                    ));
                }
            }
            UiAction::ToggleFullscreenDnd => {
                let s = &mut self.state.settings_mgr.settings;
                s.enable_fullscreen_dnd = !s.enable_fullscreen_dnd;
                let _ = self.state.settings_mgr.save();
                self.sync_double_tap_config();
                self.sync_mouse_wake_config();
            }
            UiAction::ToggleManualDnd => {
                let next = !self.state.settings_mgr.settings.is_manual_dnd_mode;
                self.state.settings_mgr.settings.is_manual_dnd_mode = next;
                let _ = self.state.settings_mgr.save();
                self.sync_double_tap_config();
                self.sync_mouse_wake_config();
                self.sync_tray_icon_visibility(false);
                if self.state.sidebar_view != SidebarView::Settings
                    && self.state.overlay != ActiveOverlay::CenteredSettings
                {
                    self.state.set_toast(tr(
                        &lang,
                        if next {
                            "ToastManualDndOn"
                        } else {
                            "ToastManualDndOff"
                        },
                    ));
                }
            }
            UiAction::ToggleAutoMask => {
                let next = !self.state.settings_mgr.settings.auto_mask_sensitive_data;
                self.state.settings_mgr.settings.auto_mask_sensitive_data = next;
                let _ = self.state.settings_mgr.save();
                self.state.invalidate_minimal_layout();
                if self.state.sidebar_view != SidebarView::Settings
                    && self.state.overlay != ActiveOverlay::CenteredSettings
                {
                    self.state.set_toast(tr(
                        &lang,
                        if next {
                            "ToastAutoMaskOn"
                        } else {
                            "ToastAutoMaskOff"
                        },
                    ));
                }
            }
            UiAction::ToggleIgnorePwdManagers => {
                let s = &mut self.state.settings_mgr.settings;
                s.ignore_password_managers = !s.ignore_password_managers;
                let _ = self.state.settings_mgr.save();
            }
            UiAction::ToggleDeduplicate => {
                let s = &mut self.state.settings_mgr.settings;
                s.deduplicate_on_copy = !s.deduplicate_on_copy;
                let _ = self.state.settings_mgr.save();
            }
            UiAction::SetMaxHistory(n) => {
                self.state.settings_mgr.settings.max_history_count = n;
                let _ = self.state.settings_mgr.save();
                let _ = self.state.db.prune_old_items_and_orphan_images(n);
                self.state.reload_all();
            }
            UiAction::SetCloseAction(a) => {
                self.state.settings_mgr.settings.close_action = a.to_string();
                let _ = self.state.settings_mgr.save();
            }
            UiAction::SetTrayIconMode(mode) => {
                self.state.settings_mgr.settings.set_tray_icon_mode(mode);
                let _ = self.state.settings_mgr.save();
                self.sync_tray_icon_visibility(true);
            }
            UiAction::ToggleShowTrayIcon => {
                let s = &mut self.state.settings_mgr.settings;
                let next_mode = if s.effective_tray_icon_mode() == "Hide" {
                    "Always"
                } else {
                    "Hide"
                };
                s.set_tray_icon_mode(next_mode);
                let _ = self.state.settings_mgr.save();
                self.sync_tray_icon_visibility(true);
            }
            UiAction::ToggleSingleClickPaste => {
                let s = &mut self.state.settings_mgr.settings;
                s.single_click_paste = !s.single_click_paste;
                let _ = self.state.settings_mgr.save();
            }
            UiAction::SetDefaultFileOutputMode(mode) => {
                self.state.settings_mgr.settings.default_file_output_mode = mode.to_string();
                let _ = self.state.settings_mgr.save();
            }
            UiAction::ToggleDetectTextFilePaths => {
                let s = &mut self.state.settings_mgr.settings;
                s.detect_text_file_paths = !s.detect_text_file_paths;
                let _ = self.state.settings_mgr.save();
            }
            UiAction::TogglePreserveRichText => {
                let s = &mut self.state.settings_mgr.settings;
                s.preserve_rich_text = !s.preserve_rich_text;
                let _ = self.state.settings_mgr.save();
            }
            UiAction::SetDefaultRichOutputMode(mode) => {
                self.state.settings_mgr.settings.default_rich_output_mode = mode.to_string();
                self.state.rich_card_modes.clear();
                let _ = self.state.settings_mgr.save();
            }
            UiAction::SetRichMaxItemMb(mb) => {
                self.state.settings_mgr.settings.rich_text_max_item_mb = mb.clamp(1, 16);
                let _ = self.state.settings_mgr.save();
            }
            UiAction::SetRichMaxItems(cnt) => {
                self.state.settings_mgr.settings.rich_text_max_items = cnt.max(0);
                let _ = self.state.settings_mgr.save();
                let eff = self
                    .state
                    .settings_mgr
                    .settings
                    .effective_rich_text_max_items();
                if eff > 0 {
                    let _ = self.state.db.prune_excess_rich_formats(eff);
                    self.state.reload_all();
                    self.state.refresh_storage_usage();
                }
            }
            UiAction::CleanRichCacheNow => match self.state.db.clear_all_rich_formats() {
                Ok((removed, freed)) if removed > 0 || freed > 0 => {
                    self.state.rich_card_modes.clear();
                    self.state.reload_all();
                    self.state.refresh_storage_usage();
                    play_pop_cue(&self.state.settings_mgr.settings);
                    self.state.set_toast(tr_fmt2(
                        &lang,
                        "ToastRichCacheCleaned",
                        removed,
                        format_file_size(freed),
                    ));
                }
                _ => {
                    self.state.refresh_storage_usage();
                    self.state.set_toast(tr(&lang, "ToastRichCacheEmpty"));
                }
            },
            UiAction::SetExternalBatchMode(mode) => {
                self.state.settings_mgr.settings.external_batch_mode = mode.to_string();
                let _ = self.state.settings_mgr.save();
            }
            UiAction::SetQueueOrder(rev) => {
                self.state.settings_mgr.settings.queue_paste_reverse = rev;
                self.state.paste_queue.set_reverse(rev);
                let _ = self.state.settings_mgr.save();
            }
            UiAction::SetQueueBatchSep(sep) => {
                self.state.settings_mgr.settings.queue_batch_paste_separator = sep.to_string();
                let _ = self.state.settings_mgr.save();
            }
            UiAction::SetQueueBatchSpeed(spd) => {
                self.state.settings_mgr.settings.queue_batch_speed = spd.to_string();
                let _ = self.state.settings_mgr.save();
            }
            UiAction::SetQueueAutoAdvance(adv) => {
                self.state.settings_mgr.settings.queue_single_auto_advance = adv.to_string();
                let _ = self.state.settings_mgr.save();
            }
            UiAction::ToggleQueuePlainText => {
                let next = !self.state.settings_mgr.settings.queue_plain_text_only;
                self.state.settings_mgr.settings.queue_plain_text_only = next;
                let _ = self.state.settings_mgr.save();
            }
            UiAction::ToggleQueueTrimNewline => {
                let next = !self.state.settings_mgr.settings.queue_trim_trailing_newline;
                self.state.settings_mgr.settings.queue_trim_trailing_newline = next;
                let _ = self.state.settings_mgr.save();
            }
            UiAction::ToggleQueueHud => {
                let next = !self.state.settings_mgr.settings.enable_queue_hud;
                self.state.settings_mgr.settings.enable_queue_hud = next;
                if !next {
                    self.queue_hud.hide();
                } else {
                    self.refresh_persistent_queue_hud();
                }
                let _ = self.state.settings_mgr.save();
            }
            UiAction::ToggleQueueHudPersistent => {
                let next = !self.state.settings_mgr.settings.queue_hud_persistent;
                self.state.settings_mgr.settings.queue_hud_persistent = next;
                let _ = self.state.settings_mgr.save();
                self.refresh_persistent_queue_hud();
            }
            UiAction::ToggleQueuePersistLoop => {
                let next = !self.state.settings_mgr.settings.queue_persist_in_loop;
                self.state.settings_mgr.settings.queue_persist_in_loop = next;
                if next && self.state.settings_mgr.settings.queue_loop_mode {
                    self.state.settings_mgr.settings.persisted_queue_ids =
                        self.state.paste_queue.persisted_ids();
                } else {
                    self.state.settings_mgr.settings.persisted_queue_ids.clear();
                }
                let _ = self.state.settings_mgr.save();
            }
            UiAction::SetDoubleClickAction(a) => {
                self.state.settings_mgr.settings.double_click_action = a.to_string();
                let _ = self.state.settings_mgr.save();
            }
            UiAction::ToggleHideOnDeactivate => {
                let next = !self.state.settings_mgr.settings.hide_on_deactivate;
                self.state.settings_mgr.settings.hide_on_deactivate = next;
                let _ = self.state.settings_mgr.save();
                if self.is_centered_mode() && self.visible {
                    self.sync_centered_dismiss_guards();
                }
            }
            UiAction::ToggleFollowAppDir => {
                if self.state.full_data_busy || self.state.ditto_import_busy {
                    self.state.set_toast(tr(&lang, "ToastFullDataBusy"));
                    return;
                }
                let next = !self.state.settings_mgr.settings.follow_app_directory;
                // Flush WAL into main SQLite file BEFORE copying database so recent clips are never lost!
                self.state.db.checkpoint_wal();
                if self.state.settings_mgr.set_follow_app_directory(next, true) {
                    let dir = self.state.settings_mgr.storage_dir();
                    let _ = self.state.db.switch_storage_directory(dir);
                    clear_icon_cache();
                    self.state.clear_local_app_icon_cache();
                    self.thumbs.clear();
                    self.state.reload_all();
                }
            }
            UiAction::BrowseStorageDir => {
                if self.state.full_data_busy || self.state.ditto_import_busy {
                    self.state.set_toast(tr(&lang, "ToastFullDataBusy"));
                    return;
                }
                self.in_modal_dialog = true;
                let picked = pick_folder(self.hwnd);
                self.finish_modal_popup_guard();
                if let Some(folder) = picked {
                    self.state.settings_mgr.settings.follow_app_directory = false;
                    let s_path = folder.to_string_lossy().into_owned();
                    self.state.db.checkpoint_wal();
                    if self.state.settings_mgr.update_storage_directory(&s_path, true) {
                        let _ = self.state.db.switch_storage_directory(&folder);
                        clear_icon_cache();
                        self.state.clear_local_app_icon_cache();
                        self.thumbs.clear();
                        self.state.reload_all();
                    }
                }
            }
            UiAction::StartBackfillOcr => {
                if self.state.ocr_backfill_progress.is_some() {
                    self.state.ocr_backfill_cancel.store(true, Ordering::SeqCst);
                    return;
                }
                let missing = self.state.db.count_images_missing_ocr();
                if missing <= 0 {
                    self.state.set_toast(tr(&lang, "BackfillOcrNone"));
                } else {
                    self.state.ocr_backfill_cancel.store(false, Ordering::SeqCst);
                    self.state.ocr_backfill_progress = Some((0, missing as usize));
                    let db_c = self.state.db.clone();
                    let cancel = self.state.ocr_backfill_cancel.clone();
                    let hwnd_raw = self.hwnd.0 as isize;
                    std::thread::spawn(move || {
                        let updated = backfill_missing_ocr(&db_c, &cancel, |done, total| unsafe {
                            let _ = PostMessageW(
                                HWND(hwnd_raw as *mut _),
                                WM_APP_BACKFILL_PROGRESS,
                                WPARAM(done),
                                LPARAM(total as isize),
                            );
                        });
                        unsafe {
                            let _ = PostMessageW(
                                HWND(hwnd_raw as *mut _),
                                WM_APP_BACKFILL_DONE,
                                WPARAM(updated),
                                LPARAM(0),
                            );
                        }
                    });
                }
            }
            UiAction::ExportBackup => {
                self.in_modal_dialog = true;
                let picked = pick_save_file(
                    self.hwnd,
                    "copybox-backup.copybox.json",
                    "CopyBox Backup",
                    "*.copybox.json;*.json",
                );
                self.finish_modal_popup_guard();
                if let Some(p) = picked {
                    self.state.backup_pwd_mode_export = true;
                    self.state.backup_pwd_target_path = p.to_string_lossy().into_owned();
                    self.state.backup_pwd_input.clear();
                    self.state.overlay = ActiveOverlay::BackupPassword;
                    self.state.focused = FocusedField::BackupPassword;
                    self.activate_for_input();
                }
            }
            UiAction::ImportBackup => {
                self.in_modal_dialog = true;
                let picked =
                    pick_open_file(self.hwnd, "CopyBox Backup", "*.copybox.json;*.json");
                self.finish_modal_popup_guard();
                if let Some(p) = picked {
                    if is_encrypted_backup_file(&p) {
                        self.state.backup_pwd_mode_export = false;
                        self.state.backup_pwd_target_path = p.to_string_lossy().into_owned();
                        self.state.backup_pwd_input.clear();
                        self.state.overlay = ActiveOverlay::BackupPassword;
                        self.state.focused = FocusedField::BackupPassword;
                        self.activate_for_input();
                    } else {
                        let prev_minimal = self.state.settings_mgr.settings.minimal_ui_mode;
                        let prev_wide = self.uses_wide_layout();
                        match import_package_with_password(
                            &p,
                            &mut self.state.settings_mgr,
                            &self.state.db,
                            None,
                        ) {
                            Ok((tags, snips, _acts)) => {
                                self.apply_imported_backup_settings_live(prev_minimal, prev_wide);
                                self.state
                                    .set_toast(tr_fmt2(&lang, "BackupImportDone", tags, snips));
                            }
                            Err(_) => {
                                self.state.set_toast(tr(&lang, "ToastBackupInvalidFile"));
                            }
                        }
                    }
                }
            }
            UiAction::ExportFullData => {
                if self.state.full_data_busy {
                    self.state.set_toast(tr(&lang, "ToastFullDataBusy"));
                    return;
                }
                let date_tag = chrono::Local::now().format("%Y%m%d").to_string();
                let def_name = format!("CopyBox-FullData-{date_tag}.zip");
                self.in_modal_dialog = true;
                let picked = pick_save_file(
                    self.hwnd,
                    &def_name,
                    "CopyBox Full Data Archive (*.zip)",
                    "*.zip",
                );
                self.finish_modal_popup_guard();
                if let Some(dest) = picked {
                    let (tx, rx) = std::sync::mpsc::channel();
                    self.pending_full_data_rx = Some(rx);
                    self.state.full_data_busy = true;
                    self.state.set_toast(tr(&lang, "ToastFullDataExporting"));
                    let db_c = self.state.db.clone();
                    let settings_json =
                        serialize_settings_json(&self.state.settings_mgr.settings);
                    let hwnd_raw = self.hwnd.0 as isize;
                    std::thread::spawn(move || {
                        struct NotifyGuard(isize);
                        impl Drop for NotifyGuard {
                            fn drop(&mut self) {
                                unsafe {
                                    let _ = PostMessageW(
                                        HWND(self.0 as *mut _),
                                        WM_APP_FULL_DATA_DONE,
                                        WPARAM(0),
                                        LPARAM(0),
                                    );
                                }
                            }
                        }
                        let _notify = NotifyGuard(hwnd_raw);
                        let res = match export_full_data_archive(&dest, &db_c, &settings_json) {
                            Ok(rep) => FullDataJobResult::ExportOk(rep),
                            Err(e) => FullDataJobResult::Err(e),
                        };
                        let _ = tx.send(res);
                    });
                }
            }
            UiAction::ImportFullData => {
                if self.state.full_data_busy {
                    self.state.set_toast(tr(&lang, "ToastFullDataBusy"));
                    return;
                }
                self.in_modal_dialog = true;
                let picked =
                    pick_open_file(self.hwnd, "CopyBox Full Data Archive (*.zip)", "*.zip");
                self.finish_modal_popup_guard();
                if let Some(src) = picked {
                    let (tx, rx) = std::sync::mpsc::channel();
                    self.pending_full_data_rx = Some(rx);
                    self.state.full_data_busy = true;
                    self.state.set_toast(tr(&lang, "ToastFullDataImporting"));
                    let db_c = self.state.db.clone();
                    let hwnd_raw = self.hwnd.0 as isize;
                    std::thread::spawn(move || {
                        struct NotifyGuard(isize);
                        impl Drop for NotifyGuard {
                            fn drop(&mut self) {
                                unsafe {
                                    let _ = PostMessageW(
                                        HWND(self.0 as *mut _),
                                        WM_APP_FULL_DATA_DONE,
                                        WPARAM(0),
                                        LPARAM(0),
                                    );
                                }
                            }
                        }
                        let _notify = NotifyGuard(hwnd_raw);
                        let res = match import_full_data_archive(&src, &db_c) {
                            Ok(rep) => FullDataJobResult::ImportOk(rep),
                            Err(e) => FullDataJobResult::Err(e),
                        };
                        let _ = tx.send(res);
                    });
                }
            }
            UiAction::ToggleSearchToolbarButton(id) => {
                self.state.settings_mgr.settings.toggle_search_toolbar_button(id);
                let _ = self.state.settings_mgr.save();
            }
            UiAction::MoveSearchToolbarButton(id, delta) => {
                if self
                    .state
                    .settings_mgr
                    .settings
                    .move_search_toolbar_button(id, delta)
                {
                    let _ = self.state.settings_mgr.save();
                }
            }
            UiAction::ResetSearchToolbarButtons => {
                self.state.settings_mgr.settings.reset_search_toolbar_buttons();
                let _ = self.state.settings_mgr.save();
                self.state.set_toast(tr(&lang, "ToastCustomizeReset"));
            }
            UiAction::OpenManageToolbarButtonsOverlay => {
                self.cancel_hover_preview();
                self.clear_noactivate_search_mode();
                self.state.manage_modal_scroll_y = 0.0;
                self.state.overlay = ActiveOverlay::ManageToolbarButtons;
                self.state.focused = FocusedField::None;
                self.ensure_noactivate_style();
            }
            UiAction::OpenManageCategoriesOverlay => {
                self.cancel_hover_preview();
                self.clear_noactivate_search_mode();
                self.state.manage_modal_scroll_y = 0.0;
                self.state.overlay = ActiveOverlay::ManageCategories;
                self.state.focused = FocusedField::None;
                self.ensure_noactivate_style();
            }
            UiAction::ToggleVisibleCategory(id) => {
                self.state
                    .settings_mgr
                    .settings
                    .toggle_visible_category(&id);
                let _ = self.state.settings_mgr.save();
                if !self.uses_minimal_layout()
                    && self.state.active_category == id
                    && !self.state.settings_mgr.settings.is_category_visible(&id)
                {
                    self.state.active_category = "all".to_string();
                    self.state.list_scroll_y = 0.0;
                    self.state.refresh_cards();
                }
            }
            UiAction::ToggleMinimalRailCategory(id) => {
                self.state
                    .settings_mgr
                    .settings
                    .toggle_minimal_rail_category(&id);
                let _ = self.state.settings_mgr.save();
            }
            UiAction::MoveVisibleCategory(id, delta) => {
                if self
                    .state
                    .settings_mgr
                    .settings
                    .move_visible_category(&id, delta)
                {
                    let _ = self.state.settings_mgr.save();
                }
            }
            UiAction::OpenAddCategoryOverlay => {
                self.state.edit_cat_return_to_manage =
                    self.state.overlay == ActiveOverlay::ManageCategories;
                self.state.edit_cat_target_id = None;
                self.state.edit_cat_is_builtin = false;
                self.state.edit_cat_name.clear();
                self.state.edit_cat_base_type = "all".to_string();
                self.state.edit_cat_keywords.clear();
                self.state.edit_cat_apps.clear();
                self.state.edit_cat_tag.clear();
                self.state.overlay = ActiveOverlay::EditCategory;
                self.state.focused = FocusedField::CategoryName;
                self.activate_for_input();
            }
            UiAction::OpenEditCategoryOverlay(id) => {
                self.state.edit_cat_return_to_manage =
                    self.state.overlay == ActiveOverlay::ManageCategories;
                if let Some(cc) = self
                    .state
                    .settings_mgr
                    .settings
                    .find_custom_category(&id)
                    .cloned()
                {
                    self.state.edit_cat_target_id = Some(cc.id.clone());
                    self.state.edit_cat_is_builtin = false;
                    self.state.edit_cat_name.set_text(&cc.name);
                    self.state.edit_cat_base_type = cc.normalized_base_type().to_string();
                    self.state.edit_cat_keywords.set_text(&cc.match_keywords);
                    self.state.edit_cat_apps.set_text(&cc.match_apps);
                    self.state.edit_cat_tag.set_text(&cc.match_tag);
                } else {
                    self.state.edit_cat_target_id = Some(id.clone());
                    self.state.edit_cat_is_builtin = true;
                    let cur = self
                        .state
                        .settings_mgr
                        .settings
                        .category_custom_labels
                        .get(&id)
                        .cloned()
                        .unwrap_or_default();
                    self.state.edit_cat_name.set_text(&cur);
                }
                self.state.overlay = ActiveOverlay::EditCategory;
                self.state.focused = FocusedField::CategoryName;
                self.activate_for_input();
            }
            UiAction::DeleteCustomCategory(id) => {
                if self
                    .state
                    .settings_mgr
                    .settings
                    .delete_custom_category(&id)
                {
                    let _ = self.state.settings_mgr.save();
                    if self.state.active_category == id {
                        self.state.active_category = "all".to_string();
                        self.state.list_scroll_y = 0.0;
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
                        let _ = self.state.settings_mgr.save();
                        self.state.set_toast(tr(&lang, "ToastCategorySaved"));
                    }
                } else {
                    let name = self.state.edit_cat_name.text.trim().to_string();
                    if name.is_empty() {
                        self.state.set_toast(tr(&lang, "ToastCategoryNeedName"));
                        return;
                    }
                    let def = copybox_core::models::CustomCategoryDef {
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
                    let _ = self.state.settings_mgr.save();
                    if self
                        .state
                        .active_category
                        .starts_with(copybox_core::models::CUSTOM_CATEGORY_PREFIX)
                    {
                        self.state.refresh_cards();
                    }
                    self.state.set_toast(tr(&lang, "ToastCategorySaved"));
                }
                let return_manage = self.state.edit_cat_return_to_manage;
                self.state.edit_cat_target_id = None;
                self.state.edit_cat_is_builtin = false;
                self.state.edit_cat_return_to_manage = false;
                self.state.overlay = if return_manage {
                    ActiveOverlay::ManageCategories
                } else if !self.uses_compact_layout() {
                    ActiveOverlay::CenteredSettings
                } else {
                    ActiveOverlay::None
                };
                self.state.focused = FocusedField::None;
                self.ensure_noactivate_style();
            }
            UiAction::ResetVisibleCategories => {
                self.state.settings_mgr.settings.reset_visible_categories();
                let _ = self.state.settings_mgr.save();
                self.state.set_toast(tr(&lang, "ToastCustomizeReset"));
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
                let _ = self.state.settings_mgr.save();
                if next {
                    if self.state.sidebar_view == SidebarView::Snippets {
                        let q = self.state.snippet_search_input.text.clone();
                        self.state.search_input.set_text(&q);
                        self.state.refresh_snippets();
                    } else {
                        let q = self.state.search_input.text.clone();
                        self.state.snippet_search_input.set_text(&q);
                        self.state.refresh_cards();
                    }
                    self.state.set_toast(tr(&lang, "ToastLinkSearchOn"));
                } else {
                    self.state.linked_snippet_hits.clear();
                    self.state.linked_clipboard_hits.clear();
                    self.state.set_toast(tr(&lang, "ToastLinkSearchOff"));
                }
            }
            UiAction::ImportDitto => {
                if self.state.ditto_import_busy {
                    self.state.set_toast(tr(&lang, "ToastDittoImportBusy"));
                    return;
                }
                let default_dir = find_default_ditto_db_path()
                    .and_then(|p| p.parent().map(|d| d.to_path_buf()));
                self.in_modal_dialog = true;
                let picked = pick_open_file_with_dir(
                    self.hwnd,
                    "Ditto Database (*.db)",
                    "*.db",
                    default_dir.as_deref(),
                );
                self.finish_modal_popup_guard();
                if let Some(path) = picked {
                    let (tx, rx) = std::sync::mpsc::channel();
                    self.pending_ditto_rx = Some(rx);
                    self.state.ditto_import_busy = true;
                    self.state.set_toast(tr(&lang, "ToastDittoImporting"));
                    let db_c = self.state.db.clone();
                    let hwnd_raw = self.hwnd.0 as isize;
                    std::thread::spawn(move || {
                        let outcome = import_ditto_db(&path, &db_c, dib_bytes_to_png);
                        let _ = tx.send(outcome);
                        unsafe {
                            let _ = PostMessageW(
                                HWND(hwnd_raw as *mut _),
                                WM_APP_DITTO_IMPORT_DONE,
                                WPARAM(0),
                                LPARAM(0),
                            );
                        }
                    });
                }
            }
            UiAction::BackupPasswordSubmitPlain => {
                self.submit_backup_password(false);
                return;
            }
            UiAction::BackupPasswordSubmitEncrypted => {
                self.submit_backup_password(true);
                return;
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
            UiAction::ClearHistoryConfirm => {
                self.in_modal_dialog = true;
                let owner = if self.visible {
                    self.hwnd
                } else {
                    HWND::default()
                };
                let ok = confirm_dialog(
                    owner,
                    tr(&lang, "ConfirmClearTitle"),
                    tr(&lang, "ConfirmClearMsg"),
                );
                self.in_modal_dialog = false;
                if ok {
                    let _ = self.state.db.clear_all();
                    self.has_pending_burns = false;
                    self.sync_burn_timer();
                    self.state.reload_all();
                }
            }
            UiAction::RestartAsAdmin => {
                if !self.state.is_elevated {
                    self.in_modal_dialog = true;
                    let launched = restart_as_administrator(!self.visible);
                    self.in_modal_dialog = false;
                    if launched {
                        self.request_exit();
                        return;
                    }
                    self.state.set_toast(tr(&lang, "ToastAdminRestartCancelled"));
                }
            }
            UiAction::OpenGithubReleases => {
                if open_url_or_uri(GITHUB_RELEASES_URL) {
                    self.state.set_toast(tr(&lang, "ToastOpenedGithub"));
                }
            }
            UiAction::OpenGithubRepo => {
                if open_url_or_uri(GITHUB_REPO_URL) {
                    self.state.set_toast(tr(&lang, "ToastOpenedGithub"));
                }
            }
            UiAction::ToggleAutoCheckUpdates => {
                let next = !self.state.settings_mgr.settings.auto_check_updates;
                self.state.settings_mgr.settings.auto_check_updates = next;
                let _ = self.state.settings_mgr.save();
                if next && self.state.available_update.is_none() && !self.is_self_test {
                    self.start_update_check(false);
                }
            }
            UiAction::CheckForUpdatesManual => {
                self.start_update_check(true);
            }
            UiAction::OpenUpdateOverlay => {
                if self.state.available_update.is_some() {
                    self.state.update_modal_scroll_y = 0.0;
                    self.state.focused = FocusedField::None;
                    self.state.overlay = ActiveOverlay::UpdateAvailable;
                    self.activate_for_input();
                    self.sync_noactivate_kb_hook_policy();
                }
            }
            UiAction::DismissUpdateBanner => {
                self.state.update_banner_dismissed = true;
            }
            UiAction::SkipAvailableUpdate => {
                if let Some(info) = self.state.available_update.clone() {
                    self.state.settings_mgr.settings.ignored_update_version = info.version.clone();
                    let _ = self.state.settings_mgr.save();
                    self.state.update_banner_dismissed = true;
                    if self.state.overlay == ActiveOverlay::UpdateAvailable {
                        self.state.overlay = ActiveOverlay::None;
                        self.ensure_noactivate_style();
                        self.sync_noactivate_kb_hook_policy();
                    }
                    self.state.set_toast(tr_fmt1(
                        &lang,
                        "UpdateStatusSkippedFmt",
                        &info.version,
                    ));
                }
            }
            UiAction::OpenUpdateDownloadUrl => {
                let url = self
                    .state
                    .available_update
                    .as_ref()
                    .map(|u| u.html_url.as_str())
                    .unwrap_or(GITHUB_RELEASES_URL);
                if open_url_or_uri(url) {
                    self.state.set_toast(tr(&lang, "ToastOpenedGithub"));
                }
                if self.state.overlay == ActiveOverlay::UpdateAvailable {
                    self.state.overlay = ActiveOverlay::None;
                    self.ensure_noactivate_style();
                    self.sync_noactivate_kb_hook_policy();
                }
            }
            UiAction::CleanOldImages => {
                match self.state.db.clean_old_unpinned_images(14) {
                    Ok((removed, freed)) if removed > 0 || freed > 0 => {
                        self.state.reload_all();
                        self.state.refresh_storage_usage();
                        self.thumbs.clear();
                        play_pop_cue(&self.state.settings_mgr.settings);
                        self.state.set_toast(tr_fmt2(
                            &lang,
                            "ToastCleanedImages",
                            removed,
                            format_file_size(freed),
                        ));
                    }
                    _ => {
                        self.state.refresh_storage_usage();
                        self.state.set_toast(tr(&lang, "ToastNoOldImages"));
                    }
                }
            }
            UiAction::UndoLastDelete => {
                self.undo_last_delete();
                return;
            }
            UiAction::ExitApp => {
                self.request_exit();
                return;
            }
            UiAction::LanCopyUrl => {
                if let Some(ref srv) = self.state.lan_server {
                    let url = srv.pairing_url();
                    self.state.clip_guard.suppress_internal(1200);
                    if set_clipboard_text(&url) {
                        self.state.set_toast(tr(&lang, "ToastCopied"));
                    }
                }
            }
            UiAction::LanSaveFixedToken => {
                let raw = self.state.lan_token_input.text.clone();
                match validate_lan_fixed_token(&raw) {
                    Ok(None) => {
                        self.reset_lan_token_to_random();
                    }
                    Ok(Some(tok)) => {
                        self.state.settings_mgr.settings.lan_fixed_token = tok.clone();
                        let _ = self.state.settings_mgr.save();
                        self.apply_lan_session_token(&tok);
                        self.state.focused = FocusedField::None;
                        self.state.dragging_text_field = None;
                        self.ensure_noactivate_style();
                        self.state.set_toast(tr(&lang, "ToastLanTokenFixed"));
                    }
                    Err(LanTokenError::TooShort) => {
                        self.state.focused = FocusedField::LanToken;
                        self.state.set_toast(tr(&lang, "ToastLanTokenTooShort"));
                    }
                    Err(LanTokenError::TooLong) => {
                        self.state.focused = FocusedField::LanToken;
                        self.state.set_toast(tr(&lang, "ToastLanTokenTooLong"));
                    }
                    Err(LanTokenError::InvalidChars) => {
                        self.state.focused = FocusedField::LanToken;
                        self.state.set_toast(tr(&lang, "ToastLanTokenInvalidChars"));
                    }
                }
            }
            UiAction::LanResetRandomToken => {
                self.reset_lan_token_to_random();
            }
            UiAction::ConfirmDeleteProceedAll => {
                let pending = self.state.pending_delete_confirm.take();
                self.state.overlay = ActiveOverlay::None;
                self.ensure_noactivate_style();
                if let Some(p) = pending {
                    match p {
                        PendingDeleteConfirm::PinnedCard { id, .. } => {
                            self.delete_cards_with_undo(&[id]);
                        }
                        PendingDeleteConfirm::BatchCards { all_ids, .. } => {
                            self.state.clear_multi_select();
                            self.delete_cards_with_undo(&all_ids);
                        }
                        PendingDeleteConfirm::Snippet { id, .. } => {
                            if self.state.db.delete_snippet(id).unwrap_or(false) {
                                self.state.refresh_snippets();
                                self.sync_text_expander_cache();
                                self.state.set_toast(tr(&lang, "ToastSnippetDeleted"));
                            }
                        }
                    }
                }
            }
            UiAction::ConfirmDeleteProceedUnpinnedOnly => {
                let pending = self.state.pending_delete_confirm.take();
                self.state.overlay = ActiveOverlay::None;
                self.ensure_noactivate_style();
                if let Some(PendingDeleteConfirm::BatchCards { unpinned_ids, .. }) = pending {
                    self.state.clear_multi_select();
                    // Re-verify live DB pin state so an item pinned by background auto-rules
                    // while the confirmation modal was open is NEVER accidentally deleted!
                    let still_unpinned: Vec<i64> = unpinned_ids
                        .into_iter()
                        .filter(|&id| {
                            self.state
                                .db
                                .get_item_by_id(id)
                                .ok()
                                .flatten()
                                .map(|it| !it.is_pinned)
                                .unwrap_or(false)
                        })
                        .collect();
                    if !still_unpinned.is_empty() {
                        self.delete_cards_with_undo(&still_unpinned);
                    }
                }
            }
            UiAction::LanHideOverlay | UiAction::OverlayCancel => {
                let return_manage = self.state.overlay == ActiveOverlay::EditCategory
                    && self.state.edit_cat_return_to_manage;
                let return_centered_settings = !return_manage
                    && self.state.overlay == ActiveOverlay::EditCategory
                    && !self.uses_compact_layout();
                self.state.overlay = if return_manage {
                    ActiveOverlay::ManageCategories
                } else if return_centered_settings {
                    ActiveOverlay::CenteredSettings
                } else {
                    ActiveOverlay::None
                };
                self.state.pending_delete_confirm = None;
                self.exit_search_and_focus();
                self.state.dragging_text_field = None;
                self.state.edit_card_id = None;
                self.state.edit_snippet_id = None;
                self.state.clear_editor_buffers();
                self.state.rename_card_id = None;
                self.state.edit_auto_rule_idx = None;
                self.state.edit_cat_target_id = None;
                self.state.edit_cat_is_builtin = false;
                self.state.edit_cat_return_to_manage = false;
                self.state.backup_pwd_input.clear();
                self.state.backup_pwd_target_path.clear();
                self.state.backup_pwd_busy = false;
                self.state.qr_source_card_id = None;
                self.state.qr_matrix = None;
                self.state.qr_text.clear();
                self.sync_noactivate_kb_hook_policy();
            }
            UiAction::LanStopService => {
                if let Some(mut srv) = self.state.lan_server.take() {
                    srv.stop();
                }
                self.state.lan_qr = None;
                self.state.overlay = ActiveOverlay::None;
                self.state.focused = FocusedField::None;
                self.state.dragging_text_field = None;
                self.ensure_noactivate_style();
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
                        it.custom_tag = name.clone();
                        it.char_count = tpl.chars().count() as i64;
                        it.sha256 = sha256_hex(tpl.as_bytes());
                        let _ = self.state.db.insert_item(&mut it);
                    }
                    self.state.reload_all();
                }
                self.state.overlay = ActiveOverlay::None;
                self.state.focused = FocusedField::None;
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
                    let _ = self.state.settings_mgr.save();
                    self.register_all_hotkeys();
                }
                self.state.overlay = ActiveOverlay::None;
                self.state.focused = FocusedField::None;
            }
            UiAction::EditCardFormatJson => {
                if self.state.edit_body_input.apply_format_json() {
                    self.state.edit_card_is_code = true;
                    let role = self.edit_body_font_role();
                    if let Some(ref gfx) = self.gfx {
                        self.state.edit_body_input.ensure_caret_visible(gfx, role);
                    }
                    self.state.focused = FocusedField::EditCardBody;
                } else {
                    self.state.set_toast(tr(&lang, "ToastJsonInvalid"));
                }
            }
            UiAction::EditCardStripBlanks => {
                let _ = self.state.edit_body_input.apply_strip_blank_lines();
                let role = self.edit_body_font_role();
                if let Some(ref gfx) = self.gfx {
                    self.state.edit_body_input.ensure_caret_visible(gfx, role);
                }
                self.state.focused = FocusedField::EditCardBody;
            }
            UiAction::EditCardTrimLines => {
                let _ = self.state.edit_body_input.apply_trim_lines();
                let role = self.edit_body_font_role();
                if let Some(ref gfx) = self.gfx {
                    self.state.edit_body_input.ensure_caret_visible(gfx, role);
                }
                self.state.focused = FocusedField::EditCardBody;
            }
            UiAction::EditCardRestore => {
                let orig_body = self.state.edit_orig_content.clone();
                let orig_sum = self.state.edit_orig_summary.clone();
                let _ = self.state.edit_body_input.restore_text(&orig_body);
                self.state.edit_summary_input.set_text(orig_sum);
                let role = self.edit_body_font_role();
                if let Some(ref gfx) = self.gfx {
                    self.state.edit_body_input.ensure_caret_visible(gfx, role);
                }
                self.state.focused = FocusedField::EditCardBody;
            }
            UiAction::EditCardSave => {
                self.save_edited_card(false, false);
                return;
            }
            UiAction::EditCardSaveAsNew => {
                self.save_edited_card(true, false);
                return;
            }
            UiAction::EditCardSaveAndPaste => {
                self.save_edited_card(false, true);
                return;
            }
            UiAction::RenameCardSave => {
                self.save_renamed_card(false);
                return;
            }
            UiAction::RenameCardClear => {
                self.save_renamed_card(true);
                return;
            }
            UiAction::TrimMemoryNow => {
                self.thumbs.clear_and_shrink();
                self.preview_popup.reclaim_resources();
                self.queue_hud.reclaim_resources();
                self.state.reclaim_light_idle_caches();
                self.state.db.shrink_memory();
                unsafe {
                    CoFreeUnusedLibraries();
                }
                trim_working_set();
                self.state.memory_text = get_formatted_memory_usage();
                self.state.set_toast(self.state.memory_text.clone());
            }
            UiAction::Scrollbar(_) => {}
            UiAction::ScrollToTop(target) => match target {
                ScrollbarTarget::CardList => {
                    self.state.list_scroll_y = 0.0;
                    self.state.selected_index = 0;
                }
                ScrollbarTarget::SnippetList => {
                    self.state.snippet_scroll_y = 0.0;
                    self.state.snippet_selected_idx = 0;
                }
                ScrollbarTarget::Settings => {
                    self.state.settings_scroll_y = 0.0;
                }
                ScrollbarTarget::Hotkeys => {
                    self.state.hotkeys_scroll_y = 0.0;
                }
                ScrollbarTarget::EditCardBody => {
                    self.state.edit_body_input.scroll_y = 0.0;
                }
                ScrollbarTarget::ManageModal => {
                    self.state.manage_modal_scroll_y = 0.0;
                }
                ScrollbarTarget::UpdateModal => {
                    self.state.update_modal_scroll_y = 0.0;
                }
            },
        }
        self.invalidate();
    }

    fn request_exit(&mut self) {
        popup_menu::dismiss_active_popup_menu();
        self.state.ocr_backfill_cancel.store(true, Ordering::SeqCst);
        if let Some(mut srv) = self.state.lan_server.take() {
            srv.stop();
        }
        self.tray = None;
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }

    fn on_text_changed(&mut self) {
        let linked = self.state.settings_mgr.settings.link_clipboard_and_snippets_search;
        match self.state.focused {
            FocusedField::Search => {
                self.state.list_scroll_y = 0.0;
                self.state.selected_index = 0;
                if linked {
                    let q = self.state.search_input.text.clone();
                    if self.state.snippet_search_input.text != q {
                        self.state.snippet_search_input.set_text(&q);
                        self.state.snippet_scroll_y = 0.0;
                    }
                }
                self.state.refresh_cards();
            }
            FocusedField::SnippetSearch => {
                self.state.snippet_scroll_y = 0.0;
                if linked {
                    let q = self.state.snippet_search_input.text.clone();
                    if self.state.search_input.text != q {
                        self.state.search_input.set_text(&q);
                        self.state.list_scroll_y = 0.0;
                        self.state.selected_index = 0;
                    }
                }
                self.state.refresh_snippets();
            }
            FocusedField::SettingsSearch => {
                self.state.settings_scroll_y = 0.0;
            }
            FocusedField::Scratchpad => {
                self.state.settings_mgr.settings.scratchpad_content =
                    self.state.scratchpad_input.text.clone();
                let _ = self.state.settings_mgr.save();
            }
            FocusedField::Blacklist => {
                self.state.settings_mgr.settings.custom_privacy_blacklist =
                    self.state.blacklist_input.text.clone();
                let _ = self.state.settings_mgr.save();
            }
            FocusedField::ExpanderPrefix => {
                if let Some(norm) = copybox_core::expander::normalize_expander_prefix(
                    &self.state.expander_prefix_input.text,
                ) {
                    if self.state.settings_mgr.settings.text_expander_prefix != norm {
                        self.state.settings_mgr.settings.text_expander_prefix = norm;
                        let _ = self.state.settings_mgr.save();
                        self.sync_text_expander_cache();
                    }
                }
            }
            _ => {}
        }
        self.invalidate();
    }

    fn paint(&mut self) {
        self.paint_with_opts(None, None, 255, false);
    }

    fn paint_with_opts(
        &mut self,
        pos_override: Option<POINT>,
        size_override: Option<(u32, u32)>,
        master_alpha: u8,
        resizing: bool,
    ) {
        unsafe {
            if IsIconic(self.hwnd).as_bool() {
                return;
            }
        }
        let (px_w, px_h) = if let Some((w, h)) = size_override {
            (w.max(1), h.max(1))
        } else {
            let mut rc = RECT::default();
            unsafe {
                if GetClientRect(self.hwnd, &mut rc).is_err() {
                    return;
                }
            }
            ((rc.right - rc.left).max(1) as u32, (rc.bottom - rc.top).max(1) as u32)
        };

        if self.gfx.is_none() {
            self.gfx = GfxContext::new().ok();
        }
        let font_pct = self.state.settings_mgr.settings.font_size_percent;
        let scale_mode = self.state.settings_mgr.settings.effective_scale_mode();
        if let Some(ref mut gfx) = self.gfx {
            gfx.apply_scale_mode(font_pct, scale_mode);
        }
        let Some(ref gfx) = self.gfx else { return };

        let dip_w = px_w as f32 / self.dpi_scale;
        let dip_h = px_h as f32 / self.dpi_scale;
        let use_minimal = self.uses_minimal_layout();
        let use_compact = self.uses_compact_layout();
        let use_layered = self.uses_layered_surface();
        self.state.has_right_resize_edge =
            !self.is_sidebar_mode() || (self.active_dock_left && !self.is_sidebar_top_dock());
        self.sync_noactivate_kb_flags();

        if use_layered {
            // TRUE per-pixel 32bpp premultiplied alpha via UpdateLayeredWindow(ULW_ALPHA):
            // Renders Sidebar, Centered & Cursor modes with background-only transparency while keeping
            // foreground text, icons & images 100% opaque (alpha=255), plus 120FPS hardware master-alpha animations!
            if self.layered.is_none() {
                self.layered = LayeredSurface::new(gfx, px_w, px_h).ok();
            }
            if let Some(ref mut surf) = self.layered {
                let sized_ok = if resizing {
                    surf.ensure_size_for_resize(px_w, px_h).is_ok()
                } else {
                    surf.ensure_size(px_w, px_h).is_ok()
                };
                if sized_ok {
                    let hover = self.hover_pt;
                    let state = &mut self.state;
                    let res = surf
                        .render_only(gfx, &mut self.thumbs, self.dpi_scale, |canvas| {
                            if use_minimal {
                                render_minimal(canvas, state, dip_w, dip_h, hover);
                            } else if use_compact {
                                render_sidebar(canvas, state, dip_w, dip_h, hover);
                            } else {
                                render_centered(canvas, state, dip_w, dip_h, hover);
                            }
                            draw_middle_autoscroll_anchor(canvas, state, dip_w, dip_h);
                        })
                        .and_then(|_| surf.present_at(self.hwnd, pos_override, master_alpha));
                    if res.is_ok() {
                        self.last_layered_ok = true;
                    } else {
                        self.last_layered_ok = false;
                        self.thumbs.clear();
                        self.layered = None;
                    }
                }
            }
            if !resizing {
                self.sync_hover_preview();
            }
            return;
        }

        if self.rt.is_none() {
            self.rt = gfx
                .create_hwnd_target(self.hwnd, px_w, px_h, 96.0 * self.dpi_scale)
                .ok();
        }
        let Some(rt) = self.rt.clone() else { return };

        unsafe {
            // ALWAYS guarantee RT pixel buffer size & DPI match the live client rect and dpi_scale!
            let cur_sz = rt.GetPixelSize();
            if cur_sz.width != px_w || cur_sz.height != px_h {
                let _ = rt.Resize(&D2D_SIZE_U {
                    width: px_w,
                    height: px_h,
                });
            }
            let target_dpi = 96.0 * self.dpi_scale;
            rt.SetDpi(target_dpi, target_dpi);
            let rt_dip = rt.GetSize();

            rt.BeginDraw();
            {
                let base: &windows::Win32::Graphics::Direct2D::ID2D1RenderTarget = &rt;
                let mut canvas = crate::gfx::Canvas::new(gfx, base, &mut self.thumbs);
                if use_minimal {
                    render_minimal(
                        &mut canvas,
                        &mut self.state,
                        rt_dip.width,
                        rt_dip.height,
                        self.hover_pt,
                    );
                } else {
                    render_sidebar(
                        &mut canvas,
                        &mut self.state,
                        rt_dip.width,
                        rt_dip.height,
                        self.hover_pt,
                    );
                }
                draw_middle_autoscroll_anchor(&mut canvas, &self.state, rt_dip.width, rt_dip.height);
            }
            if rt.EndDraw(None, None).is_err() {
                self.thumbs.clear();
                self.rt = None;
            }
        }
        self.sync_hover_preview();
    }
}

unsafe fn get_host(hwnd: HWND) -> Option<&'static mut WindowHost> {
    let ptr = get_window_long_ptr(hwnd, GWLP_USERDATA) as *mut WindowHost;
    if ptr.is_null() {
        None
    } else {
        Some(&mut *ptr)
    }
}

unsafe extern "system" fn main_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_NCHITTEST => {
            if let Some(h) = get_host(hwnd) {
                if !h.visible
                    || h.in_modal_dialog
                    || h.window_anim.is_some()
                    || h.state.dragging_slider.is_some()
                    || h.active_scrollbar.is_some()
                    || h.active_middle_scroll.is_some()
                    || h.drag_candidate.is_some()
                    || h.state.card_reorder.is_some()
                    || h.active_window_move.is_some()
                    || h.alt_drag_paste.is_some()
                    || h.state.overlay != ActiveOverlay::None
                {
                    return LRESULT(HTCLIENT as isize);
                }
                if let Some(wr) = get_window_rect(hwnd) {
                    let sx = (lparam.0 & 0xFFFF) as i16 as i32;
                    let sy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    let dip_x = (sx - wr.left) as f32 / h.dpi_scale;
                    let dip_y = (sy - wr.top) as f32 / h.dpi_scale;
                    let on_scrollbar = h.state.hit_test_scrollbar(dip_x, dip_y).is_some();
                    let ht = hit_test_window_nc_ex(
                        wr,
                        sx,
                        sy,
                        h.monitor_dpi_scale.max(1.0),
                        h.is_sidebar_mode(),
                        h.active_dock_left,
                        h.is_sidebar_top_dock(),
                        on_scrollbar,
                    );
                    return LRESULT(ht as isize);
                }
            }
            LRESULT(HTCLIENT as isize)
        }
        WM_SETCURSOR => {
            if let Some(h) = get_host(hwnd) {
                if let Some(ms) = h.active_middle_scroll {
                    let _ = SetCursor(match ms.axis {
                        MiddleScrollAxis::Vertical => h.cursors.size_ns,
                        MiddleScrollAxis::Horizontal => h.cursors.size_we,
                    });
                    return LRESULT(1);
                }
                if h.active_scrollbar.is_some() {
                    let _ = SetCursor(h.cursors.arrow);
                    return LRESULT(1);
                }
                if let Some(rz) = h.active_resize {
                    let _ = SetCursor(h.cursors.for_resize_ht(rz.edge));
                    return LRESULT(1);
                }
                if h.alt_drag_paste.is_some() {
                    let _ = SetCursor(h.cursors.no);
                    return LRESULT(1);
                }
                if h.state.dragging_text_field.is_some() || h.state.edit_body_input.dragging_selection
                {
                    let _ = SetCursor(h.cursors.ibeam);
                    return LRESULT(1);
                }
                if h.state.card_reorder.is_some()
                    || h.active_window_move.map(|m| m.moved).unwrap_or(false)
                {
                    let _ = SetCursor(h.cursors.size_all);
                    return LRESULT(1);
                }
                let ht = (lparam.0 & 0xFFFF) as u32;
                if is_resize_ht(ht) {
                    let _ = SetCursor(h.cursors.for_resize_ht(ht));
                    return LRESULT(1);
                }
                if ht == HTCLIENT {
                    // Explicitly own HTCLIENT cursor here so DefWindowProcW NEVER resets the
                    // cursor back to class IDC_ARROW on every mouse move (kills 60-125Hz cursor flicker!).
                    let _ = SetCursor(if h.hover_ibeam_cursor {
                        h.cursors.ibeam
                    } else if h.hover_hand_cursor {
                        h.cursors.hand
                    } else {
                        h.cursors.arrow
                    });
                    return LRESULT(1);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_NCLBUTTONDOWN => {
            if let Some(h) = get_host(hwnd) {
                if h.active_middle_scroll.is_some() {
                    h.stop_middle_autoscroll();
                    return LRESULT(0);
                }
                h.prev_mouse_down = true;
                let ht = wparam.0 as u32;
                if is_resize_ht(ht) {
                    if let Some(wr) = get_window_rect(hwnd) {
                        let lparam_pt = POINT {
                            x: (lparam.0 & 0xFFFF) as i16 as i32,
                            y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
                        };
                        let pt = get_cursor_pos().unwrap_or(lparam_pt);
                        h.snap_open_anim_if_active();
                        h.cancel_hover_preview();
                        let uipi_blocking = is_foreground_uipi_blocking_input(hwnd);
                        h.activate_for_uipi_drag_if_needed();
                        let prim_down = is_primary_mouse_down();
                        let uipi_no_async_key = if prim_down {
                            false
                        } else if uipi_blocking {
                            true
                        } else {
                            // Touchpad tap or ultra-fast click on border: never enter sticky resize!
                            return LRESULT(0);
                        };
                        h.in_modal_dialog = true;
                        let scale_ui = h.state.settings_mgr.settings.resize_scales_ui;
                        let start_font_pct =
                            h.state.settings_mgr.settings.font_size_percent.clamp(85, 140);
                        let start_scale_mode =
                            h.state.settings_mgr.settings.effective_scale_mode();
                        h.active_resize = Some(ActiveResize {
                            edge: ht,
                            start_cursor: pt,
                            start_rect: wr,
                            last_rect: wr,
                            pending_rect: None,
                            last_paint: Instant::now() - Duration::from_millis(20),
                            uipi_no_async_key,
                            scale_ui,
                            start_font_pct,
                            start_scale_mode,
                        });
                        let _ = SetCapture(hwnd);
                        let _ = SetTimer(hwnd, TIMER_DRAG_TRACK, 8, None);
                        let _ = SetCursor(h.cursors.for_resize_ht(ht));
                        return LRESULT(0);
                    }
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_GETMINMAXINFO => {
            if let Some(h) = get_host(hwnd) {
                if lparam.0 != 0 {
                    let mmi = &mut *(lparam.0 as *mut MINMAXINFO);
                    let (min_w, max_w, min_h, max_h) = h.resize_dip_limits();
                    let mon = get_monitor_bounds_for_window(hwnd);
                    let mon_w = (mon.work_rect.right - mon.work_rect.left).max(320);
                    let mon_h = (mon.work_rect.bottom - mon.work_rect.top).max(300);
                    let is_top_dock = h.is_sidebar_top_dock();
                    let cap_w = if h.is_sidebar_mode() && !is_top_dock {
                        ((mon_w as f32) * 0.62).round().max(300.0) as i32
                    } else {
                        mon_w
                    };
                    let cap_h = if is_top_dock {
                        ((mon_h as f32) * 0.70).round().max(220.0) as i32
                    } else {
                        mon_h
                    };
                    let mon_dpi = h.monitor_dpi_scale.max(1.0);
                    let min_px_w = ((min_w as f32 * mon_dpi).round() as i32).min(cap_w);
                    let max_px_w = ((max_w as f32 * mon_dpi).round() as i32)
                        .min(cap_w)
                        .max(min_px_w);
                    let min_px_h = ((min_h as f32 * mon_dpi).round() as i32).min(cap_h);
                    let max_px_h = ((max_h as f32 * mon_dpi).round() as i32)
                        .min(cap_h)
                        .max(min_px_h);
                    mmi.ptMinTrackSize.x = min_px_w;
                    mmi.ptMinTrackSize.y = min_px_h;
                    mmi.ptMaxTrackSize.x = max_px_w;
                    mmi.ptMaxTrackSize.y = max_px_h;
                    return LRESULT(0);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_ENTERSIZEMOVE => {
            if let Some(h) = get_host(hwnd) {
                h.snap_open_anim_if_active();
                h.cancel_hover_preview();
                h.sizemove_start_rect = get_window_rect(hwnd);
                h.sizemove_start_font_pct = Some(
                    h.state.settings_mgr.settings.font_size_percent.clamp(85, 140),
                );
                h.sizemove_start_scale_mode =
                    Some(h.state.settings_mgr.settings.effective_scale_mode());
                h.in_modal_dialog = true;
            }
            LRESULT(0)
        }
        WM_SIZING => {
            if let Some(h) = get_host(hwnd) {
                if lparam.0 != 0 {
                    let rect = &mut *(lparam.0 as *mut RECT);
                    let (min_w, max_w, _min_h, _max_h) = h.resize_dip_limits();
                    let mon = get_monitor_bounds_for_window(hwnd);
                    let mon_dpi = (mon.dpi_scale_x as f32).max(1.0);
                    if h.is_sidebar_mode() {
                        if let Some(start) = h.sizemove_start_rect {
                            if h.is_sidebar_top_dock() {
                                let (_, _, min_h, max_h) = h.resize_dip_limits();
                                let mon_h = (mon.work_rect.bottom - mon.work_rect.top).max(260);
                                let cap_h = ((mon_h as f32) * 0.70).round().max(220.0) as i32;
                                let min_px_h = ((min_h as f32 * mon_dpi).round() as i32).min(cap_h);
                                let max_px_h = ((max_h as f32 * mon_dpi).round() as i32)
                                    .min(cap_h)
                                    .max(min_px_h);
                                rect.left = start.left;
                                rect.right = start.right;
                                rect.top = start.top;
                                rect.bottom = rect
                                    .bottom
                                    .clamp(start.top + min_px_h, start.top + max_px_h);
                            } else {
                                let mon_w = (mon.work_rect.right - mon.work_rect.left).max(320);
                                let cap_w = ((mon_w as f32) * 0.62).round().max(300.0) as i32;
                                let min_px_w = ((min_w as f32 * mon_dpi).round() as i32).min(cap_w);
                                let max_px_w = ((max_w as f32 * mon_dpi).round() as i32)
                                    .min(cap_w)
                                    .max(min_px_w);
                                rect.top = start.top;
                                rect.bottom = start.bottom;
                                if h.active_dock_left {
                                    rect.left = start.left;
                                    rect.right = rect
                                        .right
                                        .clamp(start.left + min_px_w, start.left + max_px_w);
                                } else {
                                    rect.right = start.right;
                                    rect.left = rect
                                        .left
                                        .clamp(start.right - max_px_w, start.right - min_px_w);
                                }
                            }
                        }
                    }
                    let mut scale_pct = None;
                    if h.state.settings_mgr.settings.resize_scales_ui {
                        if let (Some(start), Some(start_pct)) =
                            (h.sizemove_start_rect, h.sizemove_start_font_pct)
                        {
                            let edge_ht = match wparam.0 as u32 {
                                1 => HTLEFT,
                                2 => HTRIGHT,
                                3 => HTTOP,
                                4 => HTTOPLEFT,
                                5 => HTTOPRIGHT,
                                6 => HTBOTTOM,
                                7 => HTBOTTOMLEFT,
                                8 => HTBOTTOMRIGHT,
                                _ => HTBOTTOMRIGHT,
                            };
                            let next_pct =
                                compute_border_resize_scale_pct(edge_ht, start, *rect, start_pct);
                            scale_pct = Some(next_pct);
                            let start_mode = h
                                .sizemove_start_scale_mode
                                .unwrap_or_else(|| h.state.settings_mgr.settings.effective_scale_mode());
                            let target_mode = if start_mode == UiScaleMode::UiOnly {
                                UiScaleMode::UiOnly
                            } else {
                                UiScaleMode::UiAndText
                            };
                            let s = &mut h.state.settings_mgr.settings;
                            if s.font_size_percent != next_pct
                                || s.effective_scale_mode() != target_mode
                            {
                                s.font_size_percent = next_pct;
                                s.set_scale_mode(target_mode);
                                h.sync_effective_dpi_scale();
                                if let Some(ref mut gfx) = h.gfx {
                                    gfx.apply_scale_mode(next_pct, target_mode);
                                }
                                if let Some(ref rt) = h.rt {
                                    let d = 96.0 * h.dpi_scale;
                                    rt.SetDpi(d, d);
                                }
                                h.state.sidebar_layout_ver = 0;
                                h.state.wide_layout_ver = 0;
                                h.state.invalidate_minimal_layout();
                            }
                        }
                    }
                    let outer_dip_w = ((rect.right - rect.left) as f32 / mon_dpi).round() as i32;
                    let outer_dip_h = ((rect.bottom - rect.top) as f32 / mon_dpi).round() as i32;
                    let render_dip_w = (rect.right - rect.left) as f32 / h.dpi_scale.max(0.85);
                    let cols = h.compute_wide_cols_for_render_dip(render_dip_w);
                    h.state
                        .set_resize_badge_with_scale(outer_dip_w, outer_dip_h, cols, scale_pct);
                    return LRESULT(1);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_EXITSIZEMOVE => {
            if let Some(h) = get_host(hwnd) {
                h.in_modal_dialog = false;
                if let Some(wr) = get_window_rect(hwnd) {
                    let (changed_w, changed_h) = h
                        .sizemove_start_rect
                        .map(|s| {
                            (
                                (s.right - s.left) != (wr.right - wr.left),
                                (s.bottom - s.top) != (wr.bottom - wr.top),
                            )
                        })
                        .unwrap_or((false, false));
                    if changed_w || changed_h {
                        h.persist_current_window_size(changed_w, changed_h);
                        if h.state.settings_mgr.settings.resize_scales_ui {
                            h.sync_pin_window_theme();
                        }
                        h.reclaim_resize_surface_memory();
                        if h.uses_layered_surface() {
                            h.paint();
                            let _ = ValidateRect(hwnd, None);
                        } else {
                            h.invalidate();
                        }
                    } else if let (Some(orig_pct), Some(orig_mode)) =
                        (h.sizemove_start_font_pct, h.sizemove_start_scale_mode)
                    {
                        // Cancelled WM_SIZING (e.g. Esc) — cleanly roll back any live scale preview!
                        let s = &mut h.state.settings_mgr.settings;
                        if s.font_size_percent != orig_pct || s.effective_scale_mode() != orig_mode
                        {
                            s.font_size_percent = orig_pct;
                            s.set_scale_mode(orig_mode);
                            h.apply_scale_change_live();
                        }
                        h.state.resize_badge = None;
                    }
                }
                h.sizemove_start_rect = None;
                h.sizemove_start_font_pct = None;
                h.sizemove_start_scale_mode = None;
            }
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => {
            // NEVER steal foreground focus on normal clicks unless CopyBox is already foreground!
            // Exception: when an elevated foreground window (e.g. Admin IDE / Task Manager) triggers
            // Windows UIPI masking of GetAsyncKeyState & background mouse capture, temporarily
            // activate on drag/resize/slider clicks so capture & tracking work cleanly, then restore
            // WS_EX_NOACTIVATE (and yield focus back in topmost modes) on mouse release!
            let fg = GetForegroundWindow();
            if fg != hwnd {
                if let Some(h) = get_host(hwnd) {
                    let ht = (lparam.0 & 0xFFFF) as u32;
                    let mouse_msg = ((lparam.0 >> 16) & 0xFFFF) as u32;
                    let is_lbtn_click = mouse_msg == WM_LBUTTONDOWN || mouse_msg == WM_NCLBUTTONDOWN;
                    if is_lbtn_click && ht == HTCLIENT {
                        if h.is_cursor_on_hotkey_record_btn() {
                            let cur_ex = get_window_long_ptr(hwnd, GWL_EXSTYLE);
                            if (cur_ex & (WS_EX_NOACTIVATE.0 as isize)) != 0 {
                                set_window_long_ptr(
                                    hwnd,
                                    GWL_EXSTYLE,
                                    cur_ex & !(WS_EX_NOACTIVATE.0 as isize),
                                );
                            }
                            return LRESULT(MA_ACTIVATE as isize);
                        }
                        if let Some(field) = h.cursor_text_input_field() {
                            if !h.should_use_noactivate_search(field) {
                                let cur_ex = get_window_long_ptr(hwnd, GWL_EXSTYLE);
                                if (cur_ex & (WS_EX_NOACTIVATE.0 as isize)) != 0 {
                                    set_window_long_ptr(
                                        hwnd,
                                        GWL_EXSTYLE,
                                        cur_ex & !(WS_EX_NOACTIVATE.0 as isize),
                                    );
                                }
                                return LRESULT(MA_ACTIVATE as isize);
                            }
                            return LRESULT(MA_NOACTIVATE as isize);
                        }
                    }
                    if is_lbtn_click
                        && is_foreground_uipi_blocking_input(hwnd)
                        && (is_resize_ht(ht)
                            || (ht == HTCLIENT && h.is_cursor_on_window_drag_or_slider_area()))
                    {
                        if !fg.0.is_null() {
                            h.drag_restore_fg = Some(fg);
                        }
                        let cur_ex = get_window_long_ptr(hwnd, GWL_EXSTYLE);
                        if (cur_ex & (WS_EX_NOACTIVATE.0 as isize)) != 0 {
                            set_window_long_ptr(
                                hwnd,
                                GWL_EXSTYLE,
                                cur_ex & !(WS_EX_NOACTIVATE.0 as isize),
                            );
                        }
                        return LRESULT(MA_ACTIVATE as isize);
                    }
                }
                return LRESULT(MA_NOACTIVATE as isize);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            if let Some(h) = get_host(hwnd) {
                if matches!(h.window_anim, Some(WindowAnim::PopoverFade { .. })) {
                    // Backing LayeredSurface is already rendered; avoid clobbering mid-fade alpha
                } else if h.visible || h.window_anim.is_some() {
                    h.paint();
                }
            }
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_SETTINGCHANGE => {
            if let Some(h) = get_host(hwnd) {
                h.wheel_scroll_lines = get_system_wheel_scroll_lines();
                let next_light = is_windows_apps_light_theme();
                if next_light != h.state.system_is_light_theme {
                    h.state.system_is_light_theme = next_light;
                    if h.state
                        .settings_mgr
                        .settings
                        .theme_mode
                        .eq_ignore_ascii_case("System")
                    {
                        h.apply_visual_chrome();
                        if h.visible {
                            h.invalidate();
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            if let Some(h) = get_host(hwnd) {
                let new_dpi = (wparam.0 & 0xFFFF) as u32;
                if new_dpi >= 96 {
                    h.monitor_dpi_scale = (new_dpi as f32 / 96.0).max(1.0);
                    h.sync_effective_dpi_scale();
                    let dz = (8.0 * h.monitor_dpi_scale.max(1.0)).round().clamp(8.0, 20.0) as i32;
                    MOUSE_WAKE_DEADZONE_PX.store(dz, Ordering::Relaxed);
                    if let Some(ref rt) = h.rt {
                        let d = 96.0 * h.dpi_scale;
                        rt.SetDpi(d, d);
                    }
                    h.state.sidebar_layout_ver = 0;
                    h.state.wide_layout_ver = 0;
                    h.state.invalidate_minimal_layout();
                    if h.visible && h.window_anim.is_none() {
                        if h.active_resize.is_some() {
                            if h.uses_layered_surface() {
                                h.paint();
                                let _ = ValidateRect(hwnd, None);
                            } else {
                                h.invalidate();
                            }
                        } else if (h.sizemove_start_rect.is_some()
                            || h.active_window_move.is_some())
                            && lparam.0 != 0
                        {
                            let z = if h.should_keep_window_topmost() {
                                HWND_TOPMOST
                            } else {
                                HWND_NOTOPMOST
                            };
                            let sr = *(lparam.0 as *const RECT);
                            let nw = (sr.right - sr.left).max(200);
                            let nh = (sr.bottom - sr.top).max(200);
                            let _ = SetWindowPos(hwnd, z, sr.left, sr.top, nw, nh, SWP_NOACTIVATE);
                            if let Some(ref mut mv) = h.active_window_move {
                                mv.start_pos = POINT { x: sr.left, y: sr.top };
                                mv.last_pos = mv.start_pos;
                                if let Some(cur) = get_cursor_pos() {
                                    mv.start_cursor = cur;
                                }
                            }
                            if h.state.picking_cursor_custom_pos {
                                h.state.picking_cursor_pos_live = (sr.left, sr.top);
                            }
                            h.paint_with_opts(
                                Some(POINT { x: sr.left, y: sr.top }),
                                Some((nw as u32, nh as u32)),
                                255,
                                false,
                            );
                            let _ = ValidateRect(hwnd, None);
                        } else {
                            h.reposition_visible_window_live();
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_SIZE => {
            if wparam.0 == SIZE_MINIMIZED as usize {
                if let Some(h) = get_host(hwnd) {
                    h.cancel_recording_hotkey();
                    h.cancel_hover_preview();
                    h.finish_card_reorder(false);
                    h.finish_window_move(true);
                    h.finish_scrollbar_drag(true);
                    h.clear_noactivate_search_mode();
                    HOST_VISIBLE_FOR_HOOK.store(false, Ordering::SeqCst);
                    h.stop_middle_autoscroll();
                    h.uninstall_outside_mouse_hook();
                    h.uninstall_noactivate_kb_hook();
                    h.centered_was_minimized = true;
                    h.state.focused = FocusedField::None;
                    h.state.dragging_slider = None;
                    h.state.revealed_snippet_masks.clear();
                    h.slider_drag_px_track = None;
                    h.slider_drag_uipi = false;
                    h.slider_drag_start_font_pct = None;
                    h.hover_pt = None;
                    let _ = KillTimer(hwnd, TIMER_MEM_REFRESH);
                    let _ = KillTimer(hwnd, TIMER_HW_SYNC);
                    let _ = KillTimer(hwnd, TIMER_CLICK_OUTSIDE);
                    let _ = SetTimer(hwnd, TIMER_IDLE_TRIM, 5000, None);
                    h.sync_tray_icon_visibility(false);
                }
                return LRESULT(0);
            }
            if let Some(h) = get_host(hwnd) {
                if h.is_centered_mode()
                    && h.visible
                    && h.centered_was_minimized
                    && !IsIconic(hwnd).as_bool()
                {
                    h.on_centered_restored_from_taskbar();
                }
                let mut rc = RECT::default();
                if GetClientRect(hwnd, &mut rc).is_ok() {
                    let w = (rc.right - rc.left).max(1) as u32;
                    let hpx = (rc.bottom - rc.top).max(1) as u32;
                    if let Some(ref rt) = h.rt {
                        let _ = rt.Resize(&D2D_SIZE_U {
                            width: w,
                            height: hpx,
                        });
                    }
                    if h.visible
                        && !h.suppress_wm_size_paint
                        && h.uses_layered_surface()
                        && h.active_resize.is_none()
                        && !matches!(h.window_anim, Some(WindowAnim::PopoverFade { .. }))
                    {
                        if h.db_dirty {
                            h.state.reload_all();
                            h.db_dirty = false;
                        }
                        h.paint();
                        let _ = ValidateRect(hwnd, None);
                    } else {
                        h.invalidate();
                    }
                }
            }
            LRESULT(0)
        }
        WM_CLIPBOARDUPDATE => {
            if let Some(h) = get_host(hwnd) {
                h.on_clipboard_update();
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            if let Some(h) = get_host(hwnd) {
                if h.state.recording_hotkey.is_some() {
                    return LRESULT(0);
                }
                if popup_menu::is_active() {
                    popup_menu::dismiss_active_popup_menu();
                    return LRESULT(0);
                }
                if h.in_modal_dialog {
                    return LRESULT(0);
                }
                // Mask bare Alt/Win keyup for ANY RegisterHotKey combo containing MOD_ALT (0x0001)
                // or MOD_WIN (0x0008), preventing Excel's AutoFilter popup from closing on Alt release!
                let hk_mods = (lparam.0 & 0xFFFF) as u32;
                let already_masked = REG_ALT_MASK_SENT.swap(false, Ordering::SeqCst);
                if !already_masked {
                    let alt_down = (hk_mods & 0x0001) != 0
                        && ((GetAsyncKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0);
                    let win_down = (hk_mods & 0x0008) != 0
                        && (((GetAsyncKeyState(VK_LWIN.0 as i32)
                            | GetAsyncKeyState(VK_RWIN.0 as i32)) as u16
                            & 0x8000)
                            != 0);
                    if alt_down || win_down {
                        send_win_menu_mask_key();
                    }
                }
                let id = wparam.0 as i32;
                let global_end = BUILTIN_GLOBAL_HOTKEY_BASE + HotkeyAction::ALL_GLOBAL.len() as i32;
                if id == WIN_V_HOTKEY_ID {
                    h.execute_global_hotkey(HotkeyAction::ToggleWindow);
                } else if id >= BUILTIN_GLOBAL_HOTKEY_BASE && id < global_end {
                    let idx = (id - BUILTIN_GLOBAL_HOTKEY_BASE) as usize;
                    if let Some(&act) = HotkeyAction::ALL_GLOBAL.get(idx) {
                        h.execute_global_hotkey(act);
                    }
                } else if id >= CUSTOM_ACTION_HOTKEY_BASE {
                    let idx = (id - CUSTOM_ACTION_HOTKEY_BASE) as usize;
                    if let Some(act) = h.state.settings_mgr.settings.custom_actions.get(idx).cloned() {
                        let _ = execute_custom_action(&act);
                    }
                }
            }
            LRESULT(0)
        }
        WM_TRAY_ICON => {
            if let Some(h) = get_host(hwnd) {
                if h.in_modal_dialog || popup_menu::is_active() {
                    return LRESULT(0);
                }
                let ev = (lparam.0 & 0xFFFF) as u32;
                if ev == WM_LBUTTONUP || ev == WM_LBUTTONDBLCLK {
                    h.toggle_window(false);
                } else if ev == WM_RBUTTONUP {
                    let lang = h.state.lang().to_string();
                    let paused = h.state.clip_guard.is_paused.load(Ordering::Relaxed);
                    let dnd = h.state.settings_mgr.settings.is_manual_dnd_mode;
                    let ext_batch = h.state.external_batch_active;
                    let is_elevated = h.state.is_elevated;
                    let gfx_was_none = h.gfx.is_none();
                    h.in_modal_dialog = true;
                    h.in_tray_menu = true;
                    let cmd = if h.ensure_gfx_ready() {
                        h.gfx
                            .as_ref()
                            .map(|gfx| {
                                show_tray_context_menu(
                                    gfx,
                                    &h.state,
                                    &lang,
                                    paused,
                                    dnd,
                                    ext_batch,
                                    is_elevated,
                                )
                            })
                            .unwrap_or(0)
                    } else {
                        h.tray
                            .as_ref()
                            .map(|t| t.show_context_menu(&lang, paused, dnd, ext_batch, is_elevated))
                            .unwrap_or(0)
                    };
                    h.in_tray_menu = false;
                    h.in_modal_dialog = false;
                    h.prev_mouse_down = is_any_mouse_button_down();
                    if h.visible {
                        h.shown_at = Instant::now();
                    }
                    match cmd {
                        TRAY_CMD_SHOW => h.show_window(false),
                        TRAY_CMD_MINIMAL_MODE => {
                            h.dispatch_action(UiAction::ToggleMinimalUiMode, 0.0);
                        }
                        TRAY_CMD_EXT_BATCH => h.toggle_external_batch(),
                        TRAY_CMD_PAUSE => {
                            h.state.clip_guard.is_paused.store(!paused, Ordering::SeqCst);
                            h.update_tray_tooltip();
                        }
                        TRAY_CMD_DND => {
                            h.state.settings_mgr.settings.is_manual_dnd_mode = !dnd;
                            let _ = h.state.settings_mgr.save();
                            h.sync_double_tap_config();
                            h.sync_mouse_wake_config();
                            h.sync_tray_icon_visibility(false);
                            if h.is_effectively_visible() {
                                h.invalidate();
                            }
                        }
                        TRAY_CMD_CLEAR_SYS_CLIP => {
                            h.dispatch_action(UiAction::SysClearClipboard, 0.0);
                        }
                        TRAY_CMD_CLEAR => {
                            h.dispatch_action(UiAction::ClearHistoryConfirm, 0.0);
                        }
                        TRAY_CMD_SETTINGS => h.show_window(true),
                        TRAY_CMD_GITHUB_RELEASES => {
                            let _ = open_url_or_uri(GITHUB_RELEASES_URL);
                        }
                        TRAY_CMD_ELEVATE => {
                            h.dispatch_action(UiAction::RestartAsAdmin, 0.0);
                        }
                        TRAY_CMD_EXIT => h.request_exit(),
                        _ => {}
                    }
                    h.sync_tray_icon_visibility(false);
                    // Always reclaim D2D/DIB/MessageBox pages AFTER tray command finishes when main window stays hidden!
                    if !h.visible
                        && !matches!(cmd, TRAY_CMD_SHOW | TRAY_CMD_SETTINGS | TRAY_CMD_EXIT)
                    {
                        if gfx_was_none && !h.queue_hud.is_visible() {
                            h.gfx = None;
                        }
                        trim_working_set();
                    }
                }
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if let Some(h) = get_host(hwnd) {
                match wparam.0 {
                    TIMER_EDGE_POLL => h.poll_edge_wake(),
                    TIMER_MEM_REFRESH => {
                        // Minimal Stream Mode has no memory footer; skip 2s full-window repaints!
                        if h.visible && h.window_anim.is_none() && !h.uses_minimal_layout() {
                            let next_mem = get_formatted_memory_usage();
                            if next_mem != h.state.memory_text {
                                h.state.memory_text = next_mem;
                                h.invalidate();
                            }
                        }
                    }
                    TIMER_HW_SYNC => {
                        if h.visible {
                            h.trigger_hw_poll_async();
                        }
                    }
                    TIMER_IDLE_TRIM => {
                        let _ = KillTimer(hwnd, TIMER_IDLE_TRIM);
                        if !h.visible || IsIconic(hwnd).as_bool() {
                            // Stage-1 idle reclaim (5s hidden): drop decoded thumbnails, hidden
                            // popup/HUD DIB surfaces, cold visual/file-meta caches, and SQLite idle pages,
                            // while keeping main `LayeredSurface` & `cards` warm for rapid reopen.
                            h.thumbs.clear_and_shrink();
                            h.preview_popup.reclaim_resources();
                            h.queue_hud.reclaim_resources();
                            h.state.reclaim_light_idle_caches();
                            h.state.db.shrink_memory();
                            CoFreeUnusedLibraries();
                            trim_working_set();
                            // Arm Stage-2 deep idle reclaim (25s later = 30s total hidden)
                            let _ = SetTimer(hwnd, TIMER_DEEP_IDLE_RECLAIM, 25_000, None);
                        }
                    }
                    TIMER_DEEP_IDLE_RECLAIM => {
                        let _ = KillTimer(hwnd, TIMER_DEEP_IDLE_RECLAIM);
                        if (!h.visible || IsIconic(hwnd).as_bool())
                            && !h.in_modal_dialog
                            && h.window_anim.is_none()
                            && h.state.card_reorder.is_none()
                            && h.state.overlay == ActiveOverlay::None
                        {
                            // Stage-2 deep idle reclaim (30s hidden): release main offscreen DIB +
                            // Software/Hwnd D2D render targets and cached list rows; next open
                            // recreates the surface (~1.5ms) and reloads truncated cards (~2ms).
                            h.layered = None;
                            h.rt = None;
                            h.thumbs.clear_and_shrink();
                            h.preview_popup.reclaim_resources();
                            h.queue_hud.reclaim_resources();
                            h.state.reclaim_deep_idle_memory();
                            h.db_dirty = true;
                            h.state.db.shrink_memory();
                            CoFreeUnusedLibraries();
                            trim_working_set();
                        }
                    }
                    TIMER_CLICK_OUTSIDE => h.poll_click_outside(),
                    TIMER_HOVER_PREVIEW => h.show_pending_hover_preview(),
                    TIMER_RESIZE_BADGE => {
                        let _ = KillTimer(hwnd, TIMER_RESIZE_BADGE);
                        h.state.resize_badge = None;
                        if h.visible && h.window_anim.is_none() {
                            h.invalidate();
                        }
                    }
                    TIMER_UNDO_EXPIRE => {
                        let _ = KillTimer(hwnd, TIMER_UNDO_EXPIRE);
                        h.state.undo_delete = None;
                        if h.visible && h.window_anim.is_none() {
                            h.invalidate();
                        }
                    }
                    TIMER_DRAG_AUTOSCROLL => h.tick_drag_autoscroll(),
                    TIMER_RESIZE_FLUSH => {
                        let _ = KillTimer(hwnd, TIMER_RESIZE_FLUSH);
                        if let Some(mut rz) = h.active_resize {
                            if let Some(pending) = rz.pending_rect.take() {
                                if pending != rz.last_rect {
                                    rz.last_rect = pending;
                                    rz.last_paint = Instant::now();
                                    h.active_resize = Some(rz);
                                    h.apply_resize_rect(pending, true, Some(rz));
                                } else {
                                    h.active_resize = Some(rz);
                                }
                            }
                        }
                    }
                    TIMER_DRAG_TRACK => h.tick_drag_track(),
                    TIMER_ANIM_WATCHDOG => h.step_window_anim(),
                    TIMER_HUD_HIDE => {
                        let _ = KillTimer(hwnd, TIMER_HUD_HIDE);
                        h.refresh_persistent_queue_hud();
                    }
                    TIMER_BURN_CHECK => h.run_burn_expired_check(),
                    TIMER_TRAY_RETRY => h.tick_tray_retry(),
                    TIMER_TRAY_VISIBILITY => {
                        let fg_raw = GetForegroundWindow().0 as isize;
                        if fg_raw == h.tray_vis_last_fg && h.tray_bg_pending_since.is_none() {
                            h.tray_vis_stable_ticks = h.tray_vis_stable_ticks.wrapping_add(1);
                            if (h.tray_vis_stable_ticks & 3) != 0 {
                                return LRESULT(0);
                            }
                        } else {
                            h.tray_vis_last_fg = fg_raw;
                            h.tray_vis_stable_ticks = 0;
                        }
                        h.sync_tray_icon_visibility(false);
                    }
                    TIMER_AUTO_UPDATE_CHECK => {
                        let _ = KillTimer(hwnd, TIMER_AUTO_UPDATE_CHECK);
                        if !h.is_self_test && h.state.settings_mgr.settings.auto_check_updates {
                            h.start_update_check(false);
                        }
                    }
                    TIMER_MOUSE_WAKE_HOLD => {
                        let _ = KillTimer(hwnd, TIMER_MOUSE_WAKE_HOLD);
                        let seq = h.mouse_wake_armed_seq;
                        h.mouse_wake_armed_seq = 0;
                        if seq != 0 {
                            let fired_btn = if let Ok(mut mw) = mouse_wake_state().lock() {
                                let res = mw.on_hold_timer_fired(seq, double_tap_now_ms());
                                MOUSE_WAKE_PHASE.store(mw.phase_code(), Ordering::SeqCst);
                                res
                            } else {
                                None
                            };
                            if fired_btn.is_some() {
                                h.fire_mouse_wake_toggle(None);
                            }
                        }
                    }
                    _ => {}
                }
            }
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if let Some(h) = get_host(hwnd) {
                let active_state = (wparam.0 & 0xFFFF) as u32;
                if active_state != WA_INACTIVE {
                    HOST_ABOVE_FOREGROUND.store(true, Ordering::Relaxed);
                    if h.is_centered_mode() && h.visible {
                        if h.centered_was_minimized {
                            h.on_centered_restored_from_taskbar();
                        } else {
                            // User activated CopyBox (e.g. clicked Search) while already visible:
                            // do NOT reset `shown_at` so clicking outside immediately afterwards
                            // still dismisses cleanly without hitting a stale cooldown!
                            h.centered_open_fg = hwnd;
                            h.sync_centered_dismiss_guards();
                        }
                        h.invalidate();
                    }
                    h.sync_tray_icon_visibility(false);
                } else {
                    // Always restore global hotkeys (e.g. Alt+V) AND WS_EX_NOACTIVATE immediately
                    // whenever CopyBox loses focus so WS_EX_NOACTIVATE can NEVER leak cleared!
                    h.cancel_recording_hotkey();
                    h.ensure_noactivate_style();
                    let mut dismissed = false;
                    if h.visible && !h.in_modal_dialog && !h.state.picking_cursor_custom_pos {
                        if !h.is_centered_mode() {
                            if !h.state.is_pinned
                                && h.state.overlay == ActiveOverlay::None
                                && h.shown_at.elapsed().as_millis() >= 120
                            {
                                h.hide_window(true);
                                dismissed = true;
                            }
                        } else {
                            // In Win32 WM_ACTIVATE(WA_INACTIVE), lParam is NULL when switching to another process
                            // (including Explorer Taskbar); fall back to GetForegroundWindow() to detect Taskbar clicks!
                            let other_hwnd = HWND(lparam.0 as *mut _);
                            let fg_hwnd = if !other_hwnd.0.is_null() {
                                other_hwnd
                            } else {
                                GetForegroundWindow()
                            };
                            let iconic = IsIconic(hwnd).as_bool();
                            let has_overlay = h.state.overlay != ActiveOverlay::None;
                            // In Centered mode, clicking outside with HideOnDeactivate ON minimizes cleanly to the
                            // Windows Taskbar when Taskbar icon is enabled, or hides directly to background when disabled.
                            let ignore_taskbar_click =
                                h.centered_uses_taskbar() && is_taskbar_window(fg_hwnd);
                            if !h.state.is_pinned
                                && h.state.settings_mgr.settings.hide_on_deactivate
                                && !iconic
                                && !has_overlay
                                && !ignore_taskbar_click
                                && h.shown_at.elapsed().as_millis() >= 120
                            {
                                h.dismiss_window(true);
                                dismissed = true;
                            }
                        }
                    }
                    if !dismissed && h.visible && !IsIconic(hwnd).as_bool() {
                        if !h.should_keep_window_topmost() {
                            HOST_ABOVE_FOREGROUND.store(false, Ordering::Relaxed);
                        }
                        // Only re-arm no-activate keyboard guard when staying visible on a main
                        // list view with NO modal overlay open; while editing a snippet/card or
                        // viewing Settings, switching to another window MUST NOT capture ANY keys!
                        if h.can_arm_noactivate_kb_hook() {
                            h.install_noactivate_kb_hook();
                        } else {
                            h.uninstall_noactivate_kb_hook();
                        }
                    }
                    h.sync_tray_icon_visibility(false);
                }
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if let Some(h) = get_host(hwnd) {
                // Never trigger redundant Direct2D hover repaints while window is actively animating!
                if h.window_anim.is_some() {
                    return LRESULT(0);
                }
                let raw_x = (lparam.0 & 0xFFFF) as i16 as i32;
                let raw_y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let dip_x = raw_x as f32 / h.dpi_scale;
                let dip_y = raw_y as f32 / h.dpi_scale;
                h.hover_pt = Some((dip_x, dip_y));

                if !h.tracking_mouse {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    let _ = TrackMouseEvent(&mut tme);
                    h.tracking_mouse = true;
                }

                // Active vertical scrollbar drag (125Hz kernel-tracked, works across WS_EX_NOACTIVATE & UIPI)
                if let Some(mut ms) = h.active_middle_scroll {
                    let mk_mbtn = (wparam.0 & 0x0010) != 0;
                    if !ms.locked && !mk_mbtn {
                        h.on_middle_button_up();
                        return LRESULT(0);
                    }
                    if let Some(pt) = get_cursor_pos() {
                        let dx = (pt.x - ms.anchor_screen.x) as f32 / h.dpi_scale.max(0.5);
                        let dy = (pt.y - ms.anchor_screen.y) as f32 / h.dpi_scale.max(0.5);
                        if dx * dx + dy * dy
                            > MIDDLE_AUTOSCROLL_DEADZONE_DIP * MIDDLE_AUTOSCROLL_DEADZONE_DIP
                        {
                            ms.dragged_beyond_deadzone = true;
                            h.active_middle_scroll = Some(ms);
                        }
                    }
                    return LRESULT(0);
                }

                if h.active_scrollbar.is_some() {
                    let mk_lbtn = (wparam.0 & 0x0001) != 0;
                    if !mk_lbtn {
                        h.finish_scrollbar_drag(true);
                        return LRESULT(0);
                    }
                    let esc = (GetAsyncKeyState(VK_ESCAPE.0 as i32) as u16 & 0x8000) != 0;
                    if esc {
                        h.finish_scrollbar_drag(false);
                        return LRESULT(0);
                    }
                    if let Some(pt) = get_cursor_pos() {
                        h.update_scrollbar_drag_at(pt);
                    }
                    return LRESULT(0);
                }

                // Active native zero-focus-steal window move (header or any blank area in Centered/Cursor modes!)
                // Check native wparam MK_LBUTTON (never blocked by UIPI!) instead of GetAsyncKeyState!
                if h.active_window_move.is_some() {
                    let mk_lbtn = (wparam.0 & 0x0001) != 0;
                    if !mk_lbtn {
                        h.finish_window_move(true);
                        return LRESULT(0);
                    }
                    let esc = (GetAsyncKeyState(VK_ESCAPE.0 as i32) as u16 & 0x8000) != 0;
                    if esc {
                        h.finish_window_move(false);
                        return LRESULT(0);
                    }
                    if let Some(pt) = get_cursor_pos() {
                        h.apply_window_move_pos(pt);
                    }
                    return LRESULT(0);
                }

                // Active native borderless edge/corner drag-resize (60Hz throttled, zero memory churn!)
                if h.active_resize.is_some() {
                    let mk_lbtn = (wparam.0 & 0x0001) != 0;
                    if !mk_lbtn {
                        h.finish_active_resize(true);
                        return LRESULT(0);
                    }
                    let esc = (GetAsyncKeyState(VK_ESCAPE.0 as i32) as u16 & 0x8000) != 0;
                    if esc {
                        h.finish_active_resize(false);
                        return LRESULT(0);
                    }
                    if let Some(pt) = get_cursor_pos() {
                        h.update_active_resize_at(pt);
                    }
                    return LRESULT(0);
                }

                if let Some(sl) = h.state.dragging_slider.clone() {
                    let mk_lbtn = (wparam.0 & 0x0001) != 0;
                    if !mk_lbtn {
                        h.finish_slider_drag(true);
                    } else {
                        h.handle_slider_at(&sl, dip_x);
                    }
                    return LRESULT(0);
                }

                // Active multiline editor mouse drag selection
                if matches!(
                    h.state.overlay,
                    ActiveOverlay::EditCard | ActiveOverlay::EditSnippet
                ) && h.state.edit_body_input.dragging_selection
                {
                    let lbtn = (wparam.0 & 0x0001) != 0;
                    if !lbtn {
                        h.state.edit_body_input.dragging_selection = false;
                        let _ = ReleaseCapture();
                    } else if let Some(ref gfx) = h.gfx {
                        let role = h.edit_body_font_role();
                        let ci = h.state.edit_body_input.hit_test_dip(gfx, role, dip_x, dip_y);
                        h.state.edit_body_input.set_cursor(ci, true);
                        h.state.edit_body_input.ensure_caret_visible(gfx, role);
                        h.invalidate();
                    }
                    return LRESULT(0);
                }

                // Active single-line / scratchpad text-field mouse drag selection
                if let Some(f) = h.state.dragging_text_field {
                    let lbtn = (wparam.0 & 0x0001) != 0;
                    if !lbtn || h.state.focused != f {
                        h.state.dragging_text_field = None;
                        let _ = ReleaseCapture();
                        if h.state.card_reorder.is_none() {
                            let _ = KillTimer(hwnd, TIMER_DRAG_AUTOSCROLL);
                        }
                    } else if let Some(ci) = h.hit_test_single_text_field(f, dip_x, dip_y) {
                        let _ = SetCursor(h.cursors.ibeam);
                        if let Some(tf) = h.state.active_text_field_mut() {
                            let prev = (tf.cursor, tf.anchor);
                            tf.set_cursor(ci, true);
                            if (tf.cursor, tf.anchor) != prev {
                                h.invalidate();
                            }
                        }
                        if let Some(layout) = h.state.text_field_layout(f) {
                            if !layout.multiline
                                && (dip_x < layout.text_rect.x
                                    || dip_x > layout.text_rect.x + layout.text_rect.w)
                            {
                                let _ = SetTimer(hwnd, TIMER_DRAG_AUTOSCROLL, 30, None);
                            } else if h.state.card_reorder.is_none() {
                                let _ = KillTimer(hwnd, TIMER_DRAG_AUTOSCROLL);
                            }
                        }
                    }
                    return LRESULT(0);
                }

                // Active Alt+Drag Drop-Paste aiming mode (cursor turns into ✚ outside CopyBox, 🚫 inside)
                if h.alt_drag_paste.is_some() {
                    let esc = (GetAsyncKeyState(VK_ESCAPE.0 as i32) as u16 & 0x8000) != 0;
                    if esc {
                        let _ = ReleaseCapture();
                        h.cancel_alt_drag_paste(true);
                        return LRESULT(0);
                    }
                    let inside = get_cursor_pos()
                        .zip(get_window_rect(hwnd))
                        .map(|(pt, wr)| {
                            pt.x >= wr.left && pt.x <= wr.right && pt.y >= wr.top && pt.y <= wr.bottom
                        })
                        .unwrap_or(true);
                    let _ = SetCursor(if inside {
                        h.cursors.no
                    } else {
                        h.cursors.cross
                    });
                    return LRESULT(0);
                }

                // Active in-app card drag-to-reorder (seamless handoff to external OLE drag when leaving window!)
                if h.state.card_reorder.is_some() {
                    let lbtn = (wparam.0 & 0x0001) != 0;
                    if !lbtn {
                        h.finish_card_reorder(true);
                        return LRESULT(0);
                    }
                    let esc = (GetAsyncKeyState(VK_ESCAPE.0 as i32) as u16 & 0x8000) != 0;
                    if esc {
                        h.finish_card_reorder(false);
                        return LRESULT(0);
                    }
                    let _ = SetCursor(h.cursors.size_all);
                    h.update_card_reorder_at(dip_x, dip_y, true);
                    return LRESULT(0);
                }

                // In-app card drag-to-reorder, external OLE drag-out, or Alt+Drag Drop-Paste when dragging > 8 DIP
                if let Some((idx, sx, sy, card_rect)) = h.drag_candidate {
                    let lbtn = (wparam.0 & 0x0001) != 0;
                    let drag_thresh = card_drag_threshold_px(h.monitor_dpi_scale);
                    if !lbtn {
                        h.drag_candidate = None;
                        h.pending_multi_toggle = None;
                        h.pending_single_click_paste = None;
                        let _ = ReleaseCapture();
                    } else if (raw_x - sx).abs() > drag_thresh || (raw_y - sy).abs() > drag_thresh {
                        let alt = (GetKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0;
                        h.drag_candidate = None;
                        h.pending_multi_toggle = None;
                        h.pending_single_click_paste = None;
                        if alt {
                            h.alt_drag_paste = Some(idx);
                            h.in_modal_dialog = true;
                            let lang = h.state.lang().to_string();
                            h.state.set_toast(tr(&lang, "ToastAltDragPasteHint"));
                            let _ = SetCursor(h.cursors.no);
                            h.invalidate();
                            return LRESULT(0);
                        }
                        let is_multi_batch = h
                            .state
                            .cards
                            .get(idx)
                            .map(|item| {
                                h.state.selected_card_ids.len() >= 2
                                    && h.state.selected_card_ids.contains(&item.id)
                            })
                            .unwrap_or(false);
                        if is_multi_batch || h.state.cards.len() <= 1 {
                            let _ = ReleaseCapture();
                            h.run_ole_drag_for_idx(idx);
                            return LRESULT(0);
                        }
                        h.start_card_reorder(idx, dip_x, dip_y, card_rect);
                        h.update_card_reorder_at(dip_x, dip_y, true);
                        return LRESULT(0);
                    }
                }

                // External OLE drag-out for Snippets & Pinned Favorites (> 8 DIP drag threshold)
                if let Some((sid, is_fav, sx, sy)) = h.snippet_drag_candidate {
                    let lbtn = (wparam.0 & 0x0001) != 0;
                    let drag_thresh = card_drag_threshold_px(h.monitor_dpi_scale);
                    if !lbtn {
                        h.snippet_drag_candidate = None;
                        h.pending_snippet_click = None;
                        let _ = ReleaseCapture();
                    } else if (raw_x - sx).abs() > drag_thresh || (raw_y - sy).abs() > drag_thresh {
                        h.snippet_drag_candidate = None;
                        h.pending_snippet_click = None;
                        let _ = ReleaseCapture();
                        h.run_ole_drag_for_snippet_or_fav(sid, is_fav);
                        return LRESULT(0);
                    }
                }

                let (hand, cur_card, cur_act_ref) = match h.state.hit_test(dip_x, dip_y) {
                    Some((_, z)) => (z.hand_cursor, z.card_idx, Some(&z.action)),
                    None => (false, None, None),
                };
                let ibeam = matches!(
                    cur_act_ref,
                    Some(UiAction::FocusField(f)) if *f != FocusedField::None
                );
                let cur_sb = h.state.hit_test_scrollbar(dip_x, dip_y).map(|s| s.target);
                if hand != h.hover_hand_cursor || ibeam != h.hover_ibeam_cursor {
                    h.hover_hand_cursor = hand;
                    h.hover_ibeam_cursor = ibeam;
                    let _ = SetCursor(if ibeam {
                        h.cursors.ibeam
                    } else if hand {
                        h.cursors.hand
                    } else {
                        h.cursors.arrow
                    });
                }
                // Compare by reference first so 1000Hz mouse gliding over String-carrying zones
                // performs ZERO heap allocations and skips 95%+ of redundant Direct2D repaints!
                let unchanged = h.last_hover_sig.as_ref().is_some_and(|(pc, pa, ps)| {
                    *pc == cur_card && pa.as_ref() == cur_act_ref && *ps == cur_sb
                });
                if !unchanged {
                    let cloned_act = cur_act_ref.cloned();
                    h.last_hover_sig = Some((cur_card, cloned_act, cur_sb));
                    h.invalidate();
                }
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            if let Some(h) = get_host(hwnd) {
                h.tracking_mouse = false;
                h.hover_pt = None;
                h.hover_hand_cursor = false;
                h.hover_ibeam_cursor = false;
                h.last_hover_sig = None;
                h.pending_single_click_paste = None;
                h.pending_dblclk_paste = None;
                h.snippet_drag_candidate = None;
                h.pending_snippet_click = None;
                h.cancel_hover_preview();
                h.invalidate();
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            if let Some(h) = get_host(hwnd) {
                h.prev_mouse_down = true;
                if popup_menu::is_active() || h.in_modal_dialog {
                    return LRESULT(0);
                }
                if h.active_middle_scroll.is_some() {
                    h.stop_middle_autoscroll();
                    return LRESULT(0);
                }
                // Consume the single pass-through click when user clicked main window to dismiss a popup menu!
                if popup_menu::take_suppressed_outside_click() {
                    return LRESULT(0);
                }
                h.pending_dblclk_paste = None;
                h.pending_snippet_dblclk = None;
                h.last_hover_sig = None;
                let anim_snapped = h.snap_open_anim_if_active();
                h.cancel_hover_preview();
                if h.visible
                    && !h.should_keep_window_topmost()
                    && !HOST_ABOVE_FOREGROUND.load(Ordering::Relaxed)
                {
                    HOST_ABOVE_FOREGROUND.store(true, Ordering::Relaxed);
                    let _ = SetWindowPos(
                        hwnd,
                        HWND_TOP,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                    h.sync_tray_icon_visibility(false);
                }
                let lparam_x = (lparam.0 & 0xFFFF) as i16 as i32;
                let lparam_y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let (raw_x, raw_y) = resolve_client_click_after_anim_snap(
                    anim_snapped,
                    lparam_x,
                    lparam_y,
                    get_cursor_pos(),
                    get_window_rect(hwnd),
                );
                let dip_x = raw_x as f32 / h.dpi_scale;
                let dip_y = raw_y as f32 / h.dpi_scale;
                let ctrl = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                let shift = (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;

                if let Some((_, zone)) = h.state.hit_test(dip_x, dip_y) {
                    let act = zone.action.clone();
                    let zrect = zone.rect;
                    let card_idx = zone.card_idx;
                    if !matches!(act, UiAction::StartRecordHotkey(_)) {
                        h.cancel_recording_hotkey();
                    }
                    match act {
                        UiAction::Scrollbar(target) => {
                            h.start_scrollbar_drag(target, dip_y);
                            return LRESULT(0);
                        }
                        UiAction::SliderBrightness
                        | UiAction::SliderVolume
                        | UiAction::SliderOpacity
                        | UiAction::SliderSidebarEdgeDelay
                        | UiAction::SliderSidebarHeight
                        | UiAction::SliderFontSize => {
                            let uipi_blocking = is_foreground_uipi_blocking_input(hwnd);
                            h.activate_for_uipi_drag_if_needed();
                            let prim_down = is_primary_mouse_down();
                            h.state.slider_track_rect = zrect;
                            // Freeze physical pixel track ONLY when the track spans a fixed outer frame
                            // (not inside CenteredSettings drawer, whose right-docked 386 DIP width shifts!).
                            let freeze_px_track = act == UiAction::SliderFontSize
                                && h.state.overlay != ActiveOverlay::CenteredSettings;
                            h.slider_drag_px_track = if freeze_px_track {
                                Some((zrect.x * h.dpi_scale, zrect.w * h.dpi_scale))
                            } else {
                                None
                            };
                            if !prim_down && !uipi_blocking {
                                // Quick tap on slider track: jump immediately & commit without entering sticky drag!
                                h.handle_slider_at(&act, dip_x);
                                h.slider_drag_px_track = None;
                                if matches!(
                                    act,
                                    UiAction::SliderOpacity
                                        | UiAction::SliderSidebarEdgeDelay
                                        | UiAction::SliderSidebarHeight
                                        | UiAction::SliderFontSize
                                ) {
                                    let _ = h.state.settings_mgr.save();
                                    if act == UiAction::SliderFontSize {
                                        h.sync_pin_window_theme();
                                    }
                                }
                                return LRESULT(0);
                            }
                            let uipi_no_async_key = !prim_down;
                            h.state.dragging_slider = Some(act.clone());
                            h.slider_drag_uipi = uipi_no_async_key;
                            h.slider_drag_start_font_pct = if act == UiAction::SliderFontSize {
                                Some(h.state.settings_mgr.settings.font_size_percent)
                            } else {
                                None
                            };
                            let _ = SetCapture(hwnd);
                            let _ = SetTimer(hwnd, TIMER_DRAG_TRACK, 8, None);
                            h.handle_slider_at(&act, dip_x);
                            return LRESULT(0);
                        }
                        UiAction::SelectCard(ci) if shift => {
                            h.exit_search_focus_keep_layout();
                            h.state.range_multi_select_cards(ci);
                            h.invalidate();
                        }
                        UiAction::SelectCard(ci) if ctrl || h.state.multi_select_mode => {
                            h.exit_search_focus_keep_layout();
                            let already_sel = h
                                .state
                                .cards
                                .get(ci)
                                .map(|c| h.state.selected_card_ids.contains(&c.id))
                                .unwrap_or(false);
                            if !ctrl && h.state.multi_select_mode && already_sel {
                                // Arm multi-select batch drag; if user releases without dragging, toggle off on WM_LBUTTONUP
                                let card_rect = h
                                    .state
                                    .card_rects
                                    .iter()
                                    .find(|(i, _)| *i == ci)
                                    .map(|(_, r)| *r)
                                    .unwrap_or(zrect);
                                h.drag_candidate = Some((ci, raw_x, raw_y, card_rect));
                                h.pending_multi_toggle = Some(ci);
                                let _ = SetCapture(hwnd);
                            } else {
                                h.state.toggle_multi_select_card(ci);
                                h.invalidate();
                            }
                        }
                        UiAction::DragWindowHeader => {
                            h.clear_noactivate_search_mode();
                            h.state.focused = FocusedField::None;
                            if h.uses_minimal_layout()
                                && h.state.minimal_search_open
                                && h.state.search_input.text.is_empty()
                            {
                                h.state.minimal_search_open = false;
                            }
                            if h.drag_restore_fg.is_none() {
                                h.ensure_noactivate_style();
                            }
                            h.start_window_move(true, (raw_x, raw_y));
                            h.invalidate();
                            return LRESULT(0);
                        }
                        UiAction::FocusField(FocusedField::None) => {
                            h.clear_noactivate_search_mode();
                            h.state.focused = FocusedField::None;
                            if h.uses_minimal_layout()
                                && h.state.minimal_search_open
                                && h.state.search_input.text.is_empty()
                            {
                                h.state.minimal_search_open = false;
                            }
                            if !h.is_sidebar_mode() && h.state.overlay == ActiveOverlay::None {
                                if h.drag_restore_fg.is_none() {
                                    h.ensure_noactivate_style();
                                }
                                h.start_window_move(false, (raw_x, raw_y));
                            } else {
                                h.restore_after_uipi_drag();
                            }
                            h.invalidate();
                            return LRESULT(0);
                        }
                        UiAction::FocusField(FocusedField::EditCardBody) => {
                            h.clear_noactivate_search_mode();
                            h.state.focused = FocusedField::EditCardBody;
                            h.activate_for_input();
                            let role = h.edit_body_font_role();
                            if let Some(ref gfx) = h.gfx {
                                let ci = h.state.edit_body_input.hit_test_dip(gfx, role, dip_x, dip_y);
                                h.state.edit_body_input.set_cursor(ci, shift);
                                h.state.edit_body_input.dragging_selection = true;
                                h.state.edit_body_input.ensure_caret_visible(gfx, role);
                            }
                            let _ = SetCapture(hwnd);
                            h.invalidate();
                            return LRESULT(0);
                        }
                        UiAction::FocusField(f) => {
                            let same_field = h.state.focused == f;
                            h.focus_field_smart(f);
                            let ci_opt = h.hit_test_single_text_field(f, dip_x, dip_y);
                            if let Some(tf) = h.state.active_text_field_mut() {
                                if let Some(ci) = ci_opt {
                                    tf.set_cursor(ci, shift && same_field);
                                } else {
                                    tf.clear_selection();
                                }
                            }
                            h.state.dragging_text_field = Some(f);
                            let _ = SetCapture(hwnd);
                            let _ = SetCursor(h.cursors.ibeam);
                            h.invalidate();
                            return LRESULT(0);
                        }
                        UiAction::SnippetActivate(sid) => {
                            if h.state.focused != FocusedField::None {
                                h.clear_noactivate_search_mode();
                                h.state.focused = FocusedField::None;
                                h.ensure_noactivate_style();
                            }
                            if let Some(pos) = h.state.snippets.iter().position(|s| s.id == sid) {
                                h.state.snippet_selected_idx = pos;
                                h.invalidate();
                            }
                            h.snippet_drag_candidate = Some((sid, false, raw_x, raw_y));
                            h.pending_snippet_click = Some((sid, false));
                            let _ = SetCapture(hwnd);
                            return LRESULT(0);
                        }
                        UiAction::PinnedFavActivate(pid) | UiAction::LinkedClipActivate(pid) => {
                            if h.state.focused != FocusedField::None {
                                h.clear_noactivate_search_mode();
                                h.state.focused = FocusedField::None;
                                h.ensure_noactivate_style();
                            }
                            let show_snips =
                                !h.state.snippet_filter.eq_ignore_ascii_case("pinned");
                            let base = if show_snips {
                                h.state.snippets.len()
                            } else {
                                0
                            };
                            if let Some(pos) =
                                h.state.pinned_favorites.iter().position(|c| c.id == pid)
                            {
                                h.state.snippet_selected_idx = base + pos;
                                h.invalidate();
                            }
                            h.snippet_drag_candidate = Some((pid, true, raw_x, raw_y));
                            h.pending_snippet_click = Some((pid, true));
                            let _ = SetCapture(hwnd);
                            return LRESULT(0);
                        }
                        _ => {
                            if let Some(ci) = card_idx {
                                let card_rect = h
                                    .state
                                    .card_rects
                                    .iter()
                                    .find(|(i, _)| *i == ci)
                                    .map(|(_, r)| *r)
                                    .unwrap_or(zrect);
                                h.drag_candidate = Some((ci, raw_x, raw_y, card_rect));
                                if matches!(act, UiAction::SelectCard(_))
                                    && h.state.settings_mgr.settings.single_click_paste
                                {
                                    h.pending_single_click_paste = Some(ci);
                                } else {
                                    h.pending_single_click_paste = None;
                                }
                                let _ = SetCapture(hwnd);
                            } else {
                                h.pending_single_click_paste = None;
                            }
                            h.dispatch_action(act, dip_x);
                        }
                    }
                } else {
                    h.cancel_recording_hotkey();
                    h.clear_noactivate_search_mode();
                    h.state.focused = FocusedField::None;
                    if h.uses_minimal_layout()
                        && h.state.minimal_search_open
                        && h.state.search_input.text.is_empty()
                    {
                        h.state.minimal_search_open = false;
                    }
                    if !h.is_sidebar_mode() {
                        if h.drag_restore_fg.is_none() {
                            h.ensure_noactivate_style();
                        }
                        h.start_window_move(false, (raw_x, raw_y));
                    } else {
                        h.restore_after_uipi_drag();
                    }
                    h.invalidate();
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if let Some(h) = get_host(hwnd) {
                if h.active_scrollbar.is_some() {
                    h.finish_scrollbar_drag(true);
                    return LRESULT(0);
                }
                if h.active_window_move.is_some() {
                    h.finish_window_move(true);
                    return LRESULT(0);
                }
                if h.active_resize.is_some() {
                    h.finish_active_resize(true);
                    return LRESULT(0);
                }
                if h.state.card_reorder.is_some() {
                    h.finish_card_reorder(true);
                    return LRESULT(0);
                }
                if let Some(idx) = h.alt_drag_paste.take() {
                    let _ = ReleaseCapture();
                    h.in_modal_dialog = false;
                    h.execute_alt_drag_paste(idx);
                    return LRESULT(0);
                }
                let had_edit_sel = h.state.edit_body_input.dragging_selection;
                h.state.edit_body_input.dragging_selection = false;
                let had_text_sel = h.state.dragging_text_field.take().is_some();
                if had_text_sel && h.state.card_reorder.is_none() {
                    let _ = KillTimer(hwnd, TIMER_DRAG_AUTOSCROLL);
                }
                let had_drag_cap = h.drag_candidate.take().is_some()
                    || h.snippet_drag_candidate.take().is_some();
                let single_click_ci = h.pending_single_click_paste.take();
                let snippet_click = h.pending_snippet_click.take();
                let dblclk_ci = h.pending_dblclk_paste.take();
                let snippet_dblclk = h.pending_snippet_dblclk.take();
                if let Some(ci) = h.pending_multi_toggle.take() {
                    h.state.toggle_multi_select_card(ci);
                    h.invalidate();
                }
                if h.state.dragging_slider.is_some() {
                    h.finish_slider_drag(true);
                } else if had_drag_cap
                    || had_edit_sel
                    || had_text_sel
                    || dblclk_ci.is_some()
                    || snippet_dblclk.is_some()
                {
                    let _ = ReleaseCapture();
                }
                if h.drag_restore_fg.is_some() {
                    h.restore_after_uipi_drag();
                }
                if let Some(ci) = dblclk_ci {
                    if let Some(item) = h.state.cards.get(ci).cloned() {
                        h.paste_item(&item, false);
                    }
                } else if let Some((sid, is_fav)) = snippet_dblclk {
                    if is_fav {
                        if let Some(it) = h.find_pinned_fav_by_id(sid) {
                            h.paste_item(&it, false);
                        }
                    } else {
                        h.paste_snippet_by_id(sid);
                    }
                } else if let Some((sid, is_fav)) = snippet_click {
                    let raw_x = (lparam.0 & 0xFFFF) as i16 as i32;
                    let raw_y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    let dip_x = raw_x as f32 / h.dpi_scale;
                    let dip_y = raw_y as f32 / h.dpi_scale;
                    let still_on_target = h
                        .state
                        .hit_test(dip_x, dip_y)
                        .map(|(_, z)| {
                            if is_fav {
                                matches!(
                                    z.action,
                                    UiAction::PinnedFavActivate(id) | UiAction::LinkedClipActivate(id)
                                        if id == sid
                                )
                            } else {
                                matches!(z.action, UiAction::SnippetActivate(id) if id == sid)
                            }
                        })
                        .unwrap_or(false);
                    if still_on_target {
                        let act = if is_fav {
                            UiAction::PinnedFavActivate(sid)
                        } else {
                            UiAction::SnippetActivate(sid)
                        };
                        h.dispatch_action(act, dip_x);
                    }
                } else if let Some(ci) = single_click_ci {
                    let raw_x = (lparam.0 & 0xFFFF) as i16 as i32;
                    let raw_y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    let dip_x = raw_x as f32 / h.dpi_scale;
                    let dip_y = raw_y as f32 / h.dpi_scale;
                    let on_same_card = h
                        .state
                        .hit_test(dip_x, dip_y)
                        .map(|(_, z)| matches!(z.action, UiAction::SelectCard(idx) if idx == ci))
                        .unwrap_or(false);
                    if on_same_card {
                        if let Some(item) = h.state.cards.get(ci).cloned() {
                            h.paste_item(&item, false);
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_RBUTTONDOWN => {
            if let Some(h) = get_host(hwnd) {
                if h.active_middle_scroll.is_some() {
                    h.suppress_next_rbutton_up = true;
                    h.stop_middle_autoscroll();
                    return LRESULT(0);
                }
                h.prev_mouse_down = true;
                h.pending_single_click_paste = None;
                h.pending_dblclk_paste = None;
                h.snippet_drag_candidate = None;
                h.pending_snippet_click = None;
                if h.active_scrollbar.is_some() {
                    h.suppress_next_rbutton_up = true;
                    h.finish_scrollbar_drag(false);
                    return LRESULT(0);
                }
                if h.active_window_move.is_some() {
                    h.suppress_next_rbutton_up = true;
                    h.finish_window_move(false);
                    return LRESULT(0);
                }
                if h.active_resize.is_some() {
                    h.suppress_next_rbutton_up = true;
                    h.finish_active_resize(false);
                    return LRESULT(0);
                }
                if h.state.dragging_slider.is_some() {
                    h.suppress_next_rbutton_up = true;
                    h.finish_slider_drag(false);
                    return LRESULT(0);
                }
                if h.state.card_reorder.is_some() {
                    h.suppress_next_rbutton_up = true;
                    h.finish_card_reorder(false);
                    return LRESULT(0);
                }
                if h.alt_drag_paste.is_some() {
                    h.suppress_next_rbutton_up = true;
                    let _ = ReleaseCapture();
                    h.cancel_alt_drag_paste(true);
                    return LRESULT(0);
                }
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            if let Some(h) = get_host(hwnd) {
                // On WS_EX_NOACTIVATE background windows (e.g. Cursor Follow mode), Windows drops
                // SetCapture as soon as the cursor leaves the window rect; keep move/resize alive via
                // 125Hz TIMER_DRAG_TRACK as long as the left mouse button is still physically held!
                let lbtn = is_primary_mouse_down();
                if let Some(sb) = h.active_scrollbar {
                    if !sb.uipi_no_async_key && !lbtn {
                        h.finish_scrollbar_drag(true);
                    }
                }
                if let Some(mv) = h.active_window_move {
                    if !mv.uipi_no_async_key && !lbtn {
                        h.finish_window_move(true);
                    }
                }
                if let Some(rz) = h.active_resize {
                    if !rz.uipi_no_async_key && !lbtn {
                        h.finish_active_resize(true);
                    }
                }
                if h.state.card_reorder.is_some() {
                    h.finish_card_reorder(false);
                }
                h.drag_candidate = None;
                h.snippet_drag_candidate = None;
                h.pending_snippet_click = None;
                h.pending_snippet_dblclk = None;
                h.pending_multi_toggle = None;
                h.pending_dblclk_paste = None;
                if h.state.dragging_slider.is_some() && !h.slider_drag_uipi && !lbtn {
                    h.finish_slider_drag(true);
                }
                h.state.edit_body_input.dragging_selection = false;
                if h.state.dragging_text_field.take().is_some() && h.state.card_reorder.is_none() {
                    let _ = KillTimer(hwnd, TIMER_DRAG_AUTOSCROLL);
                }
                if h.alt_drag_paste.is_some() {
                    h.cancel_alt_drag_paste(false);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => {
            if let Some(h) = get_host(hwnd) {
                h.prev_mouse_down = true;
                let anim_snapped = h.snap_open_anim_if_active();
                h.cancel_hover_preview();
                let lparam_x = (lparam.0 & 0xFFFF) as i16 as i32;
                let lparam_y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let (raw_x, raw_y) = resolve_client_click_after_anim_snap(
                    anim_snapped,
                    lparam_x,
                    lparam_y,
                    get_cursor_pos(),
                    get_window_rect(hwnd),
                );
                let dip_x = raw_x as f32 / h.dpi_scale;
                let dip_y = raw_y as f32 / h.dpi_scale;
                if matches!(
                    h.state.overlay,
                    ActiveOverlay::EditCard | ActiveOverlay::EditSnippet
                ) && h.state.edit_body_input.last_viewport.contains(dip_x, dip_y)
                {
                    h.state.focused = FocusedField::EditCardBody;
                    let role = h.edit_body_font_role();
                    if let Some(ref gfx) = h.gfx {
                        let ci = h.state.edit_body_input.hit_test_dip(gfx, role, dip_x, dip_y);
                        h.state.edit_body_input.select_word_at(ci);
                        h.invalidate();
                    }
                    return LRESULT(0);
                }
                if let Some((_, zone)) = h.state.hit_test(dip_x, dip_y) {
                    let act = zone.action.clone();
                    let card_idx = zone.card_idx;
                    if let UiAction::FocusField(f) = act {
                        if f != FocusedField::None && f != FocusedField::EditCardBody {
                            // Double-clicking a no-activate search box intentionally switches back to
                            // normal foreground activation so the user can type full Chinese IME text!
                            h.clear_noactivate_search_mode();
                            h.state.focused = f;
                            h.state.dragging_text_field = None;
                            h.activate_for_input();
                            if let Some(tf) = h.state.active_text_field_mut() {
                                tf.select_all();
                            }
                            h.invalidate();
                            return LRESULT(0);
                        }
                    }
                    if let Some(idx) = card_idx {
                        if h.state.multi_select_mode {
                            h.state.toggle_multi_select_card(idx);
                            h.invalidate();
                        } else if h.state.settings_mgr.settings.single_click_paste {
                            // Single-click paste already fires cleanly on WM_LBUTTONUP;
                            // ignore duplicate double-click so rapid taps never paste twice.
                        } else if h
                            .state
                            .settings_mgr
                            .settings
                            .double_click_action
                            .eq_ignore_ascii_case("PasteAndHide")
                        {
                            // Defer hiding & pasting until the 2nd click's WM_LBUTTONUP so CopyBox
                            // cleanly consumes the mouse release instead of leaking WM_LBUTTONUP onto
                            // Excel's grid/popup underneath and colliding with VK_LBUTTON during Ctrl+V!
                            h.drag_candidate = None;
                            h.pending_single_click_paste = None;
                            h.pending_dblclk_paste = Some(idx);
                            let _ = SetCapture(hwnd);
                        } else if let Some(item) = h.state.cards.get(idx).cloned() {
                            h.copy_item(&item, false);
                        }
                    } else if let UiAction::SnippetActivate(sid) = act {
                        if !h.state.settings_mgr.settings.single_click_paste {
                            // Defer hiding & pasting to 2nd click WM_LBUTTONUP (same Excel-safe guard as cards!)
                            h.snippet_drag_candidate = None;
                            h.pending_snippet_click = None;
                            h.pending_snippet_dblclk = Some((sid, false));
                            let _ = SetCapture(hwnd);
                        }
                    } else if let UiAction::PinnedFavActivate(pid) | UiAction::LinkedClipActivate(pid) = act {
                        if !h.state.settings_mgr.settings.single_click_paste {
                            h.snippet_drag_candidate = None;
                            h.pending_snippet_click = None;
                            h.pending_snippet_dblclk = Some((pid, true));
                            let _ = SetCapture(hwnd);
                        }
                    } else if matches!(act, UiAction::DragWindowHeader) {
                        h.state.focused = FocusedField::None;
                        if h.drag_restore_fg.is_none() {
                            h.ensure_noactivate_style();
                        }
                        h.start_window_move(true, (raw_x, raw_y));
                        h.invalidate();
                    } else if matches!(act, UiAction::FocusField(FocusedField::None))
                        && !h.is_sidebar_mode()
                        && h.state.overlay == ActiveOverlay::None
                    {
                        h.state.focused = FocusedField::None;
                        if h.drag_restore_fg.is_none() {
                            h.ensure_noactivate_style();
                        }
                        h.start_window_move(false, (raw_x, raw_y));
                        h.invalidate();
                    }
                } else if !h.is_sidebar_mode() && h.state.overlay == ActiveOverlay::None {
                    h.state.focused = FocusedField::None;
                    if h.drag_restore_fg.is_none() {
                        h.ensure_noactivate_style();
                    }
                    h.start_window_move(false, (raw_x, raw_y));
                    h.invalidate();
                }
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            if let Some(h) = get_host(hwnd) {
                if std::mem::take(&mut h.suppress_next_rbutton_up) {
                    return LRESULT(0);
                }
                let dip_x = (lparam.0 & 0xFFFF) as i16 as f32 / h.dpi_scale;
                let dip_y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / h.dpi_scale;
                if let Some((_, zone)) = h.state.hit_test(dip_x, dip_y) {
                    let act = zone.action.clone();
                    let card_idx = zone.card_idx;
                    if let UiAction::SelectCategory(cat) = act {
                        if let Some(tag) = cat.strip_prefix("tag:") {
                            if h.ensure_gfx_ready() {
                                let lang = h.state.lang().to_string();
                                h.cancel_hover_preview();
                                h.in_modal_dialog = true;
                                let del = h
                                    .gfx
                                    .as_ref()
                                    .map(|gfx| show_tag_delete_menu(gfx, &h.state, &lang, tag))
                                    .unwrap_or(false);
                                h.finish_modal_popup_guard();
                                if del {
                                    h.dispatch_action(
                                        UiAction::DeleteCustomTag(tag.to_string()),
                                        dip_x,
                                    );
                                }
                            }
                        }
                    } else if let UiAction::SnippetActivate(sid) = act {
                        h.dispatch_action(UiAction::SnippetContextMenu(sid), dip_x);
                    } else if let UiAction::PinnedFavActivate(pid) = act {
                        h.dispatch_action(UiAction::PinnedFavContextMenu(pid), dip_x);
                    } else if let UiAction::LinkedClipActivate(cid) = act {
                        h.dispatch_action(UiAction::CardContextMenu(cid), dip_x);
                    } else if let Some(idx) = card_idx {
                        if let Some(id) = h.state.cards.get(idx).map(|c| c.id) {
                            h.dispatch_action(UiAction::CardContextMenu(id), dip_x);
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_MBUTTONDOWN => {
            if let Some(h) = get_host(hwnd) {
                if popup_menu::is_active() || h.in_modal_dialog {
                    return LRESULT(0);
                }
                if h.active_middle_scroll.is_some() {
                    h.stop_middle_autoscroll();
                    return LRESULT(0);
                }
                let anim_snapped = h.snap_open_anim_if_active();
                let lparam_x = (lparam.0 & 0xFFFF) as i16 as i32;
                let lparam_y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let (raw_x, raw_y) = resolve_client_click_after_anim_snap(
                    anim_snapped,
                    lparam_x,
                    lparam_y,
                    get_cursor_pos(),
                    get_window_rect(hwnd),
                );
                let dip_x = raw_x as f32 / h.dpi_scale.max(0.5);
                let dip_y = raw_y as f32 / h.dpi_scale.max(0.5);
                h.start_middle_autoscroll(dip_x, dip_y);
            }
            LRESULT(0)
        }
        WM_MBUTTONUP => {
            if let Some(h) = get_host(hwnd) {
                h.on_middle_button_up();
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            if let Some(h) = get_host(hwnd) {
                if h.active_middle_scroll.is_some() {
                    h.stop_middle_autoscroll();
                }
                if h.state.picking_cursor_custom_pos {
                    return LRESULT(0);
                }
                let delta = ((wparam.0 >> 16) as i16) as f32 / 120.0;
                let ctrl = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                if ctrl {
                    h.last_hover_sig = None;
                    h.cancel_hover_preview();
                    let cur = h.state.settings_mgr.settings.font_size_percent.clamp(85, 140);
                    let next = (cur + if delta > 0.0 { 5 } else { -5 }).clamp(85, 140);
                    if next != cur {
                        h.dispatch_action(UiAction::SetFontSizePercent(next), 0.0);
                    }
                    return LRESULT(0);
                }
                let in_hotkeys = (h.uses_compact_layout()
                    && h.state.sidebar_view == SidebarView::Hotkeys)
                    || h.state.overlay == ActiveOverlay::CenteredHotkeys;
                let in_settings = (h.uses_compact_layout()
                    && h.state.sidebar_view == SidebarView::Settings)
                    || h.state.overlay == ActiveOverlay::CenteredSettings;
                let in_snippets = h.state.sidebar_view == SidebarView::Snippets
                    && h.state.overlay == ActiveOverlay::None;
                let viewport_h = if h.state.overlay == ActiveOverlay::UpdateAvailable
                    && h.state.update_modal_body_h > 40.0
                {
                    h.state.update_modal_body_h
                } else if in_snippets && h.state.snippet_list_viewport.h > 80.0 {
                    h.state.snippet_list_viewport.h
                } else if h.state.list_viewport.h > 80.0 {
                    h.state.list_viewport.h
                } else {
                    420.0
                };
                let step = compute_wheel_scroll_step_dip(delta, h.wheel_scroll_lines, viewport_h);
                if step == 0.0 {
                    return LRESULT(0);
                }
                let h_step = step.clamp(-220.0, 220.0);
                if let Some((cx, cy)) = h.state.card_reorder.as_ref().map(|d| d.cursor_dip) {
                    let prev = h.state.list_scroll_y;
                    let next = (prev + step).clamp(0.0, h.state.list_max_scroll);
                    if (next - prev).abs() > 0.01 {
                        h.last_hover_sig = None;
                        h.cancel_hover_preview();
                        h.state.list_scroll_y = next;
                        h.paint();
                        let _ = ValidateRect(hwnd, None);
                        h.update_card_reorder_at(cx, cy, false);
                    }
                    return LRESULT(0);
                }
                let scroll_delta = |cur: &mut f32, delta_v: f32, max_v: f32| -> bool {
                    let prev = *cur;
                    let next = (prev + delta_v).clamp(0.0, max_v);
                    if (next - prev).abs() > 0.01 {
                        *cur = next;
                        true
                    } else {
                        false
                    }
                };
                let moved = if h.state.overlay == ActiveOverlay::UpdateAvailable {
                    scroll_delta(
                        &mut h.state.update_modal_scroll_y,
                        step,
                        h.state.update_modal_max_scroll,
                    )
                } else if matches!(
                    h.state.overlay,
                    ActiveOverlay::ManageToolbarButtons | ActiveOverlay::ManageCategories
                ) {
                    scroll_delta(
                        &mut h.state.manage_modal_scroll_y,
                        step,
                        h.state.manage_modal_max_scroll,
                    )
                } else if matches!(
                    h.state.overlay,
                    ActiveOverlay::EditCard | ActiveOverlay::EditSnippet
                ) {
                    scroll_delta(
                        &mut h.state.edit_body_input.scroll_y,
                        step,
                        h.state.edit_body_input.max_scroll_y,
                    )
                } else if in_hotkeys {
                    scroll_delta(&mut h.state.hotkeys_scroll_y, step, h.state.hotkeys_max_scroll)
                } else if in_settings {
                    scroll_delta(&mut h.state.settings_scroll_y, step, h.state.settings_max_scroll)
                } else if h.state.overlay != ActiveOverlay::None {
                    false
                } else if in_snippets {
                    if let Some((px, py)) = h.hover_pt {
                        if h.state.snippet_pills_rect.contains(px, py)
                            && h.state.snippet_pills_max_scroll > 0.0
                        {
                            scroll_delta(
                                &mut h.state.snippet_pills_scroll_x,
                                h_step,
                                h.state.snippet_pills_max_scroll,
                            )
                        } else {
                            scroll_delta(
                                &mut h.state.snippet_scroll_y,
                                step,
                                h.state.snippet_max_scroll,
                            )
                        }
                    } else {
                        scroll_delta(
                            &mut h.state.snippet_scroll_y,
                            step,
                            h.state.snippet_max_scroll,
                        )
                    }
                } else if let Some((px, py)) = h.hover_pt {
                    if h.state.pills_rect.contains(px, py) && h.state.pills_max_scroll > 0.0 {
                        scroll_delta(&mut h.state.pills_scroll_x, h_step, h.state.pills_max_scroll)
                    } else if h.state.tags_rect.contains(px, py) && h.state.tags_max_scroll > 0.0 {
                        scroll_delta(&mut h.state.tags_scroll_x, h_step, h.state.tags_max_scroll)
                    } else {
                        scroll_delta(&mut h.state.list_scroll_y, step, h.state.list_max_scroll)
                    }
                } else {
                    scroll_delta(&mut h.state.list_scroll_y, step, h.state.list_max_scroll)
                };
                if moved {
                    h.last_hover_sig = None;
                    h.cancel_hover_preview();
                    h.invalidate();
                }
            }
            LRESULT(0)
        }
        WM_IME_STARTCOMPOSITION => {
            if let Some(h) = get_host(hwnd) {
                let (cx, cy) = h.state.caret_anchor_dip;
                position_ime_window(hwnd, cx, cy, h.dpi_scale);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_KEYDOWN => {
            if let Some(h) = get_host(hwnd) {
                h.snap_open_anim_if_active();
                let raw_vk = wparam.0 as u16;
                let sc = ((lparam.0 >> 16) & 0xFF) as u8;
                let ext = ((lparam.0 >> 24) & 1) != 0;
                let resolved_vk = resolve_vk_layout_aware(raw_vk as u32, sc, ext) as u16;
                let ctrl = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                let shift = (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
                let alt = (GetKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0;
                let win = ((GetKeyState(VK_LWIN.0 as i32) | GetKeyState(VK_RWIN.0 as i32)) as u16
                    & 0x8000)
                    != 0;

                if h.handle_record_key_event(resolved_vk, ctrl, alt, shift, win) {
                    return LRESULT(0);
                }

                // Direct in-window fallback for Ctrl/Win/Fn-based ToggleWindow hotkeys (e.g. `Ctrl+\``, `F8`)
                // when CopyBox owns focus so pressing the toggle hotkey always dismisses cleanly!
                let is_fn_vk = (0x70..=0x87).contains(&(resolved_vk as u32));
                if h.state.overlay != ActiveOverlay::ConfirmDelete
                    && (ctrl || alt || win || is_fn_vk)
                {
                    if let Some(g) = parse_gesture(&effective_binding(
                        &h.state.settings_mgr.settings,
                        HotkeyAction::ToggleWindow,
                    )) {
                        if g.vk == resolved_vk as u32
                            && g.ctrl == ctrl
                            && g.alt == alt
                            && g.shift == shift
                            && g.win == win
                        {
                            h.execute_global_hotkey(HotkeyAction::ToggleWindow);
                            return LRESULT(0);
                        }
                    }
                }

                // Critical Chinese IME guard: if Windows delivered VK_PROCESSKEY (0xE5), IME
                // already consumed this keystroke (e.g. Backspace/Enter/Esc/Arrows during Pinyin
                // composition). NEVER pass a resolved VK downstream to editor/search/card logic!
                if raw_vk == 0xE5 {
                    return LRESULT(0);
                }
                let vk = raw_vk;

                if h.state.picking_cursor_custom_pos {
                    if vk == VK_RETURN.0 && !ctrl && !alt && !win {
                        h.confirm_pick_cursor_custom_pos();
                    } else if vk == VK_ESCAPE.0 {
                        h.cancel_pick_cursor_custom_pos();
                    }
                    return LRESULT(0);
                }

                if vk == VK_ESCAPE.0 {
                    if h.active_middle_scroll.is_some() {
                        h.stop_middle_autoscroll();
                        return LRESULT(0);
                    }
                    if h.suppress_esc_until
                        .take()
                        .is_some_and(|t| Instant::now() < t)
                    {
                        return LRESULT(0);
                    }
                    if h.active_scrollbar.is_some() {
                        h.finish_scrollbar_drag(false);
                        return LRESULT(0);
                    }
                    if h.active_window_move.is_some() {
                        h.finish_window_move(false);
                        return LRESULT(0);
                    }
                    if h.active_resize.is_some() {
                        h.finish_active_resize(false);
                        return LRESULT(0);
                    }
                    if h.state.dragging_slider.is_some() {
                        h.finish_slider_drag(false);
                        return LRESULT(0);
                    }
                    if h.state.card_reorder.is_some() {
                        h.finish_card_reorder(false);
                        return LRESULT(0);
                    }
                    if h.alt_drag_paste.is_some() {
                        let _ = ReleaseCapture();
                        h.cancel_alt_drag_paste(true);
                        return LRESULT(0);
                    }
                    h.cancel_hover_preview();
                    let in_settings = (h.uses_compact_layout()
                        && h.state.sidebar_view == SidebarView::Settings)
                        || h.state.overlay == ActiveOverlay::CenteredSettings;
                    if in_settings && !h.state.settings_search_input.text.is_empty() {
                        h.dispatch_action(UiAction::ClearSettingsSearch, 0.0);
                        return LRESULT(0);
                    }
                    if h.state.overlay == ActiveOverlay::CenteredHotkeys {
                        h.dispatch_action(UiAction::CloseHotkeysView, 0.0);
                    } else if h.state.overlay != ActiveOverlay::None {
                        h.dispatch_action(UiAction::OverlayCancel, 0.0);
                    } else if h.uses_compact_layout()
                        && h.state.sidebar_view == SidebarView::Hotkeys
                    {
                        h.dispatch_action(UiAction::CloseHotkeysView, 0.0);
                    } else if h.uses_compact_layout()
                        && h.state.sidebar_view == SidebarView::Settings
                    {
                        h.dispatch_action(UiAction::CloseSettings, 0.0);
                    } else if h.state.multi_select_mode || !h.state.selected_card_ids.is_empty() {
                        h.state.clear_multi_select();
                        h.invalidate();
                    } else if h.state.sidebar_view == SidebarView::Snippets
                        && !h.state.snippet_search_input.text.is_empty()
                    {
                        h.dispatch_action(UiAction::ClearSnippetSearch, 0.0);
                    } else if h.state.sidebar_view == SidebarView::Clipboard
                        && !h.state.search_input.text.is_empty()
                    {
                        h.dispatch_action(UiAction::ClearSearch, 0.0);
                    } else if h.uses_minimal_layout() && h.state.minimal_search_open {
                        h.state.minimal_search_open = false;
                        h.state.focused = FocusedField::None;
                        h.clear_noactivate_search_mode();
                        h.invalidate();
                    } else {
                        h.dismiss_window(true);
                    }
                    return LRESULT(0);
                }

                // ConfirmDelete guard modal: block Enter/Space/Del/all non-Esc keys to prevent accidental deletion!
                if h.state.overlay == ActiveOverlay::ConfirmDelete {
                    return LRESULT(0);
                }

                // CardQrCode modal keyboard handling (Ctrl+C copies QR payload, Enter closes, NEVER leaks behind!)
                if h.state.overlay == ActiveOverlay::CardQrCode {
                    if ctrl && !alt && !win && vk == b'C' as u16 {
                        h.dispatch_action(UiAction::QrCopyContent, 0.0);
                    } else if vk == VK_RETURN.0 {
                        h.dispatch_action(UiAction::OverlayCancel, 0.0);
                    }
                    return LRESULT(0);
                }

                // EditCard & EditSnippet overlay keyboard shortcuts (Ctrl+S save, Ctrl+Enter save & paste, full multiline editing)
                if matches!(
                    h.state.overlay,
                    ActiveOverlay::EditCard | ActiveOverlay::EditSnippet
                ) {
                    let is_snip_modal = h.state.overlay == ActiveOverlay::EditSnippet;
                    if ctrl && !alt && !win && vk == b'S' as u16 {
                        h.dispatch_action(
                            if is_snip_modal {
                                UiAction::SnippetSave
                            } else {
                                UiAction::EditCardSave
                            },
                            0.0,
                        );
                        return LRESULT(0);
                    }
                    if ctrl && !alt && !win && vk == VK_RETURN.0 {
                        h.dispatch_action(
                            if is_snip_modal {
                                UiAction::SnippetSaveAndPaste
                            } else {
                                UiAction::EditCardSaveAndPaste
                            },
                            0.0,
                        );
                        return LRESULT(0);
                    }
                    if h.state.focused == FocusedField::EditCardBody {
                        let role = h.edit_body_font_role();
                        let mut handled = true;
                        if ctrl && !alt && !win {
                            if vk == b'A' as u16 {
                                h.state.edit_body_input.select_all();
                            } else if vk == b'C' as u16 {
                                let sel = h.state.edit_body_input.selected_text();
                                if !sel.is_empty() {
                                    h.state.clip_guard.suppress_internal(1200);
                                    let _ = set_clipboard_text(&sel);
                                }
                            } else if vk == b'X' as u16 {
                                if let Some(cut) = h.state.edit_body_input.cut_selected() {
                                    h.state.clip_guard.suppress_internal(1200);
                                    let _ = set_clipboard_text(&cut);
                                }
                            } else if vk == VK_V.0 {
                                if let Some(clip) = get_clipboard_text() {
                                    let _ = h.state.edit_body_input.insert_str(&clip);
                                }
                            } else if vk == b'Z' as u16 {
                                if shift {
                                    let _ = h.state.edit_body_input.redo();
                                } else {
                                    let _ = h.state.edit_body_input.undo();
                                }
                            } else if vk == b'Y' as u16 {
                                let _ = h.state.edit_body_input.redo();
                            } else if vk == VK_HOME.0 {
                                h.state.edit_body_input.move_line_home(shift, true);
                            } else if vk == VK_END.0 {
                                h.state.edit_body_input.move_line_end(shift, true);
                            } else {
                                handled = false;
                            }
                        } else if vk == VK_RETURN.0 {
                            let _ = h.state.edit_body_input.newline();
                        } else if vk == VK_TAB.0 {
                            if shift {
                                h.state.focused = if is_snip_modal {
                                    FocusedField::SnippetAlias
                                } else {
                                    FocusedField::EditCardSummary
                                };
                            } else {
                                let _ = h.state.edit_body_input.insert_char('\t');
                            }
                        } else if vk == VK_BACK.0 {
                            let _ = h.state.edit_body_input.backspace();
                        } else if vk == VK_DELETE.0 {
                            let _ = h.state.edit_body_input.delete();
                        } else if vk == VK_LEFT.0 {
                            h.state.edit_body_input.move_left(shift);
                        } else if vk == VK_RIGHT.0 {
                            h.state.edit_body_input.move_right(shift);
                        } else if vk == VK_HOME.0 {
                            h.state.edit_body_input.move_line_home(shift, false);
                        } else if vk == VK_END.0 {
                            h.state.edit_body_input.move_line_end(shift, false);
                        } else if vk == VK_UP.0 {
                            if let Some(ref gfx) = h.gfx {
                                h.state.edit_body_input.move_vertical_visual(gfx, role, -1, shift);
                            } else {
                                h.state.edit_body_input.move_vertical_logical(-1, shift);
                            }
                        } else if vk == VK_DOWN.0 {
                            if let Some(ref gfx) = h.gfx {
                                h.state.edit_body_input.move_vertical_visual(gfx, role, 1, shift);
                            } else {
                                h.state.edit_body_input.move_vertical_logical(1, shift);
                            }
                        } else if vk == VK_PRIOR.0 {
                            if let Some(ref gfx) = h.gfx {
                                h.state.edit_body_input.move_vertical_visual(gfx, role, -8, shift);
                            } else {
                                h.state.edit_body_input.move_vertical_logical(-8, shift);
                            }
                        } else if vk == VK_NEXT.0 {
                            if let Some(ref gfx) = h.gfx {
                                h.state.edit_body_input.move_vertical_visual(gfx, role, 8, shift);
                            } else {
                                h.state.edit_body_input.move_vertical_logical(8, shift);
                            }
                        } else {
                            handled = false;
                        }
                        if handled {
                            if let Some(ref gfx) = h.gfx {
                                h.state.edit_body_input.ensure_caret_visible(gfx, role);
                            }
                            h.invalidate();
                            return LRESULT(0);
                        }
                    }
                }

                let modal_blocks_global_nav = !matches!(
                    h.state.overlay,
                    ActiveOverlay::None
                        | ActiveOverlay::CenteredSettings
                        | ActiveOverlay::CenteredHotkeys
                );
                // Modifier-based global-to-window in-app hotkeys (strictly blocked inside editor/form modals!)
                let matched_in_app = if modal_blocks_global_nav {
                    None
                } else {
                    match_in_app_hotkey(
                        &h.state.settings_mgr.settings,
                        ctrl,
                        alt,
                        shift,
                        win,
                        vk as u32,
                    )
                };
                if h.state.focused != FocusedField::None {
                    if let Some(act) = matched_in_app {
                        let has_mod = ctrl || alt || win;
                        let allow_while_typing = matches!(
                            act,
                            HotkeyAction::InAppSearch
                                | HotkeyAction::InAppToggleScratchpad
                                | HotkeyAction::InAppTogglePinWindow
                                | HotkeyAction::InAppQuickTheme
                                | HotkeyAction::InAppSwitchTab
                                | HotkeyAction::InAppOpenSettings
                        ) && has_mod;
                        if allow_while_typing {
                            h.execute_in_app_hotkey(act);
                            return LRESULT(0);
                        }
                        if matches!(h.state.focused, FocusedField::Search | FocusedField::SnippetSearch)
                            && matches!(act, HotkeyAction::InAppPaste | HotkeyAction::InAppPastePlain)
                        {
                            h.execute_in_app_hotkey(act);
                            return LRESULT(0);
                        }
                    }

                    if ctrl && !alt && !shift && vk == b'A' as u16 {
                        if let Some(f) = h.state.active_text_field_mut() {
                            f.select_all();
                            h.invalidate();
                        }
                        return LRESULT(0);
                    }
                    if ctrl && !alt && !shift && vk == b'C' as u16 {
                        if h.state.focused != FocusedField::BackupPassword {
                            let to_copy = h.state.active_text_field_mut().and_then(|f| {
                                let s = f.selected_text().unwrap_or(f.text.as_str());
                                if s.is_empty() {
                                    None
                                } else {
                                    Some(s.to_string())
                                }
                            });
                            if let Some(text) = to_copy {
                                h.state.clip_guard.suppress_internal(800);
                                if set_clipboard_text(&text) {
                                    play_copy_cue(&h.state.settings_mgr.settings);
                                    let lang = h.state.lang().to_string();
                                    h.state.set_toast(tr(&lang, "ToastCopied"));
                                    h.invalidate();
                                }
                            }
                        }
                        return LRESULT(0);
                    }
                    if ctrl && !alt && !shift && vk == b'X' as u16 {
                        if h.state.focused != FocusedField::BackupPassword {
                            let cut_text = h.state.active_text_field_mut().and_then(|f| {
                                let sel = f.selected_text()?.to_string();
                                f.delete_selection();
                                Some(sel)
                            });
                            if let Some(text) = cut_text {
                                h.state.clip_guard.suppress_internal(800);
                                let _ = set_clipboard_text(&text);
                                play_copy_cue(&h.state.settings_mgr.settings);
                                h.on_text_changed();
                            }
                        }
                        return LRESULT(0);
                    }
                    if ctrl && vk == VK_V.0 {
                        if let Some(clip) = get_clipboard_text() {
                            let is_multi = matches!(
                                h.state.focused,
                                FocusedField::Scratchpad | FocusedField::AddTagTemplate
                            );
                            let ins = if is_multi {
                                clip
                            } else {
                                clip.replace(['\r', '\n'], " ")
                            };
                            if let Some(f) = h.state.active_text_field_mut() {
                                f.insert_str(&ins);
                            }
                            h.on_text_changed();
                        }
                        return LRESULT(0);
                    }
                    if vk == VK_TAB.0 {
                        h.state.focused = if shift {
                            match h.state.focused {
                                FocusedField::AddTagName => FocusedField::AddTagTemplate,
                                FocusedField::AddTagIcon => FocusedField::AddTagName,
                                FocusedField::AddTagTemplate => FocusedField::AddTagIcon,
                                FocusedField::AddActionName => FocusedField::AddActionHotkey,
                                FocusedField::AddActionCmd => FocusedField::AddActionName,
                                FocusedField::AddActionHotkey => FocusedField::AddActionCmd,
                                FocusedField::EditCardSummary => FocusedField::EditCardBody,
                                FocusedField::SnippetTitle => FocusedField::EditCardBody,
                                FocusedField::SnippetFolder => FocusedField::SnippetTitle,
                                FocusedField::SnippetAlias => FocusedField::SnippetFolder,
                                FocusedField::RuleName => FocusedField::RuleTag,
                                FocusedField::RuleProcess => FocusedField::RuleName,
                                FocusedField::RuleKeyword => FocusedField::RuleProcess,
                                FocusedField::RuleTag => FocusedField::RuleKeyword,
                                FocusedField::CategoryName if !h.state.edit_cat_is_builtin => {
                                    FocusedField::CategoryTag
                                }
                                FocusedField::CategoryKeywords => FocusedField::CategoryName,
                                FocusedField::CategoryApps => FocusedField::CategoryKeywords,
                                FocusedField::CategoryTag => FocusedField::CategoryApps,
                                other => other,
                            }
                        } else {
                            match h.state.focused {
                                FocusedField::AddTagName => FocusedField::AddTagIcon,
                                FocusedField::AddTagIcon => FocusedField::AddTagTemplate,
                                FocusedField::AddTagTemplate => FocusedField::AddTagName,
                                FocusedField::AddActionName => FocusedField::AddActionCmd,
                                FocusedField::AddActionCmd => FocusedField::AddActionHotkey,
                                FocusedField::AddActionHotkey => FocusedField::AddActionName,
                                FocusedField::EditCardSummary => FocusedField::EditCardBody,
                                FocusedField::SnippetTitle => FocusedField::SnippetFolder,
                                FocusedField::SnippetFolder => FocusedField::SnippetAlias,
                                FocusedField::SnippetAlias => FocusedField::EditCardBody,
                                FocusedField::RuleName => FocusedField::RuleProcess,
                                FocusedField::RuleProcess => FocusedField::RuleKeyword,
                                FocusedField::RuleKeyword => FocusedField::RuleTag,
                                FocusedField::RuleTag => FocusedField::RuleName,
                                FocusedField::CategoryName if !h.state.edit_cat_is_builtin => {
                                    FocusedField::CategoryKeywords
                                }
                                FocusedField::CategoryKeywords => FocusedField::CategoryApps,
                                FocusedField::CategoryApps => FocusedField::CategoryTag,
                                FocusedField::CategoryTag => FocusedField::CategoryName,
                                other => other,
                            }
                        };
                        h.invalidate();
                        return LRESULT(0);
                    }
                    if vk == VK_RETURN.0 {
                        match h.state.focused {
                            FocusedField::Search => {
                                if let Some(it) = h.state.cards.get(h.state.selected_index).cloned() {
                                    h.paste_item(&it, shift);
                                } else if let Some(sn) = h.state.linked_snippet_hits.first().cloned() {
                                    h.paste_snippet_by_id_ex(sn.id, shift);
                                }
                                return LRESULT(0);
                            }
                            FocusedField::SnippetSearch => {
                                h.paste_snippets_nav_idx(h.state.snippet_selected_idx, shift);
                                return LRESULT(0);
                            }
                            FocusedField::EditCardSummary | FocusedField::SnippetAlias => {
                                h.state.focused = FocusedField::EditCardBody;
                                h.invalidate();
                                return LRESULT(0);
                            }
                            FocusedField::SnippetTitle => {
                                h.state.focused = FocusedField::SnippetFolder;
                                h.invalidate();
                                return LRESULT(0);
                            }
                            FocusedField::SnippetFolder => {
                                h.state.focused = FocusedField::SnippetAlias;
                                h.invalidate();
                                return LRESULT(0);
                            }
                            FocusedField::Scratchpad | FocusedField::AddTagTemplate => {
                                if let Some(f) = h.state.active_text_field_mut() {
                                    f.insert_char('\n');
                                }
                                h.on_text_changed();
                                return LRESULT(0);
                            }
                            FocusedField::AddTagName | FocusedField::AddTagIcon => {
                                h.dispatch_action(UiAction::AddTagSave, 0.0);
                                return LRESULT(0);
                            }
                            FocusedField::AddActionName
                            | FocusedField::AddActionCmd
                            | FocusedField::AddActionHotkey => {
                                h.dispatch_action(UiAction::AddActionSave, 0.0);
                                return LRESULT(0);
                            }
                            FocusedField::RenameCardInput => {
                                h.dispatch_action(UiAction::RenameCardSave, 0.0);
                                return LRESULT(0);
                            }
                            FocusedField::BackupPassword => {
                                h.dispatch_action(UiAction::BackupPasswordSubmitEncrypted, 0.0);
                                return LRESULT(0);
                            }
                            FocusedField::RuleName
                            | FocusedField::RuleProcess
                            | FocusedField::RuleKeyword
                            | FocusedField::RuleTag => {
                                h.dispatch_action(UiAction::RuleSave, 0.0);
                                return LRESULT(0);
                            }
                            FocusedField::CategoryName
                            | FocusedField::CategoryKeywords
                            | FocusedField::CategoryApps
                            | FocusedField::CategoryTag => {
                                h.dispatch_action(UiAction::CategoryModalSave, 0.0);
                                return LRESULT(0);
                            }
                            FocusedField::LanToken => {
                                h.dispatch_action(UiAction::LanSaveFixedToken, 0.0);
                                return LRESULT(0);
                            }
                            FocusedField::ExpanderPrefix => {
                                let lang = h.state.lang().to_string();
                                let norm = copybox_core::expander::normalize_expander_prefix(
                                    &h.state.expander_prefix_input.text,
                                )
                                .unwrap_or_else(|| ";;".to_string());
                                h.state.settings_mgr.settings.text_expander_prefix = norm.clone();
                                h.state.expander_prefix_input.set_text(&norm);
                                let _ = h.state.settings_mgr.save();
                                h.sync_text_expander_cache();
                                h.state.set_toast(tr_fmt1(
                                    &lang,
                                    "ToastExpanderPrefixUpdatedFmt",
                                    &norm,
                                ));
                                h.exit_search_and_focus();
                                return LRESULT(0);
                            }
                            _ => return LRESULT(0),
                        }
                    }
                    if h.state.focused == FocusedField::SnippetSearch
                        && (vk == VK_UP.0 || vk == VK_DOWN.0)
                    {
                        h.move_snippets_nav_selection(vk);
                        return LRESULT(0);
                    }
                    if h.state.focused == FocusedField::Search
                        && (vk == VK_UP.0 || vk == VK_DOWN.0)
                    {
                        let n = h.state.cards.len();
                        if n > 0 {
                            let cols = h.effective_card_grid_cols();
                            if vk == VK_DOWN.0 {
                                h.state.selected_index = (h.state.selected_index + cols).min(n - 1);
                            } else {
                                h.state.selected_index = h.state.selected_index.saturating_sub(cols);
                            }
                            h.scroll_selected_card_into_view(cols);
                            h.invalidate();
                        }
                        return LRESULT(0);
                    }
                    if let Some(f) = h.state.active_text_field_mut() {
                        let mut edited = false;
                        if vk == VK_BACK.0 {
                            edited = f.backspace();
                        } else if vk == VK_DELETE.0 {
                            edited = f.delete();
                        } else if vk == VK_LEFT.0 {
                            f.move_left_ext(shift);
                        } else if vk == VK_RIGHT.0 {
                            f.move_right_ext(shift);
                        } else if vk == VK_HOME.0 {
                            f.move_home_ext(shift);
                        } else if vk == VK_END.0 {
                            f.move_end_ext(shift);
                        }
                        if edited {
                            h.on_text_changed();
                        } else {
                            h.invalidate();
                        }
                    }
                    return LRESULT(0);
                }

                // Unfocused inside any modal overlay: never leak shortcuts or list navigation behind it!
                if modal_blocks_global_nav {
                    return LRESULT(0);
                }

                // Unfocused: execute any user-configured in-app shortcut first!
                if let Some(act) = matched_in_app {
                    if h.execute_in_app_hotkey(act) {
                        return LRESULT(0);
                    }
                }

                // Ctrl+Z quick undo for 5-second deleted cards (when no text input is focused)
                if ctrl
                    && !alt
                    && !shift
                    && !win
                    && vk == b'Z' as u16
                    && h.state.overlay == ActiveOverlay::None
                    && h.state.undo_delete.is_some()
                {
                    h.undo_last_delete();
                    return LRESULT(0);
                }

                // Quick font-size zoom via Ctrl + '=' / '-' / '0' (when not overridden by custom hotkey)
                if ctrl && !alt && !win {
                    let cur = h.state.settings_mgr.settings.font_size_percent.clamp(85, 140);
                    if vk == 0xBB || vk == 0x6B {
                        let next = (cur + 5).clamp(85, 140);
                        h.dispatch_action(UiAction::SetFontSizePercent(next), 0.0);
                        return LRESULT(0);
                    } else if vk == 0xBD || vk == 0x6D {
                        let next = (cur - 5).clamp(85, 140);
                        h.dispatch_action(UiAction::SetFontSizePercent(next), 0.0);
                        return LRESULT(0);
                    } else if vk == b'0' as u16 || vk == 0x60 {
                        h.dispatch_action(UiAction::SetFontSizePercent(100), 0.0);
                        return LRESULT(0);
                    }
                }

                // Ctrl+N quick create new snippet when on the Snippets tab
                if ctrl
                    && !alt
                    && !shift
                    && !win
                    && vk == b'N' as u16
                    && h.state.overlay == ActiveOverlay::None
                    && h.state.sidebar_view == SidebarView::Snippets
                {
                    h.dispatch_action(UiAction::OpenNewSnippetOverlay, 0.0);
                    return LRESULT(0);
                }

                // F2 quick edit (text/code) or rename/custom note (image/file) on selected card / snippet
                if vk == VK_F2.0 && !ctrl && !alt && !shift && !win && h.state.overlay == ActiveOverlay::None {
                    if h.state.sidebar_view == SidebarView::Snippets {
                        if let Some(snip) = h
                            .state
                            .snippets
                            .get(h.state.snippet_selected_idx)
                            .cloned()
                        {
                            h.open_snippet_editor(Some(&snip));
                            return LRESULT(0);
                        }
                    } else if let Some(it) = h.state.cards.get(h.state.selected_index).cloned() {
                        if !it.is_image() && !it.is_file() {
                            h.open_card_editor(&it);
                        } else {
                            h.open_card_rename_dialog(&it);
                        }
                        return LRESULT(0);
                    }
                }

                // Snippets view full unified keyboard flow (↑/↓/←/→ + 1..9 quick paste across Snippets & Pinned!)
                if h.state.sidebar_view == SidebarView::Snippets
                    && h.state.overlay == ActiveOverlay::None
                {
                    if !h.move_snippets_nav_selection(vk)
                        && (b'1' as u16..=b'9' as u16).contains(&vk)
                        && !ctrl
                        && !alt
                        && !win
                    {
                        let idx = (vk - b'1' as u16) as usize;
                        h.paste_snippets_nav_idx(idx, shift);
                    }
                    return LRESULT(0);
                }

                if h.state.overlay != ActiveOverlay::None
                    || h.state.sidebar_view != SidebarView::Clipboard
                {
                    return LRESULT(0);
                }

                // Card arrow navigation & 1..9 quick paste
                let n = h.state.cards.len();
                if n > 0 {
                    let cols = h.effective_card_grid_cols();
                    let page_items =
                        ((h.state.list_viewport.h / 56.0).round().max(3.0) as usize) * cols;
                    if vk == VK_DOWN.0 {
                        h.state.selected_index = (h.state.selected_index + cols).min(n - 1);
                        h.scroll_selected_card_into_view(cols);
                        h.invalidate();
                    } else if vk == VK_UP.0 {
                        h.state.selected_index = h.state.selected_index.saturating_sub(cols);
                        h.scroll_selected_card_into_view(cols);
                        h.invalidate();
                    } else if vk == VK_NEXT.0 && !ctrl && !alt && !win {
                        h.state.selected_index = (h.state.selected_index + page_items).min(n - 1);
                        h.scroll_selected_card_into_view(cols);
                        h.invalidate();
                    } else if vk == VK_PRIOR.0 && !ctrl && !alt && !win {
                        h.state.selected_index = h.state.selected_index.saturating_sub(page_items);
                        h.scroll_selected_card_into_view(cols);
                        h.invalidate();
                    } else if vk == VK_HOME.0 && !ctrl && !alt && !win {
                        h.state.selected_index = 0;
                        h.scroll_selected_card_into_view(cols);
                        h.invalidate();
                    } else if vk == VK_END.0 && !ctrl && !alt && !win {
                        h.state.selected_index = n - 1;
                        h.scroll_selected_card_into_view(cols);
                        h.invalidate();
                    } else if vk == VK_RIGHT.0 && cols > 1 {
                        h.state.selected_index = (h.state.selected_index + 1).min(n - 1);
                        h.scroll_selected_card_into_view(cols);
                        h.invalidate();
                    } else if vk == VK_LEFT.0 && cols > 1 {
                        h.state.selected_index = h.state.selected_index.saturating_sub(1);
                        h.scroll_selected_card_into_view(cols);
                        h.invalidate();
                    } else if (b'1' as u16..=b'9' as u16).contains(&vk) && !ctrl && !alt && !win {
                        let idx = (vk - b'1' as u16) as usize;
                        if let Some(it) = h.state.cards.get(idx).cloned() {
                            h.paste_item(&it, shift);
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_SYSCOMMAND => {
            // Suppress Windows' hidden menu-bar activation loop when pressing Alt while CopyBox has focus;
            // otherwise DefWindowProcW enters a modal menu state that swallows Alt+V / next keystrokes!
            if (wparam.0 & 0xFFF0) as u32 == SC_KEYMENU {
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_SYSKEYDOWN => {
            if let Some(h) = get_host(hwnd) {
                let raw_vk = wparam.0 as u16;
                let sc = ((lparam.0 >> 16) & 0xFF) as u8;
                let ext = ((lparam.0 >> 24) & 1) != 0;
                let resolved_vk = resolve_vk_layout_aware(raw_vk as u32, sc, ext) as u16;
                let ctrl = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                let shift = (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
                let alt = ((GetKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0)
                    || ((lparam.0 & (1 << 29)) != 0);
                let win = ((GetKeyState(VK_LWIN.0 as i32) | GetKeyState(VK_RWIN.0 as i32)) as u16
                    & 0x8000)
                    != 0;

                if h.handle_record_key_event(resolved_vk, ctrl, alt, shift, win) {
                    return LRESULT(0);
                }

                if h.state.picking_cursor_custom_pos {
                    if resolved_vk == VK_RETURN.0 && !ctrl && !alt && !win {
                        h.confirm_pick_cursor_custom_pos();
                    } else if resolved_vk == VK_ESCAPE.0 {
                        h.cancel_pick_cursor_custom_pos();
                    }
                    return LRESULT(0);
                }

                // ConfirmDelete modal blocks Alt+... shortcuts until explicitly confirmed or Esc'd
                if h.state.overlay == ActiveOverlay::ConfirmDelete {
                    return LRESULT(0);
                }

                // Direct in-window fallback for the configured ToggleWindow hotkey (e.g. Alt+V) when CopyBox has focus:
                // guarantees Alt+V ALWAYS closes CopyBox cleanly even if RegisterHotKey was occupied or deferred.
                if let Some(g) = parse_gesture(&effective_binding(
                    &h.state.settings_mgr.settings,
                    HotkeyAction::ToggleWindow,
                )) {
                    if g.vk == resolved_vk as u32
                        && g.ctrl == ctrl
                        && g.alt == alt
                        && g.shift == shift
                        && g.win == win
                    {
                        h.execute_global_hotkey(HotkeyAction::ToggleWindow);
                        return LRESULT(0);
                    }
                }

                if raw_vk == 0xE5 {
                    return LRESULT(0);
                }
                let vk = raw_vk;

                let modal_blocks_global_nav = !matches!(
                    h.state.overlay,
                    ActiveOverlay::None
                        | ActiveOverlay::CenteredSettings
                        | ActiveOverlay::CenteredHotkeys
                );
                if !modal_blocks_global_nav {
                    if let Some(act) = match_in_app_hotkey(
                        &h.state.settings_mgr.settings,
                        ctrl,
                        alt,
                        shift,
                        win,
                        vk as u32,
                    ) {
                        if h.execute_in_app_hotkey(act) {
                            return LRESULT(0);
                        }
                    }
                }

                // Alt+1..9 quick paste works even when Search / SnippetSearch input has focus!
                if h.state.overlay == ActiveOverlay::None
                    && (b'1' as u16..=b'9' as u16).contains(&vk)
                {
                    let idx = (vk - b'1' as u16) as usize;
                    if h.state.sidebar_view == SidebarView::Snippets {
                        h.paste_snippets_nav_idx(idx, shift);
                        return LRESULT(0);
                    } else if h.state.sidebar_view == SidebarView::Clipboard {
                        if let Some(it) = h.state.cards.get(idx).cloned() {
                            h.paste_item(&it, shift);
                            return LRESULT(0);
                        }
                    }
                }

                // Swallow bare Alt press inside our borderless window so Windows never beeps or enters menu mode
                if vk == VK_MENU.0 || vk == VK_LMENU.0 || vk == VK_RMENU.0 {
                    return LRESULT(0);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CHAR => {
            if let Some(h) = get_host(hwnd) {
                if h.state.recording_hotkey.is_some() {
                    return LRESULT(0);
                }
                if h.state.focused == FocusedField::EditCardBody {
                    if let Some(ch) = char::from_u32(wparam.0 as u32) {
                        if !ch.is_control() && h.state.edit_body_input.insert_char(ch) {
                            let role = h.edit_body_font_role();
                            if let Some(ref gfx) = h.gfx {
                                h.state.edit_body_input.ensure_caret_visible(gfx, role);
                            }
                            h.invalidate();
                        }
                    }
                    return LRESULT(0);
                }
                if h.state.focused != FocusedField::None {
                    if let Some(ch) = char::from_u32(wparam.0 as u32) {
                        if !ch.is_control() {
                            if let Some(f) = h.state.active_text_field_mut() {
                                if f.insert_char(ch) {
                                    h.on_text_changed();
                                }
                            }
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_APP_OCR_DONE => {
            if let Some(h) = get_host(hwnd) {
                if h.visible && !h.in_modal_dialog {
                    h.state.reload_all();
                    h.invalidate();
                } else {
                    h.db_dirty = true;
                }
            }
            LRESULT(0)
        }
        WM_APP_BACKFILL_PROGRESS => {
            if let Some(h) = get_host(hwnd) {
                h.state.ocr_backfill_progress = Some((wparam.0, lparam.0 as usize));
                h.invalidate();
            }
            LRESULT(0)
        }
        WM_APP_BACKFILL_DONE => {
            if let Some(h) = get_host(hwnd) {
                let updated = wparam.0;
                h.state.ocr_backfill_progress = None;
                if h.in_modal_dialog {
                    h.db_dirty = true;
                } else {
                    h.state.reload_all();
                }
                let lang = h.state.lang().to_string();
                let msg = if updated > 0 {
                    tr_fmt1(&lang, "BackfillOcrDone", updated)
                } else {
                    tr(&lang, "BackfillOcrNone").to_string()
                };
                h.state.set_toast(msg);
                h.invalidate();
            }
            LRESULT(0)
        }
        WM_APP_LAN_EVENT => {
            if let Some(h) = get_host(hwnd) {
                let events: Vec<LanEvent> = {
                    let mut q = h.lan_queue.lock().unwrap();
                    std::mem::take(&mut *q)
                };
                for ev in events {
                    match ev {
                        LanEvent::TextReceived { text, .. } => {
                            h.state.clip_guard.suppress_internal(1200);
                            let _ = set_clipboard_text(&text);
                            if h.in_modal_dialog {
                                h.db_dirty = true;
                            } else {
                                h.state.reload_all();
                            }
                            let msg = tr(h.state.lang(), "ToastCopied").to_string();
                            h.state.set_toast(msg);
                        }
                        LanEvent::ImageReceived { .. } => {
                            if h.in_modal_dialog {
                                h.db_dirty = true;
                            } else {
                                h.state.reload_all();
                            }
                            let msg = tr(h.state.lang(), "ToastCopied").to_string();
                            h.state.set_toast(msg);
                        }
                        LanEvent::Status(s) => {
                            h.state.lan_status = s;
                        }
                    }
                }
                h.invalidate();
            }
            LRESULT(0)
        }
        WM_APP_HARDWARE_SYNC => {
            if let Some(h) = get_host(hwnd) {
                let (br, vol, muted, media) = {
                    let g = h.hw_snap.lock().unwrap();
                    (g.brightness, g.volume, g.vol_muted, g.media.clone())
                };
                let mut changed = false;
                if h.state.dragging_slider.is_none()
                    && h.last_slider_change.elapsed().as_millis() >= 750
                {
                    if h.state.brightness != br {
                        h.state.brightness = br;
                        changed = true;
                    }
                    if h.state.volume != vol {
                        h.state.volume = vol;
                        changed = true;
                    }
                    if h.state.vol_muted != muted {
                        h.state.vol_muted = muted;
                        changed = true;
                    }
                }
                if h.state.media != media {
                    h.state.media = media;
                    changed = true;
                }
                if changed {
                    h.invalidate();
                }
            }
            LRESULT(0)
        }
        WM_APP_OUTSIDE_CLICK => {
            if let Some(h) = get_host(hwnd) {
                let pt = POINT {
                    x: wparam.0 as u32 as i32,
                    y: lparam.0 as i32,
                };
                let clicked = WindowFromPoint(pt);
                let root = if clicked.0.is_null() {
                    clicked
                } else {
                    GetAncestor(clicked, GA_ROOT)
                };
                let on_taskbar = is_taskbar_window(clicked) || is_taskbar_window(root);
                if let Some(ms) = h.active_middle_scroll {
                    if !ms.locked {
                        return LRESULT(0);
                    }
                    h.stop_middle_autoscroll();
                }
                if h.visible
                    && !IsIconic(hwnd).as_bool()
                    && !h.in_modal_dialog
                    && !h.state.picking_cursor_custom_pos
                    && h.state.dragging_slider.is_none()
                    && h.active_scrollbar.is_none()
                    && h.state.dragging_text_field.is_none()
                    && !h.state.edit_body_input.dragging_selection
                    && h.shown_at.elapsed().as_millis() >= 120
                {
                    let should_hide = if !h.is_centered_mode() {
                        !h.state.is_pinned && h.state.overlay == ActiveOverlay::None
                    } else {
                        !h.state.is_pinned
                            && h.state.settings_mgr.settings.hide_on_deactivate
                            && h.state.overlay == ActiveOverlay::None
                            && !(h.centered_uses_taskbar() && on_taskbar)
                    };
                    if should_hide {
                        h.dismiss_window(true);
                    } else if h.state.noactivate_search_mode {
                        h.exit_search_and_focus();
                        h.invalidate();
                    }
                }
            }
            LRESULT(0)
        }
        WM_APP_NOACT_KEY => {
            if let Some(h) = get_host(hwnd) {
                h.handle_noactivate_key(wparam.0 as u16, lparam.0);
            }
            LRESULT(0)
        }
        WM_APP_WIN_V_TOGGLE => {
            if WIN_V_SUPPRESS_START.swap(false, Ordering::SeqCst) {
                send_win_menu_mask_key();
            }
            if let Some(h) = get_host(hwnd) {
                if popup_menu::is_active() {
                    popup_menu::dismiss_active_popup_menu();
                    return LRESULT(0);
                }
                if h.state.recording_hotkey.is_none() && !h.in_modal_dialog {
                    h.execute_global_hotkey(HotkeyAction::ToggleWindow);
                }
            }
            LRESULT(0)
        }
        WM_APP_MAIN_HK_TOGGLE => {
            if let Some(h) = get_host(hwnd) {
                if popup_menu::is_active() {
                    popup_menu::dismiss_active_popup_menu();
                    return LRESULT(0);
                }
                if h.state.recording_hotkey.is_none() && !h.in_modal_dialog {
                    h.execute_global_hotkey(HotkeyAction::ToggleWindow);
                }
            }
            LRESULT(0)
        }
        WM_APP_QUEUE_BATCH_DONE => {
            if let Some(h) = get_host(hwnd) {
                let payload = h.batch_done_result.lock().unwrap().take();
                let lang = h.state.lang().to_string();
                match payload {
                    Some((pasted, BatchAbortReason::FocusChanged, remaining)) => {
                        let rem_n = remaining.len();
                        if !remaining.is_empty() && !h.state.paste_queue.loop_mode() {
                            h.state.paste_queue.prepend_remaining(remaining);
                        }
                        h.sync_queue_runtime_state();
                        let title = tr_fmt1(&lang, "QueueBatchAbortedFocusTitle", pasted);
                        let sub = tr_fmt1(&lang, "QueueBatchAbortedFocusSub", rem_n);
                        h.show_queue_hud(HudTone::Warn, "已暂停", &title, &sub, 2400);
                        if h.visible {
                            h.state.set_toast(title);
                            h.invalidate();
                        }
                    }
                    Some((pasted, BatchAbortReason::EscPressed, remaining)) => {
                        let rem_n = remaining.len();
                        if !remaining.is_empty() && !h.state.paste_queue.loop_mode() {
                            h.state.paste_queue.prepend_remaining(remaining);
                        }
                        h.sync_queue_runtime_state();
                        let title = tr_fmt1(&lang, "QueueBatchAbortedEscTitle", pasted);
                        let sub = tr_fmt1(&lang, "QueueBatchAbortedEscSub", rem_n);
                        h.show_queue_hud(HudTone::Neutral, "已中止", &title, &sub, 2000);
                        if h.visible {
                            h.state.set_toast(title);
                            h.invalidate();
                        }
                    }
                    _ => {
                        let pasted = wparam.0;
                        h.sync_queue_runtime_state();
                        let title = tr_fmt1(&lang, "QueueBatchAllDoneHudTitle", pasted);
                        h.show_queue_hud(HudTone::Done, "完成", &title, "", 1800);
                        if h.visible {
                            h.state.set_toast(title);
                            h.invalidate();
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_APP_QUEUE_NEXT_HOLD => {
            if let Some(h) = get_host(hwnd) {
                if h.state.recording_hotkey.is_none() {
                    h.execute_paste_next_queue(true);
                }
            }
            LRESULT(0)
        }
        WM_APP_TEXT_EXPAND => {
            if let Some(h) = get_host(hwnd) {
                let mut pending = Vec::new();
                if let Ok(mut q) = expander_pending_queue().lock() {
                    while let Some(ev) = q.pop_front() {
                        pending.push(ev);
                    }
                }
                if h.state.recording_hotkey.is_none() {
                    for (snip_id, bs_count) in pending {
                        h.execute_text_expander_trigger(snip_id, bs_count);
                    }
                }
            }
            LRESULT(0)
        }
        WM_APP_BACKUP_DONE => {
            if let Some(h) = get_host(hwnd) {
                h.handle_backup_job_done();
            }
            LRESULT(0)
        }
        WM_APP_DITTO_IMPORT_DONE => {
            if let Some(h) = get_host(hwnd) {
                h.handle_ditto_import_done();
            }
            LRESULT(0)
        }
        WM_APP_FULL_DATA_DONE => {
            if let Some(h) = get_host(hwnd) {
                h.handle_full_data_done();
            }
            LRESULT(0)
        }
        WM_APP_UPDATE_CHECK_DONE => {
            if let Some(h) = get_host(hwnd) {
                h.handle_update_check_done();
            }
            LRESULT(0)
        }
        WM_APP_MOUSE_WAKE_ARM => {
            if let Some(h) = get_host(hwnd) {
                let seq = wparam.0 as u32;
                if h.is_mouse_wake_blocked_by_fg_dnd(true) {
                    arm_mouse_wake_bypass_2s();
                    let _ = KillTimer(hwnd, TIMER_MOUSE_WAKE_HOLD);
                    h.mouse_wake_armed_seq = 0;
                    let abort_btn = if let Ok(mut mw) = mouse_wake_state().lock() {
                        let res = mw.on_arm_dnd_abort(seq);
                        MOUSE_WAKE_PHASE.store(mw.phase_code(), Ordering::SeqCst);
                        res
                    } else {
                        None
                    };
                    if let Some(btn) = abort_btn {
                        let still_down =
                            (MOUSE_PHYS_DOWN_MASK.load(Ordering::Relaxed) & btn.phys_bit()) != 0;
                        replay_synthetic_mouse_button(
                            btn,
                            if still_down {
                                MOUSE_REPLAY_DOWN_ONLY
                            } else {
                                MOUSE_REPLAY_CLICK
                            },
                        );
                    }
                } else {
                    h.mouse_wake_armed_seq = seq;
                    let hold_ms = h.state.settings_mgr.settings.effective_mouse_wake_hold_ms();
                    let _ = SetTimer(hwnd, TIMER_MOUSE_WAKE_HOLD, hold_ms, None);
                }
            }
            LRESULT(0)
        }
        WM_APP_MOUSE_WAKE_REPLAY => {
            if let Some(h) = get_host(hwnd) {
                let _ = KillTimer(hwnd, TIMER_MOUSE_WAKE_HOLD);
                h.mouse_wake_armed_seq = 0;
                let kind = wparam.0 & 0xFF;
                let seq = (wparam.0 >> 8) as u32;
                if let Some(btn) = MouseWakeButton::from_lparam(lparam.0) {
                    if kind == MOUSE_REPLAY_DOWN_ONLY {
                        let ok = if let Ok(mut mw) = mouse_wake_state().lock() {
                            let matched = mw.consume_pending_replay_down(seq).is_some();
                            MOUSE_WAKE_PHASE.store(mw.phase_code(), Ordering::SeqCst);
                            matched
                        } else {
                            false
                        };
                        let still_down =
                            (MOUSE_PHYS_DOWN_MASK.load(Ordering::Relaxed) & btn.phys_bit()) != 0;
                        if ok && still_down {
                            replay_synthetic_mouse_button(btn, MOUSE_REPLAY_DOWN_ONLY);
                        }
                    } else if kind == MOUSE_REPLAY_CLICK {
                        replay_synthetic_mouse_button(btn, MOUSE_REPLAY_CLICK);
                    }
                }
            }
            LRESULT(0)
        }
        WM_APP_MOUSE_WAKE_TRIGGER => {
            if let Some(h) = get_host(hwnd) {
                let btn = MouseWakeButton::from_lparam(lparam.0);
                h.fire_mouse_wake_toggle(btn);
            }
            LRESULT(0)
        }
        WM_APP_CANCEL_MIDDLE_SCROLL => {
            if let Some(h) = get_host(hwnd) {
                h.stop_middle_autoscroll();
            }
            LRESULT(0)
        }
        WM_APP_APP_ICON_READY => {
            acknowledge_icon_ready_notification();
            if let Some(h) = get_host(hwnd) {
                h.state.clear_local_app_icon_cache();
                let wants_app_icons = (h.uses_minimal_layout()
                    && h.state.settings_mgr.settings.minimal_show_source_icon)
                    || (!h.uses_minimal_layout()
                        && h.state.settings_mgr.settings.is_card_source_icon_mode());
                if h.is_effectively_visible() && wants_app_icons {
                    if h.window_anim.is_none() {
                        h.pending_icon_repaint = false;
                        h.invalidate();
                    } else {
                        // Defer repaint until open animation finishes so freshly cached icons NEVER stay stuck on placeholders!
                        h.pending_icon_repaint = true;
                    }
                }
            }
            LRESULT(0)
        }
        WM_APP_DOUBLE_TAP_PRECHECK => {
            if let Some(h) = get_host(hwnd) {
                let s = &h.state.settings_mgr.settings;
                let mut blocked = h.state.recording_hotkey.is_some()
                    || h.in_modal_dialog
                    || s.is_manual_dnd_mode
                    || (s.enable_fullscreen_dnd && is_foreground_fullscreen_or_game());
                if !blocked {
                    let (_app, proc_name) = get_foreground_window_info();
                    if is_process_blacklisted(&proc_name, s) {
                        blocked = true;
                    }
                }
                DOUBLE_TAP_PRECHECK_HWND.store(lparam.0, Ordering::Relaxed);
                DOUBLE_TAP_PRECHECK_BLOCKED.store(blocked, Ordering::Release);
            }
            LRESULT(0)
        }
        WM_APP_DOUBLE_TAP_WAKE => {
            if let Some(h) = get_host(hwnd) {
                if popup_menu::is_active() {
                    popup_menu::dismiss_active_popup_menu();
                    return LRESULT(0);
                }
                if h.state.recording_hotkey.is_some() || h.in_modal_dialog {
                    return LRESULT(0);
                }
                let s = &h.state.settings_mgr.settings;
                if s.is_manual_dnd_mode
                    || (s.enable_fullscreen_dnd && is_foreground_fullscreen_or_game())
                {
                    return LRESULT(0);
                }
                let mode = DoubleTapWakeMode::from_u8(wparam.0 as u8);
                match mode {
                    DoubleTapWakeMode::DoubleV => {
                        let (_app, proc_name) = get_foreground_window_info();
                        if is_process_blacklisted(&proc_name, s) {
                            return LRESULT(0);
                        }
                        let already_front = h.is_effectively_visible()
                            && !DOUBLE_TAP_HIDING_ANIM.load(Ordering::Relaxed)
                            && is_window_above_foreground(h.hwnd);
                        if already_front {
                            return LRESULT(0);
                        }
                        let want_erase = s.vv_auto_erase_char;
                        let orig_fg = HWND(lparam.0 as *mut _);
                        let safe_erase = want_erase && is_vv_erase_safe_target(orig_fg);
                        h.show_window_ex(false, true);
                        if safe_erase {
                            let erase_target = if !orig_fg.0.is_null() && orig_fg != h.hwnd {
                                orig_fg
                            } else {
                                h.state.target_hwnd
                            };
                            if !erase_target.0.is_null() && erase_target != h.hwnd {
                                h.pending_vv_erase = Some((erase_target, Instant::now()));
                            }
                        }
                    }
                    DoubleTapWakeMode::DoubleCtrl | DoubleTapWakeMode::DoubleAlt => {
                        h.toggle_window(true);
                    }
                    DoubleTapWakeMode::Off => {}
                }
            }
            LRESULT(0)
        }
        WM_APP_RECORD_KEY => {
            if let Some(h) = get_host(hwnd) {
                let vk = wparam.0 as u16;
                let mods = lparam.0;
                let ctrl = (mods & 1) != 0;
                let alt = (mods & 2) != 0;
                let shift = (mods & 4) != 0;
                let win = (mods & 8) != 0;
                let _ = h.handle_record_key_event(vk, ctrl, alt, shift, win);
            }
            LRESULT(0)
        }
        WM_APP_DROP_EVENT => {
            if let Some(h) = get_host(hwnd) {
                let events: Vec<DropTargetEvent> = {
                    let mut q = h.drop_queue.lock().unwrap();
                    std::mem::take(&mut *q)
                };
                for ev in events {
                    match ev {
                        DropTargetEvent::HoverChanged(v) => {
                            if h.state.drag_drop_hover != v {
                                h.state.drag_drop_hover = v;
                                h.invalidate();
                            }
                        }
                        DropTargetEvent::Dropped(payload) => {
                            h.state.drag_drop_hover = false;
                            h.ingest_dropped_payload(payload);
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_APP_ANIM_TICK => {
            if let Some(h) = get_host(hwnd) {
                let tick_gen = wparam.0 as u32;
                if tick_gen == 0 || tick_gen == h.anim_gen {
                    h.step_window_anim();
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            if let Some(h) = get_host(hwnd) {
                h.dispatch_action(UiAction::CloseWindow, 0.0);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            RECORD_HK_ARMED.store(false, Ordering::SeqCst);
            register_icon_ready_notifier(0, 0);
            popup_menu::dismiss_active_popup_menu_sync();
            close_all_pin_windows();
            detach_clipboard_listener(hwnd);
            revoke_drop_target(hwnd);
            if let Some(h) = get_host(hwnd) {
                h.unregister_all_hotkeys();
                let _ = KillTimer(hwnd, TIMER_EDGE_POLL);
                let _ = KillTimer(hwnd, TIMER_MEM_REFRESH);
                let _ = KillTimer(hwnd, TIMER_HW_SYNC);
                let _ = KillTimer(hwnd, TIMER_IDLE_TRIM);
                let _ = KillTimer(hwnd, TIMER_CLICK_OUTSIDE);
                let _ = KillTimer(hwnd, TIMER_HOVER_PREVIEW);
                let _ = KillTimer(hwnd, TIMER_RESIZE_BADGE);
                let _ = KillTimer(hwnd, TIMER_DRAG_AUTOSCROLL);
                let _ = KillTimer(hwnd, TIMER_RESIZE_FLUSH);
                let _ = KillTimer(hwnd, TIMER_DRAG_TRACK);
                let _ = KillTimer(hwnd, TIMER_ANIM_WATCHDOG);
                let _ = KillTimer(hwnd, TIMER_HUD_HIDE);
                let _ = KillTimer(hwnd, TIMER_UNDO_EXPIRE);
                let _ = KillTimer(hwnd, TIMER_BURN_CHECK);
                let _ = KillTimer(hwnd, TIMER_TRAY_RETRY);
                let _ = KillTimer(hwnd, TIMER_DEEP_IDLE_RECLAIM);
                let _ = KillTimer(hwnd, TIMER_TRAY_VISIBILITY);
                let _ = KillTimer(hwnd, TIMER_AUTO_UPDATE_CHECK);
                let _ = KillTimer(hwnd, TIMER_MOUSE_WAKE_HOLD);
                stop_vsync_anim_pacer(hwnd);
                HOST_VISIBLE_FOR_HOOK.store(false, Ordering::SeqCst);
                h.stop_middle_autoscroll();
                h.uninstall_outside_mouse_hook();
                h.uninstall_all_kb_hooks();
                h.preview_popup.destroy();
                h.queue_hud.destroy();
                h.thumbs.clear();
                h.rt = None;
                h.layered = None;
                h.gfx = None;
                h.tray = None;
            }
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => {
            let tc_msg = WM_TASKBAR_CREATED.load(Ordering::Relaxed);
            if tc_msg != 0 && msg == tc_msg {
                if let Some(h) = get_host(hwnd) {
                    if let Some(ref mut tray) = h.tray {
                        let s = &h.state.settings_mgr.settings;
                        let batch_cnt = if s.external_batch_auto_queue() {
                            h.state.paste_queue.len()
                        } else {
                            h.state.external_batch_items.len()
                        };
                        let is_paused = h.state.clip_guard.is_paused.load(Ordering::Relaxed);
                        let tooltip = format_tray_tooltip(
                            h.state.lang(),
                            s,
                            h.state.external_batch_active,
                            batch_cnt,
                            is_paused,
                        );
                        tray.re_add(h.tray_icon_handle, &tooltip);
                    }
                    h.schedule_tray_retry_if_needed();
                }
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }
}

fn load_embedded_app_icons() -> (Option<HICON>, Option<HICON>) {
    unsafe {
        let Ok(hinst) = GetModuleHandleW(None) else {
            return (None, None);
        };
        let load_sz = |cx: i32, cy: i32| -> Option<HICON> {
            let flags = if cx > 0 && cy > 0 {
                LR_SHARED
            } else {
                LR_DEFAULTSIZE | LR_SHARED
            };
            let h = LoadImageW(hinst, PCWSTR(1 as *const u16), IMAGE_ICON, cx, cy, flags).ok()?;
            if h.0.is_null() {
                None
            } else {
                Some(HICON(h.0))
            }
        };
        let big = load_sz(GetSystemMetrics(SM_CXICON), GetSystemMetrics(SM_CYICON))
            .or_else(|| load_sz(0, 0));
        let small = load_sz(GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON))
            .or(big);
        (big, small)
    }
}

/// Runs the native CopyBox v4.2.0 Win32 + Direct2D application.
/// When `self_test` is true, measures real startup/idle/expanded telemetry and exits cleanly.
/// When `start_silent` is false (normal double-click), opens the active window immediately like v3.9.0.
pub fn run_app(
    settings_mgr: SettingsManager,
    db: Arc<DatabaseService>,
    self_test: bool,
    start_silent: bool,
) -> Result<(), String> {
    let t0 = Instant::now();
    let guard = Arc::new(ClipboardGuard::new());
    let defer_initial_load = start_silent && !self_test;
    let state = if defer_initial_load {
        AppState::new_deferred(settings_mgr, db, guard)
    } else {
        AppState::new(settings_mgr, db, guard)
    };

    unsafe {
        let hinst = GetModuleHandleW(None).map_err(|e| e.to_string())?;
        let (app_icon_big, app_icon_small) = load_embedded_app_icons();
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
            lpfnWndProc: Some(main_wnd_proc),
            hInstance: hinst.into(),
            hIcon: app_icon_big.unwrap_or_default(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: MAIN_CLASS_NAME,
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);

        // Register TaskbarCreated BEFORE creating window/tray to avoid early-logon race
        let tc = RegisterWindowMessageW(w!("TaskbarCreated"));
        WM_TASKBAR_CREATED.store(tc, Ordering::Relaxed);

        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_NOACTIVATE,
            MAIN_CLASS_NAME,
            w!("CopyBox"),
            WS_POPUP,
            -2400,
            0,
            360,
            720,
            None,
            None,
            hinst,
            None,
        )
        .map_err(|e| format!("CreateWindowExW failed: {e}"))?;

        if let Some(ic) = app_icon_big {
            let _ = SendMessageW(hwnd, WM_SETICON, WPARAM(ICON_BIG as usize), LPARAM(ic.0 as isize));
        }
        if let Some(ic) = app_icon_small {
            let _ = SendMessageW(hwnd, WM_SETICON, WPARAM(ICON_SMALL as usize), LPARAM(ic.0 as isize));
        }

        let tray_icon_handle = app_icon_small.or(app_icon_big);
        let init_wheel_lines = get_system_wheel_scroll_lines();
        let skip_initial_tray_for_fg = !start_silent
            && state.settings_mgr.settings.effective_tray_icon_mode() == "HideWhenForeground";
        let tray = if self_test
            || !state.settings_mgr.settings.show_tray_icon
            || skip_initial_tray_for_fg
        {
            None
        } else {
            let tooltip = format_tray_tooltip(
                state.lang(),
                &state.settings_mgr.settings,
                false,
                0,
                false,
            );
            Some(TrayIcon::add(hwnd, tray_icon_handle, &tooltip))
        };

        let init_mon_dpi = get_target_monitor_bounds(&state.settings_mgr.settings.monitor_strategy)
            .dpi_scale_x
            .max(1.0) as f32;
        let init_dpi_scale =
            (init_mon_dpi * state.settings_mgr.settings.effective_ui_zoom()).max(0.85);
        let init_dock_left = state
            .settings_mgr
            .settings
            .dock_edge
            .eq_ignore_ascii_case("Left");
        let mut host = Box::new(WindowHost {
            hwnd,
            gfx: None,
            rt: None,
            layered: None,
            thumbs: ThumbCache::new(),
            state,
            tray,
            tray_icon_handle,
            tray_retry_count: 0,
            in_tray_menu: false,
            tray_vis_timer_active: false,
            tray_bg_pending_since: None,
            tray_vis_last_fg: 0,
            tray_vis_stable_ticks: 0,
            is_self_test: self_test,
            wheel_scroll_lines: init_wheel_lines,
            styled_mode: HostWindowMode::Sidebar,
            styled_centered_taskbar: true,
            surface_is_layered: true,
            last_layered_ok: false,
            visible: false,
            in_modal_dialog: false,
            suppress_wm_size_paint: false,
            pending_icon_repaint: false,
            sizemove_start_rect: None,
            sizemove_start_font_pct: None,
            sizemove_start_scale_mode: None,
            active_resize: None,
            active_window_move: None,
            active_scrollbar: None,
            active_middle_scroll: None,
            suppress_esc_until: None,
            suppress_next_rbutton_up: false,
            drag_restore_fg: None,
            monitor_dpi_scale: init_mon_dpi,
            dpi_scale: init_dpi_scale,
            slider_drag_px_track: None,
            slider_drag_uipi: false,
            slider_drag_start_font_pct: None,
            cursors: CachedCursors::load(),
            hover_hand_cursor: false,
            hover_ibeam_cursor: false,
            hover_pt: None,
            last_hover_sig: None,
            tracking_mouse: false,
            drag_candidate: None,
            snippet_drag_candidate: None,
            pending_snippet_click: None,
            pending_snippet_dblclk: None,
            has_pending_burns: false,
            pending_backup_rx: None,
            pending_ditto_rx: None,
            pending_full_data_rx: None,
            pending_update_rx: None,
            pending_update_manual: false,
            alt_drag_paste: None,
            pending_multi_toggle: None,
            pending_single_click_paste: None,
            pending_dblclk_paste: None,
            pending_vv_erase: None,
            edge_hover_started_at: None,
            suppress_edge_wake_until_exit: false,
            outside_hover_ticks: 0,
            mouse_entered_after_show: false,
            last_edge_poll_pt: None,
            edge_poll_timer_running: false,
            last_hide_at: if start_silent {
                Instant::now()
            } else {
                Instant::now() - Duration::from_secs(10)
            },
            last_toggle_at: Instant::now() - Duration::from_secs(10),
            last_slider_change: Instant::now() - Duration::from_secs(10),
            registered_custom_hotkeys: 0,
            main_hotkey_via_reg: false,
            win_v_via_reg: false,
            db_dirty: defer_initial_load,
            chrome_dirty: true,
            shown_at: Instant::now(),
            centered_open_fg: HWND::default(),
            centered_was_minimized: false,
            last_zorder_fg: 0,
            last_zorder_fg_reasserts: 0,
            last_zorder_reassert_at: Instant::now() - Duration::from_secs(10),
            last_zorder_probe_at: Instant::now() - Duration::from_secs(10),
            uipi_topmost_hint_pid: 0,
            prev_mouse_down: false,
            mouse_wake_armed_seq: 0,
            mouse_hook: None,
            kb_hook: None,
            window_anim: None,
            anim_gen: 0,
            active_dock_left: init_dock_left,
            preview_popup: PreviewPopup::new(),
            queue_hud: QueueHudWindow::new(),
            boot_at: Instant::now(),
            last_merge_collect_hash: String::new(),
            last_merge_collect_ms: 0,
            pending_preview_card_id: None,
            pending_preview_idx: None,
            lan_queue: Arc::new(Mutex::new(Vec::new())),
            drop_queue: Arc::new(Mutex::new(Vec::new())),
            batch_done_result: Arc::new(Mutex::new(None)),
            hw_snap: Arc::new(Mutex::new(HwSnapshot::default())),
        });

        let raw = &mut *host as *mut WindowHost;
        set_window_long_ptr(hwnd, GWLP_USERDATA, raw as isize);
        popup_menu::set_host_main_hwnd(hwnd);
        register_icon_ready_notifier(hwnd.0 as isize, WM_APP_APP_ICON_READY);

        let dq = host.drop_queue.clone();
        let hwnd_raw = hwnd.0 as isize;
        let drop_target_ok = register_drop_target(
            hwnd,
            Arc::new(move |ev: DropTargetEvent| {
                dq.lock().unwrap().push(ev);
                let _ = PostMessageW(
                    HWND(hwnd_raw as *mut _),
                    WM_APP_DROP_EVENT,
                    WPARAM(0),
                    LPARAM(0),
                );
            }),
        );

        if !host.is_sidebar_mode() {
            host.sync_window_mode_styles(false);
        } else {
            host.apply_visual_chrome();
        }
        let clip_ok = attach_clipboard_listener(hwnd);
        host.register_all_hotkeys();
        host.sync_text_expander_cache();
        host.restore_persisted_loop_queue();
        host.schedule_tray_retry_if_needed();
        host.has_pending_burns = host.state.db.has_pending_burn_items();
        host.sync_burn_timer();
        host.sync_edge_poll_timer();

        // Start cleanly in hidden/idle state + schedule post-shell-init trim
        trim_working_set();
        let _ = SetTimer(hwnd, TIMER_IDLE_TRIM, 1000, None);
        if !self_test && host.state.settings_mgr.settings.auto_check_updates {
            // Delayed background check (4.5s after boot) so cold start stays 100% instant & zero-network
            let _ = SetTimer(hwnd, TIMER_AUTO_UPDATE_CHECK, 4500, None);
        }

        if self_test {
            let cold_ms = t0.elapsed().as_millis();
            let idle_mb =
                copybox_win::memory::get_private_working_set_bytes() as f64 / (1024.0 * 1024.0);

            // Always test Sidebar mode explicitly regardless of user's currently saved WindowMode
            let orig_mode = host.state.settings_mgr.settings.window_mode.clone();
            if !host.is_sidebar_mode() {
                host.state.settings_mgr.settings.window_mode = "Sidebar".to_string();
                host.sync_window_mode_styles(false);
            }

            // Expand window, render real Direct2D frame, measure expanded memory + verify exact DPI, pixel fill & ZERO focus theft!
            let fg_before_sb = GetForegroundWindow();
            host.show_window(false);
            host.snap_open_anim_if_active();
            host.paint();
            std::thread::sleep(Duration::from_millis(80));
            let fg_after_sb = GetForegroundWindow();
            let sb_no_focus_steal =
                fg_after_sb != hwnd && (fg_before_sb.0.is_null() || fg_after_sb == fg_before_sb);
            let expanded_mb =
                copybox_win::memory::get_private_working_set_bytes() as f64 / (1024.0 * 1024.0);
            let (sb_dpi_x, sb_px_w, sb_dip_w) = if let Some(ref surf) = host.layered {
                let (mut dx, mut dy) = (0.0f32, 0.0f32);
                surf.dc_rt.GetDpi(&mut dx, &mut dy);
                let dip = surf.dc_rt.GetSize();
                (dx, surf.width, dip.width)
            } else if let Some(ref rt) = host.rt {
                let (mut dx, mut dy) = (0.0f32, 0.0f32);
                rt.GetDpi(&mut dx, &mut dy);
                let px = rt.GetPixelSize();
                let dip = rt.GetSize();
                (dx, px.width, dip.width)
            } else {
                (0.0, 0, 0.0)
            };
            let sb_ulw_ok = !host.uses_layered_surface() || host.last_layered_ok;

            // Live verification of Sidebar 75% per-pixel background-only transparency (UpdateLayeredWindow)
            let orig_op = host.state.settings_mgr.settings.window_opacity;
            host.state.settings_mgr.settings.window_opacity = 0.25;
            host.apply_visual_chrome();
            host.paint();
            let sb_transp_ulw_ok = host.uses_layered_surface() && host.last_layered_ok;
            host.state.settings_mgr.settings.window_opacity = orig_op;
            host.apply_visual_chrome();

            // Live verification of custom sidebar height (75%) across all 3 vertical align modes (Top / Center / Bottom)
            let orig_sb_pct = host.state.settings_mgr.settings.sidebar_height_percent;
            let orig_sb_align = host.state.settings_mgr.settings.sidebar_vertical_align.clone();
            let orig_edge = host.state.settings_mgr.settings.dock_edge.clone();
            let (mon_st, _, _, _, _, h100) = host.compute_target_geometry();
            host.state.settings_mgr.settings.sidebar_height_percent = 75;
            host.state.settings_mgr.settings.sidebar_vertical_align = "Top".to_string();
            let (_, _, _, y_top, _, h75) = host.compute_target_geometry();
            host.state.settings_mgr.settings.sidebar_vertical_align = "Center".to_string();
            let (_, _, _, y_mid, _, _) = host.compute_target_geometry();
            host.state.settings_mgr.settings.sidebar_vertical_align = "Bottom".to_string();
            let (_, _, _, y_bot, _, _) = host.compute_target_geometry();
            let sb_height_custom_ok = h75 < h100
                && y_top == mon_st.work_rect.top
                && y_mid > y_top
                && y_bot > y_mid
                && (y_bot + h75) == mon_st.work_rect.bottom;
            host.state.settings_mgr.settings.sidebar_height_percent = orig_sb_pct;
            host.state.settings_mgr.settings.sidebar_vertical_align = orig_sb_align;
            host.state.settings_mgr.settings.dock_edge = orig_edge;

            // Live verification of Centered mode (Taskbar WS_EX_APPWINDOW, no WS_EX_TOOLWINDOW, UpdateLayeredWindow OK,
            // stays visible on switch, and blur/dismiss minimizes onto Taskbar instead of retracting to tray!)
            host.state.settings_mgr.settings.window_mode = "Centered".to_string();
            host.state.settings_mgr.settings.centered_show_in_taskbar = true;
            host.sync_window_mode_styles(true);
            let ex_centered = get_window_long_ptr(hwnd, GWL_EXSTYLE) as u32;
            let centered_appwindow = (ex_centered & WS_EX_APPWINDOW.0) != 0;
            let centered_toolwindow = (ex_centered & WS_EX_TOOLWINDOW.0) != 0;
            // Also verify toggling `centered_show_in_taskbar = false` switches immediately to WS_EX_TOOLWINDOW
            // (hidden from Taskbar) and `dismiss_window` hides cleanly instead of minimizing to Taskbar!
            host.state.settings_mgr.settings.centered_show_in_taskbar = false;
            host.sync_window_mode_styles(true);
            let ex_centered_notb = get_window_long_ptr(hwnd, GWL_EXSTYLE) as u32;
            let centered_hide_tb_ok = (ex_centered_notb & WS_EX_TOOLWINDOW.0) != 0
                && (ex_centered_notb & WS_EX_APPWINDOW.0) == 0
                && host.visible;
            host.dismiss_window(false);
            let centered_hide_tb_dismiss_ok = !host.visible && !IsWindowVisible(hwnd).as_bool();
            assert!(
                centered_hide_tb_ok && centered_hide_tb_dismiss_ok,
                "centered_show_in_taskbar=false live check failed: style={centered_hide_tb_ok} dismiss={centered_hide_tb_dismiss_ok}"
            );
            host.state.settings_mgr.settings.centered_show_in_taskbar = true;
            host.sync_window_mode_styles(true);
            let centered_layered_ok = host.last_layered_ok;
            let centered_stayed_visible = host.visible;
            let centered_no_focus_steal = GetForegroundWindow() != hwnd;
            host.minimize_centered_to_taskbar(false);
            let centered_blur_taskbar_kept =
                IsIconic(hwnd).as_bool() && IsWindowVisible(hwnd).as_bool() && host.visible;
            host.show_window(false);
            host.snap_open_anim_if_active();
            let ex_after_restore = get_window_long_ptr(hwnd, GWL_EXSTYLE) as u32;
            let restored_above_fg = is_window_above_foreground(hwnd);
            // Simulate another app (e.g. File Explorer) covering Centered CopyBox, then toggle via hotkey
            let fg_live = GetForegroundWindow();
            let buried_raise_ok = if !fg_live.0.is_null() && fg_live != hwnd && !is_taskbar_window(fg_live) {
                let _ = SetWindowPos(
                    hwnd,
                    fg_live,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
                let was_buried = !is_window_above_foreground(hwnd);
                host.last_toggle_at = Instant::now() - Duration::from_secs(1);
                host.toggle_window(true);
                host.snap_open_anim_if_active();
                was_buried
                    && is_window_above_foreground(hwnd)
                    && ((get_window_long_ptr(hwnd, GWL_EXSTYLE) as u32) & WS_EX_TOPMOST.0) == 0
                    && GetForegroundWindow() != hwnd
            } else {
                true
            };
            // Verify Centered mode Pin toggle promotes to WS_EX_TOPMOST and unpin restores non-topmost!
            host.state.is_pinned = true;
            host.sync_window_topmost_zorder(true, false);
            let centered_pin_topmost_ok =
                ((get_window_long_ptr(hwnd, GWL_EXSTYLE) as u32) & WS_EX_TOPMOST.0) != 0;
            host.state.is_pinned = false;
            host.sync_window_topmost_zorder(true, false);
            let centered_unpin_restored_ok =
                ((get_window_long_ptr(hwnd, GWL_EXSTYLE) as u32) & WS_EX_TOPMOST.0) == 0;

            let centered_restore_ok = !IsIconic(hwnd).as_bool()
                && IsWindowVisible(hwnd).as_bool()
                && host.visible
                && GetForegroundWindow() != hwnd
                && restored_above_fg
                && (ex_after_restore & WS_EX_TOPMOST.0) == 0
                && buried_raise_ok
                && centered_pin_topmost_ok
                && centered_unpin_restored_ok;

            // Live verification of Centered mode borderless edge-drag resize + 80-step memory stress test!
            let orig_cw = host.state.settings_mgr.settings.centered_width_dip;
            let orig_ch = host.state.settings_mgr.settings.centered_height_dip;
            let resize_mem_before_mb =
                copybox_win::memory::get_private_working_set_bytes() as f64 / (1024.0 * 1024.0);
            let mut resize_mem_peak_mb = resize_mem_before_mb;
            let centered_resize_ok = if let Some(wr0) = get_window_rect(hwnd) {
                let br_lp = LPARAM(
                    (((wr0.bottom - 2) as u16 as isize) << 16) | ((wr0.right - 2) as u16 as isize),
                );
                let ht_br = SendMessageW(hwnd, WM_NCHITTEST, WPARAM(0), br_lp).0 as u32;
                let _ = SendMessageW(hwnd, WM_NCLBUTTONDOWN, WPARAM(HTBOTTOMRIGHT as usize), br_lp);
                let armed_ok = host.active_resize.is_some();
                let mut grew_ok = false;
                if let Some(rz) = host.active_resize {
                    // Simulate 80 vigorous consecutive border-drag frames (grow +400x+240 then shrink back)
                    for step in 1..=80i32 {
                        let t = if step <= 40 { step } else { 80 - step + 1 };
                        let dx = t * 10;
                        let dy = t * 6;
                        let next_rc = host.compute_resized_rect(
                            rz,
                            POINT {
                                x: rz.start_cursor.x + dx,
                                y: rz.start_cursor.y + dy,
                            },
                        );
                        host.apply_resize_rect(next_rc, true, Some(rz));
                        if step == 40 {
                            let wr_mid = get_window_rect(hwnd).unwrap_or(wr0);
                            grew_ok = (wr_mid.right - wr_mid.left) > (wr0.right - wr0.left)
                                && (wr_mid.bottom - wr_mid.top) > (wr0.bottom - wr0.top);
                        }
                        if step % 10 == 0 {
                            let cur_mb = copybox_win::memory::get_private_working_set_bytes() as f64
                                / (1024.0 * 1024.0);
                            if cur_mb > resize_mem_peak_mb {
                                resize_mem_peak_mb = cur_mb;
                            }
                        }
                    }
                }
                host.finish_active_resize(false);
                ht_br == HTBOTTOMRIGHT && armed_ok && grew_ok && host.last_layered_ok
            } else {
                false
            };
            let resize_mem_after_mb =
                copybox_win::memory::get_private_working_set_bytes() as f64 / (1024.0 * 1024.0);
            let resize_mem_ok =
                (resize_mem_peak_mb - resize_mem_before_mb) < 12.0 && resize_mem_after_mb < 16.0;
            host.state.settings_mgr.settings.centered_width_dip = orig_cw;
            host.state.settings_mgr.settings.centered_height_dip = orig_ch;

            // Live verification of blank-area drag to move window (zero focus steal!)
            let blank_drag_move_ok = if let Some(wr0) = get_window_rect(hwnd) {
                host.start_window_move(false, (12, 12));
                if let Some(mv) = host.active_window_move {
                    host.apply_window_move_pos(POINT {
                        x: mv.start_cursor.x + 64,
                        y: mv.start_cursor.y + 36,
                    });
                }
                let wr1 = get_window_rect(hwnd).unwrap_or(wr0);
                let no_steal = GetForegroundWindow() != hwnd;
                host.finish_window_move(false);
                let wr2 = get_window_rect(hwnd).unwrap_or(wr1);
                wr1.left == wr0.left + 64
                    && wr1.top == wr0.top + 36
                    && wr2.left == wr0.left
                    && wr2.top == wr0.top
                    && no_steal
            } else {
                false
            };

            // Live verification of v4.9.0 Cursor Follow mode (Compact + Wide, ToolWindow + TopMost + ULW + 0 focus theft!)
            let orig_cstyle = host.state.settings_mgr.settings.cursor_panel_style.clone();
            host.state.settings_mgr.settings.window_mode = "Cursor".to_string();
            host.state.settings_mgr.settings.cursor_panel_style = "Compact".to_string();
            host.sync_window_mode_styles(true);
            let ex_cursor = get_window_long_ptr(hwnd, GWL_EXSTYLE) as u32;
            let cursor_toolwindow = (ex_cursor & WS_EX_TOOLWINDOW.0) != 0 && (ex_cursor & WS_EX_APPWINDOW.0) == 0;
            let cursor_topmost = (ex_cursor & WS_EX_TOPMOST.0) != 0;
            let cursor_compact_ulw_ok = host.last_layered_ok && host.visible;
            let cursor_no_focus_steal = GetForegroundWindow() != hwnd;
            let (c_min_w, c_max_w, _, _) = host.resize_dip_limits();
            host.apply_cursor_panel_style_live("Wide");
            let cursor_wide_ulw_ok = host.last_layered_ok && host.visible && host.uses_wide_layout();
            let (w_min_w, w_max_w, _, _) = host.resize_dip_limits();
            let resize_limits_ok = c_min_w == 320 && c_max_w == 560 && w_min_w == 420 && w_max_w == 1400;
            // Live verification of Normal Wide -> Minimal -> Normal toggle (must NEVER vanish under poll_click_outside!)
            let orig_minimal = host.state.settings_mgr.settings.minimal_ui_mode;
            host.state.settings_mgr.settings.minimal_ui_mode = false;
            host.shown_at = Instant::now() - Duration::from_secs(2);
            host.prev_mouse_down = false;
            host.toggle_minimal_ui_mode_live();
            host.poll_click_outside();
            let entered_minimal_visible = host.visible
                && IsWindowVisible(hwnd).as_bool()
                && host.last_layered_ok
                && host.uses_minimal_layout()
                && host.shown_at.elapsed().as_millis() < 120;
            host.toggle_minimal_ui_mode_live();
            host.poll_click_outside();
            let exited_minimal_visible = host.visible
                && IsWindowVisible(hwnd).as_bool()
                && host.last_layered_ok
                && !host.uses_minimal_layout();
            host.state.settings_mgr.settings.minimal_ui_mode = orig_minimal;
            let minimal_toggle_stays_visible = entered_minimal_visible && exited_minimal_visible;
            // Live verification of Cursor Follow blank-area drag move (WS_EX_NOACTIVATE background window!)
            let cursor_blank_drag_move_ok = if let Some(wr0) = get_window_rect(hwnd) {
                host.start_window_move(false, (14, 14));
                if let Some(mv) = host.active_window_move {
                    host.apply_window_move_pos(POINT {
                        x: mv.start_cursor.x + 65,
                        y: mv.start_cursor.y + 42,
                    });
                }
                let wr1 = get_window_rect(hwnd).unwrap_or(wr0);
                let moved_ok = wr1.left == wr0.left + 65
                    && wr1.top == wr0.top + 42
                    && GetForegroundWindow() != hwnd;
                host.finish_window_move(false);
                let wr2 = get_window_rect(hwnd).unwrap_or(wr1);
                moved_ok && wr2.left == wr0.left && wr2.top == wr0.top
            } else {
                false
            };
            host.state.settings_mgr.settings.cursor_panel_style = orig_cstyle;
            host.state.settings_mgr.settings.window_mode = orig_mode.clone();

            host.finish_hide_cleanup();
            std::thread::sleep(Duration::from_millis(40));

            // Live verification of Scheme C dual-track Win + V takeover arming & clean teardown
            let orig_win_v = host.state.settings_mgr.settings.takeover_win_v;
            host.state.settings_mgr.settings.takeover_win_v = true;
            host.register_all_hotkeys();
            let win_v_armed_ok = host.win_v_via_reg
                || (WIN_V_HOOK_ARMED.load(Ordering::SeqCst) && host.kb_hook.is_some());
            host.state.settings_mgr.settings.takeover_win_v = false;
            host.register_all_hotkeys();
            let win_v_cleanup_ok = !host.win_v_via_reg
                && !WIN_V_HOOK_ARMED.load(Ordering::SeqCst)
                && (host.kb_hook.is_none()
                    || MAIN_HK_HOOK_ARMED.load(Ordering::SeqCst)
                    || REG_ALT_MASK_ARMED.load(Ordering::SeqCst)
                    || QUEUE_NEXT_HK_ARMED.load(Ordering::SeqCst));
            let main_hk_armed_ok = host.main_hotkey_via_reg
                || (MAIN_HK_HOOK_ARMED.load(Ordering::SeqCst) && host.kb_hook.is_some());
            host.state.settings_mgr.settings.takeover_win_v = orig_win_v;
            host.register_all_hotkeys();
            let win_v_takeover_ok = win_v_armed_ok && win_v_cleanup_ok && main_hk_armed_ok;

            // Live verification of rapid toggle-open & toggle-close state reconciliation (incl. Win+D OS-hide desync)
            host.state.settings_mgr.settings.window_mode = "Cursor".to_string();
            host.finish_hide_cleanup();
            host.toggle_window(false);
            let opened_ok = host.visible && IsWindowVisible(hwnd).as_bool() && host.last_layered_ok;
            // Simulate rapid Alt+V close while open animation is still running
            host.toggle_window(false);
            host.finish_hide_cleanup();
            let closed_ok = !host.visible && !IsWindowVisible(hwnd).as_bool();
            // Simulate Win+D / OS hiding the window while host.visible drifted true -> toggle MUST re-open!
            host.visible = true;
            let _ = ShowWindow(hwnd, SW_HIDE);
            host.toggle_window(false);
            let desync_reopen_ok = host.visible && IsWindowVisible(hwnd).as_bool();
            host.finish_hide_cleanup();
            host.state.settings_mgr.settings.window_mode = orig_mode;
            let toggle_cycle_ok = opened_ok && closed_ok && desync_reopen_ok;

            let post_hide_mb =
                copybox_win::memory::get_private_working_set_bytes() as f64 / (1024.0 * 1024.0);

            let report = format!(
                "SELF_TEST_OK|cold_start_ms={cold_ms}|idle_mb={idle_mb:.2}|expanded_mb={expanded_mb:.2}|post_hide_mb={post_hide_mb:.2}|clip_listener={clip_ok}|drop_target_ok={drop_target_ok}|cards={}|tags={}|dpi_scale={:.2}|sb_dpi={sb_dpi_x:.1}|sb_px_w={sb_px_w}|sb_dip_w={sb_dip_w:.1}|sb_ulw_ok={sb_ulw_ok}|sb_transp_ulw_ok={sb_transp_ulw_ok}|sb_no_focus_steal={sb_no_focus_steal}|sb_h100={h100}|sb_h75={h75}|sb_height_custom_ok={sb_height_custom_ok}|centered_appwindow={centered_appwindow}|centered_toolwindow={centered_toolwindow}|centered_ulw_ok={centered_layered_ok}|centered_visible={centered_stayed_visible}|centered_no_focus_steal={centered_no_focus_steal}|centered_blur_taskbar_kept={centered_blur_taskbar_kept}|centered_restore_ok={centered_restore_ok}|centered_resize_ok={centered_resize_ok}|blank_drag_move_ok={blank_drag_move_ok}|resize_mem_before_mb={resize_mem_before_mb:.2}|resize_mem_peak_mb={resize_mem_peak_mb:.2}|resize_mem_after_mb={resize_mem_after_mb:.2}|resize_mem_ok={resize_mem_ok}|cursor_toolwindow={cursor_toolwindow}|cursor_topmost={cursor_topmost}|cursor_compact_ulw_ok={cursor_compact_ulw_ok}|cursor_wide_ulw_ok={cursor_wide_ulw_ok}|cursor_no_focus_steal={cursor_no_focus_steal}|resize_limits_ok={resize_limits_ok}|minimal_toggle_stays_visible={minimal_toggle_stays_visible}|cursor_blank_drag_move_ok={cursor_blank_drag_move_ok}|win_v_takeover_ok={win_v_takeover_ok}|toggle_cycle_ok={toggle_cycle_ok}",
                host.state.cards.len(),
                host.state.custom_tags.len(),
                host.dpi_scale
            );
            let _ = std::fs::write(
                std::env::temp_dir().join("copybox_v4_selftest.txt"),
                &report,
            );
            println!("{report}");

            // Destroy window BEFORE clearing GWLP_USERDATA so WM_DESTROY runs full hook/timer cleanup!
            let _ = DestroyWindow(hwnd);
            set_window_long_ptr(hwnd, GWLP_USERDATA, 0);
            drop(host);
            return Ok(());
        }

        // Match v3.9.0 App.xaml.cs: immediately present UI on manual launch unless --silent (Windows startup)
        if !start_silent {
            host.show_window(false);
        }

        // Standard Windows STA message loop (guard against GetMessageW == -1 infinite loop)
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        set_window_long_ptr(hwnd, GWLP_USERDATA, 0);
        host.thumbs.clear();
        host.rt = None;
        host.tray = None;
        drop(host);
    }

    Ok(())
}

fn eval_outside_click_poll_trigger(
    down: bool,
    prev_mouse_down: &mut bool,
    elapsed_ms: u128,
) -> bool {
    let just_pressed = down && !*prev_mouse_down;
    *prev_mouse_down = down;
    just_pressed && elapsed_ms >= 120
}

fn check_edge_dwell_ready(
    started: &mut Option<(bool, Instant)>,
    side_left: bool,
    delay_ms: u32,
    now: Instant,
) -> bool {
    if delay_ms == 0 {
        *started = None;
        return true;
    }
    match *started {
        Some((prev_side, t0)) if prev_side == side_left => {
            if now.saturating_duration_since(t0).as_millis() >= delay_ms as u128 {
                *started = None;
                true
            } else {
                false
            }
        }
        _ => {
            *started = Some((side_left, now));
            false
        }
    }
}

#[cfg(test)]
mod edge_dwell_tests {
    use super::*;

    #[test]
    fn test_edge_dwell_instant_zero_ms() {
        let mut started = None;
        let t0 = Instant::now();
        assert!(check_edge_dwell_ready(&mut started, false, 0, t0));
        assert!(started.is_none());
    }

    #[test]
    fn test_edge_dwell_waits_for_duration_and_resets_on_edge_switch() {
        let mut started = None;
        let t0 = Instant::now();
        // First hit arms timer without waking immediately
        assert!(!check_edge_dwell_ready(&mut started, false, 500, t0));
        assert!(started.is_some());
        // Partial dwell below threshold must NOT wake
        assert!(!check_edge_dwell_ready(
            &mut started,
            false,
            500,
            t0 + Duration::from_millis(450)
        ));
        // Switching to opposite edge resets the dwell start timestamp
        assert!(!check_edge_dwell_ready(
            &mut started,
            true,
            500,
            t0 + Duration::from_millis(480)
        ));
        assert!(!check_edge_dwell_ready(
            &mut started,
            true,
            500,
            t0 + Duration::from_millis(900)
        ));
        // Reaching >= 500ms on the active edge triggers and clears state
        assert!(check_edge_dwell_ready(
            &mut started,
            true,
            500,
            t0 + Duration::from_millis(980)
        ));
        assert!(started.is_none());
    }

    #[test]
    fn test_win_v_hook_state_machine_and_start_menu_suppression() {
        let held = AtomicBool::new(false);
        let suppress = AtomicBool::new(false);

        // 1. Plain Win press + release without V -> Start Menu works normally (PassThrough)
        assert_eq!(
            eval_win_v_hook_event(WM_KEYDOWN, VK_LWIN.0, false, true, false, false, false, &held, &suppress),
            WinVAction::PassThrough
        );
        assert_eq!(
            eval_win_v_hook_event(WM_KEYUP, VK_LWIN.0, false, false, false, false, false, &held, &suppress),
            WinVAction::PassThrough
        );

        // 2. Win+Shift+V or Ctrl+Win+V or plain V -> untouched
        assert_eq!(
            eval_win_v_hook_event(WM_KEYDOWN, b'V' as u16, false, true, false, false, true, &held, &suppress),
            WinVAction::PassThrough
        );
        assert_eq!(
            eval_win_v_hook_event(WM_KEYDOWN, b'V' as u16, false, true, true, false, false, &held, &suppress),
            WinVAction::PassThrough
        );
        assert_eq!(
            eval_win_v_hook_event(WM_KEYDOWN, b'V' as u16, false, false, false, false, false, &held, &suppress),
            WinVAction::PassThrough
        );

        // 3. Synthetic/injected Win+V -> ignored so SendInput never loops
        assert_eq!(
            eval_win_v_hook_event(WM_KEYDOWN, b'V' as u16, true, true, false, false, false, &held, &suppress),
            WinVAction::PassThrough
        );

        // 4. Real Win+V down -> SwallowAndToggle once; key auto-repeat -> SwallowOnly
        assert_eq!(
            eval_win_v_hook_event(WM_KEYDOWN, b'V' as u16, false, true, false, false, false, &held, &suppress),
            WinVAction::SwallowAndToggle
        );
        assert_eq!(
            eval_win_v_hook_event(WM_KEYDOWN, b'V' as u16, false, true, false, false, false, &held, &suppress),
            WinVAction::SwallowOnly
        );
        // Matching V up -> swallowed cleanly
        assert_eq!(
            eval_win_v_hook_event(WM_KEYUP, b'V' as u16, false, true, false, false, false, &held, &suppress),
            WinVAction::SwallowOnly
        );
        // Fast Win release before UI thread consumed suppress flag -> PassWithMaskKey
        assert_eq!(
            eval_win_v_hook_event(WM_KEYUP, VK_LWIN.0, false, false, false, false, false, &held, &suppress),
            WinVAction::PassWithMaskKey
        );
        // Subsequent plain Win release has suppress cleared -> PassThrough
        assert_eq!(
            eval_win_v_hook_event(WM_KEYUP, VK_LWIN.0, false, false, false, false, false, &held, &suppress),
            WinVAction::PassThrough
        );
    }

    #[test]
    fn test_uipi_drag_track_tick_decisions() {
        // Normal (non-UIPI-blocked): primary held -> Continue; released -> Commit; ESC/RMB -> Cancel
        assert_eq!(
            eval_drag_track_tick(false, true, false, false),
            DragTickAction::Continue
        );
        assert_eq!(
            eval_drag_track_tick(false, false, false, false),
            DragTickAction::Commit
        );
        assert_eq!(
            eval_drag_track_tick(false, true, true, false),
            DragTickAction::Cancel
        );
        assert_eq!(
            eval_drag_track_tick(false, true, false, true),
            DragTickAction::Cancel
        );

        // UIPI-blocked fallback (GetAsyncKeyState masked to 0 by elevated foreground):
        // Timer NEVER prematurely aborts drag/resize; WM_MOUSEMOVE MK_LBUTTON & WM_LBUTTONUP drive completion
        assert_eq!(
            eval_drag_track_tick(true, false, false, false),
            DragTickAction::Continue
        );
        assert_eq!(
            eval_drag_track_tick(true, false, true, true),
            DragTickAction::Continue
        );
    }

    #[test]
    fn test_scrollbar_takes_priority_over_right_edge_resize_and_scrubs_full_range() {
        use crate::state::{ScrollbarGeometry, ScrollbarTarget};
        use crate::widgets::compute_scrollbar_layout;

        // Window: 360x720 DIP at 1.25x DPI (450x900 px), left=100, top=40
        let dpi = 1.25f32;
        let wr = RECT {
            left: 100,
            top: 40,
            right: 100 + 450,
            bottom: 40 + 900,
        };
        let track = RectF::new(0.0, 120.0, 360.0, 560.0);
        let max_scroll = 18_000.0; // ~200+ historical clipboard cards

        let (hit_rect, _track_pill, thumb_idle, thumb_active) =
            compute_scrollbar_layout(track, 0.0, max_scroll, true)
                .expect("scrollbar layout must exist when max_scroll > 1");

        // 1. Visual thumb and hit rect stay strictly clear of cards (<=348) and outer 3.5 DIP resize edge (>356.5)
        assert!(hit_rect.x >= 348.0, "hit_rect must not overlap card area");
        assert!(
            hit_rect.x + hit_rect.w <= 356.5 + 0.01,
            "hit_rect must leave outermost 3.5 DIP border for HTRIGHT"
        );
        assert!(
            thumb_idle.x >= hit_rect.x && thumb_idle.x + thumb_idle.w <= hit_rect.x + hit_rect.w
        );
        assert!(
            thumb_active.x >= hit_rect.x
                && thumb_active.x + thumb_active.w <= hit_rect.x + hit_rect.w
        );
        assert!(
            thumb_idle.h >= 28.0,
            "thumb height must stay comfortably grabbable even for huge histories"
        );

        // 2. Hovering visible scrollbar center in Left-docked Sidebar AND Cursor/Centered mode MUST return HTCLIENT (not HTRIGHT!)
        let thumb_cx_dip = thumb_idle.x + thumb_idle.w * 0.5;
        let thumb_cy_dip = thumb_idle.y + thumb_idle.h * 0.5;
        assert!(hit_rect.contains(thumb_cx_dip, thumb_cy_dip));
        let sx_thumb = wr.left + (thumb_cx_dip * dpi).round() as i32;
        let sy_thumb = wr.top + (thumb_cy_dip * dpi).round() as i32;
        assert_eq!(
            hit_test_window_nc(wr, sx_thumb, sy_thumb, dpi, true, true, true),
            HTCLIENT,
            "Left-docked Sidebar scrollbar must NOT be hijacked by HTRIGHT"
        );
        assert_eq!(
            hit_test_window_nc(wr, sx_thumb, sy_thumb, dpi, false, false, true),
            HTCLIENT,
            "Cursor/Centered scrollbar must NOT be hijacked by HTRIGHT"
        );

        // 3. Outermost border pixel (dip_x = 358.5 -> 1.5 DIP from right edge) stays outside scrollbar and still allows HTRIGHT!
        let sx_border = wr.left + (358.5 * dpi).round() as i32;
        assert!(!hit_rect.contains(358.5, thumb_cy_dip));
        assert_eq!(
            hit_test_window_nc(wr, sx_border, sy_thumb, dpi, true, true, false),
            HTRIGHT
        );
        assert_eq!(
            hit_test_window_nc(wr, sx_border, sy_thumb, dpi, false, false, false),
            HTRIGHT
        );

        // 4. Right-docked Sidebar scrollbar extends all the way to window right edge (Fitts's law)
        let (rd_hit, _, _, _) =
            compute_scrollbar_layout(track, 0.0, max_scroll, false).unwrap();
        assert!((rd_hit.x + rd_hit.w - 360.0).abs() < 0.01);

        // 5. Clicking on thumb grabs in-place (no jump), dragging to bottom reaches oldest history (max_scroll)
        let sb = ScrollbarGeometry {
            target: ScrollbarTarget::CardList,
            track,
            hit_rect,
            thumb_rect: thumb_active,
            max_scroll,
        };
        let (grab_off, jump) = resolve_scrollbar_mousedown(&sb, thumb_active.y + 8.0);
        assert!(jump.is_none(), "clicking thumb itself must not jump");
        assert!((grab_off - 8.0).abs() < 0.01);

        let mid_scroll = compute_scrollbar_scroll_y(
            track.y,
            track.h,
            thumb_active.h,
            max_scroll,
            track.y + (track.h - thumb_active.h) * 0.5 + grab_off,
            grab_off,
        );
        assert!((mid_scroll - max_scroll * 0.5).abs() < 1.0);

        let bottom_scroll = compute_scrollbar_scroll_y(
            track.y,
            track.h,
            thumb_active.h,
            max_scroll,
            track.y + track.h + 200.0,
            grab_off,
        );
        assert!((bottom_scroll - max_scroll).abs() < 0.01);

        let top_scroll = compute_scrollbar_scroll_y(
            track.y,
            track.h,
            thumb_active.h,
            max_scroll,
            track.y - 120.0,
            grab_off,
        );
        assert!((top_scroll - 0.0).abs() < 0.01);

        // 6. Clicking near bottom of track jumps directly to old history entries immediately
        let (_track_grab, track_jump) =
            resolve_scrollbar_mousedown(&sb, track.y + track.h - 4.0);
        assert!(
            track_jump.unwrap_or(0.0) >= max_scroll - 1.0,
            "clicking track bottom must jump straight to earliest history"
        );
    }

    #[test]
    fn test_toggle_window_decision_eliminates_stuck_open_and_stuck_closed() {
        // 1. Normal closed -> Show
        assert_eq!(
            decide_toggle_action(false, false, false, false, false, false, true),
            ToggleDecision::Show
        );
        // 2. Normal open Cursor/Sidebar -> Hide
        assert_eq!(
            decide_toggle_action(false, true, true, false, false, false, true),
            ToggleDecision::Hide
        );
        // 3. Normal open Centered above foreground -> MinimizeCentered
        assert_eq!(
            decide_toggle_action(true, true, true, false, false, false, true),
            ToggleDecision::MinimizeCentered
        );
        // 4. Open Centered buried behind another app -> Show (bring to front)
        assert_eq!(
            decide_toggle_action(true, true, true, false, false, false, false),
            ToggleDecision::Show
        );
        // 5. Minimized Centered -> Show (restore)
        assert_eq!(
            decide_toggle_action(true, true, true, true, false, false, true),
            ToggleDecision::Show
        );
        // 6. OS hid window (e.g. Win+D) while internal state_visible drifted true -> MUST Show (never stuck closed!)
        assert_eq!(
            decide_toggle_action(false, true, false, false, false, false, true),
            ToggleDecision::Show
        );
        // 7. Zombie visible window while internal state_visible drifted false -> MUST Hide (never stuck open!)
        assert_eq!(
            decide_toggle_action(false, false, true, false, false, false, true),
            ToggleDecision::Hide
        );
        // 8. Rapid Alt+V while fade-out animation is still running -> MUST Show (cancel close & reopen!)
        assert_eq!(
            decide_toggle_action(false, false, true, false, true, false, true),
            ToggleDecision::Show
        );
        // 9. Rapid Alt+V while fade-in animation is still running -> MUST Hide / MinimizeCentered!
        assert_eq!(
            decide_toggle_action(false, true, true, false, false, true, true),
            ToggleDecision::Hide
        );
        assert_eq!(
            decide_toggle_action(true, true, true, false, false, true, true),
            ToggleDecision::MinimizeCentered
        );
    }

    #[test]
    fn test_noactivate_kb_capture_prevents_desktop_delete_leak_and_preserves_pinned_typing() {
        // 1. Unpinned CopyBox open over Desktop (foreground = Desktop, NOT renaming):
        //    Ctrl+A, Delete, Shift+Delete, Ctrl+X, Ctrl+C, Ctrl+M, P MUST be captured so NONE leak to Desktop!
        assert!(eval_noactivate_kb_capture(b'A' as u16, true, false, false, false, false, false, false, false, true));
        assert!(eval_noactivate_kb_capture(VK_DELETE.0, false, false, false, false, false, false, false, false, true));
        assert!(eval_noactivate_kb_capture(VK_DELETE.0, false, false, true, false, false, false, false, false, true));
        assert!(eval_noactivate_kb_capture(b'X' as u16, true, false, false, false, false, false, false, false, true));
        assert!(eval_noactivate_kb_capture(b'C' as u16, true, false, false, false, false, false, false, false, true));
        assert!(eval_noactivate_kb_capture(b'M' as u16, true, false, false, false, false, false, false, false, true));
        assert!(eval_noactivate_kb_capture(b'P' as u16, false, false, false, false, false, false, false, false, true));

        // 2. Pinned CopyBox with cursor INSIDE CopyBox OR Multi-Select active:
        //    Ctrl+A & Delete / Shift+Delete MUST still be captured (never wipe Desktop icons!)
        assert!(eval_noactivate_kb_capture(b'A' as u16, true, false, false, false, true, true, false, false, false));
        assert!(eval_noactivate_kb_capture(VK_DELETE.0, false, false, false, false, true, true, false, false, false));
        assert!(eval_noactivate_kb_capture(VK_DELETE.0, false, false, true, false, true, false, true, false, false));
        assert!(eval_noactivate_kb_capture(b'A' as u16, true, false, false, false, true, false, true, false, false));

        // 3. Pinned CopyBox with cursor OUTSIDE CopyBox and Multi-Select OFF:
        //    ALL keys pass straight through to the user's external app (Word/VS Code/Browser)!
        assert!(!eval_noactivate_kb_capture(b'A' as u16, true, false, false, false, true, false, false, false, false));
        assert!(!eval_noactivate_kb_capture(VK_DELETE.0, false, false, false, false, true, false, false, false, false));
        assert!(!eval_noactivate_kb_capture(b'C' as u16, true, false, false, false, true, false, false, false, false));
        assert!(!eval_noactivate_kb_capture(VK_RETURN.0, false, false, false, false, true, false, false, false, false));
        assert!(!eval_noactivate_kb_capture(b'P' as u16, false, false, false, false, true, false, false, false, false));

        // 4. External batch global hotkey (Ctrl+Alt+C) is NEVER swallowed
        assert!(!eval_noactivate_kb_capture(b'C' as u16, true, true, false, false, false, true, true, false, true));

        // 5. Explorer F2 rename protection: F2 NEVER hijacks Explorer rename & steals focus when cursor is outside CopyBox!
        assert!(!eval_noactivate_kb_capture(VK_F2.0, false, false, false, false, false, false, false, false, true));
        assert!(eval_noactivate_kb_capture(VK_F2.0, false, false, false, false, false, true, false, false, true));

        // 6. Active Explorer inline file-rename with cursor outside CopyBox:
        //    - Destructive/focus-stealing keys (F2, P, Ctrl+A, Delete, Ctrl+C, Ctrl+X) ALWAYS pass to Explorer!
        //    - When opened by mouse hover (from_hotkey=false), Enter, 1~9 & Ctrl+F also pass to Explorer!
        //    - When opened by Alt+V hotkey (from_hotkey=true), Enter / 1~9 / Esc / Up-Down / Ctrl+F (focus-preserving search!) work safely!
        assert!(!eval_noactivate_kb_capture(VK_F2.0, false, false, false, false, false, false, false, true, true));
        assert!(!eval_noactivate_kb_capture(b'F' as u16, true, false, false, false, false, false, false, true, false));
        assert!(eval_noactivate_kb_capture(b'F' as u16, true, false, false, false, false, false, false, true, true));
        assert!(!eval_noactivate_kb_capture(b'P' as u16, false, false, false, false, false, false, false, true, true));
        assert!(!eval_noactivate_kb_capture(b'A' as u16, true, false, false, false, false, false, false, true, true));
        assert!(!eval_noactivate_kb_capture(VK_DELETE.0, false, false, false, false, false, false, false, true, true));
        assert!(!eval_noactivate_kb_capture(b'1' as u16, false, false, false, false, false, false, false, true, false));
        assert!(!eval_noactivate_kb_capture(VK_RETURN.0, false, false, false, false, false, false, false, true, false));
        assert!(eval_noactivate_kb_capture(b'1' as u16, false, false, false, false, false, false, false, true, true));
        assert!(eval_noactivate_kb_capture(VK_RETURN.0, false, false, false, false, false, false, false, true, true));
        assert!(eval_noactivate_kb_capture(VK_ESCAPE.0, false, false, false, false, false, false, false, true, true));
    }

    #[test]
    fn test_registered_alt_hotkey_mask_suppresses_excel_keytips() {
        let mask_sent = AtomicBool::new(false);
        let alt_mod = 1u32 << 1; // bit1 = alt
        let ctrl_mod = 1u32 << 0; // bit0 = ctrl
        let v_vk = b'V' as u16;

        // 1. Registered Alt+V keydown injects 0xE8 mask immediately while Alt is still down
        assert!(eval_registered_alt_hotkey_mask(
            WM_SYSKEYDOWN,
            v_vk,
            false,
            alt_mod,
            alt_mod,
            v_vk,
            &mask_sent,
        ));
        assert!(mask_sent.load(Ordering::SeqCst));

        // 2. Releasing Alt resets mask_sent cleanly without re-injecting
        assert!(!eval_registered_alt_hotkey_mask(
            WM_SYSKEYUP,
            VK_LMENU.0,
            false,
            0,
            alt_mod,
            v_vk,
            &mask_sent,
        ));
        assert!(!mask_sent.load(Ordering::SeqCst));

        // 3. Synthetic/injected events and non-Alt/Win hotkeys (e.g. Ctrl+V) NEVER mask
        assert!(!eval_registered_alt_hotkey_mask(
            WM_SYSKEYDOWN,
            v_vk,
            true,
            alt_mod,
            alt_mod,
            v_vk,
            &mask_sent,
        ));
        assert!(!eval_registered_alt_hotkey_mask(
            WM_KEYDOWN,
            v_vk,
            false,
            ctrl_mod,
            ctrl_mod,
            v_vk,
            &mask_sent,
        ));
        // 4. Wrong modifier combo (e.g. Ctrl+Alt+V when hotkey is Alt+V) NEVER masks
        assert!(!eval_registered_alt_hotkey_mask(
            WM_SYSKEYDOWN,
            v_vk,
            false,
            ctrl_mod | alt_mod,
            alt_mod,
            v_vk,
            &mask_sent,
        ));
    }

    #[test]
    fn test_hold_ctrl_alt_tap_v_queue_next_state_machine() {
        let swallow_up = AtomicBool::new(false);
        let ctrl_alt = (1u32 << 0) | (1u32 << 1);
        let v_vk = b'V' as u16;

        // 1. Tap #1: both physical & OS logical Ctrl+Alt are held -> PassThrough to RegisterHotKey (no duplicate!)
        assert_eq!(
            eval_hold_queue_next_hook(
                WM_SYSKEYDOWN,
                v_vk,
                false,
                true,
                ctrl_alt,
                ctrl_alt,
                ctrl_alt,
                v_vk,
                &swallow_up
            ),
            HoldQueueNextDecision::PassThrough
        );

        // 2. Tap #2 while STILL holding physical Ctrl+Alt after synthetic Ctrl+V cleared OS logical mods (os_mods == 0):
        //    MUST swallow V-down & trigger PasteNextQueue directly (never types literal 'v'!)
        assert_eq!(
            eval_hold_queue_next_hook(
                WM_KEYDOWN,
                v_vk,
                false,
                true,
                ctrl_alt,
                0,
                ctrl_alt,
                v_vk,
                &swallow_up
            ),
            HoldQueueNextDecision::SwallowAndTrigger
        );
        // Key-repeat while V stays down -> SwallowOnly
        assert_eq!(
            eval_hold_queue_next_hook(
                WM_KEYDOWN,
                v_vk,
                false,
                true,
                ctrl_alt,
                0,
                ctrl_alt,
                v_vk,
                &swallow_up
            ),
            HoldQueueNextDecision::SwallowOnly
        );
        // Matching V-up -> SwallowOnly & resets flag
        assert_eq!(
            eval_hold_queue_next_hook(
                WM_KEYUP,
                v_vk,
                false,
                true,
                ctrl_alt,
                0,
                ctrl_alt,
                v_vk,
                &swallow_up
            ),
            HoldQueueNextDecision::SwallowOnly
        );

        // 3. When queue is empty (queue_active == false) -> ALWAYS PassThrough!
        assert_eq!(
            eval_hold_queue_next_hook(
                WM_KEYDOWN,
                v_vk,
                false,
                false,
                ctrl_alt,
                0,
                ctrl_alt,
                v_vk,
                &swallow_up
            ),
            HoldQueueNextDecision::PassThrough
        );
    }

    #[test]
    fn test_edge_rearm_hysteresis_prevents_pop_hide_pop_bounce() {
        let mut suppressed = true;
        // Parked on right edge [1915..1920] after hiding -> stays suppressed forever (no bounce loop!)
        assert!(!eval_edge_rearm_hysteresis(&mut suppressed, 1919, 0, 1920, 16));
        assert!(suppressed);
        assert!(!eval_edge_rearm_hysteresis(&mut suppressed, 1904, 0, 1920, 16));
        assert!(suppressed);
        // Parked on left edge [0..16] -> still suppressed
        assert!(!eval_edge_rearm_hysteresis(&mut suppressed, 10, 0, 1920, 16));
        assert!(suppressed);
        // Moves > 16px inward -> cleanly re-arms edge wake!
        assert!(eval_edge_rearm_hysteresis(&mut suppressed, 1850, 0, 1920, 16));
        assert!(!suppressed);
        // Once re-armed, returning to the right edge triggers immediately
        assert!(eval_edge_rearm_hysteresis(&mut suppressed, 1919, 0, 1920, 16));
        assert!(!suppressed);
    }

    #[test]
    fn test_sidebar_vertical_span_alignment_bounds() {
        let wr = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        assert_eq!(compute_sidebar_vertical_span(wr, 100, "Center"), (0, 1040));
        let (y_top, h50) = compute_sidebar_vertical_span(wr, 50, "Top");
        let (y_mid, _) = compute_sidebar_vertical_span(wr, 50, "Center");
        let (y_bot, _) = compute_sidebar_vertical_span(wr, 50, "Bottom");
        assert_eq!(h50, 520);
        assert_eq!(y_top, 0);
        assert_eq!(y_mid, 260);
        assert_eq!(y_bot, 520);
    }

    #[test]
    fn test_tray_icon_visibility_policy_and_anti_lockout_fallback() {
        assert_eq!(resolve_tray_icon_visibility(true, true), (true, false));
        assert_eq!(resolve_tray_icon_visibility(true, false), (true, false));
        assert_eq!(resolve_tray_icon_visibility(false, true), (false, false));
        // Anti-lockout safety: if user hid tray icon but NO wake path is active, auto-restore!
        assert_eq!(resolve_tray_icon_visibility(false, false), (true, true));

        // Issue #38: HideWhenForeground hides tray icon while foreground/active and shows it in background
        assert_eq!(
            resolve_tray_icon_visibility_for_mode("HideWhenForeground", true, true),
            (false, false)
        );
        assert_eq!(
            resolve_tray_icon_visibility_for_mode("HideWhenForeground", true, false),
            (false, false)
        );
        assert_eq!(
            resolve_tray_icon_visibility_for_mode("HideWhenForeground", false, true),
            (true, false)
        );
        assert_eq!(
            resolve_tray_icon_visibility_for_mode("HideWhenForeground", false, false),
            (true, false)
        );
        assert_eq!(
            resolve_tray_icon_visibility_for_mode("Always", true, false),
            (true, false)
        );
        assert_eq!(
            resolve_tray_icon_visibility_for_mode("Hide", false, false),
            (true, true)
        );
        assert_eq!(
            resolve_tray_icon_visibility_for_mode("Hide", false, true),
            (false, false)
        );

        // Foreground detector matrix for Issue #38:
        // 1. Hidden or minimized -> background (show tray)
        assert!(!is_window_foreground_for_tray(false, false, true, true, true, true));
        // 2. Animating to hide -> background immediately (show tray)
        assert!(!is_window_foreground_for_tray(true, true, true, true, true, true));
        // 3. Actively focused (self or owned popup) -> foreground (hide tray)
        assert!(is_window_foreground_for_tray(true, false, true, false, false, false));
        // 4. Topmost visible (Sidebar / Cursor / Pinned) unobstructed -> foreground (hide tray)
        assert!(is_window_foreground_for_tray(true, false, false, true, true, false));
        // 5. Topmost visible but covered by higher external topmost window -> background (show tray)
        assert!(!is_window_foreground_for_tray(true, false, false, true, false, true));
        // 6. Unpinned Centered opened above foreground -> foreground (hide tray)
        assert!(is_window_foreground_for_tray(true, false, false, false, true, true));
        // 7. Unpinned Centered lost focus (WA_INACTIVE cleared host_above_foreground) -> background (show tray)
        assert!(!is_window_foreground_for_tray(true, false, false, false, true, false));
        // 8. Unpinned Centered occluded by another window -> background (show tray)
        assert!(!is_window_foreground_for_tray(true, false, false, false, false, true));
    }

    #[test]
    fn test_noactivate_search_capture_and_vk_char_mapping() {
        // 1. Letter casing honors Shift ^ CapsLock
        assert_eq!(vk_to_noactivate_search_char(b'A' as u16, false, false), Some('a'));
        assert_eq!(vk_to_noactivate_search_char(b'A' as u16, true, false), Some('A'));
        assert_eq!(vk_to_noactivate_search_char(b'A' as u16, false, true), Some('A'));
        assert_eq!(vk_to_noactivate_search_char(b'A' as u16, true, true), Some('a'));

        // 2. Digits & search-syntax symbols (@app, #tag, /regex/, -_.:) ignore CapsLock
        assert_eq!(vk_to_noactivate_search_char(b'2' as u16, false, true), Some('2'));
        assert_eq!(vk_to_noactivate_search_char(b'2' as u16, true, false), Some('@'));
        assert_eq!(vk_to_noactivate_search_char(b'3' as u16, true, false), Some('#'));
        assert_eq!(vk_to_noactivate_search_char(0xBF, false, false), Some('/'));
        assert_eq!(vk_to_noactivate_search_char(0xBD, false, false), Some('-'));
        assert_eq!(vk_to_noactivate_search_char(0xBD, true, false), Some('_'));
        assert_eq!(vk_to_noactivate_search_char(0xBA, true, false), Some(':'));
        assert_eq!(vk_to_noactivate_search_char(0x20, false, false), Some(' '));
        assert_eq!(vk_to_noactivate_search_char(0x65, false, false), Some('5'));

        // 3. Printable typing, editing, navigation, Enter/Shift+Enter, Esc, Ctrl+A/C/X/V/F MUST be captured
        assert!(eval_noactivate_search_key_capture(b'H' as u16, false, false, false, false));
        assert!(eval_noactivate_search_key_capture(b'2' as u16, false, false, true, false)); // '@'
        assert!(eval_noactivate_search_key_capture(b'3' as u16, false, false, true, false)); // '#'
        assert!(eval_noactivate_search_key_capture(0xBF, false, false, false, false)); // '/'
        assert!(eval_noactivate_search_key_capture(VK_BACK.0, false, false, false, false));
        assert!(eval_noactivate_search_key_capture(VK_DELETE.0, false, false, false, false));
        assert!(eval_noactivate_search_key_capture(VK_LEFT.0, false, false, true, false));
        assert!(eval_noactivate_search_key_capture(VK_RIGHT.0, false, false, false, false));
        assert!(eval_noactivate_search_key_capture(VK_HOME.0, false, false, true, false));
        assert!(eval_noactivate_search_key_capture(VK_END.0, false, false, false, false));
        assert!(eval_noactivate_search_key_capture(VK_UP.0, false, false, false, false));
        assert!(eval_noactivate_search_key_capture(VK_DOWN.0, false, false, false, false));
        assert!(eval_noactivate_search_key_capture(VK_RETURN.0, false, false, false, false));
        assert!(eval_noactivate_search_key_capture(VK_RETURN.0, false, false, true, false)); // Shift+Enter plain paste
        assert!(eval_noactivate_search_key_capture(VK_ESCAPE.0, false, false, false, false));
        assert!(eval_noactivate_search_key_capture(b'A' as u16, true, false, false, false));
        assert!(eval_noactivate_search_key_capture(b'C' as u16, true, false, false, false));
        assert!(eval_noactivate_search_key_capture(b'X' as u16, true, false, false, false));
        assert!(eval_noactivate_search_key_capture(b'V' as u16, true, false, false, false));
        assert!(eval_noactivate_search_key_capture(b'F' as u16, true, false, false, false));

        // 4. Modifier/lock keys, F1..F24, Alt+*, Win+*, Ctrl+Alt+*, Ctrl+Shift+* MUST NEVER be captured!
        assert!(!eval_noactivate_search_key_capture(VK_LSHIFT.0, false, false, true, false));
        assert!(!eval_noactivate_search_key_capture(VK_LCONTROL.0, true, false, false, false));
        assert!(!eval_noactivate_search_key_capture(VK_LMENU.0, false, true, false, false));
        assert!(!eval_noactivate_search_key_capture(VK_LWIN.0, false, false, false, true));
        assert!(!eval_noactivate_search_key_capture(VK_CAPITAL.0, false, false, false, false));
        assert!(!eval_noactivate_search_key_capture(VK_F2.0, false, false, false, false));
        assert!(!eval_noactivate_search_key_capture(b'V' as u16, false, true, false, false)); // Alt+V
        assert!(!eval_noactivate_search_key_capture(b'V' as u16, false, false, false, true)); // Win+V
        assert!(!eval_noactivate_search_key_capture(b'C' as u16, true, true, false, false)); // Ctrl+Alt+C
        assert!(!eval_noactivate_search_key_capture(b'V' as u16, true, true, false, false)); // Ctrl+Alt+V
        assert!(!eval_noactivate_search_key_capture(b'V' as u16, true, false, true, false)); // Ctrl+Shift+V
        assert!(!eval_noactivate_search_key_capture(VK_TAB.0, false, true, false, false)); // Alt+Tab

        // 5. Paired KEYUP swallow bitmap records and consumes each VK cleanly once
        assert!(!take_search_swallowed_vk(b'Q' as u16));
        mark_search_swallowed_vk(b'Q' as u16);
        assert!(take_search_swallowed_vk(b'Q' as u16));
        assert!(!take_search_swallowed_vk(b'Q' as u16));
        assert!(!take_search_swallowed_vk(300));
    }

    #[test]
    fn test_centered_fg_switch_dismiss_state_machine() {
        let self_h = 0x1000isize;
        let app_a = 0x2000isize;
        let explorer_b = 0x3000isize;
        let taskbar = 0x4000isize;

        // 1. Opened over App A (WS_EX_NOACTIVATE): staying on App A, activating self, or clicking Taskbar NEVER dismisses!
        assert!(!eval_centered_fg_switch_should_dismiss(app_a, app_a, self_h, false, false));
        assert!(!eval_centered_fg_switch_should_dismiss(app_a, self_h, self_h, false, true));
        assert!(!eval_centered_fg_switch_should_dismiss(app_a, taskbar, self_h, true, false));
        assert!(!eval_centered_fg_switch_should_dismiss(app_a, 0, self_h, false, false));

        // 2. Switching to a different external app (e.g. File Explorer launched via Taskbar / Win+E / Alt+Tab) -> MUST dismiss!
        assert!(eval_centered_fg_switch_should_dismiss(app_a, explorer_b, self_h, false, false));

        // 3. CopyBox itself was activated (e.g. user focused Search or restored from Taskbar), then switched to ANY external app -> MUST dismiss!
        assert!(eval_centered_fg_switch_should_dismiss(self_h, app_a, self_h, false, false));
        assert!(eval_centered_fg_switch_should_dismiss(self_h, explorer_b, self_h, false, false));
        assert!(!eval_centered_fg_switch_should_dismiss(self_h, self_h, self_h, false, true));
        assert!(!eval_centered_fg_switch_should_dismiss(self_h, taskbar, self_h, true, false));

        // 4. Opened while Taskbar held focus (initial_fg == 0), then a real external app opens -> MUST dismiss!
        assert!(eval_centered_fg_switch_should_dismiss(0, explorer_b, self_h, false, false));
        assert!(!eval_centered_fg_switch_should_dismiss(0, taskbar, self_h, true, false));
    }

    #[test]
    fn test_v511_noactivate_extended_keys_and_hidpi_sidebar_span() {
        // S (PinScreen), Ctrl+Z (Undo), PageUp/PageDown/Home/End work in unpinned no-activate mode
        assert!(eval_noactivate_kb_capture(b'S' as u16, false, false, false, false, false, false, false, false, true));
        assert!(eval_noactivate_kb_capture(b'Z' as u16, true, false, false, false, false, false, false, false, true));
        assert!(eval_noactivate_kb_capture(VK_NEXT.0, false, false, false, false, false, false, false, false, true));
        assert!(eval_noactivate_kb_capture(VK_PRIOR.0, false, false, false, false, false, false, false, false, true));
        assert!(eval_noactivate_kb_capture(VK_HOME.0, false, false, false, false, false, false, false, false, true));
        assert!(eval_noactivate_kb_capture(VK_END.0, false, false, false, false, false, false, false, false, true));

        // Still NEVER hijacked when pinned with cursor outside, OR during external Explorer F2 rename
        assert!(!eval_noactivate_kb_capture(b'S' as u16, false, false, false, false, true, false, false, false, false));
        assert!(!eval_noactivate_kb_capture(b'Z' as u16, true, false, false, false, true, false, false, false, false));
        assert!(!eval_noactivate_kb_capture(b'S' as u16, false, false, false, false, false, false, false, true, true));
        assert!(!eval_noactivate_kb_capture(b'Z' as u16, true, false, false, false, false, false, false, true, true));

        // HiDPI sidebar vertical span scales minimum height (320 * dpi_scale) and clamps safely to work_h
        let wr_1080 = RECT { left: 0, top: 0, right: 1920, bottom: 1040 };
        let (_, h_2x) = compute_sidebar_vertical_span_dpi(wr_1080, 45, "Center", 2.0);
        assert_eq!(h_2x, 640);
        let wr_small = RECT { left: 0, top: 0, right: 1024, bottom: 500 };
        let (y_sm, h_sm) = compute_sidebar_vertical_span_dpi(wr_small, 45, "Top", 2.0);
        assert_eq!(y_sm, 0);
        assert_eq!(h_sm, 500);
    }

    #[test]
    fn test_border_resize_scale_pct_edges_corners_and_clamping() {
        let base = RECT {
            left: 100,
            top: 100,
            right: 500, // 400px wide
            bottom: 600, // 500px tall
        };
        // Zero movement -> identical percentage
        assert_eq!(compute_border_resize_scale_pct(HTRIGHT, base, base, 100), 100);
        assert_eq!(compute_border_resize_scale_pct(HTBOTTOMRIGHT, base, base, 115), 115);

        // Horizontal edge grow +25% (400 -> 500px) => 100% -> 125%
        let wider = RECT { right: 600, ..base };
        assert_eq!(compute_border_resize_scale_pct(HTRIGHT, base, wider, 100), 125);
        assert_eq!(compute_border_resize_scale_pct(HTLEFT, base, wider, 100), 125);

        // Vertical edge shrink -10% (500 -> 450px) => 100% -> 90%
        let shorter = RECT { bottom: 550, ..base };
        assert_eq!(compute_border_resize_scale_pct(HTBOTTOM, base, shorter, 100), 90);
        assert_eq!(compute_border_resize_scale_pct(HTTOP, base, shorter, 100), 90);

        // Corner drag uses geometric mean: +21% both axes => 121%
        let corner_grow = RECT {
            left: 100,
            top: 100,
            right: 584,  // 484 = 400 * 1.21
            bottom: 705, // 605 = 500 * 1.21
        };
        assert_eq!(
            compute_border_resize_scale_pct(HTBOTTOMRIGHT, base, corner_grow, 100),
            121
        );

        // Hard clamp to 85..=140
        let huge = RECT {
            left: 100,
            top: 100,
            right: 1100,
            bottom: 1200,
        };
        assert_eq!(compute_border_resize_scale_pct(HTBOTTOMRIGHT, base, huge, 100), 140);
        let tiny = RECT {
            left: 100,
            top: 100,
            right: 260,
            bottom: 300,
        };
        assert_eq!(compute_border_resize_scale_pct(HTBOTTOMRIGHT, base, tiny, 100), 85);
    }

    #[test]
    fn test_in_window_shrink_click_latched_never_triggers_outside_dismiss() {
        // 1. User clicks Normal->Minimal inside wide window: WM_LBUTTONDOWN + reposition_visible_window_live
        //    latch prev_mouse_down = true and refresh shown_at (elapsed = 15ms).
        //    Even while the mouse button stays held down and cursor is now outside the shrunken window,
        //    poll_click_outside MUST NOT fire (even after >120ms if button is still held)!
        let mut prev_down = true;
        assert!(!eval_outside_click_poll_trigger(true, &mut prev_down, 15));
        assert!(prev_down);
        assert!(!eval_outside_click_poll_trigger(true, &mut prev_down, 300));
        assert!(prev_down);

        // 2. User releases mouse button -> prev_down clears to false without triggering dismiss.
        assert!(!eval_outside_click_poll_trigger(false, &mut prev_down, 350));
        assert!(!prev_down);

        // 3. Subsequent deliberate new click outside after grace period -> cleanly triggers dismiss!
        assert!(eval_outside_click_poll_trigger(true, &mut prev_down, 500));
        assert!(prev_down);

        // 4. Fresh press during <120ms morph/open grace period is also ignored cleanly.
        prev_down = false;
        assert!(!eval_outside_click_poll_trigger(true, &mut prev_down, 40));
        assert!(prev_down);
    }

    #[test]
    fn test_double_tap_wake_state_machine_vv_ctrl_alt_and_guards() {
        let fg_a: isize = 0x1001;
        let fg_b: isize = 0x2002;

        // --- 1. DoubleV normal tap: 1st V release triggers async PrecheckVv, 2nd V swallows Down + paired Up ---
        let mut st = DoubleTapState::new();
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleV, 300, WM_KEYDOWN, VK_V.0, false, false, false, false, false, fg_a, false, 100),
            DoubleTapDecision::PassThrough
        );
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleV, 300, WM_KEYUP, VK_V.0, false, false, false, false, false, fg_a, false, 160),
            DoubleTapDecision::PrecheckVv
        );
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleV, 300, WM_KEYDOWN, VK_V.0, false, false, false, false, false, fg_a, false, 290),
            DoubleTapDecision::TriggerSwallow
        );
        // Hardware repeat on held 2nd V & paired KeyUp are cleanly swallowed
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleV, 300, WM_KEYDOWN, VK_V.0, false, false, false, false, false, fg_a, false, 310),
            DoubleTapDecision::SwallowOnly
        );
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleV, 300, WM_KEYUP, VK_V.0, false, false, false, false, false, fg_a, false, 340),
            DoubleTapDecision::SwallowOnly
        );

        // --- 2. DoubleV mid-word protection: typing "savvy" NEVER false-triggers! ---
        st.reset();
        for (i, vk) in [b'S' as u16, b'A' as u16, VK_V.0, VK_V.0, b'Y' as u16]
            .into_iter()
            .enumerate()
        {
            let t = 1000 + (i as u64) * 90;
            assert_eq!(
                st.feed_key(DoubleTapWakeMode::DoubleV, 300, WM_KEYDOWN, vk, false, false, false, false, false, fg_a, false, t),
                DoubleTapDecision::PassThrough,
                "mid-word 'savvy' must never trigger at idx {i}"
            );
            assert_eq!(
                st.feed_key(DoubleTapWakeMode::DoubleV, 300, WM_KEYUP, vk, false, false, false, false, false, fg_a, false, t + 40),
                DoubleTapDecision::PassThrough
            );
        }

        // After Chinese IME candidate selection via digit '1' (or Space), VV immediately works!
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleV, 300, WM_KEYDOWN, b'1' as u16, false, false, false, false, false, fg_a, false, 1520),
            DoubleTapDecision::PassThrough
        );
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleV, 300, WM_KEYDOWN, VK_V.0, false, false, false, false, false, fg_a, false, 1580),
            DoubleTapDecision::PassThrough
        );
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleV, 300, WM_KEYUP, VK_V.0, false, false, false, false, false, fg_a, false, 1630),
            DoubleTapDecision::PrecheckVv
        );
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleV, 300, WM_KEYDOWN, VK_V.0, false, false, false, false, false, fg_a, false, 1750),
            DoubleTapDecision::TriggerSwallow
        );
        // Orphaned swallow_v_up expires safely after 600ms even if KeyUp was lost (UAC/lock screen)!
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleV, 300, WM_KEYDOWN, VK_V.0, false, false, false, false, false, fg_a, false, 2450),
            DoubleTapDecision::PassThrough
        );

        // --- 3. DoubleV CapsLock ("VVIP"), long-press auto-repeat, visible CopyBox NEVER trigger ---
        st.reset();
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleV, 300, WM_KEYDOWN, VK_V.0, false, false, false, false, true, fg_a, false, 2600),
            DoubleTapDecision::PassThrough
        );
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleV, 300, WM_KEYUP, VK_V.0, false, false, false, false, true, fg_a, false, 2650),
            DoubleTapDecision::PassThrough
        );
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleV, 300, WM_KEYDOWN, VK_V.0, false, false, false, false, true, fg_a, false, 2740),
            DoubleTapDecision::PassThrough
        );

        st.reset();
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleV, 300, WM_KEYDOWN, VK_V.0, false, false, false, false, false, fg_a, false, 3000),
            DoubleTapDecision::PassThrough
        );
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleV, 300, WM_KEYDOWN, VK_V.0, false, false, false, false, false, fg_a, false, 3260),
            DoubleTapDecision::PassThrough
        );
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleV, 300, WM_KEYUP, VK_V.0, false, false, false, false, false, fg_a, false, 3320),
            DoubleTapDecision::PassThrough
        );

        // CopyBox visible -> typing VV in search bar NEVER triggers
        st.reset();
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleV, 300, WM_KEYDOWN, VK_V.0, false, false, false, false, false, fg_a, true, 3500),
            DoubleTapDecision::PassThrough
        );
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleV, 300, WM_KEYUP, VK_V.0, false, false, false, false, false, fg_a, true, 3540),
            DoubleTapDecision::PassThrough
        );
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleV, 300, WM_KEYDOWN, VK_V.0, false, false, false, false, false, fg_a, true, 3620),
            DoubleTapDecision::PassThrough
        );

        // --- 4. DoubleCtrl pure same-side double-tap triggers; Ctrl+C/V and Left+Right mismatch NEVER trigger ---
        st.reset();
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleCtrl, 300, WM_KEYDOWN, VK_LCONTROL.0, true, false, false, false, false, fg_a, false, 4000),
            DoubleTapDecision::PassThrough
        );
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleCtrl, 300, WM_KEYUP, VK_LCONTROL.0, false, false, false, false, false, fg_a, false, 4060),
            DoubleTapDecision::PassThrough
        );
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleCtrl, 300, WM_KEYDOWN, VK_LCONTROL.0, true, false, false, false, false, fg_a, false, 4180),
            DoubleTapDecision::PassThrough
        );
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleCtrl, 300, WM_KEYUP, VK_LCONTROL.0, false, false, false, false, false, fg_a, false, 4240),
            DoubleTapDecision::TriggerPass
        );

        // Left Ctrl then Right Ctrl -> NOT a same-side double-tap
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleCtrl, 300, WM_KEYDOWN, VK_LCONTROL.0, true, false, false, false, false, fg_a, false, 4500),
            DoubleTapDecision::PassThrough
        );
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleCtrl, 300, WM_KEYUP, VK_LCONTROL.0, false, false, false, false, false, fg_a, false, 4550),
            DoubleTapDecision::PassThrough
        );
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleCtrl, 300, WM_KEYDOWN, VK_RCONTROL.0, true, false, false, false, false, fg_a, false, 4630),
            DoubleTapDecision::PassThrough
        );
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleCtrl, 300, WM_KEYUP, VK_RCONTROL.0, false, false, false, false, false, fg_a, false, 4680),
            DoubleTapDecision::PassThrough
        );

        // Ctrl+C then Ctrl+V rapidly -> MUST NOT trigger DoubleCtrl!
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleCtrl, 300, WM_KEYDOWN, VK_LCONTROL.0, true, false, false, false, false, fg_a, false, 5000),
            DoubleTapDecision::PassThrough
        );
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleCtrl, 300, WM_KEYDOWN, b'C' as u16, true, false, false, false, false, fg_a, false, 5030),
            DoubleTapDecision::PassThrough
        );
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleCtrl, 300, WM_KEYUP, b'C' as u16, true, false, false, false, false, fg_a, false, 5060),
            DoubleTapDecision::PassThrough
        );
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleCtrl, 300, WM_KEYUP, VK_LCONTROL.0, false, false, false, false, false, fg_a, false, 5080),
            DoubleTapDecision::PassThrough
        );
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleCtrl, 300, WM_KEYDOWN, VK_LCONTROL.0, true, false, false, false, false, fg_a, false, 5150),
            DoubleTapDecision::PassThrough
        );
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleCtrl, 300, WM_KEYDOWN, VK_V.0, true, false, false, false, false, fg_a, false, 5180),
            DoubleTapDecision::PassThrough
        );
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleCtrl, 300, WM_KEYUP, VK_V.0, true, false, false, false, false, fg_a, false, 5210),
            DoubleTapDecision::PassThrough
        );
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleCtrl, 300, WM_KEYUP, VK_LCONTROL.0, false, false, false, false, false, fg_a, false, 5230),
            DoubleTapDecision::PassThrough
        );

        // --- 5. DoubleAlt emits MaskAlt on 2nd Alt DOWN (before release!) and TriggerPass on 2nd Up ---
        st.reset();
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleAlt, 300, WM_SYSKEYDOWN, VK_LMENU.0, false, true, false, false, false, fg_a, false, 6000),
            DoubleTapDecision::PassThrough
        );
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleAlt, 300, WM_KEYUP, VK_LMENU.0, false, false, false, false, false, fg_a, false, 6070),
            DoubleTapDecision::PassThrough
        );
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleAlt, 300, WM_SYSKEYDOWN, VK_LMENU.0, false, true, false, false, false, fg_a, false, 6220),
            DoubleTapDecision::MaskAlt
        );
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleAlt, 300, WM_KEYUP, VK_LMENU.0, false, false, false, false, false, fg_a, false, 6290),
            DoubleTapDecision::TriggerPass
        );

        // Window switch (fg_a -> fg_b) does NOT trigger!
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleAlt, 300, WM_SYSKEYDOWN, VK_LMENU.0, false, true, false, false, false, fg_a, false, 7000),
            DoubleTapDecision::PassThrough
        );
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleAlt, 300, WM_KEYUP, VK_LMENU.0, false, false, false, false, false, fg_a, false, 7050),
            DoubleTapDecision::PassThrough
        );
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleAlt, 300, WM_SYSKEYDOWN, VK_LMENU.0, false, true, false, false, false, fg_b, false, 7150),
            DoubleTapDecision::PassThrough
        );
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleAlt, 300, WM_KEYUP, VK_LMENU.0, false, false, false, false, false, fg_b, false, 7200),
            DoubleTapDecision::PassThrough
        );

        // --- 6. Shell / File Dialog VV leading-Backspace safety classifier ---
        use copybox_win::window_fx::is_shell_or_dialog_text_input_chain;
        assert!(is_shell_or_dialog_text_input_chain("CabinetWClass", "Edit", &["Address Band Root"]));
        assert!(is_shell_or_dialog_text_input_chain("CabinetWClass", "Windows.UI.Input.InputSite.WindowClass", &["Microsoft.UI.Content.DesktopChildSiteBridge"]));
        assert!(is_shell_or_dialog_text_input_chain("#32770", "Edit", &["ComboBox", "ComboBoxEx32"]));
        assert!(!is_shell_or_dialog_text_input_chain("CabinetWClass", "DirectUIHWND", &["SHELLDLL_DefView"]));
        assert!(!is_shell_or_dialog_text_input_chain("#32770", "DirectUIHWND", &["SHELLDLL_DefView"]));
        assert!(!is_shell_or_dialog_text_input_chain("Progman", "SysListView32", &["SHELLDLL_DefView"]));
    }

    #[test]
    fn test_topmost_reassert_anti_fight_and_overlay_filter() {
        let self_h: isize = 0x1000;
        let keepass_h: isize = 0x2000;
        let other_h: isize = 0x3000;
        let mut last_fg: isize = 0;
        let mut count: u8 = 0;

        // 1. Uncovered external switch -> never calls SetWindowPos
        assert_eq!(
            eval_topmost_reassert_needed(
                keepass_h, self_h, false, false, false, &mut last_fg, &mut count, 999
            ),
            TopmostGuardAction::None
        );
        assert_eq!(last_fg, keepass_h);
        assert_eq!(count, 0);

        // 2. Covered by newly shown topmost dialog (e.g. KeePass master password dialog) -> 1st reassert immediately
        assert_eq!(
            eval_topmost_reassert_needed(
                keepass_h, self_h, false, false, true, &mut last_fg, &mut count, 10
            ),
            TopmostGuardAction::Reassert
        );
        assert_eq!(count, 1);

        // 3. Within <150ms -> debounced (no flicker spam)
        assert_eq!(
            eval_topmost_reassert_needed(
                keepass_h, self_h, false, false, true, &mut last_fg, &mut count, 80
            ),
            TopmostGuardAction::None
        );
        assert_eq!(count, 1);

        // 4. >=150ms later & still covered (WinForms async TopMost re-promote) -> 2nd & final reassert
        assert_eq!(
            eval_topmost_reassert_needed(
                keepass_h, self_h, false, false, true, &mut last_fg, &mut count, 160
            ),
            TopmostGuardAction::Reassert
        );
        assert_eq!(count, 2);

        // 5. Further ticks even after 500ms (e.g. elevated UIPI window) -> MUST stop (anti-fight!)
        assert_eq!(
            eval_topmost_reassert_needed(
                keepass_h, self_h, false, false, true, &mut last_fg, &mut count, 500
            ),
            TopmostGuardAction::None
        );
        assert_eq!(count, 2);

        // 6. Taskbar & null HWND are ignored without wiping cap
        assert_eq!(
            eval_topmost_reassert_needed(
                0x9999, self_h, false, true, true, &mut last_fg, &mut count, 500
            ),
            TopmostGuardAction::None
        );
        assert_eq!(
            eval_topmost_reassert_needed(
                0, self_h, false, false, true, &mut last_fg, &mut count, 500
            ),
            TopmostGuardAction::None
        );

        // 7. Switching to self re-arms so returning to KeePass re-evaluates cleanly
        assert_eq!(
            eval_topmost_reassert_needed(
                self_h, self_h, true, false, true, &mut last_fg, &mut count, 10
            ),
            TopmostGuardAction::None
        );
        assert_eq!(count, 0);
        assert_eq!(
            eval_topmost_reassert_needed(
                keepass_h, self_h, false, false, true, &mut last_fg, &mut count, 10
            ),
            TopmostGuardAction::Reassert
        );
        assert_eq!(count, 1);

        // 8. Switching to a different external window resets budget
        assert_eq!(
            eval_topmost_reassert_needed(
                other_h, self_h, false, false, true, &mut last_fg, &mut count, 10
            ),
            TopmostGuardAction::Reassert
        );
        assert_eq!(last_fg, other_h);
        assert_eq!(count, 1);

        // 9. System overlay class filter: ignores Taskbar / IME / Tooltips, never ignores KeePass / Win32 dialogs
        assert!(is_ignorable_system_overlay_class("Shell_TrayWnd"));
        assert!(is_ignorable_system_overlay_class("MSCTFIME UI"));
        assert!(is_ignorable_system_overlay_class("tooltips_class32"));
        assert!(!is_ignorable_system_overlay_class("WindowsForms10.Window.8.app.0.141b42a_r8_ad1"));
        assert!(!is_ignorable_system_overlay_class("#32770"));
        assert!(!is_ignorable_system_overlay_class("TaskManagerWindow"));
    }

    #[test]
    fn test_issue37_modal_and_settings_never_arm_noactivate_kb_hook() {
        // Main clipboard & snippets lists without any modal overlay MAY arm the no-activate kb guard
        assert!(should_arm_noactivate_kb_hook(
            false,
            ActiveOverlay::None,
            SidebarView::Clipboard,
            true
        ));
        assert!(should_arm_noactivate_kb_hook(
            false,
            ActiveOverlay::None,
            SidebarView::Snippets,
            false
        ));

        // Issue #37: While EditSnippet (or ANY other modal overlay) is open, switching to another
        // window MUST NEVER arm the low-level keyboard hook or hijack external shortcuts!
        for ov in [
            ActiveOverlay::EditSnippet,
            ActiveOverlay::EditCard,
            ActiveOverlay::RenameCard,
            ActiveOverlay::AddTag,
            ActiveOverlay::ManageCategories,
            ActiveOverlay::ManageToolbarButtons,
            ActiveOverlay::EditCategory,
            ActiveOverlay::UpdateAvailable,
            ActiveOverlay::CenteredSettings,
            ActiveOverlay::CenteredHotkeys,
        ] {
            assert!(
                !should_arm_noactivate_kb_hook(false, ov, SidebarView::Snippets, true),
                "overlay {:?} must never arm no-activate kb hook",
                ov
            );
            assert!(
                !should_arm_noactivate_kb_hook(false, ov, SidebarView::Clipboard, false),
                "overlay {:?} in wide mode must never arm no-activate kb hook",
                ov
            );
        }

        // Compact Settings / Hotkeys views & native modal dialogs also never arm the kb guard
        assert!(!should_arm_noactivate_kb_hook(
            false,
            ActiveOverlay::None,
            SidebarView::Settings,
            true
        ));
        assert!(!should_arm_noactivate_kb_hook(
            false,
            ActiveOverlay::None,
            SidebarView::Hotkeys,
            true
        ));
        assert!(!should_arm_noactivate_kb_hook(
            true,
            ActiveOverlay::None,
            SidebarView::Clipboard,
            true
        ));
    }

    #[test]
    fn test_sidebar_top_dock_geometry_hit_test_hysteresis_and_grid_cols() {
        let wr = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        // 1. Horizontal span at 100% fills work_rect; at 60% aligns Left / Center / Right cleanly
        assert_eq!(
            compute_sidebar_horizontal_span_dpi(wr, 100, "Center", 1.0),
            (0, 1920)
        );
        let (x_l, w60) = compute_sidebar_horizontal_span_dpi(wr, 60, "Top", 1.0);
        let (x_c, _) = compute_sidebar_horizontal_span_dpi(wr, 60, "Center", 1.0);
        let (x_r, _) = compute_sidebar_horizontal_span_dpi(wr, 60, "Bottom", 1.0);
        assert_eq!(x_l, 0);
        assert_eq!(x_c, (1920 - w60) / 2);
        assert_eq!(x_r, 1920 - w60);
        assert!(w60 >= 560 && w60 < 1920);

        // 2. Top-edge re-arm hysteresis requires moving > 16px downward after hide
        let mut sup = true;
        assert!(!eval_top_edge_rearm_hysteresis(&mut sup, 0, 0, 16));
        assert!(!eval_top_edge_rearm_hysteresis(&mut sup, 16, 0, 16));
        assert!(eval_top_edge_rearm_hysteresis(&mut sup, 24, 0, 16));
        assert!(!sup);
        assert!(eval_top_edge_rearm_hysteresis(&mut sup, 0, 0, 16));

        // 3. Top-docked NC hit-test exposes ONLY HTBOTTOM (not HTLEFT/HTRIGHT) & yields to scrollbar
        let top_wr = RECT {
            left: 200,
            top: 0,
            right: 1720,
            bottom: 320,
        };
        assert_eq!(
            hit_test_window_nc_ex(top_wr, 960, 318, 1.0, true, false, true, false),
            HTBOTTOM
        );
        assert_eq!(
            hit_test_window_nc_ex(top_wr, 202, 160, 1.0, true, false, true, false),
            HTCLIENT
        );
        assert_eq!(
            hit_test_window_nc_ex(top_wr, 1718, 160, 1.0, true, false, true, false),
            HTCLIENT
        );
        assert_eq!(
            hit_test_window_nc_ex(top_wr, 960, 318, 1.0, true, false, true, true),
            HTCLIENT
        );

        // 4. Multi-column grid scales up to 5 columns in wide Top-Docked mode
        assert_eq!(compute_wide_grid_cols(1500.0, false, true), 5);
        assert_eq!(compute_wide_grid_cols(1200.0, false, true), 4);
        assert_eq!(compute_wide_grid_cols(900.0, false, true), 3);
        assert_eq!(compute_wide_grid_cols(640.0, false, true), 2);
        assert_eq!(compute_wide_grid_cols(1400.0, true, true), 4);
        // Non-top-docked Centered / Cursor Wide keeps classic 1/2/3 column curve intact
        assert_eq!(compute_wide_grid_cols(1200.0, false, false), 3);
        assert_eq!(compute_wide_grid_cols(760.0, false, false), 2);
    }

    #[test]
    fn test_mouse_wake_state_machine_hold_short_drag_double_xbuttons_and_guards() {
        let mut st = MouseWakeState::new();
        let m_hold = MouseWakeMode::MiddleHold;

        // 1. Hold Middle stationary (>= 350ms, jitter <= 8px) -> arms, fires on timer, swallows UP
        let d1 = st.feed_event(m_hold, 350, 8, WM_MBUTTONDOWN, 0, 500, 400, false, 1000);
        let seq1 = match d1 {
            MouseWakeDecision::SwallowAndArmHold {
                seq,
                button: MouseWakeButton::Middle,
            } => seq,
            other => panic!("expected SwallowAndArmHold, got {other:?}"),
        };
        assert_eq!(st.phase_code(), MOUSE_WAKE_PHASE_HOLD_PENDING);
        // Tiny hand jitter (4px) stays armed
        assert_eq!(
            st.feed_event(m_hold, 350, 8, WM_MOUSEMOVE, 0, 503, 403, false, 1120),
            MouseWakeDecision::PassThrough
        );
        assert_eq!(st.phase_code(), MOUSE_WAKE_PHASE_HOLD_PENDING);
        // Timer expires -> fires once and transitions to SwallowUp
        assert_eq!(
            st.on_hold_timer_fired(seq1, 1350),
            Some(MouseWakeButton::Middle)
        );
        assert_eq!(st.phase_code(), MOUSE_WAKE_PHASE_SWALLOW_UP);
        // Releasing middle button swallows paired UP cleanly and returns to Idle
        assert_eq!(
            st.feed_event(m_hold, 350, 8, WM_MBUTTONUP, 0, 503, 403, false, 1420),
            MouseWakeDecision::SwallowOnly
        );
        assert_eq!(st.phase_code(), MOUSE_WAKE_PHASE_IDLE);

        // 2. Short Middle click (< 350ms) -> replays clean DOWN+UP & stale timer never fires!
        let d2 = st.feed_event(m_hold, 350, 8, WM_MBUTTONDOWN, 0, 500, 400, false, 2000);
        let seq2 = match d2 {
            MouseWakeDecision::SwallowAndArmHold { seq, .. } => seq,
            other => panic!("expected SwallowAndArmHold, got {other:?}"),
        };
        assert_eq!(
            st.feed_event(m_hold, 350, 8, WM_MBUTTONUP, 0, 501, 400, false, 2110),
            MouseWakeDecision::SwallowAndReplayClick {
                button: MouseWakeButton::Middle,
            }
        );
        assert_eq!(st.phase_code(), MOUSE_WAKE_PHASE_IDLE);
        assert_eq!(st.on_hold_timer_fired(seq2, 2350), None);

        // 3. Middle drag (Figma / CAD / 3D pan > 8px) -> enters PendingReplayDown & replays DOWN
        let d3 = st.feed_event(m_hold, 350, 8, WM_MBUTTONDOWN, 0, 500, 400, false, 3000);
        let seq3 = match d3 {
            MouseWakeDecision::SwallowAndArmHold { seq, .. } => seq,
            other => panic!("expected SwallowAndArmHold, got {other:?}"),
        };
        assert_eq!(
            st.feed_event(m_hold, 350, 8, WM_MOUSEMOVE, 0, 512, 400, false, 3050),
            MouseWakeDecision::PassAndReplayDown {
                seq: seq3,
                button: MouseWakeButton::Middle,
            }
        );
        assert_eq!(st.phase_code(), MOUSE_WAKE_PHASE_PENDING_REPLAY_DOWN);
        assert_eq!(st.on_hold_timer_fired(seq3, 3350), None);
        assert_eq!(
            st.consume_pending_replay_down(seq3),
            Some(MouseWakeButton::Middle)
        );
        assert_eq!(st.phase_code(), MOUSE_WAKE_PHASE_IDLE);
        assert_eq!(
            st.feed_event(m_hold, 350, 8, WM_MBUTTONUP, 0, 620, 410, false, 3600),
            MouseWakeDecision::PassThrough
        );

        // 3b. Fast flick-drag race (P0 regression): physical UP arrives BEFORE main thread replays DOWN!
        let d3b = st.feed_event(m_hold, 350, 8, WM_MBUTTONDOWN, 0, 500, 400, false, 3700);
        let seq3b = match d3b {
            MouseWakeDecision::SwallowAndArmHold { seq, .. } => seq,
            other => panic!("expected SwallowAndArmHold, got {other:?}"),
        };
        assert_eq!(
            st.feed_event(m_hold, 350, 8, WM_MOUSEMOVE, 0, 515, 400, false, 3710),
            MouseWakeDecision::PassAndReplayDown {
                seq: seq3b,
                button: MouseWakeButton::Middle,
            }
        );
        assert_eq!(
            st.feed_event(m_hold, 350, 8, WM_MBUTTONUP, 0, 516, 400, false, 3712),
            MouseWakeDecision::SwallowAndReplayClick {
                button: MouseWakeButton::Middle,
            }
        );
        assert_eq!(st.consume_pending_replay_down(seq3b), None);

        // 4. Chord guard & wheel abort
        assert_eq!(
            st.feed_event(m_hold, 350, 8, WM_MBUTTONDOWN, 0, 500, 400, true, 4000),
            MouseWakeDecision::PassThrough
        );
        let d4 = st.feed_event(m_hold, 350, 8, WM_MBUTTONDOWN, 0, 500, 400, false, 4100);
        let seq4 = match d4 {
            MouseWakeDecision::SwallowAndArmHold { seq, .. } => seq,
            other => panic!("expected SwallowAndArmHold, got {other:?}"),
        };
        assert_eq!(
            st.feed_event(m_hold, 350, 8, WM_MOUSEWHEEL, 0, 500, 400, false, 4180),
            MouseWakeDecision::PassAndReplayDown {
                seq: seq4,
                button: MouseWakeButton::Middle,
            }
        );
        assert_eq!(
            st.consume_pending_replay_down(seq4),
            Some(MouseWakeButton::Middle)
        );
        assert_eq!(st.phase_code(), MOUSE_WAKE_PHASE_IDLE);

        // 5. Fullscreen/Blacklist 1ms arm abort replays DOWN and cancels hold cleanly
        let d5 = st.feed_event(m_hold, 350, 8, WM_MBUTTONDOWN, 0, 500, 400, false, 5000);
        let seq5 = match d5 {
            MouseWakeDecision::SwallowAndArmHold { seq, .. } => seq,
            other => panic!("expected SwallowAndArmHold, got {other:?}"),
        };
        assert_eq!(st.on_arm_dnd_abort(seq5), Some(MouseWakeButton::Middle));
        assert_eq!(st.on_hold_timer_fired(seq5, 5350), None);

        // 6. Side button X1 vs X2 isolation
        let x1_data = 1u32 << 16;
        let x2_data = 2u32 << 16;
        assert_eq!(
            st.feed_event(
                MouseWakeMode::XButton1Hold,
                250,
                8,
                WM_XBUTTONDOWN,
                x2_data,
                300,
                300,
                false,
                6000
            ),
            MouseWakeDecision::PassThrough
        );
        let d6 = st.feed_event(
            MouseWakeMode::XButton1Hold,
            250,
            8,
            WM_XBUTTONDOWN,
            x1_data,
            300,
            300,
            false,
            6100,
        );
        let seq6 = match d6 {
            MouseWakeDecision::SwallowAndArmHold {
                seq,
                button: MouseWakeButton::X1,
            } => seq,
            other => panic!("expected X1 SwallowAndArmHold, got {other:?}"),
        };
        assert_eq!(st.on_hold_timer_fired(seq6, 6350), Some(MouseWakeButton::X1));
        assert_eq!(
            st.feed_event(
                MouseWakeMode::XButton1Hold,
                250,
                8,
                WM_XBUTTONUP,
                x1_data,
                300,
                300,
                false,
                6400
            ),
            MouseWakeDecision::SwallowOnly
        );

        // 7. Double-Click Middle: 1st click zero-latency pass-through, 2nd click within 320ms triggers & swallows
        let m_dbl = MouseWakeMode::MiddleDouble;
        assert_eq!(
            st.feed_event(m_dbl, 350, 8, WM_MBUTTONDOWN, 0, 200, 200, false, 7000),
            MouseWakeDecision::PassThrough
        );
        assert_eq!(
            st.feed_event(m_dbl, 350, 8, WM_MBUTTONUP, 0, 202, 201, false, 7070),
            MouseWakeDecision::PassThrough
        );
        assert_eq!(
            st.feed_event(m_dbl, 350, 8, WM_MBUTTONDOWN, 0, 203, 202, false, 7250),
            MouseWakeDecision::SwallowAndTriggerDouble {
                button: MouseWakeButton::Middle,
            }
        );
        assert_eq!(
            st.feed_event(m_dbl, 350, 8, WM_MBUTTONUP, 0, 203, 202, false, 7310),
            MouseWakeDecision::SwallowOnly
        );
        // Slow second click (> 320ms) does NOT trigger
        assert_eq!(
            st.feed_event(m_dbl, 350, 8, WM_MBUTTONDOWN, 0, 200, 200, false, 8000),
            MouseWakeDecision::PassThrough
        );
        assert_eq!(
            st.feed_event(m_dbl, 350, 8, WM_MBUTTONUP, 0, 200, 200, false, 8060),
            MouseWakeDecision::PassThrough
        );
        assert_eq!(
            st.feed_event(m_dbl, 350, 8, WM_MBUTTONDOWN, 0, 200, 200, false, 8450),
            MouseWakeDecision::PassThrough
        );

        // 8. Watchdog recovers cleanly if paired UP was ever lost across a UAC prompt (>4s)
        let d8 = st.feed_event(
            MouseWakeMode::XButton2Hold,
            350,
            8,
            WM_XBUTTONDOWN,
            x2_data,
            100,
            100,
            false,
            10_000,
        );
        let seq8 = match d8 {
            MouseWakeDecision::SwallowAndArmHold { seq, .. } => seq,
            other => panic!("expected X2 arm, got {other:?}"),
        };
        assert_eq!(
            st.on_hold_timer_fired(seq8, 10_350),
            Some(MouseWakeButton::X2)
        );
        // 5 seconds later, next X2 DOWN works cleanly instead of staying stuck in SwallowUp
        assert!(matches!(
            st.feed_event(
                MouseWakeMode::XButton2Hold,
                350,
                8,
                WM_XBUTTONDOWN,
                x2_data,
                100,
                100,
                false,
                15_500
            ),
            MouseWakeDecision::SwallowAndArmHold {
                button: MouseWakeButton::X2,
                ..
            }
        ));
    }

    #[test]
    fn test_issue41_middle_autoscroll_velocity_and_mouse_wake_isolation() {
        // 1. Velocity deadzone, symmetry, monotonicity, and axis caps
        for axis in [MiddleScrollAxis::Vertical, MiddleScrollAxis::Horizontal] {
            assert_eq!(compute_middle_autoscroll_velocity_dip_per_sec(0.0, axis), 0.0);
            assert_eq!(
                compute_middle_autoscroll_velocity_dip_per_sec(MIDDLE_AUTOSCROLL_DEADZONE_DIP, axis),
                0.0
            );
            assert_eq!(
                compute_middle_autoscroll_velocity_dip_per_sec(-MIDDLE_AUTOSCROLL_DEADZONE_DIP, axis),
                0.0
            );
            let v_small = compute_middle_autoscroll_velocity_dip_per_sec(25.0, axis);
            let v_mid = compute_middle_autoscroll_velocity_dip_per_sec(80.0, axis);
            let v_neg = compute_middle_autoscroll_velocity_dip_per_sec(-80.0, axis);
            assert!(v_small > 0.0 && v_mid > v_small);
            assert!((v_mid + v_neg).abs() < 0.001, "positive/negative velocity must be symmetric");
        }
        assert_eq!(
            compute_middle_autoscroll_velocity_dip_per_sec(2000.0, MiddleScrollAxis::Vertical),
            3600.0
        );
        assert_eq!(
            compute_middle_autoscroll_velocity_dip_per_sec(-2000.0, MiddleScrollAxis::Vertical),
            -3600.0
        );
        assert_eq!(
            compute_middle_autoscroll_velocity_dip_per_sec(2000.0, MiddleScrollAxis::Horizontal),
            1800.0
        );
        assert_eq!(
            compute_middle_autoscroll_velocity_dip_per_sec(-2000.0, MiddleScrollAxis::Horizontal),
            -1800.0
        );

        // 2. Hook isolation matrix: in-window middle scroll vs outside mouse wake
        for mode in [MouseWakeMode::MiddleHold, MouseWakeMode::MiddleDouble] {
            assert_eq!(
                eval_middle_hook_route(mode, MOUSE_WAKE_PHASE_IDLE, WM_MBUTTONDOWN, true, false),
                MiddleHookRoute::BypassInWindow {
                    reset_double_wait: false,
                }
            );
            assert_eq!(
                eval_middle_hook_route(mode, MOUSE_WAKE_PHASE_IDLE, WM_MBUTTONUP, true, false),
                MiddleHookRoute::BypassInWindow {
                    reset_double_wait: false,
                }
            );
            // Outside visible window (or hidden) MUST stay NormalWake
            assert_eq!(
                eval_middle_hook_route(mode, MOUSE_WAKE_PHASE_IDLE, WM_MBUTTONDOWN, false, false),
                MiddleHookRoute::NormalWake
            );
            // Existing active non-idle wake phases started outside must close cleanly
            for phase in [
                MOUSE_WAKE_PHASE_HOLD_PENDING,
                MOUSE_WAKE_PHASE_SWALLOW_UP,
                MOUSE_WAKE_PHASE_PENDING_REPLAY_DOWN,
            ] {
                assert_eq!(
                    eval_middle_hook_route(mode, phase, WM_MBUTTONDOWN, true, false),
                    MiddleHookRoute::NormalWake
                );
            }
        }
        // Double-wait reset when second click lands inside visible host
        assert_eq!(
            eval_middle_hook_route(
                MouseWakeMode::MiddleDouble,
                MOUSE_WAKE_PHASE_DOUBLE_WAIT,
                WM_MBUTTONDOWN,
                true,
                false
            ),
            MiddleHookRoute::BypassInWindow {
                reset_double_wait: true,
            }
        );
        // X1/X2 modes never hijack middle button routing
        for mode in [MouseWakeMode::XButton1Hold, MouseWakeMode::XButton2Hold] {
            assert_eq!(
                eval_middle_hook_route(mode, MOUSE_WAKE_PHASE_IDLE, WM_MBUTTONDOWN, true, false),
                MiddleHookRoute::NormalWake
            );
        }
        // Locked auto-scroll cancels cleanly on outside middle-click (regardless of wake mode)
        for mode in [
            MouseWakeMode::Off,
            MouseWakeMode::MiddleHold,
            MouseWakeMode::MiddleDouble,
            MouseWakeMode::XButton1Hold,
        ] {
            assert_eq!(
                eval_middle_hook_route(mode, MOUSE_WAKE_PHASE_IDLE, WM_MBUTTONDOWN, false, true),
                MiddleHookRoute::CancelLockedOutside
            );
        }
    }

    #[test]
    fn test_first_click_stability_anim_snap_drag_threshold_and_popup_guard() {
        // 1. Animation snap coordinate calibration
        assert_eq!(
            resolve_client_click_after_anim_snap(
                false,
                120,
                80,
                Some(POINT { x: 500, y: 400 }),
                Some(RECT {
                    left: 300,
                    top: 300,
                    right: 700,
                    bottom: 800,
                }),
            ),
            (120, 80)
        );
        // Top-dock slide snapped downward from top=-200 to top=0
        assert_eq!(
            resolve_client_click_after_anim_snap(
                true,
                120,
                250,
                Some(POINT { x: 420, y: 50 }),
                Some(RECT {
                    left: 300,
                    top: 0,
                    right: 900,
                    bottom: 320,
                }),
            ),
            (120, 50)
        );
        // PopoverFade snapped upward from top=312 to top=300
        assert_eq!(
            resolve_client_click_after_anim_snap(
                true,
                120,
                100,
                Some(POINT { x: 420, y: 412 }),
                Some(RECT {
                    left: 300,
                    top: 300,
                    right: 660,
                    bottom: 900,
                }),
            ),
            (120, 112)
        );

        // 2. HiDPI drag thresholds scale cleanly at 8 DIP
        assert_eq!(card_drag_threshold_px(1.0), 8);
        assert_eq!(card_drag_threshold_px(1.25), 10);
        assert_eq!(card_drag_threshold_px(1.5), 12);
        assert_eq!(card_drag_threshold_px(2.0), 16);
        assert_eq!(card_drag_threshold_px(3.0), 24);

        // 3. Clearing popup click suppression leaves no stale swallowed click
        popup_menu::clear_suppressed_outside_click();
        assert!(!popup_menu::take_suppressed_outside_click());
    }
}
