use std::cell::RefCell;
use std::fs;
use std::mem::size_of;
use std::path::Path;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use copybox_core::card_meta::{classify_text_item_type, extract_existing_local_file_paths};
use copybox_core::lan_crypto::sha256_hex;
use copybox_core::models::{
    now_iso_string, AppSettings, ClipboardItem, RichFormatPayload, RICH_FORMAT_NAME_HTML,
    RICH_FORMAT_NAME_RTF, RICH_FMT_HTML, RICH_FMT_RTF,
};
use windows::core::w;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::Graphics::Gdi::{BITMAPINFOHEADER, BITMAPV5HEADER, BI_BITFIELDS, BI_RGB};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA,
    IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapEncoderNoCache,
    WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnLoad, WICRect,
};
use windows::Win32::System::Com::StructuredStorage::{CreateStreamOnHGlobal, GetHGlobalFromStream};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData,
    IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW,
    RemoveClipboardFormatListener, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows::Win32::System::Ole::{CF_DIB, CF_DIBV5, CF_HDROP, CF_UNICODETEXT};
use windows::Win32::UI::Shell::{DragQueryFileW, DROPFILES, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, IsWindow, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE,
};

use crate::window_fx::get_foreground_window_info;

const PASSWORD_MANAGERS: &[&str] = &[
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
];

static START_EPOCH: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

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

pub fn attach_clipboard_listener(hwnd: HWND) -> bool {
    unsafe { AddClipboardFormatListener(hwnd).is_ok() }
}

pub fn detach_clipboard_listener(hwnd: HWND) {
    unsafe {
        let _ = RemoveClipboardFormatListener(hwnd);
    }
}

pub fn is_process_blacklisted(proc_name: &str, settings: &AppSettings) -> bool {
    let lower = proc_name.trim().to_ascii_lowercase();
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
        let mut c = tok.trim().to_ascii_lowercase();
        if let Some(stripped) = c.strip_suffix(".exe") {
            c = stripped.to_string();
        }
        if !c.is_empty() && c == lower {
            return true;
        }
    }
    false
}

struct ThreadClipOwner(HWND);

impl Drop for ThreadClipOwner {
    fn drop(&mut self) {
        if !self.0.0.is_null() {
            unsafe {
                let _ = DestroyWindow(self.0);
            }
        }
    }
}

thread_local! {
    static THREAD_CLIP_OWNER: RefCell<ThreadClipOwner> = const { RefCell::new(ThreadClipOwner(HWND(ptr::null_mut()))) };
}

/// Returns a lightweight thread-local `HWND_MESSAGE` owner window for `OpenClipboard`.
/// Per Win32 contract, calling `OpenClipboard(NULL)` followed by `EmptyClipboard()` sets clipboard
/// ownership to NULL and causes subsequent `SetClipboardData()` calls to intermittently fail with
/// `ERROR_CLIPBOARD_NOT_OPEN (1418)` when writing multi-format clipboard payloads (e.g. CF_HDROP +
/// CF_UNICODETEXT) or while clipboard listeners are active.
fn thread_clipboard_owner_hwnd() -> HWND {
    THREAD_CLIP_OWNER.with(|cell| {
        let mut guard = cell.borrow_mut();
        let valid = !guard.0.0.is_null() && unsafe { IsWindow(guard.0).as_bool() };
        if !valid {
            if let Ok(hwnd) = unsafe {
                CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    w!("STATIC"),
                    w!(""),
                    WINDOW_STYLE(0),
                    0,
                    0,
                    0,
                    0,
                    HWND_MESSAGE,
                    None,
                    None,
                    None,
                )
            } {
                guard.0 = hwnd;
            }
        }
        guard.0
    })
}

fn open_clipboard_retry(owner: Option<HWND>) -> bool {
    const BACKOFF_MS: [u64; 10] = [2, 4, 6, 8, 12, 16, 16, 20, 20, 24];
    let hwnd = owner.unwrap_or_else(thread_clipboard_owner_hwnd);
    for delay in BACKOFF_MS {
        unsafe {
            if OpenClipboard(hwnd).is_ok() {
                return true;
            }
        }
        std::thread::sleep(Duration::from_millis(delay));
    }
    false
}

pub fn clear_system_clipboard() -> bool {
    if !open_clipboard_retry(None) {
        return false;
    }
    unsafe {
        let ok = EmptyClipboard().is_ok();
        let _ = CloseClipboard();
        ok
    }
}

/// Hard cap on single clipboard text payload captured into history (4 MiB UTF-8, ~1.3M–4M chars).
/// Covers ~15,000+ row everyday Excel tables while safely skipping massive multi-tens-of-MB sheet dumps
/// so CopyBox never OOMs or stalls Excel delayed rendering / SQLite storage.
pub const MAX_CAPTURE_TEXT_BYTES: usize = 4 * 1024 * 1024;

/// Maximum pixel count for real-time clipboard DIB capture (36 MP — supports full 8K 7680×4320
/// screenshots while blocking runaway 250MB+ spreadsheet bitmap renders).
const MAX_CLIPBOARD_IMAGE_PIXELS: u64 = 36_000_000;

/// Outcome of inspecting the live Windows clipboard on `WM_CLIPBOARDUPDATE`.
pub enum ClipboardCaptureResult {
    Captured(ClipboardItem),
    SkippedTooLarge { utf16_bytes: usize },
    None,
}

#[derive(Debug, PartialEq, Eq)]
enum UnicodeReadOutcome {
    Empty,
    Text(String),
    TooLarge { utf16_bytes: usize },
    Unavailable,
}

fn is_spreadsheet_process(proc_name: &str) -> bool {
    let lower = proc_name.trim().to_ascii_lowercase();
    let stem = lower.strip_suffix(".exe").unwrap_or(&lower);
    matches!(stem, "excel" | "et" | "scalc")
}

pub fn get_clipboard_text() -> Option<String> {
    if !open_clipboard_retry(None) {
        return None;
    }
    let result = unsafe {
        let text = if IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).is_ok() {
            match read_unicode_text_locked() {
                UnicodeReadOutcome::Text(s) => Some(s),
                _ => None,
            }
        } else {
            None
        };
        let _ = CloseClipboard();
        text
    };
    result
}

/// Plain-text threshold above which spreadsheet apps (Excel / WPS Spreadsheets / Calc)
/// skip requesting `HTML Format` / `Rich Text Format` so CopyBox NEVER forces Excel to
/// synchronously delay-render tens of megabytes of HTML on massive table copies.
const MAX_SPREADSHEET_RICH_TEXT_BYTES: usize = 512 * 1024;

fn cf_html_id() -> u32 {
    static ID: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *ID.get_or_init(|| unsafe { RegisterClipboardFormatW(w!("HTML Format")) })
}

fn cf_rtf_id() -> u32 {
    static ID: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *ID.get_or_init(|| unsafe { RegisterClipboardFormatW(w!("Rich Text Format")) })
}

/// Registered Windows clipboard format `"PNG"` — the primary lossless alpha-preserving image format
/// preferred by WPS Office, Microsoft Office, Chromium/Electron, Qt, WeChat, QQ, Figma, and Photoshop.
pub fn cf_png_format_id() -> u32 {
    static ID: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *ID.get_or_init(|| unsafe { RegisterClipboardFormatW(w!("PNG")) })
}

/// Secondary MIME clipboard format `"image/png"` emitted by some Qt/GTK/Electron applications.
fn cf_image_png_mime_id() -> u32 {
    static ID: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *ID.get_or_init(|| unsafe { RegisterClipboardFormatW(w!("image/png")) })
}

fn format_id_for_rich_name(name: &str) -> u32 {
    if name.eq_ignore_ascii_case(RICH_FORMAT_NAME_HTML) {
        cf_html_id()
    } else if name.eq_ignore_ascii_case(RICH_FORMAT_NAME_RTF) {
        cf_rtf_id()
    } else {
        0
    }
}

/// Reads a NUL-terminated or raw byte clipboard format while enforcing `max_bytes` via
/// `GlobalSize` BEFORE locking or allocating heap memory.
unsafe fn read_rich_format_locked(fmt_id: u32, max_bytes: usize) -> Option<Vec<u8>> {
    if fmt_id == 0 || max_bytes == 0 || IsClipboardFormatAvailable(fmt_id).is_err() {
        return None;
    }
    let Ok(h) = GetClipboardData(fmt_id) else {
        return None;
    };
    let hmem = HGLOBAL(h.0);
    let sz = GlobalSize(hmem);
    if sz == 0 || sz > max_bytes.saturating_add(16) {
        return None;
    }
    let ptr = GlobalLock(hmem) as *const u8;
    if ptr.is_null() {
        return None;
    }
    let _unlock = GlobalLockGuard(hmem);
    let slice = std::slice::from_raw_parts(ptr, sz);
    // Win32 HTML Format and RTF are NUL-terminated byte payloads (often padded to alignment).
    let actual_len = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
    if actual_len == 0 || actual_len > max_bytes {
        return None;
    }
    let mut buf = Vec::new();
    buf.try_reserve_exact(actual_len).ok()?;
    buf.extend_from_slice(&slice[..actual_len]);
    Some(buf)
}

unsafe fn capture_rich_formats_locked(
    plain_text: &str,
    source_proc: &str,
    settings: &AppSettings,
) -> Vec<RichFormatPayload> {
    if !settings.preserve_rich_text {
        return Vec::new();
    }
    // Mega-Excel delayed-rendering guard: never ask Excel/WPS Spreadsheets for huge HTML/RTF
    if is_spreadsheet_process(source_proc) && plain_text.len() > MAX_SPREADSHEET_RICH_TEXT_BYTES {
        return Vec::new();
    }
    let max_bytes = settings.effective_rich_text_max_bytes();
    let mut out = Vec::with_capacity(2);
    if let Some(html_bytes) = read_rich_format_locked(cf_html_id(), max_bytes) {
        out.push(RichFormatPayload {
            format_name: RICH_FORMAT_NAME_HTML.to_string(),
            raw_bytes: html_bytes,
        });
    }
    if let Some(rtf_bytes) = read_rich_format_locked(cf_rtf_id(), max_bytes) {
        out.push(RichFormatPayload {
            format_name: RICH_FORMAT_NAME_RTF.to_string(),
            raw_bytes: rtf_bytes,
        });
    }
    out
}

/// Writes `CF_UNICODETEXT` alongside zero or more original rich formats (`HTML Format` /
/// `Rich Text Format`) in a single atomic Windows clipboard transaction.
/// Rich targets (Word / Excel / WPS / browsers / IM) automatically pick their preferred rich
/// format while plain targets (Notepad / terminals / code editors) seamlessly read UTF-16 text.
pub fn set_clipboard_text_with_rich_formats(
    text: &str,
    rich_formats: &[RichFormatPayload],
) -> bool {
    if rich_formats.is_empty() {
        return set_clipboard_text(text);
    }
    let mut utf16: Vec<u16> = Vec::new();
    let est_units = text.len().saturating_add(1);
    if utf16.try_reserve(est_units).is_err() {
        return false;
    }
    for u in text.encode_utf16() {
        if utf16.len() == utf16.capacity() && utf16.try_reserve(4096).is_err() {
            return false;
        }
        utf16.push(u);
    }
    if utf16.len() == utf16.capacity() && utf16.try_reserve(1).is_err() {
        return false;
    }
    utf16.push(0);

    if !open_clipboard_retry(None) {
        return false;
    }
    unsafe {
        let _ = EmptyClipboard();
        let mut any_ok = false;

        // 1. Always write CF_UNICODETEXT first as universal fallback
        let text_bytes = utf16.len().saturating_mul(2);
        if let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, text_bytes) {
            let ptr = GlobalLock(hmem) as *mut u16;
            if !ptr.is_null() {
                ptr::copy_nonoverlapping(utf16.as_ptr(), ptr, utf16.len());
                let _ = GlobalUnlock(hmem);
                if SetClipboardData(CF_UNICODETEXT.0 as u32, HANDLE(hmem.0)).is_ok() {
                    any_ok = true;
                } else {
                    let _ = GlobalFree(hmem);
                }
            } else {
                let _ = GlobalFree(hmem);
            }
        }

        // 2. Write each rich format with a trailing NUL byte required by Win32 CF_HTML / CF_RTF
        for rf in rich_formats {
            let fmt_id = format_id_for_rich_name(&rf.format_name);
            if fmt_id == 0 || rf.raw_bytes.is_empty() {
                continue;
            }
            let total_sz = rf.raw_bytes.len().saturating_add(1);
            if let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, total_sz) {
                let dst = GlobalLock(hmem) as *mut u8;
                if !dst.is_null() {
                    ptr::copy_nonoverlapping(rf.raw_bytes.as_ptr(), dst, rf.raw_bytes.len());
                    *dst.add(rf.raw_bytes.len()) = 0;
                    let _ = GlobalUnlock(hmem);
                    if SetClipboardData(fmt_id, HANDLE(hmem.0)).is_err() {
                        let _ = GlobalFree(hmem);
                    }
                } else {
                    let _ = GlobalFree(hmem);
                }
            }
        }

        let _ = CloseClipboard();
        any_ok
    }
}

