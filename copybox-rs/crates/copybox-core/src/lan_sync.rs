use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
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

        let mut tok_bytes = [0u8; 4];
        rand::thread_rng().fill_bytes(&mut tok_bytes);
        let session_token = hex::encode(tok_bytes);
        let node_id = Uuid::new_v4().simple().to_string()[..12].to_string();
        let running = Arc::new(AtomicBool::new(true));

        let r_http = running.clone();
        let db_http = db.clone();
        let tok_http = session_token.clone();
        let cb_http = on_event.clone();
        let http_thread = thread::spawn(move || {
            while r_http.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _addr)) => {
                        let db_c = db_http.clone();
                        let tok_c = tok_http.clone();
                        let cb_c = cb_http.clone();
                        thread::spawn(move || {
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
        let tok_udp = session_token.clone();
        let node_udp = node_id.clone();
        let cb_udp = on_event.clone();
        let udp_thread = thread::spawn(move || {
            if let Ok(sock) = UdpSocket::bind(("0.0.0.0", DEFAULT_UDP_PORT)) {
                let _ = sock.set_broadcast(true);
                let _ = sock.set_read_timeout(Some(Duration::from_millis(250)));
                let mut buf = vec![0u8; 65536];
                while r_udp.load(Ordering::Relaxed) {
                    if let Ok((n, _)) = sock.recv_from(&mut buf) {
                        if let Some((sender, text)) = try_decrypt_peer_packet(&buf[..n], &tok_udp) {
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
            node_id,
            http_thread: Some(http_thread),
            udp_thread: Some(udp_thread),
        })
    }

    pub fn pairing_url(&self) -> String {
        format!("http://{}:{}/?t={}", self.active_ip, self.active_port, self.session_token)
    }

    pub fn broadcast_text(&self, text: &str) {
        if !self.running.load(Ordering::Relaxed) || text.trim().is_empty() {
            return;
        }
        let pkt = encrypt_peer_packet(text, &self.session_token, &self.node_id);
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

    if content_length > 15 * 1024 * 1024 {
        write_http(&mut stream, "413 Payload Too Large", "text/plain; charset=utf-8", b"Payload Too Large");
        return;
    }

    let body_start = hdr_end + 4;
    let mut body = Vec::with_capacity(content_length);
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

    let (path, query) = match raw_url.find('?') {
        Some(idx) => (&raw_url[..idx], &raw_url[idx + 1..]),
        None => (raw_url, ""),
    };
    let qparams = parse_query(query);
    let provided_tok = qparams.get("t").map(String::as_str).unwrap_or("");
    if !constant_time_eq(provided_tok.as_bytes(), session_token.as_bytes()) {
        write_http(
            &mut stream,
            "403 Forbidden",
            "text/plain; charset=utf-8",
            b"403 Unauthorized Session Token. Please re-scan the QR code on CopyBox.",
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
                        let m = inspect_and_mask(&it.content);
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
                    if let Ok(items) = db.get_recent_items("", "all", 60) {
                        if let Some(it) = items.into_iter().find(|x| x.id == img_id && x.is_image()) {
                            if let Ok(bytes) = fs::read(&it.full_image_path) {
                                write_http(&mut stream, "200 OK", "image/png", &bytes);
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
                ingest_image(db, &body, "📱 手机相册快传", on_event);
                write_http(&mut stream, "200 OK", "application/json; charset=utf-8", br#"{"ok":true}"#);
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
        item_type: "Text".to_string(),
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
    source_label: &str,
    on_event: &Arc<dyn Fn(LanEvent) + Send + Sync>,
) {
    let storage_dir = db.storage_dir();
    let images_dir = storage_dir.join("images");
    let _ = fs::create_dir_all(&images_dir);

    let hash = sha256_hex(bytes);
    let rel_path = format!("images\\{hash}.png");
    let full_path = images_dir.join(format!("{hash}.png"));
    if !full_path.exists() {
        let _ = fs::write(&full_path, bytes);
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
    let _ = db.insert_item(&mut item);
    on_event(LanEvent::ImageReceived {
        item,
        full_path: full_path.to_string_lossy().into_owned(),
        bytes: bytes.to_vec(),
    });
    on_event(LanEvent::Status(format!("✓ 已收到来自【{source_label}】的图片")));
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
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store, no-cache\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(headers.as_bytes());
    if !body.is_empty() {
        let _ = stream.write_all(body);
    }
    let _ = stream.flush();
}

fn build_mobile_web_app_html(token: &str) -> String {
    format!(
        r#"<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1,maximum-scale=1,user-scalable=no">
<title>CopyBox v4.9.4 局域网双向快传</title>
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
#toast{{position:fixed;bottom:20px;left:50%;transform:translateX(-50%);background:#10b981;color:#fff;padding:8px 18px;border-radius:20px;font-size:13px;font-weight:600;display:none;}}
</style>
</head>
<body>
<div class="hdr">
  <div class="brand">CopyBox 局域网快传 <span class="badge">v4.9.4 离线直连</span></div>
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
function toast(msg){{ const t=document.getElementById('toast'); t.innerText=msg; t.style.display='block'; setTimeout(()=>t.style.display='none',2200); }}
async function sendText(){{
  const el=document.getElementById('txtInput'); const val=el.value.trim(); if(!val) return;
  const r=await fetch('/api/text?t='+TOKEN,{{method:'POST',body:val}});
  if(r.ok){{ el.value=''; toast('已秒传至电脑剪贴板'); loadItems(); }}
}}
async function sendImage(input){{
  const file=input.files[0]; if(!file) return;
  toast('正在直传图片...');
  const buf=await file.arrayBuffer();
  const r=await fetch('/api/image?t='+TOKEN,{{method:'POST',body:buf}});
  if(r.ok){{ input.value=''; toast('图片已直传至电脑'); loadItems(); }}
}}
function copyTxt(t){{
  if(navigator.clipboard){{ navigator.clipboard.writeText(t).then(()=>toast('已复制到手机剪贴板')); }}
  else{{ const ta=document.createElement('textarea'); ta.value=t; document.body.appendChild(ta); ta.select(); document.execCommand('copy'); document.body.removeChild(ta); toast('已复制'); }}
}}
async function loadItems(){{
  try{{
    const r=await fetch('/api/items?t='+TOKEN);
    const arr=await r.json();
    document.getElementById('cnt').innerText=arr.length+' 条';
    const box=document.getElementById('list'); box.innerHTML='';
    arr.forEach(it=>{{
      const d=document.createElement('div'); d.className='item';
      const top=document.createElement('div'); top.className='item-top';
      top.innerHTML='<span>'+it.type+' · '+it.time+'</span>';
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
loadItems(); setInterval(loadItems, 4000);
</script>
</body>
</html>"#
    )
}
