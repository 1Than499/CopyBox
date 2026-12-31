use std::ffi::c_void;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use copybox_core::update_pkg::{
    extract_update_payload, ExtractedUpdatePayload, UpdatePackageError, MAX_UPDATE_DOWNLOAD_BYTES,
};
use copybox_core::updater::{
    is_allowed_update_redirect_host, parse_github_release_json, UpdateCheckError,
    UpdateCheckOutcome, UpdateReleaseInfo, GITHUB_API_HOST, GITHUB_LATEST_RELEASE_API_PATH,
};
use copybox_core::APP_VERSION;
use windows::core::{w, PCWSTR};
use windows::Win32::Networking::WinHttp::{
    WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
    WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
    WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_ACCESS_TYPE_NO_PROXY, WINHTTP_ADDREQ_FLAG_ADD,
    WINHTTP_DISABLE_REDIRECTS, WINHTTP_FLAG_SECURE, WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2,
    WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3, WINHTTP_OPEN_REQUEST_FLAGS,
    WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_OPTION_SECURE_PROTOCOLS, WINHTTP_QUERY_CONTENT_LENGTH,
    WINHTTP_QUERY_CUSTOM, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_LOCATION,
    WINHTTP_QUERY_STATUS_CODE,
};

struct WinHttpHandle(*mut c_void);

impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Checks GitHub Releases for a newer CopyBox version using Windows' built-in WinHTTP stack
/// (zero third-party TLS/HTTP crates, respects system proxy & system root certificates, bounded
/// timeouts, strictly read-only HTTPS GET).
pub fn check_latest_github_release() -> Result<UpdateCheckOutcome, UpdateCheckError> {
    const MAX_BODY_BYTES: usize = 512 * 1024;
    let ua = to_wide_null(&format!("CopyBox/{APP_VERSION}"));
    let host = to_wide_null(GITHUB_API_HOST);
    let path = to_wide_null(GITHUB_LATEST_RELEASE_API_PATH);
    let headers = to_wide_null(
        "Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n",
    );

    unsafe {
        let mut h_session = WinHttpOpen(
            PCWSTR(ua.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if h_session.is_null() {
            h_session = WinHttpOpen(
                PCWSTR(ua.as_ptr()),
                WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            );
        }
        if h_session.is_null() {
            return Err(UpdateCheckError::Network);
        }
        let _session_guard = WinHttpHandle(h_session);
        let _ = WinHttpSetTimeouts(h_session, 6000, 6000, 6000, 8000);
        // Explicitly enable TLS 1.2 / 1.3 for older Windows builds where legacy defaults omit TLS 1.2
        let tls_both = (WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2 | WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3)
            .to_ne_bytes();
        if WinHttpSetOption(
            Some(h_session),
            WINHTTP_OPTION_SECURE_PROTOCOLS,
            Some(&tls_both),
        )
        .is_err()
        {
            let tls12 = WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2.to_ne_bytes();
            let _ = WinHttpSetOption(
                Some(h_session),
                WINHTTP_OPTION_SECURE_PROTOCOLS,
                Some(&tls12),
            );
        }

        let h_connect = WinHttpConnect(h_session, PCWSTR(host.as_ptr()), 443, 0);
        if h_connect.is_null() {
            return Err(UpdateCheckError::Network);
        }
        let _connect_guard = WinHttpHandle(h_connect);

        let h_request = WinHttpOpenRequest(
            h_connect,
            w!("GET"),
            PCWSTR(path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if h_request.is_null() {
            return Err(UpdateCheckError::Network);
        }
        let _request_guard = WinHttpHandle(h_request);
        let _ = WinHttpSetTimeouts(h_request, 6000, 6000, 6000, 8000);

        let _ = WinHttpAddRequestHeaders(
            h_request,
            &headers[..headers.len().saturating_sub(1)],
            WINHTTP_ADDREQ_FLAG_ADD,
        );

        if WinHttpSendRequest(h_request, None, None, 0, 0, 0).is_err() {
            return Err(UpdateCheckError::Network);
        }
        if WinHttpReceiveResponse(h_request, std::ptr::null_mut()).is_err() {
            return Err(UpdateCheckError::Network);
        }

        let mut status_code: u32 = 0;
        let mut status_size: u32 = std::mem::size_of::<u32>() as u32;
        if WinHttpQueryHeaders(
            h_request,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&mut status_code as *mut u32).cast::<c_void>()),
            &mut status_size,
            std::ptr::null_mut(),
        )
        .is_err()
        {
            return Err(UpdateCheckError::Network);
        }

        if status_code == 404 {
            return Err(UpdateCheckError::NoRelease);
        }
        if status_code == 429 {
            return Err(UpdateCheckError::RateLimited);
        }
        if status_code == 403 {
            // Distinguish genuine GitHub rate-limit (`X-RateLimit-Remaining: 0`) from corporate
            // proxy / firewall 403 blocks so users get accurate diagnostics.
            let mut rl_buf = [0u16; 32];
            let mut rl_bytes = (rl_buf.len() * 2) as u32;
            let rl_is_zero = WinHttpQueryHeaders(
                h_request,
                WINHTTP_QUERY_CUSTOM,
                w!("X-RateLimit-Remaining"),
                Some(rl_buf.as_mut_ptr().cast::<c_void>()),
                &mut rl_bytes,
                std::ptr::null_mut(),
            )
            .is_ok()
                && {
                    let units = (rl_bytes as usize / 2).min(rl_buf.len());
                    String::from_utf16_lossy(&rl_buf[..units]).trim() == "0"
                };
            return Err(if rl_is_zero {
                UpdateCheckError::RateLimited
            } else {
                UpdateCheckError::Network
            });
        }
        if status_code != 200 {
            return Err(UpdateCheckError::Network);
        }

        let mut body: Vec<u8> = Vec::with_capacity(8192);
        loop {
            let mut avail: u32 = 0;
            if WinHttpQueryDataAvailable(h_request, &mut avail).is_err() {
                return Err(UpdateCheckError::Network);
            }
            if avail == 0 {
                break;
            }
            let remaining = MAX_BODY_BYTES.saturating_sub(body.len());
            if remaining == 0 {
                return Err(UpdateCheckError::Parse);
            }
            let to_read = (avail as usize).min(remaining).min(16384);
            let old_len = body.len();
            body.resize(old_len + to_read, 0);
            let mut read_now: u32 = 0;
            if WinHttpReadData(
                h_request,
                body[old_len..].as_mut_ptr().cast::<c_void>(),
                to_read as u32,
                &mut read_now,
            )
            .is_err()
            {
                return Err(UpdateCheckError::Network);
            }
            body.truncate(old_len + read_now as usize);
            if read_now == 0 {
                break;
            }
        }

        let json_str = String::from_utf8(body).map_err(|_| UpdateCheckError::Parse)?;
        parse_github_release_json(&json_str, APP_VERSION, cfg!(target_pointer_width = "32"))
    }
}

// ============================================================================
// In-Place Self-Update: Streaming Download, Verification, Atomic Swap & Relaunch
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelfUpdateProgress {
    Downloading { downloaded: u64, total: u64 },
    Verifying,
    Installing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelfUpdateError {
    Cancelled,
    InvalidUrl,
    Network(String),
    Package(UpdatePackageError),
    DirNotWritable(String),
    ReplaceFailed(String),
    RelaunchFailed(String),
}

impl std::fmt::Display for SelfUpdateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => write!(f, "update cancelled"),
            Self::InvalidUrl => write!(f, "invalid or untrusted download URL"),
            Self::Network(m) => write!(f, "{m}"),
            Self::Package(e) => write!(f, "{e}"),
            Self::DirNotWritable(m) => write!(f, "directory not writable: {m}"),
            Self::ReplaceFailed(m) => write!(f, "replace failed: {m}"),
            Self::RelaunchFailed(m) => write!(f, "relaunch failed: {m}"),
        }
    }
}

impl std::error::Error for SelfUpdateError {}