pub fn set_clipboard_text(text: &str) -> bool {
    // Pre-reserve UTF-16 buffer fallibly so writing a huge legacy item never OOM-aborts in release mode.
    let mut utf16: Vec<u16> = Vec::new();
    let est_units = text.len().saturating_add(1);
    if utf16.try_reserve(est_units).is_err() {
        return false;
    }
    for u in text.encode_utf16() {
        if utf16.len() == utf16.capacity() && utf16.try_reserve(4096).is_err() {
            return false;
        }
        utf16.push(u);
    }
    if utf16.len() == utf16.capacity() && utf16.try_reserve(1).is_err() {
        return false;
    }
    utf16.push(0);

    if !open_clipboard_retry(None) {
        return false;
    }
    unsafe {
        let _ = EmptyClipboard();
        let bytes = utf16.len().saturating_mul(2);
        let ok = match GlobalAlloc(GMEM_MOVEABLE, bytes) {
            Ok(hmem) => {
                let ptr = GlobalLock(hmem) as *mut u16;
                if !ptr.is_null() {
                    ptr::copy_nonoverlapping(utf16.as_ptr(), ptr, utf16.len());
                    let _ = GlobalUnlock(hmem);
                    let ok = SetClipboardData(CF_UNICODETEXT.0 as u32, HANDLE(hmem.0)).is_ok();
                    if !ok {
                        let _ = GlobalFree(hmem);
                    }
                    ok
                } else {
                    let _ = GlobalFree(hmem);
                    false
                }
            }
            Err(_) => false,
        };
        let _ = CloseClipboard();
        ok
    }
}

pub fn set_clipboard_file_drop(paths: &[String]) -> bool {
    set_clipboard_file_drop_inner(paths, None)
}

/// Writes BOTH `CF_HDROP` (file object list) AND `CF_UNICODETEXT` (file paths text) in a single
/// Windows clipboard transaction so file-aware targets (Explorer / WeChat / uploaders) receive
/// the real file while text-only targets (terminals / code editors / plain inputs) automatically
/// receive the clean file path string!
pub fn set_clipboard_file_drop_and_text(paths: &[String], text: &str) -> bool {
    set_clipboard_file_drop_inner(paths, Some(text))
}

fn set_clipboard_file_drop_inner(paths: &[String], also_text: Option<&str>) -> bool {
    if paths.is_empty() || !open_clipboard_retry(None) {
        return false;
    }
    unsafe {
        let _ = EmptyClipboard();
        let mut wide_list: Vec<u16> = Vec::new();
        for p in paths {
            wide_list.extend(p.encode_utf16());
            wide_list.push(0);
        }
        wide_list.push(0);

        let total_bytes = size_of::<DROPFILES>() + wide_list.len() * 2;
        let hdrop_ok = match GlobalAlloc(GMEM_MOVEABLE, total_bytes) {
            Ok(hmem) => {
                let dst = GlobalLock(hmem) as *mut u8;
                if !dst.is_null() {
                    let df = DROPFILES {
                        pFiles: size_of::<DROPFILES>() as u32,
                        pt: Default::default(),
                        fNC: false.into(),
                        fWide: true.into(),
                    };
                    ptr::write(dst as *mut DROPFILES, df);
                    ptr::copy_nonoverlapping(
                        wide_list.as_ptr() as *const u8,
                        dst.add(size_of::<DROPFILES>()),
                        wide_list.len() * 2,
                    );
                    let _ = GlobalUnlock(hmem);
                    let ok = SetClipboardData(CF_HDROP.0 as u32, HANDLE(hmem.0)).is_ok();
                    if !ok {
                        let _ = GlobalFree(hmem);
                    }
                    ok
                } else {
                    let _ = GlobalFree(hmem);
                    false
                }
            }
            Err(_) => false,
        };

        let mut text_ok = false;
        if let Some(txt) = also_text {
            let wide_txt: Vec<u16> = txt.encode_utf16().chain(Some(0)).collect();
            let txt_bytes = wide_txt.len() * 2;
            if let Ok(hmem_txt) = GlobalAlloc(GMEM_MOVEABLE, txt_bytes) {
                let dst = GlobalLock(hmem_txt) as *mut u16;
                if !dst.is_null() {
                    ptr::copy_nonoverlapping(wide_txt.as_ptr(), dst, wide_txt.len());
                    let _ = GlobalUnlock(hmem_txt);
                    text_ok = SetClipboardData(CF_UNICODETEXT.0 as u32, HANDLE(hmem_txt.0)).is_ok();
                    if !text_ok {
                        let _ = GlobalFree(hmem_txt);
                    }
                } else {
                    let _ = GlobalFree(hmem_txt);
                }
            }
        }

        let _ = CloseClipboard();
        if also_text.is_some() {
            hdrop_ok && text_ok
        } else {
            hdrop_ok
        }
    }
}

/// Validates a PNG byte stream by walking its chunk structure (magic + `IHDR` + chunks up to `IEND`),
/// enforces CopyBox dimension/pixel limits, and trims any trailing `GlobalAlloc` alignment padding
/// beyond `IEND`. Returns `(width, height, exact_png_slice)`.
pub fn parse_and_trim_png_bytes(raw: &[u8]) -> Option<(i32, i32, &[u8])> {
    const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    if raw.len() < 45 || &raw[0..8] != PNG_MAGIC {
        return None;
    }
    let ihdr_len = u32::from_be_bytes([raw[8], raw[9], raw[10], raw[11]]) as usize;
    if ihdr_len != 13 || &raw[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes([raw[16], raw[17], raw[18], raw[19]]);
    let h = u32::from_be_bytes([raw[20], raw[21], raw[22], raw[23]]);
    if w == 0
        || h == 0
        || w > 16384
        || h > 16384
        || (w as u64).saturating_mul(h as u64) > MAX_CLIPBOARD_IMAGE_PIXELS
    {
        return None;
    }

    let mut pos = 8usize;
    let mut has_idat = false;
    while pos.checked_add(12)? <= raw.len() {
        let chunk_len = u32::from_be_bytes([raw[pos], raw[pos + 1], raw[pos + 2], raw[pos + 3]]) as usize;
        let chunk_type = &raw[pos + 4..pos + 8];
        let next = pos.checked_add(12)?.checked_add(chunk_len)?;
        if next > raw.len() {
            return None;
        }
        if chunk_type == b"IHDR"
            || chunk_type == b"PLTE"
            || chunk_type == b"IDAT"
            || chunk_type == b"IEND"
        {
            let expected_crc = u32::from_be_bytes([
                raw[next - 4],
                raw[next - 3],
                raw[next - 2],
                raw[next - 1],
            ]);
            let actual_crc = copybox_core::full_data_backup::crc32_ieee(&raw[pos + 4..next - 4]);
            if actual_crc != expected_crc {
                return None;
            }
        }
        if chunk_type == b"IDAT" && chunk_len > 0 {
            has_idat = true;
        }
        if chunk_type == b"IEND" {
            if chunk_len != 0 || !has_idat {
                return None;
            }
            return Some((w as i32, h as i32, &raw[..next]));
        }
        pos = next;
    }
    None
}

/// Fast WIC probe to ensure a raw clipboard PNG is genuinely decodable by Windows Imaging Component
/// (verifies both header dimensions AND decodes the first scanline to catch corrupt zlib/IDAT payloads).
pub(crate) fn probe_png_decodable_with_wic(bytes: &[u8]) -> Option<(i32, i32)> {
    if bytes.is_empty() || bytes.len() > 64 * 1024 * 1024 {
        return None;
    }
    let (_, _, trimmed) = parse_and_trim_png_bytes(bytes)?;
    let _com = ComThreadGuard::enter();
    unsafe {
        let wic: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_ALL).ok()?;
        let wic_stream = wic.CreateStream().ok()?;
        wic_stream.InitializeFromMemory(trimmed).ok()?;
        let decoder = wic
            .CreateDecoderFromStream(&wic_stream, ptr::null(), WICDecodeMetadataCacheOnLoad)
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let (mut w, mut h) = (0u32, 0u32);
        frame.GetSize(&mut w, &mut h).ok()?;
        if w == 0
            || h == 0
            || w > 16384
            || h > 16384
            || (w as u64).saturating_mul(h as u64) > MAX_CLIPBOARD_IMAGE_PIXELS
        {
            return None;
        }
        let row_bytes = (w as usize).checked_mul(4)?;
        let conv = wic.CreateFormatConverter().ok()?;
        conv.Initialize(
            &frame,
            &GUID_WICPixelFormat32bppBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )
        .ok()?;
        let mut first_row = vec![0u8; row_bytes];
        let rc = WICRect {
            X: 0,
            Y: 0,
            Width: w as i32,
            Height: 1,
        };
        conv.CopyPixels(&rc, row_bytes as u32, &mut first_row).ok()?;
        Some((w as i32, h as i32))
    }
}

/// Encodes top-down straight 32bpp BGRA pixels into a standard bottom-up `CF_DIBV5` buffer
/// (`BITMAPV5HEADER` with `BI_BITFIELDS`, explicit `bV5AlphaMask = 0xFF000000`, and `LCS_sRGB`),
/// preserving the full alpha channel for alpha-aware Win32/WPF/Paint.NET/GIMP/Office targets.
pub fn encode_bgra_to_dibv5_bytes(w: i32, h: i32, bgra: &[u8]) -> Option<Vec<u8>> {
    if w <= 0 || h <= 0 || w > 16384 || h > 16384 {
        return None;
    }
    let stride = (w as usize).checked_mul(4)?;
    let pixel_bytes = stride.checked_mul(h as usize)?;
    if bgra.len() < pixel_bytes {
        return None;
    }
    let hdr_sz = size_of::<BITMAPV5HEADER>();
    let total = hdr_sz.checked_add(pixel_bytes)?;
    let mut out = Vec::new();
    out.try_reserve_exact(total).ok()?;
    out.resize(total, 0u8);

    const LCS_SRGB: u32 = 0x7352_4742; // 'sRGB'
    const LCS_GM_IMAGES: u32 = 4;
    let bv5 = BITMAPV5HEADER {
        bV5Size: hdr_sz as u32,
        bV5Width: w,
        bV5Height: h, // positive = bottom-up DIB
        bV5Planes: 1,
        bV5BitCount: 32,
        bV5Compression: BI_BITFIELDS,
        bV5SizeImage: pixel_bytes as u32,
        bV5RedMask: 0x00FF_0000,
        bV5GreenMask: 0x0000_FF00,
        bV5BlueMask: 0x0000_00FF,
        bV5AlphaMask: 0xFF00_0000,
        bV5CSType: LCS_SRGB,
        bV5Intent: LCS_GM_IMAGES,
        ..Default::default()
    };
    unsafe {
        ptr::write_unaligned(out.as_mut_ptr() as *mut BITMAPV5HEADER, bv5);
        let pix_dst = out.as_mut_ptr().add(hdr_sz);
        for row in 0..(h as usize) {
            let src_row = (h as usize - 1 - row) * stride;
            ptr::copy_nonoverlapping(
                bgra.as_ptr().add(src_row),
                pix_dst.add(row * stride),
                stride,
            );
        }
    }
    Some(out)
}

