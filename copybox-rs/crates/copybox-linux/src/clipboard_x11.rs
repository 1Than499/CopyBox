use std::collections::HashMap;
use std::io::Cursor;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use copybox_core::card_meta::{classify_text_item_type, extract_existing_local_file_paths};
use copybox_core::lan_crypto::sha256_hex;
use copybox_core::models::{
    now_iso_string, AppSettings, ClipboardItem, RichFormatPayload, RICH_FORMAT_NAME_HTML,
    RICH_FORMAT_NAME_RTF, RICH_FMT_HTML, RICH_FMT_RTF,
};
use copybox_platform::clipboard::{
    is_process_blacklisted, ClipboardCaptureResult, ClipboardGuard, MAX_CAPTURE_TEXT_BYTES,
};
use copybox_platform::traits::ClipboardBackend;
use image::ImageReader;
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::xfixes::{self, SelectionEventMask};
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ChangeWindowAttributesAux, ConnectionExt, CreateWindowAux, EventMask,
    PropMode, SelectionNotifyEvent, Window, WindowClass, SELECTION_NOTIFY_EVENT,
};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use crate::util::{format_uri_list, parse_uri_list};
use crate::x11_window_info::{get_foreground_window_info, intern_atom};

const MAX_CLIPBOARD_IMAGE_PIXELS: u64 = 36_000_000;
const INCR_CHUNK_BYTES: usize = 256 * 1024;
const MAX_INCR_READ_BYTES: usize = 32 * 1024 * 1024;

#[derive(Default, Clone)]
struct OwnedPayload {
    text: Option<String>,
    rich: Vec<RichFormatPayload>,
    image_png: Option<Vec<u8>>,
    uri_paths: Vec<String>,
    timestamp: u32,
}

impl OwnedPayload {
    fn is_empty(&self) -> bool {
        self.text.is_none()
            && self.rich.is_empty()
            && self.image_png.is_none()
            && self.uri_paths.is_empty()
    }
}

const INCR_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_INCR_CONCURRENT: usize = 8;
const MAX_IMAGE_FILE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_IMAGE_PIXELS: u64 = 36_000_000;

struct IncrTransfer {
    requestor: Window,
    property: Atom,
    target: Atom,
    data: Vec<u8>,
    offset: usize,
    last_activity: Instant,
}

struct Atoms {
    clipboard: Atom,
    targets: Atom,
    timestamp: Atom,
    incr: Atom,
    utf8_string: Atom,
    text_plain_utf8: Atom,
    text_html: Atom,
    text_rtf: Atom,
    image_png: Atom,
    image_bmp: Atom,
    image_jpeg: Atom,
    text_uri_list: Atom,
    gnome_copied_files: Atom,
    copybox_sel: Atom,
}

impl Atoms {
    fn intern_all(conn: &RustConnection) -> Option<Self> {
        Some(Self {
            clipboard: intern_atom(conn, "CLIPBOARD")?,
            targets: intern_atom(conn, "TARGETS")?,
            timestamp: intern_atom(conn, "TIMESTAMP")?,
            incr: intern_atom(conn, "INCR")?,
            utf8_string: intern_atom(conn, "UTF8_STRING")?,
            text_plain_utf8: intern_atom(conn, "text/plain;charset=utf-8")?,
            text_html: intern_atom(conn, "text/html")?,
            text_rtf: intern_atom(conn, "text/rtf")?,
            image_png: intern_atom(conn, "image/png")?,
            image_bmp: intern_atom(conn, "image/bmp")?,
            image_jpeg: intern_atom(conn, "image/jpeg")?,
            text_uri_list: intern_atom(conn, "text/uri-list")?,
            gnome_copied_files: intern_atom(conn, "x-special/gnome-copied-files")?,
            copybox_sel: intern_atom(conn, "COPYBOX_CLIP_PROP")?,
        })
    }
}

/// Persistent background X11 `CLIPBOARD` Selection Owner service.
/// Serves multi-format payloads (`UTF8_STRING`, `text/html`, `text/rtf`, `image/png`, `text/uri-list`)
/// to any X11/XWayland requestor and handles `INCR` chunked transfers cleanly.
pub struct X11ClipboardService {
    shared_payload: Arc<Mutex<OwnedPayload>>,
    dirty_flag: Arc<AtomicBool>,
    clear_flag: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    owner_thread: Option<JoinHandle<()>>,
}

