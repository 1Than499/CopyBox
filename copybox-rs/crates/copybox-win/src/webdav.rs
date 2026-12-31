use std::ffi::c_void;
use std::sync::Arc;

use copybox_core::database::DatabaseService;
use copybox_core::models::AppSettings;
use copybox_core::profile_backup::{
    apply_scoped_sync_package, build_scoped_sync_package, collect_package_image_filenames,
    decode_backup_package_from_str, decrypt_webdav_binary, encode_backup_package_to_string,
    encrypt_webdav_binary,
};
use copybox_core::webdav::{
    build_basic_auth_header, has_valid_image_magic, image_mime_for_filename,
    parse_propfind_image_filenames, parse_webdav_url, ParsedWebDavUrl, WebDavError,
    WebDavMergeStats, WebDavOpKind, WebDavSyncScope, MAX_WEBDAV_IMAGES, MAX_WEBDAV_IMAGE_BYTES,
    MAX_WEBDAV_PAYLOAD_BYTES, MAX_WEBDAV_TOTAL_IMAGE_BYTES, WEBDAV_IMAGES_DIR_NAME,
};
use copybox_core::APP_VERSION;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Networking::WinHttp::{
    WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
    WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
    WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_ACCESS_TYPE_NO_PROXY, WINHTTP_ADDREQ_FLAG_ADD,
    WINHTTP_DISABLE_REDIRECTS, WINHTTP_FLAG_SECURE, WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2,
    WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3, WINHTTP_OPTION_DISABLE_FEATURE,
    WINHTTP_OPTION_SECURE_PROTOCOLS, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};
use windows::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
};

const DPAPI_PREFIX: &str = "dpapi:";
const DPAPI_ENTROPY: &[u8] = b"CopyBoxWebDavSecretV1";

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

/// Protects a WebDAV secret using Windows DPAPI (bound to current Windows user profile).
/// Returns empty string for empty input; otherwise `"dpapi:<hex>"`.
pub fn protect_secret(plain: &str) -> Result<String, String> {
    if plain.is_empty() {
        return Ok(String::new());
    }
    let bytes = plain.as_bytes();
    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr() as *mut u8,
    };
    let entropy = CRYPT_INTEGER_BLOB {
        cbData: DPAPI_ENTROPY.len() as u32,
        pbData: DPAPI_ENTROPY.as_ptr() as *mut u8,
    };
    let mut out_blob = CRYPT_INTEGER_BLOB::default();
    let ok = unsafe {
        CryptProtectData(
            &in_blob,
            PCWSTR::null(),
            Some(&entropy),
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };
    if ok.is_err() || out_blob.pbData.is_null() || out_blob.cbData == 0 {
        return Err("DPAPI CryptProtectData failed".to_string());
    }
    let slice = unsafe { std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize) };
    let encoded = format!("{DPAPI_PREFIX}{}", hex_encode_lower(slice));
    unsafe {
        let _ = LocalFree(HLOCAL(out_blob.pbData as *mut c_void));
    }
    Ok(encoded)
}

/// Decrypts a `"dpapi:<hex>"` secret stored by `protect_secret`.
pub fn unprotect_secret(stored: &str) -> Option<String> {
    let trimmed = stored.trim();
    if trimmed.is_empty() {
        return None;
    }
    let hex_part = trimmed.strip_prefix(DPAPI_PREFIX)?;
    let cipher_bytes = hex_decode(hex_part)?;
    if cipher_bytes.is_empty() {
        return None;
    }
    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: cipher_bytes.len() as u32,
        pbData: cipher_bytes.as_ptr() as *mut u8,
    };
    let entropy = CRYPT_INTEGER_BLOB {
        cbData: DPAPI_ENTROPY.len() as u32,
        pbData: DPAPI_ENTROPY.as_ptr() as *mut u8,
    };
    let mut out_blob = CRYPT_INTEGER_BLOB::default();
    let ok = unsafe {
        CryptUnprotectData(
            &in_blob,
            None,
            Some(&entropy),
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };
    if ok.is_err() || out_blob.pbData.is_null() {
        return None;
    }
    let slice = unsafe { std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize) };
    let res = String::from_utf8(slice.to_vec()).ok();
    unsafe {
        let _ = LocalFree(HLOCAL(out_blob.pbData as *mut c_void));
    }
    res
}

fn hex_encode_lower(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(DIGITS[(b >> 4) as usize] as char);
        out.push(DIGITS[(b & 0x0F) as usize] as char);
    }
    out
}

fn hex_decode(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(s.len() / 2);
    let bytes = s.as_bytes();
    let val = |c: u8| -> Option<u8> {
        match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            b'A'..=b'F' => Some(c - b'A' + 10),
            _ => None,
        }
    };
    let mut i = 0;
    while i < bytes.len() {
        let hi = val(bytes[i])?;
        let lo = val(bytes[i + 1])?;
        out.push((hi << 4) | lo);
        i += 2;
    }
    Some(out)
}

#[derive(Debug, Clone)]
pub struct WebDavConnectionConfig {
    pub url: String,
    pub username: String,
    pub password: String,
    pub e2e_password: String,
}

#[derive(Debug, Clone)]
pub enum WebDavExecOutput {
    TestOk { dir_exists: bool },
    PushOk { bytes: usize, images_uploaded: usize },
    PullOk { stats: WebDavMergeStats, merged_settings: Option<Box<AppSettings>> },
    SyncOk {
        had_remote: bool,
        stats: WebDavMergeStats,
        uploaded_bytes: usize,
        merged_settings: Option<Box<AppSettings>>,
    },
}