/// Encodes top-down straight 32bpp BGRA pixels into a legacy bottom-up 32bpp `CF_DIB` buffer
/// (`BITMAPINFOHEADER` + `BI_RGB`). When the source image contains transparent/semi-transparent pixels,
/// composites them cleanly over white for legacy apps that only read `CF_DIB` and ignore alpha (avoiding
/// black corners in old MS Paint / legacy Win32 editors), while alpha-capable apps receive lossless
/// transparency via `"PNG"` and `CF_DIBV5`.
pub fn encode_bgra_to_dib_bytes(w: i32, h: i32, bgra: &[u8]) -> Option<Vec<u8>> {
    if w <= 0 || h <= 0 || w > 16384 || h > 16384 {
        return None;
    }
    let stride = (w as usize).checked_mul(4)?;
    let pixel_bytes = stride.checked_mul(h as usize)?;
    if bgra.len() < pixel_bytes {
        return None;
    }
    let hdr_sz = size_of::<BITMAPINFOHEADER>();
    let total = hdr_sz.checked_add(pixel_bytes)?;
    let mut out = Vec::new();
    out.try_reserve_exact(total).ok()?;
    out.resize(total, 0u8);

    let bih = BITMAPINFOHEADER {
        biSize: hdr_sz as u32,
        biWidth: w,
        biHeight: h, // positive = bottom-up DIB (maximally compatible with legacy Win32/Paint/Office)
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB.0,
        biSizeImage: pixel_bytes as u32,
        ..Default::default()
    };
    let has_transparency = bgra[..pixel_bytes].chunks_exact(4).any(|px| px[3] < 255);
    unsafe {
        ptr::write_unaligned(out.as_mut_ptr() as *mut BITMAPINFOHEADER, bih);
        let pix_dst = out.as_mut_ptr().add(hdr_sz);
        if !has_transparency {
            for row in 0..(h as usize) {
                let src_row = (h as usize - 1 - row) * stride;
                ptr::copy_nonoverlapping(
                    bgra.as_ptr().add(src_row),
                    pix_dst.add(row * stride),
                    stride,
                );
            }
        } else {
            for row in 0..(h as usize) {
                let src_row = (h as usize - 1 - row) * stride;
                let src_slice = &bgra[src_row..src_row + stride];
                let dst_slice = std::slice::from_raw_parts_mut(pix_dst.add(row * stride), stride);
                for (s, d) in src_slice.chunks_exact(4).zip(dst_slice.chunks_exact_mut(4)) {
                    let a = s[3] as u32;
                    if a == 255 {
                        d.copy_from_slice(s);
                    } else if a == 0 {
                        d[0] = 255;
                        d[1] = 255;
                        d[2] = 255;
                        d[3] = 255;
                    } else {
                        let inv = 255 - a;
                        d[0] = ((s[0] as u32 * a + 255 * inv + 127) / 255) as u8;
                        d[1] = ((s[1] as u32 * a + 255 * inv + 127) / 255) as u8;
                        d[2] = ((s[2] as u32 * a + 255 * inv + 127) / 255) as u8;
                        d[3] = 255;
                    }
                }
            }
        }
    }
    Some(out)
}

/// Prepared multi-format clipboard & drag-and-drop image payloads:
/// 1. `png_bytes` (`"PNG"`): lossless original/encoded PNG with full alpha transparency
/// 2. `dibv5_bytes` (`CF_DIBV5`): 32bpp `BITMAPV5HEADER` preserving full alpha channel
/// 3. `dib_bytes` (`CF_DIB`): legacy 32bpp bottom-up DIB (white-composited if transparent)
pub struct ClipboardImagePayloads {
    pub width: i32,
    pub height: i32,
    pub png_bytes: Vec<u8>,
    pub dibv5_bytes: Vec<u8>,
    pub dib_bytes: Vec<u8>,
}

/// Reads an image file once (with full delete-share so File Explorer never sees a lock) and prepares
/// `"PNG"`, `CF_DIBV5`, and `CF_DIB` payloads ready for clipboard write-back or OLE Drag & Drop.
pub fn prepare_image_file_clipboard_payloads(path: &Path) -> Option<ClipboardImagePayloads> {
    let raw_file = read_file_bytes_delete_safe(path, 64 * 1024 * 1024)?;
    let (w, h, bgra) = decode_image_bytes_bgra(&raw_file)?;
    if w <= 0 || h <= 0 {
        return None;
    }
    // Reuse original lossless PNG bytes directly when the file on disk is already a valid PNG
    // (preserving alpha, ICC color profile, DPI `pHYs`, and skipping WIC re-compression overhead).
    let png_bytes = if let Some((pw, ph, trimmed)) = parse_and_trim_png_bytes(&raw_file) {
        if pw == w && ph == h {
            trimmed.to_vec()
        } else {
            encode_bgra_to_png(w as u32, h as u32, &bgra)?
        }
    } else {
        encode_bgra_to_png(w as u32, h as u32, &bgra)?
    };
    drop(raw_file);
    let dibv5_bytes = encode_bgra_to_dibv5_bytes(w, h, &bgra)?;
    let dib_bytes = encode_bgra_to_dib_bytes(w, h, &bgra)?;
    Some(ClipboardImagePayloads {
        width: w,
        height: h,
        png_bytes,
        dibv5_bytes,
        dib_bytes,
    })
}

/// Loads a local image file as valid `"PNG"` bytes. If the file on disk is already a valid,
/// WIC-decodable PNG, returns the exact original bytes directly (zero full-bitmap decode!).
pub fn load_image_file_png_bytes(path: &Path) -> Option<(i32, i32, Vec<u8>)> {
    let raw_file = read_file_bytes_delete_safe(path, 64 * 1024 * 1024)?;
    if let Some((pw, ph, trimmed)) = parse_and_trim_png_bytes(&raw_file) {
        if probe_png_decodable_with_wic(trimmed).is_some() {
            return Some((pw, ph, trimmed.to_vec()));
        }
    }
    let (w, h, bgra) = decode_image_bytes_bgra(&raw_file)?;
    drop(raw_file);
    if w <= 0 || h <= 0 {
        return None;
    }
    let png = encode_bgra_to_png(w as u32, h as u32, &bgra)?;
    Some((w, h, png))
}

/// Decodes a local image via WIC into 32bpp `CF_DIBV5` bytes preserving the full alpha channel.
pub fn encode_image_file_to_dibv5_bytes(path: &Path) -> Option<(i32, i32, Vec<u8>)> {
    let (w, h, bgra) = decode_image_file_bgra(path)?;
    let out = encode_bgra_to_dibv5_bytes(w, h, &bgra)?;
    Some((w, h, out))
}

/// Decodes a local PNG/JPG image via WIC into standard bottom-up 32bpp CF_DIB bytes
/// (BITMAPINFOHEADER + bottom-up pixels), ready for legacy clipboard or OLE Drag & Drop fallback.
pub fn encode_image_file_to_dib_bytes(path: &Path) -> Option<(i32, i32, Vec<u8>)> {
    let (w, h, bgra) = decode_image_file_bgra(path)?;
    let out = encode_bgra_to_dib_bytes(w, h, &bgra)?;
    Some((w, h, out))
}

unsafe fn set_clipboard_bytes_locked(fmt_id: u32, data: &[u8]) -> bool {
    if fmt_id == 0 || data.is_empty() {
        return false;
    }
    match GlobalAlloc(GMEM_MOVEABLE, data.len()) {
        Ok(hmem) => {
            let dst = GlobalLock(hmem) as *mut u8;
            if !dst.is_null() {
                ptr::copy_nonoverlapping(data.as_ptr(), dst, data.len());
                let _ = GlobalUnlock(hmem);
                let ok = SetClipboardData(fmt_id, HANDLE(hmem.0)).is_ok();
                if !ok {
                    let _ = GlobalFree(hmem);
                }
                ok
            } else {
                let _ = GlobalFree(hmem);
                false
            }
        }
        Err(_) => false,
    }
}

/// Places a local image on the Windows clipboard in a single atomic multi-format transaction:
/// 1. `"PNG"` (lossless full-alpha PNG — preferred by WPS, Word, PPT, Chrome, WeChat, QQ, Figma, PS)
/// 2. `CF_DIBV5` (32bpp `BITMAPV5HEADER` with explicit `bV5AlphaMask` — preferred by Paint.NET/GIMP/WPF)
/// 3. `CF_DIB` (32bpp bottom-up fallback composited over white for legacy non-alpha Win32 apps)
/// Encodes and immediately drops each format sequentially to cut peak RAM usage by >50% on 4K images.
pub fn set_clipboard_image_file(path: &Path) -> Option<(i32, i32)> {
    let raw_file = read_file_bytes_delete_safe(path, 64 * 1024 * 1024)?;
    let (w, h, bgra) = decode_image_bytes_bgra(&raw_file)?;
    if w <= 0 || h <= 0 {
        return None;
    }
    let png_bytes = if let Some((pw, ph, trimmed)) = parse_and_trim_png_bytes(&raw_file) {
        if pw == w && ph == h {
            trimmed.to_vec()
        } else {
            encode_bgra_to_png(w as u32, h as u32, &bgra)?
        }
    } else {
        encode_bgra_to_png(w as u32, h as u32, &bgra)?
    };
    drop(raw_file);

    if !open_clipboard_retry(None) {
        return None;
    }
    unsafe {
        let _ = EmptyClipboard();
        let png_ok = set_clipboard_bytes_locked(cf_png_format_id(), &png_bytes);
        drop(png_bytes);

        let v5_ok = if let Some(dibv5) = encode_bgra_to_dibv5_bytes(w, h, &bgra) {
            set_clipboard_bytes_locked(CF_DIBV5.0 as u32, &dibv5)
        } else {
            false
        };

        let dib_ok = if let Some(dib) = encode_bgra_to_dib_bytes(w, h, &bgra) {
            set_clipboard_bytes_locked(CF_DIB.0 as u32, &dib)
        } else {
            false
        };
        drop(bgra);
        let _ = CloseClipboard();
        if png_ok || v5_ok || dib_ok {
            Some((w, h))
        } else {
            None
        }
    }
}

/// Captures current clipboard contents with full v3.9.0 parity + mega-payload OOM protection:
/// - Skips paused / internal writes / blacklisted privacy processes
/// - Prioritizes real text over bitmap preview (fixes PPTX/Office rich text copy)
/// - Rejects >4 MiB text BEFORE UTF-8 allocation and NEVER falls back to Excel CF_DIB rendering
/// - Fixes 32bpp DIB all-zero Alpha channel from GDI / WeChat / QQ screenshots
pub fn capture_current_clipboard(
    settings: &AppSettings,
    guard: &ClipboardGuard,
) -> Option<ClipboardItem> {
    match capture_current_clipboard_ex(settings, guard) {
        ClipboardCaptureResult::Captured(it) => Some(it),
        ClipboardCaptureResult::SkippedTooLarge { .. } | ClipboardCaptureResult::None => None,
    }
}

