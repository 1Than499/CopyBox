use std::collections::BTreeMap;

use crate::i18n::{tr, tr_fmt1};
use crate::models::AppSettings;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyScope {
    Global,
    InApp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HotkeyAction {
    // --- Global hotkeys (system-wide via RegisterHotKey) ---
    ToggleWindow,
    ExternalBatch,
    PasteNextQueue,
    StepBackQueue,
    PasteAllQueue,
    PastePlainLatest,
    TogglePasteFormatMode,
    QuickFavoriteLatest,
    ToggleWindowMode,
    ToggleDnd,
    TogglePause,
    OpenScratchpad,
    OpenLanSync,
    OpenSettings,
    PinLatestImage,
    OcrLatestImage,
    SysSnip,
    SysToggleTheme,
    SysMicMute,
    SysClearClipboard,

    // --- In-app hotkeys (active when CopyBox window is open) ---
    InAppSearch,
    InAppPaste,
    InAppPastePlain,
    InAppCopy,
    InAppEditCard,
    InAppPin,
    InAppDelete,
    InAppSelectAll,
    InAppToggleMulti,
    InAppEnqueue,
    InAppToggleMask,
    InAppPinScreen,
    InAppOcr,
    InAppToggleScratchpad,
    InAppTogglePinWindow,
    InAppQuickTheme,
    InAppSwitchTab,
    InAppOpenSettings,
}

impl HotkeyAction {
    pub const ALL_GLOBAL: &'static [HotkeyAction] = &[
        HotkeyAction::ToggleWindow,
        HotkeyAction::ExternalBatch,
        HotkeyAction::PasteNextQueue,
        HotkeyAction::StepBackQueue,
        HotkeyAction::PasteAllQueue,
        HotkeyAction::PastePlainLatest,
        HotkeyAction::TogglePasteFormatMode,
        HotkeyAction::QuickFavoriteLatest,
        HotkeyAction::ToggleWindowMode,
        HotkeyAction::ToggleDnd,
        HotkeyAction::TogglePause,
        HotkeyAction::OpenScratchpad,
        HotkeyAction::OpenLanSync,
        HotkeyAction::OpenSettings,
        HotkeyAction::PinLatestImage,
        HotkeyAction::OcrLatestImage,
        HotkeyAction::SysSnip,
        HotkeyAction::SysToggleTheme,
        HotkeyAction::SysMicMute,
        HotkeyAction::SysClearClipboard,
    ];

    pub const ALL_IN_APP: &'static [HotkeyAction] = &[
        HotkeyAction::InAppSearch,
        HotkeyAction::InAppPaste,
        HotkeyAction::InAppPastePlain,
        HotkeyAction::InAppCopy,
        HotkeyAction::InAppEditCard,
        HotkeyAction::InAppPin,
        HotkeyAction::InAppDelete,
        HotkeyAction::InAppSelectAll,
        HotkeyAction::InAppToggleMulti,
        HotkeyAction::InAppEnqueue,
        HotkeyAction::InAppToggleMask,
        HotkeyAction::InAppPinScreen,
        HotkeyAction::InAppOcr,
        HotkeyAction::InAppToggleScratchpad,
        HotkeyAction::InAppTogglePinWindow,
        HotkeyAction::InAppQuickTheme,
        HotkeyAction::InAppSwitchTab,
        HotkeyAction::InAppOpenSettings,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::ToggleWindow => "toggle_window",
            Self::ExternalBatch => "external_batch",
            Self::PasteNextQueue => "paste_next_queue",
            Self::StepBackQueue => "step_back_queue",
            Self::PasteAllQueue => "paste_all_queue",
            Self::PastePlainLatest => "paste_plain_latest",
            Self::TogglePasteFormatMode => "toggle_paste_format_mode",
            Self::QuickFavoriteLatest => "quick_favorite_latest",
            Self::ToggleWindowMode => "toggle_window_mode",
            Self::ToggleDnd => "toggle_dnd",
            Self::TogglePause => "toggle_pause",
            Self::OpenScratchpad => "open_scratchpad",
            Self::OpenLanSync => "open_lan_sync",
            Self::OpenSettings => "open_settings",
            Self::PinLatestImage => "pin_latest_image",
            Self::OcrLatestImage => "ocr_latest_image",
            Self::SysSnip => "sys_snip",
            Self::SysToggleTheme => "sys_toggle_theme",
            Self::SysMicMute => "sys_mic_mute",
            Self::SysClearClipboard => "sys_clear_clipboard",
            Self::InAppSearch => "in_app_search",
            Self::InAppPaste => "in_app_paste",
            Self::InAppPastePlain => "in_app_paste_plain",
            Self::InAppCopy => "in_app_copy",
            Self::InAppEditCard => "in_app_edit_card",
            Self::InAppPin => "in_app_pin",
            Self::InAppDelete => "in_app_delete",
            Self::InAppSelectAll => "in_app_select_all",
            Self::InAppToggleMulti => "in_app_toggle_multi",
            Self::InAppEnqueue => "in_app_enqueue",
            Self::InAppToggleMask => "in_app_toggle_mask",
            Self::InAppPinScreen => "in_app_pin_screen",
            Self::InAppOcr => "in_app_ocr",
            Self::InAppToggleScratchpad => "in_app_toggle_scratchpad",
            Self::InAppTogglePinWindow => "in_app_toggle_pin_window",
            Self::InAppQuickTheme => "in_app_quick_theme",
            Self::InAppSwitchTab => "in_app_switch_tab",
            Self::InAppOpenSettings => "in_app_open_settings",
        }
    }

    pub const fn scope(self) -> HotkeyScope {
        match self {
            Self::ToggleWindow
            | Self::ExternalBatch
            | Self::PasteNextQueue
            | Self::StepBackQueue
            | Self::PasteAllQueue
            | Self::PastePlainLatest
            | Self::TogglePasteFormatMode
            | Self::QuickFavoriteLatest
            | Self::ToggleWindowMode
            | Self::ToggleDnd
            | Self::TogglePause
            | Self::OpenScratchpad
            | Self::OpenLanSync
            | Self::OpenSettings
            | Self::PinLatestImage
            | Self::OcrLatestImage
            | Self::SysSnip
            | Self::SysToggleTheme
            | Self::SysMicMute
            | Self::SysClearClipboard => HotkeyScope::Global,
            _ => HotkeyScope::InApp,
        }
    }

    pub const fn default_gesture(self) -> &'static str {
        match self {
            Self::ToggleWindow => "Alt+V",
            Self::ExternalBatch => "Ctrl+Alt+C",
            Self::PasteNextQueue => "Ctrl+Alt+V",
            Self::StepBackQueue => "",
            Self::PasteAllQueue => "",
            Self::PastePlainLatest => "",
            Self::TogglePasteFormatMode => "",
            Self::QuickFavoriteLatest => "",
            Self::ToggleWindowMode => "",
            Self::ToggleDnd => "",
            Self::TogglePause => "",
            Self::OpenScratchpad => "",
            Self::OpenLanSync => "",
            Self::OpenSettings => "",
            Self::PinLatestImage => "",
            Self::OcrLatestImage => "",
            Self::SysSnip => "",
            Self::SysToggleTheme => "",
            Self::SysMicMute => "",
            Self::SysClearClipboard => "",
            Self::InAppSearch => "Ctrl+F",
            Self::InAppPaste => "Enter",
            Self::InAppPastePlain => "Shift+Enter",
            Self::InAppCopy => "Ctrl+C",
            Self::InAppEditCard => "E",
            Self::InAppPin => "P",
            Self::InAppDelete => "Del",
            Self::InAppSelectAll => "Ctrl+A",
            Self::InAppToggleMulti => "M",
            Self::InAppEnqueue => "Q",
            Self::InAppToggleMask => "V",
            Self::InAppPinScreen => "S",
            Self::InAppOcr => "O",
            Self::InAppToggleScratchpad => "Ctrl+N",
            Self::InAppTogglePinWindow => "Ctrl+P",
            Self::InAppQuickTheme => "Ctrl+T",
            Self::InAppSwitchTab => "Ctrl+Tab",
            Self::InAppOpenSettings => "Ctrl+,",
        }
    }

    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::ToggleWindow => "HkToggleWindow",
            Self::ExternalBatch => "HkExternalBatch",
            Self::PasteNextQueue => "HkPasteNextQueue",
            Self::StepBackQueue => "HkStepBackQueue",
            Self::PasteAllQueue => "HkPasteAllQueue",
            Self::PastePlainLatest => "HkPastePlainLatest",
            Self::TogglePasteFormatMode => "HkTogglePasteFormatMode",
            Self::QuickFavoriteLatest => "HkQuickFavoriteLatest",
            Self::ToggleWindowMode => "HkToggleWindowMode",
            Self::ToggleDnd => "HkToggleDnd",
            Self::TogglePause => "HkTogglePause",
            Self::OpenScratchpad => "HkOpenScratchpad",
            Self::OpenLanSync => "HkOpenLanSync",
            Self::OpenSettings => "HkOpenSettings",
            Self::PinLatestImage => "HkPinLatestImage",
            Self::OcrLatestImage => "HkOcrLatestImage",
            Self::SysSnip => "HkSysSnip",
            Self::SysToggleTheme => "HkSysToggleTheme",
            Self::SysMicMute => "HkSysMicMute",
            Self::SysClearClipboard => "HkSysClearClipboard",
            Self::InAppSearch => "HkInAppSearch",
            Self::InAppPaste => "HkInAppPaste",
            Self::InAppPastePlain => "HkInAppPastePlain",
            Self::InAppCopy => "HkInAppCopy",
            Self::InAppEditCard => "HkInAppEditCard",
            Self::InAppPin => "HkInAppPin",
            Self::InAppDelete => "HkInAppDelete",
            Self::InAppSelectAll => "HkInAppSelectAll",
            Self::InAppToggleMulti => "HkInAppToggleMulti",
            Self::InAppEnqueue => "HkInAppEnqueue",
            Self::InAppToggleMask => "HkInAppToggleMask",
            Self::InAppPinScreen => "HkInAppPinScreen",
            Self::InAppOcr => "HkInAppOcr",
            Self::InAppToggleScratchpad => "HkInAppToggleScratchpad",
            Self::InAppTogglePinWindow => "HkInAppTogglePinWindow",
            Self::InAppQuickTheme => "HkInAppQuickTheme",
            Self::InAppSwitchTab => "HkInAppSwitchTab",
            Self::InAppOpenSettings => "HkInAppOpenSettings",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ParsedGesture {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub vk: u32,
}

