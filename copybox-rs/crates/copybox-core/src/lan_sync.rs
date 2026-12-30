use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rand::RngCore;
use serde::Serialize;
use uuid::Uuid;

use crate::database::DatabaseService;
use crate::lan_crypto::{constant_time_eq, encrypt_peer_packet, sha256_hex, try_decrypt_peer_packet};
use crate::models::{now_iso_string, ClipboardItem};
use crate::sensitive::inspect_and_mask;

pub const DEFAULT_HTTP_PORT: u16 = 28560;
pub const DEFAULT_UDP_PORT: u16 = 28569;
pub const LAN_TOKEN_MIN_LEN: usize = 6;
pub const LAN_TOKEN_MAX_LEN: usize = 32;
const MAX_HTTP_WORKERS: usize = 24;
const MAX_HTTP_BODY_BYTES: usize = 15 * 1024 * 1024;
const MAX_UDP_TEXT_BYTES: usize = 60_000;

struct WorkerSlotGuard(Arc<AtomicUsize>);
impl Drop for WorkerSlotGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

fn detect_image_format(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(("png", "image/png"))
    } else if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        Some(("jpg", "image/jpeg"))
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some(("gif", "image/gif"))
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some(("webp", "image/webp"))
    } else if bytes.starts_with(b"BM") {
        Some(("bmp", "image/bmp"))
    } else {
        None
    }
}

fn content_type_for_image_path(path: &str, bytes: &[u8]) -> &'static str {
    if let Some((_, mime)) = detect_image_format(bytes) {
        return mime;
    }
    let lower = path.to_ascii_lowercase();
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LanTokenError {
    TooShort,
    TooLong,
    InvalidChars,
}

pub fn generate_random_lan_token() -> String {
    let mut tok_bytes = [0u8; 4];
    rand::thread_rng().fill_bytes(&mut tok_bytes);
    hex::encode(tok_bytes)
}

/// Validates an optional user-configured fixed LAN access key.
/// - Empty / whitespace-only -> `Ok(None)` (ephemeral random token mode).
/// - Non-empty -> must be 6..=32 URL-safe ASCII chars (`A-Z`, `a-z`, `0-9`, `-`, `_`).
pub fn validate_lan_fixed_token(raw: &str) -> Result<Option<String>, LanTokenError> {
    let t = raw.trim();
    if t.is_empty() {
        return Ok(None);
    }
    if t.len() < LAN_TOKEN_MIN_LEN {
        return Err(LanTokenError::TooShort);
    }
    if t.len() > LAN_TOKEN_MAX_LEN {
        return Err(LanTokenError::TooLong);
    }
    if !t
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(LanTokenError::InvalidChars);
    }
    Ok(Some(t.to_string()))
}

#[derive(Debug, Clone)]
pub enum LanEvent {
    TextReceived { item: ClipboardItem, text: String },
    ImageReceived { item: ClipboardItem, full_path: String, bytes: Vec<u8> },
    Status(String),
}

pub struct LanSyncServer {
    running: Arc<AtomicBool>,
    pub active_port: u16,
    pub active_ip: String,
    pub session_token: String,
    token_shared: Arc<RwLock<String>>,
    node_id: String,
    http_thread: Option<JoinHandle<()>>,
    udp_thread: Option<JoinHandle<()>>,
}

impl LanSyncServer {
    pub fn start(
        db: Arc<DatabaseService>,
        lan_ip: String,
        preferred_port: u16,
        auto_mask: bool,
        on_event: Arc<dyn Fn(LanEvent) + Send + Sync>,
    ) -> std::io::Result<Self> {
        Self::start_with_token(db, lan_ip, preferred_port, auto_mask, None, on_event)
    }