impl X11ClipboardService {
    pub fn start() -> Self {
        let shared_payload = Arc::new(Mutex::new(OwnedPayload::default()));
        let dirty_flag = Arc::new(AtomicBool::new(false));
        let clear_flag = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));

        let payload_bg = Arc::clone(&shared_payload);
        let dirty_bg = Arc::clone(&dirty_flag);
        let clear_bg = Arc::clone(&clear_flag);
        let stop_bg = Arc::clone(&stop);

        let owner_thread = std::thread::Builder::new()
            .name("copybox-x11-clip-owner".to_string())
            .spawn(move || {
                run_selection_owner_loop(payload_bg, dirty_bg, clear_bg, stop_bg);
            })
            .ok();

        Self {
            shared_payload,
            dirty_flag,
            clear_flag,
            stop,
            owner_thread,
        }
    }

    fn publish(&self, payload: OwnedPayload) {
        if let Ok(mut guard) = self.shared_payload.lock() {
            *guard = payload;
        }
        self.clear_flag.store(false, Ordering::SeqCst);
        self.dirty_flag.store(true, Ordering::SeqCst);
    }

    pub fn clear_ownership(&self) {
        if let Ok(mut guard) = self.shared_payload.lock() {
            *guard = OwnedPayload::default();
        }
        self.dirty_flag.store(false, Ordering::SeqCst);
        self.clear_flag.store(true, Ordering::SeqCst);
    }
}

impl Drop for X11ClipboardService {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.owner_thread.take() {
            let _ = h.join();
        }
    }
}

