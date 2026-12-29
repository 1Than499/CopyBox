use std::collections::HashMap;
use std::sync::Arc;

use copybox_platform::traits::GlobalHotkeyBackend;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConnectionExt, GrabMode, Keycode, ModMask, Window};
use x11rb::rust_connection::RustConnection;

use crate::keymap::{strip_lock_masks, vk_to_keysym, win32_mods_to_x11_mask, IGNORED_LOCK_MASKS};

#[derive(Clone, Copy)]
struct RegisteredGrab {
    mods: u32,
    key_code: u32,
    keycode: Keycode,
    x11_mod: u16,
}

pub struct X11HotkeyManager {
    conn: Arc<RustConnection>,
    root: Window,
    by_id: HashMap<i32, RegisteredGrab>,
}

impl X11HotkeyManager {
    pub fn new(conn: Arc<RustConnection>, root: Window) -> Self {
        Self {
            conn,
            root,
            by_id: HashMap::new(),
        }
    }

    fn resolve_keycode(&self, keysym: u32) -> Option<Keycode> {
        let setup = self.conn.setup();
        let min_kc = setup.min_keycode;
        let count = setup.max_keycode.saturating_sub(min_kc).saturating_add(1);
        let reply = self
            .conn
            .get_keyboard_mapping(min_kc, count)
            .ok()?
            .reply()
            .ok()?;
        let per = reply.keysyms_per_keycode as usize;
        if per == 0 {
            return None;
        }
        for (i, chunk) in reply.keysyms.chunks_exact(per).enumerate() {
            if chunk.first().copied() == Some(keysym) {
                return Some(min_kc.saturating_add(i as u8));
            }
        }
        for (i, chunk) in reply.keysyms.chunks_exact(per).enumerate() {
            if chunk.iter().any(|&ks| ks == keysym) {
                return Some(min_kc.saturating_add(i as u8));
            }
        }
        None
    }

    pub fn match_key_press(&self, keycode: Keycode, state: u16) -> Option<i32> {
        let clean = strip_lock_masks(state);
        for (&id, grab) in &self.by_id {
            if grab.keycode == keycode && grab.x11_mod == clean {
                return Some(id);
            }
        }
        None
    }

    /// Re-resolves and re-grabs all active hotkeys after an X11 `MappingNotify` layout change.
    pub fn handle_mapping_notify(&mut self) {
        let saved: Vec<(i32, u32, u32)> = self
            .by_id
            .iter()
            .map(|(&id, g)| (id, g.mods, g.key_code))
            .collect();
        self.unregister_all();
        for (id, mods, key_code) in saved {
            let _ = self.register_hotkey(id, mods, key_code);
        }
    }
}

impl GlobalHotkeyBackend for X11HotkeyManager {
    fn register_hotkey(&mut self, id: i32, mods: u32, key_code: u32) -> bool {
        self.unregister_hotkey(id);
        let Some(ks) = vk_to_keysym(key_code) else {
            return false;
        };
        let Some(kc) = self.resolve_keycode(ks) else {
            return false;
        };
        let base_mod = win32_mods_to_x11_mask(mods);
        let mut grabbed_masks = Vec::with_capacity(IGNORED_LOCK_MASKS.len());
        let mut ok = true;
        for lock_mask in IGNORED_LOCK_MASKS {
            let mask = ModMask::from(base_mod | lock_mask);
            let res = self
                .conn
                .grab_key(
                    false,
                    self.root,
                    mask,
                    kc,
                    GrabMode::ASYNC,
                    GrabMode::ASYNC,
                )
                .ok()
                .and_then(|c| c.check().ok());
            if res.is_some() {
                grabbed_masks.push(mask);
            } else {
                ok = false;
                break;
            }
        }
        let _ = self.conn.flush();
        if !ok {
            // Only ungrab masks we actually succeeded in grabbing (avoids releasing another id's grab).
            for mask in grabbed_masks {
                let _ = self.conn.ungrab_key(kc, self.root, mask);
            }
            let _ = self.conn.flush();
            return false;
        }
        self.by_id.insert(
            id,
            RegisteredGrab {
                mods,
                key_code,
                keycode: kc,
                x11_mod: base_mod,
            },
        );
        true
    }

    fn unregister_hotkey(&mut self, id: i32) {
        if let Some(grab) = self.by_id.remove(&id) {
            let still_used = self
                .by_id
                .values()
                .any(|g| g.keycode == grab.keycode && g.x11_mod == grab.x11_mod);
            if !still_used {
                for lock_mask in IGNORED_LOCK_MASKS {
                    let mask = ModMask::from(grab.x11_mod | lock_mask);
                    let _ = self.conn.ungrab_key(grab.keycode, self.root, mask);
                }
                let _ = self.conn.flush();
            }
        }
    }

    fn unregister_all(&mut self) {
        let ids: Vec<i32> = self.by_id.keys().copied().collect();
        for id in ids {
            self.unregister_hotkey(id);
        }
    }
}

impl Drop for X11HotkeyManager {
    fn drop(&mut self) {
        self.unregister_all();
    }
}
