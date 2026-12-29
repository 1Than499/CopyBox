use std::time::Duration;

use copybox_platform::traits::PasteBackend;
use copybox_platform::types::NativeWindowHandle;
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::xproto::{ConnectionExt, Keycode, KEY_PRESS_EVENT, KEY_RELEASE_EVENT};
use x11rb::protocol::xtest;
use x11rb::rust_connection::RustConnection;

use crate::keymap::vk_to_keysym;
use crate::util::is_terminal_window;
use crate::x11_window_info::{activate_window, get_foreground_window_info};

struct KeyTable {
    min_kc: u8,
    keysyms: Vec<u32>,
    per: usize,
}

impl KeyTable {
    fn fetch(conn: &RustConnection) -> Option<Self> {
        let setup = conn.setup();
        let min_kc = setup.min_keycode;
        let count = setup.max_keycode.saturating_sub(min_kc).saturating_add(1);
        let reply = conn.get_keyboard_mapping(min_kc, count).ok()?.reply().ok()?;
        let per = reply.keysyms_per_keycode as usize;
        if per == 0 {
            return None;
        }
        Some(Self {
            min_kc,
            keysyms: reply.keysyms,
            per,
        })
    }

    /// Prefers column 0 (unshifted base keysym) to avoid wrong AltGr/shifted keycodes.
    fn find(&self, target_ks: u32) -> Option<Keycode> {
        for (i, chunk) in self.keysyms.chunks_exact(self.per).enumerate() {
            if chunk.first().copied() == Some(target_ks) {
                return Some(self.min_kc.saturating_add(i as u8));
            }
        }
        for (i, chunk) in self.keysyms.chunks_exact(self.per).enumerate() {
            if chunk.iter().any(|&ks| ks == target_ks) {
                return Some(self.min_kc.saturating_add(i as u8));
            }
        }
        None
    }
}

fn send_key(conn: &RustConnection, press: bool, keycode: Keycode) {
    let ev_type = if press {
        KEY_PRESS_EVENT
    } else {
        KEY_RELEASE_EVENT
    };
    let _ = xtest::fake_input(conn, ev_type, keycode, x11rb::CURRENT_TIME, x11rb::NONE, 0, 0, 0);
}

fn release_all_modifiers(conn: &RustConnection, kt: &KeyTable) {
    for ks in [
        0xFFE9, 0xFFEA, // Alt_L / Alt_R
        0xFFEB, 0xFFEC, // Super_L / Super_R
        0xFFE1, 0xFFE2, // Shift_L / Shift_R
        0xFFE3, 0xFFE4, // Control_L / Control_R
    ] {
        if let Some(kc) = kt.find(ks) {
            send_key(conn, false, kc);
        }
    }
    let _ = conn.flush();
}

pub fn send_backspaces_x11(count: usize) -> bool {
    let n = count.min(64);
    if n == 0 {
        return true;
    }
    let Ok((conn, _)) = x11rb::connect(None) else {
        return false;
    };
    let has_xtest = conn
        .extension_information(xtest::X11_EXTENSION_NAME)
        .ok()
        .flatten()
        .is_some();
    if !has_xtest {
        return false;
    }
    let Some(kt) = KeyTable::fetch(&conn) else {
        return false;
    };
    let Some(bs_kc) = kt.find(0xFF08) else {
        return false;
    };
    crate::input_hooks_linux::suppress_hooks_for_ms(320 + (n as u64) * 6);
    release_all_modifiers(&conn, &kt);
    std::thread::sleep(Duration::from_millis(6));
    for _ in 0..n {
        send_key(&conn, true, bs_kc);
        send_key(&conn, false, bs_kc);
        let _ = conn.flush();
        std::thread::sleep(Duration::from_millis(4));
    }
    true
}

/// Activates `target` (when valid), releases lingering modifiers, sends optional leading
/// `BackSpace`s (e.g. to erase `vv` or `;;alias `), then injects `Ctrl+V` / `Ctrl+Shift+V`.
pub fn trigger_paste_with_backspaces(
    target: NativeWindowHandle,
    prefer_plain: bool,
    backspaces: usize,
) -> bool {
    let Ok((conn, screen_num)) = x11rb::connect(None) else {
        return false;
    };
    let has_xtest = conn
        .extension_information(xtest::X11_EXTENSION_NAME)
        .ok()
        .flatten()
        .is_some();
    if !has_xtest {
        return false;
    }
    if xtest::get_version(&conn, 2, 2)
        .ok()
        .and_then(|c| c.reply().ok())
        .is_none()
    {
        return false;
    }

    let root = conn.setup().roots[screen_num].root;
    if target.is_valid() {
        let _ = activate_window(&conn, root, target);
        std::thread::sleep(Duration::from_millis(40));
    }

    let fg = get_foreground_window_info(&conn, root);
    let use_shift = prefer_plain || is_terminal_window(&fg.proc_name, &fg.wm_class);
    let Some(kt) = KeyTable::fetch(&conn) else {
        return false;
    };
    let Some(ctrl_kc) = kt.find(0xFFE3) else {
        return false;
    };
    let Some(shift_kc) = kt.find(0xFFE1) else {
        return false;
    };
    let Some(v_ks) = vk_to_keysym(b'V' as u32) else {
        return false;
    };
    let Some(v_kc) = kt.find(v_ks) else {
        return false;
    };

    let bs_n = backspaces.min(64);
    crate::input_hooks_linux::suppress_hooks_for_ms(320 + (bs_n as u64) * 6);
    release_all_modifiers(&conn, &kt);
    std::thread::sleep(Duration::from_millis(8));

    if bs_n > 0 {
        if let Some(bs_kc) = kt.find(0xFF08) {
            for _ in 0..bs_n {
                send_key(&conn, true, bs_kc);
                send_key(&conn, false, bs_kc);
                let _ = conn.flush();
                std::thread::sleep(Duration::from_millis(4));
            }
            std::thread::sleep(Duration::from_millis(8));
        }
    }

    send_key(&conn, true, ctrl_kc);
    if use_shift {
        send_key(&conn, true, shift_kc);
    }
    send_key(&conn, true, v_kc);
    send_key(&conn, false, v_kc);
    if use_shift {
        send_key(&conn, false, shift_kc);
    }
    send_key(&conn, false, ctrl_kc);
    conn.flush().is_ok()
}

#[derive(Default)]
pub struct X11PasteBackend;

impl X11PasteBackend {
    pub fn new() -> Self {
        Self
    }
}

impl PasteBackend for X11PasteBackend {
    fn trigger_paste(&self, target: NativeWindowHandle, prefer_plain: bool) -> bool {
        trigger_paste_with_backspaces(target, prefer_plain, 0)
    }
}
