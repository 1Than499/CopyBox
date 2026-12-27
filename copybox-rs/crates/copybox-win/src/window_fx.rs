use std::ffi::c_void;
use std::mem::size_of;
use std::path::Path;
use std::sync::OnceLock;

use windows::core::{s, w, PWSTR};
use windows::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DwmSetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS,
    DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMSBT_MAINWINDOW, DWMSBT_NONE, DWMSBT_TRANSIENTWINDOW, DWMWCP_DONOTROUND, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, EnumDisplayMonitors, GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow,
    HDC, HMONITOR, MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW,
    PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Shell::{
    SHQueryUserNotificationState, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, BringWindowToTop, EnumChildWindows, GetAncestor, GetClassNameW,
    GetCursorPos, GetForegroundWindow, GetGUIThreadInfo, GetParent, GetWindow,
    GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, IsZoomed,
    SetForegroundWindow, ShowWindow, SystemParametersInfoW, ASFW_ANY, GA_ROOT,
    GUITHREADINFO, GUI_INMENUMODE, GUI_POPUPMENUMODE, GWL_EXSTYLE, GWL_STYLE, GW_HWNDPREV,
    SPI_GETWHEELSCROLLLINES, SW_RESTORE, SW_SHOW, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    WINDOW_LONG_PTR_INDEX, WS_CAPTION, WS_EX_NOACTIVATE, WS_THICKFRAME,
};

/// Cross-architecture `GetWindowLongPtrW` wrapper for x64 and x86 (32-bit Windows).
/// On 32-bit Windows, Win32 defines `GetWindowLongPtrW` as a C macro alias to `GetWindowLongW`,
/// so the `windows` crate only exports `GetWindowLongW` on `target_pointer_width = "32"`.
#[inline]
pub unsafe fn get_window_long_ptr(hwnd: HWND, index: WINDOW_LONG_PTR_INDEX) -> isize {
    #[cfg(target_pointer_width = "64")]
    {
        windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(hwnd, index)
    }
    #[cfg(target_pointer_width = "32")]
    {
        windows::Win32::UI::WindowsAndMessaging::GetWindowLongW(hwnd, index) as isize
    }
}

/// Cross-architecture `SetWindowLongPtrW` wrapper for x64 and x86 (32-bit Windows).
#[inline]
pub unsafe fn set_window_long_ptr(
    hwnd: HWND,
    index: WINDOW_LONG_PTR_INDEX,
    new_long: isize,
) -> isize {
    #[cfg(target_pointer_width = "64")]
    {
        windows::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(hwnd, index, new_long)
    }
    #[cfg(target_pointer_width = "32")]
    {
        windows::Win32::UI::WindowsAndMessaging::SetWindowLongW(hwnd, index, new_long as i32)
            as isize
    }
}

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

pub fn get_monitor_bounds_for_window(hwnd: HWND) -> MonitorBounds {
    unsafe {
        if !hwnd.0.is_null() {
            let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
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
        }
        get_target_monitor_bounds("Primary")
    }
}

unsafe extern "system" fn enum_monitors_proc(
    hmon: HMONITOR,
    _hdc: HDC,
    _lprc: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    if lparam.0 != 0 {
        let out = &mut *(lparam.0 as *mut Vec<RECT>);
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !hmon.is_invalid() && GetMonitorInfoW(hmon, &mut mi).as_bool() {
            out.push(mi.rcMonitor);
        }
    }
    BOOL(1)
}

/// Enumerates physical monitor rectangles across the virtual desktop.
pub fn enumerate_monitor_rects() -> Vec<RECT> {
    let mut rects: Vec<RECT> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(enum_monitors_proc),
            LPARAM(&mut rects as *mut Vec<RECT> as isize),
        );
    }
    rects
}

#[inline]
fn rects_intersect(a: RECT, b: RECT) -> bool {
    a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top
}

#[inline]
fn rects_equal(a: RECT, b: RECT) -> bool {
    a.left == b.left && a.top == b.top && a.right == b.right && a.bottom == b.bottom
}

/// Pure multi-monitor seam classifier: returns true when `candidate` (e.g. a Sidebar's offscreen
/// slide origin/destination rect) would physically enter ANY display other than `owner_monitor`.
/// When true, Sidebar MUST fade in-place inside `owner_monitor` instead of sliding across the
/// shared monitor bezel onto the neighboring screen.
pub fn rect_intersects_any_other_monitor(
    candidate: RECT,
    owner_monitor: RECT,
    all_monitors: &[RECT],
) -> bool {
    all_monitors
        .iter()
        .copied()
        .any(|m| !rects_equal(m, owner_monitor) && rects_intersect(candidate, m))
}

/// Live multi-monitor check whether `candidate` overlaps any monitor other than `owner_monitor`.
pub fn does_rect_intersect_other_monitor(candidate: RECT, owner_monitor: RECT) -> bool {
    let monitors = enumerate_monitor_rects();
    if monitors.len() <= 1 {
        return false;
    }
    rect_intersects_any_other_monitor(candidate, owner_monitor, &monitors)
}

/// Pure validator for Win32 `GUITHREADINFO::rcCaret` rectangles so synthetic/bogus carets
/// reported by Electron/Chromium/WeChat (e.g. `(0,0,1,1)` at root top-left or huge viewport rects)
/// never hijack Cursor mode into jumping to a corner instead of following the real mouse cursor.
pub fn is_plausible_caret_rect(rc: RECT, caret_is_root_hwnd: bool) -> bool {
    let w = rc.right - rc.left;
    let h = rc.bottom - rc.top;
    if w < 0 || h < 0 {
        return false;
    }
    if rc.left == 0 && rc.top == 0 && rc.right == 0 && rc.bottom == 0 {
        return false;
    }
    // Real text carets are narrow bars/blocks, never huge panels
    if w > 48 || h > 160 {
        return false;
    }
    // Reject degenerate 1x1 / 2x2 origin stubs
    if rc.left == 0 && rc.top == 0 && w <= 2 && h <= 2 {
        return false;
    }
    // Reject root-window (0,0) synthetic Electron/Chromium carets (real child inputs have hwndCaret != fg or y > 2)
    if caret_is_root_hwnd && rc.left <= 2 && rc.top <= 2 {
        return false;
    }
    true
}

/// Fast (< 0.05ms), non-blocking probe for the active text caret screen position & height in the
/// foreground app (`(bottom_left_screen_pt, caret_height_px)`).
/// Uses `GetGUIThreadInfo` + `ClientToScreen` (never attaches thread input or blocks on hung apps).
pub fn get_active_text_caret_anchor() -> Option<(POINT, i32)> {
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
        if !is_plausible_caret_rect(rc, gui.hwndCaret == fg) {
            return None;
        }
        let caret_h = (rc.bottom - rc.top).clamp(14, 72);
        let mut pt = POINT {
            x: rc.left,
            y: rc.bottom.max(rc.top),
        };
        if !ClientToScreen(gui.hwndCaret, &mut pt).as_bool() {
            return None;
        }
        // Strict sanity check: caret must fall inside the foreground window bounds (tiny 16px tolerance)
        if let Some(fg_rc) = get_window_rect(fg) {
            let pad = 16;
            if pt.x < fg_rc.left - pad
                || pt.x > fg_rc.right + pad
                || pt.y < fg_rc.top - pad
                || pt.y > fg_rc.bottom + pad
            {
                return None;
            }
        }
        Some((pt, caret_h))
    }
}

pub fn get_active_text_caret_screen_pos() -> Option<POINT> {
    get_active_text_caret_anchor().map(|(pt, _)| pt)
}

/// Resolves the wakeup anchor point for `Cursor` mode: prefers active text caret if enabled and valid,
/// returning `(anchor_pt, caret_height_px_if_caret)` and falling back cleanly to the mouse cursor.
pub fn resolve_cursor_wakeup_anchor_ex(prefer_caret: bool) -> (POINT, Option<i32>) {
    if prefer_caret {
        if let Some((caret, caret_h)) = get_active_text_caret_anchor() {
            return (caret, Some(caret_h));
        }
    }
    let pt = get_cursor_pos().unwrap_or(POINT { x: 400, y: 300 });
    (pt, None)
}

