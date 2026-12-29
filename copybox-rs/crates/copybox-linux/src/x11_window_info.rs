use copybox_platform::types::{MonitorBounds, NativeWindowHandle, ScreenPoint, ScreenRect};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::randr;
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ClientMessageEvent, ConnectionExt, EventMask, InputFocus, Window,
    CLIENT_MESSAGE_EVENT,
};
use x11rb::rust_connection::RustConnection;

use crate::util::{parse_xft_dpi_scale, resolve_linux_dpi_scale};

#[derive(Debug, Clone, Default)]
pub struct ForegroundWindowInfo {
    pub handle: NativeWindowHandle,
    pub pid: u32,
    pub proc_name: String,
    pub wm_class: String,
    pub title: String,
}

pub fn intern_atom(conn: &RustConnection, name: &str) -> Option<Atom> {
    conn.intern_atom(false, name.as_bytes())
        .ok()?
        .reply()
        .ok()
        .map(|r| r.atom)
}

fn read_cardinal_u32(conn: &RustConnection, win: Window, prop: Atom) -> Option<u32> {
    let reply = conn
        .get_property(false, win, prop, AtomEnum::CARDINAL, 0, 1)
        .ok()?
        .reply()
        .ok()?;
    let out = reply.value32()?.next();
    out
}

fn read_window_prop(conn: &RustConnection, win: Window, prop: Atom) -> Option<Window> {
    let reply = conn
        .get_property(false, win, prop, AtomEnum::WINDOW, 0, 1)
        .ok()?
        .reply()
        .ok()?;
    let w = reply.value32()?.next()?;
    if w == 0 {
        None
    } else {
        Some(w)
    }
}

fn read_string_prop(conn: &RustConnection, win: Window, prop: Atom) -> Option<String> {
    let reply = conn
        .get_property(false, win, prop, AtomEnum::ANY, 0, 256)
        .ok()?
        .reply()
        .ok()?;
    if reply.value.is_empty() {
        return None;
    }
    Some(String::from_utf8_lossy(&reply.value).trim_end_matches('\0').to_string())
}

