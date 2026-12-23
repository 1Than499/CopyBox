use std::collections::HashMap;
use std::ffi::c_void;
use std::fs;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant, SystemTime};

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, SelectObject,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HBRUSH, HDC, HGDIOBJ,
};
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL;
use windows::Win32::System::Com::{
    CoFreeUnusedLibraries, CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::ProcessStatus::EnumProcesses;
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Shell::{
    ExtractIconExW, SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGFI_SMALLICON,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, DrawIconEx, PostMessageW, DI_NORMAL, HICON,
};

const ICON_PX: u32 = 32;
const NEGATIVE_TTL: Duration = Duration::from_secs(90);
const RUNNING_SCAN_TTL: Duration = Duration::from_secs(20);
const MAX_PROC_PATHS: usize = 1024;
const MAX_DISK_ICONS: usize = 256;

#[derive(Debug, Clone)]
enum CacheEntry {
    Ready(String),
    Missing(Instant),
    Pending,
}

static PROC_EXE_PATHS: OnceLock<RwLock<HashMap<String, String>>> = OnceLock::new();
static ICON_CACHE: OnceLock<RwLock<HashMap<String, CacheEntry>>> = OnceLock::new();
static PROC_SCAN_LOCK: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
static WORKER_TX: OnceLock<Sender<(u64, PathBuf, String)>> = OnceLock::new();
static TMP_SEQ: AtomicU64 = AtomicU64::new(1);
static CACHE_GEN: AtomicU64 = AtomicU64::new(1);
static DISK_WRITE_SEQ: AtomicU64 = AtomicU64::new(0);
const MAX_MEM_ICONS: usize = 384;

// Single-shot coalesced UI repaint notifier when background worker caches new icons
static NOTIFY_HWND: AtomicIsize = AtomicIsize::new(0);
static NOTIFY_MSG: AtomicU32 = AtomicU32::new(0);
static NOTIFY_PENDING: AtomicBool = AtomicBool::new(false);

fn proc_paths() -> &'static RwLock<HashMap<String, String>> {
    PROC_EXE_PATHS.get_or_init(|| RwLock::new(HashMap::new()))
}

fn icon_cache() -> &'static RwLock<HashMap<String, CacheEntry>> {
    ICON_CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

fn proc_scan_lock() -> &'static Mutex<Option<Instant>> {
    PROC_SCAN_LOCK.get_or_init(|| Mutex::new(None))
}

/// Registers the main UI window handle and custom `WM_APP_*` message so background icon extractions
/// automatically wake the UI thread to repaint newly cached app icons without polling.
pub fn register_icon_ready_notifier(hwnd_raw: isize, msg: u32) {
    NOTIFY_HWND.store(hwnd_raw, Ordering::SeqCst);
    NOTIFY_MSG.store(msg, Ordering::SeqCst);
    NOTIFY_PENDING.store(false, Ordering::SeqCst);
}

/// Clears the coalesced repaint gate on the UI thread when handling the icon-ready message.
pub fn acknowledge_icon_ready_notification() {
    NOTIFY_PENDING.store(false, Ordering::SeqCst);
}

fn notify_ui_icon_ready() {
    let hwnd_raw = NOTIFY_HWND.load(Ordering::Relaxed);
    let msg = NOTIFY_MSG.load(Ordering::Relaxed);
    if hwnd_raw == 0 || msg == 0 {
        return;
    }
    if !NOTIFY_PENDING.swap(true, Ordering::SeqCst) {
        let posted = unsafe {
            PostMessageW(HWND(hwnd_raw as *mut c_void), msg, WPARAM(0), LPARAM(0)).is_ok()
        };
        if !posted {
            // Never permanently lock NOTIFY_PENDING if PostMessageW failed (e.g. window teardown/full queue)
            NOTIFY_PENDING.store(false, Ordering::Release);
        }
    }
}

/// Clears in-memory icon path state (call when user switches CopyBox's storage directory).
pub fn clear_icon_cache() {
    CACHE_GEN.fetch_add(1, Ordering::SeqCst);
    if let Ok(mut map) = icon_cache().write() {
        map.clear();
    }
}