struct ParsedDownloadUrl {
    https: bool,
    host: String,
    port: u16,
    /// Full request path including query string (needed for signed CDN redirect URLs).
    path_and_query: String,
}

impl ParsedDownloadUrl {
    fn is_loopback(&self) -> bool {
        let h = self.host.trim().trim_matches(['[', ']']);
        h.eq_ignore_ascii_case("localhost") || h == "127.0.0.1" || h == "::1"
    }
}

fn parse_download_url(raw: &str, allow_loopback: bool) -> Result<ParsedDownloadUrl, SelfUpdateError> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 8192
        || trimmed.bytes().any(|b| b <= 0x20 || b >= 0x7F || b == b'\\')
    {
        return Err(SelfUpdateError::InvalidUrl);
    }
    let (https, rest) = if let Some(r) = trimmed.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        if !allow_loopback {
            return Err(SelfUpdateError::InvalidUrl);
        }
        (false, r)
    } else {
        return Err(SelfUpdateError::InvalidUrl);
    };
    let (authority, path_raw) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    if authority.is_empty() || authority.contains('@') {
        return Err(SelfUpdateError::InvalidUrl);
    }
    let default_port = if https { 443u16 } else { 80u16 };
    let (host, port) = if authority.starts_with('[') {
        let close = authority.find(']').ok_or(SelfUpdateError::InvalidUrl)?;
        let h = &authority[1..close];
        let after = &authority[close + 1..];
        let p = if after.is_empty() {
            default_port
        } else if let Some(ps) = after.strip_prefix(':') {
            ps.parse::<u16>().map_err(|_| SelfUpdateError::InvalidUrl)?
        } else {
            return Err(SelfUpdateError::InvalidUrl);
        };
        (h.to_string(), p)
    } else if let Some(colon) = authority.rfind(':') {
        let h = &authority[..colon];
        let ps = &authority[colon + 1..];
        if h.is_empty() || h.contains(':') {
            return Err(SelfUpdateError::InvalidUrl);
        }
        let p = ps.parse::<u16>().map_err(|_| SelfUpdateError::InvalidUrl)?;
        (h.to_string(), p)
    } else {
        (authority.to_string(), default_port)
    };
    if port == 0 || !is_allowed_update_redirect_host(&host, allow_loopback) {
        return Err(SelfUpdateError::InvalidUrl);
    }
    let parsed = ParsedDownloadUrl {
        https,
        host,
        port,
        path_and_query: path_raw.split('#').next().unwrap_or("/").to_string(),
    };
    if !parsed.https && !parsed.is_loopback() {
        return Err(SelfUpdateError::InvalidUrl);
    }
    Ok(parsed)
}

