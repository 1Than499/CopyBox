//! Native X11 XDND v5 outbound drag-and-drop & inbound drop target (strictly copy-only `XdndActionCopy`).

use std::time::{Duration, Instant};

use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ClientMessageEvent, ConnectionExt, EventMask, GrabMode, GrabStatus, PropMode,
    SelectionNotifyEvent, SelectionRequestEvent, Window, CLIENT_MESSAGE_EVENT,
    SELECTION_NOTIFY_EVENT,
};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use crate::util::{format_uri_list, parse_uri_list, ExternalDragPayload};
use crate::x11_window_info::intern_atom;

#[derive(Clone, Copy)]
struct XdndAtoms {
    xdnd_selection: Atom,
    xdnd_aware: Atom,
    xdnd_proxy: Atom,
    xdnd_type_list: Atom,
    xdnd_enter: Atom,
    xdnd_position: Atom,
    xdnd_status: Atom,
    xdnd_leave: Atom,
    xdnd_drop: Atom,
    xdnd_finished: Atom,
    xdnd_action_copy: Atom,
    targets: Atom,
    incr: Atom,
    utf8_string: Atom,
    text_plain_utf8: Atom,
    text_uri_list: Atom,
    image_png: Atom,
    drop_prop: Atom,
}

impl XdndAtoms {
    /// Pipelined batch intern (1 RTT instead of 18 sequential RTTs!).
    fn intern_all(conn: &RustConnection) -> Option<Self> {
        let c_sel = conn.intern_atom(false, b"XdndSelection").ok()?;
        let c_aware = conn.intern_atom(false, b"XdndAware").ok()?;
        let c_proxy = conn.intern_atom(false, b"XdndProxy").ok()?;
        let c_list = conn.intern_atom(false, b"XdndTypeList").ok()?;
        let c_enter = conn.intern_atom(false, b"XdndEnter").ok()?;
        let c_pos = conn.intern_atom(false, b"XdndPosition").ok()?;
        let c_status = conn.intern_atom(false, b"XdndStatus").ok()?;
        let c_leave = conn.intern_atom(false, b"XdndLeave").ok()?;
        let c_drop = conn.intern_atom(false, b"XdndDrop").ok()?;
        let c_fin = conn.intern_atom(false, b"XdndFinished").ok()?;
        let c_copy = conn.intern_atom(false, b"XdndActionCopy").ok()?;
        let c_targets = conn.intern_atom(false, b"TARGETS").ok()?;
        let c_incr = conn.intern_atom(false, b"INCR").ok()?;
        let c_utf8 = conn.intern_atom(false, b"UTF8_STRING").ok()?;
        let c_plain = conn.intern_atom(false, b"text/plain;charset=utf-8").ok()?;
        let c_uri = conn.intern_atom(false, b"text/uri-list").ok()?;
        let c_png = conn.intern_atom(false, b"image/png").ok()?;
        let c_dp = conn.intern_atom(false, b"COPYBOX_XDND_DROP").ok()?;
        Some(Self {
            xdnd_selection: c_sel.reply().ok()?.atom,
            xdnd_aware: c_aware.reply().ok()?.atom,
            xdnd_proxy: c_proxy.reply().ok()?.atom,
            xdnd_type_list: c_list.reply().ok()?.atom,
            xdnd_enter: c_enter.reply().ok()?.atom,
            xdnd_position: c_pos.reply().ok()?.atom,
            xdnd_status: c_status.reply().ok()?.atom,
            xdnd_leave: c_leave.reply().ok()?.atom,
            xdnd_drop: c_drop.reply().ok()?.atom,
            xdnd_finished: c_fin.reply().ok()?.atom,
            xdnd_action_copy: c_copy.reply().ok()?.atom,
            targets: c_targets.reply().ok()?.atom,
            incr: c_incr.reply().ok()?.atom,
            utf8_string: c_utf8.reply().ok()?.atom,
            text_plain_utf8: c_plain.reply().ok()?.atom,
            text_uri_list: c_uri.reply().ok()?.atom,
            image_png: c_png.reply().ok()?.atom,
            drop_prop: c_dp.reply().ok()?.atom,
        })
    }
}

fn find_escape_keycode(conn: &RustConnection) -> Option<u8> {
    let setup = conn.setup();
    let min_kc = setup.min_keycode;
    let count = setup.max_keycode.saturating_sub(min_kc).saturating_add(1);
    let reply = conn.get_keyboard_mapping(min_kc, count).ok()?.reply().ok()?;
    let per = reply.keysyms_per_keycode as usize;
    if per == 0 {
        return None;
    }
    for (i, chunk) in reply.keysyms.chunks_exact(per).enumerate() {
        if chunk.first().copied() == Some(0xFF1B) {
            return Some(min_kc.saturating_add(i as u8));
        }
    }
    None
}

