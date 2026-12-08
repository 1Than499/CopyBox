use std::ffi::c_void;
use std::mem::size_of;
use std::path::Path;

use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, HWND, POINT, RECT};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMSBT_MAINWINDOW, DWMSBT_NONE, DWMSBT_TRANSIENTWINDOW,
    DWMWCP_DONOTROUND, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW,
    PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Shell::{
    SHQueryUserNotificationState, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, BringWindowToTop, GetClassNameW, GetCursorPos, GetForegroundWindow,
    GetGUIThreadInfo, GetWindowLongPtrW, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId,
    IsIconic, SetForegroundWindow, SetWindowLongPtrW, ShowWindow, ASFW_ANY, GUITHREADINFO,
    GWL_EXSTYLE, SW_RESTORE, SW_SHOW, WS_EX_NOACTIVATE,
};

#[derive(Debug, Clone, Copy)]
pub struct MonitorBounds {
    pub monitor_rect: RECT,
    pub work_rect: RECT,
    pub dpi_scale_x: f64,
    pub dpi_scale_y: f64,
}

pub fn get_cursor_pos() -> Option<POINT> {
    unsafe {
        let mut pt = POINT::default();
        if GetCursorPos(&mut pt).is_ok() {
            Some(pt)
        } else {
            None
        }
    }
}

pub fn get_window_rect(hwnd: HWND) -> Option<RECT> {
    unsafe {
        let mut rc = RECT::default();
        if GetWindowRect(hwnd, &mut rc).is_ok() {
            Some(rc)
        } else {
            None
        }
    }
}

pub fn get_monitor_bounds_at_point(pt: POINT) -> MonitorBounds {
    unsafe {
        let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !hmon.is_invalid() && GetMonitorInfoW(hmon, &mut mi).as_bool() {
            let (mut dx, mut dy) = (96u32, 96u32);
            let _ = GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            let sx = if dx > 0 { dx as f64 / 96.0 } else { 1.0 };
            let sy = if dy > 0 { dy as f64 / 96.0 } else { 1.0 };
            return MonitorBounds {
                monitor_rect: mi.rcMonitor,
                work_rect: mi.rcWork,
                dpi_scale_x: sx,
                dpi_scale_y: sy,
            };
        }
        get_target_monitor_bounds("Primary")
    }
}

/// Fast (< 0.05ms), non-blocking probe for the active text caret screen position in the foreground app.
/// Uses `GetGUIThreadInfo` + `ClientToScreen` (never attaches thread input or blocks on hung apps).
/// Returns `None` for apps that do not expose a Win32 caret (e.g. games, some Electron/WebGL views).
pub fn get_active_text_caret_screen_pos() -> Option<POINT> {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return None;
        }
        let mut pid = 0u32;
        let tid = GetWindowThreadProcessId(fg, Some(&mut pid));
        if tid == 0 || pid == GetCurrentProcessId() {
            return None;
        }
        let mut gui = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if GetGUIThreadInfo(tid, &mut gui).is_err() {
            return None;
        }
        if gui.hwndCaret.0.is_null() {
            return None;
        }
        let rc = gui.rcCaret;
        if rc.left == 0 && rc.top == 0 && rc.right == 0 && rc.bottom == 0 {
            return None;
        }
        let mut pt = POINT {
            x: rc.left,
            y: rc.bottom.max(rc.top),
        };
        if !ClientToScreen(gui.hwndCaret, &mut pt).as_bool() {
            return None;
        }
        // Sanity check: caret must fall within (or closely near) the foreground window bounds
        if let Some(fg_rc) = get_window_rect(fg) {
            let pad = 64;
            if pt.x < fg_rc.left - pad
                || pt.x > fg_rc.right + pad
                || pt.y < fg_rc.top - pad
                || pt.y > fg_rc.bottom + pad
            {
                return None;
            }
        }
        Some(pt)
    }
}

/// Resolves the wakeup anchor point for `Cursor` mode: prefers active text caret if enabled and valid,
/// falling back cleanly with zero delay to the current mouse cursor position.
pub fn resolve_cursor_wakeup_anchor(prefer_caret: bool) -> (POINT, bool) {
    if prefer_caret {
        if let Some(caret) = get_active_text_caret_screen_pos() {
            return (caret, true);
        }
    }
    let pt = get_cursor_pos().unwrap_or(POINT { x: 400, y: 300 });
    (pt, false)
}