    pub fn start_with_token(
        db: Arc<DatabaseService>,
        lan_ip: String,
        preferred_port: u16,
        auto_mask: bool,
        fixed_token: Option<&str>,
        on_event: Arc<dyn Fn(LanEvent) + Send + Sync>,
    ) -> std::io::Result<Self> {
        let mut bound_listener = None;
        let mut bound_port = 0u16;
        for port in preferred_port..=(preferred_port.saturating_add(15)) {
            if let Ok(listener) = TcpListener::bind(("0.0.0.0", port)) {
                let _ = listener.set_nonblocking(true);
                bound_listener = Some(listener);
                bound_port = port;
                break;
            }
        }
        let listener = bound_listener.ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::AddrInUse, "No free port in 28560..28575")
        })?;

        let session_token = fixed_token
            .and_then(|raw| validate_lan_fixed_token(raw).ok().flatten())
            .unwrap_or_else(generate_random_lan_token);
        let token_shared = Arc::new(RwLock::new(session_token.clone()));
        let node_id = Uuid::new_v4().simple().to_string()[..12].to_string();
        let running = Arc::new(AtomicBool::new(true));

        let r_http = running.clone();
        let db_http = db.clone();
        let tok_http = token_shared.clone();
        let cb_http = on_event.clone();
        let active_workers = Arc::new(AtomicUsize::new(0));
        let http_thread = thread::spawn(move || {
            while r_http.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _addr)) => {
                        let prev = active_workers.fetch_add(1, Ordering::AcqRel);
                        if prev >= MAX_HTTP_WORKERS {
                            active_workers.fetch_sub(1, Ordering::AcqRel);
                            let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
                            write_http(
                                &mut stream,
                                "503 Service Unavailable",
                                "text/plain; charset=utf-8",
                                b"Too many concurrent connections",
                            );
                            continue;
                        }
                        let guard = WorkerSlotGuard(active_workers.clone());
                        let db_c = db_http.clone();
                        let tok_c = tok_http
                            .read()
                            .unwrap_or_else(|e| e.into_inner())
                            .clone();
                        let cb_c = cb_http.clone();
                        thread::spawn(move || {
                            let _guard = guard;
                            handle_http_client(stream, &db_c, &tok_c, auto_mask, &cb_c);
                        });
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(25));
                    }
                    Err(_) => {
                        if !r_http.load(Ordering::Relaxed) {
                            break;
                        }
                        thread::sleep(Duration::from_millis(50));
                    }
                }
            }
        });

        let r_udp = running.clone();
        let db_udp = db.clone();
        let tok_udp = token_shared.clone();
        let node_udp = node_id.clone();
        let cb_udp = on_event.clone();
        let udp_thread = thread::spawn(move || {
            if let Ok(sock) = UdpSocket::bind(("0.0.0.0", DEFAULT_UDP_PORT)) {
                let _ = sock.set_broadcast(true);
                let _ = sock.set_read_timeout(Some(Duration::from_millis(250)));
                let mut buf = vec![0u8; 65536];
                while r_udp.load(Ordering::Relaxed) {
                    if let Ok((n, _)) = sock.recv_from(&mut buf) {
                        let cur_tok = tok_udp
                            .read()
                            .unwrap_or_else(|e| e.into_inner())
                            .clone();
                        if cur_tok.is_empty() {
                            continue;
                        }
                        if let Some((sender, text)) = try_decrypt_peer_packet(&buf[..n], &cur_tok) {
                            if sender != node_udp && !text.trim().is_empty() {
                                ingest_text(&db_udp, &text, "💻 局域网电脑加密同步", &cb_udp);
                            }
                        }
                    }
                }
            }
        });

        Ok(Self {
            running,
            active_port: bound_port,
            active_ip: lan_ip,
            session_token,
            token_shared,
            node_id,
            http_thread: Some(http_thread),
            udp_thread: Some(udp_thread),
        })
    }

    /// Hot-swaps the active HTTP & UDP session token in place without restarting the listener.
    /// Enforces `validate_lan_fixed_token` so empty or unsafe characters can never weaken auth.
    pub fn set_session_token(&mut self, new_token: &str) -> Result<String, LanTokenError> {
        let valid = match validate_lan_fixed_token(new_token)? {
            Some(tok) => tok,
            None => return Err(LanTokenError::TooShort),
        };
        if let Ok(mut g) = self.token_shared.write() {
            *g = valid.clone();
        }
        self.session_token = valid.clone();
        Ok(valid)
    }

    pub fn pairing_url(&self) -> String {
        format!("http://{}:{}/?t={}", self.active_ip, self.active_port, self.session_token)
    }

    pub fn broadcast_text(&self, text: &str) {
        if !self.running.load(Ordering::Relaxed)
            || text.len() > MAX_UDP_TEXT_BYTES
            || self.session_token.is_empty()
            || text.trim().is_empty()
        {
            return;
        }
        let pkt = encrypt_peer_packet(text, &self.session_token, &self.node_id);
        if pkt.len() > 65_000 {
            return;
        }
        if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
            let _ = sock.set_broadcast(true);
            let target = SocketAddr::from(([255, 255, 255, 255], DEFAULT_UDP_PORT));
            let _ = sock.send_to(&pkt, target);
        }
    }

    pub fn stop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        if let Some(h) = self.http_thread.take() {
            let _ = h.join();
        }
        if let Some(h) = self.udp_thread.take() {
            let _ = h.join();
        }
    }
}

