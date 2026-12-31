use std::collections::HashSet;
use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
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
use rand::RngCore;
use sha2::{Digest, Sha256};

const LXENC_PREFIX: &str = "lxenc:";
const NONCE_LEN: usize = 12;

static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

fn derive_machine_user_key() -> [u8; 32] {
    let machine_id = std::fs::read_to_string("/etc/machine-id")
        .or_else(|_| std::fs::read_to_string("/var/lib/dbus/machine-id"))
        .unwrap_or_default();
    let uid = unsafe { libc::geteuid() };
    let home = std::env::var("HOME").unwrap_or_default();

    let mut hasher = Sha256::new();
    hasher.update(b"CopyBoxLinuxWebDavV1|");
    hasher.update(machine_id.trim().as_bytes());
    hasher.update(b"|");
    hasher.update(uid.to_string().as_bytes());
    hasher.update(b"|");
    hasher.update(home.as_bytes());
    let digest = hasher.finalize();
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    out
}

/// Protects a WebDAV secret on Linux using AES-256-GCM keyed from machine-id + uid + HOME.
/// Returns empty string for empty input; otherwise `"lxenc:<hex(12B nonce || ciphertext+tag)>"`.
pub fn protect_secret(plain: &str) -> Result<String, String> {
    if plain.is_empty() {
        return Ok(String::new());
    }
    let key = derive_machine_user_key();
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| "AES key init failed".to_string())?;
    let mut nonce_bytes = [0u8; NONCE_LEN];
    rand::thread_rng().fill_bytes(&mut nonce_bytes);
    let ct = cipher
        .encrypt(Nonce::from_slice(&nonce_bytes), plain.as_bytes())
        .map_err(|_| "AES-GCM encrypt failed".to_string())?;
    let mut blob = Vec::with_capacity(NONCE_LEN + ct.len());
    blob.extend_from_slice(&nonce_bytes);
    blob.extend_from_slice(&ct);
    Ok(format!("{LXENC_PREFIX}{}", hex::encode(blob)))
}

/// Decrypts an `"lxenc:<hex>"` secret stored by `protect_secret`.
/// Gracefully returns `None` for empty strings, Windows `"dpapi:"` blobs, or tampered data.
pub fn unprotect_secret(stored: &str) -> Option<String> {
    let trimmed = stored.trim();
    if trimmed.is_empty() {
        return None;
    }
    let hex_part = trimmed.strip_prefix(LXENC_PREFIX)?;
    let raw = hex::decode(hex_part).ok()?;
    if raw.len() <= NONCE_LEN {
        return None;
    }
    let (nonce_bytes, ct) = raw.split_at(NONCE_LEN);
    let key = derive_machine_user_key();
    let cipher = Aes256Gcm::new_from_slice(&key).ok()?;
    let pt = cipher.decrypt(Nonce::from_slice(nonce_bytes), ct).ok()?;
    String::from_utf8(pt).ok()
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
    TestOk {
        dir_exists: bool,
    },
    PushOk {
        bytes: usize,
        images_uploaded: usize,
    },
    PullOk {
        stats: WebDavMergeStats,
        merged_settings: Option<Box<AppSettings>>,
    },
    SyncOk {
        had_remote: bool,
        stats: WebDavMergeStats,
        uploaded_bytes: usize,
        merged_settings: Option<Box<AppSettings>>,
    },
}

struct PrivateTempFile {
    path: PathBuf,
}