fn run_selection_owner_loop(
    shared_payload: Arc<Mutex<OwnedPayload>>,
    dirty_flag: Arc<AtomicBool>,
    clear_flag: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
) {
    let Ok((conn, screen_num)) = x11rb::connect(None) else {
        return;
    };
    let root = conn.setup().roots[screen_num].root;
    let Some(atoms) = Atoms::intern_all(&conn) else {
        return;
    };
    let Ok(owner_win) = conn.generate_id() else {
        return;
    };
    if conn
        .create_window(
            x11rb::COPY_FROM_PARENT as u8,
            owner_win,
            root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_ONLY,
            x11rb::COPY_FROM_PARENT,
            &CreateWindowAux::new(),
        )
        .is_err()
    {
        return;
    }
    let _ = conn.flush();

    let mut local_payload = OwnedPayload::default();
    let mut own_time: u32 = 0;
    let mut incr_map: HashMap<(Window, Atom), IncrTransfer> = HashMap::new();
    let mut last_incr_gc = Instant::now();

    let restore_requestor_mask = |conn: &RustConnection, req_win: Window| {
        let _ = conn.change_window_attributes(
            req_win,
            &ChangeWindowAttributesAux::new().event_mask(EventMask::NO_EVENT),
        );
    };

    while !stop.load(Ordering::Relaxed) {
        if clear_flag.swap(false, Ordering::SeqCst) {
            for (_, tr) in incr_map.drain() {
                restore_requestor_mask(&conn, tr.requestor);
            }
            local_payload = OwnedPayload::default();
            let _ = conn.set_selection_owner(x11rb::NONE, atoms.clipboard, x11rb::CURRENT_TIME);
            let _ = conn.flush();
        }

        if dirty_flag.swap(false, Ordering::SeqCst) {
            for (_, tr) in incr_map.drain() {
                restore_requestor_mask(&conn, tr.requestor);
            }
            if let Ok(guard) = shared_payload.lock() {
                local_payload = guard.clone();
                local_payload.timestamp = x11rb::CURRENT_TIME;
            }
            if !local_payload.is_empty() {
                // Zero-length property write obtains a genuine X11 server timestamp
                let _ = conn.change_property8(
                    PropMode::APPEND,
                    owner_win,
                    atoms.copybox_sel,
                    AtomEnum::STRING,
                    &[],
                );
                let _ = conn.set_selection_owner(owner_win, atoms.clipboard, x11rb::CURRENT_TIME);
                let _ = conn.flush();
            }
        }

        if !incr_map.is_empty() && last_incr_gc.elapsed() >= Duration::from_secs(2) {
            last_incr_gc = Instant::now();
            let expired: Vec<(Window, Atom)> = incr_map
                .iter()
                .filter(|(_, tr)| tr.last_activity.elapsed() >= INCR_TIMEOUT)
                .map(|(&k, _)| k)
                .collect();
            for k in expired {
                if let Some(tr) = incr_map.remove(&k) {
                    restore_requestor_mask(&conn, tr.requestor);
                }
            }
        }

        loop {
            match conn.poll_for_event() {
                Ok(Some(ev)) => match ev {
                    Event::SelectionRequest(req) => {
                        let prop = if req.property == x11rb::NONE {
                            req.target
                        } else {
                            req.property
                        };
                        let handled = handle_selection_request(
                            &conn,
                            &atoms,
                            &local_payload,
                            req.requestor,
                            req.selection,
                            req.target,
                            prop,
                            req.time,
                            &mut incr_map,
                        );
                        let notify = SelectionNotifyEvent {
                            response_type: SELECTION_NOTIFY_EVENT,
                            sequence: 0,
                            time: req.time,
                            requestor: req.requestor,
                            selection: req.selection,
                            target: req.target,
                            property: if handled { prop } else { x11rb::NONE },
                        };
                        let _ = conn.send_event(false, req.requestor, EventMask::NO_EVENT, notify);
                        let _ = conn.flush();
                    }
                    Event::PropertyNotify(pn) => {
                        if pn.window == owner_win
                            && pn.atom == atoms.copybox_sel
                            && pn.state == x11rb::protocol::xproto::Property::NEW_VALUE
                        {
                            if pn.time != 0 {
                                own_time = pn.time;
                                local_payload.timestamp = pn.time;
                            }
                        } else if pn.state == x11rb::protocol::xproto::Property::DELETE {
                            let key = (pn.window, pn.atom);
                            let mut finished = false;
                            if let Some(tr) = incr_map.get_mut(&key) {
                                tr.last_activity = Instant::now();
                                if tr.offset >= tr.data.len() {
                                    let _ = conn.change_property8(
                                        PropMode::REPLACE,
                                        tr.requestor,
                                        tr.property,
                                        tr.target,
                                        &[],
                                    );
                                    let _ = conn.flush();
                                    finished = true;
                                } else {
                                    let end = (tr.offset + INCR_CHUNK_BYTES).min(tr.data.len());
                                    let _ = conn.change_property8(
                                        PropMode::REPLACE,
                                        tr.requestor,
                                        tr.property,
                                        tr.target,
                                        &tr.data[tr.offset..end],
                                    );
                                    let _ = conn.flush();
                                    tr.offset = end;
                                }
                            }
                            if finished {
                                if let Some(tr) = incr_map.remove(&key) {
                                    restore_requestor_mask(&conn, tr.requestor);
                                }
                            }
                        }
                    }
                    Event::SelectionClear(sc) => {
                        // Ignore stale SelectionClear events predating our latest ownership claim
                        if sc.time == 0 || own_time == 0 || sc.time >= own_time {
                            for (_, tr) in incr_map.drain() {
                                restore_requestor_mask(&conn, tr.requestor);
                            }
                            local_payload = OwnedPayload::default();
                            if let Ok(mut guard) = shared_payload.lock() {
                                *guard = OwnedPayload::default();
                            }
                        }
                    }
                    _ => {}
                },
                Ok(None) => break,
                Err(_) => return,
            }
        }
        std::thread::sleep(Duration::from_millis(8));
    }

    for (_, tr) in incr_map.drain() {
        restore_requestor_mask(&conn, tr.requestor);
    }
    let _ = conn.destroy_window(owner_win);
    let _ = conn.flush();
}