/// Resolves the wakeup anchor point for `Cursor` mode: prefers active text caret if enabled and valid,
/// falling back cleanly with zero delay to the current mouse cursor position.
pub fn resolve_cursor_wakeup_anchor(prefer_caret: bool) -> (POINT, bool) {
    let (pt, ch) = resolve_cursor_wakeup_anchor_ex(prefer_caret);
    (pt, ch.is_some())
}

/// Windows `WHEEL_PAGESCROLL` sentinel (`0xFFFFFFFF`) returned by `SPI_GETWHEELSCROLLLINES`
/// when the user selects "One screen at a time" in Windows Mouse Settings.
pub const WHEEL_PAGESCROLL_SENTINEL: u32 = u32::MAX;

/// Queries Windows `SPI_GETWHEELSCROLLLINES` (`Settings -> Mouse -> Lines to scroll each time`).
/// Returns `WHEEL_PAGESCROLL_SENTINEL` (`0xFFFFFFFF`) for page-scroll mode, `0` if wheel scrolling
/// is disabled, or defaults to `3` if the Win32 query fails.
pub fn get_system_wheel_scroll_lines() -> u32 {
    let mut lines: u32 = 3;
    unsafe {
        if SystemParametersInfoW(
            SPI_GETWHEELSCROLLLINES,
            0,
            Some(&mut lines as *mut u32 as *mut c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
        {
            return lines;
        }
    }
    3
}

/// Converts a mouse wheel notch delta (`+1.0` = scroll up, `-1.0` = scroll down) into a scroll
/// offset delta in DIPs, honoring Windows `SPI_GETWHEELSCROLLLINES` (including `WHEEL_PAGESCROLL`).
/// At the Windows default of 3 lines/notch this yields the exact historical `46.0 DIP/notch` feel.
pub fn compute_wheel_scroll_step_dip(
    delta_notches: f32,
    system_lines: u32,
    viewport_h_dip: f32,
) -> f32 {
    if !delta_notches.is_finite() || delta_notches == 0.0 || system_lines == 0 {
        return 0.0;
    }
    if system_lines == WHEEL_PAGESCROLL_SENTINEL {
        let page_step = (viewport_h_dip * 0.85).clamp(160.0, 680.0);
        return -delta_notches * page_step;
    }
    let clamped_lines = system_lines.clamp(1, 100) as f32;
    let dip_per_line = 46.0 / 3.0;
    -delta_notches * dip_per_line * clamped_lines
}

/// Popup anchor alignment strategy for Cursor Follow mode (`CursorAnchor` setting).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorAnchorMode {
    /// Appears adjacent below-right of the cursor/caret, flipping when near monitor edges.
    NearCursor,
    /// Appears to the right of the cursor/caret, vertically centered on it (flips left near right edge).
    RightCenter,
    /// Centered directly over the cursor/caret.
    CenterOnCursor,
    /// Appears at a user-picked fixed screen position (clamped safely to monitor work area).
    CustomPosition,
}

impl CursorAnchorMode {
    pub fn from_setting(raw: &str) -> Self {
        if raw.eq_ignore_ascii_case("CustomPosition") || raw.eq_ignore_ascii_case("Custom") {
            Self::CustomPosition
        } else if raw.eq_ignore_ascii_case("CenterOnCursor") {
            Self::CenterOnCursor
        } else if raw.eq_ignore_ascii_case("RightCenterOfCursor")
            || raw.eq_ignore_ascii_case("RightCenter")
        {
            Self::RightCenter
        } else {
            Self::NearCursor
        }
    }
}

/// Pure geometric placement for user-saved custom fixed popup coordinates inside a monitor's
/// `work_rect`: preserves exact pixel-accurate placement (including screen edges & negative
/// secondary-monitor coordinates) while clamping cleanly inside `work_rect` if display resolution
/// changed or a secondary monitor was unplugged.
pub fn compute_cursor_custom_popup_rect_in_bounds(
    saved_pos: POINT,
    mon: MonitorBounds,
    dip_w: f32,
    dip_h: f32,
) -> (i32, i32, i32, i32) {
    let dpi = mon.dpi_scale_x.max(1.0) as f32;
    let wr = mon.work_rect;
    let max_w = (wr.right - wr.left).max(220);
    let max_h = (wr.bottom - wr.top).max(220);
    let w = ((dip_w * dpi).round() as i32).clamp(220, max_w);
    let h = ((dip_h * dpi).round() as i32).clamp(220, max_h);
    let min_x = wr.left;
    let max_x = (wr.right - w).max(min_x);
    let min_y = wr.top;
    let max_y = (wr.bottom - h).max(min_y);
    let x = saved_pos.x.clamp(min_x, max_x);
    let y = saved_pos.y.clamp(min_y, max_y);
    (x, y, w, h)
}

pub fn compute_cursor_custom_popup_rect(
    saved_pos: POINT,
    dip_w: f32,
    dip_h: f32,
) -> (MonitorBounds, i32, i32, i32, i32) {
    let mon = get_monitor_bounds_at_point(saved_pos);
    let (x, y, w, h) = compute_cursor_custom_popup_rect_in_bounds(saved_pos, mon, dip_w, dip_h);
    (mon, x, y, w, h)
}

/// Pure geometric placement for `Cursor` popup inside a monitor's `work_rect` supporting
/// `NearCursor`, `RightCenter` (right of cursor, vertically centered, auto-flipping left near
/// right edge without covering the caret/cursor), and `CenterOnCursor`, with caret line-height
/// preservation and guaranteed anti-clip clamping across mixed-DPI multi-monitor setups.
pub fn compute_cursor_popup_rect_for_anchor_in_bounds(
    anchor_pt: POINT,
    caret_height_px: Option<i32>,
    mon: MonitorBounds,
    dip_w: f32,
    dip_h: f32,
    anchor_mode: CursorAnchorMode,
) -> (i32, i32, i32, i32) {
    let dpi = mon.dpi_scale_x.max(1.0) as f32;
    let wr = mon.work_rect;
    let margin = (8.0 * dpi).round() as i32;
    let max_w = (wr.right - wr.left - margin * 2).max(220);
    let max_h = (wr.bottom - wr.top - margin * 2).max(220);
    let w = ((dip_w * dpi).round() as i32).clamp(220, max_w);
    let h = ((dip_h * dpi).round() as i32).clamp(220, max_h);

    let (mut x, mut y) = match anchor_mode {
        CursorAnchorMode::CenterOnCursor => (anchor_pt.x - w / 2, anchor_pt.y - h / 2),
        CursorAnchorMode::RightCenter => {
            let off_x = if caret_height_px.is_some() {
                (10.0 * dpi).round() as i32
            } else {
                (14.0 * dpi).round() as i32
            };
            let mut px = anchor_pt.x + off_x;
            if px + w > wr.right - margin {
                px = anchor_pt.x - w - off_x;
            }
            let mid_y = anchor_pt.y - caret_height_px.unwrap_or(0).max(0) / 2;
            let py = mid_y - h / 2;
            (px, py)
        }
        CursorAnchorMode::NearCursor | CursorAnchorMode::CustomPosition => {
            let off_x = if caret_height_px.is_some() {
                (6.0 * dpi).round() as i32
            } else {
                (12.0 * dpi).round() as i32
            };
            let off_y = if caret_height_px.is_some() {
                (8.0 * dpi).round() as i32
            } else {
                (14.0 * dpi).round() as i32
            };
            let mut px = anchor_pt.x + off_x;
            let mut py = anchor_pt.y + off_y;
            if px + w > wr.right - margin {
                px = anchor_pt.x - w - off_x;
            }
            if py + h > wr.bottom - margin {
                let line_clear = caret_height_px.unwrap_or(0).max(0);
                py = anchor_pt.y - line_clear - h - off_y;
            }
            (px, py)
        }
    };

    let min_x = wr.left + margin;
    let max_x = (wr.right - margin - w).max(min_x);
    let min_y = wr.top + margin;
    let max_y = (wr.bottom - margin - h).max(min_y);
    x = x.clamp(min_x, max_x);
    y = y.clamp(min_y, max_y);
    (x, y, w, h)
}

pub fn compute_cursor_popup_rect_for_anchor(
    anchor_pt: POINT,
    caret_height_px: Option<i32>,
    dip_w: f32,
    dip_h: f32,
    anchor_mode: CursorAnchorMode,
) -> (MonitorBounds, i32, i32, i32, i32) {
    let mon = get_monitor_bounds_at_point(anchor_pt);
    let (x, y, w, h) = compute_cursor_popup_rect_for_anchor_in_bounds(
        anchor_pt,
        caret_height_px,
        mon,
        dip_w,
        dip_h,
        anchor_mode,
    );
    (mon, x, y, w, h)
}

/// Pure geometric placement for `Cursor` popup inside a monitor's `work_rect` with smart edge flipping,
/// caret line-height preservation (so flipping upward never covers the line you're typing on),
/// and guaranteed anti-clip clamping across mixed-DPI multi-monitor setups.
pub fn compute_cursor_popup_rect_in_bounds_ex(
    anchor_pt: POINT,
    caret_height_px: Option<i32>,
    mon: MonitorBounds,
    dip_w: f32,
    dip_h: f32,
    center_on_anchor: bool,
) -> (i32, i32, i32, i32) {
    let mode = if center_on_anchor {
        CursorAnchorMode::CenterOnCursor
    } else {
        CursorAnchorMode::NearCursor
    };
    compute_cursor_popup_rect_for_anchor_in_bounds(
        anchor_pt,
        caret_height_px,
        mon,
        dip_w,
        dip_h,
        mode,
    )
}

pub fn compute_cursor_popup_rect_in_bounds(
    anchor_pt: POINT,
    mon: MonitorBounds,
    dip_w: f32,
    dip_h: f32,
    center_on_anchor: bool,
) -> (i32, i32, i32, i32) {
    compute_cursor_popup_rect_in_bounds_ex(anchor_pt, None, mon, dip_w, dip_h, center_on_anchor)
}

pub fn compute_cursor_popup_rect_with_caret(
    anchor_pt: POINT,
    caret_height_px: Option<i32>,
    dip_w: f32,
    dip_h: f32,
    center_on_anchor: bool,
) -> (MonitorBounds, i32, i32, i32, i32) {
    let mon = get_monitor_bounds_at_point(anchor_pt);
    let (x, y, w, h) = compute_cursor_popup_rect_in_bounds_ex(
        anchor_pt,
        caret_height_px,
        mon,
        dip_w,
        dip_h,
        center_on_anchor,
    );
    (mon, x, y, w, h)
}

pub fn compute_cursor_popup_rect(
    anchor_pt: POINT,
    dip_w: f32,
    dip_h: f32,
    center_on_anchor: bool,
) -> (MonitorBounds, i32, i32, i32, i32) {
    compute_cursor_popup_rect_with_caret(anchor_pt, None, dip_w, dip_h, center_on_anchor)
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
        let fg = GetForegroundWindow();
        if fg.0.is_null() || !IsWindowVisible(fg).as_bool() || IsIconic(fg).as_bool() {
            return false;
        }

        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, Some(&mut pid));
        if pid == GetCurrentProcessId() {
            return false;
        }

        if let Ok(state) = SHQueryUserNotificationState() {
            if state == QUNS_RUNNING_D3D_FULL_SCREEN || state == QUNS_PRESENTATION_MODE {
                return true;
            }
        }

        let mut cls_buf = [0u8; 128];
        if let Some(cls) = get_window_class_ascii_stack(fg, &mut cls_buf) {
            if cls.eq_ignore_ascii_case("Progman")
                || cls.eq_ignore_ascii_case("WorkerW")
                || cls.eq_ignore_ascii_case("Shell_TrayWnd")
                || cls.eq_ignore_ascii_case("Shell_SecondaryTrayWnd")
            {
                return false;
            }
        }

        // Exclude ordinary titled resizable windows (e.g. maximized browsers/IDEs on secondary
        // monitors or auto-hide taskbar setups) — real fullscreen games/players drop WS_CAPTION/THICKFRAME.
        let style = get_window_long_ptr(fg, GWL_STYLE) as u32;
        if (style & WS_CAPTION.0) == WS_CAPTION.0 && (style & WS_THICKFRAME.0) != 0 {
            return false;
        }

        // Use DWMWA_EXTENDED_FRAME_BOUNDS so invisible 7-8px DWM shadow borders never inflate a
        // maximized window beyond rcMonitor into a false fullscreen trigger.
        let mut wr = RECT::default();
        let got_dwm = DwmGetWindowAttribute(
            fg,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut wr as *mut RECT as *mut c_void,
            size_of::<RECT>() as u32,
        )
        .is_ok();
        if !got_dwm && GetWindowRect(fg, &mut wr).is_err() {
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
            let w_rect = mi.rcWork;
            // Frameless maximized desktop apps (e.g. VS Code / Chrome / Electron) with an auto-hide
            // taskbar have IsZoomed == true AND rcWork == rcMonitor; do not confuse them with games!
            if IsZoomed(fg).as_bool()
                && w_rect.left == m.left
                && w_rect.top == m.top
                && w_rect.right == m.right
                && w_rect.bottom == m.bottom
            {
                return false;
            }
            if wr.left <= m.left && wr.top <= m.top && wr.right >= m.right && wr.bottom >= m.bottom
            {
                return true;
            }
        }
        false
    }
}