pub fn capture_current_clipboard_ex(
    settings: &AppSettings,
    guard: &ClipboardGuard,
) -> ClipboardCaptureResult {
    if guard.is_paused.load(Ordering::Relaxed) || guard.is_suppressed() {
        return ClipboardCaptureResult::None;
    }

    let (source_app, source_proc) = get_foreground_window_info();
    if is_process_blacklisted(&source_proc, settings) {
        return ClipboardCaptureResult::None;
    }

    if !open_clipboard_retry(None) {
        return ClipboardCaptureResult::None;
    }

    enum RawClip {
        Text {
            text: String,
            rich: Vec<RichFormatPayload>,
        },
        Png {
            w: i32,
            h: i32,
            png_bytes: Vec<u8>,
            from_primary_png: bool,
        },
        Image { w: i32, h: i32, bgra: Vec<u8> },
        Files(Vec<String>),
        TooLarge { utf16_bytes: usize },
        None,
    }

    let raw = unsafe {
        let has_text = IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).is_ok();
        let cf_png = cf_png_format_id();
        let cf_img_png = cf_image_png_mime_id();
        let has_png = (cf_png != 0 && IsClipboardFormatAvailable(cf_png).is_ok())
            || (cf_img_png != 0 && IsClipboardFormatAvailable(cf_img_png).is_ok());
        let has_dib = IsClipboardFormatAvailable(CF_DIBV5.0 as u32).is_ok()
            || IsClipboardFormatAvailable(CF_DIB.0 as u32).is_ok();
        let has_image = has_png || has_dib;
        let has_files = IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_ok();

        let extract_img = || -> RawClip {
            match extract_image_locked() {
                Some(ExtractedClipImage::Png {
                    w,
                    h,
                    png_bytes,
                    from_primary_png,
                }) => RawClip::Png {
                    w,
                    h,
                    png_bytes,
                    from_primary_png,
                },
                Some(ExtractedClipImage::Bgra { w, h, bgra }) => RawClip::Image { w, h, bgra },
                None => RawClip::None,
            }
        };

        let extracted = if has_text && !has_files {
            match read_unicode_text_locked() {
                UnicodeReadOutcome::Text(t) => {
                    if let Some(clean_item_text) = filter_text_candidate(t, &source_proc, has_image) {
                        let rich =
                            capture_rich_formats_locked(&clean_item_text, &source_proc, settings);
                        RawClip::Text {
                            text: clean_item_text,
                            rich,
                        }
                    } else if has_image {
                        extract_img()
                    } else {
                        RawClip::None
                    }
                }
                UnicodeReadOutcome::TooLarge { utf16_bytes } => {
                    // Intentionally oversized text (e.g. massive Excel sheet copy):
                    // NEVER fall back to PNG/CF_DIB, which would force Excel to render a giant bitmap!
                    RawClip::TooLarge { utf16_bytes }
                }
                UnicodeReadOutcome::Empty => {
                    if has_image {
                        extract_img()
                    } else {
                        RawClip::None
                    }
                }
                UnicodeReadOutcome::Unavailable => {
                    // When Excel/WPS fails or times out rendering CF_UNICODETEXT for a huge range,
                    // do NOT hammer it again by requesting PNG/CF_DIB.
                    if has_image && !is_spreadsheet_process(&source_proc) {
                        extract_img()
                    } else {
                        RawClip::None
                    }
                }
            }
        } else if has_files {
            let files = read_hdrop_locked();
            // When chat/browser apps copy an inline image they may place BOTH PNG/CF_DIB and a transient
            // temp image file in CF_HDROP; prefer Image (permanent local cache + OCR) ONLY for that case.
            // For all real file copies (Explorer, Everything, folders, docs, multi-file, etc.), keep File!
            if has_image && is_transient_chat_image_file(&files, &source_proc) {
                match extract_img() {
                    RawClip::None => {
                        if files.is_empty() {
                            RawClip::None
                        } else {
                            RawClip::Files(files)
                        }
                    }
                    img => img,
                }
            } else if !files.is_empty() {
                RawClip::Files(files)
            } else if has_image {
                extract_img()
            } else {
                RawClip::None
            }
        } else if has_image {
            extract_img()
        } else if has_text {
            match read_unicode_text_locked() {
                UnicodeReadOutcome::Text(t) => {
                    filter_text_candidate(t, &source_proc, false).map_or(RawClip::None, |clean| {
                        let rich = capture_rich_formats_locked(&clean, &source_proc, settings);
                        RawClip::Text { text: clean, rich }
                    })
                }
                UnicodeReadOutcome::TooLarge { utf16_bytes } => RawClip::TooLarge { utf16_bytes },
                UnicodeReadOutcome::Empty | UnicodeReadOutcome::Unavailable => RawClip::None,
            }
        } else {
            RawClip::None
        };

        let _ = CloseClipboard();
        extracted
    };

    match raw {
        RawClip::TooLarge { utf16_bytes } => {
            ClipboardCaptureResult::SkippedTooLarge { utf16_bytes }
        }
        RawClip::Text { text, rich } => {
            // Upgrade copied existing local file/folder path(s) (e.g. Explorer Ctrl+Shift+C "Copy as path")
            // directly into a full-featured File card when enabled, sharing identical normalized content & SHA-256.
            if settings.detect_text_file_paths && text.len() <= 65_536 {
                if let Some(files) = extract_existing_local_file_paths(&text) {
                    return build_file_clipboard_item(files, source_app, source_proc)
                        .map_or(ClipboardCaptureResult::None, ClipboardCaptureResult::Captured);
                }
            }
            let hash = sha256_hex(text.as_bytes());
            let itype = classify_text_item_type(&text);
            let is_code = itype == "Code";
            let mut rich_mask = 0u32;
            let mut rich_bytes = 0i64;
            for rf in &rich {
                let b = rf.mask_bit();
                if b != 0 && !rf.raw_bytes.is_empty() {
                    rich_mask |= b;
                    rich_bytes = rich_bytes.saturating_add(rf.raw_bytes.len() as i64);
                }
            }
            let _ = (RICH_FMT_HTML, RICH_FMT_RTF);
            let mut summary = String::with_capacity(96);
            let mut sc = 0usize;
            let mut prev_ws = true;
            let mut truncated = false;
            for ch in text.chars() {
                if ch.is_whitespace() {
                    if !prev_ws {
                        if sc >= 80 {
                            truncated = true;
                            break;
                        }
                        summary.push(' ');
                        sc += 1;
                        prev_ws = true;
                    }
                } else {
                    if sc >= 80 {
                        truncated = true;
                        break;
                    }
                    summary.push(ch);
                    sc += 1;
                    prev_ws = false;
                }
            }
            let trimmed_end = summary.trim_end().len();
            summary.truncate(trimmed_end);
            if truncated {
                summary.push_str("...");
            }
            let summary = if is_code {
                format!("[代码] {summary}")
            } else {
                summary
            };
            ClipboardCaptureResult::Captured(ClipboardItem {
                item_type: itype.to_string(),
                char_count: text.chars().count() as i64,
                content: text,
                summary,
                source_app,
                source_process: source_proc,
                created_at: now_iso_string(),
                sha256: hash,
                rich_format_mask: rich_mask,
                rich_total_bytes: rich_bytes,
                pending_rich_formats: rich,
                ..Default::default()
            })
        }
        RawClip::Png {
            w,
            h,
            png_bytes,
            from_primary_png,
        } => {
            if guard.matches_recent_internal_image(w, h) {
                return ClipboardCaptureResult::None;
            }
            if let Some((vw, vh)) = probe_png_decodable_with_wic(&png_bytes) {
                if guard.matches_recent_internal_image(vw, vh) {
                    return ClipboardCaptureResult::None;
                }
                return save_captured_png_item(vw, vh, png_bytes, settings, source_app, source_proc);
            }
            // Primary PNG payload had a corrupt IDAT/zlib stream: fall back to `"image/png"` or
            // `CF_DIBV5`/`CF_DIB` instead of silently dropping the screenshot!
            if !open_clipboard_retry(None) {
                return ClipboardCaptureResult::None;
            }
            let (alt_png, alt_dib) = unsafe {
                let p = if from_primary_png {
                    extract_png_format_locked(cf_image_png_mime_id())
                } else {
                    None
                };
                let d = extract_dib_locked();
                let _ = CloseClipboard();
                (p, d)
            };
            if let Some((_, _, alt_bytes)) = alt_png {
                if let Some((vw, vh)) = probe_png_decodable_with_wic(&alt_bytes) {
                    if guard.matches_recent_internal_image(vw, vh) {
                        return ClipboardCaptureResult::None;
                    }
                    return save_captured_png_item(
                        vw,
                        vh,
                        alt_bytes,
                        settings,
                        source_app,
                        source_proc,
                    );
                }
            }
            if let Some((dw, dh, mut bgra)) = alt_dib {
                if guard.matches_recent_internal_image(dw, dh) {
                    return ClipboardCaptureResult::None;
                }
                fix_dib_zero_alpha(&mut bgra);
                if let Some(enc) = encode_bgra_to_png(dw as u32, dh as u32, &bgra) {
                    return save_captured_png_item(dw, dh, enc, settings, source_app, source_proc);
                }
            }
            ClipboardCaptureResult::None
        }
        RawClip::Image { w, h, mut bgra } => {
            if guard.matches_recent_internal_image(w, h) {
                return ClipboardCaptureResult::None;
            }
            fix_dib_zero_alpha(&mut bgra);
            let Some(png_bytes) = encode_bgra_to_png(w as u32, h as u32, &bgra) else {
                return ClipboardCaptureResult::None;
            };
            save_captured_png_item(w, h, png_bytes, settings, source_app, source_proc)
        }
        RawClip::Files(files) => build_file_clipboard_item(files, source_app, source_proc)
            .map_or(ClipboardCaptureResult::None, ClipboardCaptureResult::Captured),
        RawClip::None => ClipboardCaptureResult::None,
    }
}

fn save_captured_png_item(
    w: i32,
    h: i32,
    png_bytes: Vec<u8>,
    settings: &AppSettings,
    source_app: String,
    source_proc: String,
) -> ClipboardCaptureResult {
    let hash = sha256_hex(&png_bytes);
    let storage = Path::new(&settings.storage_directory);
    let images_dir = storage.join("images");
    let _ = fs::create_dir_all(&images_dir);
    let rel_path = format!("images\\{hash}.png");
    let full_path = images_dir.join(format!("{hash}.png"));
    if !full_path.exists() {
        let tmp_path = images_dir.join(format!("{hash}.{}.tmp", std::process::id()));
        let saved = if fs::write(&tmp_path, &png_bytes).is_ok() {
            if fs::rename(&tmp_path, &full_path).is_ok() {
                true
            } else {
                let _ = fs::remove_file(&tmp_path);
                full_path.exists() || fs::write(&full_path, &png_bytes).is_ok()
            }
        } else {
            let _ = fs::remove_file(&tmp_path);
            false
        };
        if !saved {
            return ClipboardCaptureResult::None;
        }
    }
    ClipboardCaptureResult::Captured(ClipboardItem {
        item_type: "Image".to_string(),
        content: rel_path,
        full_image_path: full_path.to_string_lossy().into_owned(),
        summary: format!("[截图/图片] {w} × {h} px"),
        source_app,
        source_process: source_proc,
        created_at: now_iso_string(),
        sha256: hash,
        char_count: png_bytes.len() as i64,
        ..Default::default()
    })
}

fn build_file_clipboard_item(
    files: Vec<String>,
    source_app: String,
    source_process: String,
) -> Option<ClipboardItem> {
    let first_raw = files.first()?;
    let content = files.join("\r\n");
    let hash = sha256_hex(content.as_bytes());
    let first_path = Path::new(first_raw);
    let first_name = first_path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| first_raw.clone());
    let is_unc = first_raw.starts_with(r"\\");
    let summary = if files.len() == 1 {
        if !is_unc && first_path.is_dir() {
            format!("[文件夹] {first_name}")
        } else {
            format!("[文件] {first_name}")
        }
    } else {
        format!("[文件列表] {first_name} 等 {} 项", files.len())
    };
    Some(ClipboardItem {
        item_type: "File".to_string(),
        char_count: content.chars().count() as i64,
        content,
        summary,
        source_app,
        source_process,
        created_at: now_iso_string(),
        sha256: hash,
        ..Default::default()
    })
}

