/// X11 modifier masks for Shift, Lock (CapsLock), Control, Mod1 (Alt), Mod2 (NumLock), Mod4 (Super).
pub const X11_MOD_SHIFT: u16 = 0x0001;
pub const X11_MOD_LOCK: u16 = 0x0002;
pub const X11_MOD_CTRL: u16 = 0x0004;
pub const X11_MOD_ALT: u16 = 0x0008;
pub const X11_MOD_NUMLOCK: u16 = 0x0010;
pub const X11_MOD_SUPER: u16 = 0x0040;

/// Combinations of CapsLock / NumLock masks passed when calling `XGrabKey` so global hotkeys
/// keep firing regardless of Lock toggle states.
pub const IGNORED_LOCK_MASKS: [u16; 4] = [
    0,
    X11_MOD_LOCK,
    X11_MOD_NUMLOCK,
    X11_MOD_LOCK | X11_MOD_NUMLOCK,
];

/// Converts Win32 `MOD_*` bitmask (`ALT=1, CTRL=2, SHIFT=4, WIN=8`) into X11 modifier mask.
pub fn win32_mods_to_x11_mask(mods: u32) -> u16 {
    let mut out = 0u16;
    if (mods & 0x0001) != 0 {
        out |= X11_MOD_ALT;
    }
    if (mods & 0x0002) != 0 {
        out |= X11_MOD_CTRL;
    }
    if (mods & 0x0004) != 0 {
        out |= X11_MOD_SHIFT;
    }
    if (mods & 0x0008) != 0 {
        out |= X11_MOD_SUPER;
    }
    out
}

/// Converts X11 event `state` bitmask into `(ctrl, alt, shift, win)`, stripping CapsLock & NumLock.
pub fn x11_state_to_mods(state: u16) -> (bool, bool, bool, bool) {
    let clean = state & !(X11_MOD_LOCK | X11_MOD_NUMLOCK);
    (
        (clean & X11_MOD_CTRL) != 0,
        (clean & X11_MOD_ALT) != 0,
        (clean & X11_MOD_SHIFT) != 0,
        (clean & X11_MOD_SUPER) != 0,
    )
}

/// Strips CapsLock / NumLock bits and irrelevant mouse button bits from an X11 KeyPress state.
pub fn strip_lock_masks(state: u16) -> u16 {
    state & (X11_MOD_SHIFT | X11_MOD_CTRL | X11_MOD_ALT | X11_MOD_SUPER)
}

/// Maps an X11 KeySym (`u32`) to the canonical Win32-style VK code expected by `copybox-core::hotkeys`.
pub fn keysym_to_vk(keysym: u32) -> Option<u32> {
    // ASCII letters (fold lower-case and upper-case to uppercase VK 'A'..'Z')
    if (0x0061..=0x007A).contains(&keysym) {
        return Some(keysym - 0x20);
    }
    if (0x0041..=0x005A).contains(&keysym) {
        return Some(keysym);
    }
    // ASCII digits '0'..'9'
    if (0x0030..=0x0039).contains(&keysym) {
        return Some(keysym);
    }
    // Function keys F1..F24
    if (0xFFBE..=0xFFD5).contains(&keysym) {
        return Some(0x70 + (keysym - 0xFFBE));
    }
    // Numpad digits KP_0..KP_9
    if (0xFFB0..=0xFFB9).contains(&keysym) {
        return Some(0x60 + (keysym - 0xFFB0));
    }

    let vk = match keysym {
        0x0020 => 0x20, // space
        0xFF09 | 0xFE20 => 0x09, // Tab / ISO_Left_Tab
        0xFF0D | 0xFF8D => 0x0D, // Return / KP_Enter
        0xFF1B => 0x1B, // Escape
        0xFF08 => 0x08, // BackSpace
        0xFFFF | 0xFF9F => 0x2E, // Delete / KP_Delete
        0xFF63 | 0xFF9E => 0x2D, // Insert / KP_Insert
        0xFF50 | 0xFF95 => 0x24, // Home / KP_Home
        0xFF57 | 0xFF9C => 0x23, // End / KP_End
        0xFF55 | 0xFF9A => 0x21, // Prior (PgUp) / KP_Prior
        0xFF56 | 0xFF9B => 0x22, // Next (PgDn) / KP_Next
        0xFF52 | 0xFF97 => 0x26, // Up / KP_Up
        0xFF54 | 0xFF99 => 0x28, // Down / KP_Down
        0xFF51 | 0xFF96 => 0x25, // Left / KP_Left
        0xFF53 | 0xFF98 => 0x27, // Right / KP_Right
        // OEM punctuation (with shifted variants folded back to base key)
        0x003B | 0x003A => 0xBA, // ; / :
        0x003D | 0x002B => 0xBB, // = / +
        0x002C | 0x003C => 0xBC, // , / <
        0x002D | 0x005F => 0xBD, // - / _
        0x002E | 0x003E => 0xBE, // . / >
        0x002F | 0x003F => 0xBF, // / / ?
        0x0060 | 0x007E => 0xC0, // ` / ~ (grave / asciitilde)
        0x005B | 0x007B => 0xDB, // [ / {
        0x005C | 0x007C => 0xDC, // \ / |
        0x005D | 0x007D => 0xDD, // ] / }
        0x0027 | 0x0022 => 0xDE, // ' / "
        // Modifiers
        0xFFE1 | 0xFFE2 => 0x10, // Shift_L / Shift_R
        0xFFE3 | 0xFFE4 => 0x11, // Control_L / Control_R
        0xFFE5 => 0x14,          // Caps_Lock
        0xFFE9 | 0xFFEA => 0x12, // Alt_L / Alt_R
        0xFFEB => 0x5B,          // Super_L
        0xFFEC => 0x5C,          // Super_R
        _ => return None,
    };
    Some(vk)
}

