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
    GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTOPRIMARY,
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
    GetWindowLongPtrW, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
    SetForegroundWindow, SetWindowLongPtrW, ShowWindow, ASFW_ANY, GWL_EXSTYLE, SW_RESTORE, SW_SHOW,
    WS_EX_NOACTIVATE,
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
