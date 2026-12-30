//! On-demand, single-scope LAN QR direct-transfer HTTP server for sharing an image or
//! whitelisted local file(s) from CopyBox to a phone on the same Wi-Fi network.
//!
//! Security & resource guarantees:
//! - Zero background port when idle: started only while the QR overlay is open and stopped
//!   immediately on close / `Drop`.
//! - Strictly scoped to ONE image or explicit in-memory file whitelist (`idx` lookup only —
//!   zero clipboard-history APIs, zero filesystem path parameters, impossible to traverse).
//! - 128-bit random session token checked in constant time on every route.
//! - Constant 64 KiB streaming buffer with HTTP `HEAD` and single-range `206 Partial Content`
//!   support so multi-GB videos and large PDFs never inflate memory usage.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rand::RngCore;

use crate::card_meta::format_file_size;
use crate::lan_crypto::constant_time_eq;

pub const DEFAULT_QUICK_SHARE_PORT: u16 = 28580;
pub const MAX_QUICK_SHARE_FILES: usize = 200;
const MAX_SHARE_PORT_OFFSET: u16 = 15;
const MAX_SHARE_WORKERS: usize = 8;
const STREAM_CHUNK_BYTES: usize = 64 * 1024;
const SECURITY_HEADERS: &str =
    "X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n";

struct WorkerSlotGuard(Arc<AtomicUsize>);
impl Drop for WorkerSlotGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

#[derive(Debug, Clone)]
pub struct SharedFileEntry {
    pub path: PathBuf,
    pub file_name: String,
    pub size: u64,
}

#[derive(Debug, Clone)]
pub enum QuickSharePayload {
    Image {
        path: PathBuf,
        display_name: String,
        size: u64,
        ocr_text: String,
    },
    Files {
        files: Vec<SharedFileEntry>,
        skipped_dirs: usize,
        missing_count: usize,
        truncated_count: usize,
    },
}

pub struct QuickShareServer {
    running: Arc<AtomicBool>,
    pub active_port: u16,
    pub active_ip: String,
    pub share_token: String,
    pub is_file_share: bool,
    http_thread: Option<JoinHandle<()>>,
}

impl QuickShareServer {
    pub fn start_image(
        lan_ip: String,
        path: PathBuf,
        display_name: String,
        ocr_text: String,
    ) -> std::io::Result<Self> {
        let meta = fs::metadata(&path)?;
        if !meta.is_file() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "image path is not a regular file",
            ));
        }
        let clean_name = {
            let t = display_name.trim();
            if t.is_empty() {
                path.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "image.png".to_string())
            } else {
                t.to_string()
            }
        };
        let payload = QuickSharePayload::Image {
            path,
            display_name: clean_name,
            size: meta.len(),
            ocr_text,
        };
        Self::start_with_payload(lan_ip, DEFAULT_QUICK_SHARE_PORT, payload)
    }

    pub fn start_files(
        lan_ip: String,
        files: Vec<SharedFileEntry>,
        skipped_dirs: usize,
        missing_count: usize,
        truncated_count: usize,
    ) -> std::io::Result<Self> {
        if files.is_empty() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "no shareable files",
            ));
        }
        let payload = QuickSharePayload::Files {
            files,
            skipped_dirs,
            missing_count,
            truncated_count,
        };
        Self::start_with_payload(lan_ip, DEFAULT_QUICK_SHARE_PORT, payload)
    }

    fn start_with_payload(
        lan_ip: String,
        preferred_port: u16,
        payload: QuickSharePayload,
    ) -> std::io::Result<Self> {
        let mut bound = None;
        let mut bound_port = 0u16;
        for port in preferred_port..=(preferred_port.saturating_add(MAX_SHARE_PORT_OFFSET)) {
            if let Ok(listener) = TcpListener::bind(("0.0.0.0", port)) {
                let _ = listener.set_nonblocking(true);
                bound = Some(listener);
                bound_port = port;
                break;
            }
        }
        let listener = bound.ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::AddrInUse,
                "No free port in 28580..28595",
            )
        })?;

        let mut tok_bytes = [0u8; 16];
        rand::thread_rng().fill_bytes(&mut tok_bytes);
        let share_token = hex::encode(tok_bytes);
        let is_file_share = matches!(payload, QuickSharePayload::Files { .. });
        let cached_html = Arc::new(build_share_page_html(&share_token, &payload));
        let running = Arc::new(AtomicBool::new(true));
        let r_flag = Arc::clone(&running);
        let tok_arc = Arc::new(share_token.clone());
        let payload_arc = Arc::new(payload);
        let active_workers = Arc::new(AtomicUsize::new(0));

        let http_thread = thread::spawn(move || {
            while r_flag.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let prev = active_workers.fetch_add(1, Ordering::AcqRel);
                        if prev >= MAX_SHARE_WORKERS {
                            active_workers.fetch_sub(1, Ordering::AcqRel);
                            let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
                            write_simple_http(
                                &mut stream,
                                "503 Service Unavailable",
                                "text/plain; charset=utf-8",
                                b"Too many concurrent downloads",
                                false,
                            );
                            continue;
                        }
                        let guard = WorkerSlotGuard(Arc::clone(&active_workers));
                        let tok_c = Arc::clone(&tok_arc);
                        let p_c = Arc::clone(&payload_arc);
                        let html_c = Arc::clone(&cached_html);
                        let run_c = Arc::clone(&r_flag);
                        thread::spawn(move || {
                            let _g = guard;
                            handle_client(stream, &tok_c, &p_c, &html_c, &run_c);
                        });
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(20));
                    }
                    Err(_) => {
                        if !r_flag.load(Ordering::Relaxed) {
                            break;
                        }
                        thread::sleep(Duration::from_millis(40));
                    }
                }
            }
        });

        Ok(Self {
            running,
            active_port: bound_port,
            active_ip: lan_ip,
            share_token,
            is_file_share,
            http_thread: Some(http_thread),
        })
    }

    pub fn share_url(&self) -> String {
        format!(
            "http://{}:{}/s/{}",
            self.active_ip, self.active_port, self.share_token
        )
    }

    pub fn stop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        if let Some(h) = self.http_thread.take() {
            let _ = h.join();
        }
    }
}