/// Pure geometric placement for `Cursor` popup inside a monitor's `work_rect` with smart edge flipping
/// and guaranteed anti-clip clamping.
pub fn compute_cursor_popup_rect_in_bounds(
    anchor_pt: POINT,
    mon: MonitorBounds,
    dip_w: f32,
    dip_h: f32,
    center_on_anchor: bool,
) -> (i32, i32, i32, i32) {
    let dpi = mon.dpi_scale_x.max(1.0) as f32;
    let wr = mon.work_rect;
    let margin = (8.0 * dpi).round() as i32;
    let max_w = (wr.right - wr.left - margin * 2).max(260);
    let max_h = (wr.bottom - wr.top - margin * 2).max(260);
    let w = ((dip_w * dpi).round() as i32).clamp(260, max_w);
    let h = ((dip_h * dpi).round() as i32).clamp(260, max_h);

    let (mut x, mut y) = if center_on_anchor {
        (anchor_pt.x - w / 2, anchor_pt.y - h / 2)
    } else {
        let off_x = (12.0 * dpi).round() as i32;
        let off_y = (14.0 * dpi).round() as i32;
        let mut px = anchor_pt.x + off_x;
        let mut py = anchor_pt.y + off_y;
        if px + w > wr.right - margin {
            px = anchor_pt.x - w - off_x;
        }
        if py + h > wr.bottom - margin {
            py = anchor_pt.y - h - off_y;
        }
        (px, py)
    };

    let min_x = wr.left + margin;
    let max_x = (wr.right - margin - w).max(min_x);
    let min_y = wr.top + margin;
    let max_y = (wr.bottom - margin - h).max(min_y);
    x = x.clamp(min_x, max_x);
    y = y.clamp(min_y, max_y);
    (x, y, w, h)
}

pub fn compute_cursor_popup_rect(
    anchor_pt: POINT,
    dip_w: f32,
    dip_h: f32,
    center_on_anchor: bool,
) -> (MonitorBounds, i32, i32, i32, i32) {
    let mon = get_monitor_bounds_at_point(anchor_pt);
    let (x, y, w, h) = compute_cursor_popup_rect_in_bounds(anchor_pt, mon, dip_w, dip_h, center_on_anchor);
    (mon, x, y, w, h)
}

pub fn get_target_monitor_bounds(strategy: &str) -> MonitorBounds {
    unsafe {
        let hmon = if strategy.eq_ignore_ascii_case("Primary") {
            MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY)
        } else if let Some(pt) = get_cursor_pos() {
            MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST)
        } else {
            MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY)
        };

        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !hmon.is_invalid() && GetMonitorInfoW(hmon, &mut mi).as_bool() {
            let (mut dx, mut dy) = (96u32, 96u32);
            let _ = GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            let sx = if dx > 0 { dx as f64 / 96.0 } else { 1.0 };
            let sy = if dy > 0 { dy as f64 / 96.0 } else { 1.0 };
            return MonitorBounds {
                monitor_rect: mi.rcMonitor,
                work_rect: mi.rcWork,
                dpi_scale_x: sx,
                dpi_scale_y: sy,
            };
        }

        let fallback = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        MonitorBounds {
            monitor_rect: fallback,
            work_rect: fallback,
            dpi_scale_x: 1.0,
            dpi_scale_y: 1.0,
        }
    }
}

pub fn is_foreground_fullscreen_or_game() -> bool {
    unsafe {
        if let Ok(state) = SHQueryUserNotificationState() {
            if state == QUNS_RUNNING_D3D_FULL_SCREEN || state == QUNS_PRESENTATION_MODE {
                return true;
            }
        }

        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return false;
        }

        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, Some(&mut pid));
        if pid == GetCurrentProcessId() {
            return false;
        }

        let mut cls_buf = [0u16; 64];
        let cls_len = GetClassNameW(fg, &mut cls_buf) as usize;
        if cls_len > 0 {
            let cls = String::from_utf16_lossy(&cls_buf[..cls_len]);
            if cls.eq_ignore_ascii_case("Progman")
                || cls.eq_ignore_ascii_case("WorkerW")
                || cls.eq_ignore_ascii_case("Shell_TrayWnd")
                || cls.eq_ignore_ascii_case("Shell_SecondaryTrayWnd")
            {
                return false;
            }
        }

        let mut wr = RECT::default();
        if GetWindowRect(fg, &mut wr).is_err() {
            return false;
        }
        if wr.right <= wr.left || wr.bottom <= wr.top {
            return false;
        }

        let hmon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !hmon.is_invalid() && GetMonitorInfoW(hmon, &mut mi).as_bool() {
            let m = mi.rcMonitor;
            if wr.left <= m.left && wr.top <= m.top && wr.right >= m.right && wr.bottom >= m.bottom
            {
                return true;
            }
        }
        false
    }
}