#[repr(C)]
struct RtlOsVersionInfoW {
    dw_os_version_info_size: u32,
    dw_major_version: u32,
    dw_minor_version: u32,
    dw_build_number: u32,
    dw_platform_id: u32,
    sz_csd_version: [u16; 128],
}

/// Returns the true Windows OS build number via `ntdll!RtlGetVersion` (cached once per process,
/// unaffected by `GetVersionEx` compatibility manifest shims).
/// Examples: Win10 1809 / LTSC 2019 = 17763, Win10 2004..22H2 = 19041..19045,
/// Win11 21H2 = 22000, Win11 22H2+ = 22621+.
pub fn get_windows_build_number() -> u32 {
    static BUILD: OnceLock<u32> = OnceLock::new();
    *BUILD.get_or_init(|| unsafe {
        type RtlGetVersionFn = unsafe extern "system" fn(*mut RtlOsVersionInfoW) -> i32;
        let Ok(ntdll) = GetModuleHandleW(w!("ntdll.dll")) else {
            return 0;
        };
        let Some(proc) = GetProcAddress(ntdll, s!("RtlGetVersion")) else {
            return 0;
        };
        let rtl_get_version: RtlGetVersionFn = std::mem::transmute(proc);
        let mut info = RtlOsVersionInfoW {
            dw_os_version_info_size: size_of::<RtlOsVersionInfoW>() as u32,
            dw_major_version: 0,
            dw_minor_version: 0,
            dw_build_number: 0,
            dw_platform_id: 0,
            sz_csd_version: [0u16; 128],
        };
        if rtl_get_version(&mut info) == 0 {
            info.dw_build_number
        } else {
            0
        }
    })
}

/// True on Windows 11 22H2+ (Build >= 22621) where `DWMWA_SYSTEMBACKDROP_TYPE` (Mica/Acrylic) exists.
/// Returns `false` on Windows 10 (including LTSC 1809 Build 17763) so DWM backdrop toggling is skipped.
pub fn supports_win11_system_backdrop() -> bool {
    get_windows_build_number() >= 22621
}

/// True on Windows 11+ (Build >= 22000) where `DWMWA_WINDOW_CORNER_PREFERENCE` exists.
pub fn supports_win11_rounded_corners() -> bool {
    get_windows_build_number() >= 22000
}

pub fn apply_window_backdrop(hwnd: HWND, backdrop_mode: &str, is_dark: bool, rounded: bool) {
    if hwnd.0.is_null() {
        return;
    }
    let build = get_windows_build_number();
    unsafe {
        // DWMWA_USE_IMMERSIVE_DARK_MODE (attr 20) requires Windows 10 2004+ (Build >= 19041);
        // skip on older Windows 10 builds like LTSC 2019 (1809 Build 17763).
        if build == 0 || build >= 19041 {
            let dark_val: u32 = if is_dark { 1 } else { 0 };
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark_val as *const u32 as *const c_void,
                size_of::<u32>() as u32,
            );
        }

        if build >= 22000 {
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
        }

        if build >= 22621 {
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
}

pub fn set_no_activate(hwnd: HWND) {
    unsafe {
        let ex = get_window_long_ptr(hwnd, GWL_EXSTYLE);
        set_window_long_ptr(hwnd, GWL_EXSTYLE, ex | (WS_EX_NOACTIVATE.0 as isize));
    }
}

fn query_process_stem_and_path(pid: u32) -> Option<(String, String)> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let hproc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            hproc,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok()
            && len > 0;
        let _ = CloseHandle(hproc);
        if !ok {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        let stem = Path::new(&full)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())?;
        Some((stem, full))
    }
}