impl Drop for QuickShareServer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn handle_client(
    mut stream: TcpStream,
    expected_token: &str,
    payload: &QuickSharePayload,
    cached_html: &str,
    running: &AtomicBool,
) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));

    let mut raw = Vec::with_capacity(2048);
    let mut tmp = [0u8; 2048];
    let header_end = loop {
        if !running.load(Ordering::Relaxed) || raw.len() >= 16384 {
            return;
        }
        match stream.read(&mut tmp) {
            Ok(0) => return,
            Ok(n) => {
                raw.extend_from_slice(&tmp[..n]);
                if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                    break pos;
                }
            }
            Err(_) => return,
        }
    };

    let hdr_text = String::from_utf8_lossy(&raw[..header_end]);
    let mut lines = hdr_text.split("\r\n");
    let Some(req_line) = lines.next() else {
        return;
    };
    let mut req_parts = req_line.split_whitespace();
    let method = req_parts.next().unwrap_or("").to_ascii_uppercase();
    let raw_target = req_parts.next().unwrap_or("");
    let is_head = method == "HEAD";
    if method != "GET" && !is_head {
        write_simple_http(
            &mut stream,
            "405 Method Not Allowed",
            "text/plain; charset=utf-8",
            b"Method Not Allowed",
            is_head,
        );
        return;
    }

    let mut range_header: Option<String> = None;
    for ln in lines {
        if let Some((k, v)) = ln.split_once(':') {
            if k.trim().eq_ignore_ascii_case("range") {
                range_header = Some(v.trim().to_string());
            }
        }
    }

    let path = raw_target.split('?').next().unwrap_or("");
    let Some(after_s) = path.strip_prefix("/s/") else {
        write_simple_http(
            &mut stream,
            "404 Not Found",
            "text/plain; charset=utf-8",
            b"Not Found",
            is_head,
        );
        return;
    };
    let (req_tok, sub_path) = match after_s.find('/') {
        Some(idx) => (&after_s[..idx], &after_s[idx..]),
        None => (after_s, ""),
    };
    if !constant_time_eq(req_tok.as_bytes(), expected_token.as_bytes()) {
        write_simple_http(
            &mut stream,
            "403 Forbidden",
            "text/plain; charset=utf-8",
            b"403 Forbidden: invalid or expired share link.",
            is_head,
        );
        return;
    }

    match (payload, sub_path) {
        (_, "" | "/") => {
            write_simple_http(
                &mut stream,
                "200 OK",
                "text/html; charset=utf-8",
                cached_html.as_bytes(),
                is_head,
            );
        }
        (
            QuickSharePayload::Image {
                path: img_path,
                display_name,
                ..
            },
            "/raw",
        ) => {
            let mime = detect_file_mime(img_path, true);
            let dl_name = ensure_image_extension(display_name, img_path, mime);
            stream_file_response(
                &mut stream,
                img_path,
                &dl_name,
                mime,
                false,
                range_header.as_deref(),
                is_head,
                running,
            );
        }
        (
            QuickSharePayload::Image {
                path: img_path,
                display_name,
                ..
            },
            "/download",
        ) => {
            let mime = detect_file_mime(img_path, true);
            let dl_name = ensure_image_extension(display_name, img_path, mime);
            stream_file_response(
                &mut stream,
                img_path,
                &dl_name,
                mime,
                true,
                range_header.as_deref(),
                is_head,
                running,
            );
        }
        (QuickSharePayload::Files { files, .. }, sp) if sp.starts_with("/file/") => {
            let idx_str = &sp[6..];
            let Ok(idx) = idx_str.parse::<usize>() else {
                write_simple_http(
                    &mut stream,
                    "404 Not Found",
                    "text/plain; charset=utf-8",
                    b"Invalid file index",
                    is_head,
                );
                return;
            };
            let Some(entry) = files.get(idx) else {
                write_simple_http(
                    &mut stream,
                    "404 Not Found",
                    "text/plain; charset=utf-8",
                    b"File not found",
                    is_head,
                );
                return;
            };
            let mime = detect_file_mime(&entry.path, false);
            stream_file_response(
                &mut stream,
                &entry.path,
                &entry.file_name,
                mime,
                true,
                range_header.as_deref(),
                is_head,
                running,
            );
        }
        _ => {
            write_simple_http(
                &mut stream,
                "404 Not Found",
                "text/plain; charset=utf-8",
                b"Not Found",
                is_head,
            );
        }
    }
}

