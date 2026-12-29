use std::collections::HashMap;
use std::io::{Cursor, Read, Write};
use std::os::fd::{AsFd, FromRawFd, OwnedFd};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use copybox_core::card_meta::{classify_text_item_type, extract_existing_local_file_paths};
use copybox_core::lan_crypto::sha256_hex;
use copybox_core::models::{
    now_iso_string, AppSettings, ClipboardItem, RichFormatPayload, RICH_FORMAT_NAME_HTML,
    RICH_FORMAT_NAME_RTF, RICH_FMT_HTML, RICH_FMT_RTF,
};
use copybox_platform::clipboard::{
    ClipboardCaptureResult, ClipboardGuard, MAX_CAPTURE_TEXT_BYTES,
};
use copybox_platform::traits::ClipboardBackend;
use image::ImageReader;
use wayland_client::protocol::{wl_registry, wl_seat};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
use wayland_protocols_wlr::data_control::v1::client::{
    zwlr_data_control_device_v1, zwlr_data_control_manager_v1, zwlr_data_control_offer_v1,
    zwlr_data_control_source_v1,
};

use crate::util::{format_uri_list, parse_uri_list};

const MAX_CLIPBOARD_IMAGE_PIXELS: u64 = 36_000_000;
const MAX_IMAGE_READ_BYTES: usize = 32 * 1024 * 1024;

#[derive(Default, Clone)]
struct WaylandPayload {
    text: Option<String>,
    rich: Vec<RichFormatPayload>,
    image_png: Option<Vec<u8>>,
    uri_paths: Vec<String>,
}

impl WaylandPayload {
    fn is_empty(&self) -> bool {
        self.text.is_none()
            && self.rich.is_empty()
            && self.image_png.is_none()
            && self.uri_paths.is_empty()
    }

    fn offered_mimes(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.text.is_some() {
            out.push("text/plain;charset=utf-8");
            out.push("text/plain");
            out.push("UTF8_STRING");
        }
        for r in &self.rich {
            if r.format_name.eq_ignore_ascii_case(RICH_FORMAT_NAME_HTML) {
                out.push("text/html");
            } else if r.format_name.eq_ignore_ascii_case(RICH_FORMAT_NAME_RTF) {
                out.push("text/rtf");
            }
        }
        if self.image_png.is_some() {
            out.push("image/png");
        }
        if !self.uri_paths.is_empty() {
            out.push("text/uri-list");
            out.push("x-special/gnome-copied-files");
        }
        out
    }

    fn bytes_for_mime(&self, mime: &str) -> Option<Vec<u8>> {
        match mime {
            "text/plain;charset=utf-8" | "text/plain" | "UTF8_STRING" => {
                self.text.as_ref().map(|s| s.as_bytes().to_vec())
            }
            "text/html" => self
                .rich
                .iter()
                .find(|r| r.format_name.eq_ignore_ascii_case(RICH_FORMAT_NAME_HTML))
                .map(|r| r.raw_bytes.clone()),
            "text/rtf" => self
                .rich
                .iter()
                .find(|r| r.format_name.eq_ignore_ascii_case(RICH_FORMAT_NAME_RTF))
                .map(|r| r.raw_bytes.clone()),
            "image/png" => self.image_png.clone(),
            "text/uri-list" => {
                if self.uri_paths.is_empty() {
                    None
                } else {
                    Some(format_uri_list(&self.uri_paths).into_bytes())
                }
            }
            "x-special/gnome-copied-files" => {
                if self.uri_paths.is_empty() {
                    None
                } else {
                    Some(format!("copy\n{}", format_uri_list(&self.uri_paths)).into_bytes())
                }
            }
            _ => None,
        }
    }
}

enum ServiceCmd {
    SetPayload(WaylandPayload),
    ClearSelection,
    ReadMime {
        mime: String,
        max_bytes: usize,
        reply: mpsc::Sender<Option<Vec<u8>>>,
    },
    ListMimes {
        reply: mpsc::Sender<Vec<String>>,
    },
}

