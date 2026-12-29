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
use x11rb::protocol::xproto::ConnectionExt;
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;

use crate::input_hooks::{
    evdev_code_to_vk_and_char, vk_to_expander_key, LinuxDoubleTapState, LinuxInputHookEvent,
    LinuxMouseButton, LinuxMouseWakeState, MOUSE_WAKE_DEFAULT_DEADZONE_PX,
};
use crate::keymap::keysym_to_vk;
use crate::x11_window_info::{get_active_window_id, is_foreground_window_fullscreen, query_pointer_pos};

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
    pub copybox_visible: bool,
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
            copybox_visible: false,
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
    pub config: Arc<RwLock<InputHookConfig>>,
    pub rx: mpsc::Receiver<LinuxInputHookEvent>,
    pub backend: &'static str,
}

impl Drop for LinuxInputHookHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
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

fn keysym_to_ascii_char(ks: u32) -> Option<char> {
    if (0x0020..=0x007E).contains(&ks) {
        char::from_u32(ks)
    } else {
        None
    }
}

fn dnd_blocks_wake(conn: Option<(&RustConnection, u32)>, cfg: &InputHookConfig) -> bool {
    if cfg.is_manual_dnd_mode {
        return true;
    }
    if cfg.enable_fullscreen_dnd {
        if let Some((c, root)) = conn {
            if is_foreground_window_fullscreen(c, root) {
                return true;
            }
        }
    }
    false
}

