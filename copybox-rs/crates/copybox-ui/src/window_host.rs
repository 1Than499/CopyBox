use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use copybox_core::card_meta::{analyze_card_meta, detect_is_code, format_file_size, try_format_json};
use copybox_core::database::DatabaseService;
use copybox_core::hotkeys::{
    effective_binding, find_conflict, format_gesture, format_tray_tooltip, is_modifier_vk,
    is_valid_for_scope, match_in_app_hotkey, parse_gesture, reset_all_bindings, set_binding,
    HotkeyAction, HotkeyScope,
};
use copybox_core::i18n::{tr, tr_fmt1, tr_fmt2};
use copybox_core::lan_crypto::sha256_hex;
use copybox_core::lan_sync::{LanEvent, LanSyncServer, DEFAULT_HTTP_PORT};
use copybox_core::macros::{extract_input_prompts, has_input_prompts};
use copybox_core::models::{ClipboardItem, CustomActionItem, FileOutputMode};
use copybox_core::profile_backup::{export_package, import_package};
use copybox_core::qrcode::encode_to_matrix;
use copybox_core::queue::format_queue_preview;
use copybox_core::settings::SettingsManager;
use copybox_core::text_transform::apply_text_transform;
use copybox_core::theme::{is_light_theme_with_system, normalize_window_opacity};
use copybox_core::{GITHUB_RELEASES_URL, GITHUB_REPO_URL};
use copybox_win::clipboard::{
    attach_clipboard_listener, capture_current_clipboard, clear_system_clipboard,
    detach_clipboard_listener, get_clipboard_text, set_clipboard_text, ClipboardGuard,
};
use copybox_win::hotkey::{
    register_hotkey, register_win_v_hotkey, try_parse_hotkey_gesture, unregister_hotkey,
    BUILTIN_GLOBAL_HOTKEY_BASE, CUSTOM_ACTION_HOTKEY_BASE, WIN_V_HOTKEY_ID,
};
use copybox_win::media::{control_media, query_current_media, MediaAction, MediaInfo};
use copybox_win::memory::{get_formatted_memory_usage, trim_working_set};
use copybox_win::ocr::{backfill_missing_ocr, recognize_image_file};
use copybox_win::ole_dnd::{
    register_drop_target, revoke_drop_target, start_ole_drag_ex, DropTargetEvent, DroppedPayload,
};
use copybox_win::paste::{
    collect_multi_file_paths, copy_item_to_clipboard_with_mode, copy_multiple_items_to_clipboard,
    copy_multiple_items_to_clipboard_with_mode, drop_paste_at_cursor_with_followup,
    merge_items_text, paste_item_to_target_with_mode, paste_multiple_items_to_target_with_mode,
    paste_plain_text_direct_to_target, paste_queue_all_sequentially, paste_queue_item_serial,
    prepare_queue_item_for_paste, record_foreground_window, send_win_menu_mask_key,
    BatchAbortReason, QueueAutoAdvance, QueueBatchSeparator,
};
use copybox_win::sound::{play_copy_cue, play_pop_cue};
use copybox_win::sys_ctrl::{
    check_window_uipi_mismatch, execute_custom_action, get_best_lan_ip, get_master_volume,
    get_screen_brightness, is_windows_apps_light_theme, open_file_in_shell, open_url_or_uri,
    restart_as_administrator, reveal_file_in_explorer, set_screen_brightness,
    set_start_with_windows, toggle_master_mute, toggle_mic_mute, toggle_windows_theme,
    UipiMismatch,
};
use copybox_win::tray::{
    TrayIcon, TRAY_CMD_CLEAR, TRAY_CMD_DND, TRAY_CMD_ELEVATE, TRAY_CMD_EXIT, TRAY_CMD_EXT_BATCH,
    TRAY_CMD_GITHUB_RELEASES, TRAY_CMD_PAUSE, TRAY_CMD_SETTINGS, TRAY_CMD_SHOW, WM_TRAY_ICON,
};
use copybox_win::window_fx::{
    apply_window_backdrop, compute_cursor_popup_rect, compute_cursor_popup_rect_for_anchor,
    compute_wheel_scroll_step_dip, does_rect_intersect_other_monitor, get_cursor_pos,
    get_monitor_bounds_at_point, get_monitor_bounds_for_window, get_system_wheel_scroll_lines,
    get_target_monitor_bounds, get_window_rect, is_foreground_explorer_inline_rename,
    is_foreground_fullscreen_or_game, is_foreground_transient_popup,
    resolve_cursor_wakeup_anchor_ex, supports_win11_system_backdrop, CursorAnchorMode,
    MonitorBounds,
};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U;
use windows::Win32::Graphics::Direct2D::ID2D1HwndRenderTarget;
use windows::Win32::Graphics::Dwm::{DwmExtendFrameIntoClientArea, DwmFlush};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, ValidateRect, PAINTSTRUCT};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, ReleaseCapture, SetCapture, SetFocus, TrackMouseEvent,
    TME_LEAVE, TRACKMOUSEEVENT, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F2,
    VK_HOME, VK_LBUTTON, VK_LCONTROL, VK_LEFT, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_NEXT,
    VK_PRIOR, VK_RBUTTON, VK_RCONTROL, VK_RETURN, VK_RIGHT, VK_RMENU, VK_RSHIFT, VK_RWIN,
    VK_SHIFT, VK_TAB, VK_UP, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetAncestor,
    GetClassNameW, GetClientRect, GetForegroundWindow, GetMessageW, GetSystemMetrics, GetWindow,
    GetWindowLongPtrW, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, KillTimer,
    LoadCursorW, LoadImageW,
    PostMessageW,
    PostQuitMessage, RegisterClassW, SendMessageW, SetCursor, SetForegroundWindow, SetTimer,
    SetWindowLongPtrW, SetWindowPos, SetWindowsHookExW, ShowWindow, TranslateMessage,
    UnhookWindowsHookEx, WindowFromPoint, CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW, GA_ROOT,
    GWLP_USERDATA, GWL_EXSTYLE, GWL_STYLE, GW_HWNDPREV, HCURSOR, HHOOK, HICON, HTBOTTOM,
    HTBOTTOMLEFT,
    HTBOTTOMRIGHT, HTCLIENT, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT,
    HWND_NOTOPMOST, HWND_TOP, HWND_TOPMOST, ICON_BIG, ICON_SMALL, IDC_ARROW, IDC_CROSS, IDC_HAND,
    IDC_NO, IDC_SIZEALL, IDC_SIZENESW, IDC_SIZENS, IDC_SIZENWSE, IDC_SIZEWE, IMAGE_ICON,
    KBDLLHOOKSTRUCT,
    LLKHF_ALTDOWN, LLKHF_INJECTED, LR_DEFAULTSIZE, LR_SHARED, MA_ACTIVATE, MA_NOACTIVATE,
    MINMAXINFO, MSG,
    MSLLHOOKSTRUCT, SC_KEYMENU, SIZE_MINIMIZED, SM_CXICON, SM_CXSMICON, SM_CYICON, SM_CYSMICON,
    SM_SWAPBUTTON, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    SW_HIDE, SW_MINIMIZE, SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE, WA_INACTIVE, WH_KEYBOARD_LL,
    WH_MOUSE_LL, WM_ACTIVATE, WM_APP, WM_CAPTURECHANGED, WM_CHAR, WM_CLIPBOARDUPDATE, WM_CLOSE,
    WM_DESTROY, WM_DPICHANGED, WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE, WM_GETMINMAXINFO, WM_HOTKEY,
    WM_IME_STARTCOMPOSITION, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MBUTTONDOWN, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCHITTEST, WM_NCLBUTTONDOWN,
    WM_NCRBUTTONDOWN, WM_PAINT, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SETCURSOR, WM_SETICON,
    WM_SETTINGCHANGE, WM_SIZE,
    WM_SIZING, WM_SYSCOMMAND, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER, WNDCLASSW, WS_EX_APPWINDOW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_MINIMIZEBOX, WS_POPUP,
    WS_SYSMENU,
};

use crate::centered_view::render_centered;
use crate::context_menu::{
    confirm_dialog, pick_folder, pick_open_file, pick_save_file, show_card_context_menu,
    show_tag_assign_menu, show_tag_delete_menu, CardMenuChoice,
};
use crate::gfx::{FontRole, GfxContext, LayeredSurface, RectF, ThumbCache};
use crate::hud_window::{HudTone, QueueHudWindow};
use crate::pin_window::spawn_pin_image_window;
use crate::preview_window::PreviewPopup;
use crate::sidebar_view::render_sidebar;
use crate::state::{
    ActiveOverlay, AppState, CardReorderDrag, FocusedField, ScrollbarGeometry, ScrollbarTarget,
    SidebarView, UiAction,
};
use crate::template_dialog::show_template_input_dialog;
use crate::text_input::position_ime_window;
use crate::widgets::custom_card_title;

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

static ACTIVE_HOOK_HWND: AtomicIsize = AtomicIsize::new(0);
static ACTIVE_KB_HOOK_HWND: AtomicIsize = AtomicIsize::new(0);
static KB_HOOK_ARMED: AtomicBool = AtomicBool::new(false);
static KB_HOOK_STICKY: AtomicBool = AtomicBool::new(false);
static KB_HOOK_MULTI_SELECT: AtomicBool = AtomicBool::new(false);
static KB_HOOK_FROM_HOTKEY: AtomicBool = AtomicBool::new(false);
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
// Hardware physical modifier state + hold-Ctrl+Alt-tap-V sequential paste guard:
// keeps rapid V-taps working even after synthetic paste temporarily lifted OS logical Alt/Ctrl!
static PHYS_CTRL_DOWN: AtomicBool = AtomicBool::new(false);
static PHYS_ALT_DOWN: AtomicBool = AtomicBool::new(false);
static PHYS_SHIFT_DOWN: AtomicBool = AtomicBool::new(false);
static PHYS_WIN_DOWN: AtomicBool = AtomicBool::new(false);
static QUEUE_NEXT_HK_ARMED: AtomicBool = AtomicBool::new(false);
static QUEUE_NEXT_HK_MODS: AtomicU32 = AtomicU32::new(0);
static QUEUE_NEXT_HK_VK: AtomicU32 = AtomicU32::new(0);
static QUEUE_NEXT_ACTIVE: AtomicBool = AtomicBool::new(false);
static QUEUE_NEXT_HOLD_SWALLOW_UP: AtomicBool = AtomicBool::new(false);
static PENDING_BRIGHTNESS: AtomicI32 = AtomicI32::new(-1);
static PENDING_VOLUME: AtomicI32 = AtomicI32::new(-1);
static HW_SLIDER_WORKER_RUNNING: AtomicBool = AtomicBool::new(false);
// Generation counter for the VSync animation pacer: every start/stop bumps the generation so
// superseded threads exit immediately and stale queued WM_APP_ANIM_TICK messages are ignored.
// Combined with TIMER_ANIM_WATCHDOG (16ms), animations can NEVER stall at alpha=0 or fail to SW_HIDE!
static ANIM_PACER_GEN: AtomicU64 = AtomicU64::new(0);

fn start_vsync_anim_pacer(hwnd: HWND) -> u64 {
    let gen = ANIM_PACER_GEN.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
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
    ANIM_PACER_GEN.fetch_add(1, Ordering::SeqCst);
    if !hwnd.0.is_null() {
        unsafe {
            let _ = KillTimer(hwnd, TIMER_ANIM_WATCHDOG);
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
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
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
        unsafe {
            CoUninitialize();
        }
        HW_SLIDER_WORKER_RUNNING.store(false, Ordering::SeqCst);
        // Re-check race: if a new slider value arrived just as we exited, re-kick immediately
        if PENDING_BRIGHTNESS.load(Ordering::SeqCst) >= 0
            || PENDING_VOLUME.load(Ordering::SeqCst) >= 0
        {
            kick_hw_slider_worker();
        }
    });
}