struct DataControlState {
    seat: Option<wl_seat::WlSeat>,
    manager: Option<zwlr_data_control_manager_v1::ZwlrDataControlManagerV1>,
    current_offer: Option<zwlr_data_control_offer_v1::ZwlrDataControlOfferV1>,
    current_mimes: Vec<String>,
    pending_mimes: HashMap<zwlr_data_control_offer_v1::ZwlrDataControlOfferV1, Vec<String>>,
    active_source: Option<zwlr_data_control_source_v1::ZwlrDataControlSourceV1>,
    owned_payload: WaylandPayload,
    on_change: Arc<dyn Fn() + Send + Sync>,
}

delegate_noop!(DataControlState: ignore wl_seat::WlSeat);
delegate_noop!(DataControlState: ignore zwlr_data_control_manager_v1::ZwlrDataControlManagerV1);

impl Dispatch<wl_registry::WlRegistry, ()> for DataControlState {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            match interface.as_str() {
                "wl_seat" if state.seat.is_none() => {
                    state.seat =
                        Some(registry.bind::<wl_seat::WlSeat, _, _>(name, version.min(2), qh, ()));
                }
                "zwlr_data_control_manager_v1" if state.manager.is_none() => {
                    state.manager = Some(
                        registry.bind::<zwlr_data_control_manager_v1::ZwlrDataControlManagerV1, _, _>(
                            name,
                            version.min(2),
                            qh,
                            (),
                        ),
                    );
                }
                _ => {}
            }
        }
    }
}

impl Dispatch<zwlr_data_control_device_v1::ZwlrDataControlDeviceV1, ()> for DataControlState {
    fn event(
        state: &mut Self,
        _: &zwlr_data_control_device_v1::ZwlrDataControlDeviceV1,
        event: zwlr_data_control_device_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_data_control_device_v1::Event::DataOffer { id } => {
                state.pending_mimes.insert(id, Vec::new());
            }
            zwlr_data_control_device_v1::Event::Selection { id } => {
                if let Some(old) = state.current_offer.take() {
                    old.destroy();
                }
                state.current_mimes.clear();
                if let Some(offer) = id {
                    let mimes = state.pending_mimes.remove(&offer).unwrap_or_default();
                    state.current_mimes = mimes;
                    state.current_offer = Some(offer);
                    (state.on_change)();
                }
            }
            zwlr_data_control_device_v1::Event::PrimarySelection { id } => {
                // Clean up primary-selection offers immediately so v2 data_control never leaks!
                if let Some(offer) = id {
                    state.pending_mimes.remove(&offer);
                    offer.destroy();
                }
            }
            zwlr_data_control_device_v1::Event::Finished => {
                if let Some(old) = state.current_offer.take() {
                    old.destroy();
                }
                for (offer, _) in state.pending_mimes.drain() {
                    offer.destroy();
                }
                state.current_mimes.clear();
                state.active_source = None;
            }
            _ => {}
        }
    }
}

impl Dispatch<zwlr_data_control_offer_v1::ZwlrDataControlOfferV1, ()> for DataControlState {
    fn event(
        state: &mut Self,
        offer: &zwlr_data_control_offer_v1::ZwlrDataControlOfferV1,
        event: zwlr_data_control_offer_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwlr_data_control_offer_v1::Event::Offer { mime_type } = event {
            state.pending_mimes.entry(offer.clone()).or_default().push(mime_type);
        }
    }
}