pub fn apply_window_backdrop(hwnd: HWND, backdrop_mode: &str, is_dark: bool, rounded: bool) {
    if hwnd.0.is_null() {
        return;
    }
    unsafe {
        let dark_val: u32 = if is_dark { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark_val as *const u32 as *const c_void,
            size_of::<u32>() as u32,
        );

        let corner = if rounded {
            DWMWCP_ROUND
        } else {
            DWMWCP_DONOTROUND
        };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const c_void,
            size_of::<u32>() as u32,
        );

        let bt = if backdrop_mode.eq_ignore_ascii_case("Mica") {
            DWMSBT_MAINWINDOW
        } else if backdrop_mode.eq_ignore_ascii_case("Acrylic") {
            DWMSBT_TRANSIENTWINDOW
        } else {
            DWMSBT_NONE
        };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &bt as *const _ as *const c_void,
            size_of::<u32>() as u32,
        );
    }
}

pub fn set_no_activate(hwnd: HWND) {
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | (WS_EX_NOACTIVATE.0 as isize));
    }
}

pub fn get_foreground_window_info() -> (String, String) {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return ("Unknown".to_string(), "Unknown".to_string());
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, Some(&mut pid));

        let mut proc_name = String::from("Unknown");
        if pid > 0 {
            if let Ok(hproc) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                let mut buf = [0u16; 512];
                let mut len = buf.len() as u32;
                if QueryFullProcessImageNameW(
                    hproc,
                    PROCESS_NAME_WIN32,
                    PWSTR(buf.as_mut_ptr()),
                    &mut len,
                )
                .is_ok()
                    && len > 0
                {
                    let full = String::from_utf16_lossy(&buf[..len as usize]);
                    if let Some(stem) = Path::new(&full).file_stem() {
                        proc_name = stem.to_string_lossy().into_owned();
                    }
                }
                let _ = CloseHandle(hproc);
            }
        }

        let mut title_buf = [0u16; 256];
        let tlen = GetWindowTextW(fg, &mut title_buf) as usize;
        let title = if tlen > 0 {
            String::from_utf16_lossy(&title_buf[..tlen])
        } else {
            proc_name.clone()
        };

        (title, proc_name)
    }
}

pub fn bring_window_to_front(target: HWND) {
    if target.0.is_null() {
        return;
    }
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        if IsIconic(target).as_bool() {
            let _ = ShowWindow(target, SW_RESTORE);
        } else {
            let _ = ShowWindow(target, SW_SHOW);
        }

        let fg = GetForegroundWindow();
        let fg_tid = if !fg.0.is_null() {
            GetWindowThreadProcessId(fg, None)
        } else {
            0
        };
        let cur_tid = GetCurrentThreadId();
        let target_tid = GetWindowThreadProcessId(target, None);

        let attach_fg = fg_tid != 0 && fg_tid != cur_tid;
        let attach_tgt = target_tid != 0 && target_tid != cur_tid && target_tid != fg_tid;

        if attach_fg {
            let _ = windows::Win32::System::Threading::AttachThreadInput(cur_tid, fg_tid, true);
        }
        if attach_tgt {
            let _ = windows::Win32::System::Threading::AttachThreadInput(cur_tid, target_tid, true);
        }

        let _ = BringWindowToTop(target);
        let _ = SetForegroundWindow(target);

        if attach_tgt {
            let _ = windows::Win32::System::Threading::AttachThreadInput(cur_tid, target_tid, false);
        }
        if attach_fg {
            let _ = windows::Win32::System::Threading::AttachThreadInput(cur_tid, fg_tid, false);
        }
    }
}
