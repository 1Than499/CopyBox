use std::fmt;

use crate::models::AppSettings;

pub const WEBDAV_REMOTE_FILENAME: &str = "copybox_sync_v1.json";
pub const WEBDAV_IMAGES_DIR_NAME: &str = "images";
pub const MAX_WEBDAV_PAYLOAD_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_WEBDAV_ITEM_BYTES: usize = 512 * 1024;
pub const MAX_WEBDAV_PINNED_ITEMS: usize = 500;
pub const MAX_WEBDAV_HISTORY_ITEMS: usize = 2000;
pub const MAX_WEBDAV_IMAGE_BYTES: usize = 12 * 1024 * 1024;
pub const MAX_WEBDAV_IMAGES: usize = 200;
pub const MAX_WEBDAV_TOTAL_IMAGE_BYTES: usize = 128 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebDavSyncScope {
    pub sync_snippets: bool,
    pub sync_tags: bool,
    pub sync_settings: bool,
    pub sync_pinned_items: bool,
    pub sync_all_history: bool,
    pub sync_images: bool,
    pub tag_filter: String,
}

impl WebDavSyncScope {
    pub fn from_settings(s: &AppSettings) -> Self {
        Self {
            sync_snippets: s.webdav_sync_snippets,
            sync_tags: s.webdav_sync_tags,
            sync_settings: s.webdav_sync_settings,
            sync_pinned_items: s.webdav_sync_pinned_items,
            sync_all_history: s.webdav_sync_all_history,
            sync_images: s.webdav_sync_images,
            tag_filter: s.webdav_sync_tag_filter.trim().to_string(),
        }
    }