impl ParsedGesture {
    pub fn has_modifier(self) -> bool {
        self.ctrl || self.alt || self.shift || self.win
    }

    pub fn is_function_key(self) -> bool {
        (0x70..=0x87).contains(&self.vk)
    }

    /// Win32 `MOD_*` bitmask (MOD_ALT=1, MOD_CONTROL=2, MOD_SHIFT=4, MOD_WIN=8).
    pub fn win32_mods(self) -> u32 {
        let mut m = 0u32;
        if self.alt {
            m |= 0x0001;
        }
        if self.ctrl {
            m |= 0x0002;
        }
        if self.shift {
            m |= 0x0004;
        }
        if self.win {
            m |= 0x0008;
        }
        m
    }

    pub fn matches_key_event(self, ctrl: bool, alt: bool, shift: bool, win: bool, vk: u32) -> bool {
        self.ctrl == ctrl && self.alt == alt && self.shift == shift && self.win == win && self.vk == vk
    }

    pub fn format_canonical(self) -> Option<String> {
        format_gesture(self.ctrl, self.alt, self.shift, self.win, self.vk)
    }
}

/// Returns true if `vk` is a standalone modifier key (Ctrl/Shift/Alt/Win).
pub fn is_modifier_vk(vk: u32) -> bool {
    matches!(
        vk,
        0x10 | 0x11 | 0x12 | 0x5B | 0x5C | 0xA0 | 0xA1 | 0xA2 | 0xA3 | 0xA4 | 0xA5
    )
}

