use std::collections::HashMap;
use std::mem::size_of;
use std::path::Path;
use std::time::Duration;

use copybox_core::card_meta::normalize_plain_text;
use copybox_core::macros::{contains_macro, expand_macros};
use copybox_core::models::{AppSettings, ClipboardItem};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VK_CONTROL, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SetForegroundWindow};

use crate::clipboard::{
    get_clipboard_text, set_clipboard_file_drop, set_clipboard_image_file, set_clipboard_text,
    ClipboardGuard,
};
use crate::sound::play_paste_cue;

pub fn record_foreground_window() -> HWND {
    unsafe { GetForegroundWindow() }
}

pub fn simulate_ctrl_v() {
    unsafe {
        let inputs = [
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VK_CONTROL,
                        ..Default::default()
                    },
                },
            },
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VK_V,
                        ..Default::default()
                    },
                },
            },
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VK_V,
                        dwFlags: KEYEVENTF_KEYUP,
                        ..Default::default()
                    },
                },
            },
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VK_CONTROL,
                        dwFlags: KEYEVENTF_KEYUP,
                        ..Default::default()
                    },
                },
            },
        ];
        SendInput(&inputs, size_of::<INPUT>() as i32);
    }
}

pub fn copy_item_to_clipboard(
    item: &ClipboardItem,
    settings: &AppSettings,
    guard: &ClipboardGuard,
    input_values: Option<&HashMap<String, String>>,
    plain_text_only: bool,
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
        let files: Vec<String> = item
            .content
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        return set_clipboard_file_drop(&files);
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
    if !copy_item_to_clipboard(item, settings, guard, input_values, plain_text_only) {
        return false;
    }

    on_hide();

    if !target_hwnd.0.is_null() {
        unsafe {
            let _ = SetForegroundWindow(target_hwnd);
        }
    }

    let settings_clone = settings.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(65));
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
    if items.is_empty() {
        return (false, false);
    }
    if items.len() == 1 {
        let ok = copy_item_to_clipboard(&items[0], settings, guard, None, false);
        return (ok, items[0].is_file());
    }
    guard.suppress_internal(1200);
    if let Some(paths) = collect_multi_file_paths(items) {
        let ok = set_clipboard_file_drop(&paths);
        return (ok, true);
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
    let (ok, as_files) = copy_multiple_items_to_clipboard(items, settings, guard);
    if !ok {
        return (false, as_files);
    }
    on_hide();
    if !target_hwnd.0.is_null() {
        unsafe {
            let _ = SetForegroundWindow(target_hwnd);
        }
    }
    let settings_clone = settings.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(65));
        play_paste_cue(&settings_clone);
        simulate_ctrl_v();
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
}
