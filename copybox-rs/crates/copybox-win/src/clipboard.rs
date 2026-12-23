use std::cell::RefCell;
use std::fs;
use std::mem::size_of;
use std::path::Path;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use copybox_core::card_meta::{detect_is_code, extract_existing_local_file_paths};
use copybox_core::lan_crypto::sha256_hex;
use copybox_core::models::{now_iso_string, AppSettings, ClipboardItem};
use windows::core::w;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::Graphics::Gdi::{BITMAPINFOHEADER, BI_BITFIELDS, BI_RGB};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA,
    IWICImagingFactory, WICBitmapEncoderNoCache, WICDecodeMetadataCacheOnLoad,
};
use windows::Win32::System::Com::StructuredStorage::{CreateStreamOnHGlobal, GetHGlobalFromStream};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData,
    IsClipboardFormatAvailable, OpenClipboard, RemoveClipboardFormatListener, SetClipboardData,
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

#[derive(Clone)]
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

/// Decodes a local PNG/JPG image via WIC into standard bottom-up 32bpp CF_DIB bytes
/// (BITMAPINFOHEADER + bottom-up BGRA pixels), ready for clipboard or OLE Drag & Drop.
pub fn encode_image_file_to_dib_bytes(path: &Path) -> Option<(i32, i32, Vec<u8>)> {
    let (w, h, bgra) = decode_image_file_bgra(path)?;
    if w <= 0 || h <= 0 {
        return None;
    }
    let stride = (w as usize) * 4;
    let pixel_bytes = stride * (h as usize);
    let hdr_sz = size_of::<BITMAPINFOHEADER>();
    let mut out = vec![0u8; hdr_sz + pixel_bytes];
    let bih = BITMAPINFOHEADER {
        biSize: hdr_sz as u32,
        biWidth: w,
        biHeight: h, // positive = bottom-up DIB (maximally compatible with WeChat/Office/Paint/PS)
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB.0,
        biSizeImage: pixel_bytes as u32,
        ..Default::default()
    };
    unsafe {
        ptr::write(out.as_mut_ptr() as *mut BITMAPINFOHEADER, bih);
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
    Some((w, h, out))
}

/// Decodes a local PNG/JPG image via WIC and puts a standard bottom-up 32bpp CF_DIB on the clipboard.
pub fn set_clipboard_image_file(path: &Path) -> Option<(i32, i32)> {
    let (w, h, dib_bytes) = encode_image_file_to_dib_bytes(path)?;
    if !open_clipboard_retry(None) {
        return None;
    }
    unsafe {
        let _ = EmptyClipboard();
        let ok = match GlobalAlloc(GMEM_MOVEABLE, dib_bytes.len()) {
            Ok(hmem) => {
                let dst = GlobalLock(hmem) as *mut u8;
                if !dst.is_null() {
                    ptr::copy_nonoverlapping(dib_bytes.as_ptr(), dst, dib_bytes.len());
                    let _ = GlobalUnlock(hmem);
                    let ok = SetClipboardData(CF_DIB.0 as u32, HANDLE(hmem.0)).is_ok();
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
        if ok { Some((w, h)) } else { None }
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
        Text(String),
        Image { w: i32, h: i32, bgra: Vec<u8> },
        Files(Vec<String>),
        TooLarge { utf16_bytes: usize },
        None,
    }

    let raw = unsafe {
        let has_text = IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).is_ok();
        let has_dib = IsClipboardFormatAvailable(CF_DIBV5.0 as u32).is_ok()
            || IsClipboardFormatAvailable(CF_DIB.0 as u32).is_ok();
        let has_files = IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_ok();

        let extracted = if has_text && !has_files {
            match read_unicode_text_locked() {
                UnicodeReadOutcome::Text(t) => {
                    if let Some(clean_item_text) = filter_text_candidate(t, &source_proc, has_dib) {
                        RawClip::Text(clean_item_text)
                    } else if has_dib {
                        extract_dib_locked()
                            .map_or(RawClip::None, |(w, h, bgra)| RawClip::Image { w, h, bgra })
                    } else {
                        RawClip::None
                    }
                }
                UnicodeReadOutcome::TooLarge { utf16_bytes } => {
                    // Intentionally oversized text (e.g. massive Excel sheet copy):
                    // NEVER fall back to CF_DIB, which would force Excel to render a giant bitmap!
                    RawClip::TooLarge { utf16_bytes }
                }
                UnicodeReadOutcome::Empty => {
                    if has_dib {
                        extract_dib_locked()
                            .map_or(RawClip::None, |(w, h, bgra)| RawClip::Image { w, h, bgra })
                    } else {
                        RawClip::None
                    }
                }
                UnicodeReadOutcome::Unavailable => {
                    // When Excel/WPS fails or times out rendering CF_UNICODETEXT for a huge range,
                    // do NOT hammer it again by requesting CF_DIB.
                    if has_dib && !is_spreadsheet_process(&source_proc) {
                        extract_dib_locked()
                            .map_or(RawClip::None, |(w, h, bgra)| RawClip::Image { w, h, bgra })
                    } else {
                        RawClip::None
                    }
                }
            }
        } else if has_files {
            let files = read_hdrop_locked();
            // When chat/browser apps copy an inline image they may place BOTH CF_DIB and a transient
            // temp image file in CF_HDROP; prefer Image (permanent local cache + OCR) ONLY for that case.
            // For all real file copies (Explorer, Everything, folders, docs, multi-file, etc.), keep File!
            if has_dib && is_transient_chat_image_file(&files, &source_proc) {
                extract_dib_locked().map_or_else(
                    || {
                        if files.is_empty() {
                            RawClip::None
                        } else {
                            RawClip::Files(files)
                        }
                    },
                    |(w, h, bgra)| RawClip::Image { w, h, bgra },
                )
            } else if !files.is_empty() {
                RawClip::Files(files)
            } else if has_dib {
                extract_dib_locked().map_or(RawClip::None, |(w, h, bgra)| RawClip::Image { w, h, bgra })
            } else {
                RawClip::None
            }
        } else if has_dib {
            extract_dib_locked().map_or(RawClip::None, |(w, h, bgra)| RawClip::Image { w, h, bgra })
        } else if has_text {
            match read_unicode_text_locked() {
                UnicodeReadOutcome::Text(t) => filter_text_candidate(t, &source_proc, false)
                    .map_or(RawClip::None, RawClip::Text),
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
        RawClip::Text(text) => {
            // Upgrade copied existing local file/folder path(s) (e.g. Explorer Ctrl+Shift+C "Copy as path")
            // directly into a full-featured File card when enabled, sharing identical normalized content & SHA-256.
            if settings.detect_text_file_paths && text.len() <= 65_536 {
                if let Some(files) = extract_existing_local_file_paths(&text) {
                    return build_file_clipboard_item(files, source_app, source_proc)
                        .map_or(ClipboardCaptureResult::None, ClipboardCaptureResult::Captured);
                }
            }
            let hash = sha256_hex(text.as_bytes());
            let is_code = detect_is_code(&text);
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
                item_type: if is_code { "Code" } else { "Text" }.to_string(),
                char_count: text.chars().count() as i64,
                content: text,
                summary,
                source_app,
                source_process: source_proc,
                created_at: now_iso_string(),
                sha256: hash,
                ..Default::default()
            })
        }
        RawClip::Image { w, h, mut bgra } => {
            if guard.matches_recent_internal_image(w, h) {
                return ClipboardCaptureResult::None;
            }
            fix_dib_zero_alpha(&mut bgra);
            let Some(png_bytes) = encode_bgra_to_png(w as u32, h as u32, &bgra) else {
                return ClipboardCaptureResult::None;
            };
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
        RawClip::Files(files) => build_file_clipboard_item(files, source_app, source_proc)
            .map_or(ClipboardCaptureResult::None, ClipboardCaptureResult::Captured),
        RawClip::None => ClipboardCaptureResult::None,
    }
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

unsafe fn extract_dib_locked() -> Option<(i32, i32, Vec<u8>)> {
    if let Ok(h) = GetClipboardData(CF_DIBV5.0 as u32) {
        if let Some(img) = extract_dib_from_handle(h) {
            return Some(img);
        }
    }
    let h = GetClipboardData(CF_DIB.0 as u32).ok()?;
    extract_dib_from_handle(h)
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

    let bih = ptr::read_unaligned(base as *const BITMAPINFOHEADER);
    let hdr_sz = bih.biSize as usize;
    if hdr_sz < size_of::<BITMAPINFOHEADER>() || hdr_sz > total_sz {
        return None;
    }
    if bih.biCompression != BI_RGB.0 && bih.biCompression != BI_BITFIELDS.0 {
        return None;
    }
    let w = bih.biWidth;
    let h_signed = bih.biHeight;
    let h_abs = h_signed.checked_abs()?;
    let top_down = h_signed < 0;
    let bpp = bih.biBitCount;

    if w <= 0
        || h_abs <= 0
        || w > 16384
        || h_abs > 16384
        || (w as u64).saturating_mul(h_abs as u64) > MAX_CLIPBOARD_IMAGE_PIXELS
        || (bpp != 24 && bpp != 32)
    {
        return None;
    }

    let mut offset = hdr_sz;
    if bih.biCompression == BI_BITFIELDS.0 && hdr_sz == size_of::<BITMAPINFOHEADER>() {
        offset = offset.checked_add(12)?;
    } else if bih.biClrUsed > 0 {
        let pal = (bih.biClrUsed as usize).checked_mul(4)?;
        offset = offset.checked_add(pal)?;
    }

    let w_usize = w as usize;
    let h_usize = h_abs as usize;
    let src_stride = (w_usize.checked_mul(bpp as usize)?.checked_add(31)? / 32).checked_mul(4)?;
    let src_bytes = src_stride.checked_mul(h_usize)?;
    if offset.checked_add(src_bytes)? > total_sz {
        return None;
    }

    let dst_row_bytes = w_usize.checked_mul(4)?;
    let dst_total = dst_row_bytes.checked_mul(h_usize)?;
    let mut bgra = Vec::new();
    bgra.try_reserve_exact(dst_total).ok()?;
    bgra.resize(dst_total, 0u8);
    for row in 0..h_usize {
        let src_row = if top_down { row } else { h_usize - 1 - row };
        let src_ptr = base.add(offset + src_row * src_stride);
        let dst_row = &mut bgra[row * dst_row_bytes..(row + 1) * dst_row_bytes];
        if bpp == 32 {
            ptr::copy_nonoverlapping(src_ptr, dst_row.as_mut_ptr(), dst_row_bytes);
        } else {
            for x in 0..w_usize {
                dst_row[x * 4] = *src_ptr.add(x * 3);
                dst_row[x * 4 + 1] = *src_ptr.add(x * 3 + 1);
                dst_row[x * 4 + 2] = *src_ptr.add(x * 3 + 2);
                dst_row[x * 4 + 3] = 255;
            }
        }
    }

    Some((w, h_abs, bgra))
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
fn parse_dib_24_32_to_bgra(dib: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if dib.len() < size_of::<BITMAPINFOHEADER>() {
        return None;
    }
    let bih = unsafe { ptr::read_unaligned(dib.as_ptr() as *const BITMAPINFOHEADER) };
    let w = bih.biWidth;
    let h_signed = bih.biHeight;
    let h_abs = h_signed.checked_abs()?;
    let top_down = h_signed < 0;
    let bpp = bih.biBitCount;

    if w <= 0
        || h_abs <= 0
        || w > 16384
        || h_abs > 16384
        || (bpp != 24 && bpp != 32)
        || (bih.biCompression != BI_RGB.0 && bih.biCompression != BI_BITFIELDS.0)
        || (bih.biSize as usize) < size_of::<BITMAPINFOHEADER>()
    {
        return None;
    }

    // For BI_BITFIELDS with custom non-BGRA channel masks, let WIC decode via BMP wrapper instead.
    if bih.biCompression == BI_BITFIELDS.0 && bpp == 32 && dib.len() >= 52 {
        let r_mask = u32::from_le_bytes([dib[40], dib[41], dib[42], dib[43]]);
        let g_mask = u32::from_le_bytes([dib[44], dib[45], dib[46], dib[47]]);
        let b_mask = u32::from_le_bytes([dib[48], dib[49], dib[50], dib[51]]);
        if (r_mask, g_mask, b_mask) != (0x00FF_0000, 0x0000_FF00, 0x0000_00FF) {
            return None;
        }
    }

    let mut offset = bih.biSize as usize;
    if bih.biCompression == BI_BITFIELDS.0 && bih.biSize == size_of::<BITMAPINFOHEADER>() as u32 {
        offset = offset.checked_add(12)?;
    } else if bih.biClrUsed > 0 {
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
            dst.copy_from_slice(&src[..wu * 4]);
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

    let (w, h, mut bgra) = if let Some(fast) = parse_dib_24_32_to_bgra(dib) {
        fast
    } else {
        let bih = unsafe { ptr::read_unaligned(dib.as_ptr() as *const BITMAPINFOHEADER) };
        let hdr_sz = bih.biSize as usize;
        if hdr_sz < size_of::<BITMAPINFOHEADER>() || hdr_sz > dib.len() {
            return None;
        }
        let palette_bytes = if bih.biCompression == BI_BITFIELDS.0
            && hdr_sz == size_of::<BITMAPINFOHEADER>()
        {
            12usize
        } else if bih.biClrUsed > 0 {
            (bih.biClrUsed as usize).checked_mul(4)?
        } else if bih.biBitCount <= 8 {
            (1usize << bih.biBitCount) * 4
        } else {
            0
        };
        let bf_off_bits = 14usize.checked_add(hdr_sz)?.checked_add(palette_bytes)?;
        let bf_size = 14usize.checked_add(dib.len())?;
        if bf_size > u32::MAX as usize || bf_off_bits > bf_size {
            return None;
        }
        let mut bmp = Vec::with_capacity(bf_size);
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
            ptr::write(dib32.as_mut_ptr() as *mut BITMAPINFOHEADER, bih32);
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
            ptr::write(dib24.as_mut_ptr() as *mut BITMAPINFOHEADER, bih24);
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
            ptr::write(dib8.as_mut_ptr() as *mut BITMAPINFOHEADER, bih8);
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
}