fn fnv1a_64_hex(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

/// Normalizes a Windows process name into a safe lowercase filename stem (without `.exe`).
pub fn normalize_process_key(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let stem = Path::new(trimmed)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(trimmed);
    let lower = stem.trim().to_lowercase();
    let stripped = lower.strip_suffix(".exe").unwrap_or(&lower).trim();
    if stripped.is_empty()
        || stripped == "unknown"
        || stripped == "system"
        || stripped == "applicationframehost"
    {
        return None;
    }
    let has_non_ascii = !stripped.is_ascii();
    let clean: String = stripped
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        .collect();
    if !has_non_ascii {
        if clean.is_empty() || clean.starts_with('.') {
            return None;
        }
        return Some(clean);
    }
    // Preserve collision-free safe filename for CJK / non-ASCII process names (e.g. `微信助手.exe`)
    let hash = fnv1a_64_hex(stripped);
    if clean.is_empty() || clean.starts_with('.') {
        Some(format!("u_{hash}"))
    } else {
        Some(format!("{clean}_{}", &hash[..10]))
    }
}

/// Records an observed `process_name -> full_exe_path` mapping (zero extra syscalls during capture).
pub fn remember_process_exe_path(proc_name: &str, exe_path: &str) {
    let Some(key) = normalize_process_key(proc_name) else {
        return;
    };
    let exe = exe_path.trim();
    if exe.is_empty() {
        return;
    }
    if let Ok(mut map) = proc_paths().write() {
        if map.len() >= MAX_PROC_PATHS && !map.contains_key(&key) {
            let remove_keys: Vec<String> = map.keys().take(MAX_PROC_PATHS / 4).cloned().collect();
            for k in remove_keys {
                map.remove(&k);
            }
        }
        map.insert(key, exe.to_string());
    }
}

pub fn app_icon_cache_path(storage_dir: &Path, proc_name: &str) -> Option<PathBuf> {
    let key = normalize_process_key(proc_name)?;
    Some(storage_dir.join("app_icons").join(format!("{key}.png")))
}

fn cache_key(storage_dir: &Path, proc_key: &str) -> String {
    format!("{}|{}", storage_dir.to_string_lossy(), proc_key)
}

fn refresh_running_process_paths_if_stale() {
    // Hold Mutex across check + scan + populate to eliminate TOCTOU thundering-herd and
    // false 90-second negative caching while another caller is scanning.
    let Ok(mut last_scan) = proc_scan_lock().lock() else {
        return;
    };
    if last_scan
        .map(|t| t.elapsed() < RUNNING_SCAN_TTL)
        .unwrap_or(false)
    {
        return;
    }

    let mut cap = 1024usize;
    let mut pids: Vec<u32>;
    let mut count;
    loop {
        pids = vec![0u32; cap];
        let mut bytes_returned = 0u32;
        let ok = unsafe {
            EnumProcesses(
                pids.as_mut_ptr(),
                (pids.len() * size_of::<u32>()) as u32,
                &mut bytes_returned,
            )
            .is_ok()
        };
        if !ok || bytes_returned == 0 {
            *last_scan = Some(Instant::now());
            return;
        }
        count = (bytes_returned as usize / size_of::<u32>()).min(pids.len());
        if count < cap || cap >= 16384 {
            break;
        }
        cap *= 2;
    }

    let mut discovered: Vec<(String, String)> = Vec::new();
    let mut buf = [0u16; 512];
    for &pid in &pids[..count] {
        if pid == 0 {
            continue;
        }
        unsafe {
            if let Ok(hproc) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                let mut len = buf.len() as u32;
                if QueryFullProcessImageNameW(
                    hproc,
                    PROCESS_NAME_WIN32,
                    PWSTR(buf.as_mut_ptr()),
                    &mut len,
                )
                .is_ok()
                    && len > 0
                {
                    let full = String::from_utf16_lossy(&buf[..len as usize]);
                    if let Some(stem) = Path::new(&full).file_stem().and_then(|s| s.to_str()) {
                        if let Some(key) = normalize_process_key(stem) {
                            discovered.push((key, full));
                        }
                    }
                }
                let _ = CloseHandle(hproc);
            }
        }
    }
    if let Ok(mut map) = proc_paths().write() {
        for (k, v) in discovered {
            if map.len() >= MAX_PROC_PATHS && !map.contains_key(&k) {
                break;
            }
            map.insert(k, v);
        }
    }
    *last_scan = Some(Instant::now());
}

