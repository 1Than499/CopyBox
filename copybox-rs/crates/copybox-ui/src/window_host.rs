use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use copybox_core::card_meta::{analyze_card_meta, detect_is_code, try_format_json};
use copybox_core::database::DatabaseService;
use copybox_core::hotkeys::{
    effective_binding, find_conflict, format_gesture, is_modifier_vk, is_valid_for_scope,
    match_in_app_hotkey, parse_gesture, reset_all_bindings, set_binding, HotkeyAction,
    HotkeyScope,
};
use copybox_core::i18n::{tr, tr_fmt1, tr_fmt2};
use copybox_core::lan_crypto::sha256_hex;
use copybox_core::lan_sync::{LanEvent, LanSyncServer, DEFAULT_HTTP_PORT};
use copybox_core::macros::{extract_input_prompts, has_input_prompts};
use copybox_core::models::{ClipboardItem, CustomActionItem};
use copybox_core::profile_backup::{export_package, import_package};
use copybox_core::qrcode::encode_to_matrix;
use copybox_core::settings::SettingsManager;
use copybox_core::theme::{is_light_theme, normalize_window_opacity};
use copybox_win::clipboard::{
    attach_clipboard_listener, capture_current_clipboard, clear_system_clipboard,
    detach_clipboard_listener, get_clipboard_text, set_clipboard_text, ClipboardGuard,
};
use copybox_win::hotkey::{
    register_hotkey, try_parse_hotkey_gesture, unregister_hotkey, BUILTIN_GLOBAL_HOTKEY_BASE,
    CUSTOM_ACTION_HOTKEY_BASE,
};
use copybox_win::media::{control_media, query_current_media, MediaAction, MediaInfo};
use copybox_win::memory::{get_formatted_memory_usage, trim_working_set};
use copybox_win::ocr::{backfill_missing_ocr, recognize_image_file};
use copybox_win::ole_dnd::{
    register_drop_target, revoke_drop_target, start_ole_drag_ex, DropTargetEvent, DroppedPayload,
};
use copybox_win::paste::{
    collect_multi_file_paths, copy_item_to_clipboard, copy_multiple_items_to_clipboard,
    drop_paste_at_cursor, merge_items_text, paste_item_to_target, paste_multiple_items_to_target,
    record_foreground_window,
};
use copybox_win::sound::{play_copy_cue, play_pop_cue};
use copybox_win::sys_ctrl::{
    check_window_uipi_mismatch, execute_custom_action, get_best_lan_ip, get_master_volume,
    get_screen_brightness, open_file_in_shell, open_url_or_uri, restart_as_administrator,
    reveal_file_in_explorer, set_screen_brightness, set_start_with_windows, toggle_master_mute,
    toggle_mic_mute, toggle_windows_theme, UipiMismatch,
};
use copybox_win::tray::{
    TrayIcon, TRAY_CMD_CLEAR, TRAY_CMD_DND, TRAY_CMD_ELEVATE, TRAY_CMD_EXIT, TRAY_CMD_EXT_BATCH,
    TRAY_CMD_PAUSE, TRAY_CMD_SETTINGS, TRAY_CMD_SHOW, WM_TRAY_ICON,
};
use copybox_win::window_fx::{
    apply_window_backdrop, get_cursor_pos, get_target_monitor_bounds, get_window_rect,
    is_foreground_fullscreen_or_game, MonitorBounds,
};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U;
use windows::Win32::Graphics::Direct2D::ID2D1HwndRenderTarget;
use windows::Win32::Graphics::Dwm::{DwmExtendFrameIntoClientArea, DwmFlush};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, ValidateRect, PAINTSTRUCT};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, ReleaseCapture, SetCapture, SetFocus, TrackMouseEvent,
    TME_LEAVE, TRACKMOUSEEVENT, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE,
    VK_HOME, VK_LBUTTON, VK_LEFT, VK_LWIN, VK_MENU, VK_RBUTTON, VK_RETURN, VK_RIGHT, VK_RWIN,
    VK_SHIFT, VK_TAB, VK_UP, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetAncestor,
    GetClassNameW, GetClientRect, GetForegroundWindow, GetMessageW, GetSystemMetrics, GetWindow,
    GetWindowLongPtrW, IsIconic, IsWindowVisible, KillTimer, LoadCursorW, LoadImageW, PostMessageW,
    PostQuitMessage, RegisterClassW, SendMessageW, SetCursor, SetForegroundWindow, SetTimer,
    SetWindowLongPtrW, SetWindowPos, SetWindowsHookExW, ShowWindow, TranslateMessage,
    UnhookWindowsHookEx, WindowFromPoint, CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW, GA_ROOT,
    GWLP_USERDATA, GWL_EXSTYLE, GWL_STYLE, GW_HWNDPREV, HHOOK, HICON, HTCAPTION, HWND_NOTOPMOST,
    HWND_TOP, HWND_TOPMOST, ICON_BIG, ICON_SMALL, IDC_ARROW, IDC_CROSS, IDC_HAND, IDC_NO,
    IMAGE_ICON, KBDLLHOOKSTRUCT,
    LLKHF_ALTDOWN, LLKHF_INJECTED, LR_DEFAULTSIZE, LR_SHARED, MA_NOACTIVATE, MSG, MSLLHOOKSTRUCT,
    SIZE_MINIMIZED, SM_CXICON, SM_CXSMICON, SM_CYICON, SM_CYSMICON, SWP_FRAMECHANGED,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_MINIMIZE, SW_SHOWMINNOACTIVE,
    SW_SHOWNOACTIVATE, WA_INACTIVE, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_ACTIVATE, WM_APP,
    WM_CAPTURECHANGED, WM_CHAR,
    WM_CLIPBOARDUPDATE, WM_CLOSE, WM_DESTROY, WM_DPICHANGED, WM_HOTKEY, WM_IME_STARTCOMPOSITION,
    WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MOUSEACTIVATE,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCLBUTTONDOWN, WM_NCRBUTTONDOWN, WM_PAINT, WM_RBUTTONDOWN,
    WM_RBUTTONUP, WM_SETICON, WM_SIZE, WM_SYSKEYDOWN, WM_TIMER, WNDCLASSW, WS_EX_APPWINDOW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_MINIMIZEBOX, WS_POPUP,
    WS_SYSMENU,
};

use crate::centered_view::render_centered;
use crate::context_menu::{
    confirm_dialog, pick_folder, pick_open_file, pick_save_file, show_card_context_menu,
    show_tag_assign_menu, show_tag_delete_menu, CardMenuChoice,
};
use crate::gfx::{GfxContext, LayeredSurface, ThumbCache};
use crate::pin_window::spawn_pin_image_window;
use crate::preview_window::PreviewPopup;
use crate::sidebar_view::render_sidebar;
use crate::state::{ActiveOverlay, AppState, FocusedField, SidebarView, UiAction};
use crate::template_dialog::show_template_input_dialog;
use crate::text_input::position_ime_window;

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

static ACTIVE_HOOK_HWND: AtomicIsize = AtomicIsize::new(0);
static ACTIVE_KB_HOOK_HWND: AtomicIsize = AtomicIsize::new(0);
static KB_HOOK_ARMED: AtomicBool = AtomicBool::new(false);
static PENDING_BRIGHTNESS: AtomicI32 = AtomicI32::new(-1);
static PENDING_VOLUME: AtomicI32 = AtomicI32::new(-1);
static HW_SLIDER_WORKER_RUNNING: AtomicBool = AtomicBool::new(false);
static ANIM_PACER_ACTIVE: AtomicBool = AtomicBool::new(false);

fn start_vsync_anim_pacer(hwnd: HWND) {
    if ANIM_PACER_ACTIVE
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    let raw = hwnd.0 as isize;
    std::thread::spawn(move || {
        while ANIM_PACER_ACTIVE.load(Ordering::Relaxed) {
            let flushed = unsafe { DwmFlush().is_ok() };
            if !flushed {
                std::thread::sleep(Duration::from_millis(8));
            }
            if !ANIM_PACER_ACTIVE.load(Ordering::Relaxed) {
                break;
            }
            unsafe {
                let _ = PostMessageW(HWND(raw as *mut _), WM_APP_ANIM_TICK, WPARAM(0), LPARAM(0));
            }
        }
    });
}