fn resolve_xdnd_proxy(conn: &RustConnection, win: Window, proxy_atom: Atom) -> Window {
    if let Ok(c) = conn.get_property(false, win, proxy_atom, AtomEnum::WINDOW, 0, 1) {
        if let Ok(r) = c.reply() {
            if let Some(p) = r.value32().and_then(|mut it| it.next()) {
                if p != 0 && p != win {
                    if let Ok(c2) = conn.get_property(false, p, proxy_atom, AtomEnum::WINDOW, 0, 1) {
                        if let Ok(r2) = c2.reply() {
                            if r2.value32().and_then(|mut it| it.next()) == Some(p) {
                                return p;
                            }
                        }
                    }
                }
            }
        }
    }
    win
}

/// Walks down from `root` to find the outermost `XdndAware` window (respecting `XdndProxy`).
fn find_xdnd_target(
    conn: &RustConnection,
    root: Window,
    src_win: Window,
    atoms: &XdndAtoms,
    root_x: i16,
    root_y: i16,
) -> Option<(Window, u32)> {
    let mut cur = root;
    for _ in 0..12 {
        let Ok(tc) = conn.translate_coordinates(root, cur, root_x, root_y) else {
            break;
        };
        let Ok(tr) = tc.reply() else {
            break;
        };
        let child = tr.child;
        if child == 0 || child == src_win {
            break;
        }
        let target = resolve_xdnd_proxy(conn, child, atoms.xdnd_proxy);
        if let Ok(pc) = conn.get_property(false, target, atoms.xdnd_aware, AtomEnum::ATOM, 0, 1) {
            if let Ok(pr) = pc.reply() {
                if let Some(ver) = pr.value32().and_then(|mut it| it.next()) {
                    if ver >= 3 {
                        return Some((target, ver.min(5)));
                    }
                }
            }
        }
        cur = child;
    }
    None
}

fn send_client_msg(conn: &RustConnection, dst: Window, type_: Atom, data: [u32; 5]) {
    let ev = ClientMessageEvent {
        response_type: CLIENT_MESSAGE_EVENT,
        format: 32,
        sequence: 0,
        window: dst,
        type_,
        data: data.into(),
    };
    let _ = conn.send_event(false, dst, EventMask::NO_EVENT, ev);
    let _ = conn.flush();
}

fn serve_selection_request(
    conn: &RustConnection,
    req: &SelectionRequestEvent,
    atoms: &XdndAtoms,
    offered: &[Atom],
    payload: &ExternalDragPayload,
) {
    let prop = if req.property == x11rb::NONE {
        req.target
    } else {
        req.property
    };
    let max_bytes = conn.maximum_request_bytes().saturating_sub(256).max(65536);
    let mut ok = false;
    if req.target == atoms.targets {
        let mut t = Vec::with_capacity(offered.len() + 1);
        t.push(atoms.targets);
        t.extend_from_slice(offered);
        ok = conn
            .change_property32(PropMode::REPLACE, req.requestor, prop, AtomEnum::ATOM, &t)
            .ok()
            .and_then(|c| c.check().ok())
            .is_some();
    } else if req.target == atoms.text_uri_list && !payload.uri_paths.is_empty() {
        let bytes = format_uri_list(&payload.uri_paths).into_bytes();
        if bytes.len() <= max_bytes {
            ok = conn
                .change_property8(PropMode::REPLACE, req.requestor, prop, req.target, &bytes)
                .ok()
                .and_then(|c| c.check().ok())
                .is_some();
        }
    } else if req.target == atoms.image_png {
        if let Some(ref png) = payload.image_png {
            if !png.is_empty() && png.len() <= max_bytes {
                ok = conn
                    .change_property8(PropMode::REPLACE, req.requestor, prop, req.target, png)
                    .ok()
                    .and_then(|c| c.check().ok())
                    .is_some();
            }
        }
    } else if req.target == atoms.text_plain_utf8 || req.target == atoms.utf8_string {
        if let Some(ref text) = payload.text {
            let b = text.as_bytes();
            if b.len() <= max_bytes {
                ok = conn
                    .change_property8(PropMode::REPLACE, req.requestor, prop, req.target, b)
                    .ok()
                    .and_then(|c| c.check().ok())
                    .is_some();
            }
        }
    }

    let notify = SelectionNotifyEvent {
        response_type: SELECTION_NOTIFY_EVENT,
        sequence: 0,
        time: req.time,
        requestor: req.requestor,
        selection: req.selection,
        target: req.target,
        property: if ok { prop } else { x11rb::NONE },
    };
    let _ = conn.send_event(false, req.requestor, EventMask::NO_EVENT, notify);
    let _ = conn.flush();
}

