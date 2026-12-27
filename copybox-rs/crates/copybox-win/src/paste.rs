use std::collections::HashMap;
use std::mem::size_of;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use copybox_core::card_meta::normalize_plain_text;
use copybox_core::macros::{contains_macro, expand_macros, expand_macros_with_cursor};
use copybox_core::models::{AppSettings, ClipboardItem, FileOutputMode, RichFormatPayload};
use copybox_core::queue::clean_queue_item_text;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE,
    KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEINPUT, VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_ESCAPE, VK_LBUTTON,
    VK_LCONTROL, VK_LEFT, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_RBUTTON, VK_RCONTROL, VK_RETURN,
    VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_TAB, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetSystemMetrics, GetWindow, GetWindowThreadProcessId, IsWindow,
    IsWindowVisible, SetForegroundWindow, GW_OWNER, SM_SWAPBUTTON,
};

use crate::clipboard::{
    get_clipboard_text, set_clipboard_file_drop, set_clipboard_file_drop_and_text,
    set_clipboard_image_file, set_clipboard_text, set_clipboard_text_with_rich_formats,
    ClipboardGuard,
};
use crate::sound::play_paste_cue;

pub fn record_foreground_window() -> HWND {
    unsafe { GetForegroundWindow() }
}

/// Pure policy deciding whether `SetForegroundWindow(target_hwnd)` is needed before sending `Ctrl+V`.
/// When ANY external process (`fg_pid != 0 && fg_pid != current_pid`) is ALREADY foreground—such as
/// Excel with an open owned `Net UI Tool Window` AutoFilter popup—we MUST NOT call `SetForegroundWindow`,
/// because activating `XLMAIN` immediately dismisses its owned AutoFilter dropdown!
pub fn should_call_set_foreground_for_paste(
    fg_pid: u32,
    current_pid: u32,
    has_target: bool,
) -> bool {
    if fg_pid != 0 && fg_pid != current_pid {
        return false;
    }
    has_target
}

/// Pure policy deciding `(need_set_foreground, use_fast_20ms_delay)` right after `on_hide()` runs:
/// - When `!was_self_fg` (CopyBox never took foreground focus, e.g. `WS_EX_NOACTIVATE` over Excel
///   AutoFilter or File Explorer Search/Address/Rename): preserves zero-disturbance behavior —
///   NEVER calls `SetForegroundWindow` if an external process already owns foreground, and uses the
///   crisp 20ms fast path.
/// - When `was_self_fg == true` (CopyBox DID hold foreground before `on_hide()`, e.g. user searched
///   in normal IME mode or dismissed from Centered/Settings): Windows may have activated the wrong
///   Z-order window or left the target mid-`WM_ACTIVATE` (e.g. `CabinetWClass` still restoring
///   child focus to `SearchEditBox`). Force `SetForegroundWindow(target)` whenever the post-hide
///   foreground isn't already `target`, and ALWAYS use the full 60ms settle delay!
pub fn should_restore_foreground_after_hide(
    was_self_fg: bool,
    post_hide_fg_hwnd: isize,
    post_hide_fg_pid: u32,
    current_pid: u32,
    target_hwnd: isize,
) -> (bool, bool) {
    let has_target = target_hwnd != 0;
    if !was_self_fg {
        let external_already_fg = post_hide_fg_pid != 0 && post_hide_fg_pid != current_pid;
        let need_sf = should_call_set_foreground_for_paste(post_hide_fg_pid, current_pid, has_target);
        return (need_sf, !need_sf && external_already_fg);
    }
    let need_sf = has_target
        && (post_hide_fg_hwnd != target_hwnd
            || post_hide_fg_pid == 0
            || post_hide_fg_pid == current_pid);
    (need_sf, false)
}

pub fn is_current_process_foreground() -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return false;
        }
        let mut fg_pid = 0u32;
        GetWindowThreadProcessId(fg, Some(&mut fg_pid));
        fg_pid != 0 && fg_pid == GetCurrentProcessId()
    }
}

/// Ensures an external window is foreground before sending `Ctrl+V`, WITHOUT calling
/// `SetForegroundWindow` if an external process ALREADY held foreground focus before hiding.
/// Returns `true` when it is safe to use the 20ms fast path (external window was continuously fg).
fn ensure_external_foreground_for_paste_ex(target_hwnd: HWND, was_self_fg: bool) -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        let cur_pid = GetCurrentProcessId();
        let mut fg_pid = 0u32;
        if !fg.0.is_null() {
            GetWindowThreadProcessId(fg, Some(&mut fg_pid));
        }
        let (need_sf, use_fast_delay) = should_restore_foreground_after_hide(
            was_self_fg,
            fg.0 as isize,
            fg_pid,
            cur_pid,
            target_hwnd.0 as isize,
        );
        if !need_sf {
            return use_fast_delay;
        }
        let restore = if IsWindow(target_hwnd).as_bool() && IsWindowVisible(target_hwnd).as_bool() {
            target_hwnd
        } else {
            let owner = GetWindow(target_hwnd, GW_OWNER).unwrap_or_default();
            if !owner.0.is_null() && IsWindow(owner).as_bool() {
                owner
            } else {
                target_hwnd
            }
        };
        let _ = SetForegroundWindow(restore);
        false
    }
}

fn ensure_external_foreground_for_paste(target_hwnd: HWND) -> bool {
    ensure_external_foreground_for_paste_ex(target_hwnd, false)
}

/// Injects an unassigned dummy virtual key (`0xE8`, PowerToys/AHK `#MenuMaskKey` standard)
/// down + up so Windows Shell cancels Start Menu activation when `Win` is released after
/// intercepting `Win + V`. Never emits a character or triggers IME.
pub fn send_win_menu_mask_key() {
    unsafe {
        let vk_mask = VIRTUAL_KEY(0xE8);
        let inputs = [
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: vk_mask,
                        ..Default::default()
                    },
                },
            },
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: vk_mask,
                        dwFlags: KEYEVENTF_KEYUP,
                        ..Default::default()
                    },
                },
            },
        ];
        SendInput(&inputs, size_of::<INPUT>() as i32);
    }
}

static PASTE_SERIAL_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
static BATCH_PASTE_ACTIVE: AtomicBool = AtomicBool::new(false);

fn lock_paste_serial() -> MutexGuard<'static, ()> {
    PASTE_SERIAL_LOCK
        .get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

struct BatchActiveGuard;
impl Drop for BatchActiveGuard {
    fn drop(&mut self) {
        BATCH_PASTE_ACTIVE.store(false, Ordering::SeqCst);
    }
}

fn vk_scan_code(vk: VIRTUAL_KEY) -> u16 {
    unsafe { MapVirtualKeyW(vk.0 as u32, MAPVK_VK_TO_VSC) as u16 }
}

pub fn simulate_ctrl_v() {
    let send_one = |vk: VIRTUAL_KEY, up: bool| -> u32 {
        unsafe {
            let input = [INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: vk,
                        wScan: vk_scan_code(vk),
                        dwFlags: if up {
                            KEYEVENTF_KEYUP
                        } else {
                            Default::default()
                        },
                        ..Default::default()
                    },
                },
            }];
            SendInput(&input, size_of::<INPUT>() as i32)
        }
    };
    // Crisp staged keystroke cadence so WPS Office, MS Office, Electron & Win32 apps
    // reliably register Ctrl+V even right after releasing Ctrl+Shift+V or Alt+V!
    // Check SendInput return value on Ctrl DOWN: if blocked by UIPI, skip V completely;
    // otherwise always emit balanced UP strokes so Ctrl can never stick down.
    if send_one(VK_CONTROL, false) == 0 {
        return;
    }
    std::thread::sleep(Duration::from_millis(8));
    let v_sent = send_one(VK_V, false);
    std::thread::sleep(Duration::from_millis(12));
    if v_sent > 0 {
        let _ = send_one(VK_V, true);
        std::thread::sleep(Duration::from_millis(8));
    }
    let _ = send_one(VK_CONTROL, true);
}