#[allow(clippy::too_many_arguments)]
fn handle_selection_request(
    conn: &RustConnection,
    atoms: &Atoms,
    payload: &OwnedPayload,
    requestor: Window,
    selection: Atom,
    target: Atom,
    property: Atom,
    _time: u32,
    incr_map: &mut HashMap<(Window, Atom), IncrTransfer>,
) -> bool {
    if selection != atoms.clipboard || payload.is_empty() {
        return false;
    }

    if target == atoms.targets {
        let mut offered: Vec<Atom> = vec![atoms.targets, atoms.timestamp];
        if payload.text.is_some() {
            offered.push(atoms.utf8_string);
            offered.push(atoms.text_plain_utf8);
            offered.push(AtomEnum::STRING.into());
        }
        for r in &payload.rich {
            if r.format_name.eq_ignore_ascii_case(RICH_FORMAT_NAME_HTML) {
                offered.push(atoms.text_html);
            } else if r.format_name.eq_ignore_ascii_case(RICH_FORMAT_NAME_RTF) {
                offered.push(atoms.text_rtf);
            }
        }
        if payload.image_png.is_some() {
            offered.push(atoms.image_png);
        }
        if !payload.uri_paths.is_empty() {
            offered.push(atoms.text_uri_list);
            offered.push(atoms.gnome_copied_files);
        }
        return conn
            .change_property32(
                PropMode::REPLACE,
                requestor,
                property,
                AtomEnum::ATOM,
                &offered,
            )
            .is_ok();
    }

    if target == atoms.timestamp {
        return conn
            .change_property32(
                PropMode::REPLACE,
                requestor,
                property,
                AtomEnum::INTEGER,
                &[payload.timestamp],
            )
            .is_ok();
    }

    let (prop_type, bytes): (Atom, Vec<u8>) = if target == atoms.utf8_string
        || target == atoms.text_plain_utf8
        || target == Atom::from(AtomEnum::STRING)
    {
        let Some(ref t) = payload.text else {
            return false;
        };
        (target, t.as_bytes().to_vec())
    } else if target == atoms.text_html {
        let Some(r) = payload
            .rich
            .iter()
            .find(|r| r.format_name.eq_ignore_ascii_case(RICH_FORMAT_NAME_HTML))
        else {
            return false;
        };
        (atoms.text_html, r.raw_bytes.clone())
    } else if target == atoms.text_rtf {
        let Some(r) = payload
            .rich
            .iter()
            .find(|r| r.format_name.eq_ignore_ascii_case(RICH_FORMAT_NAME_RTF))
        else {
            return false;
        };
        (atoms.text_rtf, r.raw_bytes.clone())
    } else if target == atoms.image_png {
        let Some(ref png) = payload.image_png else {
            return false;
        };
        (atoms.image_png, png.clone())
    } else if target == atoms.text_uri_list {
        if payload.uri_paths.is_empty() {
            return false;
        }
        (atoms.text_uri_list, format_uri_list(&payload.uri_paths).into_bytes())
    } else if target == atoms.gnome_copied_files {
        if payload.uri_paths.is_empty() {
            return false;
        }
        let body = format!("copy\n{}", format_uri_list(&payload.uri_paths));
        (atoms.gnome_copied_files, body.into_bytes())
    } else {
        return false;
    };

    if bytes.len() <= INCR_CHUNK_BYTES {
        conn.change_property8(PropMode::REPLACE, requestor, property, prop_type, &bytes)
            .is_ok()
    } else {
        let _ = conn.change_window_attributes(
            requestor,
            &ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE),
        );
        let size_hint = (bytes.len() as u32).min(u32::MAX);
        if conn
            .change_property32(PropMode::REPLACE, requestor, property, atoms.incr, &[size_hint])
            .is_err()
        {
            return false;
        }
        if incr_map.len() >= MAX_INCR_CONCURRENT {
            if let Some(oldest_key) = incr_map
                .iter()
                .min_by_key(|(_, tr)| tr.last_activity)
                .map(|(&k, _)| k)
            {
                if let Some(old_tr) = incr_map.remove(&oldest_key) {
                    let _ = conn.change_window_attributes(
                        old_tr.requestor,
                        &ChangeWindowAttributesAux::new().event_mask(EventMask::NO_EVENT),
                    );
                }
            }
        }
        incr_map.insert(
            (requestor, property),
            IncrTransfer {
                requestor,
                property,
                target: prop_type,
                data: bytes,
                offset: 0,
                last_activity: Instant::now(),
            },
        );
        true
    }
}