impl Dispatch<zwlr_data_control_source_v1::ZwlrDataControlSourceV1, ()> for DataControlState {
    fn event(
        state: &mut Self,
        source: &zwlr_data_control_source_v1::ZwlrDataControlSourceV1,
        event: zwlr_data_control_source_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_data_control_source_v1::Event::Send { mime_type, fd } => {
                if let Some(bytes) = state.owned_payload.bytes_for_mime(&mime_type) {
                    let _ = std::thread::Builder::new()
                        .name("copybox-wl-clip-send".to_string())
                        .spawn(move || {
                            let raw = std::os::fd::AsRawFd::as_raw_fd(&fd);
                            unsafe {
                                let flags = libc::fcntl(raw, libc::F_GETFL);
                                if flags >= 0 {
                                    let _ = libc::fcntl(raw, libc::F_SETFL, flags | libc::O_NONBLOCK);
                                }
                            }
                            let mut file: std::fs::File = fd.into();
                            let deadline = Instant::now() + Duration::from_secs(3);
                            let mut off = 0usize;
                            while off < bytes.len() && Instant::now() < deadline {
                                match file.write(&bytes[off..]) {
                                    Ok(0) => break,
                                    Ok(n) => off += n,
                                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                                        let mut pfd = libc::pollfd {
                                            fd: raw,
                                            events: libc::POLLOUT,
                                            revents: 0,
                                        };
                                        unsafe {
                                            let _ = libc::poll(&mut pfd, 1, 200);
                                        }
                                        if (pfd.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL)) != 0 {
                                            break;
                                        }
                                    }
                                    Err(_) => break,
                                }
                            }
                        });
                }
            }
            zwlr_data_control_source_v1::Event::Cancelled => {
                if state.active_source.as_ref() == Some(source) {
                    state.active_source = None;
                    state.owned_payload = WaylandPayload::default();
                }
                source.destroy();
            }
            _ => {}
        }
    }
}

fn read_fd_limited(read_fd: OwnedFd, max_bytes: usize, timeout: Duration) -> Option<Vec<u8>> {
    let mut file: std::fs::File = read_fd.into();
    let raw = std::os::fd::AsRawFd::as_raw_fd(&file);
    unsafe {
        let flags = libc::fcntl(raw, libc::F_GETFL);
        if flags >= 0 {
            let _ = libc::fcntl(raw, libc::F_SETFL, flags | libc::O_NONBLOCK);
        }
    }
    let deadline = Instant::now() + timeout;
    let mut out = Vec::new();
    let mut chunk = [0u8; 16384];
    loop {
        match file.read(&mut chunk) {
            Ok(0) => return Some(out),
            Ok(n) => {
                if out.len().saturating_add(n) > max_bytes {
                    return None;
                }
                out.extend_from_slice(&chunk[..n]);
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if Instant::now() >= deadline {
                    return None;
                }
                let mut pfd = libc::pollfd {
                    fd: raw,
                    events: libc::POLLIN,
                    revents: 0,
                };
                unsafe {
                    let _ = libc::poll(&mut pfd, 1, 100);
                }
            }
            Err(_) => return None,
        }
    }
}

fn create_pipe_pair() -> Option<(OwnedFd, OwnedFd)> {
    let mut fds = [0i32; 2];
    let rc = unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) };
    if rc != 0 {
        return None;
    }
    unsafe { Some((OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1]))) }
}

/// Pure-Rust Wayland background clipboard service via `zwlr_data_control_manager_v1`.
/// Gracefully reports `is_available() == false` on compositors without data-control (e.g. GNOME).
pub struct WaylandClipboardService {
    available: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    cmd_tx: mpsc::Sender<ServiceCmd>,
    worker: Option<JoinHandle<()>>,
}

impl WaylandClipboardService {
    pub fn start(on_change: impl Fn() + Send + Sync + 'static) -> Self {
        let available = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel();

        let avail_bg = Arc::clone(&available);
        let stop_bg = Arc::clone(&stop);
        let cb: Arc<dyn Fn() + Send + Sync> = Arc::new(on_change);

        let worker = std::thread::Builder::new()
            .name("copybox-wl-data-ctrl".to_string())
            .spawn(move || {
                run_data_control_loop(avail_bg, stop_bg, cmd_rx, ready_tx, cb);
            })
            .ok();

        let _ = ready_rx.recv_timeout(Duration::from_millis(600));

        Self {
            available,
            stop,
            cmd_tx,
            worker,
        }
    }