fn sanitize_display_filename(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || ch.is_control() {
            out.push('_');
        } else {
            out.push(ch);
        }
    }
    out.trim_matches(['.', ' ', '_']).to_string()
}

fn infer_image_ext(mime: &str, path: &Path) -> &'static str {
    if mime.starts_with("image/jpeg") {
        "jpg"
    } else if mime.starts_with("image/webp") {
        "webp"
    } else if mime.starts_with("image/gif") {
        "gif"
    } else if mime.starts_with("image/bmp") {
        "bmp"
    } else if mime.starts_with("image/png") {
        "png"
    } else {
        match path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str()
        {
            "jpg" | "jpeg" => "jpg",
            "webp" => "webp",
            "gif" => "gif",
            "bmp" => "bmp",
            _ => "png",
        }
    }
}

fn ensure_image_extension(display_name: &str, path: &Path, mime: &str) -> String {
    let base = display_name
        .trim()
        .trim_matches(|c| matches!(c, '[' | ']' | '"' | '\''));
    let lower = base.to_ascii_lowercase();
    if [".png", ".jpg", ".jpeg", ".webp", ".gif", ".bmp"]
        .iter()
        .any(|ext| lower.ends_with(ext))
    {
        let cleaned = sanitize_display_filename(base);
        if !cleaned.is_empty() {
            return cleaned;
        }
    }

    let ext = infer_image_ext(mime, path);
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let is_internal_hash = stem.len() >= 32 && stem.bytes().all(|b| b.is_ascii_hexdigit());
    if !is_internal_hash {
        if let Some(fname) = path.file_name().map(|n| n.to_string_lossy().into_owned()) {
            let cleaned = sanitize_display_filename(&fname);
            if !cleaned.is_empty() {
                return cleaned;
            }
        }
    }

    let friendly: String = sanitize_display_filename(base)
        .replace(' ', "_")
        .chars()
        .take(32)
        .collect();
    let friendly = friendly.trim_matches(['.', '_']);
    if friendly.is_empty() {
        format!("CopyBox_image.{ext}")
    } else {
        format!("{friendly}.{ext}")
    }
}

fn detect_file_mime(path: &Path, is_image_hint: bool) -> &'static str {
    let mut magic = [0u8; 16];
    if let Ok(mut f) = File::open(path) {
        let n = f.read(&mut magic).unwrap_or(0);
        let b = &magic[..n];
        if b.starts_with(b"\x89PNG\r\n\x1a\n") {
            return "image/png";
        }
        if b.len() >= 3 && b[0] == 0xFF && b[1] == 0xD8 && b[2] == 0xFF {
            return "image/jpeg";
        }
        if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
            return "image/gif";
        }
        if b.len() >= 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
            return "image/webp";
        }
        if b.starts_with(b"BM") {
            return "image/bmp";
        }
    }
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "pdf" => "application/pdf",
        "txt" | "log" | "md" => "text/plain; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "mp4" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "apk" => "application/vnd.android.package-archive",
        "zip" => "application/zip",
        "7z" => "application/x-7z-compressed",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        _ if is_image_hint => "image/png",
        _ => "application/octet-stream",
    }
}

fn encode_rfc5987(name: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(name.len());
    for &b in name.as_bytes() {
        if b.is_ascii_alphanumeric()
            || matches!(
                b,
                b'!' | b'#' | b'$' | b'&' | b'+' | b'-' | b'.' | b'^' | b'_' | b'`' | b'|' | b'~'
            )
        {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0F) as usize] as char);
        }
    }
    out
}