pub fn vk_to_key_name(vk: u32) -> Option<String> {
    if is_modifier_vk(vk) {
        return None;
    }
    if (b'A' as u32..=b'Z' as u32).contains(&vk) || (b'0' as u32..=b'9' as u32).contains(&vk) {
        return Some((vk as u8 as char).to_string());
    }
    if (0x70..=0x87).contains(&vk) {
        return Some(format!("F{}", vk - 0x6F));
    }
    if (0x60..=0x69).contains(&vk) {
        return Some(format!("Num{}", vk - 0x60));
    }
    let name = match vk {
        0x20 => "Space",
        0x09 => "Tab",
        0x0D => "Enter",
        0x1B => "Esc",
        0x08 => "Backspace",
        0x2E => "Del",
        0x2D => "Ins",
        0x24 => "Home",
        0x23 => "End",
        0x21 => "PgUp",
        0x22 => "PgDn",
        0x26 => "Up",
        0x28 => "Down",
        0x25 => "Left",
        0x27 => "Right",
        0xBA => ";",
        0xBB => "=",
        0xBC => ",",
        0xBD => "-",
        0xBE => ".",
        0xBF => "/",
        0xC0 => "`",
        0xDB => "[",
        0xDC => "\\",
        0xDD => "]",
        0xDE => "'",
        0xDF => "Oem8",
        0xE2 => "Oem102",
        _ => return None,
    };
    Some(name.to_string())
}

