use std::collections::HashMap;
use std::mem::size_of;
use std::path::Path;
use std::time::Duration;

use copybox_core::card_meta::normalize_plain_text;
use copybox_core::macros::{contains_macro, expand_macros};
use copybox_core::models::{AppSettings, ClipboardItem, FileOutputMode};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEINPUT,
    VIRTUAL_KEY, VK_CONTROL, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_RCONTROL, VK_RMENU,
    VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SetForegroundWindow};

use crate::clipboard::{
    get_clipboard_text, set_clipboard_file_drop, set_clipboard_file_drop_and_text,
    set_clipboard_image_file, set_clipboard_text, ClipboardGuard,
};
use crate::sound::play_paste_cue;

pub fn record_foreground_window() -> HWND {
    unsafe { GetForegroundWindow() }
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

pub fn simulate_ctrl_v() {
    let send_one = |vk: VIRTUAL_KEY, up: bool| unsafe {
        let input = [INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    dwFlags: if up {
                        KEYEVENTF_KEYUP
                    } else {
                        Default::default()
                    },
                    ..Default::default()
                },
            },
        }];
        SendInput(&input, size_of::<INPUT>() as i32);
    };
    // Crisp staged keystroke cadence so WPS Office, MS Office, Electron & Win32 apps
    // reliably register Ctrl+V even right after releasing Ctrl+Shift+V or Alt+V!
    send_one(VK_CONTROL, false);
    std::thread::sleep(Duration::from_millis(8));
    send_one(VK_V, false);
    std::thread::sleep(Duration::from_millis(12));
    send_one(VK_V, true);
    std::thread::sleep(Duration::from_millis(8));
    send_one(VK_CONTROL, true);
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
        if alt_l || alt_r {
            if !ctrl_l && !ctrl_r {
                push_key(&mut inputs, VK_CONTROL, false, false);
            }
            if alt_l {
                push_key(&mut inputs, VK_LMENU, true, false);
            }
            if alt_r {
                push_key(&mut inputs, VK_RMENU, true, true);
            }
            push_key(&mut inputs, VK_CONTROL, true, false);
        }
        if shift_any {
            if shift_l {
                push_key(&mut inputs, VK_LSHIFT, true, false);
            }
            if shift_r {
                push_key(&mut inputs, VK_RSHIFT, true, true);
            }
            push_key(&mut inputs, VK_SHIFT, true, false);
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
    for _ in 0..14 {
        let busy = unsafe {
            let s = (GetAsyncKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
            let al = (GetAsyncKeyState(VK_LMENU.0 as i32) as u16 & 0x8000) != 0;
            let ar = (GetAsyncKeyState(VK_RMENU.0 as i32) as u16 & 0x8000) != 0;
            let wl = (GetAsyncKeyState(VK_LWIN.0 as i32) as u16 & 0x8000) != 0;
            let wr = (GetAsyncKeyState(VK_RWIN.0 as i32) as u16 & 0x8000) != 0;
            let v = (GetAsyncKeyState(VK_V.0 as i32) as u16 & 0x8000) != 0;
            s || al || ar || wl || wr || v
        };
        if !busy {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    release_held_modifiers_for_paste();
    std::thread::sleep(Duration::from_millis(15));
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
    let already_fg = unsafe { !target_hwnd.0.is_null() && GetForegroundWindow() == target_hwnd };
    let target_raw = target_hwnd.0 as isize;
    let settings_clone = settings.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(18));
        release_held_modifiers_for_paste();
        let target = HWND(target_raw as *mut _);
        if !target.0.is_null() {
            unsafe {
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
    let mut sequential_followup: Option<String> = None;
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
    } else {
        copy_item_to_clipboard_with_mode(
            item,
            settings,
            guard,
            input_values,
            plain_text_only,
            file_mode,
        )
    };
    if !prepared {
        return false;
    }

    on_hide();

    let already_fg = unsafe { !target_hwnd.0.is_null() && GetForegroundWindow() == target_hwnd };
    if !target_hwnd.0.is_null() && !already_fg {
        unsafe {
            let _ = SetForegroundWindow(target_hwnd);
        }
    }

    let delay_ms = if already_fg { 20 } else { 60 };
    let settings_clone = settings.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(delay_ms));
        wait_and_release_modifiers_for_paste();
        play_paste_cue(&settings_clone);
        simulate_ctrl_v();
        if let Some(txt) = sequential_followup {
            // Let target app (WeChat / Word / QQ / Explorer) consume CF_HDROP cleanly, then paste path text
            std::thread::sleep(Duration::from_millis(180));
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
    let plain = normalize_plain_text(raw_text);
    if plain.is_empty() {
        return false;
    }
    guard.suppress_internal(1200);
    if !set_clipboard_text(&plain) {
        return false;
    }

    let already_fg = unsafe { !target_hwnd.0.is_null() && GetForegroundWindow() == target_hwnd };
    if !target_hwnd.0.is_null() && !already_fg {
        unsafe {
            let _ = SetForegroundWindow(target_hwnd);
        }
    }
    let delay_ms = if already_fg { 20 } else { 60 };
    let settings_clone = settings.clone();
    std::thread::spawn(move || {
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
            parts.push(expanded);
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
    on_hide();
    let already_fg = unsafe { !target_hwnd.0.is_null() && GetForegroundWindow() == target_hwnd };
    if !target_hwnd.0.is_null() && !already_fg {
        unsafe {
            let _ = SetForegroundWindow(target_hwnd);
        }
    }
    let delay_ms = if already_fg { 20 } else { 60 };
    let settings_clone = settings.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(delay_ms));
        wait_and_release_modifiers_for_paste();
        play_paste_cue(&settings_clone);
        simulate_ctrl_v();
        if let Some(txt) = sequential_followup {
            std::thread::sleep(Duration::from_millis(180));
            if set_clipboard_text(&txt) {
                std::thread::sleep(Duration::from_millis(25));
                simulate_ctrl_v();
            }
        }
    });
    (true, as_files)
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
}