/// Starts a background XFixes clipboard change watcher that invokes `on_change` whenever another
/// client claims ownership of the X11 `CLIPBOARD` selection.
pub fn start_clipboard_watcher(
    stop: Arc<AtomicBool>,
    on_change: impl Fn() + Send + 'static,
) -> Option<JoinHandle<()>> {
    std::thread::Builder::new()
        .name("copybox-x11-clip-watch".to_string())
        .spawn(move || {
            let Ok((conn, screen_num)) = x11rb::connect(None) else {
                return;
            };
            let root = conn.setup().roots[screen_num].root;
            let Some(clip_atom) = intern_atom(&conn, "CLIPBOARD") else {
                return;
            };
            let has_xfixes = conn
                .extension_information(xfixes::X11_EXTENSION_NAME)
                .ok()
                .flatten()
                .is_some();
            if !has_xfixes {
                return;
            }
            if xfixes::query_version(&conn, 5, 0)
                .ok()
                .and_then(|c| c.reply().ok())
                .is_none()
            {
                return;
            }
            if xfixes::select_selection_input(
                &conn,
                root,
                clip_atom,
                SelectionEventMask::SET_SELECTION_OWNER,
            )
            .is_err()
            {
                return;
            }
            let _ = conn.flush();

            while !stop.load(Ordering::Relaxed) {
                match conn.poll_for_event() {
                    Ok(Some(Event::XfixesSelectionNotify(_))) => {
                        on_change();
                    }
                    Ok(Some(_)) => {}
                    Ok(None) => {
                        std::thread::sleep(Duration::from_millis(25));
                    }
                    Err(_) => break,
                }
            }
        })
        .ok()
}

fn read_selection_bytes(
    conn: &RustConnection,
    win: Window,
    atoms: &Atoms,
    target: Atom,
    max_bytes: usize,
) -> Option<Vec<u8>> {
    let _ = conn.delete_property(win, atoms.copybox_sel);
    conn.convert_selection(
        win,
        atoms.clipboard,
        target,
        atoms.copybox_sel,
        x11rb::CURRENT_TIME,
    )
    .ok()?;
    conn.flush().ok()?;

    let deadline = Instant::now() + Duration::from_millis(900);
    let mut got_notify = false;
    while Instant::now() < deadline {
        match conn.poll_for_event() {
            Ok(Some(Event::SelectionNotify(ev)))
                if ev.selection == atoms.clipboard && ev.target == target =>
            {
                if ev.property == x11rb::NONE {
                    return None;
                }
                got_notify = true;
                break;
            }
            Ok(Some(_)) => {}
            Ok(None) => std::thread::sleep(Duration::from_millis(5)),
            Err(_) => return None,
        }
    }
    if !got_notify {
        return None;
    }

    let reply = conn
        .get_property(
            true,
            win,
            atoms.copybox_sel,
            AtomEnum::ANY,
            0,
            (max_bytes / 4).max(1024) as u32,
        )
        .ok()?
        .reply()
        .ok()?;

    if reply.type_ != atoms.incr {
        if reply.bytes_after > 0 || reply.value.len() > max_bytes {
            return None;
        }
        return Some(reply.value);
    }

    // Handle INCR incremental transfer cleanly: drain full chunk before deleting so the owner
    // ALWAYS receives PropertyNotify(DELETE), and never return truncated data on timeout.
    let limit = max_bytes.min(MAX_INCR_READ_BYTES);
    let mut out = Vec::new();
    let incr_deadline = Instant::now() + Duration::from_secs(4);
    while Instant::now() < incr_deadline {
        match conn.poll_for_event() {
            Ok(Some(Event::PropertyNotify(pn)))
                if pn.window == win
                    && pn.atom == atoms.copybox_sel
                    && pn.state == x11rb::protocol::xproto::Property::NEW_VALUE =>
            {
                let mut offset_words: u32 = 0;
                let mut chunk_total: usize = 0;
                loop {
                    let budget_rem = limit.saturating_sub(out.len());
                    let req_words = ((budget_rem.max(4) + 3) / 4).min(INCR_CHUNK_BYTES / 4) as u32;
                    let chunk = conn
                        .get_property(
                            false,
                            win,
                            atoms.copybox_sel,
                            AtomEnum::ANY,
                            offset_words,
                            req_words,
                        )
                        .ok()?
                        .reply()
                        .ok()?;
                    chunk_total += chunk.value.len();
                    if out.len().saturating_add(chunk.value.len()) > limit {
                        let _ = conn.delete_property(win, atoms.copybox_sel);
                        let _ = conn.flush();
                        return None;
                    }
                    out.extend_from_slice(&chunk.value);
                    offset_words = offset_words.saturating_add(((chunk.value.len() + 3) / 4) as u32);
                    if chunk.bytes_after == 0 {
                        break;
                    }
                }
                let _ = conn.delete_property(win, atoms.copybox_sel);
                let _ = conn.flush();
                if chunk_total == 0 {
                    return Some(out);
                }
            }
            Ok(Some(_)) => {}
            Ok(None) => std::thread::sleep(Duration::from_millis(4)),
            Err(_) => return None,
        }
    }
    None
}