pub fn simulate_key_tap(vk: VIRTUAL_KEY) {
    let scan = vk_scan_code(vk);
    unsafe {
        let down = [INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: scan,
                    ..Default::default()
                },
            },
        }];
        let up = [INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: scan,
                    dwFlags: KEYEVENTF_KEYUP,
                    ..Default::default()
                },
            },
        }];
        SendInput(&down, size_of::<INPUT>() as i32);
        std::thread::sleep(Duration::from_millis(10));
        SendInput(&up, size_of::<INPUT>() as i32);
    }
}

/// Sends `count` rapid, reliable taps of `vk` in batched `SendInput` bursts so large
/// `{{cursor}}` repositions finish in tens of milliseconds instead of stalling on Windows'
/// 15.6ms timer granularity!
pub fn simulate_key_taps_fast(vk: VIRTUAL_KEY, count: usize, extended: bool) {
    let n = count.min(512);
    if n == 0 {
        return;
    }
    let scan = vk_scan_code(vk);
    let ext_flag = if extended {
        KEYEVENTF_EXTENDEDKEY
    } else {
        Default::default()
    };
    // Single Backspace (e.g. VV leading-'v' cleanup): split Down/Up by 6ms with real hardware scan
    // code so RDP / VMs / Electron / IME targets never drop a 0ms zero-scan Backspace!
    if n == 1 && vk == VK_BACK {
        let down = [INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: scan,
                    dwFlags: ext_flag,
                    ..Default::default()
                },
            },
        }];
        let up = [INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: scan,
                    dwFlags: ext_flag | KEYEVENTF_KEYUP,
                    ..Default::default()
                },
            },
        }];
        unsafe {
            SendInput(&down, size_of::<INPUT>() as i32);
        }
        std::thread::sleep(Duration::from_millis(6));
        unsafe {
            SendInput(&up, size_of::<INPUT>() as i32);
        }
        return;
    }
    const CHUNK_TAPS: usize = 16;
    let mut remaining = n;
    let mut batch: Vec<INPUT> = Vec::with_capacity(CHUNK_TAPS * 2);
    while remaining > 0 {
        let take = remaining.min(CHUNK_TAPS);
        batch.clear();
        for _ in 0..take {
            batch.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: vk,
                        wScan: scan,
                        dwFlags: ext_flag,
                        ..Default::default()
                    },
                },
            });
            batch.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: vk,
                        wScan: scan,
                        dwFlags: ext_flag | KEYEVENTF_KEYUP,
                        ..Default::default()
                    },
                },
            });
        }
        unsafe {
            SendInput(&batch, size_of::<INPUT>() as i32);
        }
        remaining -= take;
        if remaining > 0 {
            std::thread::sleep(Duration::from_millis(8));
        }
    }
}

/// Erases `backspaces` trigger characters directly at the active caret (used when a Global Text
/// Expander trigger loads a `QueueGroup` preset instead of pasting text).
pub fn erase_trigger_text_at_caret(backspaces: usize, target_hwnd: Option<HWND>) {
    if backspaces == 0 {
        return;
    }
    let raw_hwnd = target_hwnd.map(|h| h.0 as isize).unwrap_or(0);
    std::thread::spawn(move || {
        let _serial = lock_paste_serial();
        if raw_hwnd != 0 {
            let hwnd = HWND(raw_hwnd as *mut _);
            let _ = ensure_external_foreground_for_paste(hwnd);
        }
        std::thread::sleep(Duration::from_millis(16));
        release_held_modifiers_for_paste();
        simulate_key_taps_fast(VK_BACK, backspaces, false);
    });
}

/// Performs inline Global Text Expansion (`;;alias ` -> expanded snippet) directly in the active
/// external input without popping CopyBox's window, restoring `restore_fg` if a template input
/// dialog temporarily took focus, and preserving the user's prior text clipboard when applicable.
pub fn expand_text_inline_at_caret(
    backspaces: usize,
    expanded_text: String,
    cursor_back_steps: usize,
    settings: AppSettings,
    guard: Arc<ClipboardGuard>,
) {
    expand_text_inline_at_caret_for_hwnd(
        backspaces,
        expanded_text,
        cursor_back_steps,
        settings,
        guard,
        None,
    );
}