fn sanitize_ascii_fallback_filename(name: &str) -> String {
    let mut out = String::with_capacity(name.len().min(96));
    for ch in name.chars() {
        if ch.is_ascii_graphic() && !matches!(ch, '"' | '\\' | '/' | ':' | '*' | '?' | '<' | '>' | '|') {
            out.push(ch);
        } else if ch == ' ' {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches(['.', '_']);
    if trimmed.is_empty() {
        "download".to_string()
    } else {
        trimmed.to_string()
    }
}

enum ByteRangeParse {
    None,
    Valid(u64, u64), // inclusive start, inclusive end
    Unsatisfiable,
}

fn parse_single_byte_range(header: Option<&str>, total_len: u64) -> ByteRangeParse {
    let Some(raw) = header.map(str::trim) else {
        return ByteRangeParse::None;
    };
    let Some(spec) = raw
        .strip_prefix("bytes=")
        .or_else(|| raw.strip_prefix("BYTES="))
    else {
        return ByteRangeParse::None;
    };
    let spec = spec.trim();
    if spec.contains(',') {
        // Multi-range requests fall back gracefully to full 200 OK.
        return ByteRangeParse::None;
    }
    let Some((start_s, end_s)) = spec.split_once('-') else {
        return ByteRangeParse::None;
    };
    if total_len == 0 {
        return ByteRangeParse::Unsatisfiable;
    }
    let start_s = start_s.trim();
    let end_s = end_s.trim();
    if start_s.is_empty() {
        let Ok(suffix) = end_s.parse::<u64>() else {
            return ByteRangeParse::None;
        };
        if suffix == 0 {
            return ByteRangeParse::Unsatisfiable;
        }
        let take = suffix.min(total_len);
        return ByteRangeParse::Valid(total_len - take, total_len - 1);
    }
    let Ok(start) = start_s.parse::<u64>() else {
        return ByteRangeParse::None;
    };
    if start >= total_len {
        return ByteRangeParse::Unsatisfiable;
    }
    let end = if end_s.is_empty() {
        total_len - 1
    } else {
        match end_s.parse::<u64>() {
            Ok(e) => e.min(total_len - 1),
            Err(_) => return ByteRangeParse::None,
        }
    };
    if end < start {
        return ByteRangeParse::Unsatisfiable;
    }
    ByteRangeParse::Valid(start, end)
}

#[allow(clippy::too_many_arguments)]
fn stream_file_response(
    stream: &mut TcpStream,
    path: &Path,
    file_name: &str,
    mime: &str,
    attachment: bool,
    range_header: Option<&str>,
    is_head: bool,
    running: &AtomicBool,
) {
    let mut file = match File::open(path) {
        Ok(f) => f,
        Err(_) => {
            write_simple_http(
                stream,
                "404 Not Found",
                "text/plain; charset=utf-8",
                b"File no longer exists",
                is_head,
            );
            return;
        }
    };
    let Ok(meta) = file.metadata() else {
        write_simple_http(
            stream,
            "500 Internal Server Error",
            "text/plain; charset=utf-8",
            b"Metadata error",
            is_head,
        );
        return;
    };
    let total_len = meta.len();
    let disp_type = if attachment { "attachment" } else { "inline" };
    let ascii_name = sanitize_ascii_fallback_filename(file_name);
    let utf8_name = encode_rfc5987(file_name);
    let disp_hdr = format!(
        "Content-Disposition: {disp_type}; filename=\"{ascii_name}\"; filename*=UTF-8''{utf8_name}\r\n"
    );

    let (status_line, start, send_len, content_range_hdr) =
        match parse_single_byte_range(range_header, total_len) {
            ByteRangeParse::None => ("200 OK", 0u64, total_len, String::new()),
            ByteRangeParse::Valid(s, e) => match e.checked_sub(s).and_then(|d| d.checked_add(1)) {
                Some(len) => (
                    "206 Partial Content",
                    s,
                    len,
                    format!("Content-Range: bytes {s}-{e}/{total_len}\r\n"),
                ),
                None => {
                    let hdr = format!(
                        "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{total_len}\r\nContent-Length: 0\r\n{SECURITY_HEADERS}Connection: close\r\n\r\n"
                    );
                    let _ = stream.write_all(hdr.as_bytes());
                    let _ = stream.flush();
                    return;
                }
            },
            ByteRangeParse::Unsatisfiable => {
                let hdr = format!(
                    "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{total_len}\r\nContent-Length: 0\r\n{SECURITY_HEADERS}Connection: close\r\n\r\n"
                );
                let _ = stream.write_all(hdr.as_bytes());
                let _ = stream.flush();
                return;
            }
        };

    let headers = format!(
        "HTTP/1.1 {status_line}\r\nContent-Type: {mime}\r\nContent-Length: {send_len}\r\nAccept-Ranges: bytes\r\n{content_range_hdr}{disp_hdr}{SECURITY_HEADERS}Cache-Control: no-store, no-cache\r\nConnection: close\r\n\r\n"
    );
    if stream.write_all(headers.as_bytes()).is_err() {
        return;
    }
    if is_head || send_len == 0 {
        let _ = stream.flush();
        return;
    }
    if start > 0 && file.seek(SeekFrom::Start(start)).is_err() {
        return;
    }
    let mut buf = vec![0u8; STREAM_CHUNK_BYTES];
    let mut remaining = send_len;
    while remaining > 0 {
        if !running.load(Ordering::Relaxed) {
            return;
        }
        let want = (remaining as usize).min(buf.len());
        match file.read(&mut buf[..want]) {
            Ok(0) => break,
            Ok(n) => {
                if !running.load(Ordering::Relaxed) {
                    return;
                }
                if stream.write_all(&buf[..n]).is_err() {
                    return;
                }
                remaining -= n as u64;
            }
            Err(_) => return,
        }
    }
    let _ = stream.flush();
}

fn write_simple_http(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
    is_head: bool,
) {
    let hdr = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n{SECURITY_HEADERS}Cache-Control: no-store, no-cache\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(hdr.as_bytes());
    if !is_head && !body.is_empty() {
        let _ = stream.write_all(body);
    }
    let _ = stream.flush();
}

fn escape_html(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn build_share_page_html(token: &str, payload: &QuickSharePayload) -> String {
    let ver = env!("CARGO_PKG_VERSION");
    let body_html = match payload {
        QuickSharePayload::Image {
            display_name,
            size,
            ocr_text,
            ..
        } => {
            let name_esc = escape_html(display_name);
            let sz_str = format_file_size(*size);
            let ocr_block = if ocr_text.trim().is_empty() {
                String::new()
            } else {
                let ocr_esc = escape_html(ocr_text.trim());
                format!(
                    r#"<div class="card"><div class="title"><span>识别文字 (OCR)</span><button class="copy-btn" onclick="copyOcr()">复制文字</button></div><pre id="ocrText" class="ocr">{ocr_esc}</pre></div>"#
                )
            };
            format!(
                r#"<div class="card">
  <div class="title"><span>{name_esc}</span><span class="meta">{sz_str}</span></div>
  <div class="img-wrap"><img src="/s/{token}/raw" alt="{name_esc}"></div>
  <div class="hint">长按图片或点击下方按钮即可保存原图到手机相册</div>
  <a class="btn btn-pri" href="/s/{token}/download">保存原图 ({sz_str})</a>
</div>{ocr_block}"#
            )
        }
        QuickSharePayload::Files {
            files,
            skipped_dirs,
            missing_count,
            truncated_count,
        } => {
            let total_sz: u64 = files.iter().map(|f| f.size).sum();
            let total_str = format_file_size(total_sz);
            let mut rows = String::new();
            for (idx, f) in files.iter().enumerate() {
                let fname = escape_html(&f.file_name);
                let fsz = format_file_size(f.size);
                rows.push_str(&format!(
                    r#"<div class="file-row"><div class="file-info"><div class="file-name">{fname}</div><div class="meta">{fsz}</div></div><a class="btn-dl" href="/s/{token}/file/{idx}">下载</a></div>"#
                ));
            }
            let mut notices = Vec::new();
            if *skipped_dirs > 0 || *missing_count > 0 {
                notices.push(format!(
                    "已跳过 {skipped_dirs} 个文件夹、{missing_count} 个已失效路径（单次扫码仅下载有效文件）"
                ));
            }
            if *truncated_count > 0 {
                notices.push(format!(
                    "仅展示前 {} 个文件，另有 {truncated_count} 个未列出",
                    files.len()
                ));
            }
            let notice = if notices.is_empty() {
                String::new()
            } else {
                format!(r#"<div class="notice">提示：{}</div>"#, notices.join("；"))
            };
            format!(
                r#"<div class="card">
  <div class="title"><span>共 {} 个文件</span><span class="meta">{total_str}</span></div>
  {rows}
  {notice}
</div>"#,
                files.len()
            )
        }
    };

    format!(
        r#"<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1,maximum-scale=1">
<title>CopyBox v{ver} 扫码直传</title>
<style>
*{{box-sizing:border-box;margin:0;padding:0;-webkit-tap-highlight-color:transparent;}}
body{{background:#111114;color:#f4f4f5;font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,sans-serif;padding:16px;max-width:560px;margin:0 auto;}}
.hdr{{display:flex;align-items:center;justify-content:space-between;margin-bottom:14px;padding-bottom:10px;border-bottom:1px solid #27272e;}}
.brand{{font-weight:700;font-size:16px;}}
.badge{{background:rgba(59,130,246,.16);color:#60a5fa;font-size:11px;padding:2px 8px;border-radius:6px;}}
.card{{background:#18181c;border:1px solid #27272e;border-radius:12px;padding:14px;margin-bottom:14px;}}
.title{{display:flex;justify-content:space-between;align-items:center;gap:10px;font-size:13px;font-weight:600;color:#d4d4d8;margin-bottom:10px;word-break:break-all;}}
.meta{{font-size:11.5px;color:#8e8e96;white-space:nowrap;}}
.img-wrap{{background:#0d0d10;border:1px solid #27272e;border-radius:10px;overflow:hidden;text-align:center;padding:6px;margin-bottom:10px;}}
.img-wrap img{{max-width:100%;max-height:62vh;border-radius:6px;display:inline-block;}}
.hint{{font-size:12px;color:#8e8e96;text-align:center;margin-bottom:10px;}}
.btn{{display:block;width:100%;padding:11px 14px;border-radius:9px;text-align:center;text-decoration:none;font-weight:600;font-size:14px;}}
.btn-pri{{background:#3b82f6;color:#fff;}}
.file-row{{display:flex;align-items:center;justify-content:space-between;gap:10px;background:#111114;border:1px solid #27272e;border-radius:9px;padding:10px 12px;margin-bottom:8px;}}
.file-info{{min-width:0;flex:1;}}
.file-name{{font-size:13.5px;color:#f4f4f5;word-break:break-all;margin-bottom:2px;}}
.btn-dl{{flex-shrink:0;background:#3b82f6;color:#fff;text-decoration:none;padding:7px 14px;border-radius:7px;font-size:12.5px;font-weight:600;}}
.notice{{margin-top:8px;font-size:12px;color:#fbbf24;background:rgba(245,158,11,.1);border:1px solid rgba(245,158,11,.28);border-radius:8px;padding:8px 10px;}}
.ocr{{white-space:pre-wrap;word-break:break-all;font-family:inherit;font-size:13px;color:#e4e4e7;background:#111114;border:1px solid #27272e;border-radius:8px;padding:10px;max-height:240px;overflow:auto;}}
.copy-btn{{background:rgba(59,130,246,.16);color:#93c5fd;border:none;padding:4px 10px;border-radius:6px;font-size:11.5px;font-weight:600;cursor:pointer;}}
.foot{{text-align:center;font-size:11.5px;color:#71717a;margin-top:6px;}}
#toast{{position:fixed;bottom:20px;left:50%;transform:translateX(-50%);background:#10b981;color:#fff;padding:8px 16px;border-radius:18px;font-size:13px;font-weight:600;display:none;}}
</style>
</head>
<body>
<div class="hdr"><div class="brand">CopyBox 扫码直传</div><span class="badge">v{ver} 局域网安全单次分享</span></div>
{body_html}
<div class="foot">仅暴露当前分享项 · 电脑端关闭二维码窗口后此链接立即失效</div>
<div id="toast"></div>
<script>
function showToast(m){{var t=document.getElementById('toast');t.textContent=m;t.style.display='block';setTimeout(function(){{t.style.display='none';}},2200);}}
function copyOcr(){{
  var el=document.getElementById('ocrText'); if(!el) return;
  var txt=el.textContent||'';
  if(navigator.clipboard&&navigator.clipboard.writeText){{
    navigator.clipboard.writeText(txt).then(function(){{showToast('已复制识别文字');}}).catch(function(){{fallbackCopy(txt);}});
  }}else{{fallbackCopy(txt);}}
}}
function fallbackCopy(txt){{
  var ta=document.createElement('textarea'); ta.value=txt; document.body.appendChild(ta); ta.select();
  try{{document.execCommand('copy');showToast('已复制识别文字');}}catch(e){{showToast('请长按文字手动复制');}}
  document.body.removeChild(ta);
}}
</script>
</body>
</html>"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn http_raw(port: u16, method: &str, path: &str, extra_hdr: &str) -> (u16, String, Vec<u8>) {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
        let req = format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n{extra_hdr}Connection: close\r\n\r\n"
        );
        s.write_all(req.as_bytes()).unwrap();
        let mut raw = Vec::new();
        let _ = s.read_to_end(&mut raw);
        let hend = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap_or(raw.len());
        let hdr = String::from_utf8_lossy(&raw[..hend]).into_owned();
        let code = hdr
            .lines()
            .next()
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|c| c.parse::<u16>().ok())
            .unwrap_or(0);
        let body = if hend + 4 <= raw.len() {
            raw[hend + 4..].to_vec()
        } else {
            Vec::new()
        };
        (code, hdr, body)
    }

    #[test]
    fn test_quick_share_image_security_xss_and_download() {
        let dir = std::env::temp_dir().join(format!("cb_qs_img_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let img_path = dir.join("screenshot.png");
        let png_bytes: Vec<u8> = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR-TEST-IMAGE-BYTES".to_vec();
        fs::write(&img_path, &png_bytes).unwrap();

        let mut srv = QuickShareServer::start_image(
            "127.0.0.1".to_string(),
            img_path,
            "截图示例.png".to_string(),
            "<script>alert(1)</script> 识别文本".to_string(),
        )
        .unwrap();
        let tok = srv.share_token.clone();
        assert_eq!(tok.len(), 32);
        assert!(srv.share_url().contains(&format!("/s/{tok}")));

        let (c_html, h_html, b_html) = http_raw(srv.active_port, "GET", &format!("/s/{tok}"), "");
        assert_eq!(c_html, 200);
        assert!(h_html.contains("X-Content-Type-Options: nosniff"));
        assert!(h_html.contains("Referrer-Policy: no-referrer"));
        let html = String::from_utf8(b_html).unwrap();
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(!html.contains("<script>alert(1)</script>"));

        let (c_raw, h_raw, b_raw) = http_raw(srv.active_port, "GET", &format!("/s/{tok}/raw"), "");
        assert_eq!(c_raw, 200);
        assert!(h_raw.contains("Content-Type: image/png"));
        assert!(h_raw.contains("X-Content-Type-Options: nosniff"));
        assert!(h_raw.contains("Referrer-Policy: no-referrer"));
        assert_eq!(b_raw, png_bytes);

        let (c_dl, h_dl, b_dl) = http_raw(srv.active_port, "GET", &format!("/s/{tok}/download"), "");
        assert_eq!(c_dl, 200);
        assert!(h_dl.contains("Content-Disposition: attachment;"));
        assert!(h_dl.contains("filename*=UTF-8''%E6%88%AA%E5%9B%BE%E7%A4%BA%E4%BE%8B.png"));
        assert!(h_dl.contains("X-Content-Type-Options: nosniff"));
        assert!(h_dl.contains("Referrer-Policy: no-referrer"));
        assert_eq!(b_dl, png_bytes);

        // Wrong token -> 403; global clipboard route -> 404 (both carry security headers)
        let (c403, h403, _) = http_raw(srv.active_port, "GET", "/s/deadbeef/raw", "");
        assert_eq!(c403, 403);
        assert!(h403.contains("X-Content-Type-Options: nosniff"));
        assert!(h403.contains("Referrer-Policy: no-referrer"));
        let (c404, h404, _) = http_raw(srv.active_port, "GET", "/api/items", "");
        assert_eq!(c404, 404);
        assert!(h404.contains("X-Content-Type-Options: nosniff"));
        assert!(h404.contains("Referrer-Policy: no-referrer"));

        let port = srv.active_port;
        srv.stop();
        assert!(TcpStream::connect(("127.0.0.1", port)).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_quick_share_files_head_range_and_bounds() {
        let dir = std::env::temp_dir().join(format!("cb_qs_file_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let f_path = dir.join("项目报告 v2.pdf");
        let content: Vec<u8> = (0u8..=255).cycle().take(128 * 1024 + 17).collect();
        fs::write(&f_path, &content).unwrap();

        let entries = vec![SharedFileEntry {
            path: f_path,
            file_name: "项目报告 v2.pdf".to_string(),
            size: content.len() as u64,
        }];
        let mut srv =
            QuickShareServer::start_files("127.0.0.1".to_string(), entries, 1, 0, 5).unwrap();
        let tok = srv.share_token.clone();

        let (c_page, h_page, b_page) = http_raw(srv.active_port, "GET", &format!("/s/{tok}"), "");
        assert_eq!(c_page, 200);
        assert!(h_page.contains("X-Content-Type-Options: nosniff"));
        assert!(h_page.contains("Referrer-Policy: no-referrer"));
        let page = String::from_utf8(b_page).unwrap();
        assert!(page.contains("项目报告 v2.pdf"));
        assert!(page.contains("已跳过 1 个文件夹"));
        assert!(page.contains("仅展示前 1 个文件，另有 5 个未列出"));

        let (c_head, h_head, b_head) = http_raw(srv.active_port, "HEAD", &format!("/s/{tok}/file/0"), "");
        assert_eq!(c_head, 200);
        assert!(h_head.contains(&format!("Content-Length: {}", content.len())));
        assert!(h_head.contains("Accept-Ranges: bytes"));
        assert!(h_head.contains("X-Content-Type-Options: nosniff"));
        assert!(b_head.is_empty());

        let (c_rng, h_rng, b_rng) = http_raw(
            srv.active_port,
            "GET",
            &format!("/s/{tok}/file/0"),
            "Range: bytes=10-29\r\n",
        );
        assert_eq!(c_rng, 206);
        assert!(h_rng.contains(&format!("Content-Range: bytes 10-29/{}", content.len())));
        assert!(h_rng.contains("X-Content-Type-Options: nosniff"));
        assert_eq!(b_rng, &content[10..=29]);

        let (c_full, h_full, b_full) = http_raw(srv.active_port, "GET", &format!("/s/{tok}/file/0"), "");
        assert_eq!(c_full, 200);
        assert!(h_full.contains("filename*=UTF-8''%E9%A1%B9%E7%9B%AE%E6%8A%A5%E5%91%8A%20v2.pdf"));
        assert!(h_full.contains("X-Content-Type-Options: nosniff"));
        assert!(h_full.contains("Referrer-Policy: no-referrer"));
        assert_eq!(b_full, content);

        assert_eq!(http_raw(srv.active_port, "GET", &format!("/s/{tok}/file/99"), "").0, 404);
        assert_eq!(http_raw(srv.active_port, "GET", "/s/badtok/file/0", "").0, 403);
        srv.stop();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_quick_share_empty_file_friendly_name_and_stop_abort() {
        let dir = std::env::temp_dir().join(format!("cb_qs_extra_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        // 1. Empty (0-byte) file: 200 OK with Content-Length: 0, Range 0-0 -> 416 with security headers
        let empty_path = dir.join("empty.txt");
        fs::write(&empty_path, b"").unwrap();
        let entries = vec![SharedFileEntry {
            path: empty_path.clone(),
            file_name: "empty.txt".to_string(),
            size: 0,
        }];
        let mut srv =
            QuickShareServer::start_files("127.0.0.1".to_string(), entries, 0, 0, 0).unwrap();
        let tok = srv.share_token.clone();
        let (c_ok, h_ok, b_ok) = http_raw(srv.active_port, "GET", &format!("/s/{tok}/file/0"), "");
        assert_eq!(c_ok, 200);
        assert!(h_ok.contains("Content-Length: 0"));
        assert!(h_ok.contains("X-Content-Type-Options: nosniff"));
        assert!(b_ok.is_empty());

        let (c_416, h_416, _) = http_raw(
            srv.active_port,
            "GET",
            &format!("/s/{tok}/file/0"),
            "Range: bytes=0-0\r\n",
        );
        assert_eq!(c_416, 416);
        assert!(h_416.contains("Content-Range: bytes */0"));
        assert!(h_416.contains("X-Content-Type-Options: nosniff"));
        assert!(h_416.contains("Referrer-Policy: no-referrer"));
        srv.stop();

        // 2. Friendly download name for internal 64-hex cached images (never leak hash string)
        let hash_name = "a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90.png";
        let hash_path = dir.join(hash_name);
        let friendly = ensure_image_extension("[图片] 1920x1080", &hash_path, "image/png");
        assert!(!friendly.contains("a1b2c3d4e5f60718"), "must not expose internal hash: {friendly}");
        assert!(friendly.ends_with(".png"), "expected .png extension: {friendly}");
        assert!(friendly.contains("1920x1080"), "expected readable label: {friendly}");

        let fallback = ensure_image_extension("", &hash_path, "image/jpeg");
        assert_eq!(fallback, "CopyBox_image.jpg");

        let user_path = dir.join("my_photo.jpg");
        assert_eq!(
            ensure_image_extension("[图片] 800x600", &user_path, "image/jpeg"),
            "my_photo.jpg"
        );

        // 3. stream_file_response aborts immediately when running == false
        let big_path = dir.join("big.bin");
        let big_data = vec![0xABu8; 4 * 1024 * 1024];
        fs::write(&big_path, &big_data).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let running_false = AtomicBool::new(false);
        let big_clone = big_path.clone();
        let writer = thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            stream_file_response(
                &mut s,
                &big_clone,
                "big.bin",
                "application/octet-stream",
                true,
                None,
                false,
                &running_false,
            );
        });
        let mut client = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let _ = client.set_read_timeout(Some(Duration::from_secs(2)));
        let mut recv = Vec::new();
        let _ = client.read_to_end(&mut recv);
        writer.join().unwrap();
        let hend = recv.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let body = &recv[hend + 4..];
        assert!(body.is_empty(), "expected immediate abort with 0 body bytes, got {}", body.len());

        let _ = fs::remove_dir_all(&dir);
    }
}