fn query_header_utf16(h_request: *mut c_void, query_flag: u32) -> Option<String> {
    let mut buf = vec![0u16; 4096];
    let mut byte_len = (buf.len() * 2) as u32;
    let ok = unsafe {
        WinHttpQueryHeaders(
            h_request,
            query_flag,
            PCWSTR::null(),
            Some(buf.as_mut_ptr().cast::<c_void>()),
            &mut byte_len,
            std::ptr::null_mut(),
        )
    };
    if ok.is_err() {
        return None;
    }
    let units = (byte_len as usize / 2).min(buf.len());
    let s = String::from_utf16_lossy(&buf[..units])
        .trim_end_matches('\0')
        .trim()
        .to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

/// Streams a release asset over WinHTTP with manual allowlisted redirects (max 5 hops),
/// mandatory TLS 1.2/1.3 for remote hosts, cancellation, hard size cap, and throttled progress.
pub fn download_update_bytes_with_progress(
    initial_url: &str,
    expected_size: u64,
    cancel: &AtomicBool,
    allow_loopback: bool,
    on_progress: &mut dyn FnMut(u64, u64),
) -> Result<Vec<u8>, SelfUpdateError> {
    const MAX_REDIRECTS: usize = 5;
    let mut cur_url = initial_url.trim().to_string();
    let ua = to_wide_null(&format!("CopyBox/{APP_VERSION}"));

    for hop in 0..=MAX_REDIRECTS {
        if cancel.load(Ordering::Relaxed) {
            return Err(SelfUpdateError::Cancelled);
        }
        let parsed = parse_download_url(&cur_url, allow_loopback)?;
        let host_w = to_wide_null(&parsed.host);
        let path_w = to_wide_null(&parsed.path_and_query);

        unsafe {
            let mut h_session = if parsed.is_loopback() {
                WinHttpOpen(
                    PCWSTR(ua.as_ptr()),
                    WINHTTP_ACCESS_TYPE_NO_PROXY,
                    PCWSTR::null(),
                    PCWSTR::null(),
                    0,
                )
            } else {
                WinHttpOpen(
                    PCWSTR(ua.as_ptr()),
                    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                    PCWSTR::null(),
                    PCWSTR::null(),
                    0,
                )
            };
            if h_session.is_null() {
                h_session = WinHttpOpen(
                    PCWSTR(ua.as_ptr()),
                    WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                    PCWSTR::null(),
                    PCWSTR::null(),
                    0,
                );
            }
            if h_session.is_null() {
                return Err(SelfUpdateError::Network("WinHttpOpen failed".to_string()));
            }
            let _session_guard = WinHttpHandle(h_session);
            let _ = WinHttpSetTimeouts(h_session, 8000, 8000, 10000, 15000);

            if parsed.https {
                let tls_both = (WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2
                    | WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3)
                    .to_ne_bytes();
                if WinHttpSetOption(
                    Some(h_session),
                    WINHTTP_OPTION_SECURE_PROTOCOLS,
                    Some(&tls_both),
                )
                .is_err()
                {
                    let tls12 = WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2.to_ne_bytes();
                    let _ = WinHttpSetOption(
                        Some(h_session),
                        WINHTTP_OPTION_SECURE_PROTOCOLS,
                        Some(&tls12),
                    );
                }
            }

            let h_connect = WinHttpConnect(h_session, PCWSTR(host_w.as_ptr()), parsed.port, 0);
            if h_connect.is_null() {
                return Err(SelfUpdateError::Network("WinHttpConnect failed".to_string()));
            }
            let _connect_guard = WinHttpHandle(h_connect);

            let req_flags = if parsed.https {
                WINHTTP_FLAG_SECURE
            } else {
                WINHTTP_OPEN_REQUEST_FLAGS(0)
            };
            let h_request = WinHttpOpenRequest(
                h_connect,
                w!("GET"),
                PCWSTR(path_w.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                req_flags,
            );
            if h_request.is_null() {
                return Err(SelfUpdateError::Network(
                    "WinHttpOpenRequest failed".to_string(),
                ));
            }
            let _request_guard = WinHttpHandle(h_request);
            let _ = WinHttpSetTimeouts(h_request, 8000, 8000, 10000, 15000);

            // Disable automatic redirects so every hop is checked against scheme & host allowlist.
            let disable_redir = WINHTTP_DISABLE_REDIRECTS.to_ne_bytes();
            let _ = WinHttpSetOption(
                Some(h_request),
                WINHTTP_OPTION_DISABLE_FEATURE,
                Some(&disable_redir),
            );

            if WinHttpSendRequest(h_request, None, None, 0, 0, 0).is_err() {
                return Err(SelfUpdateError::Network(
                    "WinHttpSendRequest failed".to_string(),
                ));
            }
            if WinHttpReceiveResponse(h_request, std::ptr::null_mut()).is_err() {
                return Err(SelfUpdateError::Network(
                    "WinHttpReceiveResponse failed".to_string(),
                ));
            }

            let mut status_code: u32 = 0;
            let mut status_size: u32 = std::mem::size_of::<u32>() as u32;
            if WinHttpQueryHeaders(
                h_request,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some((&mut status_code as *mut u32).cast::<c_void>()),
                &mut status_size,
                std::ptr::null_mut(),
            )
            .is_err()
            {
                return Err(SelfUpdateError::Network(
                    "WinHttpQueryHeaders status failed".to_string(),
                ));
            }

            if matches!(status_code, 301 | 302 | 303 | 307 | 308) {
                if hop == MAX_REDIRECTS {
                    return Err(SelfUpdateError::Network("too many redirects".to_string()));
                }
                let Some(loc) = query_header_utf16(h_request, WINHTTP_QUERY_LOCATION) else {
                    return Err(SelfUpdateError::Network(
                        "redirect missing Location header".to_string(),
                    ));
                };
                cur_url = if loc.starts_with("//") {
                    let scheme = if parsed.https { "https" } else { "http" };
                    format!("{scheme}:{loc}")
                } else if loc.starts_with('/') {
                    let scheme = if parsed.https { "https" } else { "http" };
                    let default_p = if parsed.https { 443 } else { 80 };
                    let host_fmt = if parsed.host.contains(':') {
                        format!("[{}]", parsed.host)
                    } else {
                        parsed.host.clone()
                    };
                    if parsed.port == default_p {
                        format!("{scheme}://{host_fmt}{loc}")
                    } else {
                        format!("{scheme}://{host_fmt}:{}{loc}", parsed.port)
                    }
                } else {
                    loc
                };
                continue;
            }

            if status_code != 200 {
                return Err(SelfUpdateError::Network(format!("HTTP {status_code}")));
            }

            let content_len = query_header_utf16(h_request, WINHTTP_QUERY_CONTENT_LENGTH)
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            let total_size = if content_len > 0 {
                content_len
            } else {
                expected_size
            };
            if total_size as usize > MAX_UPDATE_DOWNLOAD_BYTES {
                return Err(SelfUpdateError::Package(
                    UpdatePackageError::PayloadTooLarge,
                ));
            }

            let cap = (total_size as usize)
                .min(MAX_UPDATE_DOWNLOAD_BYTES)
                .max(16 * 1024);
            let mut body: Vec<u8> = Vec::with_capacity(cap.min(8 * 1024 * 1024));
            let mut last_notify_bytes: u64 = 0;
            let mut last_notify_at = Instant::now();
            on_progress(0, total_size);

            loop {
                if cancel.load(Ordering::Relaxed) {
                    return Err(SelfUpdateError::Cancelled);
                }
                let mut avail: u32 = 0;
                if WinHttpQueryDataAvailable(h_request, &mut avail).is_err() {
                    return Err(SelfUpdateError::Network(
                        "WinHttpQueryDataAvailable failed".to_string(),
                    ));
                }
                if avail == 0 {
                    break;
                }
                let remaining = MAX_UPDATE_DOWNLOAD_BYTES.saturating_sub(body.len());
                if remaining == 0 {
                    return Err(SelfUpdateError::Package(
                        UpdatePackageError::PayloadTooLarge,
                    ));
                }
                let to_read = (avail as usize).min(remaining).min(32 * 1024);
                let old_len = body.len();
                body.resize(old_len + to_read, 0);
                let mut read_now: u32 = 0;
                if WinHttpReadData(
                    h_request,
                    body[old_len..].as_mut_ptr().cast::<c_void>(),
                    to_read as u32,
                    &mut read_now,
                )
                .is_err()
                {
                    return Err(SelfUpdateError::Network(
                        "WinHttpReadData failed".to_string(),
                    ));
                }
                body.truncate(old_len + read_now as usize);
                if read_now == 0 {
                    break;
                }
                let dl = body.len() as u64;
                if dl.saturating_sub(last_notify_bytes) >= 64 * 1024
                    || last_notify_at.elapsed() >= Duration::from_millis(60)
                {
                    on_progress(dl, total_size.max(dl));
                    last_notify_bytes = dl;
                    last_notify_at = Instant::now();
                }
            }
            let final_len = body.len() as u64;
            on_progress(final_len, total_size.max(final_len));
            return Ok(body);
        }
    }
    Err(SelfUpdateError::Network("too many redirects".to_string()))
}

fn sibling_artifact_path(exe_path: &Path, suffix: &str) -> PathBuf {
    let mut name = exe_path
        .file_name()
        .map(|s| s.to_os_string())
        .unwrap_or_else(|| "CopyBox.exe".into());
    name.push(suffix);
    exe_path.with_file_name(name)
}

fn probe_dir_writable(dir: &Path) -> Result<(), SelfUpdateError> {
    let probe = dir.join(format!(".copybox_upd_probe_{}", std::process::id()));
    let mut f = fs::File::create(&probe)
        .map_err(|e| SelfUpdateError::DirNotWritable(e.to_string()))?;
    let res = f.write_all(b"ok");
    drop(f);
    let _ = fs::remove_file(&probe);
    res.map_err(|e| SelfUpdateError::DirNotWritable(e.to_string()))
}

/// Performs two-phase atomic on-disk replacement of `current_exe`:
/// 1. Writes `<exe>.new` and flushes (`sync_all`).
/// 2. Renames running `<exe>` -> `<exe>.old` (permitted on Windows NTFS).
/// 3. Renames `<exe>.new` -> `<exe>`; rolls back `<exe>.old` -> `<exe>` if step 3 fails.
pub fn stage_and_swap_executable(
    current_exe: &Path,
    payload: &ExtractedUpdatePayload,
) -> Result<(), SelfUpdateError> {
    let Some(dir) = current_exe.parent() else {
        return Err(SelfUpdateError::ReplaceFailed("invalid exe parent".to_string()));
    };
    let new_path = sibling_artifact_path(current_exe, ".new");
    let old_path = sibling_artifact_path(current_exe, ".old");

    let _ = fs::remove_file(&new_path);
    {
        let mut f = fs::File::create(&new_path)
            .map_err(|e| SelfUpdateError::DirNotWritable(e.to_string()))?;
        if let Err(e) = f.write_all(&payload.exe_bytes).and_then(|()| f.sync_all()) {
            drop(f);
            let _ = fs::remove_file(&new_path);
            return Err(SelfUpdateError::DirNotWritable(e.to_string()));
        }
    }

    let _ = fs::remove_file(&old_path);
    if let Err(e) = fs::rename(current_exe, &old_path) {
        let _ = fs::remove_file(&new_path);
        return Err(SelfUpdateError::ReplaceFailed(e.to_string()));
    }
    if let Err(e) = fs::rename(&new_path, current_exe) {
        // Attempt immediate rollback so the user is never left without `CopyBox.exe`.
        let _ = fs::rename(&old_path, current_exe);
        let _ = fs::remove_file(&new_path);
        return Err(SelfUpdateError::ReplaceFailed(e.to_string()));
    }

    // Best-effort atomic update of sibling `使用说明.txt` when present in portable folders.
    if let Some(ref readme_bytes) = payload.readme_bytes {
        let readme_path = dir.join("使用说明.txt");
        if readme_path.exists() {
            let readme_tmp = dir.join("使用说明.txt.new");
            if let Ok(mut rf) = fs::File::create(&readme_tmp) {
                if rf.write_all(readme_bytes).and_then(|()| rf.sync_all()).is_ok() {
                    drop(rf);
                    let _ = fs::remove_file(&readme_path);
                    let _ = fs::rename(&readme_tmp, &readme_path);
                } else {
                    drop(rf);
                    let _ = fs::remove_file(&readme_tmp);
                }
            }
        }
    }
    Ok(())
}

/// Downloads, verifies (SHA-256 + CRC-32 + PE arch), and atomically stages the new executable.
pub fn download_and_stage_self_update(
    info: &UpdateReleaseInfo,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(SelfUpdateProgress),
) -> Result<PathBuf, SelfUpdateError> {
    let Some(dl_url) = info.download_url.as_deref() else {
        return Err(SelfUpdateError::InvalidUrl);
    };
    let current_exe = std::env::current_exe()
        .map_err(|e| SelfUpdateError::ReplaceFailed(e.to_string()))?;
    if let Some(dir) = current_exe.parent() {
        probe_dir_writable(dir)?;
    }
    let raw = download_update_bytes_with_progress(
        dl_url,
        info.asset_size,
        cancel,
        false,
        &mut |downloaded, total| {
            on_progress(SelfUpdateProgress::Downloading { downloaded, total });
        },
    )?;
    if cancel.load(Ordering::Relaxed) {
        return Err(SelfUpdateError::Cancelled);
    }
    on_progress(SelfUpdateProgress::Verifying);
    let payload = extract_update_payload(
        &raw,
        info.is_zip_asset(),
        info.asset_sha256.as_deref(),
        cfg!(target_pointer_width = "32"),
    )
    .map_err(SelfUpdateError::Package)?;
    if cancel.load(Ordering::Relaxed) {
        return Err(SelfUpdateError::Cancelled);
    }
    on_progress(SelfUpdateProgress::Installing);
    stage_and_swap_executable(&current_exe, &payload)?;
    Ok(current_exe)
}

/// Spawns the freshly swapped `CopyBox.exe` so it waits for mutex release, cleans `.old`, and
/// displays a confirmation toast announcing the completed upgrade.
pub fn launch_updated_copybox(exe_path: &Path, prev_version: &str) -> Result<(), SelfUpdateError> {
    let mut cmd = Command::new(exe_path);
    cmd.args(["--wait-mutex", "--cleanup-old-exe", "--updated-from", prev_version]);
    if let Some(dir) = exe_path.parent() {
        cmd.current_dir(dir);
    }
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| SelfUpdateError::RelaunchFailed(e.to_string()))
}

/// Removes leftover `<exe>.old` and `<exe>.new` files after an update relaunch.
/// When `retry_background` is true and `.old` is still locked by the exiting process, spawns a
/// single short-lived retry thread (max 15 × 150ms) and exits cleanly.
pub fn cleanup_old_update_artifacts(exe_path: &Path, retry_background: bool) {
    let new_path = sibling_artifact_path(exe_path, ".new");
    let old_path = sibling_artifact_path(exe_path, ".old");
    let _ = fs::remove_file(&new_path);
    if !old_path.exists() {
        return;
    }
    if fs::remove_file(&old_path).is_ok() || !retry_background {
        return;
    }
    std::thread::spawn(move || {
        for _ in 0..15 {
            std::thread::sleep(Duration::from_millis(150));
            if !old_path.exists() || fs::remove_file(&old_path).is_ok() {
                break;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::net::TcpListener;
    use std::sync::Arc;

    fn make_arch_pe() -> Vec<u8> {
        let mut exe = vec![0u8; 2048];
        exe[0..2].copy_from_slice(b"MZ");
        let e_lfanew: u32 = 0x80;
        exe[0x3C..0x40].copy_from_slice(&e_lfanew.to_le_bytes());
        let off = e_lfanew as usize;
        exe[off..off + 4].copy_from_slice(b"PE\0\0");
        let machine: u16 = if cfg!(target_pointer_width = "32") {
            0x014C
        } else {
            0x8664
        };
        exe[off + 4..off + 6].copy_from_slice(&machine.to_le_bytes());
        exe[off + 22..off + 24].copy_from_slice(&0x0002u16.to_le_bytes());
        exe
    }

    fn make_store_zip(name: &str, data: &[u8]) -> Vec<u8> {
        let crc = copybox_core::update_pkg::crc32_ieee(data);
        let nb = name.as_bytes();
        let mut out = Vec::new();
        out.extend_from_slice(&0x0403_4B50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0x0800u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(nb.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(nb);
        out.extend_from_slice(data);
        let cd_off = out.len() as u32;
        out.extend_from_slice(&0x0201_4B50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0x0800u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(nb.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(nb);
        let cd_size = out.len() as u32 - cd_off;
        out.extend_from_slice(&0x0605_4B50u32.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_off.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    #[test]
    fn test_winhttp_redirect_download_cancel_and_atomic_swap() {
        let pe = make_arch_pe();
        let zip_bytes = make_store_zip("CopyBox.exe", &pe);
        let zip_srv = zip_bytes.clone();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_srv = Arc::clone(&stop);

        let srv = std::thread::spawn(move || {
            let _ = listener.set_nonblocking(true);
            while !stop_srv.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                        let mut buf = [0u8; 2048];
                        let n = stream.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req.lines().next().unwrap_or("").split_whitespace().nth(1).unwrap_or("/");
                        if path == "/redirect" {
                            let loc = format!("http://127.0.0.1:{port}/asset.zip?sig=ok");
                            let resp = format!("HTTP/1.1 302 Found\r\nLocation: {loc}\r\nContent-Length: 0\r\n\r\n");
                            let _ = stream.write_all(resp.as_bytes());
                        } else if path == "/rel-redirect" {
                            let loc = format!("//127.0.0.1:{port}/asset.zip?sig=rel");
                            let resp = format!("HTTP/1.1 302 Found\r\nLocation: {loc}\r\nContent-Length: 0\r\n\r\n");
                            let _ = stream.write_all(resp.as_bytes());
                        } else if path == "/bad-redirect" {
                            let resp = "HTTP/1.1 302 Found\r\nLocation: https://evil.example.com/fake.zip\r\nContent-Length: 0\r\n\r\n";
                            let _ = stream.write_all(resp.as_bytes());
                        } else if path.starts_with("/asset.zip") {
                            let hdr = format!(
                                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/zip\r\n\r\n",
                                zip_srv.len()
                            );
                            let _ = stream.write_all(hdr.as_bytes());
                            let _ = stream.write_all(&zip_srv);
                        } else {
                            let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });

        let cancel = AtomicBool::new(false);
        let mut seen_progress = Vec::new();
        let downloaded = download_update_bytes_with_progress(
            &format!("http://127.0.0.1:{port}/redirect"),
            0,
            &cancel,
            true,
            &mut |d, t| seen_progress.push((d, t)),
        )
        .unwrap();
        assert_eq!(downloaded, zip_bytes);
        assert!(seen_progress.last().is_some_and(|&(d, _)| d == zip_bytes.len() as u64));

        // Protocol-relative redirect (`//host/path`) must resolve cleanly against current scheme
        let rel_dl = download_update_bytes_with_progress(
            &format!("http://127.0.0.1:{port}/rel-redirect"),
            0,
            &cancel,
            true,
            &mut |_, _| {},
        )
        .unwrap();
        assert_eq!(rel_dl, zip_bytes);

        // Untrusted redirect host MUST be blocked
        assert_eq!(
            download_update_bytes_with_progress(
                &format!("http://127.0.0.1:{port}/bad-redirect"),
                0,
                &cancel,
                true,
                &mut |_, _| {},
            )
            .unwrap_err(),
            SelfUpdateError::InvalidUrl
        );

        // Pre-set cancel flag stops immediately
        let cancelled = AtomicBool::new(true);
        assert_eq!(
            download_update_bytes_with_progress(
                &format!("http://127.0.0.1:{port}/redirect"),
                0,
                &cancelled,
                true,
                &mut |_, _| {},
            )
            .unwrap_err(),
            SelfUpdateError::Cancelled
        );

        // Verify extraction + atomic swap + cleanup
        let payload =
            extract_update_payload(&downloaded, true, None, cfg!(target_pointer_width = "32"))
                .unwrap();
        let tmp_dir = std::env::temp_dir().join(format!("cb_selfupd_swap_{}_{}", std::process::id(), port));
        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(&tmp_dir).unwrap();
        let fake_exe = tmp_dir.join("CopyBox.exe");
        fs::write(&fake_exe, b"OLD_BINARY_DATA").unwrap();
        stage_and_swap_executable(&fake_exe, &payload).unwrap();
        assert_eq!(fs::read(&fake_exe).unwrap(), pe);
        assert_eq!(fs::read(sibling_artifact_path(&fake_exe, ".old")).unwrap(), b"OLD_BINARY_DATA");
        cleanup_old_update_artifacts(&fake_exe, false);
        assert!(!sibling_artifact_path(&fake_exe, ".old").exists());
        assert!(!sibling_artifact_path(&fake_exe, ".new").exists());

        stop.store(true, Ordering::Relaxed);
        let _ = srv.join();
        let _ = fs::remove_dir_all(&tmp_dir);
    }
}
