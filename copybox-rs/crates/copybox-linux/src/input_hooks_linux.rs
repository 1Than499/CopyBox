//! Linux native global input hook backends:
//! 1. X11 XInput2 (`XIAllMasterDevices` raw events) — zero extra permissions, passive observation.
//! 2. Optional pure-Rust `/dev/input/event*` evdev reader — Wayland opt-in when user belongs to `input` group.
//! Strictly in-memory matching only; never logs or persists raw keystrokes.

use std::fs::{self, File, OpenOptions};
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::io::AsRawFd;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, OnceLock, RwLock};
use std::time::{Duration, Instant};

use copybox_core::expander::TextExpanderBuffer;
use copybox_core::models::{DoubleTapWakeMode, MouseWakeMode};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::xinput;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt, EventMask, Window};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;

use crate::input_hooks::{
    evdev_code_to_vk_and_char, vk_to_expander_key, LinuxDoubleTapState, LinuxInputHookEvent,
    LinuxMouseButton, LinuxMouseWakeState, MOUSE_WAKE_DEFAULT_DEADZONE_PX,
};
use crate::keymap::{keysym_to_vk, X11_MOD_LOCK};
use crate::x11_window_info::{intern_atom, query_pointer_pos};

static HOOK_EPOCH: OnceLock<Instant> = OnceLock::new();
static SUPPRESS_UNTIL_MS: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> u64 {
    HOOK_EPOCH
        .get_or_init(Instant::now)
        .elapsed()
        .as_millis() as u64
}

/// Temporarily suppresses global hook triggers while CopyBox injects synthetic XTEST/wtype chords.
pub fn suppress_hooks_for_ms(duration_ms: u64) {
    let target = now_ms().saturating_add(duration_ms);
    let mut cur = SUPPRESS_UNTIL_MS.load(Ordering::Relaxed);
    while target > cur {
        match SUPPRESS_UNTIL_MS.compare_exchange_weak(
            cur,
            target,
            Ordering::Relaxed,
            Ordering::Relaxed,
        ) {
            Ok(_) => break,
            Err(actual) => cur = actual,
        }
    }
}

fn is_suppressed_now() -> bool {
    now_ms() < SUPPRESS_UNTIL_MS.load(Ordering::Relaxed)
}

#[derive(Debug, Clone)]
pub struct InputHookConfig {
    pub double_tap_mode: DoubleTapWakeMode,
    pub double_tap_interval_ms: u32,
    pub vv_auto_erase_char: bool,
    pub mouse_wake_mode: MouseWakeMode,
    pub mouse_wake_hold_ms: u32,
    pub enable_text_expander: bool,
    pub text_expander_prefix: String,
    pub text_expander_aliases: Vec<(i64, String)>,
    pub enable_fullscreen_dnd: bool,
    pub is_manual_dnd_mode: bool,
}

impl Default for InputHookConfig {
    fn default() -> Self {
        Self {
            double_tap_mode: DoubleTapWakeMode::Off,
            double_tap_interval_ms: 300,
            vv_auto_erase_char: false,
            mouse_wake_mode: MouseWakeMode::Off,
            mouse_wake_hold_ms: 350,
            enable_text_expander: false,
            text_expander_prefix: ";;".to_string(),
            text_expander_aliases: Vec::new(),
            enable_fullscreen_dnd: true,
            is_manual_dnd_mode: false,
        }
    }
}

impl InputHookConfig {
    pub fn any_enabled(&self) -> bool {
        self.double_tap_mode.is_enabled()
            || self.mouse_wake_mode.is_enabled()
            || (self.enable_text_expander && !self.text_expander_aliases.is_empty())
    }
}

pub struct LinuxInputHookHandle {
    stop: Arc<AtomicBool>,
    pub config: Arc<RwLock<Arc<InputHookConfig>>>,
    pub copybox_visible: Arc<AtomicBool>,
    pub rx: mpsc::Receiver<LinuxInputHookEvent>,
    pub backend: &'static str,
}