impl Drop for LanSyncServer {
    fn drop(&mut self) {
        self.stop();
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MobileItemDto {
    id: i64,
    #[serde(rename = "type")]
    item_type: String,
    text: String,
    summary: String,
    time: String,
    is_image: bool,
    ocr: String,
}

fn handle_http_client(
    mut stream: TcpStream,
    db: &DatabaseService,
    session_token: &str,
    auto_mask: bool,
    on_event: &Arc<dyn Fn(LanEvent) + Send + Sync>,
) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));

    let mut raw = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    let mut header_end = None;

    while header_end.is_none() && raw.len() < 16384 {
        match stream.read(&mut chunk) {
            Ok(0) => return,
            Ok(n) => {
                raw.extend_from_slice(&chunk[..n]);
                header_end = find_header_end(&raw);
            }
            Err(_) => return,
        }
    }

    let Some(hdr_end) = header_end else { return };
    let hdr_text = String::from_utf8_lossy(&raw[..hdr_end]);
    let mut lines = hdr_text.split("\r\n");
    let Some(req_line) = lines.next() else { return };
    let parts: Vec<&str> = req_line.split_whitespace().collect();
    if parts.len() < 2 {
        return;
    }
    let method = parts[0].to_ascii_uppercase();
    let raw_url = parts[1];

    let mut content_length: usize = 0;
    for line in lines {
        if let Some(rest) = line.strip_prefix("Content-Length:").or_else(|| {
            if line
                .get(..15)
                .is_some_and(|p| p.eq_ignore_ascii_case("content-length:"))
            {
                line.get(15..)
            } else {
                None
            }
        }) {
            content_length = rest.trim().parse().unwrap_or(0);
        }
    }

    let (path, query) = match raw_url.find('?') {
        Some(idx) => (&raw_url[..idx], &raw_url[idx + 1..]),
        None => (raw_url, ""),
    };
    let qparams = parse_query(query);
    let provided_tok = qparams.get("t").map(String::as_str).unwrap_or("");
    // Authenticate BEFORE allocating or reading any request body to block unauthenticated memory DoS!
    if session_token.is_empty()
        || !constant_time_eq(provided_tok.as_bytes(), session_token.as_bytes())
    {
        write_http(
            &mut stream,
            "403 Forbidden",
            "text/plain; charset=utf-8",
            b"403 Unauthorized Session Token. Please re-scan the QR code on CopyBox.",
        );
        return;
    }

    if content_length > MAX_HTTP_BODY_BYTES {
        write_http(
            &mut stream,
            "413 Payload Too Large",
            "text/plain; charset=utf-8",
            b"Payload Too Large",
        );
        return;
    }

    let body_start = hdr_end + 4;
    let mut body = Vec::with_capacity(content_length.min(64 * 1024));
    if raw.len() > body_start {
        let take = (raw.len() - body_start).min(content_length);
        body.extend_from_slice(&raw[body_start..body_start + take]);
    }
    while body.len() < content_length {
        let need = (content_length - body.len()).min(chunk.len());
        match stream.read(&mut chunk[..need]) {
            Ok(0) => break,
            Ok(n) => body.extend_from_slice(&chunk[..n]),
            Err(_) => break,
        }
    }
    if content_length > 0 && body.len() < content_length {
        write_http(
            &mut stream,
            "400 Bad Request",
            "text/plain; charset=utf-8",
            b"Incomplete request body",
        );
        return;
    }

    match (method.as_str(), path) {
        ("GET", "/" | "/index.html") => {
            let html = build_mobile_web_app_html(session_token);
            write_http(&mut stream, "200 OK", "text/html; charset=utf-8", html.as_bytes());
        }
        ("GET", "/api/items") => {
            let items = db.get_recent_items("", "all", 20).unwrap_or_default();
            let dtos: Vec<MobileItemDto> = items
                .into_iter()
                .map(|it| {
                    let is_img = it.is_image();
                    let time = it.parsed_created_at().format("%H:%M:%S").to_string();
                    let (disp_text, disp_summary) = if is_img {
                        (it.summary.clone(), it.summary.clone())
                    } else if auto_mask {
                        let scan = if it.content.len() > 8_192 {
                            let mut end = 8_192;
                            while end > 0 && !it.content.is_char_boundary(end) {
                                end -= 1;
                            }
                            &it.content[..end]
                        } else {
                            it.content.as_str()
                        };
                        let m = inspect_and_mask(scan);
                        let ms = inspect_and_mask(&it.summary);
                        (m.masked_text, ms.masked_text)
                    } else {
                        (it.content.clone(), it.summary.clone())
                    };
                    MobileItemDto {
                        id: it.id,
                        item_type: it.item_type,
                        text: disp_text,
                        summary: disp_summary,
                        time,
                        is_image: is_img,
                        ocr: it.ocr_text,
                    }
                })
                .collect();
            let json = serde_json::to_string(&dtos).unwrap_or_else(|_| "[]".to_string());
            write_http(&mut stream, "200 OK", "application/json; charset=utf-8", json.as_bytes());
        }
        ("GET", "/api/img") => {
            if let Some(id_str) = qparams.get("id") {
                if let Ok(img_id) = id_str.parse::<i64>() {
                    if let Ok(Some(it)) = db.get_item_by_id(img_id) {
                        if it.is_image() && !it.full_image_path.is_empty() {
                            if let Ok(bytes) = fs::read(&it.full_image_path) {
                                let mime = content_type_for_image_path(&it.full_image_path, &bytes);
                                write_http(&mut stream, "200 OK", mime, &bytes);
                                return;
                            }
                        }
                    }
                }
            }
            write_http(&mut stream, "404 Not Found", "text/plain", b"Not Found");
        }
        ("POST", "/api/text") => {
            let text = String::from_utf8_lossy(&body).trim().to_string();
            if !text.is_empty() {
                ingest_text(db, &text, "📱 手机扫码快传", on_event);
                write_http(&mut stream, "200 OK", "application/json; charset=utf-8", br#"{"ok":true}"#);
            } else {
                write_http(&mut stream, "400 Bad Request", "application/json; charset=utf-8", br#"{"ok":false}"#);
            }
        }
        ("POST", "/api/image") => {
            if body.len() > 16 {
                if let Some((ext, _)) = detect_image_format(&body) {
                    if ingest_image(db, &body, ext, "📱 手机相册快传", on_event).is_ok() {
                        write_http(
                            &mut stream,
                            "200 OK",
                            "application/json; charset=utf-8",
                            br#"{"ok":true}"#,
                        );
                    } else {
                        write_http(
                            &mut stream,
                            "500 Internal Server Error",
                            "application/json; charset=utf-8",
                            br#"{"ok":false}"#,
                        );
                    }
                } else {
                    write_http(
                        &mut stream,
                        "400 Bad Request",
                        "application/json; charset=utf-8",
                        br#"{"ok":false,"error":"unsupported_image"}"#,
                    );
                }
            } else {
                write_http(&mut stream, "400 Bad Request", "application/json; charset=utf-8", br#"{"ok":false}"#);
            }
        }
        _ => write_http(&mut stream, "404 Not Found", "text/plain", b"Not Found"),
    }
}

fn ingest_text(
    db: &DatabaseService,
    text: &str,
    source_label: &str,
    on_event: &Arc<dyn Fn(LanEvent) + Send + Sync>,
) {
    let hash = sha256_hex(text.as_bytes());
    let mut summary = text.trim().replace(['\r', '\n'], " ");
    if summary.chars().count() > 80 {
        summary = summary.chars().take(80).collect::<String>() + "...";
    }
    let mut item = ClipboardItem {
        item_type: crate::card_meta::classify_text_item_type(text).to_string(),
        content: text.to_string(),
        summary,
        source_app: source_label.to_string(),
        source_process: "CopyBox.LanSync".to_string(),
        created_at: now_iso_string(),
        is_pinned: false,
        char_count: text.chars().count() as i64,
        sha256: hash,
        ..Default::default()
    };
    let _ = db.insert_item(&mut item);
    on_event(LanEvent::TextReceived {
        item,
        text: text.to_string(),
    });
    on_event(LanEvent::Status(format!(
        "✓ 已收到来自【{source_label}】的文本 ({} 字)",
        text.chars().count()
    )));
}

fn ingest_image(
    db: &DatabaseService,
    bytes: &[u8],
    ext: &str,
    source_label: &str,
    on_event: &Arc<dyn Fn(LanEvent) + Send + Sync>,
) -> std::io::Result<()> {
    let storage_dir = db.storage_dir();
    let images_dir = storage_dir.join("images");
    fs::create_dir_all(&images_dir)?;

    let hash = sha256_hex(bytes);
    let rel_path = format!("images\\{hash}.{ext}");
    let full_path = images_dir.join(format!("{hash}.{ext}"));
    if !full_path.exists() {
        fs::write(&full_path, bytes)?;
    }

    let mut item = ClipboardItem {
        item_type: "Image".to_string(),
        content: rel_path,
        summary: format!("[手机快传图片] {:.1} KB", bytes.len() as f64 / 1024.0),
        source_app: source_label.to_string(),
        source_process: "CopyBox.LanSync".to_string(),
        created_at: now_iso_string(),
        is_pinned: false,
        char_count: bytes.len() as i64,
        sha256: hash,
        full_image_path: full_path.to_string_lossy().into_owned(),
        ..Default::default()
    };
    db.insert_item(&mut item)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
    on_event(LanEvent::ImageReceived {
        item,
        full_path: full_path.to_string_lossy().into_owned(),
        bytes: bytes.to_vec(),
    });
    on_event(LanEvent::Status(format!("✓ 已收到来自【{source_label}】的图片")));
    Ok(())
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

fn parse_query(query: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in query.split('&') {
        if let Some(eq) = pair.find('=') {
            if eq > 0 {
                let k = pair[..eq].to_ascii_lowercase();
                let v = pair[eq + 1..].to_string();
                map.insert(k, v);
            }
        }
    }
    map
}

fn write_http(stream: &mut TcpStream, status: &str, content_type: &str, body: &[u8]) {
    let headers = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nCache-Control: no-store, no-cache\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(headers.as_bytes());
    if !body.is_empty() {
        let _ = stream.write_all(body);
    }
    let _ = stream.flush();
}

fn build_mobile_web_app_html(token: &str) -> String {
    let ver = env!("CARGO_PKG_VERSION");
    format!(
        r#"<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1,maximum-scale=1,user-scalable=no">
<title>CopyBox v{ver} 局域网双向快传</title>
<style>
*{{box-sizing:border-box;margin:0;padding:0;-webkit-tap-highlight-color:transparent;}}
body{{background:#111114;color:#f4f4f5;font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,sans-serif;padding:16px;max-width:560px;margin:0 auto;}}
.hdr{{display:flex;align-items:center;justify-content:space-between;margin-bottom:14px;padding-bottom:10px;border-bottom:1px solid #27272e;}}
.brand{{display:flex;align-items:center;gap:8px;font-weight:700;font-size:16px;}}
.badge{{background:rgba(59,130,246,.16);color:#60a5fa;font-size:11px;padding:2px 8px;border-radius:6px;}}
.card{{background:#18181c;border:1px solid #27272e;border-radius:12px;padding:14px;margin-bottom:14px;}}
.title{{font-size:13px;font-weight:600;color:#8e8e96;margin-bottom:10px;display:flex;justify-content:space-between;align-items:center;}}
textarea{{width:100%;height:96px;background:#111114;color:#f4f4f5;border:1px solid #27272e;border-radius:8px;padding:10px;font-size:14px;resize:none;outline:none;}}
textarea:focus{{border-color:#3b82f6;}}
.btn-row{{display:flex;gap:8px;margin-top:10px;}}
.btn{{flex:1;padding:10px 12px;border-radius:8px;border:none;font-weight:600;font-size:13.5px;cursor:pointer;text-align:center;}}
.btn-pri{{background:#3b82f6;color:#fff;}}
.btn-sec{{background:#232329;color:#e4e4e7;border:1px solid #2e2e36;}}
.item{{background:#111114;border:1px solid #27272e;border-radius:9px;padding:10px 12px;margin-bottom:8px;}}
.item-top{{display:flex;justify-content:space-between;align-items:center;font-size:11px;color:#8e8e96;margin-bottom:6px;}}
.item-txt{{font-size:13px;color:#e4e4e7;word-break:break-all;white-space:pre-wrap;max-height:110px;overflow:hidden;}}
.item-img{{max-width:100%;max-height:180px;border-radius:6px;display:block;margin:4px 0;}}
.copy-btn{{background:rgba(59,130,246,.16);color:#93c5fd;border:none;padding:4px 10px;border-radius:5px;font-size:11.5px;font-weight:600;cursor:pointer;}}
.expired{{background:rgba(239,68,68,.12);border:1px solid rgba(239,68,68,.38);color:#fca5a5;border-radius:9px;padding:12px;font-size:13px;line-height:1.5;}}
#toast{{position:fixed;bottom:20px;left:50%;transform:translateX(-50%);background:#10b981;color:#fff;padding:8px 18px;border-radius:20px;font-size:13px;font-weight:600;display:none;max-width:90vw;text-align:center;}}
#toast.err{{background:#ef4444;}}
</style>
</head>
<body>
<div class="hdr">
  <div class="brand">CopyBox 局域网快传 <span class="badge">v{ver} 离线直连</span></div>
  <button class="copy-btn" onclick="loadItems()">刷新</button>
</div>
<div class="card">
  <div class="title"><span>发送到电脑剪贴板</span></div>
  <textarea id="txtInput" placeholder="在此输入或粘贴文字，点击下方按钮秒传至电脑剪贴板..."></textarea>
  <div class="btn-row">
    <button class="btn btn-pri" onclick="sendText()">发送文字</button>
    <label class="btn btn-sec">发送图片<input type="file" accept="image/*" style="display:none" onchange="sendImage(this)"></label>
  </div>
</div>
<div class="card">
  <div class="title"><span>电脑最近剪贴板</span><span id="cnt" style="font-size:11px">加载中...</span></div>
  <div id="list"></div>
</div>
<div id="toast"></div>
<script>
const TOKEN = "{token}";
let pollTimer = null;
function toast(msg, isErr){{ const t=document.getElementById('toast'); t.innerText=msg; t.className=isErr?'err':''; t.style.display='block'; setTimeout(()=>t.style.display='none',isErr?3600:2200); }}
function onTokenExpired(){{
  if(pollTimer){{ clearInterval(pollTimer); pollTimer=null; }}
  const cnt=document.getElementById('cnt'); cnt.innerText='密钥已失效'; cnt.style.color='#f87171';
  document.getElementById('list').innerHTML='<div class="expired">电脑端已更新局域网访问密钥，当前链接已失效。请在电脑 CopyBox 弹窗中重新扫码或打开新链接。</div>';
  toast('访问密钥已更新，请重新扫码', true);
}}
async function sendText(){{
  const el=document.getElementById('txtInput'); const val=el.value.trim(); if(!val) return;
  try{{
    const r=await fetch('/api/text?t='+TOKEN,{{method:'POST',body:val}});
    if(r.status===403){{ onTokenExpired(); return; }}
    if(r.ok){{ el.value=''; toast('已秒传至电脑剪贴板'); loadItems(); }}
    else{{ toast('发送失败，请重试', true); }}
  }}catch(e){{ toast('连接电脑失败，请确认同处局域网且服务已开启', true); }}
}}
async function sendImage(input){{
  const file=input.files[0]; if(!file) return;
  toast('正在直传图片...');
  try{{
    const buf=await file.arrayBuffer();
    const r=await fetch('/api/image?t='+TOKEN,{{method:'POST',body:buf}});
    if(r.status===403){{ input.value=''; onTokenExpired(); return; }}
    if(r.ok){{ input.value=''; toast('图片已直传至电脑'); loadItems(); }}
    else{{ toast('图片发送失败，请重试', true); }}
  }}catch(e){{ toast('连接电脑失败，请确认服务已开启', true); }}
}}
function fallbackCopyTxt(t){{
  const ta=document.createElement('textarea'); ta.value=t; document.body.appendChild(ta); ta.select();
  try{{ document.execCommand('copy'); toast('已复制'); }}catch(e){{ toast('复制失败，请手动长按复制', true); }}
  document.body.removeChild(ta);
}}
function copyTxt(t){{
  if(navigator.clipboard && navigator.clipboard.writeText){{
    navigator.clipboard.writeText(t).then(()=>toast('已复制到手机剪贴板')).catch(()=>fallbackCopyTxt(t));
  }} else {{ fallbackCopyTxt(t); }}
}}
async function loadItems(){{
  try{{
    const r=await fetch('/api/items?t='+TOKEN);
    if(r.status===403){{ onTokenExpired(); return; }}
    if(!r.ok) return;
    const arr=await r.json();
    const cnt=document.getElementById('cnt'); cnt.style.color=''; cnt.innerText=arr.length+' 条';
    const box=document.getElementById('list'); box.innerHTML='';
    arr.forEach(it=>{{
      const d=document.createElement('div'); d.className='item';
      const top=document.createElement('div'); top.className='item-top';
      const meta=document.createElement('span'); meta.textContent=it.type+' · '+it.time;
      top.appendChild(meta);
      const btn=document.createElement('button'); btn.className='copy-btn';
      btn.innerText=it.isImage?'保存原图':'复制';
      btn.onclick=()=>{{ if(it.isImage) window.open('/api/img?id='+it.id+'&t='+TOKEN,'_blank'); else copyTxt(it.text); }};
      top.appendChild(btn); d.appendChild(top);
      if(it.isImage){{ const img=document.createElement('img'); img.className='item-img'; img.src='/api/img?id='+it.id+'&t='+TOKEN; d.appendChild(img); }}
      else{{ const p=document.createElement('div'); p.className='item-txt'; p.innerText=it.text; d.appendChild(p); }}
      box.appendChild(d);
    }});
  }}catch(e){{}}
}}
loadItems(); pollTimer = setInterval(loadItems, 4000);
</script>
</body>
</html>"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn http_get_status(port: u16, path: &str) -> u16 {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect LAN HTTP server");
        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
        let req = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
        stream.write_all(req.as_bytes()).unwrap();
        let mut raw = Vec::new();
        let _ = stream.read_to_end(&mut raw);
        let resp = String::from_utf8_lossy(&raw);
        resp.lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|code| code.parse::<u16>().ok())
            .unwrap_or(0)
    }

    #[test]
    fn test_validate_lan_fixed_token_boundaries() {
        assert_eq!(validate_lan_fixed_token(""), Ok(None));
        assert_eq!(validate_lan_fixed_token("   \t\n "), Ok(None));
        assert_eq!(validate_lan_fixed_token("abc12"), Err(LanTokenError::TooShort));
        assert_eq!(
            validate_lan_fixed_token("abc123"),
            Ok(Some("abc123".to_string()))
        );
        assert_eq!(
            validate_lan_fixed_token("  My_Key-2026  "),
            Ok(Some("My_Key-2026".to_string()))
        );
        let max_ok = "a".repeat(LAN_TOKEN_MAX_LEN);
        assert_eq!(validate_lan_fixed_token(&max_ok), Ok(Some(max_ok)));
        let too_long = "a".repeat(LAN_TOKEN_MAX_LEN + 1);
        assert_eq!(
            validate_lan_fixed_token(&too_long),
            Err(LanTokenError::TooLong)
        );
        assert_eq!(
            validate_lan_fixed_token("bad key!"),
            Err(LanTokenError::InvalidChars)
        );
        assert_eq!(
            validate_lan_fixed_token("中文密钥1234"),
            Err(LanTokenError::InvalidChars)
        );
        assert_eq!(
            validate_lan_fixed_token("abc&t=123"),
            Err(LanTokenError::InvalidChars)
        );
    }

    #[test]
    fn test_lan_fixed_token_restart_persistence_and_hot_swap() {
        let dir = std::env::temp_dir().join(format!(
            "copybox_lan_fixed_token_test_{}",
            Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&dir).unwrap();
        let db = Arc::new(DatabaseService::open(&dir).unwrap());
        let cb: Arc<dyn Fn(LanEvent) + Send + Sync> = Arc::new(|_| {});

        // 1. Default random mode generates 8-char hex tokens
        let mut srv_rand = LanSyncServer::start(
            db.clone(),
            "127.0.0.1".to_string(),
            29620,
            false,
            cb.clone(),
        )
        .unwrap();
        assert_eq!(srv_rand.session_token.len(), 8);
        assert!(srv_rand
            .session_token
            .chars()
            .all(|c| c.is_ascii_hexdigit()));
        srv_rand.stop();

        // 2. Fixed token persists across restart & enforces HTTP auth
        let mut srv1 = LanSyncServer::start_with_token(
            db.clone(),
            "127.0.0.1".to_string(),
            29640,
            false,
            Some("Office_Key-01"),
            cb.clone(),
        )
        .unwrap();
        let url1 = srv1.pairing_url();
        assert!(url1.ends_with("/?t=Office_Key-01"));
        assert_eq!(http_get_status(srv1.active_port, "/api/items?t=Office_Key-01"), 200);
        assert_eq!(http_get_status(srv1.active_port, "/api/items?t=WrongKey123"), 403);
        srv1.stop();

        let mut srv2 = LanSyncServer::start_with_token(
            db.clone(),
            "127.0.0.1".to_string(),
            29640,
            false,
            Some("Office_Key-01"),
            cb.clone(),
        )
        .unwrap();
        assert_eq!(srv2.pairing_url(), url1);
        assert_eq!(http_get_status(srv2.active_port, "/api/items?t=Office_Key-01"), 200);

        // 3. Hot-swapping token takes effect immediately without restarting listener,
        //    and invalid tokens are rejected defensively without mutating active auth.
        assert_eq!(srv2.set_session_token(""), Err(LanTokenError::TooShort));
        assert_eq!(srv2.set_session_token("bad key!"), Err(LanTokenError::InvalidChars));
        assert_eq!(srv2.session_token, "Office_Key-01");

        assert_eq!(
            srv2.set_session_token("  HotSwap_99  "),
            Ok("HotSwap_99".to_string())
        );
        assert!(srv2.pairing_url().ends_with("/?t=HotSwap_99"));
        assert_eq!(http_get_status(srv2.active_port, "/api/items?t=Office_Key-01"), 403);
        assert_eq!(http_get_status(srv2.active_port, "/api/items?t=HotSwap_99"), 200);

        // Mobile HTML page reflects live crate version and handles 403 auth expiry cleanly
        let html = build_mobile_web_app_html("HotSwap_99");
        assert!(html.contains(concat!("v", env!("CARGO_PKG_VERSION"))));
        assert!(html.contains("r.status===403"));
        assert!(html.contains("onTokenExpired"));

        // 4. Security & robustness: unauthenticated huge Content-Length is rejected BEFORE reading body
        //    (immediate 403 without waiting for 15MB payload or blocking 10s).
        let t_auth = std::time::Instant::now();
        {
            let mut s = TcpStream::connect(("127.0.0.1", srv2.active_port)).unwrap();
            let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
            s.write_all(
                b"POST /api/text?t=WrongTok HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 15728640\r\n\r\n",
            )
            .unwrap();
            let mut resp = String::new();
            let _ = s.read_to_string(&mut resp);
            assert!(resp.starts_with("HTTP/1.1 403"), "expected 403, got {resp}");
        }
        assert!(
            t_auth.elapsed() < Duration::from_secs(2),
            "Unauthenticated request must fail fast without waiting for body"
        );

        // 5. Incomplete body on authenticated POST returns 400 and never ingests partial text
        {
            let mut s = TcpStream::connect(("127.0.0.1", srv2.active_port)).unwrap();
            let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
            s.write_all(
                b"POST /api/text?t=HotSwap_99 HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 100\r\n\r\npartial",
            )
            .unwrap();
            let _ = s.shutdown(std::net::Shutdown::Write);
            let mut resp = String::new();
            let _ = s.read_to_string(&mut resp);
            assert!(resp.starts_with("HTTP/1.1 400"), "expected 400, got {resp}");
        }

        // 6. POST /api/image rejects non-image garbage with 400, accepts valid PNG, and /api/img fetches by ID
        {
            let mut s = TcpStream::connect(("127.0.0.1", srv2.active_port)).unwrap();
            let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
            let junk = b"this is definitely not an image file payload";
            let req = format!(
                "POST /api/image?t=HotSwap_99 HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\n\r\n",
                junk.len()
            );
            s.write_all(req.as_bytes()).unwrap();
            s.write_all(junk).unwrap();
            let mut resp = String::new();
            let _ = s.read_to_string(&mut resp);
            assert!(resp.starts_with("HTTP/1.1 400"), "expected 400 for non-image, got {resp}");
        }
        {
            let png_stub: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x01\x00\x00\x00\x01";
            let mut s = TcpStream::connect(("127.0.0.1", srv2.active_port)).unwrap();
            let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
            let req = format!(
                "POST /api/image?t=HotSwap_99 HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\n\r\n",
                png_stub.len()
            );
            s.write_all(req.as_bytes()).unwrap();
            s.write_all(png_stub).unwrap();
            let mut resp = String::new();
            let _ = s.read_to_string(&mut resp);
            assert!(resp.starts_with("HTTP/1.1 200"), "expected 200 for PNG, got {resp}");
            let latest = db.get_recent_items("", "image", 5).unwrap();
            let img_id = latest.first().expect("ingested image").id;
            assert_eq!(
                http_get_status(srv2.active_port, &format!("/api/img?id={img_id}&t=HotSwap_99")),
                200
            );
        }
        srv2.stop();

        let _ = fs::remove_dir_all(&dir);
    }
}
