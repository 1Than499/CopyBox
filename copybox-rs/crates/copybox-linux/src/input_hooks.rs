//! Pure-Rust cross-platform state machines for Linux global input hooks:
//! double-tap key wake (`V+V`, `Ctrl×2`, `Alt×2`), mouse hold/double wake,
//! and `TextExpanderBuffer` key classification (including evdev `KEY_*` mapping).

use copybox_core::expander::ExpanderKey;
use copybox_core::models::{DoubleTapWakeMode, MouseWakeMode};

pub const MOUSE_WAKE_DEFAULT_DEADZONE_PX: i32 = 12;
pub const MOUSE_WAKE_DOUBLE_WINDOW_MS: u64 = 320;
pub const MOUSE_WAKE_DOUBLE_MAX_DOWN_MS: u64 = 240;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinuxInputHookEvent {
    /// Double-tap hotkey triggered. When `vv_erase_backspaces > 0`, Linux passive observers
    /// did not swallow the typed `vv`, so callers should erase that many leading chars before paste.
    DoubleTapWake { vv_erase_backspaces: u8 },
    /// Mouse hold / double-click quick wake triggered.
    MouseWakeToggle,
    /// Global text expander alias matched `<prefix><alias><space>`.
    TextExpand {
        snippet_id: i64,
        backspace_count: usize,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinuxMouseButton {
    Middle,
    X1,
    X2,
}

impl LinuxMouseButton {
    pub const fn from_x11_button(detail: u32) -> Option<Self> {
        match detail {
            2 => Some(Self::Middle),
            8 => Some(Self::X1),
            9 => Some(Self::X2),
            _ => None,
        }
    }

    pub const fn from_evdev_code(code: u16) -> Option<Self> {
        match code {
            0x112 => Some(Self::Middle), // BTN_MIDDLE
            0x113 => Some(Self::X1),     // BTN_SIDE
            0x114 => Some(Self::X2),     // BTN_EXTRA
            _ => None,
        }
    }

    pub const fn target_for_mode(mode: MouseWakeMode) -> Option<Self> {
        match mode {
            MouseWakeMode::MiddleHold | MouseWakeMode::MiddleDouble => Some(Self::Middle),
            MouseWakeMode::XButton1Hold => Some(Self::X1),
            MouseWakeMode::XButton2Hold => Some(Self::X2),
            MouseWakeMode::Off => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DoubleTapStage {
    Idle,
    FirstDown { down_ms: u64, fg_id: u64 },
    WaitingSecond { up_ms: u64, fg_id: u64 },
}

#[derive(Debug)]
pub struct LinuxDoubleTapState {
    stage: DoubleTapStage,
    prev_was_word_char: bool,
    last_word_ms: u64,
    last_fg_id: u64,
}

impl Default for LinuxDoubleTapState {
    fn default() -> Self {
        Self::new()
    }
}

impl LinuxDoubleTapState {
    const MAX_TAP_HOLD_MS: u64 = 380;
    const WORD_BOUNDARY_MS: u64 = 600;

    pub const fn new() -> Self {
        Self {
            stage: DoubleTapStage::Idle,
            prev_was_word_char: false,
            last_word_ms: 0,
            last_fg_id: 0,
        }
    }

    pub fn reset(&mut self) {
        self.stage = DoubleTapStage::Idle;
        self.prev_was_word_char = false;
        self.last_word_ms = 0;
    }

    pub fn reset_on_pointer_click(&mut self) {
        self.reset();
    }

    /// Resets pending double-tap state when an unmapped non-modifier key (e.g. F-keys, non-Latin)
    /// is pressed so chords like `Alt+F4` never falsely trigger `DoubleAlt`.
    pub fn on_unmapped_key_down(&mut self) {
        self.stage = DoubleTapStage::Idle;
        self.prev_was_word_char = false;
    }

    fn is_word_char_vk(vk: u32) -> bool {
        (b'A' as u32..=b'Z' as u32).contains(&vk) || vk == 0xBD
    }

    fn is_modifier_only_vk(vk: u32) -> bool {
        matches!(vk, 0x10 | 0x11 | 0x12 | 0x5B | 0x5C | 0xA0..=0xA5)
    }

    fn is_ctrl_vk(vk: u32) -> bool {
        matches!(vk, 0x11 | 0xA2 | 0xA3)
    }

    fn is_alt_vk(vk: u32) -> bool {
        matches!(vk, 0x12 | 0xA4 | 0xA5)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn feed_key(
        &mut self,
        mode: DoubleTapWakeMode,
        interval_ms: u32,
        vv_auto_erase_char: bool,
        is_down: bool,
        is_repeat: bool,
        vk: u32,
        ctrl: bool,
        alt: bool,
        shift: bool,
        win: bool,
        caps_lock: bool,
        fg_id: u64,
        copybox_visible: bool,
        now_ms: u64,
    ) -> Option<LinuxInputHookEvent> {
        if fg_id != self.last_fg_id {
            self.reset();
            self.last_fg_id = fg_id;
        }
        let interval = interval_ms.clamp(150, 550) as u64;
        match mode {
            DoubleTapWakeMode::Off => {
                self.reset();
                None
            }
            DoubleTapWakeMode::DoubleV => self.feed_double_v(
                interval,
                vv_auto_erase_char,
                is_down,
                is_repeat,
                vk,
                ctrl,
                alt,
                shift,
                win,
                caps_lock,
                fg_id,
                copybox_visible,
                now_ms,
            ),
            DoubleTapWakeMode::DoubleCtrl => self.feed_double_modifier(
                interval,
                is_down,
                is_repeat,
                Self::is_ctrl_vk(vk),
                alt || shift || win,
                fg_id,
                now_ms,
            ),
            DoubleTapWakeMode::DoubleAlt => self.feed_double_modifier(
                interval,
                is_down,
                is_repeat,
                Self::is_alt_vk(vk),
                ctrl || shift || win,
                fg_id,
                now_ms,
            ),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn feed_double_v(
        &mut self,
        interval_ms: u64,
        vv_auto_erase_char: bool,
        is_down: bool,
        is_repeat: bool,
        vk: u32,
        ctrl: bool,
        alt: bool,
        shift: bool,
        win: bool,
        caps_lock: bool,
        fg_id: u64,
        copybox_visible: bool,
        now_ms: u64,
    ) -> Option<LinuxInputHookEvent> {
        if copybox_visible {
            self.stage = DoubleTapStage::Idle;
            self.prev_was_word_char = false;
            return None;
        }
        let any_mod = ctrl || alt || shift || win;
        if vk == b'V' as u32 {
            if is_down {
                if is_repeat {
                    self.stage = DoubleTapStage::Idle;
                    self.prev_was_word_char = true;
                    self.last_word_ms = now_ms;
                    return None;
                }
                if any_mod || caps_lock {
                    self.stage = DoubleTapStage::Idle;
                    if (shift || caps_lock) && !ctrl && !alt && !win {
                        self.prev_was_word_char = true;
                        self.last_word_ms = now_ms;
                    } else {
                        self.prev_was_word_char = false;
                    }
                    return None;
                }
                match self.stage {
                    DoubleTapStage::Idle => {
                        let in_word = self.prev_was_word_char
                            && now_ms.saturating_sub(self.last_word_ms) < Self::WORD_BOUNDARY_MS;
                        if in_word {
                            self.prev_was_word_char = true;
                            self.last_word_ms = now_ms;
                        } else {
                            self.stage = DoubleTapStage::FirstDown {
                                down_ms: now_ms,
                                fg_id,
                            };
                        }
                    }
                    DoubleTapStage::FirstDown { .. } => {
                        // Hardware auto-repeat of held 'V' must never trigger double-tap.
                        self.stage = DoubleTapStage::Idle;
                        self.prev_was_word_char = true;
                        self.last_word_ms = now_ms;
                    }
                    DoubleTapStage::WaitingSecond {
                        up_ms,
                        fg_id: saved_fg,
                    } => {
                        let gap = now_ms.saturating_sub(up_ms);
                        if fg_id == saved_fg && gap <= interval_ms {
                            self.stage = DoubleTapStage::Idle;
                            self.prev_was_word_char = false;
                            return Some(LinuxInputHookEvent::DoubleTapWake {
                                vv_erase_backspaces: if vv_auto_erase_char { 2 } else { 0 },
                            });
                        } else if gap >= Self::WORD_BOUNDARY_MS {
                            self.stage = DoubleTapStage::FirstDown {
                                down_ms: now_ms,
                                fg_id,
                            };
                        } else {
                            self.stage = DoubleTapStage::Idle;
                            self.prev_was_word_char = true;
                            self.last_word_ms = now_ms;
                        }
                    }
                }
            } else if let DoubleTapStage::FirstDown {
                down_ms,
                fg_id: saved_fg,
            } = self.stage
            {
                if !any_mod
                    && !caps_lock
                    && fg_id == saved_fg
                    && now_ms.saturating_sub(down_ms) <= Self::MAX_TAP_HOLD_MS
                {
                    self.stage = DoubleTapStage::WaitingSecond {
                        up_ms: now_ms,
                        fg_id,
                    };
                } else {
                    self.stage = DoubleTapStage::Idle;
                    self.prev_was_word_char = true;
                    self.last_word_ms = now_ms;
                }
            }
            return None;
        }

        if is_down {
            self.stage = DoubleTapStage::Idle;
            if Self::is_modifier_only_vk(vk) {
                // Standalone modifier press does not enter word context.
            } else if ctrl || alt || win {
                self.prev_was_word_char = false;
            } else if Self::is_word_char_vk(vk) {
                self.prev_was_word_char = true;
                self.last_word_ms = now_ms;
            } else {
                // Digits (IME candidate commit), Space, Enter, Tab, punctuation -> clean boundary.
                self.prev_was_word_char = false;
            }
        }
        None
    }

    #[allow(clippy::too_many_arguments)]
    fn feed_double_modifier(
        &mut self,
        interval_ms: u64,
        is_down: bool,
        is_repeat: bool,
        is_target_mod: bool,
        other_mod_down: bool,
        fg_id: u64,
        now_ms: u64,
    ) -> Option<LinuxInputHookEvent> {
        if !is_target_mod {
            if is_down {
                self.stage = DoubleTapStage::Idle;
            }
            return None;
        }
        if other_mod_down {
            self.stage = DoubleTapStage::Idle;
            return None;
        }
        if is_down {
            if is_repeat {
                return None;
            }
            match self.stage {
                DoubleTapStage::Idle => {
                    self.stage = DoubleTapStage::FirstDown {
                        down_ms: now_ms,
                        fg_id,
                    };
                }
                DoubleTapStage::FirstDown { .. } => {}
                DoubleTapStage::WaitingSecond {
                    up_ms,
                    fg_id: saved_fg,
                } => {
                    if fg_id == saved_fg && now_ms.saturating_sub(up_ms) <= interval_ms {
                        self.stage = DoubleTapStage::Idle;
                        return Some(LinuxInputHookEvent::DoubleTapWake {
                            vv_erase_backspaces: 0,
                        });
                    }
                    self.stage = DoubleTapStage::FirstDown {
                        down_ms: now_ms,
                        fg_id,
                    };
                }
            }
        } else if let DoubleTapStage::FirstDown {
            down_ms,
            fg_id: saved_fg,
        } = self.stage
        {
            if fg_id == saved_fg && now_ms.saturating_sub(down_ms) <= Self::MAX_TAP_HOLD_MS {
                self.stage = DoubleTapStage::WaitingSecond {
                    up_ms: now_ms,
                    fg_id,
                };
            } else {
                self.stage = DoubleTapStage::Idle;
            }
        }
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MouseWakeStage {
    Idle,
    HoldPending {
        button: LinuxMouseButton,
        down_ms: u64,
        down_x: i32,
        down_y: i32,
        acc_dx: i32,
        acc_dy: i32,
    },
    HoldTriggered {
        button: LinuxMouseButton,
        armed_at_ms: u64,
    },
    DoubleFirstDown {
        down_ms: u64,
        down_x: i32,
        down_y: i32,
        acc_dx: i32,
        acc_dy: i32,
    },
    DoubleWaitSecond {
        up_ms: u64,
        up_x: i32,
        up_y: i32,
        acc_dx: i32,
        acc_dy: i32,
    },
}

#[derive(Debug)]
pub struct LinuxMouseWakeState {
    stage: MouseWakeStage,
}

impl Default for LinuxMouseWakeState {
    fn default() -> Self {
        Self::new()
    }
}

impl LinuxMouseWakeState {
    pub const fn new() -> Self {
        Self {
            stage: MouseWakeStage::Idle,
        }
    }

    pub fn reset(&mut self) {
        self.stage = MouseWakeStage::Idle;
    }

    pub fn is_tracking_motion(&self) -> bool {
        matches!(
            self.stage,
            MouseWakeStage::HoldPending { .. }
                | MouseWakeStage::DoubleFirstDown { .. }
                | MouseWakeStage::DoubleWaitSecond { .. }
        )
    }

    fn expire_stale(&mut self, hold_ms: u32, now_ms: u64) {
        match self.stage {
            MouseWakeStage::HoldPending { down_ms, .. }
                if now_ms.saturating_sub(down_ms) > hold_ms as u64 + 3000 =>
            {
                self.stage = MouseWakeStage::Idle;
            }
            MouseWakeStage::HoldTriggered { armed_at_ms, .. }
                if now_ms.saturating_sub(armed_at_ms) > 4000 =>
            {
                self.stage = MouseWakeStage::Idle;
            }
            MouseWakeStage::DoubleFirstDown { down_ms, .. }
                if now_ms.saturating_sub(down_ms) > MOUSE_WAKE_DOUBLE_MAX_DOWN_MS + 500 =>
            {
                self.stage = MouseWakeStage::Idle;
            }
            MouseWakeStage::DoubleWaitSecond { up_ms, .. }
                if now_ms.saturating_sub(up_ms) > MOUSE_WAKE_DOUBLE_WINDOW_MS =>
            {
                self.stage = MouseWakeStage::Idle;
            }
            _ => {}
        }
    }

    pub fn on_key_activity(&mut self) {
        if matches!(
            self.stage,
            MouseWakeStage::HoldPending { .. }
                | MouseWakeStage::DoubleFirstDown { .. }
                | MouseWakeStage::DoubleWaitSecond { .. }
        ) {
            self.stage = MouseWakeStage::Idle;
        }
    }

    pub fn feed_motion_abs(&mut self, x: i32, y: i32, deadzone_px: i32) {
        let dz = deadzone_px.clamp(6, 24) as i64;
        let dz_sq = dz * dz;
        let dbl_dz = (dz + 4).max(16) as i64;
        let dbl_dz_sq = dbl_dz * dbl_dz;
        match self.stage {
            MouseWakeStage::HoldPending {
                down_x, down_y, ..
            } => {
                let dx = (x - down_x) as i64;
                let dy = (y - down_y) as i64;
                if dx * dx + dy * dy > dz_sq {
                    self.stage = MouseWakeStage::Idle;
                }
            }
            MouseWakeStage::DoubleFirstDown {
                down_x, down_y, ..
            } => {
                let dx = (x - down_x) as i64;
                let dy = (y - down_y) as i64;
                if dx * dx + dy * dy > dbl_dz_sq {
                    self.stage = MouseWakeStage::Idle;
                }
            }
            MouseWakeStage::DoubleWaitSecond { up_x, up_y, .. } => {
                let dx = (x - up_x) as i64;
                let dy = (y - up_y) as i64;
                if dx * dx + dy * dy > dbl_dz_sq {
                    self.stage = MouseWakeStage::Idle;
                }
            }
            _ => {}
        }
    }

    pub fn feed_motion_rel(&mut self, dx: i32, dy: i32, deadzone_px: i32) {
        let dz = deadzone_px.clamp(6, 24) as i64;
        let dz_sq = dz * dz;
        let dbl_dz = (dz + 4).max(16) as i64;
        let dbl_dz_sq = dbl_dz * dbl_dz;
        match &mut self.stage {
            MouseWakeStage::HoldPending { acc_dx, acc_dy, .. } => {
                *acc_dx = acc_dx.saturating_add(dx);
                *acc_dy = acc_dy.saturating_add(dy);
                let x = *acc_dx as i64;
                let y = *acc_dy as i64;
                if x * x + y * y > dz_sq {
                    self.stage = MouseWakeStage::Idle;
                }
            }
            MouseWakeStage::DoubleFirstDown { acc_dx, acc_dy, .. } => {
                *acc_dx = acc_dx.saturating_add(dx);
                *acc_dy = acc_dy.saturating_add(dy);
                let x = *acc_dx as i64;
                let y = *acc_dy as i64;
                if x * x + y * y > dbl_dz_sq {
                    self.stage = MouseWakeStage::Idle;
                }
            }
            MouseWakeStage::DoubleWaitSecond { acc_dx, acc_dy, .. } => {
                *acc_dx = acc_dx.saturating_add(dx);
                *acc_dy = acc_dy.saturating_add(dy);
                let x = *acc_dx as i64;
                let y = *acc_dy as i64;
                if x * x + y * y > dbl_dz_sq {
                    self.stage = MouseWakeStage::Idle;
                }
            }
            _ => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn feed_button(
        &mut self,
        mode: MouseWakeMode,
        hold_ms: u32,
        button: LinuxMouseButton,
        is_down: bool,
        x: i32,
        y: i32,
        other_keys_down: bool,
        now_ms: u64,
    ) -> bool {
        self.expire_stale(hold_ms, now_ms);
        let Some(target) = LinuxMouseButton::target_for_mode(mode) else {
            self.stage = MouseWakeStage::Idle;
            return false;
        };
        if button != target {
            if is_down {
                self.stage = MouseWakeStage::Idle;
            }
            return false;
        }

        if let MouseWakeStage::HoldTriggered {
            button: armed_btn, ..
        } = self.stage
        {
            if armed_btn == button && !is_down {
                self.stage = MouseWakeStage::Idle;
                return false;
            }
            if is_down {
                self.stage = MouseWakeStage::Idle;
            }
        }

        if mode == MouseWakeMode::MiddleDouble {
            if is_down {
                if other_keys_down {
                    self.stage = MouseWakeStage::Idle;
                    return false;
                }
                match self.stage {
                    MouseWakeStage::DoubleWaitSecond { up_ms, .. }
                        if now_ms.saturating_sub(up_ms) <= MOUSE_WAKE_DOUBLE_WINDOW_MS =>
                    {
                        self.stage = MouseWakeStage::HoldTriggered {
                            button,
                            armed_at_ms: now_ms,
                        };
                        return true;
                    }
                    _ => {
                        self.stage = MouseWakeStage::DoubleFirstDown {
                            down_ms: now_ms,
                            down_x: x,
                            down_y: y,
                            acc_dx: 0,
                            acc_dy: 0,
                        };
                    }
                }
            } else if let MouseWakeStage::DoubleFirstDown { down_ms, .. } = self.stage {
                if now_ms.saturating_sub(down_ms) <= MOUSE_WAKE_DOUBLE_MAX_DOWN_MS {
                    self.stage = MouseWakeStage::DoubleWaitSecond {
                        up_ms: now_ms,
                        up_x: x,
                        up_y: y,
                        acc_dx: 0,
                        acc_dy: 0,
                    };
                } else {
                    self.stage = MouseWakeStage::Idle;
                }
            }
            return false;
        }

        // Hold modes
        if is_down {
            if other_keys_down {
                self.stage = MouseWakeStage::Idle;
                return false;
            }
            self.stage = MouseWakeStage::HoldPending {
                button,
                down_ms: now_ms,
                down_x: x,
                down_y: y,
                acc_dx: 0,
                acc_dy: 0,
            };
            false
        } else {
            if let MouseWakeStage::HoldPending { button: pbtn, .. } = self.stage {
                if pbtn == button {
                    self.stage = MouseWakeStage::Idle;
                }
            }
            false
        }
    }

    pub fn poll_hold_timeout(&mut self, mode: MouseWakeMode, hold_ms: u32, now_ms: u64) -> bool {
        self.expire_stale(hold_ms, now_ms);
        if !mode.is_hold_mode() {
            return false;
        }
        let target = LinuxMouseButton::target_for_mode(mode);
        if let MouseWakeStage::HoldPending {
            button, down_ms, ..
        } = self.stage
        {
            if Some(button) == target && now_ms.saturating_sub(down_ms) >= hold_ms.clamp(200, 700) as u64 {
                self.stage = MouseWakeStage::HoldTriggered {
                    button,
                    armed_at_ms: now_ms,
                };
                return true;
            }
        }
        false
    }
}

/// Classifies a VK + optional decoded character into a zero-allocation `ExpanderKey`.
pub fn vk_to_expander_key(
    vk: u32,
    ch: Option<char>,
    ctrl: bool,
    alt: bool,
    win: bool,
) -> ExpanderKey {
    if matches!(vk, 0x10 | 0x11 | 0x12 | 0x14 | 0x5B | 0x5C | 0xA0..=0xA5) {
        return ExpanderKey::Ignore;
    }
    if ctrl || alt || win {
        return ExpanderKey::Reset;
    }
    match vk {
        0x08 => ExpanderKey::Backspace,
        0x20 => ExpanderKey::Space,
        0x09 | 0x0D | 0x1B | 0x21..=0x28 | 0x2D | 0x2E | 0x70..=0x87 => ExpanderKey::Reset,
        _ => {
            if let Some(c) = ch {
                if c == ' ' {
                    ExpanderKey::Space
                } else if c.is_ascii_graphic() {
                    ExpanderKey::Char(c)
                } else {
                    ExpanderKey::Reset
                }
            } else {
                ExpanderKey::Reset
            }
        }
    }
}

/// Maps a standard Linux evdev `KEY_*` scancode to `(Option<Win32 VK>, Option<char>)`.
pub fn evdev_code_to_vk_and_char(code: u16, shift: bool, caps: bool) -> (Option<u32>, Option<char>) {
    let upper = shift ^ caps;
    let letter = |base: u8| -> (Option<u32>, Option<char>) {
        let vk = base as u32;
        let c = if upper {
            base as char
        } else {
            (base + 32) as char
        };
        (Some(vk), Some(c))
    };
    match code {
        1 => (Some(0x1B), None), // ESC
        2 => (Some(b'1' as u32), Some(if shift { '!' } else { '1' })),
        3 => (Some(b'2' as u32), Some(if shift { '@' } else { '2' })),
        4 => (Some(b'3' as u32), Some(if shift { '#' } else { '3' })),
        5 => (Some(b'4' as u32), Some(if shift { '$' } else { '4' })),
        6 => (Some(b'5' as u32), Some(if shift { '%' } else { '5' })),
        7 => (Some(b'6' as u32), Some(if shift { '^' } else { '6' })),
        8 => (Some(b'7' as u32), Some(if shift { '&' } else { '7' })),
        9 => (Some(b'8' as u32), Some(if shift { '*' } else { '8' })),
        10 => (Some(b'9' as u32), Some(if shift { '(' } else { '9' })),
        11 => (Some(b'0' as u32), Some(if shift { ')' } else { '0' })),
        12 => (Some(0xBD), Some(if shift { '_' } else { '-' })),
        13 => (Some(0xBB), Some(if shift { '+' } else { '=' })),
        14 => (Some(0x08), None), // BACKSPACE
        15 => (Some(0x09), None), // TAB
        16 => letter(b'Q'),
        17 => letter(b'W'),
        18 => letter(b'E'),
        19 => letter(b'R'),
        20 => letter(b'T'),
        21 => letter(b'Y'),
        22 => letter(b'U'),
        23 => letter(b'I'),
        24 => letter(b'O'),
        25 => letter(b'P'),
        26 => (Some(0xDB), Some(if shift { '{' } else { '[' })),
        27 => (Some(0xDD), Some(if shift { '}' } else { ']' })),
        28 => (Some(0x0D), None), // ENTER
        29 => (Some(0x11), None), // LEFTCTRL
        30 => letter(b'A'),
        31 => letter(b'S'),
        32 => letter(b'D'),
        33 => letter(b'F'),
        34 => letter(b'G'),
        35 => letter(b'H'),
        36 => letter(b'J'),
        37 => letter(b'K'),
        38 => letter(b'L'),
        39 => (Some(0xBA), Some(if shift { ':' } else { ';' })),
        40 => (Some(0xDE), Some(if shift { '"' } else { '\'' })),
        41 => (Some(0xC0), Some(if shift { '~' } else { '`' })),
        42 => (Some(0x10), None), // LEFTSHIFT
        43 => (Some(0xDC), Some(if shift { '|' } else { '\\' })),
        44 => letter(b'Z'),
        45 => letter(b'X'),
        46 => letter(b'C'),
        47 => letter(b'V'),
        48 => letter(b'B'),
        49 => letter(b'N'),
        50 => letter(b'M'),
        51 => (Some(0xBC), Some(if shift { '<' } else { ',' })),
        52 => (Some(0xBE), Some(if shift { '>' } else { '.' })),
        53 => (Some(0xBF), Some(if shift { '?' } else { '/' })),
        54 => (Some(0x10), None), // RIGHTSHIFT
        56 => (Some(0x12), None), // LEFTALT
        57 => (Some(0x20), Some(' ')),
        58 => (Some(0x14), None), // CAPSLOCK
        59 => (Some(0x70), None), // F1
        60 => (Some(0x71), None), // F2
        61 => (Some(0x72), None), // F3
        62 => (Some(0x73), None), // F4
        63 => (Some(0x74), None), // F5
        64 => (Some(0x75), None), // F6
        65 => (Some(0x76), None), // F7
        66 => (Some(0x77), None), // F8
        67 => (Some(0x78), None), // F9
        68 => (Some(0x79), None), // F10
        71 => (Some(0x67), Some('7')), // KP7
        72 => (Some(0x68), Some('8')), // KP8
        73 => (Some(0x69), Some('9')), // KP9
        74 => (Some(0x6D), Some('-')), // KPMINUS
        75 => (Some(0x64), Some('4')), // KP4
        76 => (Some(0x65), Some('5')), // KP5
        77 => (Some(0x66), Some('6')), // KP6
        78 => (Some(0x6B), Some('+')), // KPPLUS
        79 => (Some(0x61), Some('1')), // KP1
        80 => (Some(0x62), Some('2')), // KP2
        81 => (Some(0x63), Some('3')), // KP3
        82 => (Some(0x60), Some('0')), // KP0
        83 => (Some(0x6E), Some('.')), // KPDOT
        87 => (Some(0x7A), None), // F11
        88 => (Some(0x7B), None), // F12
        96 => (Some(0x0D), None), // KPENTER
        97 => (Some(0x11), None), // RIGHTCTRL
        100 => (Some(0x12), None), // RIGHTALT
        102 => (Some(0x24), None), // HOME
        103 => (Some(0x26), None), // UP
        104 => (Some(0x21), None), // PAGEUP
        105 => (Some(0x25), None), // LEFT
        106 => (Some(0x27), None), // RIGHT
        107 => (Some(0x23), None), // END
        108 => (Some(0x28), None), // DOWN
        109 => (Some(0x22), None), // PAGEDOWN
        110 => (Some(0x2D), None), // INSERT
        111 => (Some(0x2E), None), // DELETE
        125 => (Some(0x5B), None), // LEFTMETA
        126 => (Some(0x5C), None), // RIGHTMETA
        _ => (None, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use copybox_core::expander::TextExpanderBuffer;

    #[test]
    fn double_v_triggers_after_clean_boundary_and_ime_digit() {
        let mut st = LinuxDoubleTapState::new();
        // Type 'a' -> word context active
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleV, 300, true, true, false, b'A' as u32, false, false, false, false, false, 1, false, 100),
            None
        );
        // Picking Chinese IME candidate '1' clears word context
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleV, 300, true, true, false, b'1' as u32, false, false, false, false, false, 1, false, 150),
            None
        );
        // Immediate vv triggers with erase count 2
        assert_eq!(st.feed_key(DoubleTapWakeMode::DoubleV, 300, true, true, false, b'V' as u32, false, false, false, false, false, 1, false, 200), None);
        assert_eq!(st.feed_key(DoubleTapWakeMode::DoubleV, 300, true, false, false, b'V' as u32, false, false, false, false, false, 1, false, 250), None);
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleV, 300, true, true, false, b'V' as u32, false, false, false, false, false, 1, false, 360),
            Some(LinuxInputHookEvent::DoubleTapWake { vv_erase_backspaces: 2 })
        );
    }

    #[test]
    fn double_v_blocks_mid_word_repeat_and_visible_window() {
        let mut st = LinuxDoubleTapState::new();
        // Mid-word "savvy" must not trigger
        st.feed_key(DoubleTapWakeMode::DoubleV, 300, false, true, false, b'A' as u32, false, false, false, false, false, 1, false, 100);
        st.feed_key(DoubleTapWakeMode::DoubleV, 300, false, true, false, b'V' as u32, false, false, false, false, false, 1, false, 180);
        st.feed_key(DoubleTapWakeMode::DoubleV, 300, false, false, false, b'V' as u32, false, false, false, false, false, 1, false, 220);
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleV, 300, false, true, false, b'V' as u32, false, false, false, false, false, 1, false, 290),
            None
        );

        // Held auto-repeat of 'v' must never trigger
        st.reset();
        st.feed_key(DoubleTapWakeMode::DoubleV, 300, false, true, false, b'V' as u32, false, false, false, false, false, 2, false, 1000);
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleV, 300, false, true, true, b'V' as u32, false, false, false, false, false, 2, false, 1080),
            None
        );

        // Visible CopyBox window suppresses DoubleV completely
        st.reset();
        st.feed_key(DoubleTapWakeMode::DoubleV, 300, false, true, false, b'V' as u32, false, false, false, false, false, 3, true, 2000);
        st.feed_key(DoubleTapWakeMode::DoubleV, 300, false, false, false, b'V' as u32, false, false, false, false, false, 3, true, 2050);
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleV, 300, false, true, false, b'V' as u32, false, false, false, false, false, 3, true, 2120),
            None
        );
    }

    #[test]
    fn double_ctrl_and_double_alt_work_even_when_visible() {
        let mut st = LinuxDoubleTapState::new();
        assert_eq!(st.feed_key(DoubleTapWakeMode::DoubleCtrl, 300, false, true, false, 0x11, true, false, false, false, false, 10, true, 100), None);
        assert_eq!(st.feed_key(DoubleTapWakeMode::DoubleCtrl, 300, false, false, false, 0x11, false, false, false, false, false, 10, true, 160), None);
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleCtrl, 300, false, true, false, 0x11, true, false, false, false, false, 10, true, 290),
            Some(LinuxInputHookEvent::DoubleTapWake { vv_erase_backspaces: 0 })
        );

        // DoubleAlt interrupted by another key must not trigger
        st.reset();
        st.feed_key(DoubleTapWakeMode::DoubleAlt, 300, false, true, false, 0x12, false, true, false, false, false, 10, false, 500);
        st.feed_key(DoubleTapWakeMode::DoubleAlt, 300, false, false, false, 0x12, false, false, false, false, false, 10, false, 540);
        st.feed_key(DoubleTapWakeMode::DoubleAlt, 300, false, true, false, b'C' as u32, false, false, false, false, false, 10, false, 600);
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleAlt, 300, false, true, false, 0x12, false, true, false, false, false, 10, false, 650),
            None
        );
        // Clean DoubleAlt triggers
        st.feed_key(DoubleTapWakeMode::DoubleAlt, 300, false, false, false, 0x12, false, false, false, false, false, 10, false, 700);
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleAlt, 300, false, true, false, 0x12, false, true, false, false, false, 10, false, 810),
            Some(LinuxInputHookEvent::DoubleTapWake { vv_erase_backspaces: 0 })
        );
    }

    #[test]
    fn mouse_hold_triggers_on_timeout_and_cancels_on_short_or_drag() {
        let mut mw = LinuxMouseWakeState::new();
        // Short click < hold_ms
        assert!(!mw.feed_button(MouseWakeMode::MiddleHold, 350, LinuxMouseButton::Middle, true, 100, 100, false, 100));
        assert!(!mw.poll_hold_timeout(MouseWakeMode::MiddleHold, 350, 260));
        assert!(!mw.feed_button(MouseWakeMode::MiddleHold, 350, LinuxMouseButton::Middle, false, 100, 100, false, 270));
        assert!(!mw.poll_hold_timeout(MouseWakeMode::MiddleHold, 350, 600));

        // Drag beyond deadzone (12px) cancels
        assert!(!mw.feed_button(MouseWakeMode::MiddleHold, 350, LinuxMouseButton::Middle, true, 100, 100, false, 1000));
        mw.feed_motion_abs(120, 100, 12);
        assert!(!mw.poll_hold_timeout(MouseWakeMode::MiddleHold, 350, 1500));

        // Relative drag beyond deadzone cancels
        assert!(!mw.feed_button(MouseWakeMode::MiddleHold, 350, LinuxMouseButton::Middle, true, 0, 0, false, 2000));
        mw.feed_motion_rel(10, 10, 12); // sqrt(200) > 12
        assert!(!mw.poll_hold_timeout(MouseWakeMode::MiddleHold, 350, 2500));

        // Stationary hold triggers at 350ms without waiting for release
        assert!(!mw.feed_button(MouseWakeMode::MiddleHold, 350, LinuxMouseButton::Middle, true, 200, 200, false, 3000));
        mw.feed_motion_rel(3, 4, 12); // 5px <= 12px
        assert!(!mw.poll_hold_timeout(MouseWakeMode::MiddleHold, 350, 3349));
        assert!(mw.poll_hold_timeout(MouseWakeMode::MiddleHold, 350, 3350));
        // Duplicate poll while still held must not fire twice
        assert!(!mw.poll_hold_timeout(MouseWakeMode::MiddleHold, 350, 3500));
        // Paired release clears armed state
        assert!(!mw.feed_button(MouseWakeMode::MiddleHold, 350, LinuxMouseButton::Middle, false, 203, 204, false, 3600));
    }

    #[test]
    fn mouse_double_middle_and_xbuttons_work() {
        let mut mw = LinuxMouseWakeState::new();
        assert!(!mw.feed_button(MouseWakeMode::MiddleDouble, 350, LinuxMouseButton::Middle, true, 50, 50, false, 100));
        assert!(!mw.feed_button(MouseWakeMode::MiddleDouble, 350, LinuxMouseButton::Middle, false, 50, 50, false, 160));
        assert!(mw.feed_button(MouseWakeMode::MiddleDouble, 350, LinuxMouseButton::Middle, true, 52, 51, false, 300));
        assert!(!mw.feed_button(MouseWakeMode::MiddleDouble, 350, LinuxMouseButton::Middle, false, 52, 51, false, 340));

        // X1 / X2 side buttons hold
        assert!(!mw.feed_button(MouseWakeMode::XButton1Hold, 250, LinuxMouseButton::X1, true, 0, 0, false, 1000));
        assert!(mw.poll_hold_timeout(MouseWakeMode::XButton1Hold, 250, 1260));
        mw.reset();
        assert!(!mw.feed_button(MouseWakeMode::XButton2Hold, 250, LinuxMouseButton::X2, true, 0, 0, false, 2000));
        assert!(!mw.poll_hold_timeout(MouseWakeMode::XButton1Hold, 250, 2300));
        assert!(mw.poll_hold_timeout(MouseWakeMode::XButton2Hold, 250, 2260));
    }

    #[test]
    fn evdev_mapping_feeds_text_expander_exact_backspaces() {
        let mut buf = TextExpanderBuffer::new();
        let aliases = vec![(42, "email".to_string())];
        let codes = [39u16, 39, 18, 50, 30, 23, 38, 57]; // ";;email "
        let mut matched = None;
        for code in codes {
            let (vk, ch) = evdev_code_to_vk_and_char(code, false, false);
            let key = vk_to_expander_key(vk.unwrap(), ch, false, false, false);
            if let Some(trig) = buf.feed_key(key, ";;", &aliases) {
                matched = Some(trig);
            }
        }
        let trig = matched.expect(";;email  must match alias");
        assert_eq!(trig.snippet_id, 42);
        assert_eq!(trig.backspace_count, 8); // ";;email "
    }

    #[test]
    fn evdev_shift_and_navigation_keys_behave_cleanly() {
        assert_eq!(evdev_code_to_vk_and_char(39, true, false), (Some(0xBA), Some(':')));
        assert_eq!(evdev_code_to_vk_and_char(30, true, false), (Some(b'A' as u32), Some('A')));
        assert_eq!(evdev_code_to_vk_and_char(30, true, true), (Some(b'A' as u32), Some('a')));
        assert_eq!(vk_to_expander_key(0x10, None, false, false, false), ExpanderKey::Ignore);
        assert_eq!(vk_to_expander_key(b'C' as u32, Some('c'), true, false, false), ExpanderKey::Reset);
        assert_eq!(vk_to_expander_key(0x08, None, false, false, false), ExpanderKey::Backspace);
        assert_eq!(vk_to_expander_key(0x20, Some(' '), false, false, false), ExpanderKey::Space);
    }

    #[test]
    fn double_tap_resets_on_foreground_change_and_pointer_click() {
        let mut st = LinuxDoubleTapState::new();
        st.feed_key(DoubleTapWakeMode::DoubleCtrl, 300, false, true, false, 0x11, true, false, false, false, false, 1, false, 100);
        st.feed_key(DoubleTapWakeMode::DoubleCtrl, 300, false, false, false, 0x11, false, false, false, false, false, 1, false, 150);
        // Switching foreground window cancels pending tap
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleCtrl, 300, false, true, false, 0x11, true, false, false, false, false, 2, false, 200),
            None
        );
        st.feed_key(DoubleTapWakeMode::DoubleCtrl, 300, false, false, false, 0x11, false, false, false, false, false, 2, false, 240);
        st.reset_on_pointer_click();
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleCtrl, 300, false, true, false, 0x11, true, false, false, false, false, 2, false, 300),
            None
        );
    }

    #[test]
    fn alt_f4_and_unmapped_keys_never_trigger_double_alt() {
        let mut st = LinuxDoubleTapState::new();
        assert_eq!(evdev_code_to_vk_and_char(62, false, false), (Some(0x73), None)); // F4
        assert_eq!(evdev_code_to_vk_and_char(88, false, false), (Some(0x7B), None)); // F12
        // Alt down -> F4 down -> Alt up -> Alt down must NOT fire DoubleAlt
        st.feed_key(DoubleTapWakeMode::DoubleAlt, 300, false, true, false, 0x12, false, true, false, false, false, 1, false, 100);
        st.feed_key(DoubleTapWakeMode::DoubleAlt, 300, false, true, false, 0x73, false, true, false, false, false, 1, false, 120);
        st.feed_key(DoubleTapWakeMode::DoubleAlt, 300, false, false, false, 0x12, false, false, false, false, false, 1, false, 160);
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleAlt, 300, false, true, false, 0x12, false, true, false, false, false, 1, false, 220),
            None
        );
        // Unmapped key interrupts DoubleAlt sequence
        st.reset();
        st.feed_key(DoubleTapWakeMode::DoubleAlt, 300, false, true, false, 0x12, false, true, false, false, false, 1, false, 400);
        st.feed_key(DoubleTapWakeMode::DoubleAlt, 300, false, false, false, 0x12, false, false, false, false, false, 1, false, 450);
        st.on_unmapped_key_down();
        assert_eq!(
            st.feed_key(DoubleTapWakeMode::DoubleAlt, 300, false, true, false, 0x12, false, true, false, false, false, 1, false, 520),
            None
        );
    }
}