fn is_transient_chat_image_file(files: &[String], source_proc: &str) -> bool {
    if files.len() != 1 {
        return false;
    }
    let proc_l = source_proc.to_ascii_lowercase();
    let is_chat_or_browser = [
        "wechat", "weixin", "qq", "tim", "dingtalk", "feishu", "lark", "telegram", "discord",
        "msedge", "chrome", "firefox",
    ]
    .iter()
    .any(|k| proc_l.contains(k));
    if !is_chat_or_browser {
        return false;
    }
    let p_low = files[0].to_ascii_lowercase();
    let is_img = [".png", ".jpg", ".jpeg", ".bmp", ".webp", ".gif"]
        .iter()
        .any(|ext| p_low.ends_with(ext));
    let is_temp = p_low.contains(r"\temp\")
        || p_low.contains(r"\cache\")
        || p_low.contains(r"\msgattach\")
        || p_low.contains(r"\filestorage\image\");
    is_img && is_temp
}

/// Zero-amplification text candidate filter: takes ownership of `raw` so multi-megabyte
/// Excel/TSV pastes never trigger 5–6× duplicate heap allocations (`replace`/`trim`/`to_ascii_lowercase`).
fn filter_text_candidate(raw: String, source_proc: &str, has_bitmap: bool) -> Option<String> {
    let is_invisible = |c: char| c.is_whitespace() || c == '\u{FFFC}' || c == '\u{200B}';

    // Find byte span of visible content in O(leading + trailing whitespace), zero allocation.
    let first_vis = raw.char_indices().find(|&(_, c)| !is_invisible(c))?.0;
    let last_vis_end = raw
        .char_indices()
        .rev()
        .find(|&(_, c)| !is_invisible(c))
        .map(|(idx, c)| idx + c.len_utf8())?;

    // Placeholder / internal image path / single-line local image path rules can only match
    // short visible strings; skip allocating `visible` / `lower` for multi-KB/MB payloads!
    let vis_span = &raw[first_vis..last_vis_end];
    if vis_span.len() <= 512 {
        let visible = if vis_span.contains('\u{FFFC}') || vis_span.contains('\u{200B}') {
            std::borrow::Cow::Owned(vis_span.replace(['\u{FFFC}', '\u{200B}'], ""))
        } else {
            std::borrow::Cow::Borrowed(vis_span)
        };
        if visible.is_empty() {
            return None;
        }

        let lower = visible.to_ascii_lowercase();
        if (lower.starts_with("images\\") || lower.starts_with("images/")) && lower.ends_with(".png")
        {
            return None;
        }
        if source_proc.eq_ignore_ascii_case("CopyBox") && lower.starts_with("images") {
            return None;
        }

        if has_bitmap {
            if lower == "[图片]" || lower == "[image]" {
                return None;
            }
            if !visible.contains('\n')
                && (visible.starts_with("\\\\") || visible.get(1..3) == Some(":\\"))
                && [".png", ".jpg", ".jpeg", ".gif", ".bmp", ".webp", ".ico"]
                    .iter()
                    .any(|ext| lower.ends_with(ext))
            {
                return None;
            }
        }
    }

    if raw.contains('\u{000B}') {
        Some(raw.replace("\r\u{000B}", "\r\n").replace('\u{000B}', "\r\n"))
    } else {
        Some(raw)
    }
}

/// Decodes a NUL-terminated UTF-16 slice into UTF-8 while strictly enforcing `max_utf8_bytes`
/// BEFORE allocating the output `String` (zero-alloc early reject on multi-tens-of-MB Excel dumps).
fn decode_utf16_bounded(slice: &[u16], max_utf8_bytes: usize) -> UnicodeReadOutcome {
    // Every UTF-16 code unit maps to at least 1 UTF-8 byte (surrogate pairs: 2 units -> 4 bytes;
    // BMP: 1 unit -> 1..3 bytes), so > max_utf8_bytes units before NUL is guaranteed oversized.
    let probe_limit = slice.len().min(max_utf8_bytes.saturating_add(1));
    let probe = &slice[..probe_limit];
    let len = match probe.iter().position(|&c| c == 0) {
        Some(pos) => pos,
        None if slice.len() > max_utf8_bytes => {
            return UnicodeReadOutcome::TooLarge {
                utf16_bytes: slice.len().saturating_mul(2),
            };
        }
        None => probe.len(),
    };
    if len == 0 {
        return UnicodeReadOutcome::Empty;
    }

    let valid = &slice[..len];
    let mut utf8_bytes = 0usize;
    for res in std::char::decode_utf16(valid.iter().copied()) {
        let ch = res.unwrap_or('\u{FFFD}');
        utf8_bytes = utf8_bytes.saturating_add(ch.len_utf8());
        if utf8_bytes > max_utf8_bytes {
            return UnicodeReadOutcome::TooLarge {
                utf16_bytes: valid.len().saturating_mul(2),
            };
        }
    }

    let mut s = String::new();
    if s.try_reserve_exact(utf8_bytes).is_err() {
        return UnicodeReadOutcome::TooLarge {
            utf16_bytes: valid.len().saturating_mul(2),
        };
    }
    for res in std::char::decode_utf16(valid.iter().copied()) {
        s.push(res.unwrap_or('\u{FFFD}'));
    }
    UnicodeReadOutcome::Text(s)
}

unsafe fn read_unicode_text_locked() -> UnicodeReadOutcome {
    let Ok(h) = GetClipboardData(CF_UNICODETEXT.0 as u32) else {
        return UnicodeReadOutcome::Unavailable;
    };
    let hmem = HGLOBAL(h.0);
    let sz = GlobalSize(hmem);
    if sz < 2 {
        return UnicodeReadOutcome::Empty;
    }
    let p = GlobalLock(hmem) as *const u16;
    if p.is_null() {
        return UnicodeReadOutcome::Unavailable;
    }
    let _unlock = GlobalLockGuard(hmem);
    let slice = std::slice::from_raw_parts(p, sz / 2);
    decode_utf16_bounded(slice, MAX_CAPTURE_TEXT_BYTES)
}

unsafe fn read_hdrop_locked() -> Vec<String> {
    let mut out = Vec::new();
    let Ok(h) = GetClipboardData(CF_HDROP.0 as u32) else {
        return out;
    };
    let hdrop = HDROP(h.0);
    let count = DragQueryFileW(hdrop, 0xFFFF_FFFF, None);
    for i in 0..count {
        let len = DragQueryFileW(hdrop, i, None) as usize;
        if len > 0 {
            let mut buf = vec![0u16; len + 1];
            DragQueryFileW(hdrop, i, Some(&mut buf));
            out.push(String::from_utf16_lossy(&buf[..len]));
        }
    }
    out
}

struct GlobalLockGuard(HGLOBAL);
impl Drop for GlobalLockGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = GlobalUnlock(self.0);
        }
    }
}

enum ExtractedClipImage {
    Png {
        w: i32,
        h: i32,
        png_bytes: Vec<u8>,
        from_primary_png: bool,
    },
    Bgra { w: i32, h: i32, bgra: Vec<u8> },
}

unsafe fn extract_png_format_locked(fmt_id: u32) -> Option<(i32, i32, Vec<u8>)> {
    if fmt_id == 0 || IsClipboardFormatAvailable(fmt_id).is_err() {
        return None;
    }
    let h = GetClipboardData(fmt_id).ok()?;
    let hmem = HGLOBAL(h.0);
    let total_sz = GlobalSize(hmem);
    if total_sz < 45 || total_sz > 64 * 1024 * 1024 {
        return None;
    }
    let base = GlobalLock(hmem) as *const u8;
    if base.is_null() {
        return None;
    }
    let _unlock = GlobalLockGuard(hmem);
    let slice = std::slice::from_raw_parts(base, total_sz);
    let (w, h, trimmed) = parse_and_trim_png_bytes(slice)?;
    let mut out = Vec::new();
    out.try_reserve_exact(trimmed.len()).ok()?;
    out.extend_from_slice(trimmed);
    Some((w, h, out))
}

/// Extracts clipboard image in lossless-alpha-first priority order:
/// `"PNG"` -> `"image/png"` -> `CF_DIBV5` -> `CF_DIB`.
/// Modern screenshot tools (Snipaste, PixPin, Windows Snipping Tool, WeChat, WPS, Figma, Chrome)
/// put true transparent RGBA in `"PNG"` while pre-compositing `CF_DIB` over white for legacy apps.
unsafe fn extract_image_locked() -> Option<ExtractedClipImage> {
    let primary_id = cf_png_format_id();
    if let Some((w, h, png_bytes)) = extract_png_format_locked(primary_id) {
        return Some(ExtractedClipImage::Png {
            w,
            h,
            png_bytes,
            from_primary_png: true,
        });
    }
    if let Some((w, h, png_bytes)) = extract_png_format_locked(cf_image_png_mime_id()) {
        return Some(ExtractedClipImage::Png {
            w,
            h,
            png_bytes,
            from_primary_png: false,
        });
    }
    extract_dib_locked().map(|(w, h, bgra)| ExtractedClipImage::Bgra { w, h, bgra })
}

unsafe fn extract_dib_locked() -> Option<(i32, i32, Vec<u8>)> {
    if let Ok(h) = GetClipboardData(CF_DIBV5.0 as u32) {
        if let Some(img) = extract_dib_from_handle(h) {
            return Some(img);
        }
    }
    let h = GetClipboardData(CF_DIB.0 as u32).ok()?;
    extract_dib_from_handle(h)
}

#[inline]
fn extract_channel_u8(pixel: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let max_val = mask >> shift;
    let val = (pixel & mask) >> shift;
    if max_val == 255 {
        val as u8
    } else if max_val == 0 {
        0
    } else {
        ((val as u64 * 255 + (max_val as u64 / 2)) / max_val as u64) as u8
    }
}

/// Inspects 32bpp `BI_BITFIELDS` channel masks (from `BITMAPV2`/`BITMAPV3`/`BITMAPV4`/`BITMAPV5`
/// headers or the 3 trailing DWORDs after `BITMAPINFOHEADER`). Returns `Some((r, g, b, a))`.
fn read_dib32_bitfield_masks(dib: &[u8], hdr_sz: usize, compression: u32) -> Option<(u32, u32, u32, u32)> {
    if compression != BI_BITFIELDS.0 {
        return None;
    }
    // BITMAPV3INFOHEADER (56), BITMAPV4HEADER (108), BITMAPV5HEADER (124) all store RGBA masks at 40..56
    if hdr_sz >= 56 && dib.len() >= 56 {
        let r = u32::from_le_bytes([dib[40], dib[41], dib[42], dib[43]]);
        let g = u32::from_le_bytes([dib[44], dib[45], dib[46], dib[47]]);
        let b = u32::from_le_bytes([dib[48], dib[49], dib[50], dib[51]]);
        let a = u32::from_le_bytes([dib[52], dib[53], dib[54], dib[55]]);
        return Some((r, g, b, a));
    }
    // BITMAPV2INFOHEADER (52) or BITMAPINFOHEADER (40) + 3 trailing DWORD masks at 40..52
    if (hdr_sz >= 52 || hdr_sz == size_of::<BITMAPINFOHEADER>()) && dib.len() >= 52 {
        let r = u32::from_le_bytes([dib[40], dib[41], dib[42], dib[43]]);
        let g = u32::from_le_bytes([dib[44], dib[45], dib[46], dib[47]]);
        let b = u32::from_le_bytes([dib[48], dib[49], dib[50], dib[51]]);
        return Some((r, g, b, 0));
    }
    None
}

unsafe fn extract_dib_from_handle(h: HANDLE) -> Option<(i32, i32, Vec<u8>)> {
    let hmem = HGLOBAL(h.0);
    let total_sz = GlobalSize(hmem);
    if total_sz < size_of::<BITMAPINFOHEADER>() {
        return None;
    }
    let base = GlobalLock(hmem) as *const u8;
    if base.is_null() {
        return None;
    }
    let _unlock = GlobalLockGuard(hmem);
    let slice = std::slice::from_raw_parts(base, total_sz);
    let (w, h_abs, bgra) = parse_dib_24_32_to_bgra(slice, MAX_CLIPBOARD_IMAGE_PIXELS)?;
    Some((w as i32, h_abs as i32, bgra))
}

pub fn fix_dib_zero_alpha(bgra: &mut [u8]) {
    if bgra.len() < 4 {
        return;
    }
    let has_non_zero = bgra.chunks_exact(4).any(|px| px[3] > 0);
    if !has_non_zero {
        for px in bgra.chunks_exact_mut(4) {
            px[3] = 255;
        }
    }
}

#[cfg(test)]
pub(crate) static CLIPBOARD_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
static TMP_FILE_SEQ: AtomicU64 = AtomicU64::new(1);

#[cfg(test)]
fn unique_temp_file(prefix: &str, ext: &str) -> std::path::PathBuf {
    let seq = TMP_FILE_SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    std::env::temp_dir().join(format!("{prefix}_{nanos}_{seq}.{ext}"))
}

pub(crate) struct ComThreadGuard(bool);

impl ComThreadGuard {
    pub(crate) fn enter() -> Self {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        // S_OK or S_FALSE means this call initialized COM (or incremented its refcount) and must uninit.
        // RPC_E_CHANGED_MODE means STA is already active on this thread; COM calls still succeed, do NOT uninit.
        Self(hr.is_ok())
    }
}

impl Drop for ComThreadGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe {
                CoUninitialize();
            }
        }
    }
}