/// Resolves the real hosted UWP child process behind Windows' `ApplicationFrameHost.exe` shell.
fn resolve_uwp_child_pid(frame_hwnd: HWND, host_pid: u32) -> Option<u32> {
    struct Ctx {
        host_pid: u32,
        found_pid: u32,
    }
    unsafe extern "system" fn enum_proc(child: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut Ctx);
        let mut cpid = 0u32;
        GetWindowThreadProcessId(child, Some(&mut cpid));
        if cpid > 0 && cpid != ctx.host_pid {
            let mut cls = [0u16; 64];
            let clen = GetClassNameW(child, &mut cls) as usize;
            if clen > 0 {
                let cname = String::from_utf16_lossy(&cls[..clen]);
                if cname.eq_ignore_ascii_case("Windows.UI.Core.CoreWindow") {
                    ctx.found_pid = cpid;
                    return BOOL(0);
                }
            }
            if ctx.found_pid == 0 {
                ctx.found_pid = cpid;
            }
        }
        BOOL(1)
    }
    let mut ctx = Ctx {
        host_pid,
        found_pid: 0,
    };
    unsafe {
        let _ = EnumChildWindows(
            frame_hwnd,
            Some(enum_proc),
            LPARAM(&mut ctx as *mut Ctx as isize),
        );
    }
    (ctx.found_pid != 0).then_some(ctx.found_pid)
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
        if let Some((stem, full)) = query_process_stem_and_path(pid) {
            if stem.eq_ignore_ascii_case("ApplicationFrameHost") {
                if let Some(child_pid) = resolve_uwp_child_pid(fg, pid) {
                    if let Some((uwp_stem, uwp_full)) = query_process_stem_and_path(child_pid) {
                        proc_name = uwp_stem;
                        crate::app_icon::remember_process_exe_path(&proc_name, &uwp_full);
                    } else {
                        proc_name = stem;
                    }
                } else {
                    proc_name = stem;
                }
            } else {
                proc_name = stem;
                crate::app_icon::remember_process_exe_path(&proc_name, &full);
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

/// Lightweight process-stem query for a specific `HWND` without `GetWindowTextW` or touching
/// the global icon path cache — ideal for fast blacklist checks in Mouse/Keyboard wake paths.
pub fn get_window_process_name_only(hwnd: HWND) -> String {
    if hwnd.0.is_null() {
        return String::new();
    }
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return String::new();
        }
        if let Some((stem, _)) = query_process_stem_and_path(pid) {
            if stem.eq_ignore_ascii_case("ApplicationFrameHost") {
                if let Some(child_pid) = resolve_uwp_child_pid(hwnd, pid) {
                    if let Some((uwp_stem, _)) = query_process_stem_and_path(child_pid) {
                        return uwp_stem;
                    }
                }
            }
            return stem;
        }
        String::new()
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

fn get_window_class_name(hwnd: HWND) -> String {
    if hwnd.0.is_null() {
        return String::new();
    }
    unsafe {
        let mut buf = [0u16; 128];
        let len = GetClassNameW(hwnd, &mut buf) as usize;
        if len > 0 {
            String::from_utf16_lossy(&buf[..len])
        } else {
            String::new()
        }
    }
}

/// Pure classifier for light-dismiss transient popup window classes (Excel AutoFilter `Net UI Tool Window` /
/// `NetUIHWND`, WPS Spreadsheets Qt filter popups, Win32 `ComboLBox` / `#32768` menus, autocomplete dropdowns).
/// Stealing foreground focus while any of these are open immediately dismisses the popup!
pub fn is_transient_popup_class_name(cls: &str) -> bool {
    let trimmed = cls.trim();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed.eq_ignore_ascii_case("Net UI Tool Window")
        || trimmed.eq_ignore_ascii_case("NetUIHWND")
        || trimmed.eq_ignore_ascii_case("MsoCommandBarPopup")
        || trimmed.eq_ignore_ascii_case("EXCEL:")
        || trimmed.eq_ignore_ascii_case("ComboLBox")
        || trimmed.eq_ignore_ascii_case("#32768")
        || trimmed.eq_ignore_ascii_case("Auto-Suggest Dropdown")
        || trimmed.eq_ignore_ascii_case("DropDown")
        || trimmed.eq_ignore_ascii_case("Qt5QWindowToolSaveBits")
        || trimmed.eq_ignore_ascii_case("Qt6QWindowToolSaveBits")
    {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    lower.contains("popup")
        && (lower.starts_with("qt") || lower.starts_with("mso") || lower.contains("dropdown"))
}

/// Pure classifier for Windows File Explorer / Desktop root shell window classes.
pub fn is_explorer_shell_root_class(cls: &str) -> bool {
    let t = cls.trim();
    t.eq_ignore_ascii_case("CabinetWClass")
        || t.eq_ignore_ascii_case("ExploreWClass")
        || t.eq_ignore_ascii_case("Progman")
        || t.eq_ignore_ascii_case("WorkerW")
}

/// Pure classifier for File Explorer / `#32770` File Open/Save Dialog root windows that host
/// fragile shell Address Bars (`Address Band Root`) and Search Boxes (`SearchEditBoxWrapperClass`).
fn is_explorer_or_file_dialog_root_class(cls: &str) -> bool {
    let t = cls.trim();
    t.eq_ignore_ascii_case("CabinetWClass")
        || t.eq_ignore_ascii_case("ExploreWClass")
        || t == "#32770"
}

/// Pure classifier for Windows 10 File Explorer (and `#32770` common file dialog) Search Box:
/// `DirectUIHWND` / `Edit` / `RichEdit*` hosted under `SearchEditBoxWrapperClass` / `Search Box` /
/// `UniversalSearchBand` / `ModernSearchBox`.
pub fn is_explorer_search_box_chain(
    root_cls: &str,
    focus_cls: &str,
    ancestor_classes: &[&str],
) -> bool {
    if !is_explorer_or_file_dialog_root_class(root_cls) {
        return false;
    }
    let f = focus_cls.trim();
    let focus_ok = f.eq_ignore_ascii_case("DirectUIHWND")
        || f.eq_ignore_ascii_case("Edit")
        || f.eq_ignore_ascii_case("RichEdit20W")
        || f.eq_ignore_ascii_case("RichEditD2DPT")
        || f.eq_ignore_ascii_case("Windows.UI.Core.CoreWindow")
        || f.eq_ignore_ascii_case("SearchEditBoxWrapperClass")
        || f.eq_ignore_ascii_case("ModernSearchBox");
    if !focus_ok {
        return false;
    }
    if f.eq_ignore_ascii_case("SearchEditBoxWrapperClass")
        || f.eq_ignore_ascii_case("ModernSearchBox")
    {
        return true;
    }
    ancestor_classes.iter().any(|anc| {
        let a = anc.trim();
        a.eq_ignore_ascii_case("SearchEditBoxWrapperClass")
            || a.eq_ignore_ascii_case("Search Box")
            || a.eq_ignore_ascii_case("UniversalSearchBand")
            || a.eq_ignore_ascii_case("ModernSearchBox")
    })
}

/// Pure classifier for Windows 10 File Explorer (and `#32770` common file dialog) Address Bar:
/// `Edit` / `ComboBox` hosted under `Address Band Root` (or `ComboBoxEx32` inside Explorer).
/// Stealing foreground focus while editing the Address Bar immediately collapses it back to
/// breadcrumb buttons, permanently breaking subsequent `Ctrl+V` paste!
pub fn is_explorer_address_bar_chain(
    root_cls: &str,
    focus_cls: &str,
    ancestor_classes: &[&str],
) -> bool {
    if !is_explorer_or_file_dialog_root_class(root_cls) {
        return false;
    }
    let f = focus_cls.trim();
    if !(f.eq_ignore_ascii_case("Edit")
        || f.eq_ignore_ascii_case("ComboBox")
        || f.eq_ignore_ascii_case("ComboBoxEx32"))
    {
        return false;
    }
    let is_explorer = root_cls.trim().eq_ignore_ascii_case("CabinetWClass")
        || root_cls.trim().eq_ignore_ascii_case("ExploreWClass");
    ancestor_classes.iter().any(|anc| {
        let a = anc.trim();
        a.eq_ignore_ascii_case("Address Band Root")
            || (is_explorer && a.eq_ignore_ascii_case("ComboBoxEx32"))
    })
}

/// Pure classifier for Win11 22H2+ File Explorer XAML Islands Address Bar / Search Box.
fn is_explorer_win11_xaml_input_chain(
    root_cls: &str,
    focus_cls: &str,
    ancestor_classes: &[&str],
) -> bool {
    let r = root_cls.trim();
    if !(r.eq_ignore_ascii_case("CabinetWClass") || r.eq_ignore_ascii_case("ExploreWClass")) {
        return false;
    }
    let f = focus_cls.trim();
    if !(f.eq_ignore_ascii_case("Windows.UI.Input.InputSite.WindowClass")
        || f.eq_ignore_ascii_case("Microsoft.UI.Content.DesktopChildSiteBridge"))
    {
        return false;
    }
    if ancestor_classes
        .iter()
        .any(|c| c.trim().eq_ignore_ascii_case("SHELLDLL_DefView"))
    {
        return false;
    }
    ancestor_classes.iter().any(|c| {
        let low = c.trim().to_ascii_lowercase();
        low.contains("address")
            || low.contains("search")
            || low.contains("travelband")
            || low.contains("rebar")
            || low.contains("navigation")
            || low.contains("desktopchildsitebridge")
            || low.contains("xaml")
    }) || ancestor_classes.is_empty()
}

/// Pure classifier for ANY fragile text input inside File Explorer / Desktop / `#32770` file
/// dialogs (F2 inline rename, Win10/11 Address Bar, Win10/11 Search Box) that must NEVER lose
/// foreground focus when CopyBox opens or enters Search mode. Strictly excludes folder file lists
/// (`SHELLDLL_DefView`) and navigation trees (`SysTreeView32`).
pub fn is_explorer_fragile_text_input_chain(
    root_cls: &str,
    focus_cls: &str,
    ancestor_classes: &[&str],
) -> bool {
    is_explorer_rename_edit_chain(root_cls, focus_cls, ancestor_classes)
        || is_explorer_address_bar_chain(root_cls, focus_cls, ancestor_classes)
        || is_explorer_search_box_chain(root_cls, focus_cls, ancestor_classes)
        || is_explorer_win11_xaml_input_chain(root_cls, focus_cls, ancestor_classes)
}

/// Pure classifier for an active inline file-rename editor inside Windows File Explorer or Desktop.
/// Matches `Edit` / `UIRenameEdit` hosted under the shell file list (`SysListView32`, `DirectUIHWND`,
/// `CtrlNotifySink`, `SHELLDLL_DefView`, `UIRenameControl`) while explicitly excluding Explorer's
/// Address Bar (`Address Band Root`, `ComboBoxEx32`) and Search Box (`SearchEditBoxWrapperClass`).
pub fn is_explorer_rename_edit_chain(
    root_cls: &str,
    focus_cls: &str,
    ancestor_classes: &[&str],
) -> bool {
    if !is_explorer_shell_root_class(root_cls) {
        return false;
    }
    let f = focus_cls.trim();
    if !(f.eq_ignore_ascii_case("Edit") || f.eq_ignore_ascii_case("UIRenameEdit")) {
        return false;
    }
    let mut in_file_list = false;
    for anc in ancestor_classes {
        let a = anc.trim();
        if a.eq_ignore_ascii_case("Address Band Root")
            || a.eq_ignore_ascii_case("ComboBoxEx32")
            || a.eq_ignore_ascii_case("SearchEditBoxWrapperClass")
            || a.eq_ignore_ascii_case("ModernSearchBox")
        {
            return false;
        }
        if a.eq_ignore_ascii_case("SysListView32")
            || a.eq_ignore_ascii_case("DirectUIHWND")
            || a.eq_ignore_ascii_case("CtrlNotifySink")
            || a.eq_ignore_ascii_case("SHELLDLL_DefView")
            || a.eq_ignore_ascii_case("UIRenameControl")
        {
            in_file_list = true;
        }
    }
    in_file_list
}

pub fn get_window_class_ascii_stack<'a>(
    hwnd: HWND,
    utf8_buf: &'a mut [u8; 128],
) -> Option<&'a str> {
    if hwnd.0.is_null() {
        return None;
    }
    let mut wide = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut wide) } as usize;
    if len == 0 || len > utf8_buf.len() {
        return None;
    }
    for i in 0..len {
        let u = wide[i];
        if u > 0x7F {
            return None;
        }
        utf8_buf[i] = u as u8;
    }
    std::str::from_utf8(&utf8_buf[..len]).ok()
}