impl LinuxInputHookHandle {
    pub fn update_config(&self, cfg: InputHookConfig) {
        if let Ok(mut guard) = self.config.write() {
            *guard = Arc::new(cfg);
        }
    }

    pub fn set_visible(&self, visible: bool) {
        self.copybox_visible.store(visible, Ordering::Relaxed);
    }
}

impl Drop for LinuxInputHookHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
struct ModifierTracker {
    ctrl_l: bool,
    ctrl_r: bool,
    alt_l: bool,
    alt_r: bool,
    shift_l: bool,
    shift_r: bool,
    win_l: bool,
    win_r: bool,
    caps_lock: bool,
}

impl ModifierTracker {
    fn ctrl(&self) -> bool {
        self.ctrl_l || self.ctrl_r
    }
    fn alt(&self) -> bool {
        self.alt_l || self.alt_r
    }
    fn shift(&self) -> bool {
        self.shift_l || self.shift_r
    }
    fn win(&self) -> bool {
        self.win_l || self.win_r
    }
    fn any_non_caps(&self) -> bool {
        self.ctrl() || self.alt() || self.shift() || self.win()
    }

    fn update_x11_keysym(&mut self, base_ks: u32, is_down: bool, is_repeat: bool) -> bool {
        match base_ks {
            0xFFE3 => self.ctrl_l = is_down,
            0xFFE4 => self.ctrl_r = is_down,
            0xFFE9 | 0xFFE7 => self.alt_l = is_down, // Alt_L / Meta_L
            0xFFEA | 0xFFE8 => self.alt_r = is_down, // Alt_R / Meta_R
            0xFFE1 => self.shift_l = is_down,
            0xFFE2 => self.shift_r = is_down,
            0xFFEB => self.win_l = is_down,
            0xFFEC => self.win_r = is_down,
            0xFFE5 => {
                if is_down && !is_repeat {
                    self.caps_lock = !self.caps_lock;
                }
            }
            _ => return false,
        }
        true
    }

    fn update_evdev_code(&mut self, code: u16, is_down: bool, is_repeat: bool) -> bool {
        match code {
            29 => self.ctrl_l = is_down,
            97 => self.ctrl_r = is_down,
            56 => self.alt_l = is_down,
            100 => self.alt_r = is_down,
            42 => self.shift_l = is_down,
            54 => self.shift_r = is_down,
            125 => self.win_l = is_down,
            126 => self.win_r = is_down,
            58 => {
                if is_down && !is_repeat {
                    self.caps_lock = !self.caps_lock;
                }
            }
            _ => return false,
        }
        true
    }
}

fn load_key_table(conn: &RustConnection) -> (u8, Vec<u32>, usize) {
    let setup = conn.setup();
    let min_kc = setup.min_keycode;
    let count = setup.max_keycode.saturating_sub(min_kc).saturating_add(1);
    if let Ok(cookie) = conn.get_keyboard_mapping(min_kc, count) {
        if let Ok(reply) = cookie.reply() {
            let per = reply.keysyms_per_keycode as usize;
            return (min_kc, reply.keysyms, per);
        }
    }
    (min_kc, Vec::new(), 0)
}

fn resolve_x11_keysym(min_kc: u8, table: &[u32], per: usize, keycode: u8, shift: bool) -> u32 {
    if per == 0 || keycode < min_kc {
        return 0;
    }
    let idx = (keycode - min_kc) as usize;
    let base = idx * per;
    if base >= table.len() {
        return 0;
    }
    if shift && per > 1 && base + 1 < table.len() && table[base + 1] != 0 {
        table[base + 1]
    } else {
        table[base]
    }
}

fn keysym_to_ascii_char(ks: u32, caps_lock: bool) -> Option<char> {
    if !(0x0020..=0x007E).contains(&ks) {
        return None;
    }
    let c = char::from_u32(ks)?;
    if caps_lock && c.is_ascii_alphabetic() {
        Some(if c.is_ascii_lowercase() {
            c.to_ascii_uppercase()
        } else {
            c.to_ascii_lowercase()
        })
    } else {
        Some(c)
    }
}

