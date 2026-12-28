use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use copybox_core::models::{AppSettings, ClipboardItem};

/// Hard cap on single clipboard text payload captured into history (4 MiB UTF-8, ~1.3M–4M chars).
/// Covers ~15,000+ row everyday spreadsheet tables while safely skipping runaway multi-tens-of-MB dumps.
pub const MAX_CAPTURE_TEXT_BYTES: usize = 4 * 1024 * 1024;

pub const PASSWORD_MANAGERS: &[&str] = &[
    "1password",
    "bitwarden",
    "keepass",
    "keepassxc",
    "lastpass",
    "dashlane",
    "enpass",
    "roboform",
    "nordpass",
    "proton pass",
    "proton-pass",
    "seahorse",
    "pass",
];

static START_EPOCH: OnceLock<Instant> = OnceLock::new();

fn now_ms() -> u64 {
    START_EPOCH
        .get_or_init(Instant::now)
        .elapsed()
        .as_millis() as u64
}

#[derive(Debug, Clone)]
pub struct ClipboardSuppressor(Arc<AtomicU64>);

impl ClipboardSuppressor {
    pub fn suppress_internal(&self, duration_ms: u64) {
        let deadline = now_ms().saturating_add(duration_ms);
        self.0.fetch_max(deadline, Ordering::SeqCst);
    }
}

pub struct ClipboardGuard {
    pub is_paused: AtomicBool,
    suppress_until_ms: Arc<AtomicU64>,
    last_img_w: AtomicI32,
    last_img_h: AtomicI32,
    last_img_until_ms: AtomicU64,
}

impl Default for ClipboardGuard {
    fn default() -> Self {
        Self::new()
    }
}

impl ClipboardGuard {
    pub fn new() -> Self {
        Self {
            is_paused: AtomicBool::new(false),
            suppress_until_ms: Arc::new(AtomicU64::new(0)),
            last_img_w: AtomicI32::new(0),
            last_img_h: AtomicI32::new(0),
            last_img_until_ms: AtomicU64::new(0),
        }
    }

    pub fn suppressor(&self) -> ClipboardSuppressor {
        ClipboardSuppressor(Arc::clone(&self.suppress_until_ms))
    }

    pub fn suppress_internal(&self, duration_ms: u64) {
        let deadline = now_ms().saturating_add(duration_ms);
        self.suppress_until_ms.fetch_max(deadline, Ordering::SeqCst);
    }

    pub fn notify_internal_image(&self, w: i32, h: i32, duration_ms: u64) {
        self.suppress_internal(duration_ms);
        self.last_img_w.store(w, Ordering::SeqCst);
        self.last_img_h.store(h, Ordering::SeqCst);
        let deadline = now_ms().saturating_add(duration_ms);
        self.last_img_until_ms.fetch_max(deadline, Ordering::SeqCst);
    }

    pub fn is_suppressed(&self) -> bool {
        now_ms() < self.suppress_until_ms.load(Ordering::SeqCst)
    }

    pub fn matches_recent_internal_image(&self, w: i32, h: i32) -> bool {
        now_ms() < self.last_img_until_ms.load(Ordering::SeqCst)
            && self.last_img_w.load(Ordering::SeqCst) == w
            && self.last_img_h.load(Ordering::SeqCst) == h
    }
}

/// Outcome of inspecting the live OS clipboard on a change notification.
pub enum ClipboardCaptureResult {
    Captured(ClipboardItem),
    SkippedTooLarge { utf16_bytes: usize },
    None,
}

pub fn normalize_process_name_for_match(proc_name: &str) -> String {
    let lower = proc_name.trim().to_ascii_lowercase();
    lower.strip_suffix(".exe").unwrap_or(&lower).to_string()
}

pub fn is_process_blacklisted(proc_name: &str, settings: &AppSettings) -> bool {
    let lower = normalize_process_name_for_match(proc_name);
    if lower.is_empty() {
        return false;
    }
    if settings.ignore_password_managers && PASSWORD_MANAGERS.iter().any(|&p| p == lower) {
        return true;
    }
    for tok in settings
        .custom_privacy_blacklist
        .split([',', ';', '，', '；', '\r', '\n'])
    {
        let c = normalize_process_name_for_match(tok);
        if !c.is_empty() && c == lower {
            return true;
        }
    }
    false
}