    pub fn has_any_enabled(&self) -> bool {
        self.sync_snippets
            || self.sync_tags
            || self.sync_settings
            || self.sync_pinned_items
            || self.sync_all_history
            || self.sync_images
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WebDavOpKind {
    Test,
    Push,
    Pull,
    SyncNow,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedWebDavUrl {
    pub https: bool,
    pub host: String,
    pub port: u16,
    /// Normalized directory path starting AND ending with `/` (e.g. `/` or `/dav/copybox/`).
    pub dir_path: String,
    /// Full remote JSON object path (e.g. `/dav/copybox/copybox_sync_v1.json`).
    pub file_path: String,
}

impl ParsedWebDavUrl {
    pub fn is_loopback(&self) -> bool {
        let h = self.host.trim().trim_matches(['[', ']']);
        h.eq_ignore_ascii_case("localhost") || h == "127.0.0.1" || h == "::1"
    }

    pub fn is_insecure_remote_http(&self) -> bool {
        !self.https && !self.is_loopback()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WebDavMergeStats {
    pub tags_synced: usize,
    pub items_added: usize,
    pub settings_applied: usize,
    pub images_uploaded: usize,
    pub images_downloaded: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WebDavError {
    InvalidUrl,
    MissingCredentials,
    AuthFailed,
    NotFound,
    PayloadTooLarge,
    WrongE2ePassword,
    CorruptPayload,
    ServerStatus(u32),
    Network(String),
}

impl fmt::Display for WebDavError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WebDavError::InvalidUrl => write!(f, "invalid WebDAV URL"),
            WebDavError::MissingCredentials => write!(f, "missing WebDAV credentials"),
            WebDavError::AuthFailed => write!(f, "authentication failed (401/403)"),
            WebDavError::NotFound => write!(f, "remote sync file not found (404)"),
            WebDavError::PayloadTooLarge => write!(f, "payload exceeds 32 MiB safety cap"),
            WebDavError::WrongE2ePassword => write!(f, "wrong E2E encryption password"),
            WebDavError::CorruptPayload => write!(f, "corrupted sync payload"),
            WebDavError::ServerStatus(code) => write!(f, "HTTP {code}"),
            WebDavError::Network(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for WebDavError {}

/// Strictly parses a WebDAV directory URL (`http://` or `https://`), supporting IPv4,
/// bracketed IPv6 (`[::1]`), custom ports, and nested directory paths. Rejects whitespace,
/// control characters, query strings, fragments, and non-HTTP(S) schemes.
pub fn parse_webdav_url(raw: &str) -> Result<ParsedWebDavUrl, WebDavError> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 512
        || trimmed
            .chars()
            .any(|c| c.is_ascii_control() || c.is_whitespace() || matches!(c, '?' | '#'))
    {
        return Err(WebDavError::InvalidUrl);
    }

    let (https, rest) = if let Some(r) = trimmed.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        (false, r)
    } else if trimmed
        .get(..8)
        .is_some_and(|p| p.eq_ignore_ascii_case("https://"))
    {
        (true, &trimmed[8..])
    } else if trimmed
        .get(..7)
        .is_some_and(|p| p.eq_ignore_ascii_case("http://"))
    {
        (false, &trimmed[7..])
    } else {
        return Err(WebDavError::InvalidUrl);
    };

    let (authority, path_raw) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    if authority.is_empty() || authority.contains('@') {
        return Err(WebDavError::InvalidUrl);
    }

    let default_port = if https { 443u16 } else { 80u16 };
    let (host, port) = if authority.starts_with('[') {
        let close = authority.find(']').ok_or(WebDavError::InvalidUrl)?;
        let ipv6_host = &authority[1..close];
        if ipv6_host.is_empty() || !ipv6_host.chars().all(|c| c.is_ascii_hexdigit() || c == ':' || c == '.') {
            return Err(WebDavError::InvalidUrl);
        }
        let after = &authority[close + 1..];
        let port = if after.is_empty() {
            default_port
        } else if let Some(p_str) = after.strip_prefix(':') {
            parse_port(p_str)?
        } else {
            return Err(WebDavError::InvalidUrl);
        };
        (ipv6_host.to_string(), port)
    } else {
        match authority.rfind(':') {
            Some(colon) => {
                let h = &authority[..colon];
                let p_str = &authority[colon + 1..];
                if h.is_empty() || h.contains(':') {
                    return Err(WebDavError::InvalidUrl);
                }
                (h.to_string(), parse_port(p_str)?)
            }
            None => (authority.to_string(), default_port),
        }
    };

    if host.is_empty()
        || !host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '_'))
    {
        return Err(WebDavError::InvalidUrl);
    }

    // Reject path traversal segments, collapse redundant slashes, and RFC 3986 percent-encode UTF-8 bytes
    // (preserving already-valid `%XX` escapes so existing encoded URLs are never double-encoded).
    let mut segments: Vec<String> = Vec::new();
    for seg in path_raw.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." || seg.contains('\\') {
            return Err(WebDavError::InvalidUrl);
        }
        segments.push(encode_path_segment_rfc3986(seg));
    }
    let dir_path = if segments.is_empty() {
        "/".to_string()
    } else {
        format!("/{}/", segments.join("/"))
    };
    let file_path = format!("{dir_path}{WEBDAV_REMOTE_FILENAME}");

    Ok(ParsedWebDavUrl {
        https,
        host,
        port,
        dir_path,
        file_path,
    })
}

fn encode_path_segment_rfc3986(seg: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let bytes = seg.as_bytes();
    let mut out = String::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
            i += 1;
        } else if b == b'%'
            && i + 2 < bytes.len()
            && bytes[i + 1].is_ascii_hexdigit()
            && bytes[i + 2].is_ascii_hexdigit()
        {
            out.push('%');
            out.push((bytes[i + 1] as char).to_ascii_uppercase());
            out.push((bytes[i + 2] as char).to_ascii_uppercase());
            i += 3;
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0F) as usize] as char);
            i += 1;
        }
    }
    out
}

fn parse_port(s: &str) -> Result<u16, WebDavError> {
    let p: u16 = s.parse().map_err(|_| WebDavError::InvalidUrl)?;
    if p == 0 {
        return Err(WebDavError::InvalidUrl);
    }
    Ok(p)
}

