use std::ffi::c_void;

use copybox_core::updater::{
    parse_github_release_json, UpdateCheckError, UpdateCheckOutcome, GITHUB_API_HOST,
    GITHUB_LATEST_RELEASE_API_PATH,
};
use copybox_core::APP_VERSION;
use windows::core::{w, PCWSTR};
use windows::Win32::Networking::WinHttp::{
    WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
    WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
    WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_ADDREQ_FLAG_ADD,
    WINHTTP_FLAG_SECURE, WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2,
    WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3, WINHTTP_OPTION_SECURE_PROTOCOLS, WINHTTP_QUERY_CUSTOM,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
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