fn hwnd_matches_transient_popup_class(hwnd: HWND) -> bool {
    let mut stack_buf = [0u8; 128];
    if let Some(s) = get_window_class_ascii_stack(hwnd, &mut stack_buf) {
        return is_transient_popup_class_name(s);
    }
    is_transient_popup_class_name(&get_window_class_name(hwnd))
}

fn probe_foreground_focus_chain_with_root<F>(fg: HWND, root_cls: &str, predicate: F) -> bool
where
    F: FnOnce(&str, &str, &[&str]) -> bool,
{
    if fg.0.is_null() {
        return false;
    }
    unsafe {
        let mut fg_pid = 0u32;
        let fg_tid = GetWindowThreadProcessId(fg, Some(&mut fg_pid));
        if fg_tid == 0 || fg_pid == 0 || fg_pid == GetCurrentProcessId() {
            return false;
        }
        let mut gui = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if GetGUIThreadInfo(fg_tid, &mut gui).is_err() {
            return false;
        }
        let focus_hwnd = if !gui.hwndFocus.0.is_null() {
            gui.hwndFocus
        } else {
            gui.hwndCaret
        };
        if focus_hwnd.0.is_null() {
            return false;
        }
        let mut focus_stack = [0u8; 128];
        let focus_owned;
        let focus_cls: &str = match get_window_class_ascii_stack(focus_hwnd, &mut focus_stack) {
            Some(s) => s,
            None => {
                focus_owned = get_window_class_name(focus_hwnd);
                &focus_owned
            }
        };
        let mut anc_bufs = [[0u8; 128]; 6];
        let mut anc_lens = [0usize; 6];
        let mut anc_count = 0usize;
        let mut cur = GetParent(focus_hwnd).unwrap_or_default();
        while anc_count < 6 && !cur.0.is_null() && cur != fg {
            if let Some(s) = get_window_class_ascii_stack(cur, &mut anc_bufs[anc_count]) {
                anc_lens[anc_count] = s.len();
                anc_count += 1;
            }
            cur = GetParent(cur).unwrap_or_default();
        }
        let mut anc_refs: [&str; 6] = [""; 6];
        for i in 0..anc_count {
            anc_refs[i] = std::str::from_utf8(&anc_bufs[i][..anc_lens[i]]).unwrap_or("");
        }
        predicate(root_cls, focus_cls, &anc_refs[..anc_count])
    }
}

fn is_foreground_explorer_inline_rename_with_root(fg: HWND, root_cls: &str) -> bool {
    if !is_explorer_shell_root_class(root_cls) {
        return false;
    }
    probe_foreground_focus_chain_with_root(fg, root_cls, is_explorer_rename_edit_chain)
}

fn is_foreground_explorer_text_input_with_root(fg: HWND, root_cls: &str) -> bool {
    if !(is_explorer_shell_root_class(root_cls) || is_explorer_or_file_dialog_root_class(root_cls)) {
        return false;
    }
    probe_foreground_focus_chain_with_root(fg, root_cls, is_explorer_fragile_text_input_chain)
}

/// Fast (<0.05ms), zero-heap-allocation probe for whether Windows File Explorer or Desktop currently
/// has an active inline file-rename text box (`F2` / slow-double-click rename).
pub fn is_foreground_explorer_inline_rename(fg: HWND) -> bool {
    if fg.0.is_null() {
        return false;
    }
    let mut root_stack = [0u8; 128];
    if let Some(root_cls) = get_window_class_ascii_stack(fg, &mut root_stack) {
        return is_foreground_explorer_inline_rename_with_root(fg, root_cls);
    }
    let root_cls = get_window_class_name(fg);
    is_foreground_explorer_inline_rename_with_root(fg, &root_cls)
}