/// Fast-path parser for uncompressed 24bpp/32bpp `CF_DIB` / `CF_DIBV5` byte slices into top-down BGRA.
/// Enforces `max_pixels` BEFORE allocating any pixel buffer, and respects `BITMAPV2..V5` `BI_BITFIELDS`
/// channel masks as well as optional `biClrUsed` color tables.
fn parse_dib_24_32_to_bgra(dib: &[u8], max_pixels: u64) -> Option<(u32, u32, Vec<u8>)> {
    if dib.len() < size_of::<BITMAPINFOHEADER>() {
        return None;
    }
    let bih = unsafe { ptr::read_unaligned(dib.as_ptr() as *const BITMAPINFOHEADER) };
    let w = bih.biWidth;
    let h_signed = bih.biHeight;
    let h_abs = h_signed.checked_abs()?;
    let top_down = h_signed < 0;
    let bpp = bih.biBitCount;
    let hdr_sz = bih.biSize as usize;

    if w <= 0
        || h_abs <= 0
        || w > 16384
        || h_abs > 16384
        || (w as u64).saturating_mul(h_abs as u64) > max_pixels
        || (bpp != 24 && bpp != 32)
        || (bih.biCompression != BI_RGB.0 && bih.biCompression != BI_BITFIELDS.0)
        || hdr_sz < size_of::<BITMAPINFOHEADER>()
        || hdr_sz > dib.len()
    {
        return None;
    }

    let masks = if bpp == 32 {
        read_dib32_bitfield_masks(dib, hdr_sz, bih.biCompression)
    } else {
        None
    };

    let mut offset = hdr_sz;
    if bih.biCompression == BI_BITFIELDS.0 && hdr_sz == size_of::<BITMAPINFOHEADER>() {
        offset = offset.checked_add(12)?;
    }
    if bih.biClrUsed > 0 {
        offset = offset.checked_add((bih.biClrUsed as usize).checked_mul(4)?)?;
    }

    let wu = w as usize;
    let hu = h_abs as usize;
    let src_stride = (wu.checked_mul(bpp as usize)?.checked_add(31)? / 32).checked_mul(4)?;
    let total_needed = offset.checked_add(src_stride.checked_mul(hu)?)?;
    if total_needed > dib.len() {
        return None;
    }

    let dst_total = wu.checked_mul(hu)?.checked_mul(4)?;
    let mut bgra = Vec::new();
    bgra.try_reserve_exact(dst_total).ok()?;
    bgra.resize(dst_total, 0u8);
    for row in 0..hu {
        let src_row = if top_down { row } else { hu - 1 - row };
        let src = &dib[offset + src_row * src_stride..offset + src_row * src_stride + src_stride];
        let dst = &mut bgra[row * wu * 4..(row + 1) * wu * 4];
        if bpp == 32 {
            match masks {
                None | Some((0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0xFF00_0000)) => {
                    dst.copy_from_slice(&src[..wu * 4]);
                }
                Some((0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0)) => {
                    // Explicit BGRX (no alpha channel): normalize reserved 4th byte to opaque 255
                    dst.copy_from_slice(&src[..wu * 4]);
                    for px in dst.chunks_exact_mut(4) {
                        px[3] = 255;
                    }
                }
                Some((rm, gm, bm, am)) => {
                    for x in 0..wu {
                        let px = u32::from_le_bytes([
                            src[x * 4],
                            src[x * 4 + 1],
                            src[x * 4 + 2],
                            src[x * 4 + 3],
                        ]);
                        dst[x * 4] = extract_channel_u8(px, bm);
                        dst[x * 4 + 1] = extract_channel_u8(px, gm);
                        dst[x * 4 + 2] = extract_channel_u8(px, rm);
                        dst[x * 4 + 3] = if am == 0 {
                            255
                        } else {
                            extract_channel_u8(px, am)
                        };
                    }
                }
            }
        } else {
            for x in 0..wu {
                dst[x * 4] = src[x * 3];
                dst[x * 4 + 1] = src[x * 3 + 1];
                dst[x * 4 + 2] = src[x * 3 + 2];
                dst[x * 4 + 3] = 255;
            }
        }
    }
    Some((w as u32, h_abs as u32, bgra))
}

/// Converts raw `CF_DIB` or `CF_DIBV5` bytes (e.g. from Ditto's `Data` table) into PNG bytes.
/// Handles 24/32bpp directly and falls back to WIC (via a 14-byte BMP header) for indexed,
/// 16bpp, RLE-compressed, or custom `BI_BITFIELDS` DIBs. Safe to call from worker threads.
pub fn dib_bytes_to_png(dib: &[u8]) -> Option<Vec<u8>> {
    if dib.len() < size_of::<BITMAPINFOHEADER>() {
        return None;
    }
    let _com = ComThreadGuard::enter();

    let (w, h, mut bgra) = if let Some(fast) =
        parse_dib_24_32_to_bgra(dib, MAX_CLIPBOARD_IMAGE_PIXELS)
    {
        fast
    } else {
        // Bound fallback BMP wrapper size & declared dimensions BEFORE allocating!
        if dib.len() > 64 * 1024 * 1024 {
            return None;
        }
        let bih = unsafe { ptr::read_unaligned(dib.as_ptr() as *const BITMAPINFOHEADER) };
        let hdr_sz = bih.biSize as usize;
        let dw = bih.biWidth;
        let dh = bih.biHeight.checked_abs()?;
        if hdr_sz < size_of::<BITMAPINFOHEADER>()
            || hdr_sz > dib.len()
            || dw <= 0
            || dh <= 0
            || dw > 16384
            || dh > 16384
            || (dw as u64).saturating_mul(dh as u64) > MAX_CLIPBOARD_IMAGE_PIXELS
        {
            return None;
        }
        let mut palette_bytes = 0usize;
        if bih.biCompression == BI_BITFIELDS.0 && hdr_sz == size_of::<BITMAPINFOHEADER>() {
            palette_bytes = palette_bytes.checked_add(12)?;
        }
        if bih.biClrUsed > 0 {
            palette_bytes = palette_bytes.checked_add((bih.biClrUsed as usize).checked_mul(4)?)?;
        } else if bih.biBitCount > 0 && bih.biBitCount <= 8 {
            palette_bytes = palette_bytes.checked_add((1usize << bih.biBitCount) * 4)?;
        }
        let bf_off_bits = 14usize.checked_add(hdr_sz)?.checked_add(palette_bytes)?;
        let bf_size = 14usize.checked_add(dib.len())?;
        if bf_size > u32::MAX as usize || bf_off_bits > bf_size {
            return None;
        }
        let mut bmp = Vec::new();
        bmp.try_reserve_exact(bf_size).ok()?;
        bmp.extend_from_slice(b"BM");
        bmp.extend_from_slice(&(bf_size as u32).to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&(bf_off_bits as u32).to_le_bytes());
        bmp.extend_from_slice(dib);

        let (wi, hi, buf) = decode_image_bytes_bgra(&bmp)?;
        if wi <= 0 || hi <= 0 {
            return None;
        }
        (wi as u32, hi as u32, buf)
    };

    fix_dib_zero_alpha(&mut bgra);
    encode_bgra_to_png(w, h, &bgra)
}

pub fn encode_bgra_to_png(w: u32, h: u32, bgra: &[u8]) -> Option<Vec<u8>> {
    if w == 0 || h == 0 || w > 16384 || h > 16384 {
        return None;
    }
    let stride = w.checked_mul(4)?;
    let expected = (stride as usize).checked_mul(h as usize)?;
    if bgra.len() < expected {
        return None;
    }
    let _com = ComThreadGuard::enter();
    unsafe {
        let wic: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_ALL).ok()?;
        let mem_stream = CreateStreamOnHGlobal(HGLOBAL::default(), true).ok()?;
        let wic_stream = wic.CreateStream().ok()?;
        wic_stream.InitializeFromIStream(&mem_stream).ok()?;

        let encoder = wic.CreateEncoder(&GUID_ContainerFormatPng, ptr::null()).ok()?;
        encoder.Initialize(&wic_stream, WICBitmapEncoderNoCache).ok()?;
        let mut frame = None;
        let mut props = None;
        encoder.CreateNewFrame(&mut frame, &mut props).ok()?;
        let frame = frame?;
        frame.Initialize(None).ok()?;
        frame.SetSize(w, h).ok()?;
        let mut fmt = GUID_WICPixelFormat32bppBGRA;
        frame.SetPixelFormat(&mut fmt).ok()?;
        if fmt != GUID_WICPixelFormat32bppBGRA {
            return None;
        }
        frame.WritePixels(h, stride, &bgra[..expected]).ok()?;
        frame.Commit().ok()?;
        encoder.Commit().ok()?;
        drop(frame);
        drop(encoder);
        drop(wic_stream);

        let mut stat = Default::default();
        mem_stream
            .Stat(&mut stat, windows::Win32::System::Com::STATFLAG_NONAME)
            .ok()?;
        let exact_len = stat.cbSize as usize;
        let hmem = GetHGlobalFromStream(&mem_stream).ok()?;
        let raw_ptr = GlobalLock(hmem) as *const u8;
        if raw_ptr.is_null() {
            return None;
        }
        let _unlock = GlobalLockGuard(hmem);
        let avail = GlobalSize(hmem);
        let copy_len = exact_len.min(avail);
        let bytes = std::slice::from_raw_parts(raw_ptr, copy_len).to_vec();
        Some(bytes)
    }
}

/// Opens a file with full delete/write/read sharing (`FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE`),
/// reads all bytes into RAM (capped at `max_bytes`), and immediately closes the OS file handle.
/// Guarantees Windows File Explorer can ALWAYS delete/rename/move the file without "file in use by CopyBox"!
pub fn read_file_bytes_delete_safe(path: &Path, max_bytes: usize) -> Option<Vec<u8>> {
    use std::io::Read;
    use std::os::windows::fs::OpenOptionsExt;

    const FILE_SHARE_ALL: u32 = 0x0000_0001 | 0x0000_0002 | 0x0000_0004;
    let f = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_ALL)
        .open(path)
        .ok()?;
    let len = f.metadata().ok()?.len();
    if len == 0 || len > max_bytes as u64 {
        return None;
    }
    let mut buf = Vec::with_capacity(len as usize);
    f.take(max_bytes as u64).read_to_end(&mut buf).ok()?;
    if buf.is_empty() {
        None
    } else {
        Some(buf)
    }
}