unsafe extern "system" fn low_level_mouse_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code >= 0 {
        let msg = wparam.0 as u32;
        if msg == WM_LBUTTONDOWN
            || msg == WM_RBUTTONDOWN
            || msg == WM_MBUTTONDOWN
            || msg == WM_NCLBUTTONDOWN
            || msg == WM_NCRBUTTONDOWN
        {
            let raw_hwnd = ACTIVE_HOOK_HWND.load(Ordering::Relaxed);
            if raw_hwnd != 0 && lparam.0 != 0 {
                let hwnd = HWND(raw_hwnd as *mut _);
                let pt = (*(lparam.0 as *const MSLLHOOKSTRUCT)).pt;
                if let Some(wr) = get_window_rect(hwnd) {
                    let inside =
                        pt.x >= wr.left && pt.x <= wr.right && pt.y >= wr.top && pt.y <= wr.bottom;
                    if !inside {
                        let clicked = WindowFromPoint(pt);
                        let root = if clicked.0.is_null() {
                            clicked
                        } else {
                            GetAncestor(clicked, GA_ROOT)
                        };
                        let on_taskbar = is_taskbar_window(clicked) || is_taskbar_window(root);
                        let _ = PostMessageW(
                            hwnd,
                            WM_APP_OUTSIDE_CLICK,
                            WPARAM(usize::from(on_taskbar)),
                            LPARAM(0),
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
    if sticky && !cursor_inside && !multi_select {
        return false;
    }
    // While File Explorer / Desktop has an active inline file-rename Edit box and cursor is OUTSIDE CopyBox:
    // NEVER steal typing/editing/focus-taking keys (F2, Ctrl+F, P, Ctrl+A, Delete, Ctrl+C, Ctrl+X, Ctrl+M)!
    // Only allow pure keyboard pick/cancel (Esc, Up/Down, Enter, 1~9) if CopyBox was summoned by hotkey.
    if external_inline_edit && !cursor_inside && !multi_select {
        if !from_hotkey {
            return false;
        }
        return (vk == VK_ESCAPE.0 && !ctrl && !alt && !shift && !win)
            || ((vk == VK_UP.0 || vk == VK_DOWN.0) && !ctrl && !alt && !win)
            || (vk == VK_RETURN.0 && !ctrl && !alt && !win)
            || ((b'1' as u16..=b'9' as u16).contains(&vk) && !ctrl && !win);
    }
    // F2 (opens CopyBox inline card editor & calls SetForegroundWindow!) MUST NEVER hijack File Explorer's
    // F2 rename shortcut when the mouse cursor is outside CopyBox!
    if vk == VK_F2.0 && !ctrl && !alt && !shift && !win {
        return cursor_inside;
    }
    (vk == VK_ESCAPE.0 && !ctrl && !alt && !shift && !win)
        || ((vk == VK_UP.0 || vk == VK_DOWN.0) && !ctrl && !alt && !win)
        || (vk == VK_RETURN.0 && !ctrl && !alt && !win)
        || ((b'1' as u16..=b'9' as u16).contains(&vk) && !ctrl && !win)
        || (vk == b'F' as u16 && ctrl && !alt && !shift && !win)
        || (vk == b'A' as u16 && ctrl && !alt && !shift && !win)
        || (vk == VK_DELETE.0 && !ctrl && !alt && !win)
        || (vk == b'X' as u16 && ctrl && !alt && !shift && !win)
        || (vk == b'C' as u16 && ctrl && !alt && !shift && !win)
        || (vk == b'M' as u16 && ctrl && !alt && !shift && !win)
        || (vk == b'P' as u16 && !ctrl && !alt && !shift && !win)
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

        // Track genuine hardware modifier state (strictly `!injected`) so hold-Ctrl+Alt + tap-V
        // sequential pasting stays rock-solid even after synthetic Ctrl+V lifted logical Alt/Ctrl!
        if !injected {
            let vk = kb.vkCode as u16;
            let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
            let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
            if is_down || is_up {
                if vk == VK_CONTROL.0 || vk == VK_LCONTROL.0 || vk == VK_RCONTROL.0 {
                    PHYS_CTRL_DOWN.store(is_down, Ordering::Relaxed);
                } else if vk == VK_MENU.0 || vk == VK_LMENU.0 || vk == VK_RMENU.0 {
                    PHYS_ALT_DOWN.store(is_down, Ordering::Relaxed);
                } else if vk == VK_SHIFT.0 || vk == VK_LSHIFT.0 || vk == VK_RSHIFT.0 {
                    PHYS_SHIFT_DOWN.store(is_down, Ordering::Relaxed);
                } else if vk == VK_LWIN.0 || vk == VK_RWIN.0 {
                    PHYS_WIN_DOWN.store(is_down, Ordering::Relaxed);
                }
            }
        }

        // Hold-Ctrl+Alt + rapid V-tap sequential paste catcher (fires ONLY when logical OS mods
        // were temporarily cleared by our own synthetic Ctrl+V while fingers are STILL holding mods!)
        if !injected
            && QUEUE_NEXT_HK_ARMED.load(Ordering::Relaxed)
            && QUEUE_NEXT_ACTIVE.load(Ordering::Relaxed)
        {
            let target_vk = QUEUE_NEXT_HK_VK.load(Ordering::Relaxed) as u16;
            let vk = kb.vkCode as u16;
            if vk == target_vk {
                let target_mods = QUEUE_NEXT_HK_MODS.load(Ordering::Relaxed);
                let phys_mods = u32::from(PHYS_CTRL_DOWN.load(Ordering::Relaxed))
                    | (u32::from(PHYS_ALT_DOWN.load(Ordering::Relaxed)) << 1)
                    | (u32::from(PHYS_SHIFT_DOWN.load(Ordering::Relaxed)) << 2)
                    | (u32::from(PHYS_WIN_DOWN.load(Ordering::Relaxed)) << 3);
                let os_ctrl = (GetAsyncKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                let os_shift = (GetAsyncKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
                let os_alt = ((GetAsyncKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0)
                    || ((kb.flags.0 & LLKHF_ALTDOWN.0) != 0);
                let os_win = ((GetAsyncKeyState(VK_LWIN.0 as i32)
                    | GetAsyncKeyState(VK_RWIN.0 as i32)) as u16
                    & 0x8000)
                    != 0;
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
                        return LRESULT(1);
                    }
                    HoldQueueNextDecision::PassThrough => {}
                }
            }
        }

        // Track 2 of Scheme C: Optional Win + V takeover (works whether CopyBox has focus or not!)
        if !injected && WIN_V_HOOK_ARMED.load(Ordering::Relaxed) {
            let vk = kb.vkCode as u16;
            if vk == b'V' as u16 || vk == VK_LWIN.0 || vk == VK_RWIN.0 {
                let raw_hwnd = ACTIVE_KB_HOOK_HWND.load(Ordering::Relaxed);
                if raw_hwnd != 0 {
                    let ctrl = (GetAsyncKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                    let shift = (GetAsyncKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
                    let alt = ((GetAsyncKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0)
                        || ((kb.flags.0 & LLKHF_ALTDOWN.0) != 0);
                    let win_down = ((GetAsyncKeyState(VK_LWIN.0 as i32)
                        | GetAsyncKeyState(VK_RWIN.0 as i32))
                        as u16
                        & 0x8000)
                        != 0;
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
                            let hwnd = HWND(raw_hwnd as *mut _);
                            let _ = PostMessageW(hwnd, WM_APP_WIN_V_TOGGLE, WPARAM(0), LPARAM(0));
                            return LRESULT(1);
                        }
                        WinVAction::SwallowOnly => {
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

        // Track 2 fallback for the configured main ToggleWindow hotkey (e.g. Alt+V) ONLY when
        // RegisterHotKey failed because another app already claimed that combo.
        if !injected && MAIN_HK_HOOK_ARMED.load(Ordering::Relaxed) {
            let target_vk = MAIN_HK_VK.load(Ordering::Relaxed) as u16;
            let vk = kb.vkCode as u16;
            if target_vk != 0 && vk == target_vk {
                let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
                let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
                let raw_hwnd = ACTIVE_KB_HOOK_HWND.load(Ordering::Relaxed);
                if raw_hwnd != 0 {
                    if is_down {
                        let ctrl = (GetAsyncKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                        let shift = (GetAsyncKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
                        let alt = ((GetAsyncKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0)
                            || ((kb.flags.0 & LLKHF_ALTDOWN.0) != 0);
                        let win_down = ((GetAsyncKeyState(VK_LWIN.0 as i32)
                            | GetAsyncKeyState(VK_RWIN.0 as i32))
                            as u16
                            & 0x8000)
                            != 0;
                        let cur_mods = u32::from(ctrl)
                            | (u32::from(alt) << 1)
                            | (u32::from(shift) << 2)
                            | (u32::from(win_down) << 3);
                        if cur_mods == MAIN_HK_MODS.load(Ordering::Relaxed) {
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
                        return LRESULT(1);
                    }
                }
            } else if (vk == VK_MENU.0 || vk == VK_LMENU.0 || vk == VK_RMENU.0)
                && (msg == WM_KEYUP || msg == WM_SYSKEYUP)
            {
                if MAIN_HK_HELD.swap(false, Ordering::SeqCst) {
                    send_win_menu_mask_key();
                }
            }
        }

        // Menu-mask guard for RegisterHotKey(MOD_ALT/MOD_WIN, vk) — e.g. default Alt+V!
        // Injects 0xE8 right behind V-down while Alt is still physically held (zero race condition)
        // while still passing V-down through CallNextHookEx so RegisterHotKey fires WM_HOTKEY normally.
        if !injected && REG_ALT_MASK_ARMED.load(Ordering::Relaxed) {
            let target_vk = REG_ALT_MASK_VK.load(Ordering::Relaxed) as u16;
            let target_mods = REG_ALT_MASK_MODS.load(Ordering::Relaxed);
            let vk = kb.vkCode as u16;
            let is_mod_up = (msg == WM_KEYUP || msg == WM_SYSKEYUP)
                && (vk == VK_MENU.0
                    || vk == VK_LMENU.0
                    || vk == VK_RMENU.0
                    || vk == VK_LWIN.0
                    || vk == VK_RWIN.0);
            if vk == target_vk || is_mod_up {
                let cur_mods = if vk == target_vk && (msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN) {
                    let ctrl = (GetAsyncKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                    let shift = (GetAsyncKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
                    let alt = ((GetAsyncKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0)
                        || ((kb.flags.0 & LLKHF_ALTDOWN.0) != 0);
                    let win_down = ((GetAsyncKeyState(VK_LWIN.0 as i32)
                        | GetAsyncKeyState(VK_RWIN.0 as i32))
                        as u16
                        & 0x8000)
                        != 0;
                    u32::from(ctrl)
                        | (u32::from(alt) << 1)
                        | (u32::from(shift) << 2)
                        | (u32::from(win_down) << 3)
                } else {
                    0
                };
                if eval_registered_alt_hotkey_mask(
                    msg,
                    vk,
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

        if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
            // NEVER intercept synthetic SendInput keys (e.g. our own Ctrl+V paste!)
            if !injected && KB_HOOK_ARMED.load(Ordering::Relaxed) {
                let raw_hwnd = ACTIVE_KB_HOOK_HWND.load(Ordering::Relaxed);
                if raw_hwnd != 0 {
                    let hwnd = HWND(raw_hwnd as *mut _);
                    // Only intercept when CopyBox is genuinely visible & unminimized and foreground
                    // belongs to ANOTHER process (when CopyBox or its own modal dialog is foreground,
                    // native WM_KEYDOWN handles everything cleanly!).
                    if IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool() {
                        let fg = GetForegroundWindow();
                        let mut fg_pid = 0u32;
                        if !fg.0.is_null() {
                            GetWindowThreadProcessId(fg, Some(&mut fg_pid));
                        }
                        if fg_pid != GetCurrentProcessId() {
                            let vk = kb.vkCode as u16;
                            let ctrl = (GetAsyncKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                            let shift = (GetAsyncKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
                            let alt = ((GetAsyncKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0)
                                || ((kb.flags.0 & LLKHF_ALTDOWN.0) != 0);
                            let win = ((GetAsyncKeyState(VK_LWIN.0 as i32)
                                | GetAsyncKeyState(VK_RWIN.0 as i32))
                                as u16
                                & 0x8000)
                                != 0;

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
                            let external_inline_edit = if !cursor_inside && !multi {
                                is_foreground_explorer_inline_rename(fg)
                            } else {
                                false
                            };

                            if eval_noactivate_kb_capture(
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
                            ) {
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
    }
    CallNextHookEx(None, code, wparam, lparam)
}

fn is_window_above_foreground(hwnd: HWND) -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() || fg == hwnd {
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
fn hit_test_window_nc(
    wr: RECT,
    sx: i32,
    sy: i32,
    dpi_scale: f32,
    is_sidebar: bool,
    active_dock_left: bool,
    on_scrollbar: bool,
) -> u32 {
    if on_scrollbar {
        return HTCLIENT;
    }
    let edge = (8.0 * dpi_scale).round().max(7.0) as i32;
    let corner = (15.0 * dpi_scale).round().max(13.0) as i32;

    if is_sidebar {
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
fn compute_sidebar_vertical_span(
    work_rect: RECT,
    height_percent: i32,
    vertical_align: &str,
) -> (i32, i32) {
    let work_h = (work_rect.bottom - work_rect.top).max(400);
    let pct = height_percent.clamp(45, 100);
    let h = ((work_h as f32 * pct as f32 / 100.0).round() as i32).clamp(320, work_h);
    let y = if vertical_align.eq_ignore_ascii_case("Top") {
        work_rect.top
    } else if vertical_align.eq_ignore_ascii_case("Bottom") {
        work_rect.bottom - h
    } else {
        work_rect.top + (work_h - h) / 2
    };
    (y, h)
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
        y: i32,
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

fn is_taskbar_window(hwnd: HWND) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    unsafe {
        let mut buf = [0u16; 64];
        let len = GetClassNameW(hwnd, &mut buf) as usize;
        if len == 0 {
            return false;
        }
        let cls = String::from_utf16_lossy(&buf[..len]);
        cls.eq_ignore_ascii_case("Shell_TrayWnd")
            || cls.eq_ignore_ascii_case("Shell_SecondaryTrayWnd")
            || cls.eq_ignore_ascii_case("NotifyIconOverflowWindow")
            || cls.eq_ignore_ascii_case("TopLevelWindowForOverflowXamlIsland")
    }
}

/// Pure tray-icon visibility policy (#25):
/// returns `(effective_show_tray, fell_back_for_safety)`.
/// When the user hides the tray icon, automatically falls back to keeping it visible if NO
/// global wake path (toggle hotkey, Win+V takeover, or sidebar edge wake) is active so users
/// can never accidentally lock themselves out of CopyBox.
fn resolve_tray_icon_visibility(
    setting_show_tray: bool,
    has_wake_path: bool,
) -> (bool, bool) {
    if setting_show_tray {
        (true, false)
    } else if has_wake_path {
        (false, false)
    } else {
        (true, true)
    }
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
    is_self_test: bool,
    wheel_scroll_lines: u32,
    styled_mode: HostWindowMode,
    surface_is_layered: bool,
    last_layered_ok: bool,

    visible: bool,
    in_modal_dialog: bool,
    sizemove_start_rect: Option<RECT>,
    active_resize: Option<ActiveResize>,
    active_window_move: Option<ActiveWindowMove>,
    active_scrollbar: Option<ActiveScrollbarDrag>,
    drag_restore_fg: Option<HWND>,
    dpi_scale: f32,
    cursors: CachedCursors,
    hover_hand_cursor: bool,
    hover_pt: Option<(f32, f32)>,
    last_hover_sig: Option<(Option<usize>, Option<UiAction>, Option<ScrollbarTarget>)>,
    tracking_mouse: bool,
    drag_candidate: Option<(usize, i32, i32, RectF)>,
    alt_drag_paste: Option<usize>,
    pending_multi_toggle: Option<usize>,
    pending_single_click_paste: Option<usize>,
    pending_dblclk_paste: Option<usize>,
    edge_hover_started_at: Option<(bool, Instant)>,
    suppress_edge_wake_until_exit: bool,
    outside_hover_ticks: u8,
    mouse_entered_after_show: bool,
    last_hide_at: Instant,
    last_toggle_at: Instant,
    last_slider_change: Instant,
    registered_custom_hotkeys: usize,
    main_hotkey_via_reg: bool,
    win_v_via_reg: bool,
    db_dirty: bool,
    chrome_dirty: bool,
    shown_at: Instant,
    prev_mouse_down: bool,
    mouse_hook: Option<HHOOK>,
    kb_hook: Option<HHOOK>,

    window_anim: Option<WindowAnim>,
    anim_gen: u64,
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

    fn is_cursor_mode(&self) -> bool {
        self.window_mode() == HostWindowMode::Cursor
    }

    fn uses_compact_layout(&self) -> bool {
        self.state.settings_mgr.settings.uses_compact_layout()
    }

    fn uses_wide_layout(&self) -> bool {
        self.state.settings_mgr.settings.uses_wide_layout()
    }

    /// Min/max resize DIP bounds `(min_w, max_w, min_h, max_h)` for the active mode & style.
    fn resize_dip_limits(&self) -> (i32, i32, i32, i32) {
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
    /// Centered & Cursor modes ALWAYS use LayeredSurface for 12px R-corners + 120FPS alpha micro-animations.
    /// Only Win11 native DWM Mica/Acrylic at 0% transparency on Sidebar uses `ID2D1HwndRenderTarget`.
    fn uses_layered_surface(&self) -> bool {
        if !self.is_sidebar_mode() {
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
        let prev_modal = self.in_modal_dialog;
        self.in_modal_dialog = true;

        self.window_anim = None;
        stop_vsync_anim_pacer(self.hwnd);

        // Release render targets so bitmaps are cleanly created for the active surface pipeline
        self.thumbs.clear();
        self.rt = None;
        self.layered = None;
        self.styled_mode = want_mode;
        self.surface_is_layered = want_layered;
        self.chrome_dirty = true;

        let (_, _, tx, y, w, h) = self.compute_target_geometry();

        unsafe {
            // Hide briefly so Explorer Taskbar immediately adds/removes the Taskbar button
            // AND clearing WS_EX_LAYERED cleanly resets Windows's layered surface state!
            let _ = ShowWindow(self.hwnd, SW_HIDE);

            let base_ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            let cleared_ex = base_ex
                & !((WS_EX_LAYERED.0
                    | WS_EX_TOOLWINDOW.0
                    | WS_EX_APPWINDOW.0
                    | WS_EX_TOPMOST.0
                    | WS_EX_NOACTIVATE.0) as isize);
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, cleared_ex);

            match want_mode {
                HostWindowMode::Centered => {
                    // Centered mode: Taskbar app window (WS_EX_APPWINDOW, NOT Topmost, NOT ToolWindow) + per-pixel alpha ULW
                    // + WS_EX_NOACTIVATE so opening/clicking cards NEVER steals Explorer rename/input focus!
                    let style = (WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU).0 as isize;
                    SetWindowLongPtrW(self.hwnd, GWL_STYLE, style);
                    let ex = cleared_ex
                        | ((WS_EX_APPWINDOW | WS_EX_LAYERED | WS_EX_NOACTIVATE).0 as isize);
                    SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, ex);
                    let _ = SetWindowPos(
                        self.hwnd,
                        HWND_NOTOPMOST,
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
                    SetWindowLongPtrW(self.hwnd, GWL_STYLE, style);
                    let ex = cleared_ex
                        | ((WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_NOACTIVATE).0
                            as isize);
                    SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, ex);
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
                    SetWindowLongPtrW(self.hwnd, GWL_STYLE, style);
                    let layered_flag = if want_layered { WS_EX_LAYERED.0 } else { 0 };
                    let ex = cleared_ex
                        | ((WS_EX_TOOLWINDOW.0
                            | WS_EX_TOPMOST.0
                            | WS_EX_NOACTIVATE.0
                            | layered_flag) as isize);
                    SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, ex);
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

            if want_mode == HostWindowMode::Centered {
                let _ = KillTimer(self.hwnd, TIMER_CLICK_OUTSIDE);
                if self.state.settings_mgr.settings.hide_on_deactivate && keep_visible {
                    self.install_outside_mouse_hook();
                } else {
                    self.uninstall_outside_mouse_hook();
                }
            }

            if keep_visible {
                self.visible = true;
                let exact_pos = Some(POINT { x: tx, y });
                let exact_sz = Some((w.max(1) as u32, h.max(1) as u32));
                match want_mode {
                    HostWindowMode::Centered => {
                        self.paint_with_opts(exact_pos, exact_sz, 255, false);
                        let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                        let _ = SetWindowPos(
                            self.hwnd,
                            HWND_TOP,
                            tx,
                            y,
                            w,
                            h,
                            SWP_NOACTIVATE,
                        );
                        let _ = ValidateRect(self.hwnd, None);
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
            let cur_ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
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
                    SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, next_ex);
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
                    SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, next_ex);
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
        for i in 0..HotkeyAction::ALL_GLOBAL.len() {
            unregister_hotkey(self.hwnd, BUILTIN_GLOBAL_HOTKEY_BASE + i as i32);
        }
        for i in 0..self.registered_custom_hotkeys {
            unregister_hotkey(self.hwnd, CUSTOM_ACTION_HOTKEY_BASE + i as i32);
        }
        self.registered_custom_hotkeys = 0;
        self.sync_kb_hook();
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

        if s.show_actions_module {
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
        self.sync_kb_hook();
        self.sync_tray_icon_visibility(false);
        self.update_tray_tooltip();
    }

    fn has_active_wake_path(&self) -> bool {
        let hook_live = self.kb_hook.is_some();
        let main_hook_live = hook_live && MAIN_HK_HOOK_ARMED.load(Ordering::Relaxed);
        let win_v_hook_live = hook_live && WIN_V_HOOK_ARMED.load(Ordering::Relaxed);
        self.main_hotkey_via_reg
            || self.win_v_via_reg
            || main_hook_live
            || win_v_hook_live
            || self.is_sidebar_mode()
    }

    /// Synchronizes system tray icon presence live according to `ShowTrayIcon` (#25),
    /// with automatic anti-lockout fallback whenever no global wake path is active.
    fn sync_tray_icon_visibility(&mut self, notify_toast: bool) {
        if self.is_self_test {
            self.tray = None;
            return;
        }
        let want = self.state.settings_mgr.settings.show_tray_icon;
        let (effective_show, fell_back) =
            resolve_tray_icon_visibility(want, self.has_active_wake_path());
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
            }
            if notify_toast && fell_back {
                let lang = self.state.lang().to_string();
                self.state.set_toast(tr(&lang, "ToastTrayFallbackShown"));
            }
        } else if self.tray.take().is_some() && notify_toast {
            let lang = self.state.lang().to_string();
            self.state.set_toast(tr(&lang, "ToastTrayHiddenHint"));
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
        // is captured directly by WM_KEYDOWN / WM_SYSKEYDOWN instead of firing WM_HOTKEY!
        self.unregister_all_hotkeys();
    }

    fn cancel_recording_hotkey(&mut self) {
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

        if action.scope() == HotkeyScope::Global {
            let probe_id = BUILTIN_GLOBAL_HOTKEY_BASE;
            let ok = register_hotkey(self.hwnd, probe_id, parsed.win32_mods(), parsed.vk);
            if !ok {
                self.state.set_toast(tr(&lang, "HotkeysRegFailedToast"));
                self.invalidate();
                return true;
            }
            unregister_hotkey(self.hwnd, probe_id);
        }

        set_binding(&mut self.state.settings_mgr.settings, action, &gesture_str);
        let _ = self.state.settings_mgr.save();
        self.state.recording_hotkey = None;
        self.register_all_hotkeys();
        self.update_tray_tooltip();
        self.state
            .set_toast(tr_fmt1(&lang, "HotkeysSavedToast", &gesture_str));
        self.invalidate();
        true
    }

    fn execute_global_hotkey(&mut self, action: HotkeyAction) {
        let lang = self.state.lang().to_string();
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
                    let keep_open = !self.is_centered_mode() && self.state.is_pinned;
                    if self.visible && !keep_open {
                        self.dismiss_window(false);
                    }
                    if paste_plain_text_direct_to_target(&live_txt, target, &settings, &guard)
                        && self.visible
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
                play_pop_cue(&self.state.settings_mgr.settings);
                if self.visible {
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
                if !self.visible {
                    self.show_window(false);
                }
                self.state.focused = FocusedField::Scratchpad;
                self.activate_for_input();
                self.invalidate();
            }
            HotkeyAction::OpenLanSync => {
                if !self.visible {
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
                    if spawn_pin_image_window(Path::new(&img.full_image_path)) {
                        play_pop_cue(&self.state.settings_mgr.settings);
                        if self.visible {
                            self.state.set_toast(tr(&lang, "ToastPinOpened"));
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

    fn execute_in_app_hotkey(&mut self, action: HotkeyAction) -> bool {
        match action {
            HotkeyAction::InAppSearch => {
                let in_settings = (self.uses_compact_layout()
                    && self.state.sidebar_view == SidebarView::Settings)
                    || self.state.overlay == ActiveOverlay::CenteredSettings;
                if in_settings {
                    self.state.focused = FocusedField::SettingsSearch;
                } else {
                    if self.uses_compact_layout() {
                        self.state.sidebar_view = SidebarView::Clipboard;
                    }
                    self.state.overlay = ActiveOverlay::None;
                    self.state.focused = FocusedField::Search;
                }
                self.activate_for_input();
                self.invalidate();
                true
            }
            HotkeyAction::InAppPaste => {
                if !self.state.selected_card_ids.is_empty() {
                    self.dispatch_action(UiAction::MultiPasteMerged, 0.0);
                } else if let Some(it) = self.state.cards.get(self.state.selected_index).cloned() {
                    self.paste_item(&it, false);
                }
                true
            }
            HotkeyAction::InAppPastePlain => {
                if let Some(it) = self.state.cards.get(self.state.selected_index).cloned() {
                    self.paste_item(&it, true);
                }
                true
            }
            HotkeyAction::InAppCopy => {
                if !self.state.selected_card_ids.is_empty() {
                    self.dispatch_action(UiAction::MultiCopyMerged, 0.0);
                } else if let Some(it) = self.state.cards.get(self.state.selected_index).cloned() {
                    self.copy_item(&it, false);
                }
                true
            }
            HotkeyAction::InAppPin => {
                if let Some(id) = self.state.cards.get(self.state.selected_index).map(|c| c.id) {
                    self.dispatch_action(UiAction::CardTogglePin(id), 0.0);
                }
                true
            }
            HotkeyAction::InAppDelete => {
                if !self.state.selected_card_ids.is_empty() {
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
                if let Some(id) = self.state.cards.get(self.state.selected_index).map(|c| c.id) {
                    self.dispatch_action(UiAction::CardToggleMask(id), 0.0);
                }
                true
            }
            HotkeyAction::InAppPinScreen => {
                if let Some(id) = self.state.cards.get(self.state.selected_index).map(|c| c.id) {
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
                self.dispatch_action(UiAction::ToggleScratchpad, 0.0);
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
                if self.uses_compact_layout() && self.state.settings_mgr.settings.show_actions_module
                {
                    let next = if self.state.sidebar_view == SidebarView::Clipboard {
                        SidebarView::Actions
                    } else {
                        SidebarView::Clipboard
                    };
                    self.dispatch_action(UiAction::SwitchTab(next), 0.0);
                }
                true
            }
            HotkeyAction::InAppOpenSettings => {
                self.dispatch_action(UiAction::OpenSettings, 0.0);
                true
            }
            HotkeyAction::InAppEditCard => {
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
        let dpi = (mon.dpi_scale_x as f32).max(1.0);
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
        let dpi = (mon.dpi_scale_x as f32).max(1.0);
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
        let keep_open = !self.is_centered_mode() && self.state.is_pinned;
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
            let cleaned = prepare_queue_item_for_paste(&res.item, trim_nl);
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
        if !self.visible {
            let fg = record_foreground_window();
            if !fg.0.is_null() && fg != self.hwnd {
                self.state.target_hwnd = fg;
            }
        }
        if let Some(res) = self.state.paste_queue.take_next() {
            let trim_nl = self.state.settings_mgr.settings.queue_trim_trailing_newline;
            let mask_sens = self.state.settings_mgr.settings.auto_mask_sensitive_data;
            let cleaned = prepare_queue_item_for_paste(&res.item, trim_nl);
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
        if !self.visible {
            let fg = record_foreground_window();
            if !fg.0.is_null() && fg != self.hwnd {
                self.state.target_hwnd = fg;
            }
        }
        let items = self.state.paste_queue.take_all_in_order();
        let total = items.len();
        if self.state.paste_queue.is_empty() {
            self.state.queue_expanded = false;
        }
        self.sync_queue_runtime_state();
        let target = self.state.target_hwnd;
        let settings = self.state.settings_mgr.settings.clone();
        let guard = self.state.clip_guard.clone();
        let keep_open = !self.is_centered_mode() && self.state.is_pinned;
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
                self.dpi_scale = mon.dpi_scale_x.max(1.0) as f32;
                let wr = mon.work_rect;
                let sb_w_dip = s.sidebar_width_dip.clamp(320, 560) as f32;
                let w = (sb_w_dip * self.dpi_scale).round() as i32;
                let (y, h) = compute_sidebar_vertical_span(
                    wr,
                    s.sidebar_height_percent,
                    &s.sidebar_vertical_align,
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
                self.dpi_scale = mon.dpi_scale_x.max(1.0) as f32;
                let wr = mon.work_rect;
                let work_w = (wr.right - wr.left).max(420);
                let work_h = (wr.bottom - wr.top).max(380);
                let dip_w = s.centered_width_dip.clamp(420, 1400) as f32;
                let dip_h = s.centered_height_dip.clamp(380, 1050) as f32;
                let w = ((dip_w * self.dpi_scale).round() as i32).min((work_w - 16).max(320));
                let h = ((dip_h * self.dpi_scale).round() as i32).min((work_h - 16).max(300));
                let x = wr.left + (work_w - w) / 2;
                let y = wr.top + (work_h - h) / 2;
                (mon, x, x, y, w, h)
            }
            HostWindowMode::Cursor => {
                let (anchor, caret_h) = resolve_cursor_wakeup_anchor_ex(s.prefer_text_caret);
                let (dip_w, dip_h) = if s.cursor_uses_wide() {
                    (
                        s.cursor_wide_width_dip.clamp(420, 1400),
                        s.cursor_wide_height_dip.clamp(360, 1050),
                    )
                } else {
                    (
                        s.cursor_compact_width_dip.clamp(320, 560),
                        s.cursor_compact_height_dip.clamp(360, 980),
                    )
                };
                let anchor_mode = CursorAnchorMode::from_setting(&s.cursor_anchor);
                let (mon, x, y, w, h) = compute_cursor_popup_rect_for_anchor(
                    anchor,
                    caret_h,
                    dip_w as f32,
                    dip_h as f32,
                    anchor_mode,
                );
                self.dpi_scale = mon.dpi_scale_x.max(1.0) as f32;
                (mon, x, x, y, w, h)
            }
        }
    }

    fn apply_sidebar_geometry_live(&mut self) {
        if self.is_sidebar_mode() && self.visible {
            self.cancel_hover_preview();
            let (_, _, tx, y, w, h) = self.compute_target_geometry();
            unsafe {
                let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, tx, y, w, h, SWP_NOACTIVATE);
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
    }

    /// Smoothly morphs the live Cursor popover between Compact <-> Wide around its current center.
    fn apply_cursor_panel_style_live(&mut self, style: &str) {
        let want_wide = style.eq_ignore_ascii_case("Wide");
        let was_wide = self.uses_wide_layout();
        self.state.settings_mgr.settings.cursor_panel_style = if want_wide {
            "Wide".to_string()
        } else {
            "Compact".to_string()
        };
        let _ = self.state.settings_mgr.save();

        // Preserve active Settings / Hotkeys view across Compact <-> Wide switch!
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
            self.cancel_hover_preview();
            self.snap_open_anim_if_active();
            let anchor = get_window_rect(self.hwnd)
                .map(|r| POINT {
                    x: (r.left + r.right) / 2,
                    y: (r.top + r.bottom) / 2,
                })
                .or_else(get_cursor_pos)
                .unwrap_or(POINT { x: 400, y: 300 });
            let s = &self.state.settings_mgr.settings;
            let (dip_w, dip_h) = if want_wide {
                (
                    s.cursor_wide_width_dip.clamp(420, 1400),
                    s.cursor_wide_height_dip.clamp(360, 1050),
                )
            } else {
                (
                    s.cursor_compact_width_dip.clamp(320, 560),
                    s.cursor_compact_height_dip.clamp(360, 980),
                )
            };
            let (mon, x, y, w, h) = compute_cursor_popup_rect(anchor, dip_w as f32, dip_h as f32, true);
            self.dpi_scale = mon.dpi_scale_x.max(1.0) as f32;
            self.state.pills_scroll_x = 0.0;
            self.state.tags_scroll_x = 0.0;
            self.hover_pt = None;
            unsafe {
                let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, x, y, w, h, SWP_NOACTIVATE);
            }
            self.paint_with_opts(
                Some(POINT { x, y }),
                Some((w.max(1) as u32, h.max(1) as u32)),
                255,
                false,
            );
            unsafe {
                let _ = ValidateRect(self.hwnd, None);
            }
        }
    }

    fn apply_reset_window_sizes_live(&mut self) {
        self.state.settings_mgr.settings.reset_window_sizes();
        let _ = self.state.settings_mgr.save();
        let lang = self.state.lang().to_string();
        self.state.set_toast(tr(&lang, "ToastWindowSizesReset"));

        if self.visible {
            self.cancel_hover_preview();
            self.snap_open_anim_if_active();
            match self.window_mode() {
                HostWindowMode::Sidebar => {
                    self.apply_sidebar_geometry_live();
                }
                HostWindowMode::Centered => {
                    let (_, _, x, y, w, h) = self.compute_target_geometry();
                    unsafe {
                        let _ = SetWindowPos(self.hwnd, HWND_TOP, x, y, w, h, SWP_NOACTIVATE);
                    }
                    self.paint();
                    unsafe {
                        let _ = ValidateRect(self.hwnd, None);
                    }
                }
                HostWindowMode::Cursor => {
                    let anchor = get_window_rect(self.hwnd)
                        .map(|r| POINT {
                            x: (r.left + r.right) / 2,
                            y: (r.top + r.bottom) / 2,
                        })
                        .or_else(get_cursor_pos)
                        .unwrap_or(POINT { x: 400, y: 300 });
                    let s = &self.state.settings_mgr.settings;
                    let (dip_w, dip_h) = if s.cursor_uses_wide() {
                        (s.cursor_wide_width_dip, s.cursor_wide_height_dip)
                    } else {
                        (s.cursor_compact_width_dip, s.cursor_compact_height_dip)
                    };
                    let (mon, x, y, w, h) = compute_cursor_popup_rect(anchor, dip_w as f32, dip_h as f32, true);
                    self.dpi_scale = mon.dpi_scale_x.max(1.0) as f32;
                    unsafe {
                        let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, x, y, w, h, SWP_NOACTIVATE);
                    }
                    self.paint();
                    unsafe {
                        let _ = ValidateRect(self.hwnd, None);
                    }
                }
            }
        }
    }

    fn persist_current_window_size(&mut self) {
        let Some(wr) = get_window_rect(self.hwnd) else {
            return;
        };
        let px_w = (wr.right - wr.left).max(1);
        let px_h = (wr.bottom - wr.top).max(1);
        let dip_w = (px_w as f32 / self.dpi_scale).round() as i32;
        let dip_h = (px_h as f32 / self.dpi_scale).round() as i32;
        let mode = self.window_mode();
        let wide = self.uses_wide_layout();
        let s = &mut self.state.settings_mgr.settings;
        match mode {
            HostWindowMode::Sidebar => {
                s.sidebar_width_dip = dip_w.clamp(320, 560);
            }
            HostWindowMode::Centered => {
                s.centered_width_dip = dip_w.clamp(420, 1400);
                s.centered_height_dip = dip_h.clamp(380, 1050);
            }
            HostWindowMode::Cursor => {
                if wide {
                    s.cursor_wide_width_dip = dip_w.clamp(420, 1400);
                    s.cursor_wide_height_dip = dip_h.clamp(360, 1050);
                } else {
                    s.cursor_compact_width_dip = dip_w.clamp(320, 560);
                    s.cursor_compact_height_dip = dip_h.clamp(360, 980);
                }
            }
        }
        let _ = self.state.settings_mgr.save();
        let cols = if wide {
            Some(if dip_w < 540 {
                1
            } else if dip_w >= 960 {
                3
            } else {
                2
            })
        } else {
            None
        };
        self.state.set_resize_badge(dip_w, dip_h, cols);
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
        let mon_w = (mon.work_rect.right - mon.work_rect.left).max(400);
        let mon_h = (mon.work_rect.bottom - mon.work_rect.top).max(360);

        let min_w = (min_dip_w as f32 * self.dpi_scale).round() as i32;
        let max_w = ((max_dip_w as f32 * self.dpi_scale).round() as i32)
            .min(mon_w)
            .max(min_w);
        let min_h = (min_dip_h as f32 * self.dpi_scale).round() as i32;
        let max_h = ((max_dip_h as f32 * self.dpi_scale).round() as i32)
            .min(mon_h)
            .max(min_h);

        let mut l = rz.start_rect.left;
        let mut t = rz.start_rect.top;
        let mut r = rz.start_rect.right;
        let mut b = rz.start_rect.bottom;

        match rz.edge {
            HTLEFT | HTTOPLEFT | HTBOTTOMLEFT => {
                l = (rz.start_rect.left + dx).clamp(r - max_w, r - min_w);
            }
            HTRIGHT | HTTOPRIGHT | HTBOTTOMRIGHT => {
                r = (rz.start_rect.right + dx).clamp(l + min_w, l + max_w);
            }
            _ => {}
        }

        if !self.is_sidebar_mode() {
            match rz.edge {
                HTTOP | HTTOPLEFT | HTTOPRIGHT => {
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

    fn apply_resize_rect(&mut self, next: RECT, show_badge: bool) {
        let new_w = (next.right - next.left).max(1);
        let new_h = (next.bottom - next.top).max(1);
        if show_badge {
            let dip_w = (new_w as f32 / self.dpi_scale).round() as i32;
            let dip_h = (new_h as f32 / self.dpi_scale).round() as i32;
            let cols = if self.uses_wide_layout() {
                Some(if dip_w < 540 {
                    1
                } else if dip_w >= 960 {
                    3
                } else {
                    2
                })
            } else {
                None
            };
            self.state.set_resize_badge(dip_w, dip_h, cols);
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
            if let Some(pending) = rz.pending_rect {
                if pending != rz.last_rect {
                    self.apply_resize_rect(pending, true);
                }
            }
            self.persist_current_window_size();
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
        } else {
            self.state.resize_badge = None;
            if get_window_rect(self.hwnd) != Some(rz.start_rect) {
                self.apply_resize_rect(rz.start_rect, false);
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
        match self.state.hit_test(dip_x, dip_y) {
            None => !self.is_sidebar_mode(),
            Some((_, z)) => match z.action {
                UiAction::DragWindowHeader => !self.is_sidebar_mode(),
                UiAction::FocusField(FocusedField::None) => !self.is_sidebar_mode(),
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
            let cur_ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            if (cur_ex & (WS_EX_NOACTIVATE.0 as isize)) != 0 {
                SetWindowLongPtrW(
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
        self.in_modal_dialog = true;
        self.activate_for_uipi_drag_if_needed();
        let uipi_no_async_key = unsafe { !is_primary_mouse_down() };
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
                self.apply_resize_rect(next, true);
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
        self.in_modal_dialog = true;
        self.activate_for_uipi_drag_if_needed();
        let start_scroll_y = self.state.get_scroll_y(target);
        let (grab_offset_y, immediate_jump) = resolve_scrollbar_mousedown(&sb, dip_y);
        let uipi_no_async_key = unsafe { !is_primary_mouse_down() };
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
        if let Some(jump_y) = immediate_jump {
            self.state.set_scroll_y(target, jump_y);
        }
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

            let _ = KillTimer(self.hwnd, TIMER_DRAG_TRACK);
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
            && self.state.settings_mgr.settings.enable_hover_preview
            && self.state.overlay == ActiveOverlay::None
            && !(self.uses_compact_layout() && self.state.sidebar_view != SidebarView::Clipboard)
            && self.state.dragging_slider.is_none()
            && self.active_scrollbar.is_none()
            && self.drag_candidate.is_none()
            && self.state.card_reorder.is_none()
            && self.active_window_move.is_none()
            && self.alt_drag_paste.is_none()
    }

    fn run_ole_drag_for_idx(&mut self, idx: usize) {
        let Some(item) = self.state.cards.get(idx).cloned() else {
            return;
        };
        self.in_modal_dialog = true;
        unsafe {
            // Temporarily lift WS_EX_NOACTIVATE (without activating) so OLE DoDragDrop
            // tracks cross-process drop targets cleanly on Windows 10/11.
            let prev_ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            let had_noact = (prev_ex & (WS_EX_NOACTIVATE.0 as isize)) != 0;
            if had_noact {
                SetWindowLongPtrW(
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
                    if target_idx != drag.current_index && drag.current_index < self.state.cards.len()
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
        let Some(item) = self.state.cards.get(idx).cloned() else {
            return;
        };
        let multi_items = if self.state.selected_card_ids.len() >= 2
            && self.state.selected_card_ids.contains(&item.id)
        {
            self.state.selected_multi_items()
        } else {
            Vec::new()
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

        let keep_open = (!self.is_centered_mode() && self.state.is_pinned)
            || (self.is_centered_mode() && !self.state.settings_mgr.settings.hide_on_deactivate);
        if !keep_open {
            self.dismiss_window(false);
        } else {
            self.state.set_toast(tr(&lang, "ToastAltDragPasted"));
            self.invalidate();
        }
        drop_paste_at_cursor_with_followup(
            target_hwnd,
            &self.state.settings_mgr.settings,
            seq_followup,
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
        if let Some(ref mut gfx) = self.gfx {
            gfx.set_font_size_percent(font_pct);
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
            !self.is_sidebar_mode(),
            &mon,
            self.dpi_scale,
        );
    }

    fn install_outside_mouse_hook(&mut self) {
        if self.mouse_hook.is_some() {
            return;
        }
        ACTIVE_HOOK_HWND.store(self.hwnd.0 as isize, Ordering::SeqCst);
        unsafe {
            let hmod: windows::Win32::Foundation::HINSTANCE = GetModuleHandleW(None)
                .map(Into::into)
                .unwrap_or_default();
            if let Ok(hh) = SetWindowsHookExW(WH_MOUSE_LL, Some(low_level_mouse_proc), hmod, 0) {
                self.mouse_hook = Some(hh);
            }
        }
    }

    fn uninstall_outside_mouse_hook(&mut self) {
        ACTIVE_HOOK_HWND.store(0, Ordering::SeqCst);
        if let Some(hh) = self.mouse_hook.take() {
            unsafe {
                let _ = UnhookWindowsHookEx(hh);
            }
        }
    }

    fn ensure_noactivate_style(&self) {
        unsafe {
            let cur_ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            if (cur_ex & (WS_EX_NOACTIVATE.0 as isize)) == 0 {
                SetWindowLongPtrW(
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
        self.uninstall_noactivate_kb_hook();
        unsafe {
            let cur_ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            if (cur_ex & (WS_EX_NOACTIVATE.0 as isize)) != 0 {
                SetWindowLongPtrW(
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

    fn sync_kb_hook(&mut self) {
        let need_hook = KB_HOOK_ARMED.load(Ordering::SeqCst)
            || WIN_V_HOOK_ARMED.load(Ordering::SeqCst)
            || MAIN_HK_HOOK_ARMED.load(Ordering::SeqCst)
            || REG_ALT_MASK_ARMED.load(Ordering::SeqCst)
            || QUEUE_NEXT_HK_ARMED.load(Ordering::SeqCst);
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
            if let Some(hh) = self.kb_hook.take() {
                unsafe {
                    let _ = UnhookWindowsHookEx(hh);
                }
            }
        }
    }

    fn sync_noactivate_kb_flags(&self) {
        let sticky = self.state.is_pinned
            || (self.is_centered_mode() && !self.state.settings_mgr.settings.hide_on_deactivate);
        let multi = self.state.multi_select_mode || !self.state.selected_card_ids.is_empty();
        KB_HOOK_STICKY.store(sticky, Ordering::Relaxed);
        KB_HOOK_MULTI_SELECT.store(multi, Ordering::Relaxed);
    }

    fn install_noactivate_kb_hook(&mut self) {
        self.sync_noactivate_kb_flags();
        KB_HOOK_ARMED.store(true, Ordering::SeqCst);
        self.sync_kb_hook();
        self.update_tray_tooltip();
    }

    fn uninstall_noactivate_kb_hook(&mut self) {
        KB_HOOK_ARMED.store(false, Ordering::SeqCst);
        KB_HOOK_MULTI_SELECT.store(false, Ordering::Relaxed);
        KB_HOOK_FROM_HOTKEY.store(false, Ordering::Relaxed);
        self.sync_kb_hook();
        self.update_tray_tooltip();
    }

    fn uninstall_all_kb_hooks(&mut self) {
        KB_HOOK_ARMED.store(false, Ordering::SeqCst);
        KB_HOOK_STICKY.store(false, Ordering::Relaxed);
        KB_HOOK_MULTI_SELECT.store(false, Ordering::Relaxed);
        KB_HOOK_FROM_HOTKEY.store(false, Ordering::Relaxed);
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
        self.sync_kb_hook();
        self.update_tray_tooltip();
    }

    fn handle_noactivate_key(&mut self, vk: u16, mods: isize) {
        if !self.visible || self.in_modal_dialog || unsafe { IsIconic(self.hwnd).as_bool() } {
            return;
        }
        self.snap_open_anim_if_active();
        let ctrl = (mods & 1) != 0;
        let shift = (mods & 4) != 0;

        if vk == VK_ESCAPE.0 {
            if self.alt_drag_paste.is_some() {
                unsafe {
                    let _ = ReleaseCapture();
                }
                self.cancel_alt_drag_paste(true);
                return;
            }
            self.cancel_hover_preview();
            if self.state.overlay == ActiveOverlay::CenteredHotkeys {
                self.state.overlay = ActiveOverlay::CenteredSettings;
                self.invalidate();
            } else if self.state.overlay != ActiveOverlay::None {
                self.state.overlay = ActiveOverlay::None;
                self.state.focused = FocusedField::None;
                self.invalidate();
            } else if self.uses_compact_layout() && self.state.sidebar_view == SidebarView::Hotkeys
            {
                self.state.sidebar_view = SidebarView::Settings;
                self.invalidate();
            } else if self.uses_compact_layout() && self.state.sidebar_view == SidebarView::Settings
            {
                self.state.sidebar_view = SidebarView::Clipboard;
                self.invalidate();
            } else if self.state.multi_select_mode || !self.state.selected_card_ids.is_empty() {
                self.state.clear_multi_select();
                self.invalidate();
            } else if !self.state.search_input.text.is_empty() {
                self.dispatch_action(UiAction::ClearSearch, 0.0);
            } else {
                self.dismiss_window(true);
            }
            return;
        }

        if ctrl && vk == b'F' as u16 {
            let in_settings = (self.uses_compact_layout()
                && self.state.sidebar_view == SidebarView::Settings)
                || self.state.overlay == ActiveOverlay::CenteredSettings;
            if in_settings {
                self.state.focused = FocusedField::SettingsSearch;
            } else {
                if self.uses_compact_layout() {
                    self.state.sidebar_view = SidebarView::Clipboard;
                }
                self.state.overlay = ActiveOverlay::None;
                self.state.focused = FocusedField::Search;
            }
            self.activate_for_input();
            self.invalidate();
            return;
        }

        // Only run list navigation/paste while viewing clipboard cards (not inside Settings/Overlays)
        if self.state.overlay != ActiveOverlay::None
            || (self.uses_compact_layout() && self.state.sidebar_view != SidebarView::Clipboard)
        {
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

        let n = self.state.cards.len();
        if n == 0 {
            return;
        }
        let cols = if self.uses_compact_layout() {
            1
        } else {
            self.state.wide_cols.max(1)
        };
        let row_pitch = if self.state.settings_mgr.settings.compact_list_mode {
            40.0
        } else {
            96.0
        };
        if vk == VK_DOWN.0 {
            self.state.selected_index = (self.state.selected_index + cols).min(n - 1);
            let est_y = (self.state.selected_index / cols) as f32 * row_pitch;
            if est_y > self.state.list_scroll_y + 380.0 {
                self.state.list_scroll_y = (est_y - 320.0).clamp(0.0, self.state.list_max_scroll);
            }
            self.invalidate();
        } else if vk == VK_UP.0 {
            self.state.selected_index = self.state.selected_index.saturating_sub(cols);
            let est_y = (self.state.selected_index / cols) as f32 * row_pitch;
            if est_y < self.state.list_scroll_y {
                self.state.list_scroll_y = est_y.clamp(0.0, self.state.list_max_scroll);
            }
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

    fn show_window(&mut self, open_settings: bool) {
        self.show_window_ex(open_settings, false);
    }

    fn show_window_ex(&mut self, open_settings: bool, arm_kb_nav: bool) {
        // Always cancel any stale drag/resize/close animation before presenting so show NEVER stalls!
        self.window_anim = None;
        stop_vsync_anim_pacer(self.hwnd);
        self.finish_active_resize(false);
        self.finish_window_move(true);
        self.finish_scrollbar_drag(true);
        self.cancel_alt_drag_paste(false);
        self.drag_candidate = None;
        self.pending_multi_toggle = None;
        self.pending_single_click_paste = None;
        self.pending_dblclk_paste = None;
        self.in_modal_dialog = false;

        let fg = record_foreground_window();
        if !fg.0.is_null() && fg != self.hwnd {
            self.state.target_hwnd = fg;
        }
        if self.db_dirty {
            self.state.reload_all();
            self.db_dirty = false;
        }
        self.state.memory_text = get_formatted_memory_usage();

        if open_settings {
            self.state.refresh_storage_usage();
            if self.uses_compact_layout() {
                self.state.sidebar_view = SidebarView::Settings;
            } else {
                self.state.overlay = ActiveOverlay::CenteredSettings;
            }
        }

        let want_mode = self.window_mode();
        if self.styled_mode != want_mode {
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
        }
        let fg_is_transient_popup = is_foreground_transient_popup(fg);
        // Keep WS_EX_NOACTIVATE active unless user explicitly opted into auto-focusing Search on open
        // AND the foreground app does NOT have a light-dismiss transient popup open (e.g. Excel AutoFilter)!
        let want_auto_focus = !open_settings
            && !fg_is_transient_popup
            && self.state.settings_mgr.settings.auto_focus_search_on_open
            && self.state.overlay == ActiveOverlay::None
            && !(self.uses_compact_layout() && self.state.sidebar_view != SidebarView::Clipboard);
        if want_auto_focus {
            self.state.focused = FocusedField::Search;
        }
        self.ensure_noactivate_style();

        let anim_enabled = self.state.settings_mgr.settings.enable_window_animations;
        let was_visible = self.visible
            && unsafe { IsWindowVisible(self.hwnd).as_bool() && !IsIconic(self.hwnd).as_bool() };
        let exact_sz = Some((w.max(1) as u32, h.max(1) as u32));

        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_IDLE_TRIM);
            match want_mode {
                HostWindowMode::Sidebar => {
                    let off_rect = RECT {
                        left: off_x,
                        top: y,
                        right: off_x + w,
                        bottom: y + h,
                    };
                    // Multi-monitor internal seam guard (Issue #19): if off_x falls inside an
                    // adjacent display, NEVER slide across the monitor bezel! Stay strictly inside
                    // `mon` and fade smoothly in-place at `(target_x, y)`.
                    let crosses_other_monitor =
                        does_rect_intersect_other_monitor(off_rect, mon.monitor_rect);
                    if !was_visible && anim_enabled && !crosses_other_monitor {
                        // Place off-screen at final size & pre-render full Direct2D frame BEFORE sliding;
                        // SW_SHOWNOACTIVATE guarantees the active foreground app NEVER loses focus!
                        let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, off_x, y, w, h, SWP_NOACTIVATE);
                        if self.uses_layered_surface() {
                            self.paint_with_opts(Some(POINT { x: off_x, y }), exact_sz, 255, false);
                            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                        } else {
                            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                            self.paint();
                        }
                        let _ = ValidateRect(self.hwnd, None);

                        self.window_anim = Some(WindowAnim::SidebarSlide {
                            start_x: off_x,
                            target_x,
                            y,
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
                    let was_iconic = IsIconic(self.hwnd).as_bool();
                    if was_iconic {
                        let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                    }
                    let lift_px = (12.0 * self.dpi_scale).round() as i32;
                    if !was_visible && anim_enabled {
                        let start_y = y + lift_px;
                        let _ = SetWindowPos(self.hwnd, HWND_TOP, target_x, start_y, w, h, SWP_NOACTIVATE);
                        self.paint_with_opts(Some(POINT { x: target_x, y: start_y }), exact_sz, 24, false);
                        let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                        let _ = SetWindowPos(self.hwnd, HWND_TOP, target_x, start_y, w, h, SWP_NOACTIVATE);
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
                            let _ = SetWindowPos(self.hwnd, HWND_TOP, target_x, y, w, h, SWP_NOACTIVATE);
                            self.paint_with_opts(Some(POINT { x: target_x, y }), exact_sz, 255, false);
                        }
                    } else {
                        let _ = SetWindowPos(self.hwnd, HWND_TOP, target_x, y, w, h, SWP_NOACTIVATE);
                        self.paint_with_opts(Some(POINT { x: target_x, y }), exact_sz, 255, false);
                        let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                        let _ = SetWindowPos(self.hwnd, HWND_TOP, target_x, y, w, h, SWP_NOACTIVATE);
                        let _ = ValidateRect(self.hwnd, None);
                    }
                }
            }

            self.visible = true;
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
                    let _ = KillTimer(self.hwnd, TIMER_CLICK_OUTSIDE);
                    if self.state.settings_mgr.settings.hide_on_deactivate {
                        self.install_outside_mouse_hook();
                    } else {
                        self.uninstall_outside_mouse_hook();
                    }
                }
            }
            KB_HOOK_FROM_HOTKEY.store(arm_kb_nav, Ordering::SeqCst);
            if want_auto_focus {
                self.activate_for_input();
                self.install_noactivate_kb_hook();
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
        }

        play_pop_cue(&self.state.settings_mgr.settings);
    }

    fn hide_window(&mut self, animate: bool) {
        let os_visible = unsafe { IsWindowVisible(self.hwnd).as_bool() };
        if !self.visible && !os_visible && self.window_anim.is_none() {
            return;
        }
        // Immediately disarm no-activate keyboard capture the instant hide begins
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
        self.cancel_hover_preview();
        self.finish_active_resize(false);
        self.finish_card_reorder(false);
        self.finish_window_move(true);
        self.finish_scrollbar_drag(true);
        self.cancel_alt_drag_paste(false);
        self.drag_candidate = None;
        self.pending_multi_toggle = None;
        self.in_modal_dialog = false;
        self.state.focused = FocusedField::None;
        self.state.dragging_slider = None;
        self.hover_pt = None;
        self.hover_hand_cursor = false;
        self.suppress_edge_wake_until_exit = true;

        self.uninstall_outside_mouse_hook();
        self.uninstall_noactivate_kb_hook();
        self.drag_restore_fg = None;
        self.pending_single_click_paste = None;
        self.pending_dblclk_paste = None;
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
                let y = cur_rect.top;
                let off_x = if self.active_dock_left {
                    cur_mon.work_rect.left - w
                } else {
                    cur_mon.work_rect.right
                };
                let off_rect = RECT {
                    left: off_x,
                    top: y,
                    right: off_x + w,
                    bottom: y + h,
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
                        self.anim_gen = start_vsync_anim_pacer(self.hwnd);
                        self.visible = false;
                    } else {
                        self.finish_hide_cleanup();
                    }
                } else {
                    self.window_anim = Some(WindowAnim::SidebarSlide {
                        start_x: cur_rect.left,
                        target_x: off_x,
                        y,
                        started_at: Instant::now(),
                        duration_ms: 115.0,
                        hide_on_finish: true,
                    });
                    self.anim_gen = start_vsync_anim_pacer(self.hwnd);
                    self.visible = false;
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
                self.anim_gen = start_vsync_anim_pacer(self.hwnd);
                self.visible = false;
            } else {
                self.finish_hide_cleanup();
            }
        } else {
            self.finish_hide_cleanup();
        }
    }

    fn finish_hide_cleanup(&mut self) {
        self.cancel_hover_preview();
        self.window_anim = None;
        stop_vsync_anim_pacer(self.hwnd);
        self.uninstall_outside_mouse_hook();
        self.uninstall_noactivate_kb_hook();
        self.drag_restore_fg = None;
        self.pending_single_click_paste = None;
        self.pending_dblclk_paste = None;
        self.in_modal_dialog = false;
        self.ensure_noactivate_style();
        self.visible = false;
        self.hover_hand_cursor = false;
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
    }

    /// Immediately finishes an active open animation so user clicks/keys never feel delayed.
    fn snap_open_anim_if_active(&mut self) {
        let Some(anim) = self.window_anim else {
            return;
        };
        match anim {
            WindowAnim::SidebarSlide {
                target_x,
                y,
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
                        y,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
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
            }
            _ => {}
        }
    }

    /// Minimizes Centered mode cleanly onto the Windows Taskbar (keeps the Taskbar icon alive,
    /// NEVER retracts to the system tray). When `activate_next` is false (e.g. clicking outside onto
    /// another app), uses `SW_SHOWMINNOACTIVE` so focus of the user's clicked window is never disturbed.
    fn minimize_centered_to_taskbar(&mut self, activate_next: bool) {
        let os_visible = unsafe { IsWindowVisible(self.hwnd).as_bool() };
        if !self.is_centered_mode() || (!self.visible && !os_visible) {
            return;
        }
        self.window_anim = None;
        stop_vsync_anim_pacer(self.hwnd);
        self.cancel_recording_hotkey();
        self.cancel_hover_preview();
        self.finish_active_resize(false);
        self.finish_window_move(true);
        self.finish_scrollbar_drag(true);
        self.cancel_alt_drag_paste(false);
        self.state.focused = FocusedField::None;
        self.state.dragging_slider = None;
        self.hover_pt = None;
        self.uninstall_outside_mouse_hook();
        self.uninstall_noactivate_kb_hook();
        self.drag_restore_fg = None;
        self.pending_single_click_paste = None;
        self.pending_dblclk_paste = None;
        self.ensure_noactivate_style();
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_MEM_REFRESH);
            let _ = KillTimer(self.hwnd, TIMER_HW_SYNC);
            let _ = KillTimer(self.hwnd, TIMER_CLICK_OUTSIDE);
            let _ = SetTimer(self.hwnd, TIMER_IDLE_TRIM, 5000, None);
        }
        let prev_modal = self.in_modal_dialog;
        self.in_modal_dialog = true;
        unsafe {
            let cmd = if activate_next {
                SW_MINIMIZE
            } else {
                SW_SHOWMINNOACTIVE
            };
            let _ = ShowWindow(self.hwnd, cmd);
        }
        self.in_modal_dialog = prev_modal;
    }

    /// Context-aware soft dismiss: hides Sidebar & Cursor popovers cleanly to tray, while keeping
    /// Centered mode saved as a minimized window on the Windows Taskbar instead of retracting to tray.
    fn dismiss_window(&mut self, animate: bool) {
        if self.is_centered_mode() {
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
            ToggleDecision::MinimizeCentered => self.minimize_centered_to_taskbar(false),
        }
    }

    fn sync_hw_timer(&mut self) {
        let need_hw = self.visible
            && self.uses_compact_layout()
            && self.state.settings_mgr.settings.show_actions_module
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
                y,
                started_at,
                duration_ms,
                hide_on_finish,
            } => {
                let t = (started_at.elapsed().as_secs_f32() * 1000.0 / duration_ms).clamp(0.0, 1.0);
                let eased = 1.0 - (1.0 - t).powi(3);
                let cur_x = start_x + ((target_x - start_x) as f32 * eased).round() as i32;
                unsafe {
                    let _ = SetWindowPos(
                        self.hwnd,
                        HWND_TOPMOST,
                        cur_x,
                        y,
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
                    }
                }
            }
        }
    }

    fn poll_click_outside(&mut self) {
        if !self.visible
            || self.in_modal_dialog
            || self.state.dragging_slider.is_some()
            || self.active_scrollbar.is_some()
            || self.drag_candidate.is_some()
        {
            return;
        }
        let should_auto_hide = if self.is_centered_mode() {
            self.state.settings_mgr.settings.hide_on_deactivate
        } else {
            !self.state.is_pinned && self.state.overlay == ActiveOverlay::None
        };
        if !should_auto_hide {
            return;
        }
        let down = unsafe {
            ((GetAsyncKeyState(VK_LBUTTON.0 as i32) | GetAsyncKeyState(VK_RBUTTON.0 as i32)) as u16
                & 0x8000)
                != 0
        };
        let just_pressed = down && !self.prev_mouse_down;
        self.prev_mouse_down = down;

        if !just_pressed || self.shown_at.elapsed().as_millis() < 160 {
            return;
        }
        if let (Some(pt), Some(wr)) = (get_cursor_pos(), get_window_rect(self.hwnd)) {
            let inside = pt.x >= wr.left && pt.x <= wr.right && pt.y >= wr.top && pt.y <= wr.bottom;
            if !inside {
                self.dismiss_window(true);
            }
        }
    }

    fn poll_edge_wake(&mut self) {
        // Edge-hover wake & edge mouse-away retract ONLY apply to Sidebar mode — ZERO accidental triggers in Cursor or Centered!
        if !self.is_sidebar_mode()
            || self.in_modal_dialog
            || self.state.dragging_slider.is_some()
            || self.active_scrollbar.is_some()
            || self.drag_candidate.is_some()
            || self.state.card_reorder.is_some()
        {
            self.edge_hover_started_at = None;
            self.outside_hover_ticks = 0;
            return;
        }
        let s = self.state.settings_mgr.settings.clone();
        let Some(pt) = get_cursor_pos() else {
            return;
        };
        let is_auto = s.dock_edge.eq_ignore_ascii_case("Auto");
        let cfg_left = s.dock_edge.eq_ignore_ascii_case("Left");

        // Scenario 1: Hidden -> monitor screen edge hot-zone to slide out
        if !self.visible {
            self.outside_hover_ticks = 0;
            let mon = get_target_monitor_bounds(&s.monitor_strategy);
            if !eval_edge_rearm_hysteresis(
                &mut self.suppress_edge_wake_until_exit,
                pt.x,
                mon.monitor_rect.left,
                mon.monitor_rect.right,
                16,
            ) {
                self.edge_hover_started_at = None;
                return;
            }
            if self.last_hide_at.elapsed().as_millis() < 350 || s.is_manual_dnd_mode {
                self.edge_hover_started_at = None;
                return;
            }
            let (sb_y, sb_h) = compute_sidebar_vertical_span(
                mon.work_rect,
                s.sidebar_height_percent,
                &s.sidebar_vertical_align,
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
                    let delay_ms = s.effective_sidebar_edge_delay_ms();
                    if check_edge_dwell_ready(
                        &mut self.edge_hover_started_at,
                        side_left,
                        delay_ms,
                        Instant::now(),
                    ) {
                        if s.enable_fullscreen_dnd && is_foreground_fullscreen_or_game() {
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
                // Check both sides horizontally so moving across an internal dual-monitor seam onto
                // the neighboring monitor retracts cleanly too, while keeping cursor parked on the
                // active dock edge from fighting vertical bounds.
                let x_outside = pt.x < wr.left - 28 || pt.x > wr.right + 28;
                let on_active_edge = if self.active_dock_left {
                    pt.x <= wr.left + 8 && pt.x >= wr.left - 4
                } else {
                    pt.x >= wr.right - 8 && pt.x <= wr.right + 4
                };
                let y_outside = !on_active_edge && (pt.y < wr.top - 28 || pt.y > wr.bottom + 28);
                let moved_outside = x_outside || y_outside;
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
        let Some(mut item) = capture_current_clipboard(
            &self.state.settings_mgr.settings,
            &self.state.clip_guard,
        ) else {
            return;
        };

        let actively_shown = self.visible && unsafe { !IsIconic(self.hwnd).as_bool() };
        let s = &self.state.settings_mgr.settings;
        if s.deduplicate_on_copy {
            if let Ok(Some(promoted)) = self.state.db.promote_duplicate_by_hash(
                &item.sha256,
                &item.source_app,
                &item.source_process,
            ) {
                if actively_shown && self.state.card_reorder.is_none() {
                    self.state.reload_all();
                    self.invalidate();
                } else {
                    self.db_dirty = true;
                }
                self.collect_external_batch_item(promoted);
                return;
            }
        } else if self.state.db.get_latest_item_hash().as_deref() == Some(item.sha256.as_str()) {
            self.collect_external_batch_item(item);
            return;
        }

        let Ok(new_id) = self.state.db.insert_item(&mut item) else {
            return;
        };
        self.db_dirty = true;
        let _ = self
            .state
            .db
            .prune_old_items_and_orphan_images(s.max_history_count);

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
                let is_code = detect_is_code(&text);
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
                    item_type: if is_code { "Code" } else { "Text" }.to_string(),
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

    fn copy_item(&mut self, item: &ClipboardItem, plain: bool) {
        let Some(inputs) = self.resolve_template_inputs(item) else {
            return;
        };
        let file_mode = self.state.effective_file_mode(item.id);
        let eff_mode = if plain {
            FileOutputMode::Path
        } else {
            file_mode
        };
        if copy_item_to_clipboard_with_mode(
            item,
            &self.state.settings_mgr.settings,
            &self.state.clip_guard,
            inputs.as_ref(),
            plain,
            file_mode,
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

    fn paste_item(&mut self, item: &ClipboardItem, plain: bool) {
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
        let keep_open = !self.is_centered_mode() && self.state.is_pinned;
        let uipi_higher = check_window_uipi_mismatch(live_uipi_target) == UipiMismatch::TargetHigher;
        let file_mode = self.state.effective_file_mode(item.id);
        let eff_mode = if plain {
            FileOutputMode::Path
        } else {
            file_mode
        };

        let ok = if uipi_higher {
            // Windows UIPI blocks SendInput into an elevated target from a medium-integrity process;
            // still copy cleanly to clipboard and inform the user so they can press Ctrl+V immediately.
            let copied = copy_item_to_clipboard_with_mode(
                item,
                &settings,
                &guard,
                inputs.as_ref(),
                plain,
                file_mode,
            );
            if copied {
                play_copy_cue(&settings);
            }
            copied
        } else {
            paste_item_to_target_with_mode(
                item,
                target,
                &settings,
                &guard,
                inputs.as_ref(),
                plain,
                file_mode,
                || {
                    if !keep_open {
                        self.dismiss_window(false);
                    }
                },
            )
        };
        if ok && uipi_higher {
            let msg = tr(self.state.lang(), "ToastPasteBlockedByUipi").to_string();
            self.state.set_toast(msg);
            self.invalidate();
        } else if ok && keep_open {
            let key = if plain || (item.is_file() && eff_mode == FileOutputMode::Path) {
                "ToastPlainPasted"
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
        self.state.cards.iter().find(|c| c.id == id).cloned()
    }

    fn edit_body_font_role(&self) -> FontRole {
        if self.state.edit_card_is_code {
            FontRole::Mono11
        } else {
            FontRole::Ui12
        }
    }

    fn open_card_editor(&mut self, item: &ClipboardItem) {
        if item.is_image() || item.is_file() {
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
        let is_code = detect_is_code(&content);
        let item_type = if is_code { "Code" } else { "Text" };
        let custom_sum = self.state.edit_summary_input.text.trim().to_string();
        let summary = if !custom_sum.is_empty() {
            custom_sum
        } else {
            let mut s: String = content.split_whitespace().collect::<Vec<_>>().join(" ");
            if s.chars().count() > 80 {
                s = s.chars().take(80).collect::<String>() + "...";
            }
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
        self.state.edit_body_input.dragging_selection = false;
        self.state.reload_all();
        self.db_dirty = false;
        play_copy_cue(&self.state.settings_mgr.settings);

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
        self.db_dirty = false;
        play_copy_cue(&self.state.settings_mgr.settings);
        self.ensure_noactivate_style();
        self.invalidate();
    }

    fn toggle_lan_server(&mut self) {
        if self.state.lan_server.is_some() {
            if self.state.overlay == ActiveOverlay::LanSync {
                self.state.overlay = ActiveOverlay::None;
            } else {
                self.state.overlay = ActiveOverlay::LanSync;
            }
            self.invalidate();
            return;
        }
        let ip = get_best_lan_ip();
        let db = self.state.db.clone();
        let auto_mask = self.state.settings_mgr.settings.auto_mask_sensitive_data;
        let q = self.lan_queue.clone();
        let hwnd_raw = self.hwnd.0 as isize;
        let cb: Arc<dyn Fn(LanEvent) + Send + Sync> = Arc::new(move |ev| {
            q.lock().unwrap().push(ev);
            unsafe {
                let _ = PostMessageW(HWND(hwnd_raw as *mut _), WM_APP_LAN_EVENT, WPARAM(0), LPARAM(0));
            }
        });
        match LanSyncServer::start(db, ip, DEFAULT_HTTP_PORT, auto_mask, cb) {
            Ok(srv) => {
                let url = srv.pairing_url();
                self.state.lan_qr = Some(encode_to_matrix(&url));
                self.state.lan_status = url;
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
        let track = self.state.slider_track_rect;
        if track.w <= 1.0 {
            return;
        }
        let ratio = ((px_dip - track.x) / track.w).clamp(0.0, 1.0);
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
                    if let Some(ref mut gfx) = self.gfx {
                        gfx.set_font_size_percent(pct);
                    }
                    self.invalidate();
                }
            }
            _ => {}
        }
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
                if let Some(pretty) = try_format_json(&item.content) {
                    self.state.clip_guard.suppress_internal(1200);
                    if set_clipboard_text(&pretty) {
                        play_copy_cue(&self.state.settings_mgr.settings);
                        self.state.set_toast(tr(&lang, "ToastJsonFormatted"));
                    }
                }
            }
            CardMenuChoice::Transform(kind) => {
                if let Some(transformed) = apply_text_transform(&item.content, kind) {
                    self.state.clip_guard.suppress_internal(1200);
                    if set_clipboard_text(&transformed) {
                        play_copy_cue(&self.state.settings_mgr.settings);
                        let collapsed: String = transformed
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ");
                        let preview: String = if collapsed.chars().count() > 28 {
                            format!("{}…", collapsed.chars().take(28).collect::<String>())
                        } else {
                            collapsed
                        };
                        self.state
                            .set_toast(tr_fmt1(&lang, "ToastTransformedCopied", preview));
                    }
                } else {
                    self.state.set_toast(tr(&lang, "ToastTransformNoChange"));
                }
            }
            CardMenuChoice::PinScreen => {
                if item.is_image() && spawn_pin_image_window(Path::new(&item.full_image_path)) {
                    self.state.set_toast(tr(&lang, "ToastPinOpened"));
                }
            }
            CardMenuChoice::ExtractOcr => self.run_single_ocr(item),
            CardMenuChoice::ToggleMask => {
                if !self.state.revealed_masks.remove(&item.id) {
                    self.state.revealed_masks.insert(item.id);
                }
            }
            CardMenuChoice::ToggleQueue => {
                self.state.paste_queue.toggle_card_by_id(item.clone());
            }
            CardMenuChoice::TogglePin => {
                let _ = self.state.db.toggle_pin(item.id);
                self.state.reload_all();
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
                self.delete_cards_with_undo(&[item.id]);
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
                    && !self.state.settings_mgr.settings.show_actions_module
                {
                    return;
                }
                self.cancel_recording_hotkey();
                self.state.sidebar_view = view;
                self.state.focused = FocusedField::None;
                self.sync_hw_timer();
            }
            UiAction::OpenSettings => {
                self.cancel_recording_hotkey();
                self.state.settings_scroll_y = 0.0;
                self.state.focused = FocusedField::None;
                self.state.refresh_storage_usage();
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
            }
            UiAction::CloseSettings => {
                self.cancel_recording_hotkey();
                self.state.settings_search_input.clear();
                self.state.settings_scroll_y = 0.0;
                if self.uses_compact_layout() {
                    self.state.sidebar_view = SidebarView::Clipboard;
                } else if self.state.overlay == ActiveOverlay::CenteredSettings
                    || self.state.overlay == ActiveOverlay::CenteredHotkeys
                {
                    self.state.overlay = ActiveOverlay::None;
                }
                self.state.focused = FocusedField::None;
            }
            UiAction::OpenHotkeysView => {
                self.cancel_recording_hotkey();
                self.state.hotkeys_scroll_y = 0.0;
                self.state.focused = FocusedField::None;
                if self.uses_compact_layout() {
                    self.state.sidebar_view = SidebarView::Hotkeys;
                } else {
                    self.state.overlay = ActiveOverlay::CenteredHotkeys;
                }
            }
            UiAction::CloseHotkeysView => {
                self.cancel_recording_hotkey();
                self.state.focused = FocusedField::None;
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
                if self.state.is_pinned {
                    self.uninstall_noactivate_kb_hook();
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
            }
            UiAction::MinimizeWindow => {
                if self.is_centered_mode() {
                    self.minimize_centered_to_taskbar(true);
                    return;
                } else {
                    self.hide_window(false);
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
                self.state.focused = f;
                if f != FocusedField::None {
                    if let Some(tf) = self.state.active_text_field_mut() {
                        tf.clear_selection();
                    }
                    self.activate_for_input();
                } else {
                    self.ensure_noactivate_style();
                }
            }
            UiAction::ClearSearch => {
                self.state.search_input.clear();
                self.state.list_scroll_y = 0.0;
                self.state.refresh_cards();
            }
            UiAction::SelectCategory(cat) => {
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
                let s = &mut self.state.settings_mgr.settings;
                s.compact_list_mode = !s.compact_list_mode;
                let _ = self.state.settings_mgr.save();
                self.cancel_hover_preview();
                self.state.bump_cards_version();
                self.state.list_scroll_y = 0.0;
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
                let items = self.state.selected_multi_items();
                if !items.is_empty() {
                    let count = items.len();
                    let target = self.state.target_hwnd;
                    let settings = self.state.settings_mgr.settings.clone();
                    let guard = self.state.clip_guard.clone();
                    let keep_open = !self.is_centered_mode() && self.state.is_pinned;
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
                    self.state.clear_multi_select();
                    self.delete_cards_with_undo(&ids);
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
            UiAction::ClearQueue => {
                self.state.paste_queue.clear();
                self.state.queue_expanded = false;
                self.state.queue_drawer_offset = 0;
                self.refresh_persistent_queue_hud();
            }
            UiAction::SelectCard(idx) => {
                self.state.selected_index = idx;
                self.state.focused = FocusedField::None;
            }
            UiAction::CardToggleMask(id) => {
                if !self.state.revealed_masks.remove(&id) {
                    self.state.revealed_masks.insert(id);
                }
            }
            UiAction::CardExtractOcr(id) => {
                if let Some(it) = self.find_card_by_id(id) {
                    self.run_single_ocr(&it);
                }
            }
            UiAction::CardPinScreen(id) => {
                if let Some(it) = self.find_card_by_id(id) {
                    let img_path = if it.is_image() {
                        Some(it.full_image_path.clone())
                    } else {
                        self.state
                            .file_meta_cache
                            .get(&it.id)
                            .and_then(|fm| fm.first_image_entry())
                            .map(|e| e.path.clone())
                    };
                    if let Some(p) = img_path {
                        if spawn_pin_image_window(Path::new(&p)) {
                            self.state.set_toast(tr(&lang, "ToastPinOpened"));
                        }
                    }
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
                let _ = self.state.db.toggle_pin(id);
                self.state.reload_all();
            }
            UiAction::CardAssignTagMenu(id) => {
                if let Some(it) = self.find_card_by_id(id) {
                    self.in_modal_dialog = true;
                    let choice = show_tag_assign_menu(
                        self.hwnd,
                        &lang,
                        &it,
                        &self.state.custom_tags,
                    );
                    self.in_modal_dialog = false;
                    if let Some(ch) = choice {
                        self.handle_card_menu_choice(&it, ch);
                    }
                }
            }
            UiAction::CardContextMenu(id) => {
                if let Some(it) = self.find_card_by_id(id) {
                    let in_q = self.state.paste_queue.contains_card_id(id);
                    let rev = self.state.revealed_masks.contains(&id);
                    let auto_m = self.state.settings_mgr.settings.auto_mask_sensitive_data;
                    self.in_modal_dialog = true;
                    let choice = show_card_context_menu(
                        self.hwnd,
                        &lang,
                        &it,
                        &self.state.custom_tags,
                        in_q,
                        auto_m,
                        rev,
                    );
                    self.in_modal_dialog = false;
                    if let Some(ch) = choice {
                        self.handle_card_menu_choice(&it, ch);
                    }
                }
            }
            UiAction::CardDelete(id) => {
                self.delete_cards_with_undo(&[id]);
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
                    self.state.sidebar_view = SidebarView::Clipboard;
                    self.state.pills_scroll_x = 0.0;
                    self.state.tags_scroll_x = 0.0;
                    self.hover_pt = None;
                    if self.db_dirty {
                        self.state.reload_all();
                        self.db_dirty = false;
                    }
                    self.sync_hw_timer();
                    self.sync_window_mode_styles(true);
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
            UiAction::SetCursorAnchor(anchor) => {
                self.state.settings_mgr.settings.cursor_anchor = anchor.to_string();
                let _ = self.state.settings_mgr.save();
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
            UiAction::ClearSettingsSearch => {
                self.state.settings_search_input.clear();
                self.state.settings_scroll_y = 0.0;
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
            UiAction::SetLanguage(l) => {
                self.state.settings_mgr.settings.language = l.to_string();
                let _ = self.state.settings_mgr.save();
                self.update_tray_tooltip();
            }
            UiAction::SetDockEdge(edge) => {
                self.state.settings_mgr.settings.dock_edge = edge.to_string();
                let _ = self.state.settings_mgr.save();
                let strat = self.state.settings_mgr.settings.monitor_strategy.clone();
                let mon = get_target_monitor_bounds(&strat);
                self.resolve_dock_left_for_cursor(&mon);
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
                if let Some(ref mut gfx) = self.gfx {
                    gfx.set_font_size_percent(clamped);
                }
                self.state
                    .set_toast(tr_fmt1(&lang, "FontSizeToast", clamped));
            }
            UiAction::ToggleHoverPreview => {
                let s = &mut self.state.settings_mgr.settings;
                s.enable_hover_preview = !s.enable_hover_preview;
                let enabled = s.enable_hover_preview;
                let _ = self.state.settings_mgr.save();
                if !enabled {
                    self.cancel_hover_preview();
                }
            }
            UiAction::ToggleShowActionsModule => {
                let next = !self.state.settings_mgr.settings.show_actions_module;
                self.state.settings_mgr.settings.show_actions_module = next;
                let _ = self.state.settings_mgr.save();
                if !next && self.state.sidebar_view == SidebarView::Actions {
                    self.state.sidebar_view = SidebarView::Clipboard;
                }
                self.sync_hw_timer();
                self.register_all_hotkeys();
            }
            UiAction::ToggleStartWithWindows => {
                let next = !self.state.settings_mgr.settings.start_with_windows;
                if set_start_with_windows(next) {
                    self.state.settings_mgr.settings.start_with_windows = next;
                    let _ = self.state.settings_mgr.save();
                }
            }
            UiAction::SetTheme(theme) => {
                if theme.eq_ignore_ascii_case("System") {
                    self.state.system_is_light_theme = is_windows_apps_light_theme();
                }
                self.state.settings_mgr.settings.theme_mode = theme.to_string();
                let _ = self.state.settings_mgr.save();
                self.apply_visual_chrome();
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
                }
            }
            UiAction::SetBackdrop(mat) => {
                self.state.settings_mgr.settings.backdrop_material = mat.to_string();
                let _ = self.state.settings_mgr.save();
                self.apply_visual_chrome();
            }
            UiAction::ToggleSoundEffects => {
                let s = &mut self.state.settings_mgr.settings;
                s.enable_sound_effects = !s.enable_sound_effects;
                let _ = self.state.settings_mgr.save();
            }
            UiAction::ToggleFullscreenDnd => {
                let s = &mut self.state.settings_mgr.settings;
                s.enable_fullscreen_dnd = !s.enable_fullscreen_dnd;
                let _ = self.state.settings_mgr.save();
            }
            UiAction::ToggleManualDnd => {
                let s = &mut self.state.settings_mgr.settings;
                s.is_manual_dnd_mode = !s.is_manual_dnd_mode;
                let _ = self.state.settings_mgr.save();
            }
            UiAction::ToggleAutoMask => {
                let s = &mut self.state.settings_mgr.settings;
                s.auto_mask_sensitive_data = !s.auto_mask_sensitive_data;
                let _ = self.state.settings_mgr.save();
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
            UiAction::ToggleShowTrayIcon => {
                let s = &mut self.state.settings_mgr.settings;
                s.show_tray_icon = !s.show_tray_icon;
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
                    if next {
                        self.install_outside_mouse_hook();
                    } else {
                        self.uninstall_outside_mouse_hook();
                    }
                }
            }
            UiAction::ToggleFollowAppDir => {
                let next = !self.state.settings_mgr.settings.follow_app_directory;
                if self.state.settings_mgr.set_follow_app_directory(next, true) {
                    let dir = self.state.settings_mgr.storage_dir();
                    let _ = self.state.db.switch_storage_directory(dir);
                    self.state.reload_all();
                }
            }
            UiAction::BrowseStorageDir => {
                self.in_modal_dialog = true;
                let picked = pick_folder(self.hwnd);
                self.in_modal_dialog = false;
                if let Some(folder) = picked {
                    self.state.settings_mgr.settings.follow_app_directory = false;
                    let s_path = folder.to_string_lossy().into_owned();
                    if self.state.settings_mgr.update_storage_directory(&s_path, true) {
                        let _ = self.state.db.switch_storage_directory(&folder);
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
                self.in_modal_dialog = false;
                if let Some(p) = picked {
                    if let Ok((tags, snips, _acts)) =
                        export_package(&p, &self.state.settings_mgr, &self.state.db)
                    {
                        self.state
                            .set_toast(tr_fmt2(&lang, "BackupExportDone", tags, snips));
                    }
                }
            }
            UiAction::ImportBackup => {
                self.in_modal_dialog = true;
                let picked =
                    pick_open_file(self.hwnd, "CopyBox Backup", "*.copybox.json;*.json");
                self.in_modal_dialog = false;
                if let Some(p) = picked {
                    if let Ok((tags, snips, _acts)) =
                        import_package(&p, &mut self.state.settings_mgr, &self.state.db)
                    {
                        self.state.reload_all();
                        self.register_all_hotkeys();
                        self.apply_visual_chrome();
                        self.state
                            .set_toast(tr_fmt2(&lang, "BackupImportDone", tags, snips));
                    }
                }
            }
            UiAction::ClearHistoryConfirm => {
                self.in_modal_dialog = true;
                let ok = confirm_dialog(
                    self.hwnd,
                    tr(&lang, "ConfirmClearTitle"),
                    tr(&lang, "ConfirmClearMsg"),
                );
                self.in_modal_dialog = false;
                if ok {
                    let _ = self.state.db.clear_all();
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
            UiAction::LanHideOverlay | UiAction::OverlayCancel => {
                self.state.overlay = ActiveOverlay::None;
                self.state.focused = FocusedField::None;
                self.state.rename_card_id = None;
            }
            UiAction::LanStopService => {
                if let Some(mut srv) = self.state.lan_server.take() {
                    srv.stop();
                }
                self.state.lan_qr = None;
                self.state.overlay = ActiveOverlay::None;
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
                self.thumbs.clear();
                trim_working_set();
                self.state.memory_text = get_formatted_memory_usage();
                self.state.set_toast(self.state.memory_text.clone());
            }
            UiAction::Scrollbar(_) => {}
        }
        self.invalidate();
    }

    fn request_exit(&mut self) {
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
        match self.state.focused {
            FocusedField::Search => {
                self.state.list_scroll_y = 0.0;
                self.state.selected_index = 0;
                self.state.refresh_cards();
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
        if let Some(ref mut gfx) = self.gfx {
            gfx.set_font_size_percent(font_pct);
        }
        let Some(ref gfx) = self.gfx else { return };

        let dip_w = px_w as f32 / self.dpi_scale;
        let dip_h = px_h as f32 / self.dpi_scale;
        let use_compact = self.uses_compact_layout();
        let use_layered = self.uses_layered_surface();
        self.state.has_right_resize_edge = !self.is_sidebar_mode() || self.active_dock_left;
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
                            if use_compact {
                                render_sidebar(canvas, state, dip_w, dip_h, hover);
                            } else {
                                render_centered(canvas, state, dip_w, dip_h, hover);
                            }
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
                render_sidebar(
                    &mut canvas,
                    &mut self.state,
                    rt_dip.width,
                    rt_dip.height,
                    self.hover_pt,
                );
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
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WindowHost;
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
                    let ht = hit_test_window_nc(
                        wr,
                        sx,
                        sy,
                        h.dpi_scale,
                        h.is_sidebar_mode(),
                        h.active_dock_left,
                        on_scrollbar,
                    );
                    return LRESULT(ht as isize);
                }
            }
            LRESULT(HTCLIENT as isize)
        }
        WM_SETCURSOR => {
            if let Some(h) = get_host(hwnd) {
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
                    let _ = SetCursor(if h.hover_hand_cursor {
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
                        h.in_modal_dialog = true;
                        h.activate_for_uipi_drag_if_needed();
                        let uipi_no_async_key = !is_primary_mouse_down();
                        h.active_resize = Some(ActiveResize {
                            edge: ht,
                            start_cursor: pt,
                            start_rect: wr,
                            last_rect: wr,
                            pending_rect: None,
                            last_paint: Instant::now() - Duration::from_millis(20),
                            uipi_no_async_key,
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
                    mmi.ptMinTrackSize.x = (min_w as f32 * h.dpi_scale).round() as i32;
                    mmi.ptMinTrackSize.y = (min_h as f32 * h.dpi_scale).round() as i32;
                    mmi.ptMaxTrackSize.x = (max_w as f32 * h.dpi_scale).round() as i32;
                    mmi.ptMaxTrackSize.y = (max_h as f32 * h.dpi_scale).round() as i32;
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
                h.in_modal_dialog = true;
            }
            LRESULT(0)
        }
        WM_SIZING => {
            if let Some(h) = get_host(hwnd) {
                if lparam.0 != 0 {
                    let rect = &mut *(lparam.0 as *mut RECT);
                    let (min_w, max_w, _min_h, _max_h) = h.resize_dip_limits();
                    if h.is_sidebar_mode() {
                        if let Some(start) = h.sizemove_start_rect {
                            let min_px_w = (min_w as f32 * h.dpi_scale).round() as i32;
                            let max_px_w = (max_w as f32 * h.dpi_scale).round() as i32;
                            rect.top = start.top;
                            rect.bottom = start.bottom;
                            if h.active_dock_left {
                                rect.left = start.left;
                                rect.right =
                                    rect.right.clamp(start.left + min_px_w, start.left + max_px_w);
                            } else {
                                rect.right = start.right;
                                rect.left =
                                    rect.left.clamp(start.right - max_px_w, start.right - min_px_w);
                            }
                        }
                    }
                    let dip_w = ((rect.right - rect.left) as f32 / h.dpi_scale).round() as i32;
                    let dip_h = ((rect.bottom - rect.top) as f32 / h.dpi_scale).round() as i32;
                    let cols = if h.uses_wide_layout() {
                        Some(if dip_w < 540 {
                            1
                        } else if dip_w >= 960 {
                            3
                        } else {
                            2
                        })
                    } else {
                        None
                    };
                    h.state.set_resize_badge(dip_w, dip_h, cols);
                    return LRESULT(1);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_EXITSIZEMOVE => {
            if let Some(h) = get_host(hwnd) {
                h.in_modal_dialog = false;
                if let Some(wr) = get_window_rect(hwnd) {
                    let resized = h
                        .sizemove_start_rect
                        .map(|s| {
                            (s.right - s.left) != (wr.right - wr.left)
                                || (s.bottom - s.top) != (wr.bottom - wr.top)
                        })
                        .unwrap_or(false);
                    if resized {
                        h.persist_current_window_size();
                        h.reclaim_resize_surface_memory();
                        if h.uses_layered_surface() {
                            h.paint();
                            let _ = ValidateRect(hwnd, None);
                            trim_working_set();
                        } else {
                            h.invalidate();
                        }
                    }
                }
                h.sizemove_start_rect = None;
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
                    if is_lbtn_click
                        && is_foreground_uipi_blocking_input(hwnd)
                        && (is_resize_ht(ht)
                            || (ht == HTCLIENT && h.is_cursor_on_window_drag_or_slider_area()))
                    {
                        if !fg.0.is_null() {
                            h.drag_restore_fg = Some(fg);
                        }
                        let cur_ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                        if (cur_ex & (WS_EX_NOACTIVATE.0 as isize)) != 0 {
                            SetWindowLongPtrW(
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
                    h.dpi_scale = (new_dpi as f32 / 96.0).max(1.0);
                    if let Some(ref rt) = h.rt {
                        let d = 96.0 * h.dpi_scale;
                        rt.SetDpi(d, d);
                    }
                    if h.visible && h.window_anim.is_none() {
                        let z = if h.is_centered_mode() {
                            HWND_NOTOPMOST
                        } else {
                            HWND_TOPMOST
                        };
                        if (h.sizemove_start_rect.is_some() || h.active_window_move.is_some())
                            && lparam.0 != 0
                        {
                            let sr = *(lparam.0 as *const RECT);
                            let _ = SetWindowPos(
                                hwnd,
                                z,
                                sr.left,
                                sr.top,
                                (sr.right - sr.left).max(200),
                                (sr.bottom - sr.top).max(200),
                                SWP_NOACTIVATE,
                            );
                        } else {
                            let (_, _, tx, y, w, hpx) = h.compute_target_geometry();
                            let _ = SetWindowPos(hwnd, z, tx, y, w, hpx, SWP_NOACTIVATE);
                        }
                        if h.uses_layered_surface() {
                            h.paint();
                            let _ = ValidateRect(hwnd, None);
                        } else {
                            h.invalidate();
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
                    h.state.focused = FocusedField::None;
                    h.state.dragging_slider = None;
                    h.hover_pt = None;
                    let _ = KillTimer(hwnd, TIMER_MEM_REFRESH);
                    let _ = KillTimer(hwnd, TIMER_HW_SYNC);
                    let _ = SetTimer(hwnd, TIMER_IDLE_TRIM, 5000, None);
                }
                return LRESULT(0);
            }
            if let Some(h) = get_host(hwnd) {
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
                // Mask bare Alt/Win keyup for ANY RegisterHotKey combo containing MOD_ALT (0x0001)
                // or MOD_WIN (0x0008), preventing Excel's AutoFilter popup from closing on Alt release!
                let hk_mods = (lparam.0 & 0xFFFF) as u32;
                let already_masked = REG_ALT_MASK_SENT.swap(false, Ordering::SeqCst);
                if !already_masked {
                    let alt_down = (hk_mods & 0x0001) != 0
                        && (GetAsyncKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0;
                    let win_down = (hk_mods & 0x0008) != 0
                        && ((GetAsyncKeyState(VK_LWIN.0 as i32)
                            | GetAsyncKeyState(VK_RWIN.0 as i32)) as u16
                            & 0x8000)
                            != 0;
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
                let ev = (lparam.0 & 0xFFFF) as u32;
                if ev == WM_LBUTTONUP || ev == WM_LBUTTONDBLCLK {
                    h.toggle_window(false);
                } else if ev == WM_RBUTTONUP {
                    let lang = h.state.lang().to_string();
                    let paused = h.state.clip_guard.is_paused.load(Ordering::Relaxed);
                    let dnd = h.state.settings_mgr.settings.is_manual_dnd_mode;
                    let ext_batch = h.state.external_batch_active;
                    let is_elevated = h.state.is_elevated;
                    h.in_modal_dialog = true;
                    let cmd = h
                        .tray
                        .as_ref()
                        .map(|t| t.show_context_menu(&lang, paused, dnd, ext_batch, is_elevated))
                        .unwrap_or(0);
                    h.in_modal_dialog = false;
                    match cmd {
                        TRAY_CMD_SHOW => h.show_window(false),
                        TRAY_CMD_EXT_BATCH => h.toggle_external_batch(),
                        TRAY_CMD_PAUSE => {
                            h.state.clip_guard.is_paused.store(!paused, Ordering::SeqCst);
                            h.update_tray_tooltip();
                        }
                        TRAY_CMD_DND => {
                            h.state.settings_mgr.settings.is_manual_dnd_mode = !dnd;
                            let _ = h.state.settings_mgr.save();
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
                }
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if let Some(h) = get_host(hwnd) {
                match wparam.0 {
                    TIMER_EDGE_POLL => h.poll_edge_wake(),
                    TIMER_MEM_REFRESH => {
                        if h.visible && h.window_anim.is_none() {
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
                            // Keep D2D render surface warm so next reopen is instant; clear decoded thumbnails & trim cold RAM pages!
                            h.thumbs.clear();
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
                                    h.apply_resize_rect(pending, true);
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
                    _ => {}
                }
            }
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if let Some(h) = get_host(hwnd) {
                let active_state = (wparam.0 & 0xFFFF) as u32;
                if active_state != WA_INACTIVE {
                    if h.is_centered_mode() && h.visible {
                        let _ = KillTimer(hwnd, TIMER_IDLE_TRIM);
                        let _ = SetTimer(hwnd, TIMER_MEM_REFRESH, 2000, None);
                        if h.state.settings_mgr.settings.hide_on_deactivate {
                            h.install_outside_mouse_hook();
                        }
                        h.shown_at = Instant::now();
                        h.state.memory_text = get_formatted_memory_usage();
                        if h.db_dirty {
                            h.state.reload_all();
                            h.db_dirty = false;
                        }
                        h.invalidate();
                    }
                } else {
                    // Always restore global hotkeys (e.g. Alt+V) AND WS_EX_NOACTIVATE immediately
                    // whenever CopyBox loses focus so WS_EX_NOACTIVATE can NEVER leak cleared!
                    h.cancel_recording_hotkey();
                    h.ensure_noactivate_style();
                    if h.visible && !h.in_modal_dialog {
                        if !h.is_centered_mode() {
                            if !h.state.is_pinned
                                && h.state.overlay == ActiveOverlay::None
                                && h.shown_at.elapsed().as_millis() >= 180
                            {
                                h.hide_window(true);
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
                            // Windows Taskbar (SW_SHOWMINNOACTIVE) instead of retracting to the system tray!
                            if h.state.settings_mgr.settings.hide_on_deactivate
                                && !iconic
                                && !has_overlay
                                && !is_taskbar_window(fg_hwnd)
                                && h.shown_at.elapsed().as_millis() >= 350
                            {
                                h.minimize_centered_to_taskbar(false);
                            }
                        }
                    }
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
                    if let Some(pt) = get_cursor_pos() {
                        h.update_active_resize_at(pt);
                    }
                    return LRESULT(0);
                }

                if let Some(sl) = h.state.dragging_slider.clone() {
                    let mk_lbtn = (wparam.0 & 0x0001) != 0;
                    if !mk_lbtn {
                        h.state.dragging_slider = None;
                        let _ = ReleaseCapture();
                        if sl == UiAction::SliderOpacity
                            || sl == UiAction::SliderSidebarEdgeDelay
                            || sl == UiAction::SliderSidebarHeight
                            || sl == UiAction::SliderFontSize
                        {
                            let _ = h.state.settings_mgr.save();
                        }
                        h.restore_after_uipi_drag();
                    } else {
                        h.handle_slider_at(&sl, dip_x);
                    }
                    return LRESULT(0);
                }

                // Active multiline editor mouse drag selection
                if h.state.overlay == ActiveOverlay::EditCard
                    && h.state.edit_body_input.dragging_selection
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

                // In-app card drag-to-reorder, external OLE drag-out, or Alt+Drag Drop-Paste when dragging > 6px
                if let Some((idx, sx, sy, card_rect)) = h.drag_candidate {
                    let lbtn = (wparam.0 & 0x0001) != 0;
                    if !lbtn {
                        h.drag_candidate = None;
                        h.pending_multi_toggle = None;
                        h.pending_single_click_paste = None;
                        let _ = ReleaseCapture();
                    } else if (raw_x - sx).abs() > 6 || (raw_y - sy).abs() > 6 {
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

                let (hand, cur_card, cur_act) = match h.state.hit_test(dip_x, dip_y) {
                    Some((_, z)) => (z.hand_cursor, z.card_idx, Some(z.action.clone())),
                    None => (false, None, None),
                };
                let cur_sb = h.state.hit_test_scrollbar(dip_x, dip_y).map(|s| s.target);
                if hand != h.hover_hand_cursor {
                    h.hover_hand_cursor = hand;
                    let _ = SetCursor(if hand {
                        h.cursors.hand
                    } else {
                        h.cursors.arrow
                    });
                }
                // Skip 95%+ of redundant full-window Direct2D repaints while gliding inside the same card/zone!
                let sig = (cur_card, cur_act, cur_sb);
                if h.last_hover_sig.as_ref() != Some(&sig) {
                    h.last_hover_sig = Some(sig);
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
                h.last_hover_sig = None;
                h.pending_single_click_paste = None;
                h.pending_dblclk_paste = None;
                h.cancel_hover_preview();
                h.invalidate();
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            if let Some(h) = get_host(hwnd) {
                h.pending_dblclk_paste = None;
                h.last_hover_sig = None;
                h.snap_open_anim_if_active();
                h.cancel_hover_preview();
                let raw_x = (lparam.0 & 0xFFFF) as i16 as i32;
                let raw_y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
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
                            h.activate_for_uipi_drag_if_needed();
                            h.state.dragging_slider = Some(act.clone());
                            h.state.slider_track_rect = zrect;
                            let _ = SetCapture(hwnd);
                            h.handle_slider_at(&act, dip_x);
                            return LRESULT(0);
                        }
                        UiAction::SelectCard(ci) if shift => {
                            h.state.focused = FocusedField::None;
                            h.state.range_multi_select_cards(ci);
                            h.invalidate();
                        }
                        UiAction::SelectCard(ci) if ctrl || h.state.multi_select_mode => {
                            h.state.focused = FocusedField::None;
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
                            h.state.focused = FocusedField::None;
                            if h.drag_restore_fg.is_none() {
                                h.ensure_noactivate_style();
                            }
                            h.start_window_move(true, (raw_x, raw_y));
                            h.invalidate();
                            return LRESULT(0);
                        }
                        UiAction::FocusField(FocusedField::None) => {
                            h.state.focused = FocusedField::None;
                            if !h.is_sidebar_mode() {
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
                    h.state.focused = FocusedField::None;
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
                let had_drag_cap = h.drag_candidate.take().is_some();
                let single_click_ci = h.pending_single_click_paste.take();
                let dblclk_ci = h.pending_dblclk_paste.take();
                if let Some(ci) = h.pending_multi_toggle.take() {
                    h.state.toggle_multi_select_card(ci);
                    h.invalidate();
                }
                if let Some(sl) = h.state.dragging_slider.take() {
                    let _ = ReleaseCapture();
                    if sl == UiAction::SliderOpacity
                        || sl == UiAction::SliderSidebarEdgeDelay
                        || sl == UiAction::SliderSidebarHeight
                        || sl == UiAction::SliderFontSize
                    {
                        let _ = h.state.settings_mgr.save();
                    }
                } else if had_drag_cap || had_edit_sel || dblclk_ci.is_some() {
                    let _ = ReleaseCapture();
                }
                if h.drag_restore_fg.is_some() {
                    h.restore_after_uipi_drag();
                }
                if let Some(ci) = dblclk_ci {
                    if let Some(item) = h.state.cards.get(ci).cloned() {
                        h.paste_item(&item, false);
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
                h.pending_single_click_paste = None;
                h.pending_dblclk_paste = None;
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
                if h.state.card_reorder.is_some() {
                    h.finish_card_reorder(false);
                    return LRESULT(0);
                }
                if h.alt_drag_paste.is_some() {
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
                h.pending_multi_toggle = None;
                h.pending_dblclk_paste = None;
                if h.state.dragging_slider.take().is_some() {
                    h.restore_after_uipi_drag();
                }
                h.state.edit_body_input.dragging_selection = false;
                if h.alt_drag_paste.is_some() {
                    h.cancel_alt_drag_paste(false);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => {
            if let Some(h) = get_host(hwnd) {
                h.cancel_hover_preview();
                let raw_x = (lparam.0 & 0xFFFF) as i16 as i32;
                let raw_y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let dip_x = raw_x as f32 / h.dpi_scale;
                let dip_y = raw_y as f32 / h.dpi_scale;
                if h.state.overlay == ActiveOverlay::EditCard
                    && h.state.edit_body_input.last_viewport.contains(dip_x, dip_y)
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
                            h.state.focused = f;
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
                    } else if matches!(act, UiAction::DragWindowHeader) {
                        h.state.focused = FocusedField::None;
                        if h.drag_restore_fg.is_none() {
                            h.ensure_noactivate_style();
                        }
                        h.start_window_move(true, (raw_x, raw_y));
                        h.invalidate();
                    } else if matches!(act, UiAction::FocusField(FocusedField::None))
                        && !h.is_sidebar_mode()
                    {
                        h.state.focused = FocusedField::None;
                        if h.drag_restore_fg.is_none() {
                            h.ensure_noactivate_style();
                        }
                        h.start_window_move(false, (raw_x, raw_y));
                        h.invalidate();
                    }
                } else if !h.is_sidebar_mode() {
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
                let dip_x = (lparam.0 & 0xFFFF) as i16 as f32 / h.dpi_scale;
                let dip_y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / h.dpi_scale;
                if let Some((_, zone)) = h.state.hit_test(dip_x, dip_y) {
                    let act = zone.action.clone();
                    let card_idx = zone.card_idx;
                    if let UiAction::SelectCategory(cat) = act {
                        if let Some(tag) = cat.strip_prefix("tag:") {
                            let lang = h.state.lang().to_string();
                            h.in_modal_dialog = true;
                            let del = show_tag_delete_menu(hwnd, &lang, tag);
                            h.in_modal_dialog = false;
                            if del {
                                h.dispatch_action(UiAction::DeleteCustomTag(tag.to_string()), dip_x);
                            }
                        }
                    } else if let Some(idx) = card_idx {
                        if let Some(id) = h.state.cards.get(idx).map(|c| c.id) {
                            h.dispatch_action(UiAction::CardContextMenu(id), dip_x);
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            if let Some(h) = get_host(hwnd) {
                h.last_hover_sig = None;
                h.cancel_hover_preview();
                let delta = ((wparam.0 >> 16) as i16) as f32 / 120.0;
                let ctrl = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                if ctrl {
                    let cur = h.state.settings_mgr.settings.font_size_percent.clamp(85, 140);
                    let next = (cur + if delta > 0.0 { 5 } else { -5 }).clamp(85, 140);
                    if next != cur {
                        h.dispatch_action(UiAction::SetFontSizePercent(next), 0.0);
                    }
                    return LRESULT(0);
                }
                let viewport_h = if h.state.list_viewport.h > 80.0 {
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
                    h.state.list_scroll_y =
                        (h.state.list_scroll_y + step).clamp(0.0, h.state.list_max_scroll);
                    h.paint();
                    let _ = ValidateRect(hwnd, None);
                    h.update_card_reorder_at(cx, cy, false);
                    return LRESULT(0);
                }
                if h.state.overlay == ActiveOverlay::EditCard {
                    h.state.edit_body_input.scroll_y = (h.state.edit_body_input.scroll_y + step)
                        .clamp(0.0, h.state.edit_body_input.max_scroll_y);
                    h.invalidate();
                    return LRESULT(0);
                }
                let in_hotkeys = (h.uses_compact_layout()
                    && h.state.sidebar_view == SidebarView::Hotkeys)
                    || h.state.overlay == ActiveOverlay::CenteredHotkeys;
                let in_settings = (h.uses_compact_layout()
                    && h.state.sidebar_view == SidebarView::Settings)
                    || h.state.overlay == ActiveOverlay::CenteredSettings;
                if in_hotkeys {
                    h.state.hotkeys_scroll_y = (h.state.hotkeys_scroll_y + step)
                        .clamp(0.0, h.state.hotkeys_max_scroll);
                } else if in_settings {
                    h.state.settings_scroll_y = (h.state.settings_scroll_y + step)
                        .clamp(0.0, h.state.settings_max_scroll);
                } else if let Some((px, py)) = h.hover_pt {
                    // Horizontal scroll built-in category row or custom tag-groups row when wheeling over either bar
                    if h.state.pills_rect.contains(px, py) && h.state.pills_max_scroll > 0.0 {
                        h.state.pills_scroll_x =
                            (h.state.pills_scroll_x + h_step).clamp(0.0, h.state.pills_max_scroll);
                    } else if h.state.tags_rect.contains(px, py) && h.state.tags_max_scroll > 0.0 {
                        h.state.tags_scroll_x =
                            (h.state.tags_scroll_x + h_step).clamp(0.0, h.state.tags_max_scroll);
                    } else {
                        h.state.list_scroll_y =
                            (h.state.list_scroll_y + step).clamp(0.0, h.state.list_max_scroll);
                    }
                } else {
                    h.state.list_scroll_y =
                        (h.state.list_scroll_y + step).clamp(0.0, h.state.list_max_scroll);
                }
                h.invalidate();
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
                let vk = wparam.0 as u16;
                let ctrl = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                let shift = (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
                let alt = (GetKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0;
                let win = ((GetKeyState(VK_LWIN.0 as i32) | GetKeyState(VK_RWIN.0 as i32)) as u16
                    & 0x8000)
                    != 0;

                if h.handle_record_key_event(vk, ctrl, alt, shift, win) {
                    return LRESULT(0);
                }

                if vk == VK_ESCAPE.0 {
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
                        h.state.overlay = ActiveOverlay::CenteredSettings;
                        h.invalidate();
                    } else if h.state.overlay != ActiveOverlay::None {
                        h.state.overlay = ActiveOverlay::None;
                        h.state.focused = FocusedField::None;
                        h.state.rename_card_id = None;
                        h.invalidate();
                    } else if h.uses_compact_layout()
                        && h.state.sidebar_view == SidebarView::Hotkeys
                    {
                        h.state.sidebar_view = SidebarView::Settings;
                        h.invalidate();
                    } else if h.uses_compact_layout()
                        && h.state.sidebar_view == SidebarView::Settings
                    {
                        h.state.sidebar_view = SidebarView::Clipboard;
                        h.invalidate();
                    } else if h.state.multi_select_mode || !h.state.selected_card_ids.is_empty() {
                        h.state.clear_multi_select();
                        h.invalidate();
                    } else if !h.state.search_input.text.is_empty() {
                        h.dispatch_action(UiAction::ClearSearch, 0.0);
                    } else {
                        h.dismiss_window(true);
                    }
                    return LRESULT(0);
                }

                // EditCard overlay keyboard shortcuts (Ctrl+S save, Ctrl+Enter save & paste, full multiline editing)
                if h.state.overlay == ActiveOverlay::EditCard {
                    if ctrl && !alt && !win && vk == b'S' as u16 {
                        h.dispatch_action(UiAction::EditCardSave, 0.0);
                        return LRESULT(0);
                    }
                    if ctrl && !alt && !win && vk == VK_RETURN.0 {
                        h.dispatch_action(UiAction::EditCardSaveAndPaste, 0.0);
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
                                h.state.focused = FocusedField::EditCardSummary;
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

                // Modifier-based global-to-window in-app hotkeys work even while typing in inputs
                let matched_in_app = match_in_app_hotkey(
                    &h.state.settings_mgr.settings,
                    ctrl,
                    alt,
                    shift,
                    win,
                    vk as u32,
                );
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
                        if h.state.focused == FocusedField::Search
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
                        return LRESULT(0);
                    }
                    if ctrl && !alt && !shift && vk == b'X' as u16 {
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
                        h.state.focused = match h.state.focused {
                            FocusedField::AddTagName => FocusedField::AddTagIcon,
                            FocusedField::AddTagIcon => FocusedField::AddTagTemplate,
                            FocusedField::AddTagTemplate => FocusedField::AddTagName,
                            FocusedField::AddActionName => FocusedField::AddActionCmd,
                            FocusedField::AddActionCmd => FocusedField::AddActionHotkey,
                            FocusedField::AddActionHotkey => FocusedField::AddActionName,
                            FocusedField::EditCardSummary => FocusedField::EditCardBody,
                            other => other,
                        };
                        h.invalidate();
                        return LRESULT(0);
                    }
                    if vk == VK_RETURN.0 {
                        match h.state.focused {
                            FocusedField::Search => {
                                if let Some(it) = h.state.cards.get(h.state.selected_index).cloned() {
                                    h.paste_item(&it, shift);
                                }
                                return LRESULT(0);
                            }
                            FocusedField::EditCardSummary => {
                                h.state.focused = FocusedField::EditCardBody;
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
                            _ => return LRESULT(0),
                        }
                    }
                    if h.state.focused == FocusedField::Search
                        && (vk == VK_UP.0 || vk == VK_DOWN.0)
                    {
                        let n = h.state.cards.len();
                        if n > 0 {
                            let cols = if h.uses_compact_layout() {
                                1
                            } else {
                                h.state.wide_cols.max(1)
                            };
                            let row_pitch = if h.state.settings_mgr.settings.compact_list_mode {
                                40.0
                            } else {
                                96.0
                            };
                            if vk == VK_DOWN.0 {
                                h.state.selected_index = (h.state.selected_index + cols).min(n - 1);
                                let est_y = (h.state.selected_index / cols) as f32 * row_pitch;
                                if est_y > h.state.list_scroll_y + 380.0 {
                                    h.state.list_scroll_y =
                                        (est_y - 320.0).clamp(0.0, h.state.list_max_scroll);
                                }
                            } else {
                                h.state.selected_index = h.state.selected_index.saturating_sub(cols);
                                let est_y = (h.state.selected_index / cols) as f32 * row_pitch;
                                if est_y < h.state.list_scroll_y {
                                    h.state.list_scroll_y = est_y.clamp(0.0, h.state.list_max_scroll);
                                }
                            }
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
                    if vk == 0xBB || vk == 0x6B {
                        let next = (h.state.settings_mgr.settings.font_size_percent + 5).clamp(85, 140);
                        h.dispatch_action(UiAction::SetFontSizePercent(next), 0.0);
                        return LRESULT(0);
                    } else if vk == 0xBD || vk == 0x6D {
                        let next = (h.state.settings_mgr.settings.font_size_percent - 5).clamp(85, 140);
                        h.dispatch_action(UiAction::SetFontSizePercent(next), 0.0);
                        return LRESULT(0);
                    } else if vk == b'0' as u16 || vk == 0x60 {
                        h.dispatch_action(UiAction::SetFontSizePercent(100), 0.0);
                        return LRESULT(0);
                    }
                }

                // F2 quick edit (text/code) or rename/custom note (image/file) on selected card
                if vk == VK_F2.0 && !ctrl && !alt && !shift && !win && h.state.overlay == ActiveOverlay::None {
                    if let Some(it) = h.state.cards.get(h.state.selected_index).cloned() {
                        if !it.is_image() && !it.is_file() {
                            h.open_card_editor(&it);
                        } else {
                            h.open_card_rename_dialog(&it);
                        }
                        return LRESULT(0);
                    }
                }

                // Card arrow navigation & 1..9 quick paste
                let n = h.state.cards.len();
                if n > 0 {
                    let cols = if h.uses_compact_layout() {
                        1
                    } else {
                        h.state.wide_cols.max(1)
                    };
                    let row_pitch = if h.state.settings_mgr.settings.compact_list_mode {
                        40.0
                    } else {
                        96.0
                    };
                    if vk == VK_DOWN.0 {
                        h.state.selected_index = (h.state.selected_index + cols).min(n - 1);
                        let est_y = (h.state.selected_index / cols) as f32 * row_pitch;
                        if est_y > h.state.list_scroll_y + 380.0 {
                            h.state.list_scroll_y = (est_y - 320.0).clamp(0.0, h.state.list_max_scroll);
                        }
                        h.invalidate();
                    } else if vk == VK_UP.0 {
                        h.state.selected_index = h.state.selected_index.saturating_sub(cols);
                        let est_y = (h.state.selected_index / cols) as f32 * row_pitch;
                        if est_y < h.state.list_scroll_y {
                            h.state.list_scroll_y = est_y.clamp(0.0, h.state.list_max_scroll);
                        }
                        h.invalidate();
                    } else if vk == VK_RIGHT.0 && cols > 1 {
                        h.state.selected_index = (h.state.selected_index + 1).min(n - 1);
                        h.invalidate();
                    } else if vk == VK_LEFT.0 && cols > 1 {
                        h.state.selected_index = h.state.selected_index.saturating_sub(1);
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
                let vk = wparam.0 as u16;
                let ctrl = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                let shift = (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
                let alt = ((GetKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0)
                    || ((lparam.0 & (1 << 29)) != 0);
                let win = ((GetKeyState(VK_LWIN.0 as i32) | GetKeyState(VK_RWIN.0 as i32)) as u16
                    & 0x8000)
                    != 0;

                if h.handle_record_key_event(vk, ctrl, alt, shift, win) {
                    return LRESULT(0);
                }

                // Direct in-window fallback for the configured ToggleWindow hotkey (e.g. Alt+V) when CopyBox has focus:
                // guarantees Alt+V ALWAYS closes CopyBox cleanly even if RegisterHotKey was occupied or deferred.
                if let Some(g) = parse_gesture(&effective_binding(
                    &h.state.settings_mgr.settings,
                    HotkeyAction::ToggleWindow,
                )) {
                    if g.vk == vk as u32
                        && g.ctrl == ctrl
                        && g.alt == alt
                        && g.shift == shift
                        && g.win == win
                    {
                        h.execute_global_hotkey(HotkeyAction::ToggleWindow);
                        return LRESULT(0);
                    }
                }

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

                // Alt+1..9 quick paste works even when Search input has focus!
                if (b'1' as u16..=b'9' as u16).contains(&vk) {
                    let idx = (vk - b'1' as u16) as usize;
                    if let Some(it) = h.state.cards.get(idx).cloned() {
                        h.paste_item(&it, shift);
                        return LRESULT(0);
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
                if h.visible {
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
                h.state.reload_all();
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
                            h.state.reload_all();
                            let msg = tr(h.state.lang(), "ToastCopied").to_string();
                            h.state.set_toast(msg);
                        }
                        LanEvent::ImageReceived { .. } => {
                            h.state.reload_all();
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
                let on_taskbar = wparam.0 != 0;
                if h.visible
                    && !IsIconic(hwnd).as_bool()
                    && !h.in_modal_dialog
                    && h.state.dragging_slider.is_none()
                    && h.active_scrollbar.is_none()
                    && h.shown_at.elapsed().as_millis() >= 180
                {
                    let should_hide = if !h.is_centered_mode() {
                        !h.state.is_pinned && h.state.overlay == ActiveOverlay::None
                    } else {
                        h.state.settings_mgr.settings.hide_on_deactivate
                            && h.state.overlay == ActiveOverlay::None
                            && !on_taskbar
                    };
                    if should_hide {
                        h.dismiss_window(true);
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
                if h.state.recording_hotkey.is_none() {
                    h.execute_global_hotkey(HotkeyAction::ToggleWindow);
                }
            }
            LRESULT(0)
        }
        WM_APP_MAIN_HK_TOGGLE => {
            if let Some(h) = get_host(hwnd) {
                if h.state.recording_hotkey.is_none() {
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
                let tick_gen = wparam.0 as u64;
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
                stop_vsync_anim_pacer(hwnd);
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
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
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
    let state = AppState::new(settings_mgr, db, guard);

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
        let tray = if self_test || !state.settings_mgr.settings.show_tray_icon {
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

        let init_dpi_scale = get_target_monitor_bounds(&state.settings_mgr.settings.monitor_strategy)
            .dpi_scale_x
            .max(1.0) as f32;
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
            is_self_test: self_test,
            wheel_scroll_lines: init_wheel_lines,
            styled_mode: HostWindowMode::Sidebar,
            surface_is_layered: true,
            last_layered_ok: false,
            visible: false,
            in_modal_dialog: false,
            sizemove_start_rect: None,
            active_resize: None,
            active_window_move: None,
            active_scrollbar: None,
            drag_restore_fg: None,
            dpi_scale: init_dpi_scale,
            cursors: CachedCursors::load(),
            hover_hand_cursor: false,
            hover_pt: None,
            last_hover_sig: None,
            tracking_mouse: false,
            drag_candidate: None,
            alt_drag_paste: None,
            pending_multi_toggle: None,
            pending_single_click_paste: None,
            pending_dblclk_paste: None,
            edge_hover_started_at: None,
            suppress_edge_wake_until_exit: false,
            outside_hover_ticks: 0,
            mouse_entered_after_show: false,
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
            db_dirty: false,
            chrome_dirty: true,
            shown_at: Instant::now(),
            prev_mouse_down: false,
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
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw as isize);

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
        host.restore_persisted_loop_queue();
        let _ = SetTimer(hwnd, TIMER_EDGE_POLL, 50, None);

        // Start cleanly in hidden/idle state + schedule post-shell-init trim
        trim_working_set();
        let _ = SetTimer(hwnd, TIMER_IDLE_TRIM, 1000, None);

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
            host.sync_window_mode_styles(true);
            let ex_centered = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            let centered_appwindow = (ex_centered & WS_EX_APPWINDOW.0) != 0;
            let centered_toolwindow = (ex_centered & WS_EX_TOOLWINDOW.0) != 0;
            let centered_layered_ok = host.last_layered_ok;
            let centered_stayed_visible = host.visible;
            let centered_no_focus_steal = GetForegroundWindow() != hwnd;
            host.minimize_centered_to_taskbar(false);
            let centered_blur_taskbar_kept =
                IsIconic(hwnd).as_bool() && IsWindowVisible(hwnd).as_bool() && host.visible;
            host.show_window(false);
            host.snap_open_anim_if_active();
            let centered_restore_ok = !IsIconic(hwnd).as_bool()
                && IsWindowVisible(hwnd).as_bool()
                && host.visible
                && GetForegroundWindow() != hwnd;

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
                        host.apply_resize_rect(next_rc, true);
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
            let ex_cursor = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            let cursor_toolwindow = (ex_cursor & WS_EX_TOOLWINDOW.0) != 0 && (ex_cursor & WS_EX_APPWINDOW.0) == 0;
            let cursor_topmost = (ex_cursor & WS_EX_TOPMOST.0) != 0;
            let cursor_compact_ulw_ok = host.last_layered_ok && host.visible;
            let cursor_no_focus_steal = GetForegroundWindow() != hwnd;
            let (c_min_w, c_max_w, _, _) = host.resize_dip_limits();
            host.apply_cursor_panel_style_live("Wide");
            let cursor_wide_ulw_ok = host.last_layered_ok && host.visible && host.uses_wide_layout();
            let (w_min_w, w_max_w, _, _) = host.resize_dip_limits();
            let resize_limits_ok = c_min_w == 320 && c_max_w == 560 && w_min_w == 420 && w_max_w == 1400;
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
                "SELF_TEST_OK|cold_start_ms={cold_ms}|idle_mb={idle_mb:.2}|expanded_mb={expanded_mb:.2}|post_hide_mb={post_hide_mb:.2}|clip_listener={clip_ok}|drop_target_ok={drop_target_ok}|cards={}|tags={}|dpi_scale={:.2}|sb_dpi={sb_dpi_x:.1}|sb_px_w={sb_px_w}|sb_dip_w={sb_dip_w:.1}|sb_ulw_ok={sb_ulw_ok}|sb_transp_ulw_ok={sb_transp_ulw_ok}|sb_no_focus_steal={sb_no_focus_steal}|sb_h100={h100}|sb_h75={h75}|sb_height_custom_ok={sb_height_custom_ok}|centered_appwindow={centered_appwindow}|centered_toolwindow={centered_toolwindow}|centered_ulw_ok={centered_layered_ok}|centered_visible={centered_stayed_visible}|centered_no_focus_steal={centered_no_focus_steal}|centered_blur_taskbar_kept={centered_blur_taskbar_kept}|centered_restore_ok={centered_restore_ok}|centered_resize_ok={centered_resize_ok}|blank_drag_move_ok={blank_drag_move_ok}|resize_mem_before_mb={resize_mem_before_mb:.2}|resize_mem_peak_mb={resize_mem_peak_mb:.2}|resize_mem_after_mb={resize_mem_after_mb:.2}|resize_mem_ok={resize_mem_ok}|cursor_toolwindow={cursor_toolwindow}|cursor_topmost={cursor_topmost}|cursor_compact_ulw_ok={cursor_compact_ulw_ok}|cursor_wide_ulw_ok={cursor_wide_ulw_ok}|cursor_no_focus_steal={cursor_no_focus_steal}|resize_limits_ok={resize_limits_ok}|cursor_blank_drag_move_ok={cursor_blank_drag_move_ok}|win_v_takeover_ok={win_v_takeover_ok}|toggle_cycle_ok={toggle_cycle_ok}",
                host.state.cards.len(),
                host.state.custom_tags.len(),
                host.dpi_scale
            );
            let _ = std::fs::write(
                std::env::temp_dir().join("copybox_v4_selftest.txt"),
                &report,
            );
            println!("{report}");

            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            host.thumbs.clear();
            host.rt = None;
            let _ = DestroyWindow(hwnd);
            drop(host);
            return Ok(());
        }

        // Match v3.9.0 App.xaml.cs: immediately present UI on manual launch unless --silent (Windows startup)
        if !start_silent {
            host.show_window(false);
        }

        // Standard Windows STA message loop
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        host.thumbs.clear();
        host.rt = None;
        host.tray = None;
        drop(host);
    }

    Ok(())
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
        //    - Editing/focus keys (F2, Ctrl+F, P, Ctrl+A, Delete, Ctrl+C, Ctrl+X) ALWAYS pass to Explorer!
        //    - When opened by mouse hover (from_hotkey=false), Enter & 1~9 also pass to Explorer!
        //    - When opened by Alt+V hotkey (from_hotkey=true), Enter / 1~9 / Esc / Up-Down still pick a card!
        assert!(!eval_noactivate_kb_capture(VK_F2.0, false, false, false, false, false, false, false, true, true));
        assert!(!eval_noactivate_kb_capture(b'F' as u16, true, false, false, false, false, false, false, true, true));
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
    }
}