struct XdndGrabGuard<'a> {
    conn: &'a RustConnection,
    selection: Atom,
    pointer_grabbed: bool,
    keyboard_grabbed: bool,
}

impl<'a> XdndGrabGuard<'a> {
    fn ungrab_input(&mut self) {
        if self.pointer_grabbed {
            let _ = self.conn.ungrab_pointer(x11rb::CURRENT_TIME);
            self.pointer_grabbed = false;
        }
        if self.keyboard_grabbed {
            let _ = self.conn.ungrab_keyboard(x11rb::CURRENT_TIME);
            self.keyboard_grabbed = false;
        }
        let _ = self.conn.flush();
    }
}

impl<'a> Drop for XdndGrabGuard<'a> {
    fn drop(&mut self) {
        self.ungrab_input();
        let _ = self
            .conn
            .set_selection_owner(x11rb::NONE, self.selection, x11rb::CURRENT_TIME);
        let _ = self.conn.flush();
    }
}

/// Runs a modal X11 XDND v5 copy-only drag loop until pointer release, Escape, or timeout.
pub fn run_x11_external_drag(
    conn: &RustConnection,
    screen_num: usize,
    src_win: Window,
    payload: &ExternalDragPayload,
) -> bool {
    if payload.is_empty() {
        return false;
    }
    let Some(atoms) = XdndAtoms::intern_all(conn) else {
        return false;
    };
    let root = conn.setup().roots[screen_num].root;

    let mut offered = Vec::with_capacity(4);
    if !payload.uri_paths.is_empty() {
        offered.push(atoms.text_uri_list);
    }
    if payload.image_png.as_deref().is_some_and(|b| !b.is_empty()) {
        offered.push(atoms.image_png);
    }
    if payload.text.as_deref().is_some_and(|t| !t.is_empty()) {
        offered.push(atoms.text_plain_utf8);
        offered.push(atoms.utf8_string);
    }
    if offered.is_empty() {
        return false;
    }

    let _ = conn.change_property32(
        PropMode::REPLACE,
        src_win,
        atoms.xdnd_type_list,
        AtomEnum::ATOM,
        &offered,
    );
    let _ = conn.set_selection_owner(src_win, atoms.xdnd_selection, x11rb::CURRENT_TIME);
    let _ = conn.flush();

    // Pointer grab MUST only contain pointer event bits (never KEY_PRESS, which returns BadValue!).
    let grab_mask = EventMask::BUTTON_RELEASE | EventMask::POINTER_MOTION;
    let ptr_ok = conn
        .grab_pointer(
            false,
            root,
            grab_mask,
            GrabMode::ASYNC,
            GrabMode::ASYNC,
            x11rb::NONE,
            x11rb::NONE,
            x11rb::CURRENT_TIME,
        )
        .ok()
        .and_then(|c| c.reply().ok())
        .is_some_and(|r| r.status == GrabStatus::SUCCESS);
    if !ptr_ok {
        let _ = conn.set_selection_owner(x11rb::NONE, atoms.xdnd_selection, x11rb::CURRENT_TIME);
        let _ = conn.flush();
        return false;
    }

    let kb_ok = conn
        .grab_keyboard(
            false,
            root,
            x11rb::CURRENT_TIME,
            GrabMode::ASYNC,
            GrabMode::ASYNC,
        )
        .ok()
        .and_then(|c| c.reply().ok())
        .is_some_and(|r| r.status == GrabStatus::SUCCESS);
    let esc_kc = find_escape_keycode(conn);

    let mut guard = XdndGrabGuard {
        conn,
        selection: atoms.xdnd_selection,
        pointer_grabbed: true,
        keyboard_grabbed: kb_ok,
    };

    let mut target_win: Option<Window> = None;
    let mut target_accepts = false;
    let mut dropped = false;
    let mut drop_at: Option<Instant> = None;
    let start = Instant::now();

    while (dropped && drop_at.is_some_and(|dt| dt.elapsed() < Duration::from_millis(1500)))
        || (!dropped && start.elapsed() < Duration::from_secs(20))
    {
        match conn.poll_for_event() {
            Ok(Some(Event::MotionNotify(m))) if !dropped => {
                let next = find_xdnd_target(conn, root, src_win, &atoms, m.root_x, m.root_y);
                let next_win = next.map(|(w, _)| w);
                if next_win != target_win {
                    if let Some(old_w) = target_win {
                        send_client_msg(conn, old_w, atoms.xdnd_leave, [src_win, 0, 0, 0, 0]);
                    }
                    target_accepts = false;
                    target_win = next_win;
                    if let Some((nw, ver)) = next {
                        let more = if offered.len() > 3 { 1u32 } else { 0u32 };
                        let flags = (ver << 24) | more;
                        send_client_msg(
                            conn,
                            nw,
                            atoms.xdnd_enter,
                            [
                                src_win,
                                flags,
                                offered.first().copied().unwrap_or(0),
                                offered.get(1).copied().unwrap_or(0),
                                offered.get(2).copied().unwrap_or(0),
                            ],
                        );
                    }
                }
                if let Some(tw) = target_win {
                    let pos = (((m.root_x as u16) as u32) << 16) | ((m.root_y as u16) as u32);
                    send_client_msg(
                        conn,
                        tw,
                        atoms.xdnd_position,
                        [src_win, 0, pos, m.time, atoms.xdnd_action_copy],
                    );
                }
            }
            Ok(Some(Event::ClientMessage(cm))) => {
                let d = cm.data.as_data32();
                if cm.type_ == atoms.xdnd_status && Some(d[0]) == target_win {
                    target_accepts = (d[1] & 1) != 0;
                } else if cm.type_ == atoms.xdnd_finished && dropped {
                    break;
                }
            }
            Ok(Some(Event::SelectionRequest(req))) if req.selection == atoms.xdnd_selection => {
                serve_selection_request(conn, &req, &atoms, &offered, payload);
            }
            Ok(Some(Event::ButtonRelease(b))) if !dropped && b.detail == 1 => {
                guard.ungrab_input();
                if let Some(tw) = target_win {
                    if target_accepts {
                        send_client_msg(conn, tw, atoms.xdnd_drop, [src_win, 0, b.time, 0, 0]);
                        dropped = true;
                        drop_at = Some(Instant::now());
                        continue;
                    }
                    send_client_msg(conn, tw, atoms.xdnd_leave, [src_win, 0, 0, 0, 0]);
                    target_win = None;
                }
                break;
            }
            Ok(Some(Event::KeyPress(k))) if !dropped => {
                if esc_kc.is_some_and(|e| k.detail == e) {
                    if let Some(tw) = target_win.take() {
                        send_client_msg(conn, tw, atoms.xdnd_leave, [src_win, 0, 0, 0, 0]);
                    }
                    break;
                }
            }
            Ok(None) => {
                std::thread::sleep(Duration::from_millis(8));
            }
            Ok(Some(_)) => {}
            Err(_) => break,
        }
    }

    if !dropped {
        if let Some(tw) = target_win.take() {
            send_client_msg(conn, tw, atoms.xdnd_leave, [src_win, 0, 0, 0, 0]);
        }
    }
    drop(guard);
    dropped
}

