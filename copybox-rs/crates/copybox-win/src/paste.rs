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