/// Fast (<0.05ms), zero-heap-allocation probe for whether File Explorer / Desktop / `#32770` file
/// dialog currently has keyboard focus inside a fragile text input (F2 inline rename, Win10/11
/// Address Bar, or Win10/11 Search Box) rather than a folder file list.
pub fn is_foreground_explorer_text_input(fg: HWND) -> bool {
    if fg.0.is_null() {
        return false;
    }
    let mut root_stack = [0u8; 128];
    if let Some(root_cls) = get_window_class_ascii_stack(fg, &mut root_stack) {
        return is_foreground_explorer_text_input_with_root(fg, root_cls);
    }
    let root_cls = get_window_class_name(fg);
    is_foreground_explorer_text_input_with_root(fg, &root_cls)
}

/// Pure classifier deciding whether a focus control inside Explorer / Desktop / `#32770` file dialog
/// is an actual text input box (F2 inline rename, Win10/11 Address Bar, Search Box, File Name Edit)
/// where sending 1 leading `Backspace` is safe — vs a file list where `Backspace` navigates up!
pub fn is_shell_or_dialog_text_input_chain(
    root_cls: &str,
    focus_cls: &str,
    ancestor_classes: &[&str],
) -> bool {
    let f = focus_cls.trim();
    if f.is_empty() {
        return false;
    }
    if f.eq_ignore_ascii_case("Edit")
        || f.eq_ignore_ascii_case("UIRenameEdit")
        || f.eq_ignore_ascii_case("RichEdit20W")
        || f.eq_ignore_ascii_case("RichEditD2DPT")
        || f.eq_ignore_ascii_case("ComboBox")
        || f.eq_ignore_ascii_case("Windows.UI.Core.CoreWindow")
    {
        return true;
    }
    // Win11 22H2+ Explorer Address Bar & Search Box are hosted inside XAML Islands.
    // Strictly require an address/search/navigation ancestor and reject file-list views so
    // non-text XAML areas (tabs/command bar) in Win11 Explorer never receive a stray Backspace!
    if f.eq_ignore_ascii_case("Windows.UI.Input.InputSite.WindowClass")
        || f.eq_ignore_ascii_case("Microsoft.UI.Content.DesktopChildSiteBridge")
    {
        if ancestor_classes
            .iter()
            .any(|c| c.eq_ignore_ascii_case("SHELLDLL_DefView"))
        {
            return false;
        }
        return ancestor_classes.iter().any(|c| {
            let low = c.to_ascii_lowercase();
            low.contains("address")
                || low.contains("search")
                || low.contains("travelband")
                || low.contains("rebar")
                || low.contains("navigation")
                || low.contains("desktopchildsitebridge")
        });
    }
    is_explorer_rename_edit_chain(root_cls, focus_cls, ancestor_classes)
        || is_explorer_search_box_chain(root_cls, focus_cls, ancestor_classes)
}

/// Fast (<0.05ms), zero-heap-allocation check for whether sending 1 leading `Backspace` before
/// `Ctrl+V` (VV wakeup) is safe for `fg`.
/// - For Explorer (`CabinetWClass`/`ExploreWClass`), Desktop (`Progman`/`WorkerW`), Taskbar, and
///   standard File Open/Save dialogs (`#32770`): ONLY returns `true` when keyboard focus is inside a
///   real text edit control (F2 rename, Win10/11 address/search bar, File Name Edit), NEVER when
///   focus sits in a folder file list where `Backspace` would navigate up one directory!
/// - For all ordinary apps (browsers, editors, chat apps, terminals, Office): returns `true`.
pub fn is_vv_leading_backspace_safe_target(fg: HWND) -> bool {
    if fg.0.is_null() {
        return false;
    }
    let mut root_buf = [0u8; 128];
    let root_owned;
    let root_cls: &str = match get_window_class_ascii_stack(fg, &mut root_buf) {
        Some(s) => s,
        None => {
            root_owned = get_window_class_name(fg);
            &root_owned
        }
    };
    if root_cls.eq_ignore_ascii_case("Shell_TrayWnd")
        || root_cls.eq_ignore_ascii_case("Shell_SecondaryTrayWnd")
    {
        return false;
    }
    let is_shell_or_dialog = root_cls.eq_ignore_ascii_case("Progman")
        || root_cls.eq_ignore_ascii_case("WorkerW")
        || root_cls.eq_ignore_ascii_case("CabinetWClass")
        || root_cls.eq_ignore_ascii_case("ExploreWClass")
        || root_cls == "#32770";
    if !is_shell_or_dialog {
        return true;
    }
    unsafe {
        let mut fg_pid = 0u32;
        let fg_tid = GetWindowThreadProcessId(fg, Some(&mut fg_pid));
        if fg_tid == 0 || fg_pid == 0 || fg_pid == GetCurrentProcessId() {
            return false;
        }
        let mut gui = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if GetGUIThreadInfo(fg_tid, &mut gui).is_err() {
            return false;
        }
        let focus_hwnd = if !gui.hwndFocus.0.is_null() {
            gui.hwndFocus
        } else {
            gui.hwndCaret
        };
        if focus_hwnd.0.is_null() {
            return false;
        }
        let mut focus_stack = [0u8; 128];
        let focus_owned;
        let focus_cls: &str = match get_window_class_ascii_stack(focus_hwnd, &mut focus_stack) {
            Some(s) => s,
            None => {
                focus_owned = get_window_class_name(focus_hwnd);
                &focus_owned
            }
        };
        let mut anc_bufs = [[0u8; 128]; 6];
        let mut anc_lens = [0usize; 6];
        let mut anc_count = 0usize;
        let mut cur = GetParent(focus_hwnd).unwrap_or_default();
        while anc_count < 6 && !cur.0.is_null() && cur != fg {
            if let Some(s) = get_window_class_ascii_stack(cur, &mut anc_bufs[anc_count]) {
                anc_lens[anc_count] = s.len();
                anc_count += 1;
            }
            cur = GetParent(cur).unwrap_or_default();
        }
        let mut anc_refs: [&str; 6] = [""; 6];
        for i in 0..anc_count {
            anc_refs[i] = std::str::from_utf8(&anc_bufs[i][..anc_lens[i]]).unwrap_or("");
        }
        is_shell_or_dialog_text_input_chain(root_cls, focus_cls, &anc_refs[..anc_count])
    }
}