fn find_exe_path_for_process(proc_key: &str) -> Option<String> {
    if let Ok(map) = proc_paths().read() {
        if let Some(p) = map.get(proc_key) {
            if Path::new(p).exists() {
                return Some(p.clone());
            }
        }
    }

    // Check common Windows directories before scanning all processes (instant for explorer/notepad/cmd/pwsh)
    if let Ok(windir) = std::env::var("WINDIR") {
        let base = PathBuf::from(windir);
        for candidate in [
            base.join(format!("{proc_key}.exe")),
            base.join("System32").join(format!("{proc_key}.exe")),
            base.join("System32")
                .join("WindowsPowerShell")
                .join("v1.0")
                .join(format!("{proc_key}.exe")),
            base.join("SysWOW64").join(format!("{proc_key}.exe")),
        ] {
            if candidate.exists() {
                let s = candidate.to_string_lossy().into_owned();
                remember_process_exe_path(proc_key, &s);
                return Some(s);
            }
        }
    }

    refresh_running_process_paths_if_stale();
    if let Ok(map) = proc_paths().read() {
        if let Some(p) = map.get(proc_key) {
            if Path::new(p).exists() {
                return Some(p.clone());
            }
        }
    }
    None
}

struct IconGuard(HICON);
impl Drop for IconGuard {
    fn drop(&mut self) {
        if !self.0.0.is_null() {
            unsafe {
                let _ = DestroyIcon(self.0);
            }
        }
    }
}

struct DibSurface {
    hdc: HDC,
    hbmp: HBITMAP,
    old_obj: HGDIOBJ,
    bits: *mut u8,
}

impl DibSurface {
    fn new(w: u32, h: u32) -> Option<Self> {
        unsafe {
            let hdc = CreateCompatibleDC(HDC::default());
            if hdc.0.is_null() {
                return None;
            }
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: -(h as i32), // top-down BGRA
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = ptr::null_mut();
            let Ok(hbmp) = CreateDIBSection(hdc, &bmi, DIB_RGB_COLORS, &mut bits, HANDLE::default(), 0)
            else {
                let _ = DeleteDC(hdc);
                return None;
            };
            if hbmp.0.is_null() || bits.is_null() {
                let _ = DeleteObject(hbmp);
                let _ = DeleteDC(hdc);
                return None;
            }
            let old_obj = SelectObject(hdc, hbmp);
            Some(Self {
                hdc,
                hbmp,
                old_obj,
                bits: bits as *mut u8,
            })
        }
    }

    fn pixels_mut(&mut self, len: usize) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.bits, len) }
    }

    fn pixels(&self, len: usize) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.bits, len) }
    }
}

impl Drop for DibSurface {
    fn drop(&mut self) {
        unsafe {
            let _ = SelectObject(self.hdc, self.old_obj);
            let _ = DeleteObject(self.hbmp);
            let _ = DeleteDC(self.hdc);
        }
    }
}

struct StaComGuard(bool);
impl StaComGuard {
    fn enter() -> Self {
        let ok = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() };
        Self(ok)
    }
}
impl Drop for StaComGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe {
                CoFreeUnusedLibraries();
                CoUninitialize();
            }
        }
    }
}

fn extract_hicon_from_exe(exe_path: &str) -> Option<IconGuard> {
    let wide: Vec<u16> = exe_path.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let mut large = HICON::default();
        let mut small = HICON::default();
        let extracted = ExtractIconExW(
            PCWSTR(wide.as_ptr()),
            0,
            Some(&mut large),
            Some(&mut small),
            1,
        );
        if extracted > 0 {
            if !large.0.is_null() {
                if !small.0.is_null() {
                    let _ = DestroyIcon(small);
                }
                return Some(IconGuard(large));
            }
            if !small.0.is_null() {
                return Some(IconGuard(small));
            }
        }
        // Fallback: Shell file icon (requires STA COM initialized on caller thread)
        let mut shfi = SHFILEINFOW::default();
        let flags = SHGFI_ICON | SHGFI_LARGEICON;
        if SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            FILE_ATTRIBUTE_NORMAL,
            Some(&mut shfi),
            size_of::<SHFILEINFOW>() as u32,
            flags,
        ) != 0
            && !shfi.hIcon.0.is_null()
        {
            return Some(IconGuard(shfi.hIcon));
        }
        let mut shfi_s = SHFILEINFOW::default();
        if SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            FILE_ATTRIBUTE_NORMAL,
            Some(&mut shfi_s),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_SMALLICON,
        ) != 0
            && !shfi_s.hIcon.0.is_null()
        {
            return Some(IconGuard(shfi_s.hIcon));
        }
    }
    None
}