/// Resolves a real physical Virtual-Key code when Windows IME / keyboard layout delivers
/// `VK_PROCESSKEY (0xE5)` or `0xFF` in `WM_KEYDOWN` / `WM_SYSKEYDOWN`.
/// Standard PC/AT Set-1 scancodes ensure `Ctrl+\`` (scancode `0x29` -> `VK_OEM_3 = 0xC0`)
/// and all OEM punctuation/alphanumeric keys record reliably even while Chinese IME is active.
pub fn resolve_vk_from_scancode(vk: u32, scancode: u8, extended: bool) -> u32 {
    if vk != 0 && vk != 0xE5 && vk != 0xFF {
        return vk;
    }
    if extended {
        return match scancode {
            0x48 => 0x26, // Up
            0x50 => 0x28, // Down
            0x4B => 0x25, // Left
            0x4D => 0x27, // Right
            0x47 => 0x24, // Home
            0x4F => 0x23, // End
            0x49 => 0x21, // PgUp
            0x51 => 0x22, // PgDn
            0x52 => 0x2D, // Ins
            0x53 => 0x2E, // Del
            0x1C => 0x0D, // Numpad Enter
            0x35 => 0x6F, // Numpad Divide (VK_DIVIDE)
            _ => vk,
        };
    }
    match scancode {
        0x01 => 0x1B, // Esc
        0x02 => b'1' as u32,
        0x03 => b'2' as u32,
        0x04 => b'3' as u32,
        0x05 => b'4' as u32,
        0x06 => b'5' as u32,
        0x07 => b'6' as u32,
        0x08 => b'7' as u32,
        0x09 => b'8' as u32,
        0x0A => b'9' as u32,
        0x0B => b'0' as u32,
        0x0C => 0xBD, // -
        0x0D => 0xBB, // =
        0x0E => 0x08, // Backspace
        0x0F => 0x09, // Tab
        0x10 => b'Q' as u32,
        0x11 => b'W' as u32,
        0x12 => b'E' as u32,
        0x13 => b'R' as u32,
        0x14 => b'T' as u32,
        0x15 => b'Y' as u32,
        0x16 => b'U' as u32,
        0x17 => b'I' as u32,
        0x18 => b'O' as u32,
        0x19 => b'P' as u32,
        0x1A => 0xDB, // [
        0x1B => 0xDD, // ]
        0x1C => 0x0D, // Enter
        0x1E => b'A' as u32,
        0x1F => b'S' as u32,
        0x20 => b'D' as u32,
        0x21 => b'F' as u32,
        0x22 => b'G' as u32,
        0x23 => b'H' as u32,
        0x24 => b'J' as u32,
        0x25 => b'K' as u32,
        0x26 => b'L' as u32,
        0x27 => 0xBA, // ;
        0x28 => 0xDE, // '
        0x29 => 0xC0, // ` (VK_OEM_3)
        0x2B => 0xDC, // \
        0x2C => b'Z' as u32,
        0x2D => b'X' as u32,
        0x2E => b'C' as u32,
        0x2F => b'V' as u32,
        0x30 => b'B' as u32,
        0x31 => b'N' as u32,
        0x32 => b'M' as u32,
        0x33 => 0xBC, // ,
        0x34 => 0xBE, // .
        0x35 => 0xBF, // /
        0x39 => 0x20, // Space
        0x3B..=0x44 => 0x70 + (scancode as u32 - 0x3B), // F1..F10
        0x47 => 0x67, // Num7
        0x48 => 0x68, // Num8
        0x49 => 0x69, // Num9
        0x4B => 0x64, // Num4
        0x4C => 0x65, // Num5
        0x4D => 0x66, // Num6
        0x4F => 0x61, // Num1
        0x50 => 0x62, // Num2
        0x51 => 0x63, // Num3
        0x52 => 0x60, // Num0
        0x56 => 0xE2, // ISO OEM_102
        0x57 => 0x7A, // F11
        0x58 => 0x7B, // F12
        _ => vk,
    }
}

