use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
    MOD_SHIFT, MOD_WIN,
};

pub const MAIN_HOTKEY_ID: i32 = 9001;
pub const SIDEBAR_HOTKEY_ID: i32 = 9002;
pub const EXT_BATCH_HOTKEY_ID: i32 = 9003;
pub const CUSTOM_ACTION_HOTKEY_BASE: i32 = 9100;

pub fn try_parse_hotkey_gesture(gesture: &str) -> Option<(u32, u32)> {
    let parts: Vec<&str> = gesture
        .split('+')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if parts.len() < 2 {
        return None;
    }

    let mut mods: u32 = 0;
    for &m in &parts[..parts.len() - 1] {
        if m.eq_ignore_ascii_case("Ctrl") || m.eq_ignore_ascii_case("Control") {
            mods |= MOD_CONTROL.0;
        } else if m.eq_ignore_ascii_case("Alt") {
            mods |= MOD_ALT.0;
        } else if m.eq_ignore_ascii_case("Shift") {
            mods |= MOD_SHIFT.0;
        } else if m.eq_ignore_ascii_case("Win") || m.eq_ignore_ascii_case("Windows") {
            mods |= MOD_WIN.0;
        }
    }
    if mods == 0 {
        return None;
    }

    let vk = vk_from_key_name(parts[parts.len() - 1])?;
    Some((mods, vk))
}

pub fn parse_main_hotkey(modifiers_str: &str, key_str: &str) -> (u32, u32) {
    let mut mods: u32 = 0;
    if modifiers_str.to_ascii_lowercase().contains("alt") {
        mods |= MOD_ALT.0;
    }
    if modifiers_str.to_ascii_lowercase().contains("ctrl")
        || modifiers_str.to_ascii_lowercase().contains("control")
    {
        mods |= MOD_CONTROL.0;
    }
    if modifiers_str.to_ascii_lowercase().contains("shift") {
        mods |= MOD_SHIFT.0;
    }
    if modifiers_str.to_ascii_lowercase().contains("win") {
        mods |= MOD_WIN.0;
    }
    if mods == 0 {
        mods = MOD_ALT.0;
    }
    let vk = vk_from_key_name(key_str).unwrap_or(b'V' as u32);
    (mods, vk)
}

pub fn vk_from_key_name(raw: &str) -> Option<u32> {
    let s = raw.trim().to_ascii_uppercase();
    if s.len() == 1 {
        let b = s.as_bytes()[0];
        if b.is_ascii_alphanumeric() {
            return Some(b as u32);
        }
    }
    if s.len() == 2 && s.starts_with('D') && s.as_bytes()[1].is_ascii_digit() {
        return Some(s.as_bytes()[1] as u32);
    }
    if let Some(rest) = s.strip_prefix('F') {
        if let Ok(n) = rest.parse::<u32>() {
            if (1..=24).contains(&n) {
                return Some(0x6F + n); // VK_F1 = 0x70
            }
        }
    }
    match s.as_str() {
        "SPACE" => Some(0x20),
        "TAB" => Some(0x09),
        "RETURN" | "ENTER" => Some(0x0D),
        "ESCAPE" | "ESC" => Some(0x1B),
        "BACK" | "BACKSPACE" => Some(0x08),
        "DELETE" | "DEL" => Some(0x2E),
        "INSERT" | "INS" => Some(0x2D),
        "HOME" => Some(0x24),
        "END" => Some(0x23),
        "PAGEUP" => Some(0x21),
        "PAGEDOWN" => Some(0x22),
        "UP" => Some(0x26),
        "DOWN" => Some(0x28),
        "LEFT" => Some(0x25),
        "RIGHT" => Some(0x27),
        "OEM3" | "`" | "~" => Some(0xC0),
        _ => None,
    }
}

pub fn register_hotkey(hwnd: HWND, id: i32, mods: u32, vk: u32) -> bool {
    unsafe { RegisterHotKey(hwnd, id, HOT_KEY_MODIFIERS(mods | MOD_NOREPEAT.0), vk).is_ok() }
}

pub fn unregister_hotkey(hwnd: HWND, id: i32) {
    unsafe {
        let _ = UnregisterHotKey(hwnd, id);
    }
}