impl PrivateTempFile {
    fn create(prefix: &str, bytes: Option<&[u8]>) -> Result<Self, WebDavError> {
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let nonce = rand::thread_rng().next_u64();
        let path = std::env::temp_dir().join(format!(
            "copybox_dav_{prefix}_{}_{}_{nonce:016x}.tmp",
            std::process::id(),
            seq
        ));
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&path)
            .map_err(|e| WebDavError::Network(format!("temp file error: {e}")))?;
        if let Some(data) = bytes {
            f.write_all(data)
                .map_err(|e| WebDavError::Network(format!("temp write error: {e}")))?;
        }
        Ok(Self { path })
    }

    fn read_capped(&self, max_bytes: usize) -> Result<Vec<u8>, WebDavError> {
        let f = std::fs::File::open(&self.path)
            .map_err(|e| WebDavError::Network(format!("temp read error: {e}")))?;
        let mut out = Vec::new();
        f.take((max_bytes as u64).saturating_add(1))
            .read_to_end(&mut out)
            .map_err(|e| WebDavError::Network(format!("temp read error: {e}")))?;
        if out.len() > max_bytes {
            return Err(WebDavError::PayloadTooLarge);
        }
        Ok(out)
    }
}

impl Drop for PrivateTempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

fn escape_curl_config_value(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    for ch in v.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\r' | '\n' | '\0' => {}
            _ => out.push(ch),
        }
    }
    out
}

fn build_curl_stdin_config(
    method: &str,
    full_url: &str,
    auth: &str,
    extra_headers: &[String],
    out_file: &Path,
    upload_file: Option<&Path>,
    max_response_bytes: Option<usize>,
) -> String {
    let mut cfg = String::with_capacity(288);
    cfg.push_str(&format!("url = \"{}\"\n", escape_curl_config_value(full_url)));
    cfg.push_str(&format!(
        "request = \"{}\"\n",
        escape_curl_config_value(method)
    ));
    cfg.push_str(&format!(
        "user-agent = \"CopyBox/{}\"\n",
        escape_curl_config_value(APP_VERSION)
    ));
    cfg.push_str(&format!(
        "header = \"{}\"\n",
        escape_curl_config_value(&format!("Authorization: {auth}"))
    ));
    cfg.push_str("header = \"Expect:\"\n");
    for hdr in extra_headers {
        let clean = hdr.trim();
        if !clean.is_empty() {
            cfg.push_str(&format!("header = \"{}\"\n", escape_curl_config_value(clean)));
        }
    }
    if let Some(limit) = max_response_bytes.filter(|&n| n > 0) {
        cfg.push_str(&format!("max-filesize = {limit}\n"));
    }
    cfg.push_str(&format!(
        "output = \"{}\"\n",
        escape_curl_config_value(&out_file.to_string_lossy())
    ));
    if let Some(up) = upload_file {
        cfg.push_str(&format!(
            "upload-file = \"{}\"\n",
            escape_curl_config_value(&up.to_string_lossy())
        ));
    }
    cfg.push_str("write-out = \"%{http_code}\"\n");
    cfg
}

fn build_full_url(parsed: &ParsedWebDavUrl, path: &str) -> String {
    let scheme = if parsed.https { "https" } else { "http" };
    let default_port = if parsed.https { 443 } else { 80 };
    if parsed.port == default_port {
        format!("{scheme}://{}{path}", parsed.host)
    } else {
        format!("{scheme}://{}:{}{path}", parsed.host, parsed.port)
    }
}

fn curl_send(
    parsed: &ParsedWebDavUrl,
    method: &str,
    path: &str,
    auth: &str,
    extra_headers: &[String],
    body: Option<&[u8]>,
    want_body: bool,
    max_response_bytes: usize,
) -> Result<(u32, Vec<u8>), WebDavError> {
    let out_tmp = PrivateTempFile::create("res", None)?;
    let req_tmp = match body {
        Some(data) => Some(PrivateTempFile::create("req", Some(data))?),
        None => None,
    };
    let full_url = build_full_url(parsed, path);
    let stdin_cfg = build_curl_stdin_config(
        method,
        &full_url,
        auth,
        extra_headers,
        &out_tmp.path,
        req_tmp.as_ref().map(|t| t.path.as_path()),
        want_body.then_some(max_response_bytes).filter(|&n| n > 0),
    );

    let mut child = Command::new("curl")
        .args([
            "--silent",
            "--show-error",
            "--max-redirs",
            "0",
            "--connect-timeout",
            "10",
            "--max-time",
            "60",
            "--config",
            "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                WebDavError::Network("curl not found (install curl to enable WebDAV)".to_string())
            } else {
                WebDavError::Network(format!("failed to spawn curl: {e}"))
            }
        })?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(stdin_cfg.as_bytes());
    }
    let output = child
        .wait_with_output()
        .map_err(|e| WebDavError::Network(format!("curl wait error: {e}")))?;

    let code_str = String::from_utf8_lossy(&output.stdout);
    let status_code = code_str.trim().parse::<u32>().unwrap_or(0);
    if !output.status.success() {
        if output.status.code() == Some(63) {
            return Err(WebDavError::PayloadTooLarge);
        }
        let stderr = String::from_utf8_lossy(&output.stderr);
        let msg = stderr.trim();
        return Err(WebDavError::Network(if msg.is_empty() {
            format!("curl exited with status {}", output.status)
        } else {
            msg.to_string()
        }));
    }

    let bytes = if want_body {
        out_tmp.read_capped(max_response_bytes)?
    } else {
        Vec::new()
    };
    Ok((status_code, bytes))
}