/// Starts the X11 XInput2 passive raw-input observer (`XIAllMasterDevices = 1`).
pub fn start_x11_input_hook(initial: InputHookConfig) -> Option<LinuxInputHookHandle> {
    let stop = Arc::new(AtomicBool::new(false));
    let config = Arc::new(RwLock::new(initial));
    let (tx, rx) = mpsc::channel();

    let stop_t = Arc::clone(&stop);
    let cfg_t = Arc::clone(&config);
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
            let raw_mask: u32 = u32::from(xinput::XIEventMask::RAW_KEY_PRESS)
                | u32::from(xinput::XIEventMask::RAW_KEY_RELEASE)
                | u32::from(xinput::XIEventMask::RAW_BUTTON_PRESS)
                | u32::from(xinput::XIEventMask::RAW_BUTTON_RELEASE)
                | u32::from(xinput::XIEventMask::RAW_MOTION);
            // deviceid = 1 is XIAllMasterDevices (avoids duplicate master+slave events!)
            let masks = [xinput::EventMask {
                deviceid: 1u16,
                mask: vec![xinput::XIEventMask::from(raw_mask)],
            }];
            if xinput::xi_select_events(&conn, root, &masks)
                .ok()
                .and_then(|c| c.check().ok())
                .is_none()
            {
                return;
            }
            let _ = conn.flush();

            let (mut min_kc, mut key_table, mut keysyms_per_kc) = load_key_table(&conn);
            let mut dt_state = LinuxDoubleTapState::new();
            let mut mw_state = LinuxMouseWakeState::new();
            let mut exp_buf = TextExpanderBuffer::new();

            let mut mod_ctrl = false;
            let mut mod_alt = false;
            let mut mod_shift = false;
            let mut mod_win = false;
            let mut caps_lock = false;

            let fd = conn.stream().as_raw_fd();
            while !stop_t.load(Ordering::Relaxed) {
                let mut pfd = libc::pollfd {
                    fd,
                    events: libc::POLLIN,
                    revents: 0,
                };
                unsafe {
                    let _ = libc::poll(&mut pfd, 1, 20);
                }
                if stop_t.load(Ordering::Relaxed) {
                    break;
                }

                let cfg = match cfg_t.read() {
                    Ok(g) => g.clone(),
                    Err(_) => continue,
                };
                let t_ms = now_ms();

                if cfg.any_enabled()
                    && !is_suppressed_now()
                    && mw_state.poll_hold_timeout(cfg.mouse_wake_mode, cfg.mouse_wake_hold_ms, t_ms)
                {
                    if !dnd_blocks_wake(Some((&conn, root)), &cfg) {
                        let _ = tx.send(LinuxInputHookEvent::MouseWakeToggle);
                    }
                }

                loop {
                    let ev = match conn.poll_for_event() {
                        Ok(Some(e)) => e,
                        Ok(None) => break,
                        Err(_) => return,
                    };
                    if let Event::MappingNotify(_) = ev {
                        let (m, tbl, p) = load_key_table(&conn);
                        min_kc = m;
                        key_table = tbl;
                        keysyms_per_kc = p;
                        continue;
                    }
                    let suppressed = is_suppressed_now();
                    if !cfg.any_enabled() && !matches!(ev, Event::XinputRawKeyPress(_) | Event::XinputRawKeyRelease(_)) {
                        continue;
                    }
                    match ev {
                        Event::XinputRawKeyPress(rk) => {
                            let kc = (rk.detail & 0xFF) as u8;
                            let is_repeat = (u32::from(rk.flags)
                                & u32::from(xinput::KeyEventFlags::KEY_REPEAT))
                                != 0;
                            let ks = resolve_x11_keysym(min_kc, &key_table, keysyms_per_kc, kc, mod_shift);
                            match ks {
                                0xFFE3 | 0xFFE4 => mod_ctrl = true,
                                0xFFE9 | 0xFFEA => mod_alt = true,
                                0xFFE1 | 0xFFE2 => mod_shift = true,
                                0xFFEB | 0xFFEC => mod_win = true,
                                0xFFE5 if !is_repeat => caps_lock = !caps_lock,
                                _ => {}
                            }
                            if suppressed || !cfg.any_enabled() {
                                continue;
                            }
                            if !is_repeat {
                                mw_state.on_key_activity();
                            }
                            let vk = keysym_to_vk(ks).unwrap_or(0);
                            let fg_id = get_active_window_id(&conn, root);
                            if cfg.double_tap_mode.is_enabled() && vk != 0 {
                                if let Some(hit) = dt_state.feed_key(
                                    cfg.double_tap_mode,
                                    cfg.double_tap_interval_ms,
                                    cfg.vv_auto_erase_char,
                                    true,
                                    is_repeat,
                                    vk,
                                    mod_ctrl,
                                    mod_alt,
                                    mod_shift,
                                    mod_win,
                                    caps_lock,
                                    fg_id,
                                    cfg.copybox_visible,
                                    now_ms(),
                                ) {
                                    if !dnd_blocks_wake(Some((&conn, root)), &cfg) {
                                        let _ = tx.send(hit);
                                    }
                                }
                            }
                            if cfg.enable_text_expander
                                && !cfg.copybox_visible
                                && !cfg.text_expander_aliases.is_empty()
                                && !is_repeat
                            {
                                exp_buf.sync_foreground(fg_id as isize);
                                let ks_ch = resolve_x11_keysym(
                                    min_kc,
                                    &key_table,
                                    keysyms_per_kc,
                                    kc,
                                    mod_shift ^ caps_lock,
                                );
                                let ch = keysym_to_ascii_char(ks_ch);
                                let ek = vk_to_expander_key(vk, ch, mod_ctrl, mod_alt, mod_win);
                                if let Some(trig) = exp_buf.feed_key(
                                    ek,
                                    &cfg.text_expander_prefix,
                                    &cfg.text_expander_aliases,
                                ) {
                                    if !dnd_blocks_wake(Some((&conn, root)), &cfg) {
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
                            let ks = resolve_x11_keysym(min_kc, &key_table, keysyms_per_kc, kc, mod_shift);
                            match ks {
                                0xFFE3 | 0xFFE4 => mod_ctrl = false,
                                0xFFE9 | 0xFFEA => mod_alt = false,
                                0xFFE1 | 0xFFE2 => mod_shift = false,
                                0xFFEB | 0xFFEC => mod_win = false,
                                _ => {}
                            }
                            if suppressed || !cfg.double_tap_mode.is_enabled() {
                                continue;
                            }
                            if let Some(vk) = keysym_to_vk(ks) {
                                let fg_id = get_active_window_id(&conn, root);
                                let _ = dt_state.feed_key(
                                    cfg.double_tap_mode,
                                    cfg.double_tap_interval_ms,
                                    cfg.vv_auto_erase_char,
                                    false,
                                    false,
                                    vk,
                                    mod_ctrl,
                                    mod_alt,
                                    mod_shift,
                                    mod_win,
                                    caps_lock,
                                    fg_id,
                                    cfg.copybox_visible,
                                    now_ms(),
                                );
                            }
                        }
                        Event::XinputRawButtonPress(rb) => {
                            if suppressed {
                                continue;
                            }
                            dt_state.reset_on_pointer_click();
                            exp_buf.clear();
                            if cfg.mouse_wake_mode.is_enabled() {
                                if let Some(btn) = LinuxMouseButton::from_x11_button(rb.detail) {
                                    let (x, y) = query_pointer_pos(&conn, root)
                                        .map(|p| (p.x, p.y))
                                        .unwrap_or((0, 0));
                                    let any_key = mod_ctrl || mod_alt || mod_shift || mod_win;
                                    if mw_state.feed_button(
                                        cfg.mouse_wake_mode,
                                        cfg.mouse_wake_hold_ms,
                                        btn,
                                        true,
                                        x,
                                        y,
                                        any_key,
                                        now_ms(),
                                    ) && !dnd_blocks_wake(Some((&conn, root)), &cfg)
                                    {
                                        let _ = tx.send(LinuxInputHookEvent::MouseWakeToggle);
                                    }
                                }
                            }
                        }
                        Event::XinputRawButtonRelease(rb) => {
                            if suppressed || !cfg.mouse_wake_mode.is_enabled() {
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
                            if !suppressed
                                && cfg.mouse_wake_mode.is_enabled()
                                && mw_state.is_tracking_motion()
                            {
                                if let Some(p) = query_pointer_pos(&conn, root) {
                                    mw_state.feed_motion_abs(
                                        p.x,
                                        p.y,
                                        MOUSE_WAKE_DEFAULT_DEADZONE_PX,
                                    );
                                }
                            }
                        }
                        _ => {}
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
    // _IOC(_IOC_READ=2, 'E'=0x45, 0x20 + EV_KEY=0x21, len)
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
            .custom_flags(libc::O_NONBLOCK)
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

#[repr(C)]
#[derive(Clone, Copy)]
struct RawInputEvent {
    tv_sec: i64,
    tv_usec: i64,
    type_: u16,
    code: u16,
    value: i32,
}

/// Starts the optional pure-Rust evdev reader for Wayland sessions where the user joined the `input` group.
pub fn start_evdev_input_hook(initial: InputHookConfig) -> Option<LinuxInputHookHandle> {
    let mut files = open_evdev_devices();
    if files.is_empty() {
        return None;
    }

    let stop = Arc::new(AtomicBool::new(false));
    let config = Arc::new(RwLock::new(initial));
    let (tx, rx) = mpsc::channel();

    let stop_t = Arc::clone(&stop);
    let cfg_t = Arc::clone(&config);
    let spawn = std::thread::Builder::new()
        .name("copybox-evdev-hooks".to_string())
        .spawn(move || {
            let mut dt_state = LinuxDoubleTapState::new();
            let mut mw_state = LinuxMouseWakeState::new();
            let mut exp_buf = TextExpanderBuffer::new();

            let mut mod_ctrl = false;
            let mut mod_alt = false;
            let mut mod_shift = false;
            let mut mod_win = false;
            let mut caps_lock = false;
            let ev_size = std::mem::size_of::<RawInputEvent>();
            let mut raw_buf = [0u8; 24 * 16];

            while !stop_t.load(Ordering::Relaxed) {
                let mut pfds: Vec<libc::pollfd> = files
                    .iter()
                    .map(|f| libc::pollfd {
                        fd: f.as_raw_fd(),
                        events: libc::POLLIN,
                        revents: 0,
                    })
                    .collect();
                unsafe {
                    let _ = libc::poll(pfds.as_mut_ptr(), pfds.len() as libc::nfds_t, 20);
                }
                if stop_t.load(Ordering::Relaxed) {
                    break;
                }
                let cfg = match cfg_t.read() {
                    Ok(g) => g.clone(),
                    Err(_) => continue,
                };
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

                for (idx, file) in files.iter_mut().enumerate() {
                    if (pfds[idx].revents & libc::POLLIN) == 0 {
                        continue;
                    }
                    let Ok(n) = file.read(&mut raw_buf) else {
                        continue;
                    };
                    let mut off = 0usize;
                    while off + ev_size <= n {
                        let ev: RawInputEvent = unsafe {
                            std::ptr::read_unaligned(raw_buf[off..].as_ptr() as *const RawInputEvent)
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

                        // Mouse buttons (BTN_LEFT=0x110, BTN_RIGHT=0x111, BTN_MIDDLE=0x112, SIDE=0x113, EXTRA=0x114)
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
                                    let any_key = mod_ctrl || mod_alt || mod_shift || mod_win;
                                    if mw_state.feed_button(
                                        cfg.mouse_wake_mode,
                                        cfg.mouse_wake_hold_ms,
                                        btn,
                                        is_down,
                                        0,
                                        0,
                                        any_key,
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
                        match ev.code {
                            29 | 97 => mod_ctrl = is_down,
                            56 | 100 => mod_alt = is_down,
                            42 | 54 => mod_shift = is_down,
                            125 | 126 => mod_win = is_down,
                            58 if ev.value == 1 => caps_lock = !caps_lock,
                            _ => {}
                        }
                        if suppressed || !cfg.any_enabled() {
                            continue;
                        }
                        if is_down && !is_repeat {
                            mw_state.on_key_activity();
                        }
                        let (vk_opt, ch) = evdev_code_to_vk_and_char(ev.code, mod_shift, caps_lock);
                        let Some(vk) = vk_opt else { continue };
                        if cfg.double_tap_mode.is_enabled() {
                            if let Some(hit) = dt_state.feed_key(
                                cfg.double_tap_mode,
                                cfg.double_tap_interval_ms,
                                cfg.vv_auto_erase_char,
                                is_down,
                                is_repeat,
                                vk,
                                mod_ctrl,
                                mod_alt,
                                mod_shift,
                                mod_win,
                                caps_lock,
                                0,
                                cfg.copybox_visible,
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
                            && !cfg.copybox_visible
                            && !cfg.text_expander_aliases.is_empty()
                        {
                            let ek = vk_to_expander_key(vk, ch, mod_ctrl, mod_alt, mod_win);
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
                let _ = Duration::from_millis(0);
            }
        });

    if spawn.is_err() {
        return None;
    }
    Some(LinuxInputHookHandle {
        stop,
        config,
        rx,
        backend: "evdev",
    })
}