pub fn expand_text_inline_at_caret_for_hwnd(
    backspaces: usize,
    expanded_text: String,
    cursor_back_steps: usize,
    settings: AppSettings,
    guard: Arc<ClipboardGuard>,
    restore_fg: Option<HWND>,
) {
    if expanded_text.is_empty() {
        return;
    }
    let raw_hwnd = restore_fg.map(|h| h.0 as isize).unwrap_or(0);
    std::thread::spawn(move || {
        let _serial = lock_paste_serial();
        if raw_hwnd != 0 {
            let hwnd = HWND(raw_hwnd as *mut _);
            let _ = ensure_external_foreground_for_paste(hwnd);
            std::thread::sleep(Duration::from_millis(24));
        }
        let prior_clip = get_clipboard_text();
        let est_ms = 2400u64 + (cursor_back_steps as u64 / 16) * 24;
        guard.suppress_internal(est_ms);
        std::thread::sleep(Duration::from_millis(18));
        release_held_modifiers_for_paste();
        simulate_key_taps_fast(VK_BACK, backspaces, false);
        std::thread::sleep(Duration::from_millis(22));
        if set_clipboard_text(&expanded_text) {
            std::thread::sleep(Duration::from_millis(18));
            play_paste_cue(&settings);
            simulate_ctrl_v();
            if cursor_back_steps > 0 {
                std::thread::sleep(Duration::from_millis(55));
                simulate_key_taps_fast(VK_LEFT, cursor_back_steps, true);
            }
            if let Some(prev) = prior_clip {
                std::thread::sleep(Duration::from_millis(220));
                guard.suppress_internal(1200);
                let _ = set_clipboard_text(&prev);
            }
        }
    });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueBatchSeparator {
    Tab,
    Enter,
}

impl QueueBatchSeparator {
    pub fn from_setting(raw: &str) -> Self {
        if raw.eq_ignore_ascii_case("Enter") {
            Self::Enter
        } else {
            Self::Tab
        }
    }

    pub fn vk(self) -> VIRTUAL_KEY {
        match self {
            Self::Tab => VK_TAB,
            Self::Enter => VK_RETURN,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueAutoAdvance {
    None,
    Tab,
    Enter,
}

impl QueueAutoAdvance {
    pub fn from_setting(raw: &str) -> Self {
        if raw.eq_ignore_ascii_case("Tab") {
            Self::Tab
        } else if raw.eq_ignore_ascii_case("Enter") {
            Self::Enter
        } else {
            Self::None
        }
    }

    pub fn vk(self) -> Option<VIRTUAL_KEY> {
        match self {
            Self::None => None,
            Self::Tab => Some(VK_TAB),
            Self::Enter => Some(VK_RETURN),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatchAbortReason {
    None,
    EscPressed,
    FocusChanged,
}

/// Pure foreground-ownership check for Auto-Fill All: once we know the target window's PID,
/// any switch to a different process (e.g. incoming chat popup or Alt+Tab) must abort immediately
/// so remaining queue items are NEVER pasted into the wrong application.
pub fn is_batch_target_still_foreground(initial_pid: u32, current_fg_pid: u32) -> bool {
    if initial_pid == 0 {
        return true;
    }
    current_fg_pid == initial_pid
}

fn current_foreground_pid() -> u32 {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return 0;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, Some(&mut pid));
        pid
    }
}

/// Short non-blocking wait for trigger key (`V`) and mouse button (`LBUTTON`) release during
/// rapid-fire sequential queue pasting (never stalls 140ms while user intentionally holds `Ctrl+Alt`!).
fn wait_and_release_for_rapid_queue_paste() {
    for _ in 0..6 {
        let busy = unsafe {
            let v = (GetAsyncKeyState(VK_V.0 as i32) as u16 & 0x8000) != 0;
            let lbtn = (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0;
            v || lbtn
        };
        if !busy {
            break;
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    release_held_modifiers_for_paste();
    std::thread::sleep(Duration::from_millis(12));
}

struct SerialQueuePasteJob {
    item: ClipboardItem,
    target_raw: isize,
    settings: AppSettings,
    guard: Arc<ClipboardGuard>,
    plain_text_only: bool,
    file_mode: FileOutputMode,
    auto_advance: QueueAutoAdvance,
    already_fg: bool,
}

static SERIAL_QUEUE_PASTE_TX: OnceLock<mpsc::Sender<SerialQueuePasteJob>> = OnceLock::new();

fn serial_queue_paste_sender() -> &'static mpsc::Sender<SerialQueuePasteJob> {
    SERIAL_QUEUE_PASTE_TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<SerialQueuePasteJob>();
        std::thread::spawn(move || {
            while let Ok(job) = rx.recv() {
                let _serial = lock_paste_serial();
                let target = HWND(job.target_raw as *mut _);
                if !target.0.is_null() && unsafe { !IsWindow(target).as_bool() } {
                    continue;
                }
                let mut sequential_followup: Option<String> = None;
                let prepared = if job.item.is_file() {
                    let (files, valid) = extract_item_files_and_valid(&job.item);
                    match plan_file_paste_steps(&files, &valid, job.file_mode, job.plain_text_only)
                    {
                        FilePastePlan::Sequential { files, text } => {
                            job.guard.suppress_internal(2400);
                            if set_clipboard_file_drop(&files) {
                                sequential_followup = Some(text);
                                true
                            } else {
                                false
                            }
                        }
                        _ => copy_item_to_clipboard_with_mode(
                            &job.item,
                            &job.settings,
                            &job.guard,
                            None,
                            job.plain_text_only,
                            job.file_mode,
                        ),
                    }
                } else {
                    copy_item_to_clipboard_with_mode(
                        &job.item,
                        &job.settings,
                        &job.guard,
                        None,
                        job.plain_text_only,
                        job.file_mode,
                    )
                };
                if !prepared {
                    continue;
                }
                let _ = ensure_external_foreground_for_paste(target);
                std::thread::sleep(Duration::from_millis(if job.already_fg { 18 } else { 55 }));
                wait_and_release_for_rapid_queue_paste();
                play_paste_cue(&job.settings);
                simulate_ctrl_v();
                if let Some(txt) = sequential_followup {
                    std::thread::sleep(Duration::from_millis(180));
                    if set_clipboard_text(&txt) {
                        std::thread::sleep(Duration::from_millis(25));
                        simulate_ctrl_v();
                    }
                }
                if let Some(adv_vk) = job.auto_advance.vk() {
                    std::thread::sleep(Duration::from_millis(45));
                    simulate_key_tap(adv_vk);
                }
                // Brief settle so the next queued job never overwrites clipboard before target consumes Ctrl+V
                std::thread::sleep(Duration::from_millis(35));
            }
        });
        tx
    })
}

/// Enqueues a single sequential queue paste onto the strict FIFO serial paste worker, eliminating
/// clipboard overwrite races during rapid-fire `Ctrl+Alt+V` tapping and supporting optional
/// post-paste `Tab` / `Enter` auto-advance and forced plain text.
pub fn paste_queue_item_serial(
    item: ClipboardItem,
    target_hwnd: HWND,
    settings: &AppSettings,
    guard: Arc<ClipboardGuard>,
    plain_text_only: bool,
    file_mode: FileOutputMode,
    auto_advance: QueueAutoAdvance,
    on_hide: impl FnOnce(),
) -> bool {
    let was_self_fg = is_current_process_foreground();
    on_hide();
    let already_fg = ensure_external_foreground_for_paste_ex(target_hwnd, was_self_fg);
    let job = SerialQueuePasteJob {
        item,
        target_raw: target_hwnd.0 as isize,
        settings: settings.clone(),
        guard,
        plain_text_only,
        file_mode,
        auto_advance,
        already_fg,
    };
    serial_queue_paste_sender().send(job).is_ok()
}

/// Cleans a queued clipboard item before pasting (trims trailing `\r\n` from single-line
/// Excel/WPS cells when enabled, leaving multi-line text, images, and files untouched).
pub fn prepare_queue_item_for_paste(item: &ClipboardItem, trim_newline: bool) -> ClipboardItem {
    let mut out = item.clone();
    if trim_newline && !out.is_image() && !out.is_file() {
        out.content = clean_queue_item_text(&out.content, true);
    }
    out
}

/// Releases any physically held Alt/Shift/Ctrl/Win modifiers cleanly before synthetic Ctrl+V.
/// Uses the standard Win32 Ctrl menu-mask around Alt keyup and 0xE8 mask around Win keyup
/// so Windows never activates the target's menu bar or Start Menu, and apps like WPS Writer
/// never receive a stray `Ctrl+Shift+V` (Format Painter) when pasting via global `Ctrl+Shift+V`!
fn release_held_modifiers_for_paste() {
    unsafe {
        let alt_l = (GetAsyncKeyState(VK_LMENU.0 as i32) as u16 & 0x8000) != 0;
        let alt_r = (GetAsyncKeyState(VK_RMENU.0 as i32) as u16 & 0x8000) != 0;
        let shift_l = (GetAsyncKeyState(VK_LSHIFT.0 as i32) as u16 & 0x8000) != 0;
        let shift_r = (GetAsyncKeyState(VK_RSHIFT.0 as i32) as u16 & 0x8000) != 0;
        let shift_any = shift_l || shift_r || (GetAsyncKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
        let ctrl_l = (GetAsyncKeyState(VK_LCONTROL.0 as i32) as u16 & 0x8000) != 0;
        let ctrl_r = (GetAsyncKeyState(VK_RCONTROL.0 as i32) as u16 & 0x8000) != 0;
        let win_l = (GetAsyncKeyState(VK_LWIN.0 as i32) as u16 & 0x8000) != 0;
        let win_r = (GetAsyncKeyState(VK_RWIN.0 as i32) as u16 & 0x8000) != 0;

        let mut inputs: Vec<INPUT> = Vec::with_capacity(14);
        let push_key = |vec: &mut Vec<INPUT>, vk: VIRTUAL_KEY, up: bool, ext: bool| {
            let mut flags = if up {
                KEYEVENTF_KEYUP
            } else {
                Default::default()
            };
            if ext {
                flags |= KEYEVENTF_EXTENDEDKEY;
            }
            vec.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: vk,
                        wScan: vk_scan_code(vk),
                        dwFlags: flags,
                        ..Default::default()
                    },
                },
            });
        };

        if win_l || win_r {
            let vk_mask = VIRTUAL_KEY(0xE8);
            push_key(&mut inputs, vk_mask, false, false);
            push_key(&mut inputs, vk_mask, true, false);
            if win_l {
                push_key(&mut inputs, VK_LWIN, true, true);
            }
            if win_r {
                push_key(&mut inputs, VK_RWIN, true, true);
            }
        }
        let mut synthetic_ctrl_down = false;
        if alt_l || alt_r {
            if !ctrl_l && !ctrl_r {
                push_key(&mut inputs, VK_CONTROL, false, false);
                synthetic_ctrl_down = true;
            }
            if alt_l {
                push_key(&mut inputs, VK_LMENU, true, false);
            }
            if alt_r {
                push_key(&mut inputs, VK_RMENU, true, true);
            }
            if synthetic_ctrl_down {
                push_key(&mut inputs, VK_CONTROL, true, false);
            }
        }
        if shift_any {
            if shift_l {
                push_key(&mut inputs, VK_LSHIFT, true, false);
            }
            if shift_r {
                // VK_RSHIFT (scan 0x36) is NOT an extended key in Win32 SendInput!
                push_key(&mut inputs, VK_RSHIFT, true, false);
            }
            if !shift_l && !shift_r {
                push_key(&mut inputs, VK_SHIFT, true, false);
            }
        }
        if ctrl_l {
            push_key(&mut inputs, VK_LCONTROL, true, false);
        }
        if ctrl_r {
            push_key(&mut inputs, VK_RCONTROL, true, true);
        }
        if !inputs.is_empty() {
            SendInput(&inputs, size_of::<INPUT>() as i32);
        }
    }
}

/// Waits briefly (up to ~140ms) for Shift/Alt/Win/V trigger keys to be released by the user's fingers,
/// then synthesizes clean keyups for any still-held modifiers + short settle so target apps (e.g. WPS)
/// receive a pure, uncontaminated `Ctrl+V`.
fn wait_and_release_modifiers_for_paste() {
    let primary_btn_vk = unsafe {
        if GetSystemMetrics(SM_SWAPBUTTON) != 0 {
            VK_RBUTTON.0 as i32
        } else {
            VK_LBUTTON.0 as i32
        }
    };
    for _ in 0..14 {
        let busy = unsafe {
            let cl = (GetAsyncKeyState(VK_LCONTROL.0 as i32) as u16 & 0x8000) != 0;
            let cr = (GetAsyncKeyState(VK_RCONTROL.0 as i32) as u16 & 0x8000) != 0;
            let s = (GetAsyncKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
            let al = (GetAsyncKeyState(VK_LMENU.0 as i32) as u16 & 0x8000) != 0;
            let ar = (GetAsyncKeyState(VK_RMENU.0 as i32) as u16 & 0x8000) != 0;
            let wl = (GetAsyncKeyState(VK_LWIN.0 as i32) as u16 & 0x8000) != 0;
            let wr = (GetAsyncKeyState(VK_RWIN.0 as i32) as u16 & 0x8000) != 0;
            let v = (GetAsyncKeyState(VK_V.0 as i32) as u16 & 0x8000) != 0;
            let ret = (GetAsyncKeyState(VK_RETURN.0 as i32) as u16 & 0x8000) != 0;
            let pbtn = (GetAsyncKeyState(primary_btn_vk) as u16 & 0x8000) != 0;
            cl || cr || s || al || ar || wl || wr || v || ret || pbtn
        };
        if !busy {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    release_held_modifiers_for_paste();
    std::thread::sleep(Duration::from_millis(15));
}

/// Checks whether the current live foreground window belongs to the same external process as
/// `expected_raw_hwnd`, waiting briefly (up to ~60ms) if CopyBox itself is still relinquishing focus.
fn verify_foreground_matches_target_for_backspace(expected_raw_hwnd: isize) -> bool {
    if expected_raw_hwnd == 0 {
        return true;
    }
    let expected = HWND(expected_raw_hwnd as *mut _);
    let mut expected_pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(expected, Some(&mut expected_pid));
    }
    if expected_pid == 0 {
        return true;
    }
    let self_pid = unsafe { GetCurrentProcessId() };
    for attempt in 0..6 {
        let fg = unsafe { GetForegroundWindow() };
        let mut fg_pid = 0u32;
        if !fg.0.is_null() {
            unsafe {
                GetWindowThreadProcessId(fg, Some(&mut fg_pid));
            }
        }
        if fg == expected || (fg_pid != 0 && fg_pid == expected_pid) {
            return true;
        }
        if fg_pid != 0 && fg_pid != self_pid {
            // Foreground switched to a DIFFERENT external application — abort Backspace!
            return false;
        }
        if attempt < 5 {
            std::thread::sleep(Duration::from_millis(12));
        }
    }
    false
}

/// Focuses the exact input control under the current mouse cursor (via foreground activation + left-click)
/// and sends a clean `Ctrl+V` paste. Enables Alt+Drag Drop-Paste into apps whose `onDrop` swallows text
/// (e.g. Antigravity / VS Code webview chats, Windows Terminal, CMD, PowerShell, games).
pub fn drop_paste_at_cursor(target_hwnd: HWND, settings: &AppSettings) {
    drop_paste_at_cursor_with_followup(target_hwnd, settings, None);
}

/// Same as `drop_paste_at_cursor`, optionally performing a second paste with `followup_text`
/// ~180ms later (Scheme B sequential file + path output).
pub fn drop_paste_at_cursor_with_followup(
    target_hwnd: HWND,
    settings: &AppSettings,
    followup_text: Option<String>,
) {
    drop_paste_at_cursor_with_followup_guarded(target_hwnd, settings, followup_text, None);
}

/// Same as `drop_paste_at_cursor_with_followup`, suppressing CopyBox self-capture via `guard`
/// before writing the optional Scheme-B follow-up path text to the system clipboard.
pub fn drop_paste_at_cursor_with_followup_guarded(
    target_hwnd: HWND,
    settings: &AppSettings,
    followup_text: Option<String>,
    guard: Option<Arc<ClipboardGuard>>,
) {
    let already_fg = unsafe { !target_hwnd.0.is_null() && GetForegroundWindow() == target_hwnd };
    let target_raw = target_hwnd.0 as isize;
    let settings_clone = settings.clone();
    std::thread::spawn(move || {
        let _serial = lock_paste_serial();
        std::thread::sleep(Duration::from_millis(18));
        release_held_modifiers_for_paste();
        let target = HWND(target_raw as *mut _);
        if !target.0.is_null() {
            unsafe {
                if !IsWindow(target).as_bool() {
                    return;
                }
                if GetForegroundWindow() != target {
                    let _ = SetForegroundWindow(target);
                }
            }
        }
        std::thread::sleep(Duration::from_millis(if already_fg { 22 } else { 48 }));
        unsafe {
            let clicks = [
                INPUT {
                    r#type: INPUT_MOUSE,
                    Anonymous: INPUT_0 {
                        mi: MOUSEINPUT {
                            dwFlags: MOUSEEVENTF_LEFTDOWN,
                            ..Default::default()
                        },
                    },
                },
                INPUT {
                    r#type: INPUT_MOUSE,
                    Anonymous: INPUT_0 {
                        mi: MOUSEINPUT {
                            dwFlags: MOUSEEVENTF_LEFTUP,
                            ..Default::default()
                        },
                    },
                },
            ];
            SendInput(&clicks, size_of::<INPUT>() as i32);
        }
        std::thread::sleep(Duration::from_millis(48));
        release_held_modifiers_for_paste();
        play_paste_cue(&settings_clone);
        simulate_ctrl_v();
        if let Some(txt) = followup_text {
            std::thread::sleep(Duration::from_millis(180));
            if let Some(ref g) = guard {
                g.suppress_internal(1200);
            }
            if set_clipboard_text(&txt) {
                std::thread::sleep(Duration::from_millis(25));
                simulate_ctrl_v();
            }
        }
    });
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FilePastePlan {
    Unavailable,
    TextOnly(String),
    FilesOnly(Vec<String>),
    DualFormat { files: Vec<String>, text: String },
    Sequential { files: Vec<String>, text: String },
}

pub fn plan_file_paste_steps(
    files: &[String],
    valid_files: &[String],
    file_mode: FileOutputMode,
    plain_text_only: bool,
) -> FilePastePlan {
    if files.is_empty() {
        return FilePastePlan::Unavailable;
    }
    let joined_paths = files.join("\r\n");
    let effective_mode = if plain_text_only {
        FileOutputMode::Path
    } else {
        file_mode
    };
    match effective_mode {
        FileOutputMode::Path => FilePastePlan::TextOnly(joined_paths),
        FileOutputMode::File => {
            if valid_files.is_empty() {
                FilePastePlan::Unavailable
            } else {
                FilePastePlan::FilesOnly(valid_files.to_vec())
            }
        }
        FileOutputMode::Both => {
            if valid_files.is_empty() {
                FilePastePlan::TextOnly(joined_paths)
            } else {
                FilePastePlan::DualFormat {
                    files: valid_files.to_vec(),
                    text: joined_paths,
                }
            }
        }
        FileOutputMode::Sequential => {
            if valid_files.is_empty() {
                FilePastePlan::TextOnly(joined_paths)
            } else {
                FilePastePlan::Sequential {
                    files: valid_files.to_vec(),
                    text: joined_paths,
                }
            }
        }
    }
}

fn extract_item_files_and_valid(item: &ClipboardItem) -> (Vec<String>, Vec<String>) {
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
    (files, valid)
}

pub fn copy_item_to_clipboard(
    item: &ClipboardItem,
    settings: &AppSettings,
    guard: &ClipboardGuard,
    input_values: Option<&HashMap<String, String>>,
    plain_text_only: bool,
) -> bool {
    copy_item_to_clipboard_with_mode(
        item,
        settings,
        guard,
        input_values,
        plain_text_only,
        settings.effective_default_file_output_mode(),
    )
}

pub fn copy_item_to_clipboard_with_mode(
    item: &ClipboardItem,
    settings: &AppSettings,
    guard: &ClipboardGuard,
    input_values: Option<&HashMap<String, String>>,
    plain_text_only: bool,
    file_mode: FileOutputMode,
) -> bool {
    guard.suppress_internal(1200);
    if item.is_image() {
        let p = Path::new(&item.full_image_path);
        if let Some((w, h)) = set_clipboard_image_file(p) {
            guard.notify_internal_image(w, h, 2500);
            return true;
        }
        return false;
    }
    if item.is_file() {
        let (files, valid) = extract_item_files_and_valid(item);
        return match plan_file_paste_steps(&files, &valid, file_mode, plain_text_only) {
            FilePastePlan::Unavailable => false,
            FilePastePlan::TextOnly(joined) => set_clipboard_text(&joined),
            FilePastePlan::FilesOnly(v) => set_clipboard_file_drop(&v),
            // Copy-only (no simulated Ctrl+V): both Both and Sequential place dual-format on clipboard
            FilePastePlan::DualFormat { files, text }
            | FilePastePlan::Sequential { files, text } => {
                set_clipboard_file_drop_and_text(&files, &text)
            }
        };
    }

    let prior = if contains_macro(&item.content) {
        get_clipboard_text()
    } else {
        None
    };
    let mut final_text = expand_macros(
        &item.content,
        prior.as_deref(),
        input_values,
        &settings.language,
    );
    if plain_text_only {
        final_text = normalize_plain_text(&final_text);
    }
    set_clipboard_text(&final_text)
}

pub fn copy_item_to_clipboard_with_mode_and_rich(
    item: &ClipboardItem,
    settings: &AppSettings,
    guard: &ClipboardGuard,
    input_values: Option<&HashMap<String, String>>,
    plain_text_only: bool,
    file_mode: FileOutputMode,
    rich_formats: Option<&[RichFormatPayload]>,
) -> bool {
    if !plain_text_only
        && !item.is_image()
        && !item.is_file()
        && !contains_macro(&item.content)
    {
        if let Some(rf) = rich_formats.filter(|s| !s.is_empty()) {
            guard.suppress_internal(1600);
            return set_clipboard_text_with_rich_formats(&item.content, rf);
        }
    }
    copy_item_to_clipboard_with_mode(
        item,
        settings,
        guard,
        input_values,
        plain_text_only,
        file_mode,
    )
}

pub fn paste_item_to_target(
    item: &ClipboardItem,
    target_hwnd: HWND,
    settings: &AppSettings,
    guard: &ClipboardGuard,
    input_values: Option<&HashMap<String, String>>,
    plain_text_only: bool,
    on_hide: impl FnOnce(),
) -> bool {
    paste_item_to_target_with_mode(
        item,
        target_hwnd,
        settings,
        guard,
        input_values,
        plain_text_only,
        settings.effective_default_file_output_mode(),
        on_hide,
    )
}

pub fn paste_item_to_target_with_mode(
    item: &ClipboardItem,
    target_hwnd: HWND,
    settings: &AppSettings,
    guard: &ClipboardGuard,
    input_values: Option<&HashMap<String, String>>,
    plain_text_only: bool,
    file_mode: FileOutputMode,
    on_hide: impl FnOnce(),
) -> bool {
    paste_item_to_target_with_mode_ex(
        item,
        target_hwnd,
        settings,
        guard,
        input_values,
        plain_text_only,
        file_mode,
        0,
        on_hide,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn paste_item_to_target_with_mode_ex(
    item: &ClipboardItem,
    target_hwnd: HWND,
    settings: &AppSettings,
    guard: &ClipboardGuard,
    input_values: Option<&HashMap<String, String>>,
    plain_text_only: bool,
    file_mode: FileOutputMode,
    leading_backspaces: usize,
    on_hide: impl FnOnce(),
) -> bool {
    paste_item_to_target_with_mode_and_rich_ex(
        item,
        target_hwnd,
        settings,
        guard,
        input_values,
        plain_text_only,
        file_mode,
        None,
        leading_backspaces,
        on_hide,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn paste_item_to_target_with_mode_and_rich_ex(
    item: &ClipboardItem,
    target_hwnd: HWND,
    settings: &AppSettings,
    guard: &ClipboardGuard,
    input_values: Option<&HashMap<String, String>>,
    plain_text_only: bool,
    file_mode: FileOutputMode,
    rich_formats: Option<&[RichFormatPayload]>,
    leading_backspaces: usize,
    on_hide: impl FnOnce(),
) -> bool {
    let mut sequential_followup: Option<String> = None;
    let mut cursor_back_steps = 0usize;
    let prepared = if item.is_file() {
        let (files, valid) = extract_item_files_and_valid(item);
        match plan_file_paste_steps(&files, &valid, file_mode, plain_text_only) {
            FilePastePlan::Sequential { files, text } => {
                // Suppress self-capture across both Paste #1 (CF_HDROP) and Paste #2 (CF_UNICODETEXT)
                guard.suppress_internal(2400);
                if set_clipboard_file_drop(&files) {
                    sequential_followup = Some(text);
                    true
                } else {
                    false
                }
            }
            _ => copy_item_to_clipboard_with_mode(
                item,
                settings,
                guard,
                input_values,
                plain_text_only,
                file_mode,
            ),
        }
    } else if !item.is_image() && contains_macro(&item.content) {
        guard.suppress_internal(1400);
        let prior = get_clipboard_text();
        let exp = expand_macros_with_cursor(
            &item.content,
            prior.as_deref(),
            input_values,
            &settings.language,
        );
        let final_text = if plain_text_only {
            if let Some(pos) = exp.cursor_byte_pos {
                // Recompute exact post-normalization tail length so Shift+Enter plain-text paste
                // never overshoots `{{cursor}}` after trimming trailing spaces or collapsing blank lines!
                let norm_before = normalize_plain_text(&exp.text[..pos]);
                let norm_full = normalize_plain_text(&exp.text);
                let tail = if norm_full.starts_with(&norm_before) {
                    &norm_full[norm_before.len()..]
                } else {
                    ""
                };
                cursor_back_steps = copybox_core::macros::count_cursor_steps(tail);
                norm_full
            } else {
                cursor_back_steps = 0;
                normalize_plain_text(&exp.text)
            }
        } else {
            cursor_back_steps = exp.cursor_back_steps;
            exp.text
        };
        set_clipboard_text(&final_text)
    } else {
        copy_item_to_clipboard_with_mode_and_rich(
            item,
            settings,
            guard,
            input_values,
            plain_text_only,
            file_mode,
            rich_formats,
        )
    };
    if !prepared {
        return false;
    }

    let was_self_fg = is_current_process_foreground();
    on_hide();

    let already_fg = ensure_external_foreground_for_paste_ex(target_hwnd, was_self_fg);

    let delay_ms = if already_fg { 20 } else { 60 };
    let settings_clone = settings.clone();
    let suppressor = guard.suppressor();
    let target_raw = target_hwnd.0 as isize;
    std::thread::spawn(move || {
        let _serial = lock_paste_serial();
        std::thread::sleep(Duration::from_millis(delay_ms));
        wait_and_release_modifiers_for_paste();
        if leading_backspaces > 0 && verify_foreground_matches_target_for_backspace(target_raw) {
            simulate_key_taps_fast(VK_BACK, leading_backspaces, false);
            std::thread::sleep(Duration::from_millis(24));
        }
        play_paste_cue(&settings_clone);
        simulate_ctrl_v();
        if cursor_back_steps > 0 {
            std::thread::sleep(Duration::from_millis(60));
            simulate_key_taps_fast(VK_LEFT, cursor_back_steps, true);
        }
        if let Some(txt) = sequential_followup {
            // Let target app (WeChat / Word / QQ / Explorer) consume CF_HDROP cleanly, then paste path text
            std::thread::sleep(Duration::from_millis(180));
            suppressor.suppress_internal(1200);
            if set_clipboard_text(&txt) {
                std::thread::sleep(Duration::from_millis(25));
                simulate_ctrl_v();
            }
        }
    });
    true
}

/// Strips all rich formatting (HTML/RTF) from `raw_text`, writes pure `CF_UNICODETEXT` to the
/// Windows clipboard, cleanly releases any held hotkey modifiers (such as `Ctrl+Shift+V`),
/// and pastes plain text directly into `target_hwnd`.
pub fn paste_plain_text_direct_to_target(
    raw_text: &str,
    target_hwnd: HWND,
    settings: &AppSettings,
    guard: &ClipboardGuard,
) -> bool {
    paste_plain_text_direct_to_target_ex(
        raw_text,
        target_hwnd,
        is_current_process_foreground(),
        settings,
        guard,
    )
}

/// Same as `paste_plain_text_direct_to_target`, accepting `was_self_fg` sampled BEFORE hiding
/// CopyBox so foreground restoration never mis-routes when OS focus shifted on hide.
pub fn paste_plain_text_direct_to_target_ex(
    raw_text: &str,
    target_hwnd: HWND,
    was_self_fg: bool,
    settings: &AppSettings,
    guard: &ClipboardGuard,
) -> bool {
    let plain = normalize_plain_text(raw_text);
    if plain.is_empty() {
        return false;
    }
    guard.suppress_internal(1200);
    if !set_clipboard_text(&plain) {
        return false;
    }

    let already_fg = ensure_external_foreground_for_paste_ex(target_hwnd, was_self_fg);
    let delay_ms = if already_fg { 20 } else { 60 };
    let settings_clone = settings.clone();
    std::thread::spawn(move || {
        let _serial = lock_paste_serial();
        std::thread::sleep(Duration::from_millis(delay_ms));
        wait_and_release_modifiers_for_paste();
        play_paste_cue(&settings_clone);
        simulate_ctrl_v();
    });
    true
}

/// If every selected item represents files or local image files, returns the combined
/// deduplicated list of file paths (preserving selection order) for multi-file `CF_HDROP`.
pub fn collect_multi_file_paths(items: &[ClipboardItem]) -> Option<Vec<String>> {
    if items.is_empty() {
        return None;
    }
    let mut paths: Vec<String> = Vec::new();
    for item in items {
        if item.is_file() {
            let mut found_any = false;
            for line in item.content.lines().map(str::trim).filter(|s| !s.is_empty()) {
                found_any = true;
                if !paths.iter().any(|p| p.eq_ignore_ascii_case(line)) {
                    paths.push(line.to_string());
                }
            }
            if !found_any {
                return None;
            }
        } else if item.is_image() {
            let p = item.full_image_path.trim();
            if p.is_empty() || !Path::new(p).exists() {
                return None;
            }
            if !paths.iter().any(|existing| existing.eq_ignore_ascii_case(p)) {
                paths.push(p.to_string());
            }
        } else {
            return None;
        }
    }
    if paths.is_empty() {
        None
    } else {
        Some(paths)
    }
}

/// Joins multiple clipboard items into a single merged text string using `settings.multi_copy_separator`.
pub fn merge_items_text(items: &[ClipboardItem], settings: &AppSettings) -> String {
    let sep = if settings.multi_copy_separator.is_empty() {
        "\n"
    } else {
        settings.multi_copy_separator.as_str()
    };
    let mut parts: Vec<String> = Vec::with_capacity(items.len());
    for item in items {
        if item.is_image() {
            if !item.ocr_text.trim().is_empty() {
                parts.push(item.ocr_text.trim().to_string());
            } else if !item.full_image_path.trim().is_empty() {
                parts.push(item.full_image_path.trim().to_string());
            } else if !item.content.trim().is_empty() {
                parts.push(item.content.trim().to_string());
            }
        } else if item.is_file() {
            parts.push(item.content.trim().to_string());
        } else {
            let expanded = expand_macros(&item.content, None, None, &settings.language);
            parts.push(clean_queue_item_text(
                &expanded,
                settings.queue_trim_trailing_newline,
            ));
        }
    }
    parts.join(sep)
}

/// Copies multiple selected/collected items to the Windows clipboard.
/// Returns `(ok, as_files)` where `as_files == true` when written as multi-file `CF_HDROP`.
pub fn copy_multiple_items_to_clipboard(
    items: &[ClipboardItem],
    settings: &AppSettings,
    guard: &ClipboardGuard,
) -> (bool, bool) {
    copy_multiple_items_to_clipboard_with_mode(
        items,
        settings,
        guard,
        settings.effective_default_file_output_mode(),
    )
}

pub fn copy_multiple_items_to_clipboard_with_mode(
    items: &[ClipboardItem],
    settings: &AppSettings,
    guard: &ClipboardGuard,
    file_mode: FileOutputMode,
) -> (bool, bool) {
    if items.is_empty() {
        return (false, false);
    }
    if items.len() == 1 {
        let ok = copy_item_to_clipboard_with_mode(&items[0], settings, guard, None, false, file_mode);
        return (ok, items[0].is_file() && file_mode != FileOutputMode::Path);
    }
    guard.suppress_internal(1200);
    if let Some(paths) = collect_multi_file_paths(items) {
        let valid: Vec<String> = paths
            .iter()
            .filter(|p| p.starts_with(r"\\") || Path::new(p).exists())
            .cloned()
            .collect();
        return match plan_file_paste_steps(&paths, &valid, file_mode, false) {
            FilePastePlan::Unavailable => (false, false),
            FilePastePlan::TextOnly(joined) => (set_clipboard_text(&joined), false),
            FilePastePlan::FilesOnly(v) => (set_clipboard_file_drop(&v), true),
            FilePastePlan::DualFormat { files, text }
            | FilePastePlan::Sequential { files, text } => {
                (set_clipboard_file_drop_and_text(&files, &text), true)
            }
        };
    }
    let merged = merge_items_text(items, settings);
    let ok = set_clipboard_text(&merged);
    (ok, false)
}

/// Merges and copies multiple items, hides CopyBox, restores foreground window, and sends `Ctrl+V`.
pub fn paste_multiple_items_to_target(
    items: &[ClipboardItem],
    target_hwnd: HWND,
    settings: &AppSettings,
    guard: &ClipboardGuard,
    on_hide: impl FnOnce(),
) -> (bool, bool) {
    paste_multiple_items_to_target_with_mode(
        items,
        target_hwnd,
        settings,
        guard,
        settings.effective_default_file_output_mode(),
        on_hide,
    )
}

pub fn paste_multiple_items_to_target_with_mode(
    items: &[ClipboardItem],
    target_hwnd: HWND,
    settings: &AppSettings,
    guard: &ClipboardGuard,
    file_mode: FileOutputMode,
    on_hide: impl FnOnce(),
) -> (bool, bool) {
    let mut sequential_followup: Option<String> = None;
    let (ok, as_files) = if file_mode == FileOutputMode::Sequential {
        if let Some(paths) = collect_multi_file_paths(items) {
            let valid: Vec<String> = paths
                .iter()
                .filter(|p| p.starts_with(r"\\") || Path::new(p).exists())
                .cloned()
                .collect();
            match plan_file_paste_steps(&paths, &valid, FileOutputMode::Sequential, false) {
                FilePastePlan::Sequential { files, text } => {
                    guard.suppress_internal(2400);
                    if set_clipboard_file_drop(&files) {
                        sequential_followup = Some(text);
                        (true, true)
                    } else {
                        (false, true)
                    }
                }
                _ => copy_multiple_items_to_clipboard_with_mode(items, settings, guard, file_mode),
            }
        } else {
            copy_multiple_items_to_clipboard_with_mode(items, settings, guard, file_mode)
        }
    } else {
        copy_multiple_items_to_clipboard_with_mode(items, settings, guard, file_mode)
    };
    if !ok {
        return (false, as_files);
    }
    let was_self_fg = is_current_process_foreground();
    on_hide();
    let already_fg = ensure_external_foreground_for_paste_ex(target_hwnd, was_self_fg);
    let delay_ms = if already_fg { 20 } else { 60 };
    let settings_clone = settings.clone();
    let suppressor = guard.suppressor();
    std::thread::spawn(move || {
        let _serial = lock_paste_serial();
        std::thread::sleep(Duration::from_millis(delay_ms));
        wait_and_release_modifiers_for_paste();
        play_paste_cue(&settings_clone);
        simulate_ctrl_v();
        if let Some(txt) = sequential_followup {
            std::thread::sleep(Duration::from_millis(180));
            suppressor.suppress_internal(1200);
            if set_clipboard_text(&txt) {
                std::thread::sleep(Duration::from_millis(25));
                simulate_ctrl_v();
            }
        }
    });
    (true, as_files)
}

/// Sequentially auto-fills every item in `items` into the active external application (e.g. Excel
/// cells or multi-field web forms), tapping `Tab` or `Enter` between consecutive items.
/// - Honors configurable pace (`Fast` 80ms / `Balanced` 180ms / `Compat` 350ms, +140ms for images/files)
/// - Pressing `Esc` OR switching away from the target application safely aborts and hands back all
///   remaining un-pasted items so nothing is ever lost or pasted into the wrong window!
pub fn paste_queue_all_sequentially(
    items: Vec<ClipboardItem>,
    target_hwnd: HWND,
    settings: &AppSettings,
    guard: Arc<ClipboardGuard>,
    separator: QueueBatchSeparator,
    on_hide: impl FnOnce(),
    on_done: impl FnOnce(usize, BatchAbortReason, Vec<ClipboardItem>) + Send + 'static,
) -> bool {
    if items.is_empty() {
        return false;
    }
    if BATCH_PASTE_ACTIVE
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return false;
    }
    // Sample self-foreground BEFORE hiding so focus recovery targets `target_hwnd` accurately
    let was_self_fg = is_current_process_foreground();
    on_hide();
    let already_fg = ensure_external_foreground_for_paste_ex(target_hwnd, was_self_fg);
    let initial_delay_ms = if already_fg { 25 } else { 70 };
    let target_raw = target_hwnd.0 as isize;
    let target_expected_pid = if !target_hwnd.0.is_null() && unsafe { IsWindow(target_hwnd).as_bool() } {
        let mut p = 0u32;
        unsafe {
            GetWindowThreadProcessId(target_hwnd, Some(&mut p));
        }
        p
    } else {
        0
    };
    let settings_clone = settings.clone();
    std::thread::spawn(move || {
        let _active_guard = BatchActiveGuard;
        let _serial = lock_paste_serial();
        std::thread::sleep(Duration::from_millis(initial_delay_ms));
        wait_and_release_modifiers_for_paste();

        let self_pid = unsafe { GetCurrentProcessId() };
        let mut initial_pid = current_foreground_pid();
        let target = HWND(target_raw as *mut _);
        let pid_mismatch = target_expected_pid != 0 && initial_pid != target_expected_pid;
        if (initial_pid == 0 || initial_pid == self_pid || pid_mismatch)
            && !target.0.is_null()
            && unsafe { IsWindow(target).as_bool() }
        {
            let _ = ensure_external_foreground_for_paste_ex(target, true);
            std::thread::sleep(Duration::from_millis(45));
            initial_pid = current_foreground_pid();
        }
        if initial_pid == 0
            || initial_pid == self_pid
            || (target_expected_pid != 0 && initial_pid != target_expected_pid)
        {
            on_done(0, BatchAbortReason::FocusChanged, items);
            return;
        }

        let sleep_with_abort = |total_ms: u64, expected_pid: u32| -> BatchAbortReason {
            let mut left = total_ms;
            while left > 0 {
                let slice = left.min(25);
                std::thread::sleep(Duration::from_millis(slice));
                left -= slice;
                let esc = unsafe { (GetAsyncKeyState(VK_ESCAPE.0 as i32) as u16 & 0x8000) != 0 };
                if esc {
                    return BatchAbortReason::EscPressed;
                }
                if !is_batch_target_still_foreground(expected_pid, current_foreground_pid()) {
                    return BatchAbortReason::FocusChanged;
                }
            }
            BatchAbortReason::None
        };

        let total = items.len();
        let file_mode = settings_clone.effective_default_file_output_mode();
        let trim_nl = settings_clone.queue_trim_trailing_newline;
        let plain_only = settings_clone.queue_plain_text_only;
        let step_ms = settings_clone.queue_batch_step_delay_ms();
        let after_sep_ms = (step_ms / 2).clamp(45, 160);
        let mut pasted = 0usize;
        let mut abort_reason = BatchAbortReason::None;
        let mut remaining: Vec<ClipboardItem> = Vec::new();
        let mut iter = items.into_iter().enumerate();

        while let Some((idx, raw_item)) = iter.next() {
            let esc = unsafe { (GetAsyncKeyState(VK_ESCAPE.0 as i32) as u16 & 0x8000) != 0 };
            if esc {
                abort_reason = BatchAbortReason::EscPressed;
                remaining.push(raw_item);
                remaining.extend(iter.map(|(_, it)| it));
                break;
            }
            if !is_batch_target_still_foreground(initial_pid, current_foreground_pid()) {
                abort_reason = BatchAbortReason::FocusChanged;
                remaining.push(raw_item);
                remaining.extend(iter.map(|(_, it)| it));
                break;
            }

            let is_heavy = raw_item.is_image() || raw_item.is_file();
            let item = prepare_queue_item_for_paste(&raw_item, trim_nl);
            let ok = copy_item_to_clipboard_with_mode(
                &item,
                &settings_clone,
                &guard,
                None,
                plain_only,
                file_mode,
            );
            if ok {
                std::thread::sleep(Duration::from_millis(28));
                if !is_batch_target_still_foreground(initial_pid, current_foreground_pid()) {
                    abort_reason = BatchAbortReason::FocusChanged;
                    remaining.push(raw_item);
                    remaining.extend(iter.map(|(_, it)| it));
                    break;
                }
                simulate_ctrl_v();
                pasted += 1;
                if idx + 1 < total {
                    let wait_ms = if is_heavy { step_ms + 140 } else { step_ms };
                    let mid_abort = sleep_with_abort(wait_ms, initial_pid);
                    if mid_abort != BatchAbortReason::None {
                        abort_reason = mid_abort;
                        remaining.extend(iter.map(|(_, it)| it));
                        break;
                    }
                    simulate_key_tap(separator.vk());
                    let sep_abort = sleep_with_abort(after_sep_ms, initial_pid);
                    if sep_abort != BatchAbortReason::None {
                        abort_reason = sep_abort;
                        remaining.extend(iter.map(|(_, it)| it));
                        break;
                    }
                }
            } else {
                // Preserve items whose clipboard write transiently failed so they aren't silently lost.
                remaining.push(raw_item);
            }
        }
        if pasted > 0 {
            play_paste_cue(&settings_clone);
        }
        on_done(pasted, abort_reason, remaining);
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_item(itype: &str, content: &str) -> ClipboardItem {
        let mut it = ClipboardItem::default();
        it.item_type = itype.to_string();
        it.content = content.to_string();
        it
    }

    #[test]
    fn merge_items_text_respects_order_and_separator() {
        let mut s = AppSettings::default();
        let items = vec![
            mk_item("Text", "Alpha"),
            mk_item("Text", "Beta"),
            mk_item("Code", "Gamma"),
        ];
        s.multi_copy_separator = "\n".to_string();
        assert_eq!(merge_items_text(&items, &s), "Alpha\nBeta\nGamma");

        s.multi_copy_separator = " ".to_string();
        assert_eq!(merge_items_text(&items, &s), "Alpha Beta Gamma");

        s.multi_copy_separator = ", ".to_string();
        assert_eq!(merge_items_text(&items, &s), "Alpha, Beta, Gamma");

        // Tab separator + Excel single-line cell trailing newline cleanup
        s.multi_copy_separator = "\t".to_string();
        s.queue_trim_trailing_newline = true;
        let excel_cells = vec![
            mk_item("Text", "张三\r\n"),
            mk_item("Text", "上海分公司\r\n"),
            mk_item("Text", "line1\r\nline2"),
        ];
        assert_eq!(
            merge_items_text(&excel_cells, &s),
            "张三\t上海分公司\tline1\r\nline2"
        );

        let cleaned = prepare_queue_item_for_paste(&excel_cells[0], true);
        assert_eq!(cleaned.content, "张三");
        let kept_multi = prepare_queue_item_for_paste(&excel_cells[2], true);
        assert_eq!(kept_multi.content, "line1\r\nline2");
    }

    #[test]
    fn collect_multi_file_paths_merges_and_dedups_files_only() {
        let f1 = mk_item("File", "C:\\a\\one.txt\r\nC:\\a\\two.txt");
        let f2 = mk_item("File", "C:\\b\\three.png\r\nc:\\a\\TWO.txt");
        let merged = collect_multi_file_paths(&[f1.clone(), f2]).unwrap();
        assert_eq!(
            merged,
            vec!["C:\\a\\one.txt", "C:\\a\\two.txt", "C:\\b\\three.png"]
        );

        let mixed = vec![f1, mk_item("Text", "plain text")];
        assert!(collect_multi_file_paths(&mixed).is_none());
    }

    #[test]
    fn plan_file_paste_steps_covers_all_four_modes_and_fallbacks() {
        let files = vec![
            r"D:\docs\report.pdf".to_string(),
            r"D:\docs\notes.md".to_string(),
        ];
        let valid = files.clone();
        let joined = files.join("\r\n");

        assert_eq!(
            plan_file_paste_steps(&files, &valid, FileOutputMode::File, false),
            FilePastePlan::FilesOnly(valid.clone())
        );
        assert_eq!(
            plan_file_paste_steps(&files, &valid, FileOutputMode::Path, false),
            FilePastePlan::TextOnly(joined.clone())
        );
        assert_eq!(
            plan_file_paste_steps(&files, &valid, FileOutputMode::Both, false),
            FilePastePlan::DualFormat {
                files: valid.clone(),
                text: joined.clone(),
            }
        );
        assert_eq!(
            plan_file_paste_steps(&files, &valid, FileOutputMode::Sequential, false),
            FilePastePlan::Sequential {
                files: valid.clone(),
                text: joined.clone(),
            }
        );
        // Shift+Enter plain_text_only ALWAYS overrides Sequential/Both/File to pure Path text
        assert_eq!(
            plan_file_paste_steps(&files, &valid, FileOutputMode::Sequential, true),
            FilePastePlan::TextOnly(joined.clone())
        );
        // Vanished local files: File -> Unavailable, Both/Sequential -> graceful TextOnly fallback
        assert_eq!(
            plan_file_paste_steps(&files, &[], FileOutputMode::File, false),
            FilePastePlan::Unavailable
        );
        assert_eq!(
            plan_file_paste_steps(&files, &[], FileOutputMode::Sequential, false),
            FilePastePlan::TextOnly(joined)
        );
    }

    #[test]
    fn paste_foreground_guard_never_steals_from_active_external_popup() {
        let my_pid = 4200;
        let excel_pid = 9900;
        // External app (e.g. Excel + owned Net UI Tool Window AutoFilter popup) is ALREADY foreground:
        // NEVER call SetForegroundWindow(XLMAIN), which would dismiss the filter dropdown!
        assert!(!should_call_set_foreground_for_paste(excel_pid, my_pid, true));
        assert!(!should_call_set_foreground_for_paste(excel_pid, my_pid, false));
        // CopyBox itself holds foreground focus (e.g. user searched in Search bar) -> MUST restore target!
        assert!(should_call_set_foreground_for_paste(my_pid, my_pid, true));
        assert!(!should_call_set_foreground_for_paste(my_pid, my_pid, false));
        // No foreground window -> restore target if available
        assert!(should_call_set_foreground_for_paste(0, my_pid, true));

        // Batch foreground guard: stays alive on same PID, immediately aborts on focus switch
        assert!(is_batch_target_still_foreground(excel_pid, excel_pid));
        assert!(!is_batch_target_still_foreground(excel_pid, 7777));
        assert!(is_batch_target_still_foreground(0, 7777));

        assert_eq!(QueueAutoAdvance::from_setting("Tab"), QueueAutoAdvance::Tab);
        assert_eq!(QueueAutoAdvance::from_setting("Enter"), QueueAutoAdvance::Enter);
        assert_eq!(QueueAutoAdvance::from_setting("None"), QueueAutoAdvance::None);
    }

    #[test]
    fn paste_restore_after_hide_distinguishes_noactivate_vs_self_foreground() {
        let my_pid = 4200;
        let exp_pid = 8800;
        let other_pid = 9900;
        let exp_hwnd = 0x1000isize;
        let other_hwnd = 0x2000isize;

        // 1. CopyBox stayed WS_EX_NOACTIVATE (!was_self_fg) while Explorer / Excel owned popup is fg:
        //    NEVER call SetForegroundWindow, and take the crisp 20ms fast path!
        assert_eq!(
            should_restore_foreground_after_hide(false, other_hwnd, exp_pid, my_pid, exp_hwnd),
            (false, true)
        );

        // 2. CopyBox HAD foreground (was_self_fg=true) before on_hide(), and Windows auto-activated
        //    a DIFFERENT Z-order window after SW_HIDE -> MUST call SetForegroundWindow(target) + 60ms!
        assert_eq!(
            should_restore_foreground_after_hide(true, other_hwnd, other_pid, my_pid, exp_hwnd),
            (true, false)
        );

        // 3. CopyBox HAD foreground (was_self_fg=true) before on_hide(), and Windows auto-activated
        //    target Explorer right back -> no redundant SetForegroundWindow, but STILL wait full 60ms
        //    so CabinetWClass finishes WM_ACTIVATE child focus restoration to SearchEditBox!
        assert_eq!(
            should_restore_foreground_after_hide(true, exp_hwnd, exp_pid, my_pid, exp_hwnd),
            (false, false)
        );

        // 4. CopyBox HAD foreground (Centered SW_SHOWMINNOACTIVE left self or null fg) -> MUST restore target + 60ms!
        assert_eq!(
            should_restore_foreground_after_hide(true, 0x3000, my_pid, my_pid, exp_hwnd),
            (true, false)
        );
        assert_eq!(
            should_restore_foreground_after_hide(true, 0, 0, my_pid, exp_hwnd),
            (true, false)
        );
    }
}