fn read_targets(conn: &RustConnection, win: Window, atoms: &Atoms) -> Vec<Atom> {
    let Some(raw) = read_selection_bytes(conn, win, atoms, atoms.targets, 64 * 1024) else {
        return Vec::new();
    };
    raw.chunks_exact(4)
        .map(|c| u32::from_ne_bytes([c[0], c[1], c[2], c[3]]))
        .collect()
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

fn with_temp_requestor<R>(
    f: impl FnOnce(&RustConnection, Window, Window, &Atoms) -> Option<R>,
) -> Option<R> {
    let (conn, screen_num) = x11rb::connect(None).ok()?;
    let root = conn.setup().roots[screen_num].root;
    let atoms = Atoms::intern_all(&conn)?;
    let win = conn.generate_id().ok()?;
    conn.create_window(
        x11rb::COPY_FROM_PARENT as u8,
        win,
        root,
        0,
        0,
        1,
        1,
        0,
        WindowClass::INPUT_ONLY,
        x11rb::COPY_FROM_PARENT,
        &CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE),
    )
    .ok()?;
    let _ = conn.flush();
    let res = f(&conn, root, win, &atoms);
    let _ = conn.destroy_window(win);
    let _ = conn.flush();
    res
}

pub struct X11ClipboardBackend {
    service: Arc<X11ClipboardService>,
    guard: Arc<ClipboardGuard>,
}

impl X11ClipboardBackend {
    pub fn new(service: Arc<X11ClipboardService>, guard: Arc<ClipboardGuard>) -> Self {
        Self { service, guard }
    }
}

impl ClipboardBackend for X11ClipboardBackend {
    fn get_text(&self) -> Option<String> {
        with_temp_requestor(|conn, _root, win, atoms| {
            let bytes = read_selection_bytes(
                conn,
                win,
                atoms,
                atoms.utf8_string,
                MAX_CAPTURE_TEXT_BYTES,
            )?;
            let s = String::from_utf8_lossy(&bytes).into_owned();
            if s.is_empty() {
                None
            } else {
                Some(s)
            }
        })
    }

    fn set_text(&self, text: &str) -> bool {
        self.guard.suppress_internal(450);
        self.service.publish(OwnedPayload {
            text: Some(text.to_string()),
            ..Default::default()
        });
        true
    }

    fn set_text_with_rich_formats(&self, text: &str, rich: &[RichFormatPayload]) -> bool {
        self.guard.suppress_internal(450);
        self.service.publish(OwnedPayload {
            text: Some(text.to_string()),
            rich: rich.to_vec(),
            ..Default::default()
        });
        true
    }

    fn set_file_drop(&self, paths: &[String]) -> bool {
        self.guard.suppress_internal(450);
        self.service.publish(OwnedPayload {
            uri_paths: paths.to_vec(),
            ..Default::default()
        });
        true
    }

    fn set_file_drop_and_text(&self, paths: &[String], text: &str) -> bool {
        self.guard.suppress_internal(450);
        self.service.publish(OwnedPayload {
            text: Some(text.to_string()),
            uri_paths: paths.to_vec(),
            ..Default::default()
        });
        true
    }