/// Decodes an in-memory image buffer via WIC `IWICStream::InitializeFromMemory` (zero OS file handle!).
pub fn decode_image_bytes_bgra(bytes: &[u8]) -> Option<(i32, i32, Vec<u8>)> {
    if bytes.is_empty() || bytes.len() > 64 * 1024 * 1024 {
        return None;
    }
    let _com = ComThreadGuard::enter();
    unsafe {
        let wic: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_ALL).ok()?;
        let wic_stream = wic.CreateStream().ok()?;
        wic_stream.InitializeFromMemory(bytes).ok()?;
        let decoder = wic
            .CreateDecoderFromStream(&wic_stream, ptr::null(), WICDecodeMetadataCacheOnLoad)
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let (mut w, mut h) = (0u32, 0u32);
        frame.GetSize(&mut w, &mut h).ok()?;
        const MAX_IMAGE_PIXELS: u64 = 64_000_000;
        if w == 0
            || h == 0
            || w > 16384
            || h > 16384
            || (w as u64).saturating_mul(h as u64) > MAX_IMAGE_PIXELS
        {
            return None;
        }
        let stride = w.checked_mul(4)?;
        let total = (stride as usize).checked_mul(h as usize)?;
        let conv = wic.CreateFormatConverter().ok()?;
        conv.Initialize(
            &frame,
            &GUID_WICPixelFormat32bppBGRA,
            windows::Win32::Graphics::Imaging::WICBitmapDitherTypeNone,
            None,
            0.0,
            windows::Win32::Graphics::Imaging::WICBitmapPaletteTypeCustom,
        )
        .ok()?;
        let mut buf = Vec::new();
        buf.try_reserve_exact(total).ok()?;
        buf.resize(total, 0u8);
        conv.CopyPixels(ptr::null(), stride, &mut buf).ok()?;
        drop(conv);
        drop(frame);
        drop(decoder);
        drop(wic_stream);
        Some((w as i32, h as i32, buf))
    }
}