pub fn key_name_to_vk(raw: &str) -> Option<u32> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    match trimmed {
        ";" => return Some(0xBA),
        "=" => return Some(0xBB),
        "," => return Some(0xBC),
        "-" => return Some(0xBD),
        "." => return Some(0xBE),
        "/" => return Some(0xBF),
        "`" | "~" => return Some(0xC0),
        "[" => return Some(0xDB),
        "\\" => return Some(0xDC),
        "]" => return Some(0xDD),
        "'" => return Some(0xDE),
        _ => {}
    }

    let s = trimmed.to_ascii_uppercase();
    if s.len() == 1 {
        let b = s.as_bytes()[0];
        if b.is_ascii_alphanumeric() {
            return Some(b as u32);
        }
    }
    if s.len() == 2 && s.starts_with('D') && s.as_bytes()[1].is_ascii_digit() {
        return Some(s.as_bytes()[1] as u32);
    }
    if let Some(rest) = s.strip_prefix("NUM") {
        if let Ok(n) = rest.parse::<u32>() {
            if n <= 9 {
                return Some(0x60 + n);
            }
        }
    }
    if let Some(rest) = s.strip_prefix('F') {
        if let Ok(n) = rest.parse::<u32>() {
            if (1..=24).contains(&n) {
                return Some(0x6F + n);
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
        "PAGEUP" | "PGUP" => Some(0x21),
        "PAGEDOWN" | "PGDN" => Some(0x22),
        "UP" => Some(0x26),
        "DOWN" => Some(0x28),
        "LEFT" => Some(0x25),
        "RIGHT" => Some(0x27),
        "OEM1" | "SEMICOLON" => Some(0xBA),
        "OEMPLUS" | "EQUAL" => Some(0xBB),
        "OEMCOMMA" | "COMMA" => Some(0xBC),
        "OEMMINUS" | "MINUS" => Some(0xBD),
        "OEMPERIOD" | "PERIOD" => Some(0xBE),
        "OEM2" | "SLASH" => Some(0xBF),
        "OEM3" | "GRAVE" | "BACKTICK" | "TILDE" => Some(0xC0),
        "OEM4" => Some(0xDB),
        "OEM5" => Some(0xDC),
        "OEM6" => Some(0xDD),
        "OEM7" => Some(0xDE),
        "OEM8" => Some(0xDF),
        "OEM102" => Some(0xE2),
        _ => None,
    }
}

/// Formats a key press into a canonical gesture string (e.g. `Ctrl+Alt+C`, `Shift+Enter`, `P`).
pub fn format_gesture(ctrl: bool, alt: bool, shift: bool, win: bool, vk: u32) -> Option<String> {
    let key = vk_to_key_name(vk)?;
    let mut parts: Vec<String> = Vec::with_capacity(5);
    if ctrl {
        parts.push("Ctrl".to_string());
    }
    if alt {
        parts.push("Alt".to_string());
    }
    if shift {
        parts.push("Shift".to_string());
    }
    if win {
        parts.push("Win".to_string());
    }
    parts.push(key);
    Some(parts.join("+"))
}

/// Parses a gesture string such as `"Ctrl+Shift+V"`, `"Ctrl+,"`, `"Shift+Enter"`, `"P"`, or `"Del"`.
pub fn parse_gesture(raw: &str) -> Option<ParsedGesture> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    // Handle trailing '+' edge cases cleanly by splitting on '+'
    let tokens: Vec<&str> = trimmed
        .split('+')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if tokens.is_empty() {
        return None;
    }

    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut win = false;

    for &m in &tokens[..tokens.len() - 1] {
        if m.eq_ignore_ascii_case("Ctrl") || m.eq_ignore_ascii_case("Control") {
            ctrl = true;
        } else if m.eq_ignore_ascii_case("Alt") {
            alt = true;
        } else if m.eq_ignore_ascii_case("Shift") {
            shift = true;
        } else if m.eq_ignore_ascii_case("Win") || m.eq_ignore_ascii_case("Windows") {
            win = true;
        } else {
            return None;
        }
    }

    let vk = key_name_to_vk(tokens[tokens.len() - 1])?;
    if is_modifier_vk(vk) {
        return None;
    }

    Some(ParsedGesture {
        ctrl,
        alt,
        shift,
        win,
        vk,
    })
}