fn read_active_win_cached(conn: &RustConnection, root: Window, active_atom: u32) -> u64 {
    if active_atom == 0 {
        return 0;
    }
    conn.get_property(false, root, active_atom, AtomEnum::WINDOW, 0, 1)
        .ok()
        .and_then(|c| c.reply().ok())
        .and_then(|r| r.value32().and_then(|mut it| it.next()))
        .unwrap_or(0) as u64
}

fn is_win_fullscreen_cached(
    conn: &RustConnection,
    win: u64,
    wm_state_atom: u32,
    fs_atom: u32,
) -> bool {
    if win == 0 || wm_state_atom == 0 || fs_atom == 0 {
        return false;
    }
    let Ok(sc) = conn.get_property(false, win as Window, wm_state_atom, AtomEnum::ATOM, 0, 32)
    else {
        return false;
    };
    let Ok(sr) = sc.reply() else {
        return false;
    };
    sr.value32().is_some_and(|mut it| it.any(|a| a == fs_atom))
}

fn dnd_blocks_wake(
    x11_fs: Option<(&RustConnection, u64, u32, u32)>,
    cfg: &InputHookConfig,
) -> bool {
    if cfg.is_manual_dnd_mode {
        return true;
    }
    if cfg.enable_fullscreen_dnd {
        if let Some((c, win, state_atom, fs_atom)) = x11_fs {
            if is_win_fullscreen_cached(c, win, state_atom, fs_atom) {
                return true;
            }
        }
    }
    false
}

fn apply_xi_mask(conn: &RustConnection, root: Window, want_motion: bool) -> bool {
    let mut raw_mask: u32 = u32::from(xinput::XIEventMask::RAW_KEY_PRESS)
        | u32::from(xinput::XIEventMask::RAW_KEY_RELEASE)
        | u32::from(xinput::XIEventMask::RAW_BUTTON_PRESS)
        | u32::from(xinput::XIEventMask::RAW_BUTTON_RELEASE);
    if want_motion {
        raw_mask |= u32::from(xinput::XIEventMask::RAW_MOTION);
    }
    // deviceid = 1 is XIAllMasterDevices (avoids duplicate master+slave events!)
    let masks = [xinput::EventMask {
        deviceid: 1u16,
        mask: vec![xinput::XIEventMask::from(raw_mask)],
    }];
    let ok = xinput::xi_select_events(conn, root, &masks)
        .ok()
        .and_then(|c| c.check().ok())
        .is_some();
    let _ = conn.flush();
    ok
}