pub fn decode_image_file_bgra(path: &Path) -> Option<(i32, i32, Vec<u8>)> {
    let bytes = read_file_bytes_delete_safe(path, 64 * 1024 * 1024)?;
    decode_image_bytes_bgra(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_png_2x2(png: &[u8]) {
        assert!(png.len() >= 24);
        assert_eq!(&png[0..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&png[12..16], b"IHDR");
        assert_eq!(u32::from_be_bytes([png[16], png[17], png[18], png[19]]), 2);
        assert_eq!(u32::from_be_bytes([png[20], png[21], png[22], png[23]]), 2);
    }

    #[test]
    fn test_dib_bytes_to_png_32bpp_24bpp_and_invalid() {
        assert!(dib_bytes_to_png(&[]).is_none());
        assert!(dib_bytes_to_png(&[0u8; 16]).is_none());

        // 2x2 32bpp bottom-up DIB with all-zero alpha (fixed to opaque 255)
        let hdr_sz = size_of::<BITMAPINFOHEADER>();
        let mut dib32 = vec![0u8; hdr_sz + 16];
        let bih32 = BITMAPINFOHEADER {
            biSize: hdr_sz as u32,
            biWidth: 2,
            biHeight: 2,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            biSizeImage: 16,
            ..Default::default()
        };
        unsafe {
            ptr::write_unaligned(dib32.as_mut_ptr() as *mut BITMAPINFOHEADER, bih32);
        }
        for px in dib32[hdr_sz..].chunks_exact_mut(4) {
            px.copy_from_slice(&[0x10, 0x80, 0xFF, 0x00]);
        }
        let png32 = dib_bytes_to_png(&dib32).expect("32bpp DIB should encode to PNG");
        assert_png_2x2(&png32);

        // 2x2 24bpp bottom-up DIB (stride = 8 bytes per row including 2 padding bytes)
        let mut dib24 = vec![0u8; hdr_sz + 16];
        let bih24 = BITMAPINFOHEADER {
            biSize: hdr_sz as u32,
            biWidth: 2,
            biHeight: 2,
            biPlanes: 1,
            biBitCount: 24,
            biCompression: BI_RGB.0,
            biSizeImage: 16,
            ..Default::default()
        };
        unsafe {
            ptr::write_unaligned(dib24.as_mut_ptr() as *mut BITMAPINFOHEADER, bih24);
        }
        let png24 = dib_bytes_to_png(&dib24).expect("24bpp DIB should encode to PNG");
        assert_png_2x2(&png24);

        // 2x2 8bpp paletted DIB (exercises WIC BMP fallback path)
        let mut dib8 = vec![0u8; hdr_sz + 256 * 4 + 8];
        let bih8 = BITMAPINFOHEADER {
            biSize: hdr_sz as u32,
            biWidth: 2,
            biHeight: 2,
            biPlanes: 1,
            biBitCount: 8,
            biCompression: BI_RGB.0,
            biSizeImage: 8,
            ..Default::default()
        };
        unsafe {
            ptr::write_unaligned(dib8.as_mut_ptr() as *mut BITMAPINFOHEADER, bih8);
        }
        dib8[hdr_sz..hdr_sz + 4].copy_from_slice(&[0x22, 0x66, 0xCC, 0x00]);
        let png8 = dib_bytes_to_png(&dib8).expect("8bpp DIB should encode to PNG via WIC");
        assert_png_2x2(&png8);
    }

    #[test]
    fn test_worker_thread_wic_png_encode_and_decode_without_prior_com() {
        // Fresh OS worker thread has NO prior CoInitializeEx — encode_bgra_to_png and
        // decode_image_file_bgra MUST succeed via ComThreadGuard + in-memory IStream (zero temp leaks).
        let handle = std::thread::spawn(|| {
            let bgra = vec![
                0x11, 0x22, 0x33, 0xFF, 0x44, 0x55, 0x66, 0xFF, 0x77, 0x88, 0x99, 0xFF, 0xAA,
                0xBB, 0xCC, 0xFF,
            ];
            let png = encode_bgra_to_png(2, 2, &bgra)
                .expect("in-memory WIC PNG encode must work on uninitialized worker thread");
            assert_png_2x2(&png);

            let out = unique_temp_file("cb_wic_rt", "png");
            fs::write(&out, &png).unwrap();
            let (w, h, decoded) = decode_image_file_bgra(&out)
                .expect("WIC PNG decode must work on uninitialized worker thread");
            let _ = fs::remove_file(&out);
            assert_eq!((w, h), (2, 2));
            assert_eq!(decoded, bgra);

            // Guard short slice never causes WIC out-of-bounds read
            assert!(encode_bgra_to_png(4, 4, &bgra).is_none());
        });
        handle.join().expect("worker thread must not panic");
    }

    #[test]
    fn test_image_decode_and_read_never_lock_file_against_delete() {
        let dir = std::env::temp_dir().join(format!(
            "cb_nolock_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file_path = dir.join("user_photo.png");
        let bgra = vec![
            0x10, 0x20, 0x30, 0xFF, 0x40, 0x50, 0x60, 0xFF, 0x70, 0x80, 0x90, 0xFF, 0xA0, 0xB0,
            0xC0, 0xFF,
        ];
        let png = encode_bgra_to_png(2, 2, &bgra).unwrap();
        fs::write(&file_path, &png).unwrap();

        let bytes = read_file_bytes_delete_safe(&file_path, 1024 * 1024).unwrap();
        assert_eq!(bytes, png);
        let (w, h, decoded) = decode_image_file_bgra(&file_path).unwrap();
        assert_eq!((w, h), (2, 2));
        assert_eq!(decoded, bgra);

        // Must delete both the decoded image file AND its parent folder immediately with zero handle lock!
        fs::remove_file(&file_path).expect("decoded user image must be immediately deletable");
        fs::remove_dir(&dir).expect("parent folder must be immediately deletable");
    }

    #[test]
    fn test_large_excel_clipboard_decode_and_filter_bounds() {
        // 1. Normal 256 KiB Excel TSV decodes cleanly and preserves exact content
        let row = "项目名称\t部门\t2026预算\t负责人\t13800138000\r\n";
        let normal_excel = row.repeat(5000);
        assert!(normal_excel.len() < MAX_CAPTURE_TEXT_BYTES);
        let mut normal_u16: Vec<u16> = normal_excel.encode_utf16().collect();
        normal_u16.push(0);
        match decode_utf16_bounded(&normal_u16, MAX_CAPTURE_TEXT_BYTES) {
            UnicodeReadOutcome::Text(s) => assert_eq!(s, normal_excel),
            other => panic!("Expected Text for normal Excel TSV, got {other:?}"),
        }

        // 2. Oversized GlobalAlloc padding AFTER early NUL terminator must NOT falsely trigger TooLarge
        let mut padded_u16: Vec<u16> = "A1\tB1\r\n1\t2".encode_utf16().collect();
        padded_u16.push(0);
        padded_u16.resize(4096, 0x0041);
        match decode_utf16_bounded(&padded_u16, 1024) {
            UnicodeReadOutcome::Text(s) => assert_eq!(s, "A1\tB1\r\n1\t2"),
            other => panic!("Expected early-NUL padded buffer to succeed, got {other:?}"),
        }

        // 3. Oversized >max_utf8_bytes ASCII & CJK buffers must reject cleanly as TooLarge
        let over_ascii = vec![b'A' as u16; 2048];
        assert!(matches!(
            decode_utf16_bounded(&over_ascii, 1024),
            UnicodeReadOutcome::TooLarge { .. }
        ));
        // 400 CJK chars = 800 bytes UTF-16, but 1200 bytes UTF-8 (> 1024 limit) -> TooLarge!
        let over_cjk: Vec<u16> = "表".repeat(400).encode_utf16().chain(Some(0)).collect();
        assert!(matches!(
            decode_utf16_bounded(&over_cjk, 1024),
            UnicodeReadOutcome::TooLarge { .. }
        ));
        assert_eq!(
            decode_utf16_bounded(&[0u16, 0x0041], 1024),
            UnicodeReadOutcome::Empty
        );

        // 4. Zero-amplification filter_text_candidate preserves large TSV & keeps short placeholder filters
        let big_excel = row.repeat(30_000);
        let big_len = big_excel.len();
        let filtered = filter_text_candidate(big_excel, "EXCEL", true)
            .expect("large Excel TSV must pass filter_text_candidate");
        assert_eq!(filtered.len(), big_len);

        assert!(filter_text_candidate("  \u{FFFC}\u{200B}  ".to_string(), "WeChat", true).is_none());
        assert!(filter_text_candidate("[图片]".to_string(), "WeChat", true).is_none());
        assert!(filter_text_candidate("images\\abc123.png".to_string(), "CopyBox", false).is_none());
        assert!(
            filter_text_candidate(r"C:\Users\demo\pic.png".to_string(), "WeChat", true).is_none()
        );
        assert_eq!(
            filter_text_candidate("line1\u{000B}line2".to_string(), "WINWORD", false).as_deref(),
            Some("line1\r\nline2")
        );

        // 5. Spreadsheet process guard blocks CF_DIB fallback on Excel/WPS/Calc render failure
        assert!(is_spreadsheet_process("EXCEL.EXE"));
        assert!(is_spreadsheet_process("excel"));
        assert!(is_spreadsheet_process("et.exe"));
        assert!(is_spreadsheet_process("scalc"));
        assert!(!is_spreadsheet_process("chrome.exe"));
    }

    /// Builds a 4x4 BGRA test image simulating a rounded-corner screenshot:
    /// - All 4 corners are fully transparent (`alpha == 0`)
    /// - Edge pixels are semi-transparent (`alpha == 128`)
    /// - Center 2x2 pixels are solid opaque blue-ish card pixels (`alpha == 255`)
    fn make_rounded_corner_bgra_4x4() -> Vec<u8> {
        let mut bgra = vec![0u8; 4 * 4 * 4];
        for y in 0..4usize {
            for x in 0..4usize {
                let idx = (y * 4 + x) * 4;
                let is_corner = (x == 0 || x == 3) && (y == 0 || y == 3);
                let is_center = (x == 1 || x == 2) && (y == 1 || y == 2);
                if is_corner {
                    // Transparent black (typical Snipaste/PixPin/Figma transparent corner)
                    bgra[idx..idx + 4].copy_from_slice(&[0, 0, 0, 0]);
                } else if is_center {
                    // Opaque light gray card interior
                    bgra[idx..idx + 4].copy_from_slice(&[230, 235, 240, 255]);
                } else {
                    // Anti-aliased semi-transparent edge
                    bgra[idx..idx + 4].copy_from_slice(&[200, 210, 220, 128]);
                }
            }
        }
        bgra
    }

    #[test]
    fn test_transparent_rounded_png_trim_dibv5_and_legacy_dib_encoding() {
        let bgra = make_rounded_corner_bgra_4x4();
        let png = encode_bgra_to_png(4, 4, &bgra).expect("encode transparent rounded png");

        // 1. parse_and_trim_png_bytes strips trailing GlobalAlloc zero-padding cleanly
        let mut padded = png.clone();
        padded.extend_from_slice(&[0u8; 27]);
        let (pw, ph, trimmed) =
            parse_and_trim_png_bytes(&padded).expect("valid png with trailing padding");
        assert_eq!((pw, ph), (4, 4));
        assert_eq!(trimmed, png.as_slice());
        assert!(parse_and_trim_png_bytes(&png[..20]).is_none());

        // 2. CF_DIBV5 preserves full alpha channel (corners alpha=0, edges alpha=128, center alpha=255)
        let dibv5 = encode_bgra_to_dibv5_bytes(4, 4, &bgra).expect("encode CF_DIBV5");
        assert_eq!(dibv5.len(), size_of::<BITMAPV5HEADER>() + 4 * 4 * 4);
        let bv5 = unsafe { ptr::read_unaligned(dibv5.as_ptr() as *const BITMAPV5HEADER) };
        assert_eq!(bv5.bV5Size as usize, size_of::<BITMAPV5HEADER>());
        assert_eq!(bv5.bV5Compression, BI_BITFIELDS);
        assert_eq!(bv5.bV5AlphaMask, 0xFF00_0000);
        let (dw, dh, decoded_v5) =
            parse_dib_24_32_to_bgra(&dibv5, MAX_CLIPBOARD_IMAGE_PIXELS).expect("parse CF_DIBV5 back");
        assert_eq!((dw, dh), (4, 4));
        assert_eq!(decoded_v5, bgra);

        // 3. BITMAPV5HEADER with bV5AlphaMask == 0 (explicit BGRX, no alpha) normalizes alpha to 255
        let mut bgrx_v5 = dibv5.clone();
        bgrx_v5[52..56].copy_from_slice(&0u32.to_le_bytes()); // bV5AlphaMask = 0
        let (_, _, decoded_bgrx) =
            parse_dib_24_32_to_bgra(&bgrx_v5, MAX_CLIPBOARD_IMAGE_PIXELS).expect("parse BGRX V5");
        assert!(decoded_bgrx.chunks_exact(4).all(|px| px[3] == 255));

        // 4. Legacy CF_DIB composites transparent corners over white (avoiding black corners in old Paint)
        let dib = encode_bgra_to_dib_bytes(4, 4, &bgra).expect("encode legacy CF_DIB");
        let (_, _, decoded_dib) =
            parse_dib_24_32_to_bgra(&dib, MAX_CLIPBOARD_IMAGE_PIXELS).expect("parse legacy CF_DIB");
        // Corner pixel (0,0) was transparent black (0,0,0,0) -> composited white (255,255,255,255)
        assert_eq!(&decoded_dib[0..4], &[255, 255, 255, 255]);
        // Center pixel (1,1) remains untouched opaque (230,235,240,255)
        let center_idx = (1 * 4 + 1) * 4;
        assert_eq!(&decoded_dib[center_idx..center_idx + 4], &[230, 235, 240, 255]);
    }

    #[test]
    fn test_transparent_png_clipboard_roundtrip_and_capture_priority() {
        let _clip_lock = CLIPBOARD_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());

        let bgra = make_rounded_corner_bgra_4x4();
        let transparent_png = encode_bgra_to_png(4, 4, &bgra).expect("encode rounded png");
        let src_file = unique_temp_file("cb_rounded_src", "png");
        fs::write(&src_file, &transparent_png).unwrap();

        // 1. Write-back via set_clipboard_image_file MUST publish PNG + CF_DIBV5 + CF_DIB
        //    with lossless transparency in PNG & CF_DIBV5!
        let dims = set_clipboard_image_file(&src_file).expect("set_clipboard_image_file");
        assert_eq!(dims, (4, 4));

        assert!(open_clipboard_retry(None));
        unsafe {
            assert!(
                IsClipboardFormatAvailable(cf_png_format_id()).is_ok(),
                "Clipboard must expose registered PNG format for WPS/Office/Chrome transparency"
            );
            assert!(
                IsClipboardFormatAvailable(CF_DIBV5.0 as u32).is_ok(),
                "Clipboard must expose CF_DIBV5 with alpha mask"
            );
            assert!(
                IsClipboardFormatAvailable(CF_DIB.0 as u32).is_ok(),
                "Clipboard must expose CF_DIB legacy fallback"
            );

            // Verify PNG format on clipboard keeps exact alpha=0 transparent corners
            let (pw, ph, clip_png) =
                extract_png_format_locked(cf_png_format_id()).expect("read PNG from clipboard");
            assert_eq!((pw, ph), (4, 4));
            let (_, _, dec_png) = decode_image_bytes_bgra(&clip_png).expect("decode clip PNG");
            assert_eq!(dec_png[3], 0, "top-left corner in clipboard PNG must stay transparent");
            assert_eq!(
                dec_png[(1 * 4 + 1) * 4 + 3],
                255,
                "center pixel in clipboard PNG must stay opaque"
            );

            // Verify CF_DIBV5 on clipboard also preserves exact alpha=0 corners
            let h_v5 = GetClipboardData(CF_DIBV5.0 as u32).expect("read CF_DIBV5");
            let (vw, vh, dec_v5) = extract_dib_from_handle(h_v5).expect("decode CF_DIBV5");
            assert_eq!((vw, vh), (4, 4));
            assert_eq!(dec_v5[3], 0, "top-left corner in CF_DIBV5 must stay transparent");

            let _ = CloseClipboard();
        }

        // 2. Capture side: simulate a screenshot tool (PixPin / Snipaste / Win11 Snipping Tool)
        //    placing transparent "PNG" alongside an opaque white-composited CF_DIB.
        //    CopyBox MUST prefer "PNG" so transparent rounded corners are NEVER turned white!
        let white_bgra = vec![255u8; 4 * 4 * 4];
        let opaque_white_dib =
            encode_bgra_to_dib_bytes(4, 4, &white_bgra).expect("opaque white CF_DIB");
        assert!(open_clipboard_retry(None));
        unsafe {
            let _ = EmptyClipboard();
            assert!(set_clipboard_bytes_locked(CF_DIB.0 as u32, &opaque_white_dib));
            assert!(set_clipboard_bytes_locked(cf_png_format_id(), &transparent_png));
            let _ = CloseClipboard();
        }

        let cap_dir = std::env::temp_dir().join(format!(
            "cb_transparent_cap_{}",
            TMP_FILE_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&cap_dir);
        fs::create_dir_all(&cap_dir).unwrap();
        let mut settings = AppSettings::default();
        settings.storage_directory = cap_dir.to_string_lossy().into_owned();
        let guard = ClipboardGuard::new();

        let item = capture_current_clipboard(&settings, &guard)
            .expect("CopyBox must capture clipboard image");
        assert_eq!(item.item_type, "Image");
        let saved_path = Path::new(&item.full_image_path);
        assert!(saved_path.exists());
        let (cw, ch, captured_bgra) = decode_image_file_bgra(saved_path).expect("decode captured");
        assert_eq!((cw, ch), (4, 4));
        assert_eq!(
            captured_bgra[3], 0,
            "captured image MUST keep transparent corner from PNG instead of opaque white CF_DIB!"
        );
        assert_eq!(captured_bgra[(0 * 4 + 1) * 4 + 3], 128);
        assert_eq!(captured_bgra[(1 * 4 + 1) * 4 + 3], 255);

        let _ = fs::remove_file(&src_file);
        let _ = fs::remove_dir_all(&cap_dir);
    }

    #[test]
    fn test_v521_oversized_dib_reject_and_corrupt_png_fallback_to_dib() {
        // 1. Oversized DIB (16384x16384 = 268 MP > 36 MP cap) MUST be rejected BEFORE allocation!
        let mut huge_bih = vec![0u8; size_of::<BITMAPINFOHEADER>()];
        let bih = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: 16384,
            biHeight: 16384,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };
        unsafe {
            ptr::write_unaligned(huge_bih.as_mut_ptr() as *mut BITMAPINFOHEADER, bih);
        }
        assert!(parse_dib_24_32_to_bgra(&huge_bih, MAX_CLIPBOARD_IMAGE_PIXELS).is_none());
        assert!(dib_bytes_to_png(&huge_bih).is_none());

        // 2. Structural PNG checks: IHDR len != 13 and missing IDAT MUST fail
        let mut no_idat_png = Vec::new();
        no_idat_png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        no_idat_png.extend_from_slice(&13u32.to_be_bytes());
        no_idat_png.extend_from_slice(b"IHDR");
        no_idat_png.extend_from_slice(&4u32.to_be_bytes());
        no_idat_png.extend_from_slice(&4u32.to_be_bytes());
        no_idat_png.extend_from_slice(&[8, 6, 0, 0, 0]);
        no_idat_png.extend_from_slice(&[0u8; 4]); // CRC placeholder
        no_idat_png.extend_from_slice(&0u32.to_be_bytes());
        no_idat_png.extend_from_slice(b"IEND");
        no_idat_png.extend_from_slice(&[0u8; 4]);
        assert!(
            parse_and_trim_png_bytes(&no_idat_png).is_none(),
            "PNG without IDAT must be rejected"
        );

        // 3. Structurally complete PNG with corrupt IDAT bytes MUST fail WIC probe
        //    and capture_current_clipboard MUST fall back to valid CF_DIB instead of dropping!
        let bgra = make_rounded_corner_bgra_4x4();
        let mut corrupt_png = encode_bgra_to_png(4, 4, &bgra).expect("valid png");
        if let Some(pos) = corrupt_png.windows(4).position(|w| w == b"IDAT") {
            let data_start = pos + 4;
            if data_start + 2 < corrupt_png.len() {
                corrupt_png[data_start] ^= 0xFF;
                corrupt_png[data_start + 1] ^= 0xAA;
            }
        }
        assert!(
            probe_png_decodable_with_wic(&corrupt_png).is_none(),
            "WIC probe must detect corrupted IDAT stream via scanline CopyPixels"
        );

        let _clip_lock = CLIPBOARD_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let fallback_dib = encode_bgra_to_dib_bytes(4, 4, &bgra).expect("valid fallback dib");
        assert!(open_clipboard_retry(None));
        unsafe {
            let _ = EmptyClipboard();
            assert!(set_clipboard_bytes_locked(CF_DIB.0 as u32, &fallback_dib));
            assert!(set_clipboard_bytes_locked(cf_png_format_id(), &corrupt_png));
            let _ = CloseClipboard();
        }

        let cap_dir = std::env::temp_dir().join(format!(
            "cb_corrupt_png_fb_{}",
            TMP_FILE_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&cap_dir);
        fs::create_dir_all(&cap_dir).unwrap();
        let mut settings = AppSettings::default();
        settings.storage_directory = cap_dir.to_string_lossy().into_owned();
        let guard = ClipboardGuard::new();

        let item = capture_current_clipboard(&settings, &guard)
            .expect("corrupt PNG must gracefully fall back to valid CF_DIB!");
        assert_eq!(item.item_type, "Image");
        let (cw, ch, _) = decode_image_file_bgra(Path::new(&item.full_image_path))
            .expect("fallback DIB saved as valid PNG");
        assert_eq!((cw, ch), (4, 4));

        let _ = fs::remove_dir_all(&cap_dir);
    }
}