/// Marks an X11 window as an XDND v5 copy-only drop target.
pub fn register_x11_drop_target(conn: &RustConnection, win: Window) {
    if let Some(xdnd_aware) = intern_atom(conn, "XdndAware") {
        let _ = conn.change_property32(PropMode::REPLACE, win, xdnd_aware, AtomEnum::ATOM, &[5u32]);
        let _ = conn.flush();
    }
}

/// Tracks inbound X11 XDND v5 drop negotiation with cached atoms (0 per-event intern RTTs).
#[derive(Default)]
pub struct X11DropTargetState {
    atoms: Option<XdndAtoms>,
    src_win: Option<Window>,
    offered_types: Vec<Atom>,
    pending_target_atom: Option<Atom>,
    pending_prop: Option<Atom>,
    ver: u32,
}

impl X11DropTargetState {
    fn ensure_atoms(&mut self, conn: &RustConnection) -> Option<XdndAtoms> {
        if let Some(a) = self.atoms {
            return Some(a);
        }
        let a = XdndAtoms::intern_all(conn)?;
        self.atoms = Some(a);
        Some(a)
    }

    pub fn clear(&mut self) {
        self.src_win = None;
        self.offered_types.clear();
        self.pending_target_atom = None;
        self.pending_prop = None;
        self.ver = 0;
    }

    fn pick_best_target(&self, atoms: &XdndAtoms) -> Option<Atom> {
        for cand in [
            atoms.text_uri_list,
            atoms.image_png,
            atoms.text_plain_utf8,
            atoms.utf8_string,
        ] {
            if self.offered_types.contains(&cand) {
                return Some(cand);
            }
        }
        None
    }