    pub fn is_available(&self) -> bool {
        self.available.load(Ordering::Relaxed)
    }

    fn publish(&self, payload: WaylandPayload) {
        let _ = self.cmd_tx.send(ServiceCmd::SetPayload(payload));
    }

    pub fn clear(&self) {
        let _ = self.cmd_tx.send(ServiceCmd::ClearSelection);
    }

    fn list_mimes(&self) -> Vec<String> {
        let (tx, rx) = mpsc::channel();
        if self.cmd_tx.send(ServiceCmd::ListMimes { reply: tx }).is_err() {
            return Vec::new();
        }
        rx.recv_timeout(Duration::from_millis(400)).unwrap_or_default()
    }

    fn read_mime(&self, mime: &str, max_bytes: usize) -> Option<Vec<u8>> {
        let (tx, rx) = mpsc::channel();
        if self
            .cmd_tx
            .send(ServiceCmd::ReadMime {
                mime: mime.to_string(),
                max_bytes,
                reply: tx,
            })
            .is_err()
        {
            return None;
        }
        rx.recv_timeout(Duration::from_millis(1800)).ok().flatten()
    }
}

impl Drop for WaylandClipboardService {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.worker.take() {
            let _ = h.join();
        }
    }
}

fn run_data_control_loop(
    available: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    cmd_rx: mpsc::Receiver<ServiceCmd>,
    ready_tx: mpsc::Sender<()>,
    on_change: Arc<dyn Fn() + Send + Sync>,
) {
    let Ok(conn) = Connection::connect_to_env() else {
        let _ = ready_tx.send(());
        return;
    };
    let mut eq = conn.new_event_queue();
    let qh = eq.handle();

    let mut state = DataControlState {
        seat: None,
        manager: None,
        current_offer: None,
        current_mimes: Vec::new(),
        pending_mimes: HashMap::new(),
        active_source: None,
        owned_payload: WaylandPayload::default(),
        on_change,
    };

    let _registry = conn.display().get_registry(&qh, ());
    if eq.roundtrip(&mut state).is_err() {
        let _ = ready_tx.send(());
        return;
    }

    let (Some(manager), Some(seat)) = (state.manager.clone(), state.seat.clone()) else {
        let _ = ready_tx.send(());
        return;
    };
    let device = manager.get_data_device(&seat, &qh, ());
    let _ = eq.roundtrip(&mut state);
    available.store(true, Ordering::SeqCst);
    let _ = ready_tx.send(());

    while !stop.load(Ordering::Relaxed) {
        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                ServiceCmd::SetPayload(payload) => {
                    if let Some(old) = state.active_source.take() {
                        old.destroy();
                    }
                    state.owned_payload = payload;
                    if state.owned_payload.is_empty() {
                        device.set_selection(None);
                    } else {
                        let source = manager.create_data_source(&qh, ());
                        for mime in state.owned_payload.offered_mimes() {
                            source.offer(mime.to_string());
                        }
                        device.set_selection(Some(&source));
                        state.active_source = Some(source);
                    }
                    let _ = conn.flush();
                }
                ServiceCmd::ClearSelection => {
                    if let Some(old) = state.active_source.take() {
                        old.destroy();
                    }
                    state.owned_payload = WaylandPayload::default();
                    device.set_selection(None);
                    let _ = conn.flush();
                }
                ServiceCmd::ListMimes { reply } => {
                    let _ = reply.send(state.current_mimes.clone());
                }
                ServiceCmd::ReadMime {
                    mime,
                    max_bytes,
                    reply,
                } => {
                    let Some(ref offer) = state.current_offer else {
                        let _ = reply.send(None);
                        continue;
                    };
                    let Some((read_fd, write_fd)) = create_pipe_pair() else {
                        let _ = reply.send(None);
                        continue;
                    };
                    offer.receive(mime, write_fd.as_fd());
                    let _ = conn.flush();
                    // Close the write end immediately in the requestor process so EOF arrives cleanly!
                    drop(write_fd);
                    let _ = std::thread::Builder::new()
                        .name("copybox-wl-clip-read".to_string())
                        .spawn(move || {
                            let data = read_fd_limited(read_fd, max_bytes, Duration::from_millis(1200));
                            let _ = reply.send(data);
                        });
                }
            }
        }

        if eq.flush().is_err() {
            break;
        }
        if let Some(guard) = conn.prepare_read() {
            let mut pfd = libc::pollfd {
                fd: std::os::fd::AsRawFd::as_raw_fd(&std::os::fd::AsFd::as_fd(&conn)),
                events: libc::POLLIN,
                revents: 0,
            };
            unsafe {
                let _ = libc::poll(&mut pfd, 1, 25);
            }
            if (pfd.revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL)) != 0 {
                break;
            }
            if (pfd.revents & libc::POLLIN) != 0 {
                if let Err(wayland_client::backend::WaylandError::Io(e)) = guard.read() {
                    if e.kind() != std::io::ErrorKind::WouldBlock {
                        break;
                    }
                }
            }
        }
        if eq.dispatch_pending(&mut state).is_err() {
            break;
        }
    }

    available.store(false, Ordering::SeqCst);
    for (offer, _) in state.pending_mimes.drain() {
        offer.destroy();
    }
    if let Some(old) = state.active_source.take() {
        old.destroy();
    }
    if let Some(old) = state.current_offer.take() {
        old.destroy();
    }
    device.destroy();
    let _ = conn.flush();
}