fn winhttp_send(
    parsed: &ParsedWebDavUrl,
    method: &str,
    path: &str,
    auth_header: &str,
    extra_headers: &str,
    body: Option<&[u8]>,
    read_body: bool,
) -> Result<(u32, Vec<u8>), WebDavError> {
    winhttp_send_capped(
        parsed,
        method,
        path,
        auth_header,
        extra_headers,
        body,
        read_body,
        MAX_WEBDAV_PAYLOAD_BYTES,
    )
}

/// Reusable WinHTTP session + connection handle so multi-image WebDAV sync shares
/// one HTTP/1.1 Keep-Alive connection and performs only a single TCP+TLS handshake.
struct WinHttpClient {
    _session: WinHttpHandle,
    connect: WinHttpHandle,
    https: bool,
}

impl WinHttpClient {
    fn connect(parsed: &ParsedWebDavUrl) -> Result<Self, WebDavError> {
        let ua = to_wide_null(&format!("CopyBox/{APP_VERSION}"));
        let host = to_wide_null(&parsed.host);
        unsafe {
            // Bypass system proxy for loopback (`127.0.0.1` / `localhost` / `::1`) so local NAS / mock
            // tests never fail through corporate or Clash proxies.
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
                return Err(WebDavError::Network("WinHttpOpen failed".to_string()));
            }
            let session_guard = WinHttpHandle(h_session);
            let _ = WinHttpSetTimeouts(h_session, 8000, 8000, 15000, 20000);

            if parsed.https {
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
            }

            let h_connect = WinHttpConnect(h_session, PCWSTR(host.as_ptr()), parsed.port, 0);
            if h_connect.is_null() {
                return Err(WebDavError::Network("WinHttpConnect failed".to_string()));
            }
            Ok(Self {
                _session: session_guard,
                connect: WinHttpHandle(h_connect),
                https: parsed.https,
            })
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn send(
        &self,
        method: &str,
        path: &str,
        auth_header: &str,
        extra_headers: &str,
        body: Option<&[u8]>,
        read_body: bool,
        max_resp_bytes: usize,
    ) -> Result<(u32, Vec<u8>), WebDavError> {
        let w_method = to_wide_null(method);
        let w_path = to_wide_null(path);

        let mut hdr_str = format!("Authorization: {auth_header}\r\n");
        if !extra_headers.is_empty() {
            hdr_str.push_str(extra_headers);
            if !hdr_str.ends_with("\r\n") {
                hdr_str.push_str("\r\n");
            }
        }
        let w_headers = to_wide_null(&hdr_str);

        unsafe {
            let flags = if self.https {
                WINHTTP_FLAG_SECURE
            } else {
                windows::Win32::Networking::WinHttp::WINHTTP_OPEN_REQUEST_FLAGS(0)
            };
            let h_request = WinHttpOpenRequest(
                self.connect.0,
                PCWSTR(w_method.as_ptr()),
                PCWSTR(w_path.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                flags,
            );
            if h_request.is_null() {
                return Err(WebDavError::Network("WinHttpOpenRequest failed".to_string()));
            }
            let _request_guard = WinHttpHandle(h_request);
            let _ = WinHttpSetTimeouts(h_request, 8000, 8000, 15000, 20000);
            // Never auto-follow redirects so `Authorization: Basic` can never leak to another host/HTTP.
            let disable_redir = WINHTTP_DISABLE_REDIRECTS.to_ne_bytes();
            let _ = WinHttpSetOption(
                Some(h_request),
                WINHTTP_OPTION_DISABLE_FEATURE,
                Some(&disable_redir),
            );

            let _ = WinHttpAddRequestHeaders(
                h_request,
                &w_headers[..w_headers.len().saturating_sub(1)],
                WINHTTP_ADDREQ_FLAG_ADD,
            );

            let (opt_ptr, opt_len) = match body {
                Some(b) if !b.is_empty() => (Some(b.as_ptr() as *const c_void), b.len() as u32),
                _ => (None, 0u32),
            };
            if WinHttpSendRequest(h_request, None, opt_ptr, opt_len, opt_len, 0).is_err() {
                return Err(WebDavError::Network("WinHttpSendRequest failed".to_string()));
            }
            if WinHttpReceiveResponse(h_request, std::ptr::null_mut()).is_err() {
                return Err(WebDavError::Network("WinHttpReceiveResponse failed".to_string()));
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
                return Err(WebDavError::Network("WinHttpQueryHeaders failed".to_string()));
            }

            if !read_body {
                return Ok((status_code, Vec::new()));
            }
            let mut resp_body: Vec<u8> = Vec::new();
            loop {
                let mut avail: u32 = 0;
                if WinHttpQueryDataAvailable(h_request, &mut avail).is_err() {
                    return Err(WebDavError::Network("WinHttpQueryDataAvailable failed".to_string()));
                }
                if avail == 0 {
                    break;
                }
                let remaining = max_resp_bytes.saturating_sub(resp_body.len());
                if remaining == 0 {
                    return Err(WebDavError::PayloadTooLarge);
                }
                let to_read = (avail as usize).min(remaining).min(32768);
                let old_len = resp_body.len();
                resp_body.resize(old_len + to_read, 0);
                let mut read_now: u32 = 0;
                if WinHttpReadData(
                    h_request,
                    resp_body[old_len..].as_mut_ptr().cast::<c_void>(),
                    to_read as u32,
                    &mut read_now,
                )
                .is_err()
                {
                    return Err(WebDavError::Network("WinHttpReadData failed".to_string()));
                }
                resp_body.truncate(old_len + read_now as usize);
                if read_now == 0 {
                    break;
                }
            }

            Ok((status_code, resp_body))
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn winhttp_send_capped(
    parsed: &ParsedWebDavUrl,
    method: &str,
    path: &str,
    auth_header: &str,
    extra_headers: &str,
    body: Option<&[u8]>,
    read_body: bool,
    max_resp_bytes: usize,
) -> Result<(u32, Vec<u8>), WebDavError> {
    WinHttpClient::connect(parsed)?.send(
        method,
        path,
        auth_header,
        extra_headers,
        body,
        read_body,
        max_resp_bytes,
    )
}

pub fn test_webdav_connection(cfg: &WebDavConnectionConfig) -> Result<bool, WebDavError> {
    let parsed = parse_webdav_url(&cfg.url)?;
    let auth = build_basic_auth_header(&cfg.username, &cfg.password)?;
    let (code, _) = winhttp_send(
        &parsed,
        "PROPFIND",
        &parsed.dir_path,
        &auth,
        "Depth: 0\r\n",
        None,
        false,
    )?;
    match code {
        200 | 204 | 207 => Ok(true),
        404 => Ok(false),
        401 | 403 => Err(WebDavError::AuthFailed),
        405 => {
            // Some minimal servers reject PROPFIND; fallback to GET on target file.
            let (g_code, _) = winhttp_send(&parsed, "GET", &parsed.file_path, &auth, "", None, false)?;
            match g_code {
                200 | 204 => Ok(true),
                404 => Ok(false),
                401 | 403 => Err(WebDavError::AuthFailed),
                other => Err(WebDavError::ServerStatus(other)),
            }
        }
        other => Err(WebDavError::ServerStatus(other)),
    }
}

fn webdav_ensure_dir_and_put_with_client(
    client: &WinHttpClient,
    parsed: &ParsedWebDavUrl,
    auth: &str,
    payload_bytes: &[u8],
) -> Result<usize, WebDavError> {
    if payload_bytes.len() > MAX_WEBDAV_PAYLOAD_BYTES {
        return Err(WebDavError::PayloadTooLarge);
    }
    let (mut code, _) = client.send(
        "PUT",
        &parsed.file_path,
        auth,
        "Content-Type: application/json; charset=utf-8\r\n",
        Some(payload_bytes),
        false,
        0,
    )?;
    if matches!(code, 404 | 409) && parsed.dir_path != "/" {
        ensure_remote_dir_exists(client, auth, &parsed.dir_path)?;
        let retry = client.send(
            "PUT",
            &parsed.file_path,
            auth,
            "Content-Type: application/json; charset=utf-8\r\n",
            Some(payload_bytes),
            false,
            0,
        )?;
        code = retry.0;
    }
    match code {
        200 | 201 | 204 => Ok(payload_bytes.len()),
        401 | 403 => Err(WebDavError::AuthFailed),
        other => Err(WebDavError::ServerStatus(other)),
    }
}

pub fn webdav_ensure_dir_and_put(
    cfg: &WebDavConnectionConfig,
    payload_bytes: &[u8],
) -> Result<usize, WebDavError> {
    if payload_bytes.len() > MAX_WEBDAV_PAYLOAD_BYTES {
        return Err(WebDavError::PayloadTooLarge);
    }
    let parsed = parse_webdav_url(&cfg.url)?;
    let auth = build_basic_auth_header(&cfg.username, &cfg.password)?;
    let client = WinHttpClient::connect(&parsed)?;
    webdav_ensure_dir_and_put_with_client(&client, &parsed, &auth, payload_bytes)
}

fn webdav_get_file_with_client(
    client: &WinHttpClient,
    parsed: &ParsedWebDavUrl,
    auth: &str,
) -> Result<Option<String>, WebDavError> {
    let (code, body) = client.send(
        "GET",
        &parsed.file_path,
        auth,
        "",
        None,
        true,
        MAX_WEBDAV_PAYLOAD_BYTES,
    )?;
    match code {
        200 => {
            let txt = String::from_utf8(body).map_err(|_| WebDavError::CorruptPayload)?;
            Ok(Some(txt))
        }
        404 => Ok(None),
        401 | 403 => Err(WebDavError::AuthFailed),
        other => Err(WebDavError::ServerStatus(other)),
    }
}

pub fn webdav_get_file(cfg: &WebDavConnectionConfig) -> Result<Option<String>, WebDavError> {
    let parsed = parse_webdav_url(&cfg.url)?;
    let auth = build_basic_auth_header(&cfg.username, &cfg.password)?;
    let client = WinHttpClient::connect(&parsed)?;
    webdav_get_file_with_client(&client, &parsed, &auth)
}

fn map_decode_err(e: std::io::Error) -> WebDavError {
    if e.kind() == std::io::ErrorKind::PermissionDenied {
        WebDavError::WrongE2ePassword
    } else {
        WebDavError::CorruptPayload
    }
}

fn ensure_remote_dir_exists(
    client: &WinHttpClient,
    auth: &str,
    dir_path: &str,
) -> Result<(), WebDavError> {
    if dir_path == "/" {
        return Ok(());
    }
    let mut cur = String::new();
    for seg in dir_path.split('/').filter(|s| !s.is_empty()) {
        cur.push('/');
        cur.push_str(seg);
        cur.push('/');
        let (code, _) = client.send("MKCOL", &cur, auth, "", None, false, 0)?;
        if matches!(code, 401 | 403) {
            return Err(WebDavError::AuthFailed);
        }
    }
    Ok(())
}

fn remote_image_path(parsed: &ParsedWebDavUrl, fname: &str, encrypted: bool) -> String {
    let suffix = if encrypted { ".enc" } else { "" };
    format!("{}{WEBDAV_IMAGES_DIR_NAME}/{fname}{suffix}", parsed.dir_path)
}

const WEBDAV_MINIMAL_PROPFIND_XML: &[u8] =
    b"<?xml version=\"1.0\" encoding=\"utf-8\"?><d:propfind xmlns:d=\"DAV:\"><d:prop><d:resourcetype/></d:prop></d:propfind>";

fn fetch_remote_image_index(
    client: &WinHttpClient,
    parsed: &ParsedWebDavUrl,
    auth: &str,
) -> Result<Option<std::collections::HashSet<String>>, WebDavError> {
    let images_dir_url = format!("{}{WEBDAV_IMAGES_DIR_NAME}/", parsed.dir_path);
    match client.send(
        "PROPFIND",
        &images_dir_url,
        auth,
        "Depth: 1\r\nContent-Type: application/xml; charset=utf-8\r\n",
        Some(WEBDAV_MINIMAL_PROPFIND_XML),
        true,
        4 * 1024 * 1024,
    ) {
        Ok((200 | 207, xml)) => Ok(Some(parse_propfind_image_filenames(&xml).into_iter().collect())),
        Ok((404, _)) => Ok(Some(std::collections::HashSet::new())),
        Ok((401 | 403, _)) => Err(WebDavError::AuthFailed),
        _ => Ok(None),
    }
}

fn upload_missing_images(
    client: &WinHttpClient,
    parsed: &ParsedWebDavUrl,
    auth: &str,
    db: &DatabaseService,
    image_names: &[String],
    e2e_opt: Option<&str>,
    remote_index: &mut Option<std::collections::HashSet<String>>,
) -> Result<usize, WebDavError> {
    if image_names.is_empty() {
        return Ok(0);
    }
    let local_img_dir = db.storage_dir().join(WEBDAV_IMAGES_DIR_NAME);
    let images_dir_url = format!("{}{WEBDAV_IMAGES_DIR_NAME}/", parsed.dir_path);
    let mut dir_ensured = false;

    let mut uploaded = 0usize;
    let mut total_bytes = 0usize;
    let enc_mode = e2e_opt.is_some();

    for fname in image_names.iter().take(MAX_WEBDAV_IMAGES) {
        let local_path = local_img_dir.join(fname);
        let Ok(meta) = std::fs::metadata(&local_path) else {
            continue;
        };
        if !meta.is_file() || meta.len() == 0 || meta.len() as usize > MAX_WEBDAV_IMAGE_BYTES {
            continue;
        }
        if total_bytes.saturating_add(meta.len() as usize) > MAX_WEBDAV_TOTAL_IMAGE_BYTES {
            break;
        }
        let remote_leaf = if enc_mode {
            format!("{fname}.enc")
        } else {
            fname.clone()
        };
        let r_path = remote_image_path(parsed, fname, enc_mode);
        if let Some(ref idx) = *remote_index {
            if idx.contains(&remote_leaf) {
                continue;
            }
        } else {
            match client.send("HEAD", &r_path, auth, "", None, false, 0) {
                Ok((200 | 204 | 207, _)) => continue,
                Ok((401 | 403, _)) => return Err(WebDavError::AuthFailed),
                _ => {}
            }
        }
        let Ok(raw_bytes) = std::fs::read(&local_path) else {
            continue;
        };
        let (payload, content_type) = match e2e_opt {
            Some(pwd) => match encrypt_webdav_binary(&raw_bytes, pwd) {
                Ok(enc) => (enc, "application/octet-stream"),
                Err(_) => continue,
            },
            None => (raw_bytes, image_mime_for_filename(fname)),
        };
        if total_bytes.saturating_add(payload.len()) > MAX_WEBDAV_TOTAL_IMAGE_BYTES {
            break;
        }
        let ct_hdr = format!("Content-Type: {content_type}\r\n");
        let (mut put_code, _) =
            client.send("PUT", &r_path, auth, &ct_hdr, Some(&payload), false, 0)?;
        if matches!(put_code, 401 | 403) {
            return Err(WebDavError::AuthFailed);
        }
        if matches!(put_code, 404 | 409) && !dir_ensured {
            ensure_remote_dir_exists(client, auth, &images_dir_url)?;
            dir_ensured = true;
            put_code = client
                .send("PUT", &r_path, auth, &ct_hdr, Some(&payload), false, 0)?
                .0;
            if matches!(put_code, 401 | 403) {
                return Err(WebDavError::AuthFailed);
            }
        }
        if matches!(put_code, 200 | 201 | 204) {
            if let Some(ref mut idx) = *remote_index {
                idx.insert(remote_leaf);
            }
            uploaded += 1;
            total_bytes = total_bytes.saturating_add(payload.len());
        }
    }
    Ok(uploaded)
}

fn download_missing_images(
    client: &WinHttpClient,
    parsed: &ParsedWebDavUrl,
    auth: &str,
    db: &DatabaseService,
    image_names: &[String],
    e2e_opt: Option<&str>,
    remote_index: Option<&std::collections::HashSet<String>>,
) -> Result<usize, WebDavError> {
    if image_names.is_empty() {
        return Ok(0);
    }
    let local_img_dir = db.storage_dir().join(WEBDAV_IMAGES_DIR_NAME);
    let _ = std::fs::create_dir_all(&local_img_dir);
    let mut downloaded = 0usize;
    let mut total_bytes = 0usize;
    let enc_mode = e2e_opt.is_some();
    let pid = std::process::id();

    for fname in image_names.iter().take(MAX_WEBDAV_IMAGES) {
        if total_bytes >= MAX_WEBDAV_TOTAL_IMAGE_BYTES {
            break;
        }
        let local_path = local_img_dir.join(fname);
        if local_path.is_file() {
            continue;
        }
        if let Some(idx) = remote_index {
            let remote_leaf = if enc_mode {
                format!("{fname}.enc")
            } else {
                fname.clone()
            };
            if !idx.contains(&remote_leaf) {
                continue;
            }
        }
        let max_blob = (MAX_WEBDAV_TOTAL_IMAGE_BYTES - total_bytes)
            .saturating_add(1024)
            .min(MAX_WEBDAV_IMAGE_BYTES + 1024);
        let r_path = remote_image_path(parsed, fname, enc_mode);
        let (code, blob) = match client.send("GET", &r_path, auth, "", None, true, max_blob) {
            Ok(res) => res,
            Err(WebDavError::PayloadTooLarge) => continue,
            Err(e) => return Err(e),
        };
        if matches!(code, 401 | 403) {
            return Err(WebDavError::AuthFailed);
        }
        if code != 200 || blob.is_empty() || total_bytes.saturating_add(blob.len()) > MAX_WEBDAV_TOTAL_IMAGE_BYTES {
            continue;
        }
        let plain = match e2e_opt {
            Some(pwd) => match decrypt_webdav_binary(&blob, pwd) {
                Ok(b) => b,
                Err(_) => continue,
            },
            None => blob,
        };
        // Reject HTML error pages or corrupted payloads masquerading as HTTP 200 images.
        if !has_valid_image_magic(&plain) {
            continue;
        }
        let tmp_path = local_img_dir.join(format!("{fname}.tmp.{pid}"));
        if std::fs::write(&tmp_path, &plain).is_ok() {
            if std::fs::rename(&tmp_path, &local_path).is_ok() {
                downloaded += 1;
                total_bytes = total_bytes.saturating_add(plain.len());
            } else {
                let _ = std::fs::remove_file(&tmp_path);
            }
        }
    }
    Ok(downloaded)
}

/// High-level WebDAV sync executor safe to invoke on a background worker thread.
pub fn execute_webdav_sync(
    kind: WebDavOpKind,
    cfg: &WebDavConnectionConfig,
    scope: &WebDavSyncScope,
    settings_snapshot: &AppSettings,
    db: &Arc<DatabaseService>,
) -> Result<WebDavExecOutput, WebDavError> {
    let e2e_opt = {
        let trimmed = cfg.e2e_password.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    };
    match kind {
        WebDavOpKind::Test => {
            let dir_exists = test_webdav_connection(cfg)?;
            Ok(WebDavExecOutput::TestOk { dir_exists })
        }
        WebDavOpKind::Push => {
            let pkg = build_scoped_sync_package(settings_snapshot, db, scope)
                .map_err(|e| WebDavError::Network(e.to_string()))?;
            let img_names = if scope.sync_images {
                collect_package_image_filenames(&pkg)
            } else {
                Vec::new()
            };
            let payload = encode_backup_package_to_string(&pkg, e2e_opt)
                .map_err(|e| WebDavError::Network(e.to_string()))?;
            let parsed = parse_webdav_url(&cfg.url)?;
            let auth = build_basic_auth_header(&cfg.username, &cfg.password)?;
            let client = WinHttpClient::connect(&parsed)?;
            let bytes = webdav_ensure_dir_and_put_with_client(
                &client,
                &parsed,
                &auth,
                payload.as_bytes(),
            )?;
            let images_uploaded = if scope.sync_images && !img_names.is_empty() {
                let mut remote_index = fetch_remote_image_index(&client, &parsed, &auth)?;
                upload_missing_images(
                    &client,
                    &parsed,
                    &auth,
                    db,
                    &img_names,
                    e2e_opt,
                    &mut remote_index,
                )?
            } else {
                0
            };
            Ok(WebDavExecOutput::PushOk {
                bytes,
                images_uploaded,
            })
        }
        WebDavOpKind::Pull => {
            let parsed = parse_webdav_url(&cfg.url)?;
            let auth = build_basic_auth_header(&cfg.username, &cfg.password)?;
            let client = WinHttpClient::connect(&parsed)?;
            let Some(remote_raw) = webdav_get_file_with_client(&client, &parsed, &auth)? else {
                return Err(WebDavError::NotFound);
            };
            let pkg = decode_backup_package_from_str(&remote_raw, e2e_opt).map_err(map_decode_err)?;
            let img_names = if scope.sync_images {
                collect_package_image_filenames(&pkg)
            } else {
                Vec::new()
            };
            let mut merged_s = settings_snapshot.clone();
            let mut stats = apply_scoped_sync_package(pkg, &mut merged_s, db, scope)
                .map_err(|e| WebDavError::Network(e.to_string()))?;
            if scope.sync_images && !img_names.is_empty() {
                let remote_index = fetch_remote_image_index(&client, &parsed, &auth)?;
                stats.images_downloaded = download_missing_images(
                    &client,
                    &parsed,
                    &auth,
                    db,
                    &img_names,
                    e2e_opt,
                    remote_index.as_ref(),
                )?;
            }
            let merged_settings = if scope.sync_settings && stats.settings_applied > 0 {
                Some(Box::new(merged_s))
            } else {
                None
            };
            Ok(WebDavExecOutput::PullOk {
                stats,
                merged_settings,
            })
        }
        WebDavOpKind::SyncNow => {
            let parsed = parse_webdav_url(&cfg.url)?;
            let auth = build_basic_auth_header(&cfg.username, &cfg.password)?;
            let client = WinHttpClient::connect(&parsed)?;
            let mut working_s = settings_snapshot.clone();
            let (had_remote, mut stats, remote_imgs) =
                match webdav_get_file_with_client(&client, &parsed, &auth)? {
                    Some(remote_raw) => {
                        let remote_pkg = decode_backup_package_from_str(&remote_raw, e2e_opt)
                            .map_err(map_decode_err)?;
                        let r_imgs = if scope.sync_images {
                            collect_package_image_filenames(&remote_pkg)
                        } else {
                            Vec::new()
                        };
                        let st = apply_scoped_sync_package(remote_pkg, &mut working_s, db, scope)
                            .map_err(|e| WebDavError::Network(e.to_string()))?;
                        (true, st, r_imgs)
                    }
                    None => (false, WebDavMergeStats::default(), Vec::new()),
                };
            let mut remote_index: Option<std::collections::HashSet<String>> = None;
            let mut index_fetched = false;
            if scope.sync_images && !remote_imgs.is_empty() {
                remote_index = fetch_remote_image_index(&client, &parsed, &auth)?;
                index_fetched = true;
                stats.images_downloaded = download_missing_images(
                    &client,
                    &parsed,
                    &auth,
                    db,
                    &remote_imgs,
                    e2e_opt,
                    remote_index.as_ref(),
                )?;
            }
            let merged_pkg = build_scoped_sync_package(&working_s, db, scope)
                .map_err(|e| WebDavError::Network(e.to_string()))?;
            let local_imgs = if scope.sync_images {
                collect_package_image_filenames(&merged_pkg)
            } else {
                Vec::new()
            };
            let payload = encode_backup_package_to_string(&merged_pkg, e2e_opt)
                .map_err(|e| WebDavError::Network(e.to_string()))?;
            let uploaded_bytes = webdav_ensure_dir_and_put_with_client(
                &client,
                &parsed,
                &auth,
                payload.as_bytes(),
            )?;
            if scope.sync_images && !local_imgs.is_empty() {
                if !index_fetched {
                    remote_index = fetch_remote_image_index(&client, &parsed, &auth)?;
                }
                stats.images_uploaded = upload_missing_images(
                    &client,
                    &parsed,
                    &auth,
                    db,
                    &local_imgs,
                    e2e_opt,
                    &mut remote_index,
                )?;
            }
            let merged_settings = if had_remote && scope.sync_settings && stats.settings_applied > 0 {
                Some(Box::new(working_s))
            } else {
                None
            };
            Ok(WebDavExecOutput::SyncOk {
                had_remote,
                stats,
                uploaded_bytes,
                merged_settings,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Mutex;

    #[test]
    fn test_dpapi_roundtrip_and_corrupt_rejection() {
        assert_eq!(protect_secret("").unwrap(), "");
        let secret = "NutstoreAppPwd#2026_中文!";
        let protected = protect_secret(secret).unwrap();
        assert!(protected.starts_with(DPAPI_PREFIX));
        assert!(!protected.contains(secret));
        assert_eq!(unprotect_secret(&protected).as_deref(), Some(secret));
        assert_eq!(unprotect_secret("plaintext_rejected"), None);
        assert_eq!(unprotect_secret("dpapi:zzzz"), None);
        assert_eq!(unprotect_secret(""), None);
    }

    #[test]
    fn test_winhttp_webdav_mock_server_sync_roundtrip() {
        use copybox_core::models::SnippetItem;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let store: Arc<Mutex<HashMap<String, Vec<u8>>>> = Arc::new(Mutex::new(HashMap::new()));
        let store_srv = Arc::clone(&store);
        let head_count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let head_srv = Arc::clone(&head_count);
        let propfind_images_count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let propfind_srv = Arc::clone(&propfind_images_count);
        let get_404_count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let get_404_srv = Arc::clone(&get_404_count);
        let expected_auth = build_basic_auth_header("alice", "s3cr3t").unwrap();
        let stop_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop_srv = Arc::clone(&stop_flag);

        let srv = std::thread::spawn(move || {
            let _ = listener.set_nonblocking(true);
            while !stop_srv.load(std::sync::atomic::Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
                        let mut buf = Vec::new();
                        let mut tmp = [0u8; 4096];
                        let header_end = loop {
                            match stream.read(&mut tmp) {
                                Ok(0) => break None,
                                Ok(n) => {
                                    buf.extend_from_slice(&tmp[..n]);
                                    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                                        break Some(pos);
                                    }
                                }
                                Err(_) => break None,
                            }
                        };
                        let Some(hend) = header_end else { continue };
                        let head_str = String::from_utf8_lossy(&buf[..hend]).into_owned();
                        let mut lines = head_str.lines();
                        let req_line = lines.next().unwrap_or("");
                        let mut parts = req_line.split_whitespace();
                        let method = parts.next().unwrap_or("");
                        let path = parts.next().unwrap_or("/");
                        let mut auth_hdr = String::new();
                        let mut depth_hdr = String::new();
                        let mut content_len = 0usize;
                        for ln in lines {
                            if let Some((k, v)) = ln.split_once(':') {
                                if k.eq_ignore_ascii_case("authorization") {
                                    auth_hdr = v.trim().to_string();
                                } else if k.eq_ignore_ascii_case("depth") {
                                    depth_hdr = v.trim().to_string();
                                } else if k.eq_ignore_ascii_case("content-length") {
                                    content_len = v.trim().parse().unwrap_or(0);
                                }
                            }
                        }
                        if auth_hdr != expected_auth {
                            let _ = stream.write_all(b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\n\r\n");
                            continue;
                        }
                        let mut body = buf[hend + 4..].to_vec();
                        while body.len() < content_len {
                            match stream.read(&mut tmp) {
                                Ok(0) | Err(_) => break,
                                Ok(n) => body.extend_from_slice(&tmp[..n]),
                            }
                        }
                        body.truncate(content_len);

                        match method {
                            "PROPFIND" => {
                                if path.contains("/images/") {
                                    propfind_srv.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                                }
                                let xml = if depth_hdr == "1" {
                                    let keys: Vec<String> = store_srv
                                        .lock()
                                        .unwrap()
                                        .keys()
                                        .filter(|k| k.starts_with(path))
                                        .cloned()
                                        .collect();
                                    let mut body_xml = String::from("<?xml version=\"1.0\"?><D:multistatus xmlns:D=\"DAV:\">");
                                    for k in keys {
                                        body_xml.push_str(&format!("<D:response><D:href>{k}</D:href></D:response>"));
                                    }
                                    body_xml.push_str("</D:multistatus>");
                                    body_xml.into_bytes()
                                } else {
                                    b"<?xml version=\"1.0\"?><D:multistatus xmlns:D=\"DAV:\"><D:response/></D:multistatus>".to_vec()
                                };
                                let hdr = format!("HTTP/1.1 207 Multi-Status\r\nContent-Type: application/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", xml.len());
                                let _ = stream.write_all(hdr.as_bytes());
                                let _ = stream.write_all(&xml);
                            }
                            "MKCOL" => {
                                let _ = stream.write_all(b"HTTP/1.1 201 Created\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                            }
                            "PUT" => {
                                store_srv.lock().unwrap().insert(path.to_string(), body);
                                let _ = stream.write_all(b"HTTP/1.1 201 Created\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                            }
                            "HEAD" => {
                                head_srv.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                                if let Some(data) = store_srv.lock().unwrap().get(path) {
                                    let resp_hdr = format!(
                                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                        data.len()
                                    );
                                    let _ = stream.write_all(resp_hdr.as_bytes());
                                } else {
                                    let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                                }
                            }
                            "GET" => {
                                if let Some(data) = store_srv.lock().unwrap().get(path).cloned() {
                                    let resp_hdr = format!(
                                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                        data.len()
                                    );
                                    let _ = stream.write_all(resp_hdr.as_bytes());
                                    let _ = stream.write_all(&data);
                                } else {
                                    get_404_srv.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                                    let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                                }
                            }
                            _ => {
                                let _ = stream.write_all(b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\n\r\n");
                            }
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(std::time::Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });

        let tag = format!("{}_{}", std::process::id(), port);
        let dir_a = std::env::temp_dir().join(format!("cb_win_wd_a_{tag}"));
        let dir_b = std::env::temp_dir().join(format!("cb_win_wd_b_{tag}"));
        let _ = std::fs::remove_dir_all(&dir_a);
        let _ = std::fs::remove_dir_all(&dir_b);
        std::fs::create_dir_all(&dir_a).unwrap();
        std::fs::create_dir_all(&dir_b).unwrap();
        let db_a = Arc::new(DatabaseService::open(&dir_a).unwrap());
        let db_b = Arc::new(DatabaseService::open(&dir_b).unwrap());

        let mut snip = SnippetItem {
            snippet_type: "Text".to_string(),
            title: "WebDAV 跨机短语".to_string(),
            content: "ssh dev@my-server".to_string(),
            shortcut_alias: "sshdev".to_string(),
            ..Default::default()
        };
        db_a.insert_snippet(&mut snip).unwrap();

        // Issue #46: add an unpinned history item AND an image item with real local file bytes
        let img_dir_a = dir_a.join("images");
        std::fs::create_dir_all(&img_dir_a).unwrap();
        let img_fname = "deadbeef01234567.png";
        let sample_png = b"\x89PNG\r\n\x1a\nWEBDAV-TEST-IMG".to_vec();
        std::fs::write(img_dir_a.join(img_fname), &sample_png).unwrap();
        let sample_html = b"Version:0.9\r\n<html><body><b>WebDAV Rich Sync</b></body></html>".to_vec();
        let mut hist_txt = copybox_core::models::ClipboardItem {
            item_type: "Text".to_string(),
            content: "普通未置顶剪贴板历史记录".to_string(),
            is_pinned: false,
            sha256: "sha_win_hist_txt".to_string(),
            pending_rich_formats: vec![copybox_core::models::RichFormatPayload {
                format_name: copybox_core::models::RICH_FORMAT_NAME_HTML.to_string(),
                raw_bytes: sample_html.clone(),
            }],
            ..Default::default()
        };
        let mut hist_img = copybox_core::models::ClipboardItem {
            item_type: "Image".to_string(),
            content: format!("images/{img_fname}"),
            full_image_path: img_dir_a.join(img_fname).to_string_lossy().into_owned(),
            sha256: "sha_win_hist_img".to_string(),
            ..Default::default()
        };
        let mut hist_missing_img = copybox_core::models::ClipboardItem {
            item_type: "Image".to_string(),
            content: "images/missing000011112222.png".to_string(),
            full_image_path: img_dir_a
                .join("missing000011112222.png")
                .to_string_lossy()
                .into_owned(),
            sha256: "sha_win_hist_missing_img".to_string(),
            ..Default::default()
        };
        db_a.insert_item(&mut hist_txt).unwrap();
        db_a.insert_item(&mut hist_img).unwrap();
        db_a.insert_item(&mut hist_missing_img).unwrap();

        let cfg = WebDavConnectionConfig {
            url: format!("http://127.0.0.1:{port}/dav/CopyBox"),
            username: "alice".to_string(),
            password: "s3cr3t".to_string(),
            e2e_password: "e2e-password-123".to_string(),
        };
        let bad_cfg = WebDavConnectionConfig {
            password: "wrong".to_string(),
            ..cfg.clone()
        };
        let scope = WebDavSyncScope {
            sync_snippets: true,
            sync_tags: true,
            sync_settings: true,
            sync_pinned_items: true,
            sync_all_history: true,
            sync_images: true,
            tag_filter: String::new(),
        };
        let mut settings_a = AppSettings::default();
        settings_a.theme_mode = "Ocean".to_string();

        assert_eq!(test_webdav_connection(&cfg), Ok(true));
        assert_eq!(test_webdav_connection(&bad_cfg), Err(WebDavError::AuthFailed));

        match execute_webdav_sync(WebDavOpKind::SyncNow, &cfg, &scope, &settings_a, &db_a).unwrap() {
            WebDavExecOutput::SyncOk { had_remote, uploaded_bytes, stats, .. } => {
                assert!(!had_remote);
                assert!(uploaded_bytes > 50);
                assert_eq!(stats.images_uploaded, 1);
            }
            other => panic!("unexpected result: {other:?}"),
        }

        // Wrong E2E password must be rejected cleanly
        let wrong_e2e_cfg = WebDavConnectionConfig {
            e2e_password: "bad".to_string(),
            ..cfg.clone()
        };
        assert_eq!(
            execute_webdav_sync(WebDavOpKind::Pull, &wrong_e2e_cfg, &scope, &AppSettings::default(), &db_b).unwrap_err(),
            WebDavError::WrongE2ePassword
        );

        // Machine B pulls and receives snippet + theme setting + regular history + rich format + decrypted image bytes
        propfind_images_count.store(0, std::sync::atomic::Ordering::Relaxed);
        get_404_count.store(0, std::sync::atomic::Ordering::Relaxed);
        let out_b = execute_webdav_sync(WebDavOpKind::SyncNow, &cfg, &scope, &AppSettings::default(), &db_b).unwrap();
        match out_b {
            WebDavExecOutput::SyncOk { had_remote, merged_settings, stats, .. } => {
                assert!(had_remote);
                assert_eq!(stats.images_downloaded, 1);
                assert_eq!(stats.images_uploaded, 0); // already present on remote!
                let ms = merged_settings.expect("merged settings");
                assert_eq!(ms.theme_mode, "Ocean");
            }
            other => panic!("unexpected result: {other:?}"),
        }
        assert!(db_b.get_all_snippets().unwrap().iter().any(|s| s.shortcut_alias == "sshdev"));
        let b_hist = db_b.get_recent_items("", "all", 50).unwrap();
        let b_rich_row = b_hist.iter().find(|i| i.sha256 == "sha_win_hist_txt").expect("synced rich item");
        let b_fmts = db_b.get_item_rich_formats(b_rich_row.id).unwrap();
        assert_eq!(b_fmts.len(), 1);
        assert_eq!(b_fmts[0].raw_bytes, sample_html);
        assert_eq!(std::fs::read(dir_b.join("images").join(img_fname)).unwrap(), sample_png);
        assert_eq!(
            head_count.load(std::sync::atomic::Ordering::Relaxed),
            0,
            "PROPFIND Depth: 1 must eliminate all per-image HEAD requests"
        );
        assert_eq!(
            propfind_images_count.load(std::sync::atomic::Ordering::Relaxed),
            1,
            "SyncNow must issue at most 1 PROPFIND Depth: 1 shared between download and upload"
        );
        assert_eq!(
            get_404_count.load(std::sync::atomic::Ordering::Relaxed),
            0,
            "Remote image index must skip missing remote images with zero GET 404 requests"
        );

        // Bogus HTML masquerading as HTTP 200 image must be rejected cleanly with zero local leftover
        let fake_img = "deadhtml01234567.png";
        store.lock().unwrap().insert(
            format!("/dav/CopyBox/images/{fake_img}"),
            b"<html>404 not an image</html>".to_vec(),
        );
        let parsed_local = parse_webdav_url(&cfg.url).unwrap();
        let auth_local = build_basic_auth_header(&cfg.username, &cfg.password).unwrap();
        let client_local = WinHttpClient::connect(&parsed_local).unwrap();
        let dl_fake = download_missing_images(
            &client_local,
            &parsed_local,
            &auth_local,
            &db_b,
            &[fake_img.to_string()],
            None,
            None,
        )
        .unwrap();
        assert_eq!(dl_fake, 0);
        assert!(!dir_b.join("images").join(fake_img).exists());

        stop_flag.store(true, std::sync::atomic::Ordering::Relaxed);
        let _ = srv.join();
        let _ = std::fs::remove_dir_all(&dir_a);
        let _ = std::fs::remove_dir_all(&dir_b);
    }
}