    pub fn handle_client_message(
        &mut self,
        conn: &RustConnection,
        dst_win: Window,
        cm: &ClientMessageEvent,
    ) -> bool {
        let Some(atoms) = self.ensure_atoms(conn) else {
            return false;
        };
        let d = cm.data.as_data32();
        if cm.type_ == atoms.xdnd_enter {
            self.clear();
            let src = d[0];
            if src == 0 || src == dst_win {
                return true;
            }
            self.src_win = Some(src);
            self.ver = (d[1] >> 24).min(5);
            if (d[1] & 1) != 0 {
                if let Ok(c) =
                    conn.get_property(false, src, atoms.xdnd_type_list, AtomEnum::ATOM, 0, 64)
                {
                    if let Ok(r) = c.reply() {
                        if let Some(it) = r.value32() {
                            self.offered_types.extend(it.filter(|&a| a != 0));
                        }
                    }
                }
            } else {
                for &a in &d[2..5] {
                    if a != 0 {
                        self.offered_types.push(a);
                    }
                }
            }
            return true;
        }
        if cm.type_ == atoms.xdnd_position {
            if let Some(src) = self.src_win {
                let accept = self.pick_best_target(&atoms).is_some();
                let flags = if accept { 1u32 } else { 0u32 };
                let action = if accept { atoms.xdnd_action_copy } else { 0 };
                send_client_msg(
                    conn,
                    src,
                    atoms.xdnd_status,
                    [dst_win, flags, 0, 0, action],
                );
            }
            return true;
        }
        if cm.type_ == atoms.xdnd_leave {
            self.clear();
            return true;
        }
        if cm.type_ == atoms.xdnd_drop {
            if let Some(src) = self.src_win {
                if let Some(target) = self.pick_best_target(&atoms) {
                    self.pending_target_atom = Some(target);
                    self.pending_prop = Some(atoms.drop_prop);
                    let _ = conn.convert_selection(
                        dst_win,
                        atoms.xdnd_selection,
                        target,
                        atoms.drop_prop,
                        d[2],
                    );
                    let _ = conn.flush();
                    return true;
                }
                send_client_msg(conn, src, atoms.xdnd_finished, [dst_win, 0, 0, 0, 0]);
            }
            self.clear();
            return true;
        }
        false
    }

    pub fn handle_selection_notify(
        &mut self,
        conn: &RustConnection,
        dst_win: Window,
        ev: &SelectionNotifyEvent,
    ) -> Option<ExternalDragPayload> {
        let atoms = self.ensure_atoms(conn)?;
        if ev.selection != atoms.xdnd_selection {
            return None;
        }
        let src = self.src_win;
        let expected_prop = self.pending_prop;
        let target_atom = self.pending_target_atom;
        let mut payload = None;
        if ev.property != x11rb::NONE && Some(ev.property) == expected_prop {
            // Read up to 8 MB (2M u32 words) and guard against INCR 4-byte length headers
            if let Ok(c) =
                conn.get_property(true, dst_win, ev.property, AtomEnum::ANY, 0, 2 * 1024 * 1024)
            {
                if let Ok(r) = c.reply() {
                    if r.type_ != atoms.incr && r.bytes_after == 0 && !r.value.is_empty() {
                        if Some(atoms.text_uri_list) == target_atom {
                            let txt = String::from_utf8_lossy(&r.value);
                            let paths = parse_uri_list(&txt);
                            if !paths.is_empty() {
                                payload = Some(ExternalDragPayload {
                                    uri_paths: paths,
                                    ..Default::default()
                                });
                            }
                        } else if Some(atoms.image_png) == target_atom {
                            payload = Some(ExternalDragPayload {
                                image_png: Some(r.value),
                                ..Default::default()
                            });
                        } else {
                            let txt = String::from_utf8_lossy(&r.value)
                                .trim_end_matches('\0')
                                .to_string();
                            if !txt.is_empty() {
                                payload = Some(ExternalDragPayload {
                                    text: Some(txt),
                                    ..Default::default()
                                });
                            }
                        }
                    }
                }
            }
        }
        if let Some(s) = src {
            let accepted = if payload.is_some() { 1u32 } else { 0u32 };
            let action = if payload.is_some() {
                atoms.xdnd_action_copy
            } else {
                0
            };
            send_client_msg(
                conn,
                s,
                atoms.xdnd_finished,
                [dst_win, accepted, action, 0, 0],
            );
        }
        self.clear();
        payload
    }
}