fn save_captured_image(
    raw_bytes: &[u8],
    images_dir: &Path,
    guard: &ClipboardGuard,
) -> Option<(i32, i32, String, String)> {
    let reader = ImageReader::new(Cursor::new(raw_bytes))
        .with_guessed_format()
        .ok()?;
    let dims = reader.into_dimensions().ok()?;
    let (w, h) = (dims.0, dims.1);
    if w == 0 || h == 0 || (w as u64).saturating_mul(h as u64) > MAX_CLIPBOARD_IMAGE_PIXELS {
        return None;
    }
    if guard.matches_recent_internal_image(w as i32, h as i32) {
        return None;
    }
    let img = image::load_from_memory(raw_bytes).ok()?;
    let rgba = img.to_rgba8();
    let mut png_bytes = Vec::new();
    {
        let mut cursor = Cursor::new(&mut png_bytes);
        image::DynamicImage::ImageRgba8(rgba)
            .write_to(&mut cursor, image::ImageFormat::Png)
            .ok()?;
    }
    let hash = sha256_hex(&png_bytes);
    let _ = std::fs::create_dir_all(images_dir);
    let short = &hash[..16.min(hash.len())];
    let file_path = images_dir.join(format!("img_{short}.png"));
    if !file_path.exists() {
        std::fs::write(&file_path, &png_bytes).ok()?;
    }
    Some((
        w as i32,
        h as i32,
        file_path.to_string_lossy().into_owned(),
        hash,
    ))
}

pub struct WaylandClipboardBackend {
    service: Arc<WaylandClipboardService>,
    guard: Arc<ClipboardGuard>,
}

impl WaylandClipboardBackend {
    pub fn new(service: Arc<WaylandClipboardService>, guard: Arc<ClipboardGuard>) -> Self {
        Self { service, guard }
    }
}

impl ClipboardBackend for WaylandClipboardBackend {
    fn get_text(&self) -> Option<String> {
        let mimes = self.service.list_mimes();
        let target = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"]
            .into_iter()
            .find(|m| mimes.iter().any(|x| x == m))?;
        let raw = self.service.read_mime(target, MAX_CAPTURE_TEXT_BYTES)?;
        let s = String::from_utf8_lossy(&raw).into_owned();
        if s.is_empty() { None } else { Some(s) }
    }

