use std::time::{Duration, Instant};

/// Pure-Rust zero-disk in-memory Global Text Expander trigger engine (`;;alias ` -> expand snippet).
/// Designed for safe, zero-allocation usage from a `WH_KEYBOARD_LL` hook without calling Win32
/// `ToUnicode` (which would corrupt dead keys / IME state).

const EXPANDER_IDLE_TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpanderTrigger {
    pub snippet_id: i64,
    pub alias: String,
    /// Exact number of `VK_BACK` presses needed to erase `<prefix><alias><space>`.
    pub backspace_count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpanderKey {
    Char(char),
    Space,
    Backspace,
    /// Navigation / IME / submit / unknown non-modifier key: clears buffer so cursor jumps
    /// or IME composition never desynchronize into a phantom trigger.
    Reset,
    /// Pure modifier key (`Shift`, `Ctrl`, `Alt`, `Win`, `CapsLock`): leave buffer untouched.
    Ignore,
}

#[derive(Debug)]
pub struct TextExpanderBuffer {
    buf: String,
    last_hwnd: isize,
    last_input_at: Option<Instant>,
    truncated_mid_word: bool,
}

impl Default for TextExpanderBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl TextExpanderBuffer {
    pub fn new() -> Self {
        Self {
            buf: String::with_capacity(64),
            last_hwnd: 0,
            last_input_at: None,
            truncated_mid_word: false,
        }
    }

    pub fn clear(&mut self) {
        self.buf.clear();
        self.truncated_mid_word = false;
    }

    pub fn sync_foreground(&mut self, hwnd: isize) {
        if hwnd != self.last_hwnd {
            self.last_hwnd = hwnd;
            self.clear();
        }
    }

    pub fn push_backspace(&mut self) {
        if let Some(prev) = self.last_input_at {
            if prev.elapsed() > EXPANDER_IDLE_TIMEOUT {
                self.clear();
                return;
            }
        }
        self.buf.pop();
        if self.buf.is_empty() {
            self.truncated_mid_word = false;
        }
        self.last_input_at = Some(Instant::now());
    }

    /// Feeds a decoded `ExpanderKey` (preferred entry point for `WH_KEYBOARD_LL`).
    pub fn feed_key(
        &mut self,
        key: ExpanderKey,
        prefix: &str,
        aliases: &[(i64, String)],
    ) -> Option<ExpanderTrigger> {
        match key {
            ExpanderKey::Ignore => None,
            ExpanderKey::Reset => {
                self.clear();
                None
            }
            ExpanderKey::Backspace => {
                self.push_backspace();
                None
            }
            ExpanderKey::Space => self.feed_char(' ', prefix, aliases),
            ExpanderKey::Char(ch) => self.feed_char(ch, prefix, aliases),
        }
    }

    /// Feeds a typed ASCII character or `Space` delimiter.
    /// Returns `Some(ExpanderTrigger)` when the trailing token before `Space` matches `<prefix><alias>`
    /// (case-insensitive) for any `(snippet_id, alias)` entry.
    pub fn feed_char(
        &mut self,
        ch: char,
        prefix: &str,
        aliases: &[(i64, String)],
    ) -> Option<ExpanderTrigger> {
        let now = Instant::now();
        if let Some(prev) = self.last_input_at {
            if now.duration_since(prev) > EXPANDER_IDLE_TIMEOUT {
                self.clear();
            }
        }
        self.last_input_at = Some(now);

        let pref = if prefix.trim().is_empty() {
            ";;"
        } else {
            prefix.trim()
        };

        if ch == ' ' {
            let matched = self.match_suffix(pref, aliases);
            self.clear();
            return matched;
        }

        self.buf.push(ch);
        if self.buf.len() > 64 {
            let keep_from = self.buf.len() - 48;
            if let Some(idx) = self
                .buf
                .char_indices()
                .find(|(i, _)| *i >= keep_from)
                .map(|(i, _)| i)
            {
                let dropped_ends_alnum = self.buf[..idx]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_ascii_alphanumeric());
                self.buf.drain(..idx);
                self.truncated_mid_word = dropped_ends_alnum;
            }
        }
        None
    }

    fn match_suffix(&self, prefix: &str, aliases: &[(i64, String)]) -> Option<ExpanderTrigger> {
        if self.buf.is_empty() || aliases.is_empty() {
            return None;
        }
        let pref_bytes = prefix.as_bytes();
        let buf_bytes = self.buf.as_bytes();

        // Check longest alias match first so e.g. `;;email2` wins over `;;email` if ever nested.
        // Zero-allocation ASCII case-insensitive suffix comparison for minimal hook latency!
        let mut best: Option<ExpanderTrigger> = None;
        for (sid, raw_alias) in aliases {
            let alias = normalize_alias(raw_alias, prefix);
            if alias.is_empty() {
                continue;
            }
            let alias_bytes = alias.as_bytes();
            let total_len = pref_bytes.len() + alias_bytes.len();
            if buf_bytes.len() < total_len {
                continue;
            }
            let start_byte = buf_bytes.len() - total_len;
            if !self.buf.is_char_boundary(start_byte) {
                continue;
            }
            let tail_pref = &buf_bytes[start_byte..start_byte + pref_bytes.len()];
            let tail_alias = &buf_bytes[start_byte + pref_bytes.len()..];
            if !tail_pref.eq_ignore_ascii_case(pref_bytes)
                || !tail_alias.eq_ignore_ascii_case(alias_bytes)
            {
                continue;
            }
            // Ensure the trigger starts at beginning of buffer (not mid-word truncated) or right
            // after whitespace/punctuation (never fire if user typed `foo;;daily`!).
            let clean_boundary = if start_byte == 0 {
                !self.truncated_mid_word
            } else {
                self.buf[..start_byte]
                    .chars()
                    .next_back()
                    .map(|c| !c.is_ascii_alphanumeric())
                    .unwrap_or(true)
            };
            if !clean_boundary {
                continue;
            }
            let bs = prefix.chars().count() + alias.chars().count() + 1; // +1 for trailing Space
            let replace = best
                .as_ref()
                .map(|b| alias.len() > b.alias.len())
                .unwrap_or(true);
            if replace {
                best = Some(ExpanderTrigger {
                    snippet_id: *sid,
                    alias: alias.to_string(),
                    backspace_count: bs,
                });
            }
        }
        best
    }
}