    fn set_image_file(&self, path: &Path) -> Option<(i32, i32)> {
        let meta = std::fs::metadata(path).ok()?;
        if meta.len() == 0 || meta.len() > MAX_IMAGE_FILE_BYTES {
            return None;
        }
        let bytes = std::fs::read(path).ok()?;
        let reader = image::ImageReader::new(Cursor::new(&bytes))
            .with_guessed_format()
            .ok()?;
        let (uw, uh) = reader.into_dimensions().ok()?;
        if uw == 0 || uh == 0 || (uw as u64) * (uh as u64) > MAX_IMAGE_PIXELS {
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
        self.service.publish(OwnedPayload {
            image_png: Some(png_bytes),
            ..Default::default()
        });
        Some((w, h))
    }

    fn clear(&self) -> bool {
        self.guard.suppress_internal(450);
        self.service.clear_ownership();
        true
    }

    fn capture_current(
        &self,
        settings: &AppSettings,
        images_dir: &Path,
    ) -> ClipboardCaptureResult {
        if self.guard.is_paused.load(Ordering::Relaxed) || self.guard.is_suppressed() {
            return ClipboardCaptureResult::None;
        }

        let res = with_temp_requestor(|conn, root, win, atoms| {
            let fg = get_foreground_window_info(conn, root);
            if is_process_blacklisted(&fg.proc_name, settings) {
                return Some(ClipboardCaptureResult::None);
            }
            let targets = read_targets(conn, win, atoms);
            let source_app = if !fg.wm_class.is_empty() {
                fg.wm_class.clone()
            } else {
                fg.proc_name.clone()
            };

            // 1. File drop list (`text/uri-list`)
            if targets.contains(&atoms.text_uri_list) {
                if let Some(raw) =
                    read_selection_bytes(conn, win, atoms, atoms.text_uri_list, 512 * 1024)
                {
                    let text = String::from_utf8_lossy(&raw);
                    let paths = parse_uri_list(&text);
                    let existing_opt = extract_existing_local_file_paths(&paths.join("\n"));
                    if let Some(existing) = existing_opt.filter(|v| !v.is_empty()) {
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
                        item.source_app = source_app;
                        item.source_process = fg.proc_name;
                        item.created_at = now_iso_string();
                        item.char_count = content.chars().count() as i64;
                        item.sha256 = sha256_hex(content.as_bytes());
                        return Some(ClipboardCaptureResult::Captured(item));
                    }
                }
            }

            // 2. Images (`image/png` > `image/jpeg` > `image/bmp`)
            for img_atom in [atoms.image_png, atoms.image_jpeg, atoms.image_bmp] {
                if !targets.contains(&img_atom) {
                    continue;
                }
                if let Some(raw) =
                    read_selection_bytes(conn, win, atoms, img_atom, MAX_INCR_READ_BYTES)
                {
                    if let Some((w, h, saved_path, hash)) =
                        save_captured_image(&raw, images_dir, &self.guard)
                    {
                        let mut item = ClipboardItem::default();
                        item.item_type = "Image".to_string();
                        item.content = saved_path.clone();
                        item.full_image_path = saved_path;
                        item.summary = format!("[图片] {w}x{h}");
                        item.source_app = source_app;
                        item.source_process = fg.proc_name;
                        item.created_at = now_iso_string();
                        item.sha256 = hash;
                        return Some(ClipboardCaptureResult::Captured(item));
                    }
                }
            }

            // 3. Text (`UTF8_STRING` > `text/plain;charset=utf-8` > `STRING`)
            let text_atom = if targets.contains(&atoms.utf8_string) {
                Some(atoms.utf8_string)
            } else if targets.contains(&atoms.text_plain_utf8) {
                Some(atoms.text_plain_utf8)
            } else if targets.contains(&Atom::from(AtomEnum::STRING)) {
                Some(AtomEnum::STRING.into())
            } else {
                None
            };
            let Some(t_atom) = text_atom else {
                return Some(ClipboardCaptureResult::None);
            };
            let Some(raw) =
                read_selection_bytes(conn, win, atoms, t_atom, MAX_CAPTURE_TEXT_BYTES + 16)
            else {
                return Some(ClipboardCaptureResult::SkippedTooLarge {
                    utf16_bytes: MAX_CAPTURE_TEXT_BYTES * 2,
                });
            };
            if raw.len() > MAX_CAPTURE_TEXT_BYTES {
                return Some(ClipboardCaptureResult::SkippedTooLarge {
                    utf16_bytes: raw.len() * 2,
                });
            }
            let text = String::from_utf8_lossy(&raw).into_owned();
            if text.is_empty() || text.trim().is_empty() {
                return Some(ClipboardCaptureResult::None);
            }

            let mut rich = Vec::new();
            let mut rich_mask = 0u32;
            let mut rich_bytes = 0i64;
            if settings.preserve_rich_text {
                let max_rich = settings.effective_rich_text_max_bytes();
                if targets.contains(&atoms.text_html) {
                    if let Some(hb) =
                        read_selection_bytes(conn, win, atoms, atoms.text_html, max_rich)
                    {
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
                if targets.contains(&atoms.text_rtf) {
                    if let Some(rb) =
                        read_selection_bytes(conn, win, atoms, atoms.text_rtf, max_rich)
                    {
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
            item.source_app = source_app;
            item.source_process = fg.proc_name;
            item.created_at = now_iso_string();
            item.rich_format_mask = rich_mask;
            item.rich_total_bytes = rich_bytes;
            item.pending_rich_formats = rich;
            Some(ClipboardCaptureResult::Captured(item))
        });

        res.unwrap_or(ClipboardCaptureResult::None)
    }
}