/// Fast (<0.1ms), non-blocking check for whether the foreground app currently has a light-dismiss
/// transient popup or inline rename box open (Microsoft Excel AutoFilter `Net UI Tool Window`,
/// WPS Spreadsheets filter dropdown, Win32 ComboBox / popup menu, or Explorer/Desktop file rename).
pub fn is_foreground_transient_popup(fg: HWND) -> bool {
    if fg.0.is_null() {
        return false;
    }
    let mut fg_stack = [0u8; 128];
    let fg_owned;
    let fg_cls: &str = match get_window_class_ascii_stack(fg, &mut fg_stack) {
        Some(s) => s,
        None => {
            fg_owned = get_window_class_name(fg);
            &fg_owned
        }
    };
    if is_transient_popup_class_name(fg_cls) {
        return true;
    }
    if is_foreground_explorer_text_input_with_root(fg, fg_cls) {
        return true;
    }
    unsafe {
        let mut fg_pid = 0u32;
        let fg_tid = GetWindowThreadProcessId(fg, Some(&mut fg_pid));
        if fg_tid == 0 || fg_pid == 0 || fg_pid == GetCurrentProcessId() {
            return false;
        }
        let mut gui = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if GetGUIThreadInfo(fg_tid, &mut gui).is_ok() {
            if (gui.flags.0 & (GUI_INMENUMODE.0 | GUI_POPUPMENUMODE.0)) != 0
                || !gui.hwndMenuOwner.0.is_null()
            {
                return true;
            }
            for cand in [gui.hwndActive, gui.hwndFocus] {
                if !cand.0.is_null() {
                    if hwnd_matches_transient_popup_class(cand) {
                        return true;
                    }
                    let root = GetAncestor(cand, GA_ROOT);
                    if !root.0.is_null()
                        && root != cand
                        && hwnd_matches_transient_popup_class(root)
                    {
                        return true;
                    }
                }
            }
        }
        // Excel / Office / WPS often keep XLMAIN (or EtMainWnd) as GetForegroundWindow() while an
        // owned top-level popup (e.g. `Net UI Tool Window` AutoFilter dropdown) floats directly above it.
        let mut cur = GetWindow(fg, GW_HWNDPREV).unwrap_or_default();
        let mut steps = 0u32;
        while !cur.0.is_null() && steps < 128 {
            if IsWindowVisible(cur).as_bool() {
                let mut pid = 0u32;
                GetWindowThreadProcessId(cur, Some(&mut pid));
                if pid == fg_pid && hwnd_matches_transient_popup_class(cur) {
                    return true;
                }
            }
            cur = GetWindow(cur, GW_HWNDPREV).unwrap_or_default();
            steps += 1;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transient_popup_class_classifier_detects_excel_wps_and_win32_popups() {
        assert!(is_transient_popup_class_name("Net UI Tool Window"));
        assert!(is_transient_popup_class_name("NetUIHWND"));
        assert!(is_transient_popup_class_name("MsoCommandBarPopup"));
        assert!(is_transient_popup_class_name("EXCEL:"));
        assert!(is_transient_popup_class_name("ComboLBox"));
        assert!(is_transient_popup_class_name("#32768"));
        assert!(is_transient_popup_class_name("Auto-Suggest Dropdown"));
        assert!(is_transient_popup_class_name("Qt5QWindowPopupDropShadowSaveBits"));
        assert!(is_transient_popup_class_name("Qt5QWindowToolSaveBits"));

        assert!(!is_transient_popup_class_name("XLMAIN"));
        assert!(!is_transient_popup_class_name("EXCEL7"));
        assert!(!is_transient_popup_class_name("Notepad"));
        assert!(!is_transient_popup_class_name("Chrome_WidgetWin_1"));
        assert!(!is_transient_popup_class_name("CabinetWClass"));
        assert!(!is_transient_popup_class_name("bosa_sdm_XL9"));
        assert!(!is_transient_popup_class_name(""));
    }

    #[test]
    fn dual_monitor_seam_detector_catches_internal_slide_and_allows_outer_edges() {
        let left_mon = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let right_mon = RECT {
            left: 1920,
            top: 0,
            right: 3840,
            bottom: 1080,
        };
        let dual = [left_mon, right_mon];

        // Issue #19 exact case: Sidebar docked Right on LEFT monitor -> off_x = 1920 spills into RIGHT monitor!
        let off_right_of_left = RECT {
            left: 1920,
            top: 0,
            right: 2320,
            bottom: 1040,
        };
        assert!(rect_intersects_any_other_monitor(
            off_right_of_left,
            left_mon,
            &dual
        ));

        // Even with a 60px vertical taskbar shrinking work_rect.right to 1860, off_rect [1860..2260] still enters right_mon!
        let off_with_taskbar = RECT {
            left: 1860,
            top: 0,
            right: 2260,
            bottom: 1040,
        };
        assert!(rect_intersects_any_other_monitor(
            off_with_taskbar,
            left_mon,
            &dual
        ));

        // Sidebar docked Left on RIGHT monitor -> off_x = 1520 spills into LEFT monitor!
        let off_left_of_right = RECT {
            left: 1520,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        assert!(rect_intersects_any_other_monitor(
            off_left_of_right,
            right_mon,
            &dual
        ));

        // Outer edges (left edge of left_mon, right edge of right_mon) NEVER intersect any monitor -> keep crisp slide!
        let off_outer_left = RECT {
            left: -400,
            top: 0,
            right: 0,
            bottom: 1040,
        };
        assert!(!rect_intersects_any_other_monitor(
            off_outer_left,
            left_mon,
            &dual
        ));
        let off_outer_right = RECT {
            left: 3840,
            top: 0,
            right: 4240,
            bottom: 1040,
        };
        assert!(!rect_intersects_any_other_monitor(
            off_outer_right,
            right_mon,
            &dual
        ));

        // Staggered vertical arrangement where off_rect does NOT vertically overlap secondary monitor -> allowed to slide!
        let upper_right_mon = RECT {
            left: 1920,
            top: -800,
            right: 3840,
            bottom: 200,
        };
        let bottom_sidebar_off = RECT {
            left: 1920,
            top: 400,
            right: 2320,
            bottom: 1040,
        };
        assert!(!rect_intersects_any_other_monitor(
            bottom_sidebar_off,
            left_mon,
            &[left_mon, upper_right_mon]
        ));
    }

    #[test]
    fn windows_build_number_detection_succeeds() {
        let build = get_windows_build_number();
        assert!(build >= 10240, "expected real Windows 10/11 build, got {build}");
        assert_eq!(supports_win11_rounded_corners(), build >= 22000);
        assert_eq!(supports_win11_system_backdrop(), build >= 22621);
    }

    #[test]
    fn explorer_inline_rename_classifier_matches_rename_only_and_ignores_address_or_search_bar() {
        // Win10 / Win11 File Explorer inline rename: CabinetWClass -> ... -> DirectUIHWND -> CtrlNotifySink -> Edit
        assert!(is_explorer_rename_edit_chain(
            "CabinetWClass",
            "Edit",
            &["CtrlNotifySink", "DirectUIHWND", "DUIViewWndClassName", "SHELLDLL_DefView"]
        ));
        // Desktop inline rename: Progman / WorkerW -> SHELLDLL_DefView -> SysListView32 -> Edit
        assert!(is_explorer_rename_edit_chain(
            "Progman",
            "Edit",
            &["SysListView32", "SHELLDLL_DefView"]
        ));
        assert!(is_explorer_rename_edit_chain(
            "WorkerW",
            "Edit",
            &["SysListView32", "SHELLDLL_DefView"]
        ));

        // Explorer Address Bar & Search Box MUST NOT be treated as inline rename
        assert!(!is_explorer_rename_edit_chain(
            "CabinetWClass",
            "Edit",
            &["ComboBox", "ComboBoxEx32", "Address Band Root"]
        ));
        assert!(!is_explorer_rename_edit_chain(
            "CabinetWClass",
            "Edit",
            &["DirectUIHWND", "SearchEditBoxWrapperClass"]
        ));
        // Normal file list browsing without Edit control active
        assert!(!is_explorer_rename_edit_chain(
            "CabinetWClass",
            "DirectUIHWND",
            &["DUIViewWndClassName", "SHELLDLL_DefView"]
        ));
        // Unrelated app Edit control
        assert!(!is_explorer_rename_edit_chain(
            "Notepad",
            "Edit",
            &["SysListView32"]
        ));
    }

    #[test]
    fn explorer_fragile_text_input_covers_win10_search_address_win11_xaml_and_excludes_file_list() {
        // 1. Win10 File Explorer Search Box (real Build 19045 control chain: DirectUIHWND -> SearchEditBoxWrapperClass -> ...)
        assert!(is_explorer_fragile_text_input_chain(
            "CabinetWClass",
            "DirectUIHWND",
            &[
                "SearchEditBoxWrapperClass",
                "Search Box",
                "UniversalSearchBand",
                "ReBarWindow32",
                "WorkerW"
            ]
        ));
        assert!(is_shell_or_dialog_text_input_chain(
            "CabinetWClass",
            "DirectUIHWND",
            &["SearchEditBoxWrapperClass", "Search Box", "UniversalSearchBand"]
        ));

        // 2. Win10 File Explorer Address Bar (real Build 19045 control chain)
        assert!(is_explorer_fragile_text_input_chain(
            "CabinetWClass",
            "Edit",
            &[
                "ComboBox",
                "ComboBoxEx32",
                "msctls_progress32",
                "Address Band Root",
                "ReBarWindow32"
            ]
        ));

        // 3. Win10 #32770 Open/Save file dialog Address Bar & Search Box
        assert!(is_explorer_fragile_text_input_chain(
            "#32770",
            "Edit",
            &["ComboBox", "ComboBoxEx32", "msctls_progress32", "Address Band Root"]
        ));
        assert!(is_explorer_fragile_text_input_chain(
            "#32770",
            "DirectUIHWND",
            &["SearchEditBoxWrapperClass", "Search Box", "UniversalSearchBand"]
        ));
        // Standard #32770 File Name Edit (NOT under Address Band Root) stays false so normal IME search still works
        assert!(!is_explorer_fragile_text_input_chain(
            "#32770",
            "Edit",
            &["ComboBox", "ComboBoxEx32"]
        ));

        // 4. Win11 22H2+ XAML Islands Address Bar / Search Box
        assert!(is_explorer_fragile_text_input_chain(
            "CabinetWClass",
            "Windows.UI.Input.InputSite.WindowClass",
            &["Microsoft.UI.Content.DesktopChildSiteBridge", "ReBarWindow32"]
        ));

        // 5. F2 inline rename still matches
        assert!(is_explorer_fragile_text_input_chain(
            "CabinetWClass",
            "Edit",
            &["CtrlNotifySink", "DirectUIHWND", "SHELLDLL_DefView"]
        ));

        // 6. Strict negative cases: normal file list, navigation tree, desktop icons, ordinary apps MUST return false!
        assert!(!is_explorer_fragile_text_input_chain(
            "CabinetWClass",
            "DirectUIHWND",
            &["DUIViewWndClassName", "SHELLDLL_DefView", "ShellTabWindowClass"]
        ));
        assert!(!is_shell_or_dialog_text_input_chain(
            "CabinetWClass",
            "DirectUIHWND",
            &["DUIViewWndClassName", "SHELLDLL_DefView", "ShellTabWindowClass"]
        ));
        assert!(!is_explorer_fragile_text_input_chain(
            "CabinetWClass",
            "SysTreeView32",
            &["NamespaceTreeControl", "CtrlNotifySink", "DirectUIHWND"]
        ));
        assert!(!is_explorer_fragile_text_input_chain(
            "Progman",
            "SysListView32",
            &["SHELLDLL_DefView"]
        ));
        assert!(!is_explorer_fragile_text_input_chain(
            "Chrome_WidgetWin_1",
            "DirectUIHWND",
            &["SearchEditBoxWrapperClass"]
        ));
    }

    #[test]
    fn cursor_ga_caret_validation_and_flip_above_typing_line() {
        // Synthetic Electron/Chromium corner stubs & huge rects MUST be rejected
        assert!(!is_plausible_caret_rect(
            RECT { left: 0, top: 0, right: 0, bottom: 0 },
            false
        ));
        assert!(!is_plausible_caret_rect(
            RECT { left: 0, top: 0, right: 1, bottom: 1 },
            false
        ));
        assert!(!is_plausible_caret_rect(
            RECT { left: 0, top: 0, right: 2, bottom: 20 },
            true
        ));
        assert!(!is_plausible_caret_rect(
            RECT { left: 10, top: 20, right: 600, bottom: 400 },
            false
        ));
        // Real editor caret rect passes cleanly
        assert!(is_plausible_caret_rect(
            RECT { left: 240, top: 380, right: 242, bottom: 402 },
            false
        ));
        assert!(is_plausible_caret_rect(
            RECT { left: 120, top: 240, right: 122, bottom: 262 },
            true
        ));

        // Flipping upward near bottom of a 150% DPI monitor clears the entire typing line (`caret_h`)
        let mon = MonitorBounds {
            monitor_rect: RECT { left: 0, top: 0, right: 2560, bottom: 1440 },
            work_rect: RECT { left: 0, top: 0, right: 2560, bottom: 1380 },
            dpi_scale_x: 1.5,
            dpi_scale_y: 1.5,
        };
        let caret_bottom = POINT { x: 800, y: 1320 };
        let caret_h = 30;
        let (_x, y, _w, h) = compute_cursor_popup_rect_in_bounds_ex(
            caret_bottom,
            Some(caret_h),
            mon,
            360.0,
            520.0,
            false,
        );
        let caret_top = caret_bottom.y - caret_h;
        assert!(
            y + h <= caret_top,
            "flipped cursor popup bottom ({}) must clear caret top ({caret_top})",
            y + h
        );
        assert!(y >= mon.work_rect.top);
    }

    #[test]
    fn cursor_anchor_right_center_and_wheel_scroll_lines_work() {
        let mon = MonitorBounds {
            monitor_rect: RECT { left: 0, top: 0, right: 1920, bottom: 1080 },
            work_rect: RECT { left: 0, top: 0, right: 1920, bottom: 1040 },
            dpi_scale_x: 1.0,
            dpi_scale_y: 1.0,
        };
        assert_eq!(
            CursorAnchorMode::from_setting("RightCenterOfCursor"),
            CursorAnchorMode::RightCenter
        );

        // Normal screen middle: window sits to the right of cursor, vertically centered on cursor
        let cur = POINT { x: 600, y: 500 };
        let (x, y, w, h) = compute_cursor_popup_rect_for_anchor_in_bounds(
            cur,
            None,
            mon,
            360.0,
            500.0,
            CursorAnchorMode::RightCenter,
        );
        assert!(x > cur.x, "window left ({x}) must sit to the right of cursor ({})", cur.x);
        assert!(((y + h / 2) - cur.y).abs() <= 1, "window must be vertically centered on cursor");
        assert_eq!((w, h), (360, 500));

        // Near right edge: flips cleanly to the left of cursor instead of covering cursor
        let cur_right = POINT { x: 1800, y: 500 };
        let (x2, y2, w2, h2) = compute_cursor_popup_rect_for_anchor_in_bounds(
            cur_right,
            None,
            mon,
            360.0,
            500.0,
            CursorAnchorMode::RightCenter,
        );
        assert!(
            x2 + w2 < cur_right.x,
            "flipped RightCenter window right ({}) must stay clear of cursor ({})",
            x2 + w2,
            cur_right.x
        );
        assert!(((y2 + h2 / 2) - cur_right.y).abs() <= 1);

        // System mouse wheel lines conversion (#26)
        assert!((compute_wheel_scroll_step_dip(-1.0, 3, 400.0) - 46.0).abs() < 0.01);
        assert!((compute_wheel_scroll_step_dip(-1.0, 13, 400.0) - (46.0 / 3.0 * 13.0)).abs() < 0.05);
        assert_eq!(compute_wheel_scroll_step_dip(-1.0, 0, 400.0), 0.0);
        let page = compute_wheel_scroll_step_dip(-1.0, WHEEL_PAGESCROLL_SENTINEL, 500.0);
        assert!((page - 425.0).abs() < 0.5, "WHEEL_PAGESCROLL expected ~425 DIP, got {page}");
    }

    #[test]
    fn cursor_custom_fixed_position_exact_multi_monitor_and_clamping() {
        assert_eq!(
            CursorAnchorMode::from_setting("CustomPosition"),
            CursorAnchorMode::CustomPosition
        );
        assert_eq!(
            CursorAnchorMode::from_setting("Custom"),
            CursorAnchorMode::CustomPosition
        );

        // 1. Primary 1080p monitor: exact saved position (including flush top-left 0,0) preserved pixel-for-pixel
        let mon_main = MonitorBounds {
            monitor_rect: RECT { left: 0, top: 0, right: 1920, bottom: 1080 },
            work_rect: RECT { left: 0, top: 0, right: 1920, bottom: 1040 },
            dpi_scale_x: 1.0,
            dpi_scale_y: 1.0,
        };
        assert_eq!(
            compute_cursor_custom_popup_rect_in_bounds(POINT { x: 1120, y: 240 }, mon_main, 360.0, 500.0),
            (1120, 240, 360, 500)
        );
        assert_eq!(
            compute_cursor_custom_popup_rect_in_bounds(POINT { x: 0, y: 0 }, mon_main, 360.0, 500.0),
            (0, 0, 360, 500)
        );

        // 2. Left secondary monitor with negative X coordinates and 1.25x DPI: exact placement preserved
        let mon_left = MonitorBounds {
            monitor_rect: RECT { left: -1920, top: 0, right: 0, bottom: 1080 },
            work_rect: RECT { left: -1920, top: 0, right: 0, bottom: 1040 },
            dpi_scale_x: 1.25,
            dpi_scale_y: 1.25,
        };
        let (lx, ly, lw, lh) = compute_cursor_custom_popup_rect_in_bounds(
            POINT { x: -1200, y: 180 },
            mon_left,
            360.0,
            480.0,
        );
        assert_eq!((lx, ly, lw, lh), (-1200, 180, 450, 600));

        // 3. Out-of-bounds saved coordinate (e.g. unplugged monitor or shrunk resolution) clamps cleanly inside work_rect
        let (cx, cy, cw, ch) = compute_cursor_custom_popup_rect_in_bounds(
            POINT { x: 3200, y: 2000 },
            mon_main,
            360.0,
            500.0,
        );
        assert_eq!((cx, cy, cw, ch), (1920 - 360, 1040 - 500, 360, 500));
    }
}