/// Starts the X11 XInput2 passive raw-input observer (`XIAllMasterDevices = 1`).
pub fn start_x11_input_hook(
    initial: InputHookConfig,
    initial_visible: bool,
) -> Option<LinuxInputHookHandle> {
    let stop = Arc::new(AtomicBool::new(false));
    let config = Arc::new(RwLock::new(Arc::new(initial)));
    let copybox_visible = Arc::new(AtomicBool::new(initial_visible));
    let (tx, rx) = mpsc::channel();

    let stop_t = Arc::clone(&stop);
    let cfg_t = Arc::clone(&config);
    let vis_t = Arc::clone(&copybox_visible);
    let spawn = std::thread::Builder::new()
        .name("copybox-x11-hooks".to_string())
        .spawn(move || {
            let Ok((conn, screen_num)) = x11rb::connect(None) else {
                return;
            };
            let has_xi = conn
                .extension_information(xinput::X11_EXTENSION_NAME)
                .ok()
                .flatten()
                .is_some();
            if !has_xi {
                return;
            }
            if xinput::xi_query_version(&conn, 2, 0)
                .ok()
                .and_then(|c| c.reply().ok())
                .is_none()
            {
                return;
            }
            let root = conn.setup().roots[screen_num].root;
            let active_atom = intern_atom(&conn, "_NET_ACTIVE_WINDOW").unwrap_or(0);
            let wm_state_atom = intern_atom(&conn, "_NET_WM_STATE").unwrap_or(0);
            let fs_atom = intern_atom(&conn, "_NET_WM_STATE_FULLSCREEN").unwrap_or(0);

            // Track _NET_ACTIVE_WINDOW via PropertyNotify so key hot-path needs 0 X11 RTTs.
            let _ = conn.change_window_attributes(
                root,
                &x11rb::protocol::xproto::ChangeWindowAttributesAux::new()
                    .event_mask(EventMask::PROPERTY_CHANGE),
            );
            let mut cached_active_win = read_active_win_cached(&conn, root, active_atom);

            let mut motion_subscribed = false;
            if !apply_xi_mask(&conn, root, motion_subscribed) {
                return;
            }

            let (mut min_kc, mut key_table, mut keysyms_per_kc) = load_key_table(&conn);
            let mut dt_state = LinuxDoubleTapState::new();
            let mut mw_state = LinuxMouseWakeState::new();
            let mut exp_buf = TextExpanderBuffer::new();
            let mut mods = ModifierTracker::default();
            if let Ok(cookie) = conn.query_pointer(root) {
                if let Ok(pr) = cookie.reply() {
                    let m: u16 = pr.mask.into();
                    mods.caps_lock = (m & X11_MOD_LOCK) != 0;
                }
            }

            let fd = conn.stream().as_raw_fd();
            while !stop_t.load(Ordering::Relaxed) {
                let cfg = match cfg_t.read() {
                    Ok(g) => Arc::clone(&g),
                    Err(_) => continue,
                };
                let want_motion = cfg.mouse_wake_mode.is_enabled();
                if want_motion != motion_subscribed {
                    let _ = apply_xi_mask(&conn, root, want_motion);
                    motion_subscribed = want_motion;
                }
                let poll_ms = if mw_state.is_tracking_motion() {
                    20
                } else if cfg.any_enabled() {
                    100
                } else {
                    300
                };
                let mut pfd = libc::pollfd {
                    fd,
                    events: libc::POLLIN,
                    revents: 0,
                };
                unsafe {
                    let _ = libc::poll(&mut pfd, 1, poll_ms);
                }
                if stop_t.load(Ordering::Relaxed) {
                    break;
                }
                if (pfd.revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL)) != 0 {
                    return;
                }

                let vis = vis_t.load(Ordering::Relaxed);
                let t_ms = now_ms();
                if cfg.any_enabled()
                    && !is_suppressed_now()
                    && mw_state.poll_hold_timeout(cfg.mouse_wake_mode, cfg.mouse_wake_hold_ms, t_ms)
                    && !dnd_blocks_wake(
                        Some((&conn, cached_active_win, wm_state_atom, fs_atom)),
                        &cfg,
                    )
                {
                    let _ = tx.send(LinuxInputHookEvent::MouseWakeToggle);
                }

                let mut pending_motion = false;
                loop {
                    let ev = match conn.poll_for_event() {
                        Ok(Some(e)) => e,
                        Ok(None) => break,
                        Err(_) => return,
                    };
                    match ev {
                        Event::MappingNotify(_) => {
                            let (m, tbl, p) = load_key_table(&conn);
                            min_kc = m;
                            key_table = tbl;
                            keysyms_per_kc = p;
                        }
                        Event::PropertyNotify(pn) if pn.window == root && pn.atom == active_atom => {
                            cached_active_win = read_active_win_cached(&conn, root, active_atom);
                            // Re-sync CapsLock on window switch to prevent drift after grabs/locks
                            if let Ok(cookie) = conn.query_pointer(root) {
                                if let Ok(pr) = cookie.reply() {
                                    let m: u16 = pr.mask.into();
                                    mods.caps_lock = (m & X11_MOD_LOCK) != 0;
                                }
                            }
                        }
                        Event::XinputRawKeyPress(rk) => {
                            let kc = (rk.detail & 0xFF) as u8;
                            let is_repeat = (u32::from(rk.flags)
                                & u32::from(xinput::KeyEventFlags::KEY_REPEAT))
                                != 0;
                            // Always resolve modifiers against column 0 (unshifted) to avoid Alt+Shift->Meta_L stuck bug!
                            let base_ks = resolve_x11_keysym(min_kc, &key_table, keysyms_per_kc, kc, false);
                            let is_mod_key = mods.update_x11_keysym(base_ks, true, is_repeat);
                            if is_suppressed_now() || !cfg.any_enabled() {
                                continue;
                            }
                            if !is_repeat && !is_mod_key {
                                mw_state.on_key_activity();
                            }
                            let vk = keysym_to_vk(base_ks).unwrap_or(0);
                            if vk == 0 && !is_mod_key {
                                dt_state.on_unmapped_key_down();
                                exp_buf.clear();
                                continue;
                            }
                            if cfg.double_tap_mode.is_enabled() && vk != 0 {
                                if let Some(hit) = dt_state.feed_key(
                                    cfg.double_tap_mode,
                                    cfg.double_tap_interval_ms,
                                    cfg.vv_auto_erase_char,
                                    true,
                                    is_repeat,
                                    vk,
                                    mods.ctrl(),
                                    mods.alt(),
                                    mods.shift(),
                                    mods.win(),
                                    mods.caps_lock,
                                    cached_active_win,
                                    vis,
                                    now_ms(),
                                ) {
                                    if !dnd_blocks_wake(
                                        Some((&conn, cached_active_win, wm_state_atom, fs_atom)),
                                        &cfg,
                                    ) {
                                        let _ = tx.send(hit);
                                    }
                                }
                            }
                            if cfg.enable_text_expander
                                && !vis
                                && !cfg.text_expander_aliases.is_empty()
                                && !is_repeat
                            {
                                exp_buf.sync_foreground(cached_active_win as isize);
                                let ks_shift = resolve_x11_keysym(
                                    min_kc,
                                    &key_table,
                                    keysyms_per_kc,
                                    kc,
                                    mods.shift(),
                                );
                                // CapsLock flips ASCII letters only, never punctuation like `;`!
                                let ch = keysym_to_ascii_char(ks_shift, mods.caps_lock);
                                let ek = vk_to_expander_key(
                                    vk,
                                    ch,
                                    mods.ctrl(),
                                    mods.alt(),
                                    mods.win(),
                                );
                                if let Some(trig) = exp_buf.feed_key(
                                    ek,
                                    &cfg.text_expander_prefix,
                                    &cfg.text_expander_aliases,
                                ) {
                                    if !dnd_blocks_wake(
                                        Some((&conn, cached_active_win, wm_state_atom, fs_atom)),
                                        &cfg,
                                    ) {
                                        let _ = tx.send(LinuxInputHookEvent::TextExpand {
                                            snippet_id: trig.snippet_id,
                                            backspace_count: trig.backspace_count,
                                        });
                                    }
                                }
                            }
                        }
                        Event::XinputRawKeyRelease(rk) => {
                            let kc = (rk.detail & 0xFF) as u8;
                            let base_ks = resolve_x11_keysym(min_kc, &key_table, keysyms_per_kc, kc, false);
                            mods.update_x11_keysym(base_ks, false, false);
                            if is_suppressed_now() || !cfg.double_tap_mode.is_enabled() {
                                continue;
                            }
                            if let Some(vk) = keysym_to_vk(base_ks) {
                                let _ = dt_state.feed_key(
                                    cfg.double_tap_mode,
                                    cfg.double_tap_interval_ms,
                                    cfg.vv_auto_erase_char,
                                    false,
                                    false,
                                    vk,
                                    mods.ctrl(),
                                    mods.alt(),
                                    mods.shift(),
                                    mods.win(),
                                    mods.caps_lock,
                                    cached_active_win,
                                    vis,
                                    now_ms(),
                                );
                            }
                        }
                        Event::XinputRawButtonPress(rb) => {
                            if is_suppressed_now() {
                                continue;
                            }
                            dt_state.reset_on_pointer_click();
                            exp_buf.clear();
                            if cfg.mouse_wake_mode.is_enabled() {
                                if let Some(btn) = LinuxMouseButton::from_x11_button(rb.detail) {
                                    let (x, y) = query_pointer_pos(&conn, root)
                                        .map(|p| (p.x, p.y))
                                        .unwrap_or((0, 0));
                                    if mw_state.feed_button(
                                        cfg.mouse_wake_mode,
                                        cfg.mouse_wake_hold_ms,
                                        btn,
                                        true,
                                        x,
                                        y,
                                        mods.any_non_caps(),
                                        now_ms(),
                                    ) && !dnd_blocks_wake(
                                        Some((&conn, cached_active_win, wm_state_atom, fs_atom)),
                                        &cfg,
                                    ) {
                                        let _ = tx.send(LinuxInputHookEvent::MouseWakeToggle);
                                    }
                                }
                            }
                        }
                        Event::XinputRawButtonRelease(rb) => {
                            if is_suppressed_now() || !cfg.mouse_wake_mode.is_enabled() {
                                continue;
                            }
                            if let Some(btn) = LinuxMouseButton::from_x11_button(rb.detail) {
                                let (x, y) = if mw_state.is_tracking_motion() {
                                    query_pointer_pos(&conn, root)
                                        .map(|p| (p.x, p.y))
                                        .unwrap_or((0, 0))
                                } else {
                                    (0, 0)
                                };
                                let _ = mw_state.feed_button(
                                    cfg.mouse_wake_mode,
                                    cfg.mouse_wake_hold_ms,
                                    btn,
                                    false,
                                    x,
                                    y,
                                    false,
                                    now_ms(),
                                );
                            }
                        }
                        Event::XinputRawMotion(_) => {
                            if !is_suppressed_now()
                                && cfg.mouse_wake_mode.is_enabled()
                                && mw_state.is_tracking_motion()
                            {
                                pending_motion = true;
                            }
                        }
                        _ => {}
                    }
                }
                if pending_motion && mw_state.is_tracking_motion() {
                    if let Some(p) = query_pointer_pos(&conn, root) {
                        mw_state.feed_motion_abs(p.x, p.y, MOUSE_WAKE_DEFAULT_DEADZONE_PX);
                    }
                }
            }
        });

    if spawn.is_err() {
        return None;
    }
    Some(LinuxInputHookHandle {
        stop,
        config,
        copybox_visible,
        rx,
        backend: "xinput2",
    })
}