fn stop_vsync_anim_pacer() {
    ANIM_PACER_ACTIVE.store(false, Ordering::SeqCst);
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

unsafe extern "system" fn low_level_keyboard_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code >= 0 && lparam.0 != 0 {
        let msg = wparam.0 as u32;
        if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
            let kb = *(lparam.0 as *const KBDLLHOOKSTRUCT);
            // NEVER intercept synthetic SendInput keys (e.g. our own Ctrl+V paste!)
            if (kb.flags.0 & LLKHF_INJECTED.0) == 0 && KB_HOOK_ARMED.load(Ordering::Relaxed) {
                let raw_hwnd = ACTIVE_KB_HOOK_HWND.load(Ordering::Relaxed);
                if raw_hwnd != 0 {
                    let hwnd = HWND(raw_hwnd as *mut _);
                    // When CopyBox IS foreground (e.g. typing in Search), native WM_KEYDOWN handles everything
                    if GetForegroundWindow() != hwnd {
                        let vk = kb.vkCode as u16;
                        let ctrl = (GetAsyncKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                        let shift = (GetAsyncKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
                        let alt = ((GetAsyncKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0)
                            || ((kb.flags.0 & LLKHF_ALTDOWN.0) != 0);
                        let win = ((GetAsyncKeyState(VK_LWIN.0 as i32)
                            | GetAsyncKeyState(VK_RWIN.0 as i32)) as u16
                            & 0x8000)
                            != 0;

                        let capture = (vk == VK_ESCAPE.0 && !ctrl && !alt && !shift && !win)
                            || ((vk == VK_UP.0 || vk == VK_DOWN.0) && !ctrl && !alt && !win)
                            || (vk == VK_RETURN.0 && !ctrl && !alt && !win)
                            || ((b'1' as u16..=b'9' as u16).contains(&vk) && !ctrl && !win)
                            || (vk == b'F' as u16 && ctrl && !alt && !shift && !win);

                        if capture {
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
        while !cur.0.is_null() && steps < 256 {
            if cur == hwnd {
                return true;
            }
            cur = GetWindow(cur, GW_HWNDPREV).unwrap_or_default();
            steps += 1;
        }
        false
    }
}

const TIMER_EDGE_POLL: usize = 1;
const TIMER_MEM_REFRESH: usize = 2;
const TIMER_HW_SYNC: usize = 3;
const TIMER_IDLE_TRIM: usize = 5;
const TIMER_CLICK_OUTSIDE: usize = 6;
const TIMER_HOVER_PREVIEW: usize = 7;

const SIDEBAR_DIP_W: f32 = 360.0;
const CENTERED_DIP_W: f32 = 860.0;
const CENTERED_DIP_H: f32 = 580.0;

#[derive(Default)]
struct HwSnapshot {
    brightness: i32,
    volume: i32,
    vol_muted: bool,
    media: MediaInfo,
    busy: bool,
}

#[derive(Clone, Copy)]
struct SlideAnim {
    start_x: i32,
    target_x: i32,
    y: i32,
    started_at: Instant,
    duration_ms: f32,
    hide_on_finish: bool,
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

struct WindowHost {
    hwnd: HWND,
    gfx: Option<GfxContext>,
    rt: Option<ID2D1HwndRenderTarget>,
    layered: Option<LayeredSurface>,
    thumbs: ThumbCache,
    state: AppState,
    tray: Option<TrayIcon>,
    mode_styled_centered: bool,
    surface_is_layered: bool,
    last_layered_ok: bool,

    visible: bool,
    in_modal_dialog: bool,
    dpi_scale: f32,
    hover_pt: Option<(f32, f32)>,
    tracking_mouse: bool,
    drag_candidate: Option<(usize, i32, i32)>,
    alt_drag_paste: Option<usize>,
    pending_multi_toggle: Option<usize>,
    edge_dwell_ticks: u8,
    outside_hover_ticks: u8,
    mouse_entered_after_show: bool,
    last_hide_at: Instant,
    last_slider_change: Instant,
    registered_custom_hotkeys: usize,
    db_dirty: bool,
    chrome_dirty: bool,
    shown_at: Instant,
    prev_mouse_down: bool,
    mouse_hook: Option<HHOOK>,
    kb_hook: Option<HHOOK>,

    slide_anim: Option<SlideAnim>,
    active_dock_left: bool,
    preview_popup: PreviewPopup,
    pending_preview_card_id: Option<i64>,
    pending_preview_idx: Option<usize>,
    lan_queue: Arc<Mutex<Vec<LanEvent>>>,
    drop_queue: Arc<Mutex<Vec<DropTargetEvent>>>,
    hw_snap: Arc<Mutex<HwSnapshot>>,
}

impl WindowHost {
    fn is_sidebar(&self) -> bool {
        !self
            .state
            .settings_mgr
            .settings
            .window_mode
            .eq_ignore_ascii_case("Centered")
    }

    /// Returns true when the window renders via 32bpp premultiplied per-pixel alpha
    /// (`UpdateLayeredWindow(ULW_ALPHA)`) so background translucency NEVER fades foreground text/icons.
    /// Only Win11 native DWM Mica/Acrylic at 0% transparency on Sidebar uses `ID2D1HwndRenderTarget`.
    fn uses_layered_surface(&self) -> bool {
        if !self.is_sidebar() {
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
        let want_centered = !self.is_sidebar();
        let want_layered = self.uses_layered_surface();
        let prev_modal = self.in_modal_dialog;
        self.in_modal_dialog = true;

        // Release render targets so bitmaps are cleanly created for the active surface pipeline
        self.thumbs.clear();
        self.rt = None;
        self.layered = None;
        self.mode_styled_centered = want_centered;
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

            if want_centered {
                // Centered mode: Taskbar app window (WS_EX_APPWINDOW, NOT Topmost, NOT ToolWindow) + per-pixel alpha ULW
                // + WS_EX_NOACTIVATE so opening/clicking cards NEVER steals Explorer rename/input focus!
                let style = (WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU).0 as isize;
                SetWindowLongPtrW(self.hwnd, GWL_STYLE, style);
                let ex =
                    cleared_ex | ((WS_EX_APPWINDOW | WS_EX_LAYERED | WS_EX_NOACTIVATE).0 as isize);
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
            } else {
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

            self.apply_visual_chrome();

            if want_centered {
                let _ = KillTimer(self.hwnd, TIMER_CLICK_OUTSIDE);
                if self.state.settings_mgr.settings.hide_on_deactivate && keep_visible {
                    self.install_outside_mouse_hook();
                } else {
                    self.uninstall_outside_mouse_hook();
                }
            }

            if keep_visible {
                self.visible = true;
                if want_centered {
                    // Upload 32bpp RGBA rounded-corner surface BEFORE showing without stealing foreground focus!
                    self.paint();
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
                } else {
                    if self.uses_layered_surface() {
                        self.paint();
                        let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                    } else {
                        let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                        self.paint();
                    }
                    let _ = ValidateRect(self.hwnd, None);
                    let _ = SetTimer(self.hwnd, TIMER_CLICK_OUTSIDE, 25, None);
                    self.install_outside_mouse_hook();
                }
                // Reset click/grace timers so the click that switched mode NEVER auto-hides the new window!
                self.shown_at = Instant::now();
                self.outside_hover_ticks = 0;
                self.mouse_entered_after_show = false;
                self.prev_mouse_down = true;
            }
        }

        self.in_modal_dialog = prev_modal;
    }

    fn apply_visual_chrome(&mut self) {
        self.chrome_dirty = false;
        let dark = !is_light_theme(&self.state.settings_mgr.settings.theme_mode);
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
        for i in 0..HotkeyAction::ALL_GLOBAL.len() {
            unregister_hotkey(self.hwnd, BUILTIN_GLOBAL_HOTKEY_BASE + i as i32);
        }
        for i in 0..self.registered_custom_hotkeys {
            unregister_hotkey(self.hwnd, CUSTOM_ACTION_HOTKEY_BASE + i as i32);
        }
        self.registered_custom_hotkeys = 0;
    }

    fn register_all_hotkeys(&mut self) {
        self.unregister_all_hotkeys();

        let s = &self.state.settings_mgr.settings;
        for (i, &act) in HotkeyAction::ALL_GLOBAL.iter().enumerate() {
            let g_str = effective_binding(s, act);
            if let Some(g) = parse_gesture(&g_str) {
                if is_valid_for_scope(g, HotkeyScope::Global) {
                    let _ = register_hotkey(
                        self.hwnd,
                        BUILTIN_GLOBAL_HOTKEY_BASE + i as i32,
                        g.win32_mods(),
                        g.vk,
                    );
                }
            }
        }

        for (i, act) in s.custom_actions.iter().enumerate() {
            if let Some((cm, cvk)) = try_parse_hotkey_gesture(&act.hotkey) {
                let _ = register_hotkey(self.hwnd, CUSTOM_ACTION_HOTKEY_BASE + i as i32, cm, cvk);
            }
            self.registered_custom_hotkeys = i + 1;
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
            HotkeyAction::PasteNextQueue => {
                if !self.state.paste_queue.is_empty() {
                    if !self.visible {
                        let fg = record_foreground_window();
                        if !fg.0.is_null() && fg != self.hwnd {
                            self.state.target_hwnd = fg;
                        }
                    }
                    let next = self.state.paste_queue.remove(0);
                    self.paste_item(&next, false);
                }
            }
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
                let latest = self.state.cards.first().cloned().or_else(|| {
                    self.state
                        .db
                        .get_recent_items("", "all", 1)
                        .ok()
                        .and_then(|mut v| v.pop())
                });
                if let Some(it) = latest {
                    self.paste_item(&it, true);
                }
            }
            HotkeyAction::ToggleWindowMode => {
                let next = if self.is_sidebar() {
                    "Centered"
                } else {
                    "Sidebar"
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
                if self.is_sidebar() {
                    self.state.sidebar_view = SidebarView::Clipboard;
                }
                self.state.overlay = ActiveOverlay::None;
                self.state.focused = FocusedField::Search;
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
                    if let Some(pos) = self.state.paste_queue.iter().position(|q| q.id == it.id) {
                        self.state.paste_queue.remove(pos);
                    } else {
                        self.state.paste_queue.push(it);
                    }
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
                if self.is_sidebar() {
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
            _ => false,
        }
    }

    fn update_tray_tooltip(&self) {
        let Some(ref t) = self.tray else { return };
        let lang = self.state.lang();
        if self.state.external_batch_active {
            let tip = format!(
                "CopyBox · {}",
                tr_fmt1(lang, "ExtBatchTitle", self.state.external_batch_items.len())
            );
            t.update_tooltip(&tip);
        } else {
            let hk = effective_binding(&self.state.settings_mgr.settings, HotkeyAction::ToggleWindow);
            if hk.is_empty() {
                t.update_tooltip("CopyBox");
            } else {
                t.update_tooltip(&format!("CopyBox ({hk})"));
            }
        }
    }

    fn toggle_external_batch(&mut self) {
        let lang = self.state.lang().to_string();
        if self.state.external_batch_active {
            self.state.external_batch_active = false;
            play_copy_cue(&self.state.settings_mgr.settings);
            self.state.set_toast(tr(&lang, "ExtBatchOffToast"));
        } else {
            self.state.external_batch_items.clear();
            self.state.external_batch_active = true;
            play_pop_cue(&self.state.settings_mgr.settings);
            self.state.set_toast(tr(&lang, "ExtBatchOnToast"));
        }
        self.update_tray_tooltip();
        if self.visible {
            self.invalidate();
        }
    }

    fn collect_external_batch_item(&mut self, item: ClipboardItem) {
        if !self.state.external_batch_active {
            return;
        }
        if self
            .state
            .external_batch_items
            .last()
            .map(|prev| !prev.sha256.is_empty() && prev.sha256 == item.sha256)
            .unwrap_or(false)
        {
            return;
        }
        self.state.external_batch_items.push(item);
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
        }
        self.update_tray_tooltip();
        if self.visible {
            let lang = self.state.lang().to_string();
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
        let strat = self.state.settings_mgr.settings.monitor_strategy.clone();
        let mon = get_target_monitor_bounds(&strat);
        self.dpi_scale = mon.dpi_scale_x.max(1.0) as f32;
        let wr = mon.work_rect;

        if self.is_sidebar() {
            let w = (SIDEBAR_DIP_W * self.dpi_scale).round() as i32;
            let work_h = (wr.bottom - wr.top).max(400);
            let pct = self
                .state
                .settings_mgr
                .settings
                .sidebar_height_percent
                .clamp(45, 100);
            let h = ((work_h as f32 * pct as f32 / 100.0).round() as i32).clamp(320, work_h);
            let align = &self.state.settings_mgr.settings.sidebar_vertical_align;
            let y = if align.eq_ignore_ascii_case("Top") {
                wr.top
            } else if align.eq_ignore_ascii_case("Bottom") {
                wr.bottom - h
            } else {
                wr.top + (work_h - h) / 2
            };

            let edge = &self.state.settings_mgr.settings.dock_edge;
            if edge.eq_ignore_ascii_case("Left") {
                self.active_dock_left = true;
            } else if !edge.eq_ignore_ascii_case("Auto") {
                self.active_dock_left = false;
            }
            let is_left = self.active_dock_left;
            let target_x = if is_left { wr.left } else { wr.right - w };
            let off_x = if is_left { wr.left - w } else { wr.right };
            (mon, off_x, target_x, y, w, h)
        } else {
            let w = (CENTERED_DIP_W * self.dpi_scale).round() as i32;
            let h = (CENTERED_DIP_H * self.dpi_scale).round() as i32;
            let x = wr.left + ((wr.right - wr.left) - w) / 2;
            let y = wr.top + ((wr.bottom - wr.top) - h) / 2;
            (mon, x, x, y, w, h)
        }
    }

    fn apply_sidebar_geometry_live(&mut self) {
        if self.is_sidebar() && self.visible {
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
            && self.slide_anim.is_none()
            && !self.in_modal_dialog
            && self.state.settings_mgr.settings.enable_hover_preview
            && self.state.overlay == ActiveOverlay::None
            && !(self.is_sidebar() && self.state.sidebar_view != SidebarView::Clipboard)
            && self.state.dragging_slider.is_none()
            && self.drag_candidate.is_none()
            && self.alt_drag_paste.is_none()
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
            if let Ok(cur) = LoadCursorW(None, IDC_ARROW) {
                let _ = SetCursor(cur);
            }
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

        let copied = if multi_items.len() >= 2 {
            copy_multiple_items_to_clipboard(
                &multi_items,
                &self.state.settings_mgr.settings,
                &self.state.clip_guard,
            )
            .0
        } else {
            copy_item_to_clipboard(
                &item,
                &self.state.settings_mgr.settings,
                &self.state.clip_guard,
                None,
                false,
            )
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

        let keep_open = (self.is_sidebar() && self.state.is_pinned)
            || (!self.is_sidebar() && !self.state.settings_mgr.settings.hide_on_deactivate);
        if !keep_open {
            self.dismiss_window(false);
        } else {
            self.state.set_toast(tr(&lang, "ToastAltDragPasted"));
            self.invalidate();
        }
        drop_paste_at_cursor(target_hwnd, &self.state.settings_mgr.settings);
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
        let mon = get_target_monitor_bounds(&self.state.settings_mgr.settings.monitor_strategy);
        self.preview_popup.show_for_item(
            gfx,
            &self.state,
            &item,
            owner_rect,
            card_rect,
            self.active_dock_left,
            !self.is_sidebar(),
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

    fn install_noactivate_kb_hook(&mut self) {
        if self.is_sidebar() && self.state.is_pinned {
            self.uninstall_noactivate_kb_hook();
            return;
        }
        ACTIVE_KB_HOOK_HWND.store(self.hwnd.0 as isize, Ordering::SeqCst);
        KB_HOOK_ARMED.store(true, Ordering::SeqCst);
        if self.kb_hook.is_some() {
            return;
        }
        unsafe {
            let hmod: windows::Win32::Foundation::HINSTANCE = GetModuleHandleW(None)
                .map(Into::into)
                .unwrap_or_default();
            if let Ok(hh) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(low_level_keyboard_proc), hmod, 0)
            {
                self.kb_hook = Some(hh);
            }
        }
    }

    fn uninstall_noactivate_kb_hook(&mut self) {
        KB_HOOK_ARMED.store(false, Ordering::SeqCst);
        ACTIVE_KB_HOOK_HWND.store(0, Ordering::SeqCst);
        if let Some(hh) = self.kb_hook.take() {
            unsafe {
                let _ = UnhookWindowsHookEx(hh);
            }
        }
    }

    fn handle_noactivate_key(&mut self, vk: u16, mods: isize) {
        if !self.visible || self.in_modal_dialog || unsafe { IsIconic(self.hwnd).as_bool() } {
            return;
        }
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
            } else if self.is_sidebar() && self.state.sidebar_view == SidebarView::Hotkeys {
                self.state.sidebar_view = SidebarView::Settings;
                self.invalidate();
            } else if self.is_sidebar() && self.state.sidebar_view == SidebarView::Settings {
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
            if self.is_sidebar() {
                self.state.sidebar_view = SidebarView::Clipboard;
            }
            self.state.overlay = ActiveOverlay::None;
            self.state.focused = FocusedField::Search;
            self.activate_for_input();
            self.invalidate();
            return;
        }

        // Only run list navigation/paste while viewing clipboard cards (not inside Settings/Overlays)
        if self.state.overlay != ActiveOverlay::None
            || (self.is_sidebar() && self.state.sidebar_view != SidebarView::Clipboard)
        {
            return;
        }

        let n = self.state.cards.len();
        if n == 0 {
            return;
        }
        let cols = if self.is_sidebar() { 1 } else { 2 };
        if vk == VK_DOWN.0 {
            self.state.selected_index = (self.state.selected_index + cols).min(n - 1);
            let est_y = (self.state.selected_index / cols) as f32 * 96.0;
            if est_y > self.state.list_scroll_y + 380.0 {
                self.state.list_scroll_y = (est_y - 320.0).clamp(0.0, self.state.list_max_scroll);
            }
            self.invalidate();
        } else if vk == VK_UP.0 {
            self.state.selected_index = self.state.selected_index.saturating_sub(cols);
            let est_y = (self.state.selected_index / cols) as f32 * 96.0;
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
            if self.is_sidebar() {
                self.state.sidebar_view = SidebarView::Settings;
            } else {
                self.state.overlay = ActiveOverlay::CenteredSettings;
            }
        }

        let want_centered = !self.is_sidebar();
        if self.mode_styled_centered != want_centered {
            self.sync_window_mode_styles(false);
        }

        if self.is_sidebar() && !self.visible {
            let strat = self.state.settings_mgr.settings.monitor_strategy.clone();
            let mon = get_target_monitor_bounds(&strat);
            self.resolve_dock_left_for_cursor(&mon);
        }

        let (_, off_x, target_x, y, w, h) = self.compute_target_geometry();
        if self.chrome_dirty {
            self.apply_visual_chrome();
        }
        // Keep WS_EX_NOACTIVATE active so opening CopyBox NEVER steals focus from Explorer inline rename / input fields!
        self.ensure_noactivate_style();

        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_IDLE_TRIM);
            if self.is_sidebar() && !self.visible {
                // Place off-screen at final size & pre-render full Direct2D frame BEFORE sliding;
                // SW_SHOWNOACTIVATE guarantees the active foreground app (e.g. Explorer F2 rename) NEVER loses focus!
                let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, off_x, y, w, h, SWP_NOACTIVATE);
                if self.uses_layered_surface() {
                    self.paint();
                    let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                } else {
                    let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                    self.paint();
                }
                let _ = ValidateRect(self.hwnd, None);

                self.slide_anim = Some(SlideAnim {
                    start_x: off_x,
                    target_x,
                    y,
                    started_at: Instant::now(),
                    duration_ms: 145.0,
                    hide_on_finish: false,
                });
                start_vsync_anim_pacer(self.hwnd);
            } else {
                self.slide_anim = None;
                stop_vsync_anim_pacer();
                if self.is_sidebar() {
                    let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, target_x, y, w, h, SWP_NOACTIVATE);
                    if self.uses_layered_surface() {
                        self.paint();
                        let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                    } else {
                        let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                        self.paint();
                    }
                } else {
                    // SW_SHOWNOACTIVATE restores iconic Centered window & raises above foreground via HWND_TOP
                    // WITHOUT activating CopyBox or stealing Explorer/editor input focus!
                    if IsIconic(self.hwnd).as_bool() {
                        let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                    }
                    let _ = SetWindowPos(self.hwnd, HWND_TOP, target_x, y, w, h, SWP_NOACTIVATE);
                    self.paint();
                    let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                    let _ = SetWindowPos(self.hwnd, HWND_TOP, target_x, y, w, h, SWP_NOACTIVATE);
                }
                let _ = ValidateRect(self.hwnd, None);
            }

            self.visible = true;
            self.shown_at = Instant::now();
            self.outside_hover_ticks = 0;
            self.mouse_entered_after_show = false;
            self.prev_mouse_down = ((GetAsyncKeyState(VK_LBUTTON.0 as i32)
                | GetAsyncKeyState(VK_RBUTTON.0 as i32)) as u16
                & 0x8000)
                != 0;
            self.edge_dwell_ticks = 0;
            let _ = SetTimer(self.hwnd, TIMER_MEM_REFRESH, 2000, None);
            if self.is_sidebar() {
                let _ = SetTimer(self.hwnd, TIMER_CLICK_OUTSIDE, 25, None);
                self.install_outside_mouse_hook();
            } else {
                let _ = KillTimer(self.hwnd, TIMER_CLICK_OUTSIDE);
                if self.state.settings_mgr.settings.hide_on_deactivate {
                    self.install_outside_mouse_hook();
                } else {
                    self.uninstall_outside_mouse_hook();
                }
            }
            if arm_kb_nav && !open_settings {
                self.install_noactivate_kb_hook();
            } else {
                self.uninstall_noactivate_kb_hook();
            }
            self.sync_hw_timer();
        }

        play_pop_cue(&self.state.settings_mgr.settings);
    }

    fn hide_window(&mut self, animate_sidebar: bool) {
        if !self.visible {
            return;
        }
        self.cancel_recording_hotkey();
        self.cancel_hover_preview();
        self.state.focused = FocusedField::None;
        self.state.dragging_slider = None;
        self.hover_pt = None;

        self.uninstall_outside_mouse_hook();
        self.uninstall_noactivate_kb_hook();
        self.ensure_noactivate_style();
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_MEM_REFRESH);
            let _ = KillTimer(self.hwnd, TIMER_HW_SYNC);
            let _ = KillTimer(self.hwnd, TIMER_CLICK_OUTSIDE);
        }

        if animate_sidebar && self.is_sidebar() {
            let (_, off_x, target_x, y, _w, _h) = self.compute_target_geometry();
            let cur_x = get_window_rect(self.hwnd).map(|r| r.left).unwrap_or(target_x);
            self.slide_anim = Some(SlideAnim {
                start_x: cur_x,
                target_x: off_x,
                y,
                started_at: Instant::now(),
                duration_ms: 115.0,
                hide_on_finish: true,
            });
            start_vsync_anim_pacer(self.hwnd);
            self.visible = false;
        } else {
            self.finish_hide_cleanup();
        }
    }

    fn finish_hide_cleanup(&mut self) {
        self.cancel_hover_preview();
        self.slide_anim = None;
        stop_vsync_anim_pacer();
        self.uninstall_outside_mouse_hook();
        self.uninstall_noactivate_kb_hook();
        self.ensure_noactivate_style();
        self.visible = false;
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

    /// Minimizes Centered mode cleanly onto the Windows Taskbar (keeps the Taskbar icon alive,
    /// NEVER retracts to the system tray). When `activate_next` is false (e.g. clicking outside onto
    /// another app), uses `SW_SHOWMINNOACTIVE` so focus of the user's clicked window is never disturbed.
    fn minimize_centered_to_taskbar(&mut self, activate_next: bool) {
        if self.is_sidebar() || !self.visible {
            return;
        }
        self.cancel_recording_hotkey();
        self.cancel_hover_preview();
        self.state.focused = FocusedField::None;
        self.state.dragging_slider = None;
        self.hover_pt = None;
        self.uninstall_outside_mouse_hook();
        self.uninstall_noactivate_kb_hook();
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

    /// Context-aware soft dismiss: slides Sidebar off-edge (tray-only drawer), while keeping
    /// Centered mode saved as a minimized window on the Windows Taskbar instead of retracting to tray.
    fn dismiss_window(&mut self, animate_sidebar: bool) {
        if self.is_sidebar() {
            self.hide_window(animate_sidebar);
        } else {
            self.minimize_centered_to_taskbar(false);
        }
    }

    fn toggle_window(&mut self, from_hotkey: bool) {
        let iconic = unsafe { IsIconic(self.hwnd).as_bool() };
        if self.is_sidebar() {
            if self.visible && !iconic {
                self.hide_window(true);
            } else {
                self.show_window_ex(false, from_hotkey);
            }
        } else if self.visible && !iconic && is_window_above_foreground(self.hwnd) {
            self.minimize_centered_to_taskbar(false);
        } else {
            self.show_window_ex(false, from_hotkey);
        }
    }

    fn sync_hw_timer(&mut self) {
        let need_hw = self.visible
            && self.is_sidebar()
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

    fn step_slide_anim(&mut self) {
        let Some(anim) = self.slide_anim else {
            stop_vsync_anim_pacer();
            return;
        };
        let t = (anim.started_at.elapsed().as_secs_f32() * 1000.0 / anim.duration_ms).clamp(0.0, 1.0);
        // Silky ease-out cubic curve synced 1:1 to DWM VSync
        let eased = 1.0 - (1.0 - t).powi(3);
        let cur_x = anim.start_x + ((anim.target_x - anim.start_x) as f32 * eased).round() as i32;
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                cur_x,
                anim.y,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        if t >= 1.0 {
            if anim.hide_on_finish {
                self.finish_hide_cleanup();
            } else {
                self.slide_anim = None;
                stop_vsync_anim_pacer();
            }
        }
    }

    fn poll_click_outside(&mut self) {
        if !self.visible
            || self.in_modal_dialog
            || self.state.dragging_slider.is_some()
            || self.drag_candidate.is_some()
        {
            return;
        }
        let should_auto_hide = if self.is_sidebar() {
            !self.state.is_pinned
        } else {
            self.state.settings_mgr.settings.hide_on_deactivate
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
        if !self.is_sidebar()
            || self.in_modal_dialog
            || self.state.dragging_slider.is_some()
            || self.drag_candidate.is_some()
        {
            self.edge_dwell_ticks = 0;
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
            if self.last_hide_at.elapsed().as_millis() < 350 || s.is_manual_dnd_mode {
                self.edge_dwell_ticks = 0;
                return;
            }
            let mon = get_target_monitor_bounds(&s.monitor_strategy);
            let in_y = pt.y >= mon.work_rect.top + 24 && pt.y <= mon.work_rect.bottom - 24;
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
                    self.edge_dwell_ticks = self.edge_dwell_ticks.saturating_add(1);
                    if self.edge_dwell_ticks >= 2 {
                        self.edge_dwell_ticks = 0;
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
            self.edge_dwell_ticks = 0;
            return;
        }

        // Scenario 2 (matches v3.9.0 SidebarWindow.xaml.cs, works 100% even over Admin/UIPI windows!):
        // When Sidebar is visible & unpinned, retract automatically once cursor moves away from the drawer!
        self.edge_dwell_ticks = 0;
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
                let x_outside = if self.active_dock_left {
                    pt.x > wr.right + 28
                } else {
                    pt.x < wr.left - 28
                };
                let y_outside = pt.y < wr.top - 28 || pt.y > wr.bottom + 28;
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
                if actively_shown {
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

        if actively_shown {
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

    fn copy_item(&mut self, item: &ClipboardItem, plain: bool) {
        let Some(inputs) = self.resolve_template_inputs(item) else {
            return;
        };
        if copy_item_to_clipboard(
            item,
            &self.state.settings_mgr.settings,
            &self.state.clip_guard,
            inputs.as_ref(),
            plain,
        ) {
            play_copy_cue(&self.state.settings_mgr.settings);
            let msg = tr(
                self.state.lang(),
                if item.is_file() && plain {
                    "ToastPathCopied"
                } else {
                    "ToastCopied"
                },
            )
            .to_string();
            self.state.set_toast(msg);
            self.invalidate();
        } else if item.is_file() && !plain {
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
        let settings = self.state.settings_mgr.settings.clone();
        let guard = self.state.clip_guard.clone();
        let keep_open = self.is_sidebar() && self.state.is_pinned;

        let ok = paste_item_to_target(
            item,
            target,
            &settings,
            &guard,
            inputs.as_ref(),
            plain,
            || {
                if !keep_open {
                    self.dismiss_window(false);
                }
            },
        );
        if ok && keep_open {
            let key = if plain {
                "ToastPlainPasted"
            } else {
                "ToastPasted"
            };
            let msg = tr(self.state.lang(), key).to_string();
            self.state.set_toast(msg);
            self.invalidate();
        } else if !ok && item.is_file() && !plain {
            let msg = tr(self.state.lang(), "ToastFileMissing").to_string();
            self.state.set_toast(msg);
            self.invalidate();
        }
    }

    fn find_card_by_id(&self, id: i64) -> Option<ClipboardItem> {
        self.state.cards.iter().find(|c| c.id == id).cloned()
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

    fn handle_card_menu_choice(&mut self, item: &ClipboardItem, choice: CardMenuChoice) {
        let lang = self.state.lang().to_string();
        match choice {
            CardMenuChoice::Copy => self.copy_item(item, false),
            CardMenuChoice::PastePlain => self.paste_item(item, true),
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
                if let Some(pos) = self.state.paste_queue.iter().position(|q| q.id == item.id) {
                    self.state.paste_queue.remove(pos);
                } else {
                    self.state.paste_queue.push(item.clone());
                }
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
                let _ = self.state.db.delete_item(item.id);
                self.state.paste_queue.retain(|q| q.id != item.id);
                self.state.reload_all();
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
                self.cancel_recording_hotkey();
                self.state.sidebar_view = view;
                self.state.focused = FocusedField::None;
                self.sync_hw_timer();
            }
            UiAction::OpenSettings => {
                self.cancel_recording_hotkey();
                self.state.settings_scroll_y = 0.0;
                self.state.focused = FocusedField::None;
                if self.is_sidebar() {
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
                if self.is_sidebar() {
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
                if self.is_sidebar() {
                    self.state.sidebar_view = SidebarView::Hotkeys;
                } else {
                    self.state.overlay = ActiveOverlay::CenteredHotkeys;
                }
            }
            UiAction::CloseHotkeysView => {
                self.cancel_recording_hotkey();
                self.state.focused = FocusedField::None;
                if self.is_sidebar() {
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
                let next = if is_light_theme(&self.state.settings_mgr.settings.theme_mode) {
                    "Dark"
                } else {
                    "Light"
                };
                self.state.settings_mgr.settings.theme_mode = next.to_string();
                let _ = self.state.settings_mgr.save();
                self.apply_visual_chrome();
            }
            UiAction::MinimizeWindow => {
                if !self.is_sidebar() {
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
            UiAction::DragWindowHeader => unsafe {
                let _ = ReleaseCapture();
                let _ = SendMessageW(
                    self.hwnd,
                    WM_NCLBUTTONDOWN,
                    WPARAM(HTCAPTION as usize),
                    LPARAM(0),
                );
                return;
            },
            UiAction::FocusField(f) => {
                self.state.focused = f;
                if f != FocusedField::None {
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
            UiAction::MultiPasteMerged => {
                let items = self.state.selected_multi_items();
                if !items.is_empty() {
                    let count = items.len();
                    let target = self.state.target_hwnd;
                    let settings = self.state.settings_mgr.settings.clone();
                    let guard = self.state.clip_guard.clone();
                    let keep_open = self.is_sidebar() && self.state.is_pinned;
                    let (ok, as_files) = paste_multiple_items_to_target(
                        &items,
                        target,
                        &settings,
                        &guard,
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
                let mut added = 0usize;
                for it in items {
                    if !self.state.paste_queue.iter().any(|q| q.id == it.id) {
                        self.state.paste_queue.push(it);
                        added += 1;
                    }
                }
                if added > 0 {
                    self.state.set_toast(tr_fmt1(&lang, "MultiQueuedToast", added));
                }
                self.state.clear_multi_select();
            }
            UiAction::MultiDeleteSelected => {
                let ids = self.state.selected_card_ids.clone();
                if !ids.is_empty() {
                    let n = ids.len();
                    for id in &ids {
                        let _ = self.state.db.delete_item(*id);
                    }
                    self.state.paste_queue.retain(|q| !ids.contains(&q.id));
                    self.state.clear_multi_select();
                    self.state.reload_all();
                    self.state.set_toast(tr_fmt1(&lang, "MultiDeletedToast", n));
                }
            }
            UiAction::ClearMultiSelect => {
                self.state.clear_multi_select();
            }
            UiAction::CycleMultiCopySeparator => {
                let next = match self.state.settings_mgr.settings.multi_copy_separator.as_str() {
                    "\n" => " ",
                    " " => ", ",
                    _ => "\n",
                };
                self.state.settings_mgr.settings.multi_copy_separator = next.to_string();
                let _ = self.state.settings_mgr.save();
            }
            UiAction::ToggleExternalBatch => {
                self.toggle_external_batch();
                return;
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
                let mut added = 0usize;
                for it in items {
                    if !self.state.paste_queue.iter().any(|q| q.id == it.id) {
                        self.state.paste_queue.push(it);
                        added += 1;
                    }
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
            UiAction::PasteNextQueue => {
                if !self.state.paste_queue.is_empty() {
                    let next = self.state.paste_queue.remove(0);
                    self.paste_item(&next, false);
                }
            }
            UiAction::ClearQueue => {
                self.state.paste_queue.clear();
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
                    if it.is_image() && spawn_pin_image_window(Path::new(&it.full_image_path)) {
                        self.state.set_toast(tr(&lang, "ToastPinOpened"));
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
            UiAction::CardCopy(id) => {
                if let Some(it) = self.find_card_by_id(id) {
                    self.copy_item(&it, false);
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
                    let in_q = self.state.paste_queue.iter().any(|q| q.id == id);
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
                let _ = self.state.db.delete_item(id);
                self.state.paste_queue.retain(|q| q.id != id);
                self.state.reload_all();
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
                    self.sync_hw_timer();
                    self.sync_window_mode_styles(true);
                    return;
                }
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
            UiAction::ToggleStartWithWindows => {
                let next = !self.state.settings_mgr.settings.start_with_windows;
                if set_start_with_windows(next) {
                    self.state.settings_mgr.settings.start_with_windows = next;
                    let _ = self.state.settings_mgr.save();
                }
            }
            UiAction::SetTheme(theme) => {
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
            UiAction::SetDoubleClickAction(a) => {
                self.state.settings_mgr.settings.double_click_action = a.to_string();
                let _ = self.state.settings_mgr.save();
            }
            UiAction::ToggleHideOnDeactivate => {
                let next = !self.state.settings_mgr.settings.hide_on_deactivate;
                self.state.settings_mgr.settings.hide_on_deactivate = next;
                let _ = self.state.settings_mgr.save();
                if !self.is_sidebar() && self.visible {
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
            UiAction::TrimMemoryNow => {
                self.thumbs.clear();
                trim_working_set();
                self.state.memory_text = get_formatted_memory_usage();
                self.state.set_toast(self.state.memory_text.clone());
            }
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
        unsafe {
            if IsIconic(self.hwnd).as_bool() {
                return;
            }
        }
        let mut rc = RECT::default();
        unsafe {
            if GetClientRect(self.hwnd, &mut rc).is_err() {
                return;
            }
        }
        let px_w = (rc.right - rc.left).max(1) as u32;
        let px_h = (rc.bottom - rc.top).max(1) as u32;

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
        let is_sb = self.is_sidebar();
        let use_layered = self.uses_layered_surface();

        if use_layered {
            // TRUE per-pixel 32bpp premultiplied alpha via UpdateLayeredWindow(ULW_ALPHA):
            // Renders BOTH Sidebar and Centered with background-only transparency while keeping
            // foreground text, icons & images 100% opaque (alpha=255) at every opacity level!
            if self.layered.is_none() {
                self.layered = LayeredSurface::new(gfx, px_w, px_h).ok();
            }
            if let Some(ref mut surf) = self.layered {
                if surf.ensure_size(px_w, px_h).is_ok() {
                    let hover = self.hover_pt;
                    let state = &mut self.state;
                    let res = surf.render_and_present(
                        self.hwnd,
                        gfx,
                        &mut self.thumbs,
                        self.dpi_scale,
                        |canvas| {
                            if is_sb {
                                render_sidebar(canvas, state, dip_w, dip_h, hover);
                            } else {
                                render_centered(canvas, state, dip_w, dip_h, hover);
                            }
                        },
                    );
                    if res.is_ok() {
                        self.last_layered_ok = true;
                    } else {
                        self.last_layered_ok = false;
                        self.thumbs.clear();
                        self.layered = None;
                    }
                }
            }
            self.sync_hover_preview();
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
            // Prevents 96-DPI vs 120/144-DPI mismatch (e.g. after --silent boot or monitor DPI changes).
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
        WM_MOUSEACTIVATE => {
            // NEVER steal foreground focus on click unless CopyBox is already foreground for typing/IME!
            // Clicking a text input or hotkey keycap calls `activate_for_input()` explicitly in WM_LBUTTONDOWN.
            if GetForegroundWindow() != hwnd {
                return LRESULT(MA_NOACTIVATE as isize);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            if let Some(h) = get_host(hwnd) {
                if h.visible || h.slide_anim.is_some() {
                    h.paint();
                }
            }
            let _ = EndPaint(hwnd, &ps);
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
                    if h.visible && h.slide_anim.is_none() {
                        let (_, _, tx, y, w, hpx) = h.compute_target_geometry();
                        let z = if h.is_sidebar() {
                            HWND_TOPMOST
                        } else {
                            HWND_NOTOPMOST
                        };
                        let _ = SetWindowPos(hwnd, z, tx, y, w, hpx, SWP_NOACTIVATE);
                        h.invalidate();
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
                    if h.visible && !h.is_sidebar() && h.uses_layered_surface() {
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
                let id = wparam.0 as i32;
                let global_end = BUILTIN_GLOBAL_HOTKEY_BASE + HotkeyAction::ALL_GLOBAL.len() as i32;
                if id >= BUILTIN_GLOBAL_HOTKEY_BASE && id < global_end {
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
                        }
                        TRAY_CMD_DND => {
                            h.state.settings_mgr.settings.is_manual_dnd_mode = !dnd;
                            let _ = h.state.settings_mgr.save();
                        }
                        TRAY_CMD_CLEAR => {
                            h.dispatch_action(UiAction::ClearHistoryConfirm, 0.0);
                        }
                        TRAY_CMD_SETTINGS => h.show_window(true),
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
                        if h.visible && h.slide_anim.is_none() {
                            h.state.memory_text = get_formatted_memory_usage();
                            h.invalidate();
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
                    _ => {}
                }
            }
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if let Some(h) = get_host(hwnd) {
                let active_state = (wparam.0 & 0xFFFF) as u32;
                if active_state != WA_INACTIVE {
                    if !h.is_sidebar() && h.visible {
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
                } else if h.visible && !h.in_modal_dialog {
                    h.ensure_noactivate_style();
                    if h.is_sidebar() {
                        if !h.state.is_pinned && h.shown_at.elapsed().as_millis() >= 180 {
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
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if let Some(h) = get_host(hwnd) {
                // Never trigger redundant Direct2D hover repaints while window is actively sliding!
                if h.slide_anim.is_some() {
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

                if let Some(sl) = h.state.dragging_slider.clone() {
                    h.handle_slider_at(&sl, dip_x);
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
                    if let Ok(cur) = LoadCursorW(None, if inside { IDC_NO } else { IDC_CROSS }) {
                        let _ = SetCursor(cur);
                    }
                    return LRESULT(0);
                }

                // Native COM OLE Drag & Drop (or Alt+Drag Drop-Paste) when dragging a card > 6px
                if let Some((idx, sx, sy)) = h.drag_candidate {
                    let lbtn = (wparam.0 & 0x0001) != 0;
                    if !lbtn {
                        h.drag_candidate = None;
                        h.pending_multi_toggle = None;
                        let _ = ReleaseCapture();
                    } else if (raw_x - sx).abs() > 6 || (raw_y - sy).abs() > 6 {
                        let alt = (GetKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0;
                        h.drag_candidate = None;
                        h.pending_multi_toggle = None;
                        if alt {
                            h.alt_drag_paste = Some(idx);
                            h.in_modal_dialog = true;
                            let lang = h.state.lang().to_string();
                            h.state.set_toast(tr(&lang, "ToastAltDragPasteHint"));
                            if let Ok(cur) = LoadCursorW(None, IDC_NO) {
                                let _ = SetCursor(cur);
                            }
                            h.invalidate();
                            return LRESULT(0);
                        }
                        let _ = ReleaseCapture();
                        if let Some(item) = h.state.cards.get(idx).cloned() {
                            h.in_modal_dialog = true;
                            // Temporarily lift WS_EX_NOACTIVATE (without activating) so OLE DoDragDrop
                            // tracks cross-process drop targets cleanly on Windows 10/11.
                            let prev_ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                            let had_noact = (prev_ex & (WS_EX_NOACTIVATE.0 as isize)) != 0;
                            if had_noact {
                                SetWindowLongPtrW(
                                    hwnd,
                                    GWL_EXSTYLE,
                                    prev_ex & !(WS_EX_NOACTIVATE.0 as isize),
                                );
                            }
                            let multi_items = if h.state.selected_card_ids.len() >= 2
                                && h.state.selected_card_ids.contains(&item.id)
                            {
                                h.state.selected_multi_items()
                            } else {
                                Vec::new()
                            };

                            let outcome = if multi_items.len() >= 2 {
                                if let Some(paths) = collect_multi_file_paths(&multi_items) {
                                    let valid: Vec<String> = paths
                                        .iter()
                                        .filter(|p| p.starts_with(r"\\") || Path::new(p).exists())
                                        .cloned()
                                        .collect();
                                    if valid.is_empty() {
                                        let joined = paths.join("\r\n");
                                        start_ole_drag_ex(Some(&joined), None, None)
                                    } else {
                                        // Pure Windows Explorer-identical file drag (no CF_UNICODETEXT hijacking web chat drop handlers)
                                        start_ole_drag_ex(None, Some(&valid), None)
                                    }
                                } else {
                                    let merged = merge_items_text(
                                        &multi_items,
                                        &h.state.settings_mgr.settings,
                                    );
                                    start_ole_drag_ex(Some(&merged), None, None)
                                }
                            } else if item.is_image() && Path::new(&item.full_image_path).exists() {
                                let files = [item.full_image_path.clone()];
                                start_ole_drag_ex(
                                    None,
                                    Some(&files),
                                    Some(Path::new(&item.full_image_path)),
                                )
                            } else if item.is_file() {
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
                                if valid.is_empty() {
                                    start_ole_drag_ex(Some(&item.content), None, None)
                                } else {
                                    // Pure Explorer-identical Shell file drag so Electron/Antigravity/WeChat attach files cleanly
                                    start_ole_drag_ex(None, Some(&valid), None)
                                }
                            } else {
                                start_ole_drag_ex(Some(&item.content), None, None)
                            };
                            if had_noact {
                                h.ensure_noactivate_style();
                            }
                            h.in_modal_dialog = false;
                            match outcome.uipi_mismatch {
                                UipiMismatch::TargetHigher => {
                                    let lang = h.state.lang().to_string();
                                    h.state.set_toast(tr(&lang, "ToastDragBlockedByUipi"));
                                    h.invalidate();
                                }
                                UipiMismatch::SelfHigher => {
                                    let lang = h.state.lang().to_string();
                                    h.state.set_toast(tr(&lang, "ToastDragBlockedReverseUipi"));
                                    h.invalidate();
                                }
                                UipiMismatch::None => {}
                            }
                            return LRESULT(0);
                        }
                    }
                }

                let hand = h
                    .state
                    .hit_test(dip_x, dip_y)
                    .map(|(_, z)| z.hand_cursor)
                    .unwrap_or(false);
                if let Ok(cur) = LoadCursorW(None, if hand { IDC_HAND } else { IDC_ARROW }) {
                    let _ = SetCursor(cur);
                }
                h.invalidate();
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            if let Some(h) = get_host(hwnd) {
                h.tracking_mouse = false;
                h.hover_pt = None;
                h.cancel_hover_preview();
                h.invalidate();
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            if let Some(h) = get_host(hwnd) {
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
                        UiAction::SliderBrightness
                        | UiAction::SliderVolume
                        | UiAction::SliderOpacity
                        | UiAction::SliderSidebarHeight
                        | UiAction::SliderFontSize => {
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
                                h.drag_candidate = Some((ci, raw_x, raw_y));
                                h.pending_multi_toggle = Some(ci);
                                let _ = SetCapture(hwnd);
                            } else {
                                h.state.toggle_multi_select_card(ci);
                                h.invalidate();
                            }
                        }
                        _ => {
                            if let Some(ci) = card_idx {
                                h.drag_candidate = Some((ci, raw_x, raw_y));
                                let _ = SetCapture(hwnd);
                            }
                            h.dispatch_action(act, dip_x);
                        }
                    }
                } else {
                    h.cancel_recording_hotkey();
                    h.state.focused = FocusedField::None;
                    h.invalidate();
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if let Some(h) = get_host(hwnd) {
                if let Some(idx) = h.alt_drag_paste.take() {
                    let _ = ReleaseCapture();
                    h.in_modal_dialog = false;
                    h.execute_alt_drag_paste(idx);
                    return LRESULT(0);
                }
                let had_drag_cap = h.drag_candidate.take().is_some();
                if let Some(ci) = h.pending_multi_toggle.take() {
                    h.state.toggle_multi_select_card(ci);
                    h.invalidate();
                }
                if let Some(sl) = h.state.dragging_slider.take() {
                    let _ = ReleaseCapture();
                    if sl == UiAction::SliderOpacity
                        || sl == UiAction::SliderSidebarHeight
                        || sl == UiAction::SliderFontSize
                    {
                        let _ = h.state.settings_mgr.save();
                    }
                } else if had_drag_cap {
                    let _ = ReleaseCapture();
                }
            }
            LRESULT(0)
        }
        WM_RBUTTONDOWN => {
            if let Some(h) = get_host(hwnd) {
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
                h.drag_candidate = None;
                h.pending_multi_toggle = None;
                h.state.dragging_slider = None;
                if h.alt_drag_paste.is_some() {
                    h.cancel_alt_drag_paste(false);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => {
            if let Some(h) = get_host(hwnd) {
                h.cancel_hover_preview();
                let dip_x = (lparam.0 & 0xFFFF) as i16 as f32 / h.dpi_scale;
                let dip_y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / h.dpi_scale;
                if let Some((_, zone)) = h.state.hit_test(dip_x, dip_y) {
                    if let Some(idx) = zone.card_idx {
                        if h.state.multi_select_mode {
                            h.state.toggle_multi_select_card(idx);
                            h.invalidate();
                        } else if let Some(item) = h.state.cards.get(idx).cloned() {
                            if h.state
                                .settings_mgr
                                .settings
                                .double_click_action
                                .eq_ignore_ascii_case("PasteAndHide")
                            {
                                h.paste_item(&item, false);
                            } else {
                                h.copy_item(&item, false);
                            }
                        }
                    }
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
                let step = -delta * 46.0;
                let in_hotkeys = (h.is_sidebar() && h.state.sidebar_view == SidebarView::Hotkeys)
                    || h.state.overlay == ActiveOverlay::CenteredHotkeys;
                let in_settings = (h.is_sidebar() && h.state.sidebar_view == SidebarView::Settings)
                    || h.state.overlay == ActiveOverlay::CenteredSettings;
                if in_hotkeys {
                    h.state.hotkeys_scroll_y = (h.state.hotkeys_scroll_y + step)
                        .clamp(0.0, h.state.hotkeys_max_scroll);
                } else if in_settings {
                    h.state.settings_scroll_y = (h.state.settings_scroll_y + step)
                        .clamp(0.0, h.state.settings_max_scroll);
                } else if let Some((_, py)) = h.hover_pt {
                    // Horizontal scroll pills row when wheeling over y in [88..118]
                    if h.is_sidebar() && (88.0..=120.0).contains(&py) {
                        h.state.pills_scroll_x = (h.state.pills_scroll_x + step).clamp(0.0, 320.0);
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
                    if h.alt_drag_paste.is_some() {
                        let _ = ReleaseCapture();
                        h.cancel_alt_drag_paste(true);
                        return LRESULT(0);
                    }
                    h.cancel_hover_preview();
                    if h.state.overlay == ActiveOverlay::CenteredHotkeys {
                        h.state.overlay = ActiveOverlay::CenteredSettings;
                        h.invalidate();
                    } else if h.state.overlay != ActiveOverlay::None {
                        h.state.overlay = ActiveOverlay::None;
                        h.state.focused = FocusedField::None;
                        h.invalidate();
                    } else if h.is_sidebar() && h.state.sidebar_view == SidebarView::Hotkeys {
                        h.state.sidebar_view = SidebarView::Settings;
                        h.invalidate();
                    } else if h.is_sidebar() && h.state.sidebar_view == SidebarView::Settings {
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
                            _ => return LRESULT(0),
                        }
                    }
                    if let Some(f) = h.state.active_text_field_mut() {
                        let mut edited = false;
                        if vk == VK_BACK.0 {
                            edited = f.backspace();
                        } else if vk == VK_DELETE.0 {
                            edited = f.delete();
                        } else if vk == VK_LEFT.0 {
                            f.move_left();
                        } else if vk == VK_RIGHT.0 {
                            f.move_right();
                        } else if vk == VK_HOME.0 {
                            f.move_home();
                        } else if vk == VK_END.0 {
                            f.move_end();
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

                // Card arrow navigation & 1..9 quick paste
                let n = h.state.cards.len();
                if n > 0 {
                    let cols = if h.is_sidebar() { 1 } else { 2 };
                    if vk == VK_DOWN.0 {
                        h.state.selected_index = (h.state.selected_index + cols).min(n - 1);
                        let est_y = (h.state.selected_index / cols) as f32 * 96.0;
                        if est_y > h.state.list_scroll_y + 380.0 {
                            h.state.list_scroll_y = (est_y - 320.0).clamp(0.0, h.state.list_max_scroll);
                        }
                        h.invalidate();
                    } else if vk == VK_UP.0 {
                        h.state.selected_index = h.state.selected_index.saturating_sub(cols);
                        let est_y = (h.state.selected_index / cols) as f32 * 96.0;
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
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CHAR => {
            if let Some(h) = get_host(hwnd) {
                if h.state.recording_hotkey.is_some() {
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
                if h.state.dragging_slider.is_none()
                    && h.last_slider_change.elapsed().as_millis() >= 750
                {
                    h.state.brightness = br;
                    h.state.volume = vol;
                    h.state.vol_muted = muted;
                }
                h.state.media = media;
                h.invalidate();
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
                    && h.shown_at.elapsed().as_millis() >= 180
                {
                    let should_hide = if h.is_sidebar() {
                        !h.state.is_pinned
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
                h.step_slide_anim();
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
                stop_vsync_anim_pacer();
                h.uninstall_outside_mouse_hook();
                h.uninstall_noactivate_kb_hook();
                h.preview_popup.destroy();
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

        let tooltip = tr(state.lang(), "TrayTooltip").to_string();
        let tray = if self_test {
            None
        } else {
            Some(TrayIcon::add(hwnd, app_icon_small.or(app_icon_big), &tooltip))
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
            mode_styled_centered: false,
            surface_is_layered: true,
            last_layered_ok: false,
            visible: false,
            in_modal_dialog: false,
            dpi_scale: init_dpi_scale,
            hover_pt: None,
            tracking_mouse: false,
            drag_candidate: None,
            alt_drag_paste: None,
            pending_multi_toggle: None,
            edge_dwell_ticks: 0,
            outside_hover_ticks: 0,
            mouse_entered_after_show: false,
            last_hide_at: if start_silent {
                Instant::now()
            } else {
                Instant::now() - Duration::from_secs(10)
            },
            last_slider_change: Instant::now() - Duration::from_secs(10),
            registered_custom_hotkeys: 0,
            db_dirty: false,
            chrome_dirty: true,
            shown_at: Instant::now(),
            prev_mouse_down: false,
            mouse_hook: None,
            kb_hook: None,
            slide_anim: None,
            active_dock_left: init_dock_left,
            preview_popup: PreviewPopup::new(),
            pending_preview_card_id: None,
            pending_preview_idx: None,
            lan_queue: Arc::new(Mutex::new(Vec::new())),
            drop_queue: Arc::new(Mutex::new(Vec::new())),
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

        if !host.is_sidebar() {
            host.sync_window_mode_styles(false);
        } else {
            host.apply_visual_chrome();
        }
        let clip_ok = attach_clipboard_listener(hwnd);
        host.register_all_hotkeys();
        let _ = SetTimer(hwnd, TIMER_EDGE_POLL, 50, None);

        // Start cleanly in hidden/idle state + schedule post-shell-init trim
        trim_working_set();
        let _ = SetTimer(hwnd, TIMER_IDLE_TRIM, 1000, None);

        if self_test {
            let cold_ms = t0.elapsed().as_millis();
            let idle_mb =
                copybox_win::memory::get_private_working_set_bytes() as f64 / (1024.0 * 1024.0);

            // Expand window, render real Direct2D frame, measure expanded memory + verify exact DPI, pixel fill & ZERO focus theft!
            let fg_before_sb = GetForegroundWindow();
            host.show_window(false);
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
            let orig_mode = host.state.settings_mgr.settings.window_mode.clone();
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
            let centered_restore_ok = !IsIconic(hwnd).as_bool()
                && IsWindowVisible(hwnd).as_bool()
                && host.visible
                && GetForegroundWindow() != hwnd;
            host.state.settings_mgr.settings.window_mode = orig_mode;

            host.finish_hide_cleanup();
            std::thread::sleep(Duration::from_millis(40));
            let post_hide_mb =
                copybox_win::memory::get_private_working_set_bytes() as f64 / (1024.0 * 1024.0);

            let report = format!(
                "SELF_TEST_OK|cold_start_ms={cold_ms}|idle_mb={idle_mb:.2}|expanded_mb={expanded_mb:.2}|post_hide_mb={post_hide_mb:.2}|clip_listener={clip_ok}|drop_target_ok={drop_target_ok}|cards={}|tags={}|dpi_scale={:.2}|sb_dpi={sb_dpi_x:.1}|sb_px_w={sb_px_w}|sb_dip_w={sb_dip_w:.1}|sb_ulw_ok={sb_ulw_ok}|sb_transp_ulw_ok={sb_transp_ulw_ok}|sb_no_focus_steal={sb_no_focus_steal}|sb_h100={h100}|sb_h75={h75}|sb_height_custom_ok={sb_height_custom_ok}|centered_appwindow={centered_appwindow}|centered_toolwindow={centered_toolwindow}|centered_ulw_ok={centered_layered_ok}|centered_visible={centered_stayed_visible}|centered_no_focus_steal={centered_no_focus_steal}|centered_blur_taskbar_kept={centered_blur_taskbar_kept}|centered_restore_ok={centered_restore_ok}",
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