pub fn is_valid_for_scope(g: ParsedGesture, scope: HotkeyScope) -> bool {
    // Esc without modifiers is reserved for Cancel / Dismiss
    if g.vk == 0x1B && !g.has_modifier() {
        return false;
    }
    match scope {
        HotkeyScope::Global => g.has_modifier() || g.is_function_key(),
        HotkeyScope::InApp => true,
    }
}

/// Returns the effective gesture string for `action`, honoring legacy `HotkeyModifiers`/`HotkeyKey`
/// when `hotkey_bindings` does not yet have an explicit entry for `ToggleWindow`.
pub fn effective_binding(settings: &AppSettings, action: HotkeyAction) -> String {
    if let Some(val) = settings.hotkey_bindings.get(action.id()) {
        return val.trim().to_string();
    }
    if action == HotkeyAction::ToggleWindow {
        let mods = settings.hotkey_modifiers.trim();
        let key = settings.hotkey_key.trim();
        if !mods.is_empty() && !key.is_empty() {
            let combined = format!("{mods}+{key}");
            if let Some(g) = parse_gesture(&combined) {
                if let Some(canon) = g.format_canonical() {
                    return canon;
                }
            }
            return combined;
        }
    }
    action.default_gesture().to_string()
}

/// Counts how many built-in actions currently have a non-empty valid shortcut bound.
pub fn count_bound_hotkeys(settings: &AppSettings) -> usize {
    HotkeyAction::ALL_GLOBAL
        .iter()
        .chain(HotkeyAction::ALL_IN_APP.iter())
        .filter(|&&act| !effective_binding(settings, act).is_empty())
        .count()
}

/// Sets a shortcut binding on `settings` (and syncs legacy `hotkey_modifiers` / `hotkey_key` for `ToggleWindow`).
pub fn set_binding(settings: &mut AppSettings, action: HotkeyAction, gesture: &str) {
    let trimmed = gesture.trim();
    if trimmed.is_empty() {
        settings
            .hotkey_bindings
            .insert(action.id().to_string(), String::new());
        return;
    }
    let canonical = parse_gesture(trimmed)
        .and_then(|g| g.format_canonical())
        .unwrap_or_else(|| trimmed.to_string());
    settings
        .hotkey_bindings
        .insert(action.id().to_string(), canonical.clone());

    if action == HotkeyAction::ToggleWindow {
        if let Some(g) = parse_gesture(&canonical) {
            let mut mparts = Vec::new();
            if g.ctrl {
                mparts.push("Ctrl");
            }
            if g.alt {
                mparts.push("Alt");
            }
            if g.shift {
                mparts.push("Shift");
            }
            if g.win {
                mparts.push("Win");
            }
            settings.hotkey_modifiers = mparts.join("+");
            if let Some(kn) = vk_to_key_name(g.vk) {
                settings.hotkey_key = kn;
            }
        }
    }
}

/// Resets all built-in shortcut bindings back to defaults.
pub fn reset_all_bindings(settings: &mut AppSettings) {
    settings.hotkey_bindings = BTreeMap::new();
    settings.hotkey_modifiers = "Alt".to_string();
    settings.hotkey_key = "V".to_string();
}