    fn set_text(&self, text: &str) -> bool {
        if !self.service.is_available() {
            return false;
        }
        self.guard.suppress_internal(450);
        self.service.publish(WaylandPayload {
            text: Some(text.to_string()),
            ..Default::default()
        });
        true
    }

    fn set_text_with_rich_formats(&self, text: &str, rich: &[RichFormatPayload]) -> bool {
        if !self.service.is_available() {
            return false;
        }
        self.guard.suppress_internal(450);
        self.service.publish(WaylandPayload {
            text: Some(text.to_string()),
            rich: rich.to_vec(),
            ..Default::default()
        });
        true
    }

    fn set_file_drop(&self, paths: &[String]) -> bool {
        if !self.service.is_available() {
            return false;
        }
        self.guard.suppress_internal(450);
        self.service.publish(WaylandPayload {
            uri_paths: paths.to_vec(),
            ..Default::default()
        });
        true
    }

    fn set_file_drop_and_text(&self, paths: &[String], text: &str) -> bool {
        if !self.service.is_available() {
            return false;
        }
        self.guard.suppress_internal(450);
        self.service.publish(WaylandPayload {
            text: Some(text.to_string()),
            uri_paths: paths.to_vec(),
            ..Default::default()
        });
        true
    }

    fn set_image_file(&self, path: &Path) -> Option<(i32, i32)> {
        if !self.service.is_available() {
            return None;
        }
        let meta = std::fs::metadata(path).ok()?;
        if meta.len() == 0 || meta.len() > 32 * 1024 * 1024 {
            return None;
        }
        let bytes = std::fs::read(path).ok()?;
        let reader = image::ImageReader::new(Cursor::new(&bytes))
            .with_guessed_format()
            .ok()?;
        let (uw, uh) = reader.into_dimensions().ok()?;
        if uw == 0 || uh == 0 || (uw as u64) * (uh as u64) > 36_000_000 {
            return None;
        }
        let (w, h) = (uw as i32, uh as i32);
        let is_png = bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]);
        let png_bytes = if is_png {
            bytes
        } else {
            let img = image::load_from_memory(&bytes).ok()?;
            let mut out = Vec::new();
            let mut cur = Cursor::new(&mut out);
            img.write_to(&mut cur, image::ImageFormat::Png).ok()?;
            out
        };
        self.guard.notify_internal_image(w, h, 700);
        self.service.publish(WaylandPayload {
            image_png: Some(png_bytes),
            ..Default::default()
        });
        Some((w, h))
    }

    fn clear(&self) -> bool {
        if !self.service.is_available() {
            return false;
        }
        self.guard.suppress_internal(450);
        self.service.clear();
        true
    }

    fn capture_current(
        &self,
        settings: &AppSettings,
        images_dir: &Path,
    ) -> ClipboardCaptureResult {
        if !self.service.is_available()
            || self.guard.is_paused.load(Ordering::Relaxed)
            || self.guard.is_suppressed()
        {
            return ClipboardCaptureResult::None;
        }

        let mimes = self.service.list_mimes();
        if mimes.is_empty() {
            return ClipboardCaptureResult::None;
        }

        // 1. Files (`text/uri-list`)
        if mimes.iter().any(|m| m == "text/uri-list") {
            if let Some(raw) = self.service.read_mime("text/uri-list", 512 * 1024) {
                let text = String::from_utf8_lossy(&raw);
                let paths = parse_uri_list(&text);
                if let Some(existing) =
                    extract_existing_local_file_paths(&paths.join("\n")).filter(|v| !v.is_empty())
                {
                    let content = existing.join("\n");
                    let first_name = Path::new(&existing[0])
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or(&existing[0]);
                    let summary = if existing.len() == 1 {
                        format!("[文件] {first_name}")
                    } else {
                        format!("[文件列表] {first_name} 等 {} 项", existing.len())
                    };
                    let mut item = ClipboardItem::default();
                    item.item_type = "File".to_string();
                    item.content = content.clone();
                    item.summary = summary;
                    item.source_app = "Wayland".to_string();
                    item.created_at = now_iso_string();
                    item.char_count = content.chars().count() as i64;
                    item.sha256 = sha256_hex(content.as_bytes());
                    return ClipboardCaptureResult::Captured(item);
                }
            }
        }

        // 2. Images (`image/png` > `image/jpeg` > `image/bmp`)
        for img_mime in ["image/png", "image/jpeg", "image/bmp"] {
            if !mimes.iter().any(|m| m == img_mime) {
                continue;
            }
            if let Some(raw) = self.service.read_mime(img_mime, MAX_IMAGE_READ_BYTES) {
                if let Some((w, h, saved_path, hash)) =
                    save_captured_image(&raw, images_dir, &self.guard)
                {
                    let mut item = ClipboardItem::default();
                    item.item_type = "Image".to_string();
                    item.content = saved_path.clone();
                    item.full_image_path = saved_path;
                    item.summary = format!("[图片] {w}x{h}");
                    item.source_app = "Wayland".to_string();
                    item.created_at = now_iso_string();
                    item.sha256 = hash;
                    return ClipboardCaptureResult::Captured(item);
                }
            }
        }

        // 3. Text
        let Some(text_mime) = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"]
            .into_iter()
            .find(|t| mimes.iter().any(|m| m == t))
        else {
            return ClipboardCaptureResult::None;
        };
        let Some(raw) = self.service.read_mime(text_mime, MAX_CAPTURE_TEXT_BYTES + 16) else {
            return ClipboardCaptureResult::SkippedTooLarge {
                utf16_bytes: MAX_CAPTURE_TEXT_BYTES * 2,
            };
        };
        if raw.len() > MAX_CAPTURE_TEXT_BYTES {
            return ClipboardCaptureResult::SkippedTooLarge {
                utf16_bytes: raw.len() * 2,
            };
        }
        let text = String::from_utf8_lossy(&raw).into_owned();
        if text.is_empty() || text.trim().is_empty() {
            return ClipboardCaptureResult::None;
        }

        let mut rich = Vec::new();
        let mut rich_mask = 0u32;
        let mut rich_bytes = 0i64;
        if settings.preserve_rich_text {
            let max_rich = settings.effective_rich_text_max_bytes();
            if mimes.iter().any(|m| m == "text/html") {
                if let Some(hb) = self.service.read_mime("text/html", max_rich) {
                    if !hb.is_empty() && hb.len() <= max_rich {
                        rich_bytes += hb.len() as i64;
                        rich_mask |= RICH_FMT_HTML;
                        rich.push(RichFormatPayload {
                            format_name: RICH_FORMAT_NAME_HTML.to_string(),
                            raw_bytes: hb,
                        });
                    }
                }
            }
            if mimes.iter().any(|m| m == "text/rtf") {
                if let Some(rb) = self.service.read_mime("text/rtf", max_rich) {
                    if !rb.is_empty() && rb.len() <= max_rich {
                        rich_bytes += rb.len() as i64;
                        rich_mask |= RICH_FMT_RTF;
                        rich.push(RichFormatPayload {
                            format_name: RICH_FORMAT_NAME_RTF.to_string(),
                            raw_bytes: rb,
                        });
                    }
                }
            }
        }

        let mut item = ClipboardItem::default();
        item.item_type = classify_text_item_type(&text).to_string();
        item.char_count = text.chars().count() as i64;
        item.sha256 = sha256_hex(text.as_bytes());
        item.content = text;
        item.source_app = "Wayland".to_string();
        item.created_at = now_iso_string();
        item.rich_format_mask = rich_mask;
        item.rich_total_bytes = rich_bytes;
        item.pending_rich_formats = rich;
        ClipboardCaptureResult::Captured(item)
    }
}