/// Normalizes a user-configured Text Expander trigger prefix (1..=6 visible ASCII chars).
/// Gracefully converts common Chinese full-width punctuation (`；`->`;`, `：`->`:`, `、`->`,`,
/// `，`->`,`, `。`->`.`, `／`->`/`, `＠`->`@`, `＃`->`#`) so users typing with Chinese IME
/// can still customize the prefix effortlessly. Returns `None` if empty or invalid.
pub fn normalize_expander_prefix(raw: &str) -> Option<String> {
    let mut out = String::with_capacity(raw.len().min(8));
    for ch in raw.trim().chars() {
        let mapped = match ch {
            '；' => ';',
            '：' => ':',
            '、' | '，' => ',',
            '。' => '.',
            '／' => '/',
            '＠' => '@',
            '＃' => '#',
            '！' => '!',
            '－' => '-',
            '＿' => '_',
            c if c.is_ascii_graphic() => c,
            _ => return None,
        };
        out.push(mapped);
    }
    if out.is_empty() || out.len() > 6 {
        return None;
    }
    Some(out)
}

/// Returns true if a normalized trigger alias can be typed via `WH_KEYBOARD_LL` (non-empty,
/// printable ASCII with no whitespace).
pub fn is_valid_expander_alias(alias: &str) -> bool {
    !alias.is_empty() && alias.chars().all(|c| c.is_ascii_graphic())
}

/// Strips optional leading `/`, accidental full-width Chinese semicolons/colons (`；`/`：`),
/// or duplicate configured trigger prefix (e.g. user wrote `;;daily`, `；；daily`, or `/daily`
/// in the alias box while prefix is `;;`).
pub fn normalize_alias<'a>(raw_alias: &'a str, prefix: &str) -> &'a str {
    let mut a = raw_alias.trim();
    let pref = prefix.trim();
    loop {
        let next = if !pref.is_empty()
            && a.len() >= pref.len()
            && a.is_char_boundary(pref.len())
            && a[..pref.len()].eq_ignore_ascii_case(pref)
        {
            Some(&a[pref.len()..])
        } else {
            a.strip_prefix('/')
                .or_else(|| a.strip_prefix('；'))
                .or_else(|| a.strip_prefix('：'))
                .or_else(|| a.strip_prefix('、'))
        };
        if let Some(rest) = next {
            a = rest.trim();
        } else {
            break;
        }
    }
    a
}