fn read_proc_comm(pid: u32) -> String {
    if pid == 0 {
        return String::new();
    }
    let path = format!("/proc/{pid}/comm");
    std::fs::read_to_string(path)
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

pub fn get_active_window_id(conn: &RustConnection, root: Window) -> u64 {
    let Some(active_atom) = intern_atom(conn, "_NET_ACTIVE_WINDOW") else {
        return 0;
    };
    read_window_prop(conn, root, active_atom).unwrap_or(0) as u64
}

pub fn get_foreground_window_info(conn: &RustConnection, root: Window) -> ForegroundWindowInfo {
    let mut info = ForegroundWindowInfo::default();
    let Some(active_atom) = intern_atom(conn, "_NET_ACTIVE_WINDOW") else {
        return info;
    };
    let Some(win) = read_window_prop(conn, root, active_atom) else {
        return info;
    };
    info.handle = NativeWindowHandle(win as u64);

    if let Some(pid_atom) = intern_atom(conn, "_NET_WM_PID") {
        if let Some(pid) = read_cardinal_u32(conn, win, pid_atom) {
            info.pid = pid;
            info.proc_name = read_proc_comm(pid);
        }
    }

    if let Some(raw_cls) = read_string_prop(conn, win, AtomEnum::WM_CLASS.into()) {
        // WM_CLASS contains "instance\0class\0"
        let mut parts = raw_cls.split('\0').filter(|s| !s.is_empty());
        let first = parts.next().unwrap_or("");
        let second = parts.next().unwrap_or(first);
        info.wm_class = second.to_string();
        if info.proc_name.is_empty() {
            info.proc_name = first.to_string();
        }
    }

    if let Some(wm_name_atom) = intern_atom(conn, "_NET_WM_NAME") {
        if let Some(t) = read_string_prop(conn, win, wm_name_atom) {
            info.title = t;
        }
    }
    if info.title.is_empty() {
        if let Some(t) = read_string_prop(conn, win, AtomEnum::WM_NAME.into()) {
            info.title = t;
        }
    }

    info
}

fn read_net_workarea(conn: &RustConnection, root: Window) -> Option<ScreenRect> {
    let atom = intern_atom(conn, "_NET_WORKAREA")?;
    let reply = conn
        .get_property(false, root, atom, AtomEnum::CARDINAL, 0, 4)
        .ok()?
        .reply()
        .ok()?;
    let vals: Vec<u32> = reply.value32()?.collect();
    if vals.len() < 4 || vals[2] == 0 || vals[3] == 0 {
        return None;
    }
    let left = vals[0] as i32;
    let top = vals[1] as i32;
    Some(ScreenRect {
        left,
        top,
        right: left + vals[2] as i32,
        bottom: top + vals[3] as i32,
    })
}

fn intersect_rects(a: ScreenRect, b: ScreenRect) -> Option<ScreenRect> {
    let left = a.left.max(b.left);
    let top = a.top.max(b.top);
    let right = a.right.min(b.right);
    let bottom = a.bottom.min(b.bottom);
    if right > left && bottom > top {
        Some(ScreenRect {
            left,
            top,
            right,
            bottom,
        })
    } else {
        None
    }
}

/// Detects X11 HiDPI scale factor from `GDK_SCALE`, `QT_SCALE_FACTOR`, or root `RESOURCE_MANAGER` `Xft.dpi`.
pub fn detect_x11_dpi_scale(conn: &RustConnection, root: Window) -> f32 {
    let gdk = std::env::var("GDK_SCALE").ok();
    let qt = std::env::var("QT_SCALE_FACTOR").ok();
    let xft = conn
        .get_property(
            false,
            root,
            AtomEnum::RESOURCE_MANAGER,
            AtomEnum::STRING,
            0,
            16 * 1024,
        )
        .ok()
        .and_then(|c| c.reply().ok())
        .and_then(|r| {
            if r.value.is_empty() {
                None
            } else {
                parse_xft_dpi_scale(&String::from_utf8_lossy(&r.value))
            }
        });
    resolve_linux_dpi_scale(gdk.as_deref(), qt.as_deref(), xft)
}

pub fn query_monitors(conn: &RustConnection, screen_num: usize) -> Vec<MonitorBounds> {
    let screen = &conn.setup().roots[screen_num];
    let root = screen.root;
    let dpi_scale = detect_x11_dpi_scale(conn, root);
    let fallback_rect = ScreenRect {
        left: 0,
        top: 0,
        right: screen.width_in_pixels as i32,
        bottom: screen.height_in_pixels as i32,
    };
    let workarea = read_net_workarea(conn, root);

    let mut monitors = Vec::new();
    let has_randr = conn
        .extension_information(randr::X11_EXTENSION_NAME)
        .ok()
        .flatten()
        .is_some();

    if has_randr && randr::query_version(conn, 1, 5).is_ok() {
        if let Ok(res_cookie) = randr::get_screen_resources_current(conn, root) {
            if let Ok(res) = res_cookie.reply() {
                for &crtc in &res.crtcs {
                    if let Ok(info_cookie) = randr::get_crtc_info(conn, crtc, res.config_timestamp) {
                        if let Ok(info) = info_cookie.reply() {
                            if info.width > 0 && info.height > 0 {
                                let mr = ScreenRect {
                                    left: info.x as i32,
                                    top: info.y as i32,
                                    right: info.x as i32 + info.width as i32,
                                    bottom: info.y as i32 + info.height as i32,
                                };
                                let wr = workarea
                                    .and_then(|wa| intersect_rects(mr, wa))
                                    .unwrap_or(mr);
                                monitors.push(MonitorBounds {
                                    monitor_rect: mr,
                                    work_rect: wr,
                                    dpi_scale,
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    if monitors.is_empty() {
        monitors.push(MonitorBounds {
            monitor_rect: fallback_rect,
            work_rect: workarea.unwrap_or(fallback_rect),
            dpi_scale,
        });
    }
    monitors
}

pub fn query_pointer_pos(conn: &RustConnection, root: Window) -> Option<ScreenPoint> {
    let reply = conn.query_pointer(root).ok()?.reply().ok()?;
    Some(ScreenPoint {
        x: reply.root_x as i32,
        y: reply.root_y as i32,
    })
}

pub fn is_foreground_window_fullscreen(conn: &RustConnection, root: Window) -> bool {
    let Some(active_atom) = intern_atom(conn, "_NET_ACTIVE_WINDOW") else {
        return false;
    };
    let Some(wm_state) = intern_atom(conn, "_NET_WM_STATE") else {
        return false;
    };
    let Some(fs_atom) = intern_atom(conn, "_NET_WM_STATE_FULLSCREEN") else {
        return false;
    };
    let Ok(cookie) = conn.get_property(false, root, active_atom, AtomEnum::WINDOW, 0, 1) else {
        return false;
    };
    let Ok(reply) = cookie.reply() else {
        return false;
    };
    let win = {
        let out = reply.value32().and_then(|mut it| it.next());
        out.unwrap_or(0)
    };
    if win == 0 {
        return false;
    }
    let Ok(sc) = conn.get_property(false, win, wm_state, AtomEnum::ATOM, 0, 32) else {
        return false;
    };
    let Ok(sr) = sc.reply() else {
        return false;
    };
    sr.value32()
        .is_some_and(|mut it| it.any(|a| a == fs_atom))
}

pub fn activate_window(
    conn: &RustConnection,
    root: Window,
    target: NativeWindowHandle,
) -> bool {
    if !target.is_valid() {
        return false;
    }
    let win = target.raw() as Window;
    if let Some(active_atom) = intern_atom(conn, "_NET_ACTIVE_WINDOW") {
        let ev = ClientMessageEvent {
            response_type: CLIENT_MESSAGE_EVENT,
            format: 32,
            sequence: 0,
            window: win,
            type_: active_atom,
            data: [1u32, 0, 0, 0, 0].into(),
        };
        let _ = conn.send_event(
            false,
            root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            ev,
        );
    }
    let _ = conn.set_input_focus(InputFocus::POINTER_ROOT, win, x11rb::CURRENT_TIME);
    conn.flush().is_ok()
}
