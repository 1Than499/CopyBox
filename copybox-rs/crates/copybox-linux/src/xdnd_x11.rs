//! Native X11 XDND v5 outbound drag-and-drop (strictly copy-only `XdndActionCopy`).

use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ClientMessageEvent, ConnectionExt, EventMask, GrabMode, PropMode,
    SelectionNotifyEvent, SelectionRequestEvent, Window, CLIENT_MESSAGE_EVENT, SELECTION_NOTIFY_EVENT,
};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use crate::util::{format_uri_list, parse_uri_list, ExternalDragPayload};
use crate::x11_window_info::intern_atom;

struct XdndAtoms {
    xdnd_selection: Atom,
    xdnd_aware: Atom,
    xdnd_type_list: Atom,
    xdnd_enter: Atom,
    xdnd_position: Atom,
    xdnd_status: Atom,
    xdnd_leave: Atom,
    xdnd_drop: Atom,
    xdnd_finished: Atom,
    xdnd_action_copy: Atom,
    targets: Atom,
    utf8_string: Atom,
    text_plain_utf8: Atom,
    text_uri_list: Atom,
    image_png: Atom,
}

impl XdndAtoms {
    fn intern_all(conn: &RustConnection) -> Option<Self> {
        Some(Self {
            xdnd_selection: intern_atom(conn, "XdndSelection")?,
            xdnd_aware: intern_atom(conn, "XdndAware")?,
            xdnd_type_list: intern_atom(conn, "XdndTypeList")?,
            xdnd_enter: intern_atom(conn, "XdndEnter")?,
            xdnd_position: intern_atom(conn, "XdndPosition")?,
            xdnd_status: intern_atom(conn, "XdndStatus")?,
            xdnd_leave: intern_atom(conn, "XdndLeave")?,
            xdnd_drop: intern_atom(conn, "XdndDrop")?,
            xdnd_finished: intern_atom(conn, "XdndFinished")?,
            xdnd_action_copy: intern_atom(conn, "XdndActionCopy")?,
            targets: intern_atom(conn, "TARGETS")?,
            utf8_string: intern_atom(conn, "UTF8_STRING")?,
            text_plain_utf8: intern_atom(conn, "text/plain;charset=utf-8")?,
            text_uri_list: intern_atom(conn, "text/uri-list")?,
            image_png: intern_atom(conn, "image/png")?,
        })
    }
}