/// Safe, side-effect-free US/ASCII virtual-key decoder for `WH_KEYBOARD_LL` (never calls `ToUnicode`).
/// Covers all ASCII digits, letters, punctuation, numpad keys, and explicitly resets on navigation
/// or IME (`VK_PROCESSKEY = 0xE5`) keys so buffer never desynchronizes into phantom triggers.
pub fn vk_to_expander_key(vk: u32, shift: bool) -> ExpanderKey {
    match vk {
        // Pure modifiers / lock keys: keep current buffer intact
        0x10..=0x12 | 0x14 | 0x5B..=0x5D | 0xA0..=0xA5 => ExpanderKey::Ignore,
        // Space & Backspace
        0x20 => ExpanderKey::Space,
        0x08 => ExpanderKey::Backspace,
        // Top-row digits & shifted symbols
        0x30 => ExpanderKey::Char(if shift { ')' } else { '0' }),
        0x31 => ExpanderKey::Char(if shift { '!' } else { '1' }),
        0x32 => ExpanderKey::Char(if shift { '@' } else { '2' }),
        0x33 => ExpanderKey::Char(if shift { '#' } else { '3' }),
        0x34 => ExpanderKey::Char(if shift { '$' } else { '4' }),
        0x35 => ExpanderKey::Char(if shift { '%' } else { '5' }),
        0x36 => ExpanderKey::Char(if shift { '^' } else { '6' }),
        0x37 => ExpanderKey::Char(if shift { '&' } else { '7' }),
        0x38 => ExpanderKey::Char(if shift { '*' } else { '8' }),
        0x39 => ExpanderKey::Char(if shift { '(' } else { '9' }),
        // Letters A..Z
        0x41..=0x5A => {
            let base = if shift { b'A' } else { b'a' };
            ExpanderKey::Char((base + (vk - 0x41) as u8) as char)
        }
        // Numpad digits & operators
        0x60..=0x69 => ExpanderKey::Char((b'0' + (vk - 0x60) as u8) as char),
        0x6A => ExpanderKey::Char('*'),
        0x6B => ExpanderKey::Char('+'),
        0x6D => ExpanderKey::Char('-'),
        0x6E => ExpanderKey::Char('.'),
        0x6F => ExpanderKey::Char('/'),
        // OEM punctuation (US layout)
        0xBA => ExpanderKey::Char(if shift { ':' } else { ';' }), // VK_OEM_1
        0xBB => ExpanderKey::Char(if shift { '+' } else { '=' }), // VK_OEM_PLUS
        0xBC => ExpanderKey::Char(if shift { '<' } else { ',' }), // VK_OEM_COMMA
        0xBD => ExpanderKey::Char(if shift { '_' } else { '-' }), // VK_OEM_MINUS
        0xBE => ExpanderKey::Char(if shift { '>' } else { '.' }), // VK_OEM_PERIOD
        0xBF => ExpanderKey::Char(if shift { '?' } else { '/' }), // VK_OEM_2
        0xC0 => ExpanderKey::Char(if shift { '~' } else { '`' }), // VK_OEM_3
        0xDB => ExpanderKey::Char(if shift { '{' } else { '[' }), // VK_OEM_4
        0xDC => ExpanderKey::Char(if shift { '|' } else { '\\' }), // VK_OEM_5
        0xDD => ExpanderKey::Char(if shift { '}' } else { ']' }), // VK_OEM_6
        0xDE => ExpanderKey::Char(if shift { '"' } else { '\'' }), // VK_OEM_7
        0xE2 => ExpanderKey::Char(if shift { '|' } else { '\\' }), // VK_OEM_102 (ISO backslash)
        // Navigation, Enter, Tab, Escape, Delete, IME VK_PROCESSKEY (0xE5), and any other key -> Reset!
        _ => ExpanderKey::Reset,
    }
}

/// Backward-compatible wrapper returning `Some(char)` for printable characters and space.
pub fn vk_to_expander_char(vk: u32, shift: bool) -> Option<char> {
    match vk_to_expander_key(vk, shift) {
        ExpanderKey::Char(c) => Some(c),
        ExpanderKey::Space => Some(' '),
        _ => None,
    }
}