/// Maps a canonical Win32-style VK code back to its primary X11 KeySym (`u32`).
pub fn vk_to_keysym(vk: u32) -> Option<u32> {
    // Letters map to lowercase X11 KeySyms for clean XGrabKey matching across servers
    if (b'A' as u32..=b'Z' as u32).contains(&vk) {
        return Some(vk + 0x20);
    }
    if (b'0' as u32..=b'9' as u32).contains(&vk) {
        return Some(vk);
    }
    if (0x70..=0x87).contains(&vk) {
        return Some(0xFFBE + (vk - 0x70));
    }
    if (0x60..=0x69).contains(&vk) {
        return Some(0xFFB0 + (vk - 0x60));
    }

    let ks = match vk {
        0x20 => 0x0020, // space
        0x09 => 0xFF09, // Tab
        0x0D => 0xFF0D, // Return
        0x1B => 0xFF1B, // Escape
        0x08 => 0xFF08, // BackSpace
        0x2E => 0xFFFF, // Delete
        0x2D => 0xFF63, // Insert
        0x24 => 0xFF50, // Home
        0x23 => 0xFF57, // End
        0x21 => 0xFF55, // Prior
        0x22 => 0xFF56, // Next
        0x26 => 0xFF52, // Up
        0x28 => 0xFF54, // Down
        0x25 => 0xFF51, // Left
        0x27 => 0xFF53, // Right
        0xBA => 0x003B, // semicolon
        0xBB => 0x003D, // equal
        0xBC => 0x002C, // comma
        0xBD => 0x002D, // minus
        0xBE => 0x002E, // period
        0xBF => 0x002F, // slash
        0xC0 => 0x0060, // grave (`)
        0xDB => 0x005B, // bracketleft
        0xDC => 0x005C, // backslash
        0xDD => 0x005D, // bracketright
        0xDE => 0x0027, // apostrophe
        0x10 => 0xFFE1, // Shift_L
        0x11 => 0xFFE3, // Control_L
        0x14 => 0xFFE5, // Caps_Lock
        0x12 => 0xFFE9, // Alt_L
        0x5B => 0xFFEB, // Super_L
        0x5C => 0xFFEC, // Super_R
        _ => return None,
    };
    Some(ks)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ctrl_grave_and_alt_v_roundtrip() {
        assert_eq!(vk_to_keysym(0xC0), Some(0x0060));
        assert_eq!(keysym_to_vk(0x0060), Some(0xC0));
        assert_eq!(keysym_to_vk(0x007E), Some(0xC0)); // '~' folds to grave

        assert_eq!(vk_to_keysym(b'V' as u32), Some(b'v' as u32));
        assert_eq!(keysym_to_vk(b'v' as u32), Some(b'V' as u32));
        assert_eq!(keysym_to_vk(b'V' as u32), Some(b'V' as u32));
    }

    #[test]
    fn test_all_primary_keys_roundtrip() {
        let vks: Vec<u32> = (b'A' as u32..=b'Z' as u32)
            .chain(b'0' as u32..=b'9' as u32)
            .chain(0x70..=0x87)
            .chain(0x60..=0x69)
            .chain([
                0x20, 0x09, 0x0D, 0x1B, 0x08, 0x2E, 0x2D, 0x24, 0x23, 0x21, 0x22, 0x26, 0x28, 0x25,
                0x27, 0xBA, 0xBB, 0xBC, 0xBD, 0xBE, 0xBF, 0xC0, 0xDB, 0xDC, 0xDD, 0xDE,
            ])
            .collect();
        for vk in vks {
            let ks = vk_to_keysym(vk).unwrap_or_else(|| panic!("missing keysym for vk {vk:#x}"));
            assert_eq!(
                keysym_to_vk(ks),
                Some(vk),
                "roundtrip mismatch for vk={vk:#x} ks={ks:#x}"
            );
        }
    }

    #[test]
    fn test_modifier_conversion_and_lock_stripping() {
        let mask = win32_mods_to_x11_mask(0x0001 | 0x0002); // Alt+Ctrl
        assert_eq!(mask, X11_MOD_ALT | X11_MOD_CTRL);
        let with_locks = mask | X11_MOD_LOCK | X11_MOD_NUMLOCK;
        assert_eq!(x11_state_to_mods(with_locks), (true, true, false, false));
        assert_eq!(strip_lock_masks(with_locks | 0x0100), mask);
        assert_eq!(
            x11_state_to_mods(X11_MOD_SHIFT | X11_MOD_SUPER | X11_MOD_NUMLOCK),
            (false, false, true, true)
        );
    }
}