const EV_KEY: u16 = 0x01;
const EV_REL: u16 = 0x02;
const REL_X: u16 = 0x00;
const REL_Y: u16 = 0x01;
const KEY_A_CODE: usize = 30;
const BTN_MIDDLE_CODE: usize = 0x112;

fn eviocgbit_key_req(len: usize) -> libc::c_ulong {
    ((2u64 << 30) | ((len as u64) << 16) | (0x45u64 << 8) | 0x21u64) as libc::c_ulong
}

fn bit_is_set(buf: &[u8], bit: usize) -> bool {
    let idx = bit / 8;
    idx < buf.len() && (buf[idx] & (1u8 << (bit % 8))) != 0
}

fn open_evdev_devices() -> Vec<File> {
    let mut files = Vec::new();
    let Ok(entries) = fs::read_dir("/dev/input") else {
        return files;
    };
    for ent in entries.flatten() {
        let name = ent.file_name();
        let Some(ns) = name.to_str() else { continue };
        if !ns.starts_with("event") {
            continue;
        }
        let Ok(file) = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC)
            .open(ent.path())
        else {
            continue;
        };
        let mut key_bits = [0u8; 64];
        let rc = unsafe {
            libc::ioctl(
                file.as_raw_fd(),
                eviocgbit_key_req(key_bits.len()) as _,
                key_bits.as_mut_ptr(),
            )
        };
        if rc >= 0 && (bit_is_set(&key_bits, KEY_A_CODE) || bit_is_set(&key_bits, BTN_MIDDLE_CODE))
        {
            files.push(file);
        }
    }
    files
}