/// Renders an `HICON` onto pure-black and pure-white 32bpp DIBs to recover exact, halo-free
/// straight-alpha 32bpp BGRA pixels (works identically for modern 32bpp ARGB and legacy 1-bit mask icons).
fn render_hicon_to_bgra(hicon: HICON, size: u32) -> Option<Vec<u8>> {
    let byte_len = (size as usize) * (size as usize) * 4;
    let mut surf = DibSurface::new(size, size)?;

    // Pass 1: Composite over opaque white
    surf.pixels_mut(byte_len).fill(255);
    unsafe {
        DrawIconEx(
            surf.hdc,
            0,
            0,
            hicon,
            size as i32,
            size as i32,
            0,
            HBRUSH::default(),
            DI_NORMAL,
        )
        .ok()?;
        let _ = GdiFlush();
    }
    let white = surf.pixels(byte_len).to_vec();

    // Pass 2: Composite over opaque black
    for px in surf.pixels_mut(byte_len).chunks_exact_mut(4) {
        px[0] = 0;
        px[1] = 0;
        px[2] = 0;
        px[3] = 255;
    }
    unsafe {
        DrawIconEx(
            surf.hdc,
            0,
            0,
            hicon,
            size as i32,
            size as i32,
            0,
            HBRUSH::default(),
            DI_NORMAL,
        )
        .ok()?;
        let _ = GdiFlush();
    }
    let black = surf.pixels(byte_len);

    let mut out = vec![0u8; byte_len];
    let mut any_visible = false;
    for i in (0..byte_len).step_by(4) {
        let db = white[i].saturating_sub(black[i]) as u32;
        let dg = white[i + 1].saturating_sub(black[i + 1]) as u32;
        let dr = white[i + 2].saturating_sub(black[i + 2]) as u32;
        let avg_diff = (db + dg + dr + 1) / 3;
        let a = 255u32.saturating_sub(avg_diff);
        if a == 0 {
            continue;
        }
        any_visible = true;
        let unpremul = |c: u8| -> u8 { (((c as u32) * 255 + (a / 2)) / a).min(255) as u8 };
        out[i] = unpremul(black[i]);
        out[i + 1] = unpremul(black[i + 1]);
        out[i + 2] = unpremul(black[i + 2]);
        out[i + 3] = a as u8;
    }
    if any_visible {
        Some(out)
    } else {
        None
    }
}

/// Extracts a 32x32 transparent PNG icon directly from an executable path without keeping any file handle open.
pub fn extract_exe_icon_png(exe_path: &str) -> Option<Vec<u8>> {
    let _sta = StaComGuard::enter();
    let icon = extract_hicon_from_exe(exe_path)?;
    let bgra = render_hicon_to_bgra(icon.0, ICON_PX)?;
    drop(icon);
    crate::clipboard::encode_bgra_to_png(ICON_PX, ICON_PX, &bgra)
}

fn insert_icon_cache_bounded(map: &mut HashMap<String, CacheEntry>, ckey: String, entry: CacheEntry) {
    if map.len() >= MAX_MEM_ICONS && !map.contains_key(&ckey) {
        let drop_keys: Vec<String> = map
            .iter()
            .filter(|(_, v)| !matches!(v, CacheEntry::Pending))
            .take(MAX_MEM_ICONS / 4)
            .map(|(k, _)| k.clone())
            .collect();
        for k in drop_keys {
            map.remove(&k);
        }
    }
    map.insert(ckey, entry);
}