/// Pure RFC 4648 standard Base64 encoder (zero third-party dependency).
pub fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(((input.len() + 2) / 3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Pure RFC 4648 standard Base64 decoder (zero third-party dependency).
/// Ignores ASCII whitespace and strictly validates characters and `=` padding.
pub fn base64_decode(input: &str) -> Option<Vec<u8>> {
    let clean: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if clean.is_empty() {
        return Some(Vec::new());
    }
    if clean.len() % 4 != 0 {
        return None;
    }
    let val = |c: u8| -> Option<u8> {
        match c {
            b'A'..=b'Z' => Some(c - b'A'),
            b'a'..=b'z' => Some(c - b'a' + 26),
            b'0'..=b'9' => Some(c - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let mut out = Vec::with_capacity((clean.len() / 4) * 3);
    for (idx, chunk) in clean.chunks(4).enumerate() {
        let is_last = idx + 1 == clean.len() / 4;
        let b0 = val(chunk[0])?;
        let b1 = val(chunk[1])?;
        let pad2 = chunk[2] == b'=';
        let pad3 = chunk[3] == b'=';
        if (pad2 || pad3) && !is_last {
            return None;
        }
        if pad2 && !pad3 {
            return None;
        }
        let b2 = if pad2 { 0 } else { val(chunk[2])? };
        let b3 = if pad3 { 0 } else { val(chunk[3])? };
        let n = ((b0 as u32) << 18) | ((b1 as u32) << 12) | ((b2 as u32) << 6) | (b3 as u32);
        out.push(((n >> 16) & 0xFF) as u8);
        if !pad2 {
            out.push(((n >> 8) & 0xFF) as u8);
        }
        if !pad3 {
            out.push((n & 0xFF) as u8);
        }
    }
    Some(out)
}

/// Builds a header-injection-safe `Authorization: Basic ...` header value.
pub fn build_basic_auth_header(username: &str, password: &str) -> Result<String, WebDavError> {
    let user = username.trim();
    if user.is_empty()
        || user.chars().any(|c| matches!(c, '\r' | '\n' | '\0' | ':'))
        || password.chars().any(|c| matches!(c, '\r' | '\n' | '\0'))
    {
        return Err(WebDavError::MissingCredentials);
    }
    let raw = format!("{user}:{password}");
    Ok(format!("Basic {}", base64_encode(raw.as_bytes())))
}

/// Returns whether a clipboard item is eligible for pinned/tagged WebDAV sync:
/// - Optionally allows `Image` items when `allow_images == true`
/// - Never syncs burn-after-reading expiring items
/// - Enforces `MAX_WEBDAV_ITEM_BYTES` (512 KiB) per item content
/// - Applies optional case-insensitive `tag_filter`
pub fn is_item_eligible_for_webdav_sync(
    item: &crate::models::ClipboardItem,
    tag_filter: &str,
) -> bool {
    is_item_eligible_for_webdav_sync_ex(item, tag_filter, false)
}

pub fn is_item_eligible_for_webdav_sync_ex(
    item: &crate::models::ClipboardItem,
    tag_filter: &str,
    allow_images: bool,
) -> bool {
    if item.is_image() && !allow_images {
        return false;
    }
    if item.is_file() {
        return false;
    }
    if !item.expires_at.trim().is_empty() {
        return false;
    }
    if item.content.len() > MAX_WEBDAV_ITEM_BYTES {
        return false;
    }
    let filter = tag_filter.trim();
    if !filter.is_empty() {
        return item.custom_tag.trim().eq_ignore_ascii_case(filter);
    }
    true
}

/// Returns whether a clipboard history item is eligible when `sync_all_history` is enabled (Issue #46):
/// - Includes Text, Code, Link, Color, File path records, and (when `allow_images`) Image metadata
/// - Excludes burn-after-reading expiring entries for privacy
/// - Enforces `MAX_WEBDAV_ITEM_BYTES` (512 KiB) per item content
pub fn is_history_item_eligible_for_webdav_sync(
    item: &crate::models::ClipboardItem,
    allow_images: bool,
) -> bool {
    if item.is_image() && !allow_images {
        return false;
    }
    if !item.expires_at.trim().is_empty() {
        return false;
    }
    if item.content.trim().is_empty() || item.content.len() > MAX_WEBDAV_ITEM_BYTES {
        return false;
    }
    true
}

/// Validates and extracts a safe basename for synced images inside `<dir>/images/`.
/// Strictly forbids path separators, traversal segments, hidden dots, and non-image extensions.
pub fn extract_safe_webdav_image_filename(raw_ref: &str) -> Option<String> {
    let norm = raw_ref.trim().replace('\\', "/");
    if norm.split('/').any(|seg| seg == "..") {
        return None;
    }
    let fname = norm.rsplit('/').next()?.trim();
    if fname.is_empty()
        || fname.len() > 140
        || fname.starts_with('.')
        || fname.contains("..")
        || !fname
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    {
        return None;
    }
    let lower = fname.to_ascii_lowercase();
    let ok_ext = [".png", ".jpg", ".jpeg", ".webp", ".gif", ".bmp"]
        .iter()
        .any(|ext| lower.ends_with(ext));
    if !ok_ext {
        return None;
    }
    Some(fname.to_string())
}

pub fn image_mime_for_filename(fname: &str) -> &'static str {
    let lower = fname.to_ascii_lowercase();
    if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "image/jpeg"
    } else if lower.ends_with(".webp") {
        "image/webp"
    } else if lower.ends_with(".gif") {
        "image/gif"
    } else if lower.ends_with(".bmp") {
        "image/bmp"
    } else {
        "image/png"
    }
}

/// Validates leading magic bytes for supported image formats (PNG / JPEG / GIF / WEBP / BMP).
/// Prevents saving server HTML error pages or corrupted payloads as local image cache files.
pub fn has_valid_image_magic(bytes: &[u8]) -> bool {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return true;
    }
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return true;
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return true;
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return true;
    }
    if bytes.starts_with(b"BM") {
        return true;
    }
    false
}

fn percent_decode_utf8(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let hex_val = |c: u8| -> Option<u8> {
        match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            b'A'..=b'F' => Some(c - b'A' + 10),
            _ => None,
        }
    };
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Lightweight zero-dependency WebDAV `PROPFIND Depth: 1` XML `<href>` parser for `images/`.
/// Extracts deduplicated safe filenames (both plaintext `<name>.<ext>` and E2E `<name>.<ext>.enc`).
pub fn parse_propfind_image_filenames(xml_bytes: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(xml_bytes);
    let lower = text.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    let mut pos = 0usize;

    while pos < bytes.len() {
        let Some(lt_rel) = lower[pos..].find('<') else {
            break;
        };
        let lt = pos + lt_rel;
        let Some(gt_rel) = lower[lt..].find('>') else {
            break;
        };
        let gt = lt + gt_rel;
        let tag_inner = lower[lt + 1..gt].trim();
        let is_href_open = !tag_inner.starts_with('/')
            && !tag_inner.starts_with('?')
            && !tag_inner.starts_with('!')
            && {
                let tag_name = tag_inner.split_whitespace().next().unwrap_or("");
                tag_name == "href" || tag_name.ends_with(":href")
            };
        if !is_href_open {
            pos = gt + 1;
            continue;
        }
        let val_start = gt + 1;
        let Some(close_rel) = lower[val_start..].find("</") else {
            break;
        };
        let val_end = val_start + close_rel;
        let raw_href = text[val_start..val_end].trim();
        pos = val_end + 2;

        if raw_href.is_empty() || raw_href.ends_with('/') {
            continue;
        }
        let decoded = percent_decode_utf8(raw_href);
        let no_query = decoded.split(['?', '#']).next().unwrap_or("").trim();
        let last_seg = no_query.replace('\\', "/");
        let Some(fname) = last_seg.rsplit('/').next().map(str::trim) else {
            continue;
        };
        let check_name = fname.strip_suffix(".enc").unwrap_or(fname);
        if extract_safe_webdav_image_filename(check_name).is_some() && seen.insert(fname.to_string()) {
            out.push(fname.to_string());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::DatabaseService;
    use crate::models::{ClipboardItem, SnippetItem};
    use crate::profile_backup::{
        apply_scoped_sync_package, build_scoped_sync_package, decode_backup_package_from_str,
        encode_backup_package_to_string,
    };
    use std::fs;

    #[test]
    fn test_webdav_url_parser_and_basic_auth_guards() {
        let p1 = parse_webdav_url("https://dav.jianguoyun.com/dav/CopyBox").unwrap();
        assert!(p1.https);
        assert_eq!(p1.host, "dav.jianguoyun.com");
        assert_eq!(p1.port, 443);
        assert_eq!(p1.dir_path, "/dav/CopyBox/");
        assert_eq!(p1.file_path, "/dav/CopyBox/copybox_sync_v1.json");
        assert!(!p1.is_insecure_remote_http());

        let p2 = parse_webdav_url("http://127.0.0.1:8080/webdav/").unwrap();
        assert!(!p2.https);
        assert_eq!(p2.host, "127.0.0.1");
        assert_eq!(p2.port, 8080);
        assert_eq!(p2.dir_path, "/webdav/");
        assert!(p2.is_loopback());
        assert!(!p2.is_insecure_remote_http());

        let p3 = parse_webdav_url("http://nas.local:5005").unwrap();
        assert!(p3.is_insecure_remote_http());
        assert_eq!(p3.dir_path, "/");
        assert_eq!(p3.file_path, "/copybox_sync_v1.json");

        let p4 = parse_webdav_url("http://[::1]:9090/cb").unwrap();
        assert_eq!(p4.host, "::1");
        assert_eq!(p4.port, 9090);
        assert!(p4.is_loopback());

        // UTF-8 CJK path segments percent-encoded; pre-encoded `%20` is NOT double-encoded
        let p_cjk = parse_webdav_url("https://dav.jianguoyun.com/dav/我的同步/My%20Box").unwrap();
        assert_eq!(
            p_cjk.dir_path,
            "/dav/%E6%88%91%E7%9A%84%E5%90%8C%E6%AD%A5/My%20Box/"
        );
        assert_eq!(
            p_cjk.file_path,
            "/dav/%E6%88%91%E7%9A%84%E5%90%8C%E6%AD%A5/My%20Box/copybox_sync_v1.json"
        );

        // Reject invalid / unsafe URLs
        for bad in [
            "",
            "ftp://example.com/dav",
            "https://example.com/dav/../secret",
            "https://user:pass@example.com/dav",
            "https://example.com/dav?token=1",
            "https://example.com/dav\r\nInject: 1",
            "https://example.com:0/dav",
        ] {
            assert_eq!(parse_webdav_url(bad), Err(WebDavError::InvalidUrl), "bad={bad}");
        }

        // Base64 RFC 4648 test vectors
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
        assert_eq!(
            build_basic_auth_header("user", "p@ss").unwrap(),
            "Basic dXNlcjpwQHNz"
        );
        assert_eq!(
            build_basic_auth_header("bad\r\nuser", "x"),
            Err(WebDavError::MissingCredentials)
        );
        assert_eq!(
            build_basic_auth_header("u:bad", "x"),
            Err(WebDavError::MissingCredentials)
        );
    }

    #[test]
    fn test_webdav_scoped_sync_excludes_files_images_burn_oversize_and_preserves_local_creds() {
        let dir_a = std::env::temp_dir().join(format!("cb_wd_a_{}", uuid::Uuid::new_v4().simple()));
        let dir_b = std::env::temp_dir().join(format!("cb_wd_b_{}", uuid::Uuid::new_v4().simple()));
        let _ = fs::create_dir_all(&dir_a);
        let _ = fs::create_dir_all(&dir_b);

        let db_a = DatabaseService::open(&dir_a).unwrap();
        let db_b = DatabaseService::open(&dir_b).unwrap();

        db_a.add_custom_tag("办公", "💼").unwrap();

        // Reusable text snippet (kept) + image snippet (excluded)
        let mut s_txt = SnippetItem {
            snippet_type: "Text".to_string(),
            title: "上线口令".to_string(),
            content: "secret-token-12345".to_string(),
            shortcut_alias: "deploy".to_string(),
            is_sensitive: true,
            ..Default::default()
        };
        db_a.insert_snippet(&mut s_txt).unwrap();
        let mut s_img = SnippetItem {
            snippet_type: "Image".to_string(),
            title: "截图".to_string(),
            content: "images/abc.png".to_string(),
            ..Default::default()
        };
        db_a.insert_snippet(&mut s_img).unwrap();

        // Clipboard items: valid pinned text with tag "办公", huge 100GB-style video file, oversized text, burn item
        let mut ok_item = ClipboardItem {
            item_type: "Text".to_string(),
            content: "https://github.com/1Than499/CopyBox".to_string(),
            is_pinned: true,
            custom_tag: "办公".to_string(),
            sha256: "sha_ok_1".to_string(),
            ..Default::default()
        };
        let mut other_tag = ClipboardItem {
            item_type: "Text".to_string(),
            content: "私人备忘".to_string(),
            is_pinned: true,
            custom_tag: "生活".to_string(),
            sha256: "sha_other_tag".to_string(),
            ..Default::default()
        };
        let mut big_video = ClipboardItem {
            item_type: "File".to_string(),
            content: r"D:\Videos\100GB_movie.mkv".to_string(),
            is_pinned: true,
            custom_tag: "办公".to_string(),
            sha256: "sha_file_1".to_string(),
            ..Default::default()
        };
        let mut oversize_txt = ClipboardItem {
            item_type: "Text".to_string(),
            content: "X".repeat(MAX_WEBDAV_ITEM_BYTES + 16),
            is_pinned: true,
            custom_tag: "办公".to_string(),
            sha256: "sha_huge_txt".to_string(),
            ..Default::default()
        };
        let mut burn_item = ClipboardItem {
            item_type: "Text".to_string(),
            content: "ephemeral-otp-9999".to_string(),
            is_pinned: false,
            custom_tag: "办公".to_string(),
            expires_at: "2099-01-01T00:00:00+08:00".to_string(),
            sha256: "sha_burn_1".to_string(),
            ..Default::default()
        };
        assert!(!is_item_eligible_for_webdav_sync(&burn_item, "办公"));
        for it in [&mut ok_item, &mut other_tag, &mut big_video, &mut oversize_txt, &mut burn_item] {
            db_a.insert_item(it).unwrap();
        }
        db_a.set_item_expires_at(burn_item.id, "2099-01-01T00:00:00+08:00")
            .unwrap();

        let mut settings_a = AppSettings::default();
        settings_a.theme_mode = "Aurora".to_string();
        settings_a.webdav_password_protected = "dpapi:machine_a_secret".to_string();
        settings_a.webdav_sync_snippets = true;
        settings_a.webdav_sync_tags = true;
        settings_a.webdav_sync_settings = true;
        settings_a.webdav_sync_pinned_items = true;
        settings_a.webdav_sync_all_history = false;
        settings_a.webdav_sync_images = false;
        settings_a.webdav_sync_tag_filter = "办公".to_string();

        let scope = WebDavSyncScope::from_settings(&settings_a);
        let pkg = build_scoped_sync_package(&settings_a, &db_a, &scope).unwrap();
        assert_eq!(pkg.reusable_snippets.len(), 1);
        assert!(pkg.reusable_snippets[0].is_sensitive);
        assert_eq!(pkg.custom_tags.len(), 1);
        assert_eq!(pkg.pinned_and_tagged_snippets.len(), 1);
        assert_eq!(pkg.pinned_and_tagged_snippets[0].sha256, "sha_ok_1");

        // Encrypt with E2E password -> wrong password fails -> right password succeeds
        let enc_json = encode_backup_package_to_string(&pkg, Some("MyE2ePass#2026")).unwrap();
        assert!(!enc_json.contains("secret-token-12345"));
        assert!(!enc_json.contains("machine_a_secret"));
        let bad = decode_backup_package_from_str(&enc_json, Some("WrongPass"));
        assert_eq!(bad.unwrap_err().kind(), std::io::ErrorKind::PermissionDenied);
        let decoded = decode_backup_package_from_str(&enc_json, Some("MyE2ePass#2026")).unwrap();

        let mut settings_b = AppSettings::default();
        settings_b.storage_directory = r"E:\MachineB\CopyBox".to_string();
        settings_b.webdav_password_protected = "dpapi:machine_b_secret".to_string();
        settings_b.webdav_url = "https://b.example/dav".to_string();
        let stats = apply_scoped_sync_package(decoded, &mut settings_b, &db_b, &scope).unwrap();
        assert_eq!(stats.tags_synced, 1);
        assert!(stats.items_added >= 2);
        assert_eq!(settings_b.theme_mode, "Aurora");
        // Local path and DPAPI credentials MUST remain intact!
        assert_eq!(settings_b.storage_directory, r"E:\MachineB\CopyBox");
        assert_eq!(settings_b.webdav_password_protected, "dpapi:machine_b_secret");
        assert_eq!(settings_b.webdav_url, "https://b.example/dav");

        // Verify disabled scopes do not leak or overwrite
        let snippets_only = WebDavSyncScope {
            sync_snippets: true,
            sync_tags: false,
            sync_settings: false,
            sync_pinned_items: false,
            sync_all_history: false,
            sync_images: false,
            tag_filter: String::new(),
        };
        let pkg2 = build_scoped_sync_package(&settings_a, &db_a, &snippets_only).unwrap();
        assert_eq!(pkg2.reusable_snippets.len(), 1);
        assert!(pkg2.custom_tags.is_empty());
        assert!(pkg2.pinned_and_tagged_snippets.is_empty());
        assert!(pkg2.clipboard_history.is_empty());
        assert!(pkg2.theme_mode.is_none());

        // Issue #46: Full history + images scope includes regular history, file path records & image snippets
        let mut plain_hist = ClipboardItem {
            item_type: "Text".to_string(),
            content: "普通未置顶未打标剪贴板历史".to_string(),
            is_pinned: false,
            sha256: "sha_plain_hist".to_string(),
            ..Default::default()
        };
        db_a.insert_item(&mut plain_hist).unwrap();
        let full_scope = WebDavSyncScope {
            sync_snippets: true,
            sync_tags: true,
            sync_settings: true,
            sync_pinned_items: true,
            sync_all_history: true,
            sync_images: true,
            tag_filter: String::new(),
        };
        let pkg_full = build_scoped_sync_package(&settings_a, &db_a, &full_scope).unwrap();
        assert!(pkg_full.clipboard_history.iter().any(|it| it.sha256 == "sha_plain_hist"));
        assert!(pkg_full.clipboard_history.iter().any(|it| it.sha256 == "sha_file_1"));
        assert!(!pkg_full.clipboard_history.iter().any(|it| it.sha256 == "sha_burn_1"));
        assert!(pkg_full.reusable_snippets.iter().any(|sn| sn.is_image()));
        assert_eq!(extract_safe_webdav_image_filename("../evil.png"), None);
        assert_eq!(extract_safe_webdav_image_filename("images/abc.png"), Some("abc.png".to_string()));
        assert_eq!(extract_safe_webdav_image_filename("script.exe"), None);

        // E2E binary image blob roundtrip
        let sample_png = b"\x89PNG\r\n\x1a\nDEMO";
        let enc_img = crate::profile_backup::encrypt_webdav_binary(sample_png, "ImgKey#1").unwrap();
        assert_ne!(enc_img.as_slice(), sample_png);
        assert!(crate::profile_backup::decrypt_webdav_binary(&enc_img, "Wrong").is_err());
        assert_eq!(
            crate::profile_backup::decrypt_webdav_binary(&enc_img, "ImgKey#1").unwrap(),
            sample_png
        );

        let _ = fs::remove_dir_all(&dir_a);
        let _ = fs::remove_dir_all(&dir_b);
    }

    #[test]
    fn test_webdav_base64_magic_propfind_images_only_and_compact_rich() {
        // 1. Base64 roundtrip + invalid rejection
        for sample in [b"".as_slice(), b"f", b"fo", b"foo", b"foob", b"fooba", b"foobar", &[0, 255, 128, 64, 1]] {
            let enc = base64_encode(sample);
            assert_eq!(base64_decode(&enc).as_deref(), Some(sample));
        }
        assert_eq!(base64_decode("Zm 9v"), Some(b"foo".to_vec()));
        assert_eq!(base64_decode("abc"), None);
        assert_eq!(base64_decode("a=b="), None);
        assert_eq!(base64_decode("****"), None);

        // 2. Image magic validation
        assert!(has_valid_image_magic(b"\x89PNG\r\n\x1a\n1234"));
        assert!(has_valid_image_magic(&[0xFF, 0xD8, 0xFF, 0xE0]));
        assert!(has_valid_image_magic(b"GIF89a..."));
        assert!(has_valid_image_magic(b"RIFF\x10\x00\x00\x00WEBP"));
        assert!(has_valid_image_magic(b"BM1234"));
        assert!(!has_valid_image_magic(b"<html>404 Not Found</html>"));
        assert!(!has_valid_image_magic(b""));

        // 3. PROPFIND Depth: 1 XML href parser
        let xml = br#"<?xml version="1.0" encoding="utf-8"?>
        <D:multistatus xmlns:D="DAV:">
          <D:response><D:href>/dav/CopyBox/images/</D:href></D:response>
          <D:response><d:href>/dav/CopyBox/images/abc123.png</d:href></D:response>
          <D:response><D:href>/dav/CopyBox/images/def%3456.jpg.enc</D:href></D:response>
          <D:response><D:href>/dav/CopyBox/images/evil.exe</D:href></D:response>
          <D:response><D:href>/dav/CopyBox/images/abc123.png</D:href></D:response>
        </D:multistatus>"#;
        assert_eq!(
            parse_propfind_image_filenames(xml),
            vec!["abc123.png".to_string(), "def456.jpg.enc".to_string()]
        );

        // 4. Images-only scope + compact LZ4+Base64 rich format sync roundtrip
        let tag = std::process::id();
        let dir_a = std::env::temp_dir().join(format!("cb_wd_imgonly_a_{tag}"));
        let dir_b = std::env::temp_dir().join(format!("cb_wd_imgonly_b_{tag}"));
        let _ = fs::remove_dir_all(&dir_a);
        let _ = fs::remove_dir_all(&dir_b);
        fs::create_dir_all(&dir_a).unwrap();
        fs::create_dir_all(&dir_b).unwrap();
        let db_a = DatabaseService::open(&dir_a).unwrap();
        let db_b = DatabaseService::open(&dir_b).unwrap();

        let mut img_it = ClipboardItem {
            item_type: "Image".to_string(),
            content: "images/sample99.png".to_string(),
            sha256: "sha_img_only_99".to_string(),
            ..Default::default()
        };
        let mut txt_it = ClipboardItem {
            item_type: "Text".to_string(),
            content: "rich text body".to_string(),
            sha256: "sha_rich_sync_1".to_string(),
            ..Default::default()
        };
        db_a.insert_item(&mut img_it).unwrap();
        let tid = db_a.insert_item(&mut txt_it).unwrap();
        let big_html = format!("<div>{}</div>", "CopyBox富文本同步测试 ".repeat(80));
        db_a.save_item_rich_formats(
            tid,
            &[crate::models::RichFormatPayload {
                format_name: crate::models::RICH_FORMAT_NAME_HTML.to_string(),
                raw_bytes: big_html.as_bytes().to_vec(),
            }],
        )
        .unwrap();

        let img_only_scope = WebDavSyncScope {
            sync_snippets: false,
            sync_tags: false,
            sync_settings: false,
            sync_pinned_items: false,
            sync_all_history: false,
            sync_images: true,
            tag_filter: String::new(),
        };
        let pkg_img = build_scoped_sync_package(&AppSettings::default(), &db_a, &img_only_scope).unwrap();
        assert_eq!(pkg_img.clipboard_history.len(), 1);
        assert_eq!(pkg_img.clipboard_history[0].sha256, "sha_img_only_99");
        apply_scoped_sync_package(pkg_img, &mut AppSettings::default(), &db_b, &img_only_scope).unwrap();
        assert!(db_b.get_image_items_for_webdav_sync(10).unwrap().iter().any(|i| i.sha256 == "sha_img_only_99"));

        let hist_scope = WebDavSyncScope {
            sync_all_history: true,
            sync_images: false,
            ..img_only_scope
        };
        let pkg_rich = build_scoped_sync_package(&AppSettings::default(), &db_a, &hist_scope).unwrap();
        let synced_b64 = &pkg_rich.rich_formats_by_sha256["sha_rich_sync_1"][0].data_b64;
        assert!(
            synced_b64.len() < big_html.len() / 4,
            "expected LZ4+Base64 payload much smaller than raw HTML ({} vs {})",
            synced_b64.len(),
            big_html.len()
        );
        apply_scoped_sync_package(pkg_rich, &mut AppSettings::default(), &db_b, &hist_scope).unwrap();
        let bid = db_b.get_item_id_by_sha256("sha_rich_sync_1").unwrap().unwrap();
        let restored = db_b.get_item_rich_formats(bid).unwrap();
        assert_eq!(restored.len(), 1);
        assert_eq!(restored[0].raw_bytes, big_html.as_bytes());
        assert_eq!(db_b.get_item_id_if_missing_rich_by_sha256("sha_rich_sync_1").unwrap(), None);

        let _ = fs::remove_dir_all(&dir_a);
        let _ = fs::remove_dir_all(&dir_b);
    }
}