fn dir_ancestors(dir_path: &str) -> Vec<String> {
    let trimmed = dir_path.trim_matches('/');
    if trimmed.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut cur = String::new();
    for seg in trimmed.split('/') {
        if seg.is_empty() {
            continue;
        }
        cur.push('/');
        cur.push_str(seg);
        out.push(format!("{cur}/"));
    }
    out
}

fn ensure_remote_dir_exists(
    parsed: &ParsedWebDavUrl,
    auth: &str,
    dir_path: &str,
) -> Result<(), WebDavError> {
    for anc in dir_ancestors(dir_path) {
        let (code, _) = curl_send(parsed, "MKCOL", &anc, auth, &[], None, false, 0)?;
        if matches!(code, 401 | 403) {
            return Err(WebDavError::AuthFailed);
        }
        if !matches!(code, 200 | 201 | 204 | 301 | 405 | 409) {
            // 405 = already exists on most WebDAV servers
            return Err(WebDavError::ServerStatus(code));
        }
    }
    Ok(())
}

fn remote_images_dir_path(parsed: &ParsedWebDavUrl) -> String {
    format!("{}{WEBDAV_IMAGES_DIR_NAME}/", parsed.dir_path)
}

fn remote_image_path(parsed: &ParsedWebDavUrl, fname: &str, enc_mode: bool) -> String {
    if enc_mode {
        format!("{}{WEBDAV_IMAGES_DIR_NAME}/{fname}.enc", parsed.dir_path)
    } else {
        format!("{}{WEBDAV_IMAGES_DIR_NAME}/{fname}", parsed.dir_path)
    }
}

fn map_decode_err(err: std::io::Error) -> WebDavError {
    let msg = err.to_string().to_ascii_lowercase();
    if err.kind() == std::io::ErrorKind::PermissionDenied
        || msg.contains("password")
        || msg.contains("decrypt")
        || msg.contains("authentication")
        || msg.contains("wrong")
    {
        WebDavError::WrongE2ePassword
    } else {
        WebDavError::CorruptPayload
    }
}

/// Tests reachability & authentication of a WebDAV directory via `PROPFIND Depth: 0`.
pub fn test_webdav_connection(cfg: &WebDavConnectionConfig) -> Result<bool, WebDavError> {
    let parsed = parse_webdav_url(&cfg.url)?;
    let auth = build_basic_auth_header(&cfg.username, &cfg.password)?;
    let headers = vec!["Depth: 0".to_string()];
    let (code, _) = curl_send(
        &parsed,
        "PROPFIND",
        &parsed.dir_path,
        &auth,
        &headers,
        None,
        false,
        0,
    )?;
    match code {
        200 | 207 | 204 => Ok(true),
        404 => Ok(false),
        401 | 403 => Err(WebDavError::AuthFailed),
        405 => {
            // Fallback for servers that reject PROPFIND on root
            let (opt_code, _) =
                curl_send(&parsed, "OPTIONS", &parsed.dir_path, &auth, &[], None, false, 0)?;
            match opt_code {
                200 | 204 => Ok(true),
                401 | 403 => Err(WebDavError::AuthFailed),
                c => Err(WebDavError::ServerStatus(c)),
            }
        }
        c => Err(WebDavError::ServerStatus(c)),
    }
}