/// Checks if `new_gesture` conflicts with another built-in action in the same scope (`Global` or `InApp`).
pub fn find_conflict(
    settings: &AppSettings,
    target: HotkeyAction,
    new_gesture: &str,
) -> Option<HotkeyAction> {
    let parsed_new = parse_gesture(new_gesture)?;
    let list = match target.scope() {
        HotkeyScope::Global => HotkeyAction::ALL_GLOBAL,
        HotkeyScope::InApp => HotkeyAction::ALL_IN_APP,
    };
    for &other in list {
        if other == target {
            continue;
        }
        let existing = effective_binding(settings, other);
        if let Some(parsed_other) = parse_gesture(&existing) {
            if parsed_other == parsed_new {
                return Some(other);
            }
        }
    }
    None
}

/// Matches a live key event against all `InApp` bindings and returns the matching `HotkeyAction` if any.
pub fn match_in_app_hotkey(
    settings: &AppSettings,
    ctrl: bool,
    alt: bool,
    shift: bool,
    win: bool,
    vk: u32,
) -> Option<HotkeyAction> {
    for &act in HotkeyAction::ALL_IN_APP {
        let g_str = effective_binding(settings, act);
        if let Some(g) = parse_gesture(&g_str) {
            if g.matches_key_event(ctrl, alt, shift, win, vk) {
                return Some(act);
            }
        }
    }
    None
}

/// Formats the live window-toggle hotkey badge string (honoring `takeover_win_v` + custom `ToggleWindow`),
/// e.g. `"Alt+V"`, `"Ctrl+`"`, `"Win+V · Ctrl+`"`, `"Win+V"`, or `""` when unbound.
pub fn format_toggle_hotkey_display(settings: &AppSettings) -> String {
    let hk = effective_binding(settings, HotkeyAction::ToggleWindow);
    let win_v = settings.takeover_win_v;
    let mut base = match (win_v, hk.is_empty()) {
        (true, true) => "Win+V".to_string(),
        (true, false) if !hk.eq_ignore_ascii_case("Win+V") => format!("Win+V · {hk}"),
        (true, false) => "Win+V".to_string(),
        (false, true) => String::new(),
        (false, false) => hk,
    };
    if let Some(dt_badge) = settings.effective_double_tap_wake_mode().display_badge() {
        if base.is_empty() {
            base = dt_badge.to_string();
        } else {
            base.push_str(" · ");
            base.push_str(dt_badge);
        }
    }
    base
}

/// Formats the live system-tray hover tooltip string so startup AND every hotkey/language/batch
/// update always display the user's real configured toggle shortcut (never stale `"Alt+V"`).
pub fn format_tray_tooltip(
    lang: &str,
    settings: &AppSettings,
    external_batch_active: bool,
    external_batch_count: usize,
    is_paused: bool,
) -> String {
    if external_batch_active {
        return format!(
            "CopyBox · {}",
            tr_fmt1(lang, "ExtBatchTitle", external_batch_count)
        );
    }
    let hk_disp = format_toggle_hotkey_display(settings);
    if is_paused {
        let paused = tr(lang, "TrayPausedTag");
        if hk_disp.is_empty() {
            format!("CopyBox ({paused})")
        } else {
            format!("CopyBox ({paused} · {hk_disp})")
        }
    } else if hk_disp.is_empty() {
        "CopyBox".to_string()
    } else {
        format!("CopyBox ({hk_disp})")
    }
}