fn prune_disk_icon_cache_if_over_quota(storage_dir: &Path, icons_dir: &Path) {
    let n = DISK_WRITE_SEQ.fetch_add(1, Ordering::Relaxed);
    if n % 16 != 0 {
        return;
    }
    let Ok(rd) = fs::read_dir(icons_dir) else {
        return;
    };
    let mut files: Vec<(PathBuf, SystemTime)> = Vec::new();
    for entry in rd.flatten() {
        let p = entry.path();
        if p.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("png"))
        {
            let mt = entry
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            files.push((p, mt));
        }
    }
    if files.len() <= MAX_DISK_ICONS {
        return;
    }
    files.sort_unstable_by_key(|(_, mt)| *mt);
    let remove_n = files.len() - MAX_DISK_ICONS + (MAX_DISK_ICONS / 8);
    let mut removed_keys: Vec<String> = Vec::with_capacity(remove_n);
    for (old_p, _) in files.into_iter().take(remove_n) {
        if let Some(stem) = old_p.file_stem().and_then(|s| s.to_str()) {
            removed_keys.push(cache_key(storage_dir, stem));
        }
        let _ = fs::remove_file(old_p);
    }
    if !removed_keys.is_empty() {
        if let Ok(mut map) = icon_cache().write() {
            for rk in removed_keys {
                map.remove(&rk);
            }
        }
    }
}

/// RAII guard guaranteeing a `Pending` cache entry NEVER stays permanently stuck on write errors or panics.
struct PendingFallbackGuard {
    ckey: String,
    settled: bool,
}

impl Drop for PendingFallbackGuard {
    fn drop(&mut self) {
        if !self.settled {
            if let Ok(mut map) = icon_cache().write() {
                map.insert(self.ckey.clone(), CacheEntry::Missing(Instant::now()));
            }
        }
    }
}

/// Synchronously ensures a cached 32x32 PNG exists for `proc_name` under `<storage_dir>/app_icons/`.
/// Returns the cached PNG path string on success.
pub fn ensure_app_icon_cached_sync(storage_dir: &Path, proc_name: &str) -> Option<String> {
    let key = normalize_process_key(proc_name)?;
    let ckey = cache_key(storage_dir, &key);
    let mut guard = PendingFallbackGuard {
        ckey: ckey.clone(),
        settled: false,
    };

    let icons_dir = storage_dir.join("app_icons");
    let out_path = icons_dir.join(format!("{key}.png"));
    if out_path.exists() {
        let s = out_path.to_string_lossy().into_owned();
        if let Ok(mut map) = icon_cache().write() {
            insert_icon_cache_bounded(&mut map, ckey, CacheEntry::Ready(s.clone()));
        }
        guard.settled = true;
        return Some(s);
    }

    let exe_path = find_exe_path_for_process(&key)?;
    let png_bytes = extract_exe_icon_png(&exe_path)?;

    let _ = fs::create_dir_all(&icons_dir);
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_path = icons_dir.join(format!("{key}.{}.{seq}.png.tmp", std::process::id()));
    if fs::write(&tmp_path, &png_bytes).is_ok() {
        if fs::rename(&tmp_path, &out_path).is_err() {
            let _ = fs::write(&out_path, &png_bytes);
            let _ = fs::remove_file(&tmp_path);
        }
    } else {
        let _ = fs::remove_file(&tmp_path);
    }

    if out_path.exists() {
        prune_disk_icon_cache_if_over_quota(storage_dir, &icons_dir);
        let s = out_path.to_string_lossy().into_owned();
        if let Ok(mut map) = icon_cache().write() {
            insert_icon_cache_bounded(&mut map, ckey, CacheEntry::Ready(s.clone()));
        }
        guard.settled = true;
        Some(s)
    } else {
        None
    }
}