/// Uploads the serialized sync JSON payload, creating parent directories if missing.
pub fn webdav_ensure_dir_and_put(
    cfg: &WebDavConnectionConfig,
    payload: &[u8],
) -> Result<usize, WebDavError> {
    let parsed = parse_webdav_url(&cfg.url)?;
    let auth = build_basic_auth_header(&cfg.username, &cfg.password)?;
    ensure_dir_and_put_inner(&parsed, &auth, payload)
}

fn ensure_dir_and_put_inner(
    parsed: &ParsedWebDavUrl,
    auth: &str,
    payload: &[u8],
) -> Result<usize, WebDavError> {
    if payload.len() > MAX_WEBDAV_PAYLOAD_BYTES {
        return Err(WebDavError::PayloadTooLarge);
    }
    let headers = vec!["Content-Type: application/json; charset=utf-8".to_string()];
    let (mut code, _) = curl_send(
        parsed,
        "PUT",
        &parsed.file_path,
        auth,
        &headers,
        Some(payload),
        false,
        0,
    )?;
    if matches!(code, 404 | 409) {
        ensure_remote_dir_exists(parsed, auth, &parsed.dir_path)?;
        code = curl_send(
            parsed,
            "PUT",
            &parsed.file_path,
            auth,
            &headers,
            Some(payload),
            false,
            0,
        )?
        .0;
    }
    match code {
        200 | 201 | 204 => Ok(payload.len()),
        401 | 403 => Err(WebDavError::AuthFailed),
        c => Err(WebDavError::ServerStatus(c)),
    }
}

/// Fetches the remote sync JSON payload, returning `Ok(None)` on HTTP 404.
pub fn webdav_get_file(cfg: &WebDavConnectionConfig) -> Result<Option<String>, WebDavError> {
    let parsed = parse_webdav_url(&cfg.url)?;
    let auth = build_basic_auth_header(&cfg.username, &cfg.password)?;
    get_file_inner(&parsed, &auth)
}

fn get_file_inner(parsed: &ParsedWebDavUrl, auth: &str) -> Result<Option<String>, WebDavError> {
    let (code, body) = curl_send(
        parsed,
        "GET",
        &parsed.file_path,
        auth,
        &[],
        None,
        true,
        MAX_WEBDAV_PAYLOAD_BYTES,
    )?;
    match code {
        200 => {
            let text = String::from_utf8(body).map_err(|_| WebDavError::CorruptPayload)?;
            Ok(Some(text))
        }
        404 => Ok(None),
        401 | 403 => Err(WebDavError::AuthFailed),
        c => Err(WebDavError::ServerStatus(c)),
    }
}

const WEBDAV_MINIMAL_PROPFIND_XML: &[u8] =
    b"<?xml version=\"1.0\" encoding=\"utf-8\"?><d:propfind xmlns:d=\"DAV:\"><d:prop><d:resourcetype/></d:prop></d:propfind>";

fn fetch_remote_image_index(
    parsed: &ParsedWebDavUrl,
    auth: &str,
) -> Result<Option<HashSet<String>>, WebDavError> {
    let img_dir = remote_images_dir_path(parsed);
    let headers = vec![
        "Depth: 1".to_string(),
        "Content-Type: application/xml; charset=utf-8".to_string(),
    ];
    let (code, xml_bytes) = curl_send(
        parsed,
        "PROPFIND",
        &img_dir,
        auth,
        &headers,
        Some(WEBDAV_MINIMAL_PROPFIND_XML),
        true,
        4 * 1024 * 1024,
    )?;
    match code {
        200 | 207 => {
            let names = parse_propfind_image_filenames(&xml_bytes);
            Ok(Some(names.into_iter().collect()))
        }
        404 => Ok(Some(HashSet::new())),
        401 | 403 => Err(WebDavError::AuthFailed),
        _ => Ok(None),
    }
}