/// Formats the single-instance "already running" dialog text using the real configured toggle hotkey.
pub fn format_already_running_msg(lang: &str, settings: &AppSettings) -> String {
    let hk_disp = format_toggle_hotkey_display(settings);
    if hk_disp.is_empty() {
        tr(lang, "AlreadyRunningMsgNoHk").to_string()
    } else {
        tr_fmt1(lang, "AlreadyRunningMsgFmt", &hk_disp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_format_and_conflict_work() {
        let g = parse_gesture("Control + Shift + v").unwrap();
        assert_eq!(g.format_canonical().as_deref(), Some("Ctrl+Shift+V"));
        assert!(is_valid_for_scope(g, HotkeyScope::Global));

        let comma = parse_gesture("Ctrl+,").unwrap();
        assert_eq!(comma.vk, 0xBC);
        assert_eq!(comma.format_canonical().as_deref(), Some("Ctrl+,"));

        let single_p = parse_gesture("P").unwrap();
        assert!(!is_valid_for_scope(single_p, HotkeyScope::Global));
        assert!(is_valid_for_scope(single_p, HotkeyScope::InApp));

        let f8 = parse_gesture("F8").unwrap();
        assert!(is_valid_for_scope(f8, HotkeyScope::Global));

        let mut s = AppSettings::default();
        assert_eq!(effective_binding(&s, HotkeyAction::ToggleWindow), "Alt+V");
        assert_eq!(
            find_conflict(&s, HotkeyAction::ExternalBatch, "alt+v"),
            Some(HotkeyAction::ToggleWindow)
        );
        assert_eq!(find_conflict(&s, HotkeyAction::ExternalBatch, "Ctrl+Alt+B"), None);

        // Changing ToggleWindow syncs legacy fields
        set_binding(&mut s, HotkeyAction::ToggleWindow, "Ctrl+Shift+Q");
        assert_eq!(s.hotkey_modifiers, "Ctrl+Shift");
        assert_eq!(s.hotkey_key, "Q");
        assert_eq!(
            effective_binding(&s, HotkeyAction::ToggleWindow),
            "Ctrl+Shift+Q"
        );

        // Clearing a shortcut persists empty string instead of falling back to default
        set_binding(&mut s, HotkeyAction::InAppPin, "");
        assert_eq!(effective_binding(&s, HotkeyAction::InAppPin), "");

        reset_all_bindings(&mut s);
        assert_eq!(effective_binding(&s, HotkeyAction::InAppPin), "P");
        assert_eq!(effective_binding(&s, HotkeyAction::ToggleWindow), "Alt+V");
    }

    #[test]
    fn legacy_settings_without_hotkey_bindings_loads_cleanly() {
        let raw = r#"{"HotkeyModifiers":"Ctrl+Shift","HotkeyKey":"V"}"#;
        let s: AppSettings = serde_json::from_str(raw).unwrap();
        assert_eq!(
            effective_binding(&s, HotkeyAction::ToggleWindow),
            "Ctrl+Shift+V"
        );
        assert_eq!(
            effective_binding(&s, HotkeyAction::ExternalBatch),
            "Ctrl+Alt+C"
        );
        assert_eq!(effective_binding(&s, HotkeyAction::InAppPin), "P");
    }

    #[test]
    fn test_v519_ctrl_backtick_and_scancode_ime_recovery() {
        for raw in ["Ctrl+`", "Ctrl+~", "Ctrl+Oem3", "Ctrl+Grave", "Control+Backtick"] {
            let g = parse_gesture(raw).expect(raw);
            assert_eq!(g.vk, 0xC0, "expected VK_OEM_3 for {raw}");
            assert!(g.ctrl && !g.alt && !g.shift && !g.win);
            assert_eq!(g.win32_mods(), 0x0002);
            assert!(is_valid_for_scope(g, HotkeyScope::Global));
            assert_eq!(g.format_canonical().as_deref(), Some("Ctrl+`"));
        }

        // Chinese IME VK_PROCESSKEY (0xE5) + scancode 0x29 must recover physical VK_OEM_3 (`)
        assert_eq!(resolve_vk_from_scancode(0xE5, 0x29, false), 0xC0);
        assert_eq!(resolve_vk_from_scancode(0xE5, 0x33, false), 0xBC); // ','
        assert_eq!(resolve_vk_from_scancode(0xE5, 0x27, false), 0xBA); // ';'
        assert_eq!(resolve_vk_from_scancode(0xE5, 0x53, true), 0x2E); // Extended Del
        // Normal physical VK passes through untouched
        assert_eq!(resolve_vk_from_scancode(0xC0, 0x29, false), 0xC0);
        assert_eq!(resolve_vk_from_scancode(b'V' as u32, 0x2F, false), b'V' as u32);

        let mut s = AppSettings::default();
        set_binding(&mut s, HotkeyAction::ToggleWindow, "Ctrl+`");
        assert_eq!(effective_binding(&s, HotkeyAction::ToggleWindow), "Ctrl+`");
        assert_eq!(s.hotkey_modifiers, "Ctrl");
        assert_eq!(s.hotkey_key, "`");
        assert_eq!(format_toggle_hotkey_display(&s), "Ctrl+`");
    }
}