fn find_xdnd_target(
    conn: &RustConnection,
    root: Window,
    src_win: Window,
    xdnd_aware: Atom,
    root_x: i16,
    root_y: i16,
) -> Option<(Window, u32)> {
    let mut cur = root;
    let mut cur_x = root_x;
    let mut cur_y = root_y;
    let mut found = None;
    for _ in 0..16 {
        let Ok(tc) = conn.translate_coordinates(root, cur, root_x, root_y) else {
            break;
        };
        let Ok(tr) = tc.reply() else {
            break;
        };
        let _ = (cur_x, cur_y);
        cur_x = tr.dst_x;
        cur_y = tr.dst_y;
        let child = tr.child;
        if child == 0 || child == src_win {
            break;
        }
        if let Ok(pc) = conn.get_property(false, child, xdnd_aware, AtomEnum::ATOM, 0, 1) {
            if let Ok(pr) = pc.reply() {
                if let Some(ver) = pr.value32().and_then(|mut it| it.next()) {
                    if ver >= 3 {
                        found = Some((child, ver.min(5)));
                    }
                }
            }
        }
        cur = child;
    }
    found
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
    let mut ok = false;
    if req.target == atoms.targets {
        let mut t = Vec::with_capacity(offered.len() + 1);
        t.push(atoms.targets);
        t.extend_from_slice(offered);
        ok = conn
            .change_property32(PropMode::REPLACE, req.requestor, prop, AtomEnum::ATOM, &t)
            .is_ok();
    } else if req.target == atoms.text_uri_list && !payload.uri_paths.is_empty() {
        let bytes = format_uri_list(&payload.uri_paths).into_bytes();
        ok = conn
            .change_property8(PropMode::REPLACE, req.requestor, prop, req.target, &bytes)
            .is_ok();
    } else if req.target == atoms.image_png {
        if let Some(ref png) = payload.image_png {
            if !png.is_empty() {
                ok = conn
                    .change_property8(PropMode::REPLACE, req.requestor, prop, req.target, png)
                    .is_ok();
            }
        }
    } else if req.target == atoms.text_plain_utf8 || req.target == atoms.utf8_string {
        if let Some(ref text) = payload.text {
            ok = conn
                .change_property8(
                    PropMode::REPLACE,
                    req.requestor,
                    prop,
                    req.target,
                    text.as_bytes(),
                )
                .is_ok();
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

    let grab_mask = EventMask::BUTTON_RELEASE | EventMask::POINTER_MOTION | EventMask::KEY_PRESS;
    let grabbed = conn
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
        .is_some();
    if !grabbed {
        let _ = conn.set_selection_owner(x11rb::NONE, atoms.xdnd_selection, x11rb::CURRENT_TIME);
        let _ = conn.flush();
        return false;
    }

    let mut target_win: Option<Window> = None;
    let mut target_accepts = false;
    let mut dropped = false;
    let mut drop_at: Option<Instant> = None;
    let start = Instant::now();

    while start.elapsed() < Duration::from_secs(20) {
        if let Some(dt) = drop_at {
            if dt.elapsed() >= Duration::from_millis(1500) {
                break;
            }
        }
        match conn.poll_for_event() {
            Ok(Some(Event::MotionNotify(m))) if !dropped => {
                let next = find_xdnd_target(conn, root, src_win, atoms.xdnd_aware, m.root_x, m.root_y);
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
            Ok(Some(Event::ButtonRelease(_))) if !dropped => {
                let _ = conn.ungrab_pointer(x11rb::CURRENT_TIME);
                let _ = conn.flush();
                if let Some(tw) = target_win {
                    if target_accepts {
                        send_client_msg(
                            conn,
                            tw,
                            atoms.xdnd_drop,
                            [src_win, 0, x11rb::CURRENT_TIME, 0, 0],
                        );
                        dropped = true;
                        drop_at = Some(Instant::now());
                        continue;
                    }
                    send_client_msg(conn, tw, atoms.xdnd_leave, [src_win, 0, 0, 0, 0]);
                }
                break;
            }
            Ok(Some(Event::KeyPress(k))) => {
                // Escape (commonly keycode 9 on evdev X11) cancels drag immediately
                if k.detail == 9 {
                    if let Some(tw) = target_win {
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
        let _ = conn.ungrab_pointer(x11rb::CURRENT_TIME);
    }
    let _ = conn.set_selection_owner(x11rb::NONE, atoms.xdnd_selection, x11rb::CURRENT_TIME);
    let _ = conn.flush();
    dropped
}

/// Marks an X11 window as an XDND v5 copy-only drop target.
pub fn register_x11_drop_target(conn: &RustConnection, win: Window) {
    if let Some(xdnd_aware) = intern_atom(conn, "XdndAware") {
        let _ = conn.change_property32(PropMode::REPLACE, win, xdnd_aware, AtomEnum::ATOM, &[5u32]);
        let _ = conn.flush();
    }
}

/// Tracks inbound X11 XDND v5 drop negotiation for the main CopyBox window.
#[derive(Debug, Default)]
pub struct X11DropTargetState {
    src_win: Option<Window>,
    offered_types: Vec<Atom>,
    pending_target_atom: Option<Atom>,
    pending_prop: Option<Atom>,
    ver: u32,
}

impl X11DropTargetState {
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
        let Some(atoms) = XdndAtoms::intern_all(conn) else {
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
                    if let Some(prop) = intern_atom(conn, "COPYBOX_XDND_DROP") {
                        self.pending_target_atom = Some(target);
                        self.pending_prop = Some(prop);
                        let _ = conn.convert_selection(
                            dst_win,
                            atoms.xdnd_selection,
                            target,
                            prop,
                            d[2],
                        );
                        let _ = conn.flush();
                        return true;
                    }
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
        let atoms = XdndAtoms::intern_all(conn)?;
        if ev.selection != atoms.xdnd_selection {
            return None;
        }
        let src = self.src_win;
        let expected_prop = self.pending_prop;
        let target_atom = self.pending_target_atom;
        let mut payload = None;
        if ev.property != x11rb::NONE && Some(ev.property) == expected_prop {
            // Read up to 8 MB (2M u32 words)
            if let Ok(c) =
                conn.get_property(true, dst_win, ev.property, AtomEnum::ANY, 0, 2 * 1024 * 1024)
            {
                if let Ok(r) = c.reply() {
                    if !r.value.is_empty() {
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