fn upload_missing_images(
    parsed: &ParsedWebDavUrl,
    auth: &str,
    db: &DatabaseService,
    image_names: &[String],
    e2e_opt: Option<&str>,
    remote_index: &mut Option<HashSet<String>>,
) -> Result<usize, WebDavError> {
    if image_names.is_empty() {
        return Ok(0);
    }
    let local_img_dir = db.storage_dir().join(WEBDAV_IMAGES_DIR_NAME);
    let images_dir_url = remote_images_dir_path(parsed);
    let enc_mode = e2e_opt.is_some();
    let mut uploaded = 0usize;
    let mut total_bytes = 0usize;
    let mut dir_ensured = false;

    for fname in image_names.iter().take(MAX_WEBDAV_IMAGES) {
        if total_bytes >= MAX_WEBDAV_TOTAL_IMAGE_BYTES {
            break;
        }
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
            match curl_send(parsed, "HEAD", &r_path, auth, &[], None, false, 0) {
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
        let headers = vec![format!("Content-Type: {content_type}")];
        let (mut put_code, _) =
            curl_send(parsed, "PUT", &r_path, auth, &headers, Some(&payload), false, 0)?;
        if matches!(put_code, 401 | 403) {
            return Err(WebDavError::AuthFailed);
        }
        if matches!(put_code, 404 | 409) && !dir_ensured {
            ensure_remote_dir_exists(parsed, auth, &images_dir_url)?;
            dir_ensured = true;
            put_code = curl_send(parsed, "PUT", &r_path, auth, &headers, Some(&payload), false, 0)?.0;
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
    parsed: &ParsedWebDavUrl,
    auth: &str,
    db: &DatabaseService,
    image_names: &[String],
    e2e_opt: Option<&str>,
    remote_index: Option<&HashSet<String>>,
) -> Result<usize, WebDavError> {
    if image_names.is_empty() {
        return Ok(0);
    }
    let local_img_dir = db.storage_dir().join(WEBDAV_IMAGES_DIR_NAME);
    let _ = std::fs::create_dir_all(&local_img_dir);
    let enc_mode = e2e_opt.is_some();
    let mut downloaded = 0usize;
    let mut total_bytes = 0usize;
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
        let (code, blob) = match curl_send(parsed, "GET", &r_path, auth, &[], None, true, max_blob) {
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
        let t = cfg.e2e_password.trim();
        if t.is_empty() {
            None
        } else {
            Some(t)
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
            let bytes = ensure_dir_and_put_inner(&parsed, &auth, payload.as_bytes())?;
            let images_uploaded = if scope.sync_images && !img_names.is_empty() {
                let mut remote_index = fetch_remote_image_index(&parsed, &auth)?;
                upload_missing_images(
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
            let Some(remote_raw) = get_file_inner(&parsed, &auth)? else {
                return Err(WebDavError::NotFound);
            };
            let pkg =
                decode_backup_package_from_str(&remote_raw, e2e_opt).map_err(map_decode_err)?;
            let img_names = if scope.sync_images {
                collect_package_image_filenames(&pkg)
            } else {
                Vec::new()
            };
            let mut merged_s = settings_snapshot.clone();
            let mut stats = apply_scoped_sync_package(pkg, &mut merged_s, db, scope)
                .map_err(|e| WebDavError::Network(e.to_string()))?;
            if scope.sync_images && !img_names.is_empty() {
                let remote_index = fetch_remote_image_index(&parsed, &auth)?;
                stats.images_downloaded = download_missing_images(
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
            let mut working_s = settings_snapshot.clone();
            let (had_remote, mut stats, remote_imgs) = match get_file_inner(&parsed, &auth)? {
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
            let mut remote_index: Option<HashSet<String>> = None;
            let mut index_fetched = false;
            if scope.sync_images && !remote_imgs.is_empty() {
                remote_index = fetch_remote_image_index(&parsed, &auth)?;
                index_fetched = true;
                stats.images_downloaded = download_missing_images(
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
            let uploaded_bytes = ensure_dir_and_put_inner(&parsed, &auth, payload.as_bytes())?;
            if scope.sync_images && !local_imgs.is_empty() {
                if !index_fetched {
                    remote_index = fetch_remote_image_index(&parsed, &auth)?;
                }
                stats.images_uploaded = upload_missing_images(
                    &parsed,
                    &auth,
                    db,
                    &local_imgs,
                    e2e_opt,
                    &mut remote_index,
                )?;
            }
            let merged_settings =
                if had_remote && scope.sync_settings && stats.settings_applied > 0 {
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

    #[test]
    fn secret_roundtrip_tamper_and_dpapi_ignore() {
        assert_eq!(protect_secret("").unwrap(), "");
        assert_eq!(unprotect_secret(""), None);
        assert_eq!(unprotect_secret("dpapi:01020304"), None);

        let secret = "p@ssw0rd!中文\"\\";
        let enc = protect_secret(secret).unwrap();
        assert!(enc.starts_with(LXENC_PREFIX));
        assert_eq!(unprotect_secret(&enc).as_deref(), Some(secret));

        // Flip last hex char -> authentication tag must reject
        let mut tampered = enc.clone();
        let last = tampered.pop().unwrap();
        tampered.push(if last == '0' { '1' } else { '0' });
        assert_eq!(unprotect_secret(&tampered), None);
    }

    #[test]
    fn curl_config_escapes_special_chars_and_keeps_creds_in_stdin() {
        let cfg = build_curl_stdin_config(
            "PUT",
            "https://dav.example.com/copybox/",
            "Basic abc\"def\\ghi\r\nEvil: 1",
            &["Content-Type: application/json".to_string()],
            Path::new("/tmp/out.bin"),
            Some(Path::new("/tmp/in.bin")),
            Some(1_048_576),
        );
        assert!(cfg.contains("Authorization: Basic abc\\\"def\\\\ghiEvil: 1"));
        assert!(!cfg.contains("\r\nEvil"));
        assert!(cfg.contains("header = \"Expect:\"\n"));
        assert!(cfg.contains("max-filesize = 1048576\n"));
        assert!(cfg.contains("upload-file = \"/tmp/in.bin\""));
        assert!(cfg.contains("output = \"/tmp/out.bin\""));
    }

    #[test]
    fn private_temp_file_has_0600_mode_and_unpredictable_name() {
        use std::os::unix::fs::PermissionsExt;
        let a = PrivateTempFile::create("unit", Some(b"secret")).unwrap();
        let b = PrivateTempFile::create("unit", Some(b"other")).unwrap();
        let path_a = a.path.clone();
        let path_b = b.path.clone();
        assert_ne!(path_a, path_b);
        let mode_a = std::fs::metadata(&path_a).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode_a, 0o600);
        drop(a);
        drop(b);
        assert!(!path_a.exists());
        assert!(!path_b.exists());
    }

    #[test]
    fn curl_webdav_mock_loopback_when_curl_installed() {
        if crate::optional_tools::find_executable_in_path("curl").is_none() {
            return;
        }
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut buf = [0u8; 4096];
                let _ = stream.read(&mut buf);
                let req = String::from_utf8_lossy(&buf);
                let resp = if req.starts_with("PROPFIND ") {
                    "HTTP/1.1 207 Multi-Status\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                } else {
                    "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                };
                let _ = stream.write_all(resp.as_bytes());
            }
        });
        let cfg = WebDavConnectionConfig {
            url: format!("http://127.0.0.1:{port}/dav/"),
            username: "u".to_string(),
            password: "p".to_string(),
            e2e_password: String::new(),
        };
        assert_eq!(test_webdav_connection(&cfg).unwrap(), true);
        assert_eq!(webdav_get_file(&cfg).unwrap(), None);
        let _ = server.join();
    }
}