fn worker_sender() -> &'static Sender<(u64, PathBuf, String)> {
    WORKER_TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<(u64, PathBuf, String)>();
        let _ = std::thread::Builder::new()
            .name("copybox-app-icon-worker".to_string())
            .spawn(move || {
                let _sta = StaComGuard::enter();
                let mut idle_cleaned = true;
                loop {
                    match rx.recv_timeout(Duration::from_millis(600)) {
                        Ok((gen, storage_dir, proc_key)) => {
                            if gen != CACHE_GEN.load(Ordering::Acquire) {
                                continue;
                            }
                            idle_cleaned = false;
                            if ensure_app_icon_cached_sync(&storage_dir, &proc_key).is_some()
                                && gen == CACHE_GEN.load(Ordering::Acquire)
                            {
                                notify_ui_icon_ready();
                            }
                        }
                        Err(RecvTimeoutError::Timeout) => {
                            if !idle_cleaned {
                                unsafe {
                                    CoFreeUnusedLibraries();
                                }
                                idle_cleaned = true;
                            }
                        }
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                }
            });
        tx
    })
}

/// Non-blocking UI hot-path lookup for a cached source-app icon PNG.
/// Never performs disk I/O or spawns unbounded threads on the UI thread; uncached processes are
/// queued to the single STA background worker which posts a coalesced repaint message once ready.
pub fn resolve_app_icon_nonblocking(storage_dir: &Path, proc_name: &str) -> Option<String> {
    let key = normalize_process_key(proc_name)?;
    let ckey = cache_key(storage_dir, &key);
    let state = icon_cache().read().ok().and_then(|m| m.get(&ckey).cloned());
    match state {
        Some(CacheEntry::Ready(path)) => return Some(path),
        Some(CacheEntry::Pending) => return None,
        Some(CacheEntry::Missing(at)) if at.elapsed() < NEGATIVE_TTL => return None,
        _ => {}
    }

    let gen = CACHE_GEN.load(Ordering::Acquire);
    if let Ok(mut map) = icon_cache().write() {
        if let Some(CacheEntry::Ready(path)) = map.get(&ckey) {
            return Some(path.clone());
        }
        if matches!(map.get(&ckey), Some(CacheEntry::Pending)) {
            return None;
        }
        insert_icon_cache_bounded(&mut map, ckey, CacheEntry::Pending);
    }
    let _ = worker_sender().send((gen, storage_dir.to_path_buf(), key));
    None
}

/// Background warm-up helper invoked right after capturing a clipboard item from a foreground process.
pub fn warm_app_icon_async(storage_dir: &Path, proc_name: &str) {
    let _ = resolve_app_icon_nonblocking(storage_dir, proc_name);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_process_key() {
        assert_eq!(normalize_process_key("Chrome.exe").as_deref(), Some("chrome"));
        assert_eq!(normalize_process_key("  WeChat  ").as_deref(), Some("wechat"));
        assert_eq!(
            normalize_process_key(r"C:\Windows\explorer.exe").as_deref(),
            Some("explorer")
        );
        assert_eq!(normalize_process_key("ApplicationFrameHost.exe"), None);
        assert_eq!(normalize_process_key("Unknown"), None);
        assert_eq!(normalize_process_key(""), None);
        // CJK / non-ASCII process names must produce collision-free safe keys
        let k1 = normalize_process_key("工具1.exe").expect("CJK key 1");
        let k2 = normalize_process_key("助手1.exe").expect("CJK key 2");
        let k3 = normalize_process_key("微信助手.exe").expect("pure CJK key");
        assert_ne!(k1, k2);
        assert_ne!(k1, k3);
        assert!(k3.starts_with("u_"));
    }

    #[test]
    fn test_extract_explorer_icon_to_png_and_cache() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "copybox_app_icon_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(&tmp_dir).expect("create temp dir");

        let cached = ensure_app_icon_cached_sync(&tmp_dir, "explorer.exe")
            .expect("explorer.exe must yield a real cached PNG icon");
        let bytes = crate::clipboard::read_file_bytes_delete_safe(Path::new(&cached), 1024 * 1024)
            .expect("cached PNG readable with FILE_SHARE_DELETE");
        assert!(bytes.len() > 64);
        assert_eq!(&bytes[0..8], b"\x89PNG\r\n\x1a\n");

        // Second lookup via non-blocking hot path returns immediately
        assert_eq!(
            resolve_app_icon_nonblocking(&tmp_dir, "explorer"),
            Some(cached.clone())
        );

        // Must be immediately deletable (zero lingering handles)
        fs::remove_dir_all(&tmp_dir).expect("icon cache dir must be immediately deletable");
    }
}