/// Read-only probe checking whether the current user can open at least one keyboard/mouse evdev device.
pub fn probe_evdev_readable() -> bool {
    !open_evdev_devices().is_empty()
}

/// Starts the optional pure-Rust evdev reader for Wayland sessions where the user joined the `input` group.
pub fn start_evdev_input_hook(
    initial: InputHookConfig,
    initial_visible: bool,
) -> Option<LinuxInputHookHandle> {
    let mut files = open_evdev_devices();
    if files.is_empty() {
        return None;
    }

    let stop = Arc::new(AtomicBool::new(false));
    let config = Arc::new(RwLock::new(Arc::new(initial)));
    let copybox_visible = Arc::new(AtomicBool::new(initial_visible));
    let (tx, rx) = mpsc::channel();

    let stop_t = Arc::clone(&stop);
    let cfg_t = Arc::clone(&config);
    let vis_t = Arc::clone(&copybox_visible);
    let spawn = std::thread::Builder::new()
        .name("copybox-evdev-hooks".to_string())
        .spawn(move || {
            let mut dt_state = LinuxDoubleTapState::new();
            let mut mw_state = LinuxMouseWakeState::new();
            let mut exp_buf = TextExpanderBuffer::new();
            let mut mods = ModifierTracker::default();
            let mut pfds: Vec<libc::pollfd> = Vec::with_capacity(files.len());
            let mut remove_indices: Vec<usize> = Vec::new();
            let ev_size = std::mem::size_of::<libc::input_event>();
            let mut raw_buf = vec![0u8; ev_size * 16];
            let mut last_rescan = Instant::now();

            while !stop_t.load(Ordering::Relaxed) {
                if files.is_empty() {
                    if last_rescan.elapsed() >= Duration::from_secs(3) {
                        files = open_evdev_devices();
                        last_rescan = Instant::now();
                    }
                    std::thread::sleep(Duration::from_millis(500));
                    continue;
                }

                let cfg = match cfg_t.read() {
                    Ok(g) => Arc::clone(&g),
                    Err(_) => continue,
                };
                let poll_ms = if mw_state.is_tracking_motion() {
                    20
                } else if cfg.any_enabled() {
                    100
                } else {
                    300
                };

                pfds.clear();
                for f in &files {
                    pfds.push(libc::pollfd {
                        fd: f.as_raw_fd(),
                        events: libc::POLLIN,
                        revents: 0,
                    });
                }
                unsafe {
                    let _ = libc::poll(pfds.as_mut_ptr(), pfds.len() as libc::nfds_t, poll_ms);
                }
                if stop_t.load(Ordering::Relaxed) {
                    break;
                }

                let vis = vis_t.load(Ordering::Relaxed);
                if cfg.any_enabled()
                    && !is_suppressed_now()
                    && mw_state.poll_hold_timeout(
                        cfg.mouse_wake_mode,
                        cfg.mouse_wake_hold_ms,
                        now_ms(),
                    )
                    && !dnd_blocks_wake(None, &cfg)
                {
                    let _ = tx.send(LinuxInputHookEvent::MouseWakeToggle);
                }

                remove_indices.clear();
                for (idx, file) in files.iter_mut().enumerate() {
                    let rev = pfds[idx].revents;
                    // Remove disconnected/errored evdev nodes immediately to prevent 100% CPU poll spin!
                    if (rev & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL)) != 0 {
                        remove_indices.push(idx);
                        continue;
                    }
                    if (rev & libc::POLLIN) == 0 {
                        continue;
                    }
                    let n = match file.read(&mut raw_buf) {
                        Ok(0) => {
                            remove_indices.push(idx);
                            continue;
                        }
                        Ok(n) => n,
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => continue,
                        Err(e) if e.raw_os_error() == Some(libc::ENODEV) => {
                            remove_indices.push(idx);
                            continue;
                        }
                        Err(_) => continue,
                    };
                    let mut off = 0usize;
                    while off + ev_size <= n {
                        let ev: libc::input_event = unsafe {
                            std::ptr::read_unaligned(
                                raw_buf[off..].as_ptr() as *const libc::input_event
                            )
                        };
                        off += ev_size;
                        let suppressed = is_suppressed_now();

                        if ev.type_ == EV_REL {
                            if !suppressed && cfg.mouse_wake_mode.is_enabled() {
                                match ev.code {
                                    REL_X => mw_state.feed_motion_rel(
                                        ev.value,
                                        0,
                                        MOUSE_WAKE_DEFAULT_DEADZONE_PX,
                                    ),
                                    REL_Y => mw_state.feed_motion_rel(
                                        0,
                                        ev.value,
                                        MOUSE_WAKE_DEFAULT_DEADZONE_PX,
                                    ),
                                    _ => {}
                                }
                            }
                            continue;
                        }
                        if ev.type_ != EV_KEY {
                            continue;
                        }

                        if (0x110..=0x117).contains(&ev.code) {
                            if suppressed {
                                continue;
                            }
                            let is_down = ev.value == 1;
                            if is_down {
                                dt_state.reset_on_pointer_click();
                                exp_buf.clear();
                            }
                            if cfg.mouse_wake_mode.is_enabled() && ev.value != 2 {
                                if let Some(btn) = LinuxMouseButton::from_evdev_code(ev.code) {
                                    if mw_state.feed_button(
                                        cfg.mouse_wake_mode,
                                        cfg.mouse_wake_hold_ms,
                                        btn,
                                        is_down,
                                        0,
                                        0,
                                        mods.any_non_caps(),
                                        now_ms(),
                                    ) && !dnd_blocks_wake(None, &cfg)
                                    {
                                        let _ = tx.send(LinuxInputHookEvent::MouseWakeToggle);
                                    }
                                }
                            }
                            continue;
                        }

                        let is_down = ev.value == 1 || ev.value == 2;
                        let is_repeat = ev.value == 2;
                        let is_mod_key = mods.update_evdev_code(ev.code, is_down, is_repeat);
                        if suppressed || !cfg.any_enabled() {
                            continue;
                        }
                        if is_down && !is_repeat && !is_mod_key {
                            mw_state.on_key_activity();
                        }
                        let (vk_opt, ch) =
                            evdev_code_to_vk_and_char(ev.code, mods.shift(), mods.caps_lock);
                        let Some(vk) = vk_opt else {
                            if is_down && !is_mod_key {
                                dt_state.on_unmapped_key_down();
                                exp_buf.clear();
                            }
                            continue;
                        };
                        if cfg.double_tap_mode.is_enabled() {
                            if let Some(hit) = dt_state.feed_key(
                                cfg.double_tap_mode,
                                cfg.double_tap_interval_ms,
                                cfg.vv_auto_erase_char,
                                is_down,
                                is_repeat,
                                vk,
                                mods.ctrl(),
                                mods.alt(),
                                mods.shift(),
                                mods.win(),
                                mods.caps_lock,
                                0,
                                vis,
                                now_ms(),
                            ) {
                                if !dnd_blocks_wake(None, &cfg) {
                                    let _ = tx.send(hit);
                                }
                            }
                        }
                        if is_down
                            && !is_repeat
                            && cfg.enable_text_expander
                            && !vis
                            && !cfg.text_expander_aliases.is_empty()
                        {
                            let ek =
                                vk_to_expander_key(vk, ch, mods.ctrl(), mods.alt(), mods.win());
                            if let Some(trig) = exp_buf.feed_key(
                                ek,
                                &cfg.text_expander_prefix,
                                &cfg.text_expander_aliases,
                            ) {
                                if !dnd_blocks_wake(None, &cfg) {
                                    let _ = tx.send(LinuxInputHookEvent::TextExpand {
                                        snippet_id: trig.snippet_id,
                                        backspace_count: trig.backspace_count,
                                    });
                                }
                            }
                        }
                    }
                }
                for &idx in remove_indices.iter().rev() {
                    files.swap_remove(idx);
                }
            }
        });

    if spawn.is_err() {
        return None;
    }
    Some(LinuxInputHookHandle {
        stop,
        config,
        copybox_visible,
        rx,
        backend: "evdev",
    })
}
