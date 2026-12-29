use std::cell::{Cell, RefCell};
use std::mem::size_of;
use std::sync::atomic::{AtomicIsize, AtomicU64, Ordering};
use std::sync::{Once, OnceLock};
use std::time::Instant;

use copybox_core::theme::Rgba;
use copybox_win::window_fx::{
    bring_window_to_front, get_cursor_pos, get_monitor_bounds_at_point, get_window_rect,
};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN,
    VK_RIGHT, VK_SPACE, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GetForegroundWindow, GetMessageW, IsIconic, IsWindowVisible, KillTimer, LoadCursorW,
    PostMessageW,
    RegisterClassW, SetTimer, SetWindowPos, SetWindowsHookExW, ShowWindow, TranslateMessage,
    UnhookWindowsHookEx, CS_HREDRAW, CS_VREDRAW, HHOOK, HWND_TOPMOST, IDC_ARROW, MA_NOACTIVATE,
    MSG, MSLLHOOKSTRUCT, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, SW_SHOW,
    SW_SHOWNOACTIVATE, WA_INACTIVE, WH_MOUSE_LL, WM_ACTIVATE, WM_APP, WM_CANCELMODE, WM_CLOSE,
    WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MOUSEACTIVATE,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCLBUTTONDOWN, WM_NCRBUTTONDOWN, WM_RBUTTONDOWN, WM_RBUTTONUP,
    WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP,
};

use crate::gfx::{Canvas, FontRole, GfxContext, LayeredSurface, RectF, TextAlign, ThumbCache};
use crate::icons::{draw_icon, IconKind};
use crate::state::AppState;
use crate::widgets::{draw_app_logo_mark, RgbaAlphaExt, ThemeRuntime};

static REGISTER_POPUP_CLASS: Once = Once::new();
const POPUP_CLASS_NAME: PCWSTR = w!("CopyBoxThemedPopupMenu");
const WM_POPUP_DISMISS: u32 = WM_APP + 241;
const TIMER_SUB_CLOSE: usize = 1;
const TIMER_FG_WATCH: usize = 2;

static ACTIVE_POPUP_ROOT_HWND: AtomicIsize = AtomicIsize::new(0);
static HOST_MAIN_HWND: AtomicIsize = AtomicIsize::new(0);
static SUPPRESS_NEXT_MAIN_CLICK_MS: AtomicU64 = AtomicU64::new(0);
static POPUP_MONO_EPOCH: OnceLock<Instant> = OnceLock::new();
const SUPPRESS_MAIN_CLICK_TTL_MS: u64 = 350;

fn popup_mono_ms() -> u64 {
    let base = POPUP_MONO_EPOCH.get_or_init(Instant::now);
    base.elapsed().as_millis().max(1) as u64
}

fn is_suppressed_click_fresh(stamped_ms: u64, now_ms: u64) -> bool {
    stamped_ms != 0 && now_ms.saturating_sub(stamped_ms) <= SUPPRESS_MAIN_CLICK_TTL_MS
}

pub fn set_host_main_hwnd(hwnd: HWND) {
    HOST_MAIN_HWND.store(hwnd.0 as isize, Ordering::Relaxed);
}

pub const POPUP_SHADOW_PAD: f32 = 8.0;
const CORNER_R: f32 = 10.0;
const PAD_X: f32 = 6.0;
const PAD_Y: f32 = 6.0;
const HEADER_H: f32 = 38.0;
const ROW_H: f32 = 30.0;
const SEP_H: f32 = 9.0;

/// Returns `true` while a CopyBox Direct2D popup menu is currently open on screen.
pub fn is_active() -> bool {
    ACTIVE_POPUP_ROOT_HWND.load(Ordering::Acquire) != 0
}

/// Returns the active popup root HWND (if any), enabling keyboard hook forwarding when an elevated
/// window holds OS foreground lock.
pub fn active_root_hwnd() -> Option<HWND> {
    let raw = ACTIVE_POPUP_ROOT_HWND.load(Ordering::Acquire);
    if raw != 0 {
        Some(HWND(raw as *mut _))
    } else {
        None
    }
}

/// Requests graceful dismissal of any currently open CopyBox popup menu (safe from any handler).
pub fn dismiss_active_popup_menu() {
    if let Some(hwnd) = active_root_hwnd() {
        unsafe {
            let _ = PostMessageW(hwnd, WM_POPUP_DISMISS, WPARAM(0), LPARAM(0));
        }
    }
}

/// Synchronously tears down any open CopyBox popup menu before the host drops its `GfxContext`
/// during `WM_DESTROY`, preventing `PopupSession::gfx()` from dereferencing a dangling pointer.
pub fn dismiss_active_popup_menu_sync() {
    if let Some(hwnd) = active_root_hwnd() {
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::SendMessageW(
                hwnd,
                WM_POPUP_DISMISS,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
}

/// Clears any pending one-shot main-window click suppression flag (e.g. on show/hide/minimize).
pub fn clear_suppressed_outside_click() {
    SUPPRESS_NEXT_MAIN_CLICK_MS.store(0, Ordering::Release);
}

/// Consumes the one-shot click-through guard set when the user dismissed a popup by left-clicking
/// somewhere else on CopyBox's own main window, preventing accidental card activation.
/// Auto-expires after `SUPPRESS_MAIN_CLICK_TTL_MS` so stale flags can never swallow later clicks.
pub fn take_suppressed_outside_click() -> bool {
    let stamped = SUPPRESS_NEXT_MAIN_CLICK_MS.swap(0, Ordering::AcqRel);
    is_suppressed_click_fresh(stamped, popup_mono_ms())
}

#[derive(Debug, Clone)]
pub struct PopupMenuHeader {
    pub title: String,
    pub version: String,
    /// Optional status pill on the right of the header: `(label, accent_or_alert)`
    pub status_badge: Option<(String, bool)>,
}

#[derive(Debug, Clone)]
pub struct PopupMenuItem {
    pub id: u32,
    pub label: String,
    pub icon: Option<IconKind>,
    pub checked: bool,
    pub disabled: bool,
    pub danger: bool,
    pub shortcut: Option<String>,
    pub submenu: Vec<PopupMenuEntry>,
}

impl PopupMenuItem {
    pub fn new(id: u32, label: impl Into<String>) -> Self {
        Self {
            id,
            label: label.into(),
            icon: None,
            checked: false,
            disabled: false,
            danger: false,
            shortcut: None,
            submenu: Vec::new(),
        }
    }

    pub fn icon(mut self, icon: IconKind) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn danger(mut self, danger: bool) -> Self {
        self.danger = danger;
        self
    }

    pub fn shortcut(mut self, shortcut: impl Into<String>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    pub fn submenu(mut self, entries: Vec<PopupMenuEntry>) -> Self {
        self.submenu = entries;
        self
    }
}

#[derive(Debug, Clone)]
pub enum PopupMenuEntry {
    Item(PopupMenuItem),
    Separator,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopupPlacement {
    /// Opens downward-right from cursor (flips cleanly if near screen edges).
    CursorStandard,
    /// Opens upward above tray cursor / taskbar (or below top taskbar), clamped inside work area.
    TrayUpward,
}

#[derive(Debug, Clone)]
pub struct PopupMenuMetrics {
    pub panel_w: f32,
    pub panel_h: f32,
    pub content_h: f32,
    pub surface_w: f32,
    pub surface_h: f32,
    pub header_h: f32,
    pub row_h: f32,
    pub has_left_column: bool,
    pub row_rects: Vec<(usize, RectF)>,
}

pub fn measure_popup_menu(
    gfx: &GfxContext,
    header: Option<&PopupMenuHeader>,
    entries: &[PopupMenuEntry],
    max_panel_h: f32,
) -> PopupMenuMetrics {
    let ui_sc = gfx.ui_font_scale.clamp(0.88, 1.24);
    let row_h = (ROW_H * (1.0 + (ui_sc - 1.0).max(0.0) * 0.65))
        .round()
        .max(ROW_H);
    let max_panel_w = (336.0 * (1.0 + (ui_sc - 1.0).max(0.0) * 0.75))
        .round()
        .max(336.0);
    let has_left_column = entries.iter().any(|e| match e {
        PopupMenuEntry::Item(it) => it.icon.is_some() || it.checked,
        PopupMenuEntry::Separator => false,
    });
    let left_pad = if has_left_column { 36.0 } else { 14.0 };

    let mut max_w: f32 = if header.is_some() { 224.0 } else { 164.0 };
    if let Some(hdr) = header {
        let mut hw =
            12.0 + 20.0 + 8.0 + gfx.measure_text_width(&hdr.title, FontRole::Title13Semi) + 6.0;
        if !hdr.version.is_empty() {
            hw += gfx.measure_text_width(&hdr.version, FontRole::Ui10) + 12.0;
        }
        if let Some((ref badge, _)) = hdr.status_badge {
            hw += gfx.measure_text_width(badge, FontRole::Ui10) + 28.0;
        }
        max_w = max_w.max(hw + 12.0);
    }

    let mut content_y = PAD_Y;
    let mut row_rects = Vec::new();
    for (idx, entry) in entries.iter().enumerate() {
        match entry {
            PopupMenuEntry::Separator => {
                content_y += SEP_H;
            }
            PopupMenuEntry::Item(it) => {
                let lw = gfx.measure_text_width(&it.label, FontRole::Ui115Med);
                let right_w = if !it.submenu.is_empty() {
                    26.0
                } else if it.checked && it.icon.is_some() {
                    26.0
                } else if let Some(ref sc) = it.shortcut {
                    gfx.measure_text_width(sc, FontRole::Ui10) + 24.0
                } else {
                    12.0
                };
                max_w = max_w.max(left_pad + lw + right_w + PAD_X);
                row_rects.push((idx, RectF::new(PAD_X, content_y, 0.0, row_h)));
                content_y += row_h;
            }
        }
    }
    content_y += PAD_Y;

    let panel_w = max_w.clamp(164.0, max_panel_w).round();
    let header_h = if header.is_some() {
        (HEADER_H * (1.0 + (ui_sc - 1.0).max(0.0) * 0.45))
            .round()
            .max(HEADER_H)
    } else {
        0.0
    };
    let total_h = header_h + content_y;
    let panel_h = total_h.min(max_panel_h.max(120.0)).round();

    for (_, r) in &mut row_rects {
        r.w = panel_w - PAD_X * 2.0;
    }

    PopupMenuMetrics {
        panel_w,
        panel_h,
        content_h: content_y,
        surface_w: panel_w + POPUP_SHADOW_PAD * 2.0,
        surface_h: panel_h + POPUP_SHADOW_PAD * 2.0,
        header_h,
        row_h,
        has_left_column,
        row_rects,
    }
}

/// Pure Direct2D renderer for a single themed popup menu surface (reusable for both live windows
/// and offscreen visual regression PNG tests!).
pub fn render_popup_menu_surface(
    c: &Canvas<'_>,
    th: &ThemeRuntime,
    header: Option<&PopupMenuHeader>,
    entries: &[PopupMenuEntry],
    metrics: &PopupMenuMetrics,
    hovered_idx: Option<usize>,
    active_sub_idx: Option<usize>,
    scroll_y: f32,
) {
    c.clear(Rgba::new(0, 0, 0, 0));

    let panel = RectF::new(
        POPUP_SHADOW_PAD,
        POPUP_SHADOW_PAD,
        metrics.panel_w,
        metrics.panel_h,
    );

    // 1. Soft multi-ring ambient drop shadow (matches Windows 11 Fluent + CopyBox aesthetic)
    let shadow_layers: [(f32, f32, u8); 4] = if th.spec.is_light {
        [(4.0, 3.2, 10), (3.0, 2.2, 16), (2.0, 1.3, 22), (1.0, 0.6, 26)]
    } else {
        [(4.5, 3.6, 22), (3.2, 2.5, 34), (2.0, 1.4, 46), (1.0, 0.7, 56)]
    };
    for (dy, spread, alpha) in shadow_layers {
        let sr = RectF::new(
            panel.x - spread * 0.65,
            panel.y + dy - spread * 0.25,
            panel.w + spread * 1.3,
            panel.h + spread * 1.0,
        );
        c.fill_rounded(sr, CORNER_R + spread * 0.55, Rgba::new(0, 0, 0, alpha));
    }

    // 2. Main rounded panel body synced to active CopyBox theme (never diluted by main window opacity!)
    let bg_alpha = if th.spec.is_light { 252 } else { 246 };
    let surface_bg = th.spec.surface.with_alpha(bg_alpha);
    let popup_hover_solid = th.spec.surface_hover.with_alpha(255);
    let popup_hover_parent = th.spec.surface_hover.with_alpha(if th.spec.is_light { 225 } else { 215 });
    let popup_border = th.spec.border.with_alpha(if th.spec.is_light { 225 } else { 215 });
    let text_muted = if th.spec.is_light {
        Rgba::new(0x70, 0x70, 0x76, 255)
    } else {
        th.text_secondary.with_alpha_override(195)
    };
    let panel_right = panel.x + panel.w;
    let panel_bottom = panel.y + panel.h;
    c.fill_rounded(panel, CORNER_R, surface_bg);

    // Subtle frosted inner highlight on dark themes for crisp glass edge definition
    if !th.spec.is_light {
        c.stroke_rounded(
            panel.inset(1.2),
            CORNER_R - 1.0,
            0.8,
            Rgba::new(255, 255, 255, 16),
        );
    }

    // 3. Optional branded header strip (used for System Tray menu)
    let mut list_top = panel.y;
    if let Some(hdr) = header {
        let hdr_r = RectF::new(panel.x, panel.y, panel.w, metrics.header_h);
        let hdr_bg = if th.spec.is_light {
            th.spec.header.with_alpha(248)
        } else {
            th.spec.header.with_alpha(232)
        };
        c.fill_top_rounded(hdr_r, CORNER_R, hdr_bg);

        draw_app_logo_mark(c, panel.x + 11.0, panel.y + (metrics.header_h - 20.0) * 0.5);

        let ui_sc = c.gfx.ui_font_scale.clamp(0.88, 1.24);
        let mut text_right_limit = panel_right - 10.0;
        if let Some((ref badge, alert)) = hdr.status_badge {
            let bw = (c.gfx.measure_text_width(badge, FontRole::Ui10) + 14.0)
                .clamp(40.0, (104.0 * ui_sc).round());
            let bh = (18.0 * ui_sc).clamp(18.0, metrics.header_h - 8.0).round();
            let br = RectF::new(
                panel_right - bw - 10.0,
                panel.y + (metrics.header_h - bh) * 0.5,
                bw,
                bh,
            );
            text_right_limit = br.x - 6.0;
            let (pill_bg, pill_fg) = if alert {
                (
                    th.danger.with_alpha_override(if th.spec.is_light { 24 } else { 42 }),
                    th.danger,
                )
            } else {
                (
                    th.accent.with_alpha_override(if th.spec.is_light { 22 } else { 40 }),
                    th.accent,
                )
            };
            c.fill_rounded(br, 9.0, pill_bg);
            c.draw_text(
                badge,
                br,
                FontRole::Ui10,
                pill_fg,
                TextAlign::Center,
                true,
            );
        }

        let title_x = panel.x + 37.0;
        let max_title_w = (text_right_limit - title_x).max(24.0);
        let raw_title_w = c.gfx.measure_text_width(&hdr.title, FontRole::Title13Semi);
        let title_w = raw_title_w.min(max_title_w);
        c.draw_text(
            &hdr.title,
            RectF::new(title_x, panel.y, title_w + 2.0, metrics.header_h),
            FontRole::Title13Semi,
            th.text_primary,
            TextAlign::Left,
            true,
        );

        if !hdr.version.is_empty() {
            let ver_x = title_x + title_w + 5.0;
            let avail_ver_w = text_right_limit - ver_x;
            if avail_ver_w >= 24.0 {
                c.draw_text(
                    &hdr.version,
                    RectF::new(ver_x, panel.y + 1.0, avail_ver_w, metrics.header_h),
                    FontRole::Ui10,
                    text_muted,
                    TextAlign::Left,
                    true,
                );
            }
        }

        c.draw_line(
            panel.x + 1.0,
            panel.y + metrics.header_h,
            panel_right - 1.0,
            panel.y + metrics.header_h,
            1.0,
            popup_border,
        );
        list_top = panel.y + metrics.header_h;
    }

    // 4. Clipped menu items & separators
    let body_r = RectF::new(panel.x, list_top, panel.w, (panel_bottom - list_top).max(1.0));
    let has_scroll = metrics.content_h > body_r.h + 1.0;
    c.push_clip(body_r);

    let row_h = metrics.row_h.max(ROW_H);
    let label_offset_x = if metrics.has_left_column { 36.0 } else { 14.0 };
    let mut y = list_top + PAD_Y - scroll_y;
    for (idx, entry) in entries.iter().enumerate() {
        match entry {
            PopupMenuEntry::Separator => {
                let sy = y + SEP_H * 0.5;
                if sy >= list_top - 2.0 && sy <= panel_bottom + 2.0 {
                    c.draw_line(
                        panel.x + 10.0,
                        sy,
                        panel_right - 10.0,
                        sy,
                        1.0,
                        popup_border.with_alpha_override(if th.spec.is_light { 165 } else { 155 }),
                    );
                }
                y += SEP_H;
            }
            PopupMenuEntry::Item(it) => {
                let row_r = RectF::new(
                    panel.x + PAD_X,
                    y,
                    panel.w - PAD_X * 2.0 - if has_scroll { 4.0 } else { 0.0 },
                    row_h,
                );
                y += row_h;
                if row_r.y + row_r.h < list_top || row_r.y > panel_bottom {
                    continue;
                }

                let is_hov = hovered_idx == Some(idx) && !it.disabled;
                let is_sub_open = active_sub_idx == Some(idx) && !it.disabled;
                let highlight = is_hov || is_sub_open;

                if highlight {
                    let fill = if it.danger {
                        th.danger.with_alpha_override(if th.spec.is_light { 24 } else { 44 })
                    } else if is_sub_open && !is_hov {
                        popup_hover_parent
                    } else {
                        popup_hover_solid
                    };
                    c.fill_rounded(row_r, 6.0, fill);
                    if is_sub_open && !it.danger {
                        c.stroke_rounded(
                            row_r.inset(0.5),
                            6.0,
                            0.9,
                            th.accent.with_alpha_override(115),
                        );
                    }
                }

                let icon_col = if it.disabled {
                    text_muted
                } else if it.danger {
                    th.danger
                } else if it.checked {
                    th.accent
                } else if highlight {
                    th.text_primary
                } else {
                    th.text_secondary
                };

                let text_col = if it.disabled {
                    text_muted
                } else if it.danger {
                    th.danger
                } else {
                    th.text_primary
                };

                // Left icon / checkmark column
                let icon_r = RectF::new(panel.x + 14.0, row_r.y + (row_h - 14.0) * 0.5, 14.0, 14.0);
                if let Some(ic) = it.icon {
                    draw_icon(c, ic, icon_r, icon_col);
                } else if it.checked {
                    draw_icon(
                        c,
                        IconKind::Check,
                        icon_r,
                        if it.disabled { text_muted } else { th.accent },
                    );
                }

                // Right affordance (submenu chevron / checked checkmark / shortcut hint)
                let row_right = row_r.x + row_r.w;
                let mut right_reserve = 12.0;
                if !it.submenu.is_empty() {
                    let chev_r = RectF::new(
                        row_right - 16.0,
                        row_r.y + (row_h - 12.0) * 0.5,
                        12.0,
                        12.0,
                    );
                    draw_icon(
                        c,
                        IconKind::ChevronRight,
                        chev_r,
                        if highlight {
                            th.text_primary
                        } else {
                            th.text_secondary
                        },
                    );
                    right_reserve = 26.0;
                } else if it.checked && it.icon.is_some() {
                    let chk_r = RectF::new(
                        row_right - 16.0,
                        row_r.y + (row_h - 12.0) * 0.5,
                        12.0,
                        12.0,
                    );
                    draw_icon(
                        c,
                        IconKind::Check,
                        chk_r,
                        if it.disabled { text_muted } else { th.accent },
                    );
                    right_reserve = 26.0;
                } else if let Some(ref sc) = it.shortcut {
                    let sw = c.gfx.measure_text_width(sc, FontRole::Ui10) + 6.0;
                    let sc_r = RectF::new(row_right - 6.0 - sw, row_r.y, sw, row_h);
                    c.draw_text(
                        sc,
                        sc_r,
                        FontRole::Ui10,
                        text_muted,
                        TextAlign::Right,
                        true,
                    );
                    right_reserve = sw + 18.0;
                }

                let lbl_x = panel.x + label_offset_x;
                let lbl_w = (panel_right - right_reserve - if has_scroll { 4.0 } else { 0.0 } - lbl_x)
                    .max(40.0);
                let font = if highlight || it.checked {
                    FontRole::Ui115Med
                } else {
                    FontRole::Ui115
                };
                c.draw_text(
                    &it.label,
                    RectF::new(lbl_x, row_r.y, lbl_w, row_h),
                    font,
                    text_col,
                    TextAlign::Left,
                    true,
                );
            }
        }
    }

    // Subtle overflow scrollbar indicator when menu height exceeds screen work area
    if has_scroll {
        let track_h = (body_r.h - 10.0).max(20.0);
        let max_scroll = (metrics.content_h - body_r.h).max(1.0);
        let thumb_h = ((body_r.h / metrics.content_h) * track_h).clamp(18.0, track_h);
        let ratio = (scroll_y / max_scroll).clamp(0.0, 1.0);
        let thumb_y = body_r.y + 5.0 + ratio * (track_h - thumb_h);
        let thumb_r = RectF::new(panel_right - 5.0, thumb_y, 3.0, thumb_h);
        c.fill_rounded(
            thumb_r,
            1.5,
            th.text_secondary.with_alpha_override(if th.spec.is_light { 110 } else { 125 }),
        );
    }

    c.pop_clip();

    // 5. Crisp outer 1px border (drawn last so it stays unbroken around header & body)
    c.stroke_rounded(panel.inset(0.5), CORNER_R, 1.0, popup_border);
}

// ---------------------------------------------------------------------------
// Live Win32 Layered Modal Popup Menu Engine (Root + Hover Submenu Flyout)
// ---------------------------------------------------------------------------

thread_local! {
    static ACTIVE_SESSION: Cell<*const RefCell<PopupSession>> = const { Cell::new(std::ptr::null()) };
}

struct SessionGuard;
impl Drop for SessionGuard {
    fn drop(&mut self) {
        ACTIVE_SESSION.with(|c| c.set(std::ptr::null()));
        ACTIVE_POPUP_ROOT_HWND.store(0, Ordering::Release);
    }
}

struct HookGuard(Option<HHOOK>);
impl Drop for HookGuard {
    fn drop(&mut self) {
        if let Some(h) = self.0.take() {
            unsafe {
                let _ = UnhookWindowsHookEx(h);
            }
        }
    }
}

struct PopupSession {
    gfx: *const GfxContext,
    th: ThemeRuntime,
    dpi_scale: f32,
    work_rect: RECT,
    initial_fg: HWND,

    // Root popup window
    root_hwnd: HWND,
    root_surface: LayeredSurface,
    root_thumbs: ThumbCache,
    root_header: Option<PopupMenuHeader>,
    root_entries: Vec<PopupMenuEntry>,
    root_metrics: PopupMenuMetrics,
    root_hovered: Option<usize>,
    root_scroll_y: f32,
    root_tracking_leave: bool,

    // Cascaded submenu flyout window (created lazily when hovering a submenu item)
    sub_hwnd: Option<HWND>,
    sub_surface: Option<LayeredSurface>,
    sub_thumbs: ThumbCache,
    active_sub_idx: Option<usize>,
    sub_metrics: Option<PopupMenuMetrics>,
    sub_hovered: Option<usize>,
    sub_scroll_y: f32,
    sub_tracking_leave: bool,
    sub_on_right: bool,
    sub_panel_rect_px: Option<RECT>,
    sub_aim_anchor: Option<POINT>,
    pending_hover_after_sub: Option<usize>,
    keyboard_in_sub: bool,

    // Anti-accidental-click guard: require matching button-down inside popup before button-up activates
    pressed_in_popup: Option<(HWND, u32)>,

    // Result
    selected_cmd: Option<u32>,
    done: bool,
}

impl Drop for PopupSession {
    fn drop(&mut self) {
        unsafe {
            let _ = KillTimer(self.root_hwnd, TIMER_SUB_CLOSE);
            let _ = KillTimer(self.root_hwnd, TIMER_FG_WATCH);
            if let Some(sh) = self.sub_hwnd.take() {
                let _ = ShowWindow(sh, SW_HIDE);
                let _ = DestroyWindow(sh);
            }
            if !self.root_hwnd.0.is_null() {
                let _ = ShowWindow(self.root_hwnd, SW_HIDE);
                let _ = DestroyWindow(self.root_hwnd);
                self.root_hwnd = HWND::default();
            }
        }
    }
}

fn ensure_row_visible(metrics: &PopupMenuMetrics, idx: usize, scroll_y: &mut f32) {
    let view_h = (metrics.panel_h - metrics.header_h).max(20.0);
    let max_scroll = (metrics.content_h - view_h).max(0.0);
    if max_scroll <= 0.5 {
        *scroll_y = 0.0;
        return;
    }
    if let Some((_, r)) = metrics.row_rects.iter().find(|(i, _)| *i == idx) {
        let top = (r.y - PAD_Y).max(0.0);
        let bottom = r.y + r.h + PAD_Y;
        if top < *scroll_y {
            *scroll_y = top.clamp(0.0, max_scroll);
        } else if bottom > *scroll_y + view_h {
            *scroll_y = (bottom - view_h).clamp(0.0, max_scroll);
        }
    }
}

/// Standard 2D point-in-triangle check for Safe Triangle submenu diagonal cursor grace.
fn point_in_triangle(p: POINT, a: POINT, b: POINT, c: POINT) -> bool {
    let cross = |o: POINT, u: POINT, v: POINT| -> i64 {
        (u.x as i64 - o.x as i64) * (v.y as i64 - o.y as i64)
            - (u.y as i64 - o.y as i64) * (v.x as i64 - o.x as i64)
    };
    let d1 = cross(p, a, b);
    let d2 = cross(p, b, c);
    let d3 = cross(p, c, a);
    let has_neg = d1 < 0 || d2 < 0 || d3 < 0;
    let has_pos = d1 > 0 || d2 > 0 || d3 > 0;
    !(has_neg && has_pos)
}

impl PopupSession {
    fn gfx(&self) -> &GfxContext {
        unsafe { &*self.gfx }
    }

    fn hit_test_entries(
        entries: &[PopupMenuEntry],
        metrics: &PopupMenuMetrics,
        scroll_y: f32,
        dip_x: f32,
        dip_y: f32,
    ) -> Option<usize> {
        let panel_x = POPUP_SHADOW_PAD;
        let panel_y = POPUP_SHADOW_PAD;
        let body_top = panel_y + metrics.header_h;
        let body_bottom = panel_y + metrics.panel_h;
        if dip_x < panel_x + PAD_X
            || dip_x > panel_x + metrics.panel_w - PAD_X
            || dip_y < body_top
            || dip_y > body_bottom
        {
            return None;
        }
        let local_y = dip_y - body_top + scroll_y;
        for &(idx, r) in &metrics.row_rects {
            if local_y >= r.y && local_y < r.y + r.h {
                if let Some(PopupMenuEntry::Item(it)) = entries.get(idx) {
                    if !it.disabled {
                        return Some(idx);
                    }
                }
                return None;
            }
        }
        None
    }

    fn render_root(&mut self) {
        let gfx = unsafe { &*self.gfx };
        let th = &self.th;
        let hdr = self.root_header.as_ref();
        let entries = &self.root_entries;
        let metrics = &self.root_metrics;
        let hov = self.root_hovered;
        let sub_idx = self.active_sub_idx;
        let scroll = self.root_scroll_y;
        let _ = self.root_surface.render_and_present(
            self.root_hwnd,
            gfx,
            &mut self.root_thumbs,
            self.dpi_scale,
            |canvas| {
                render_popup_menu_surface(
                    canvas, th, hdr, entries, metrics, hov, sub_idx, scroll,
                );
            },
        );
    }

    fn render_sub_at(&mut self, pos: Option<POINT>) {
        let Some(sub_hwnd) = self.sub_hwnd else {
            return;
        };
        let Some(parent_idx) = self.active_sub_idx else {
            return;
        };
        let Some(PopupMenuEntry::Item(parent)) = self.root_entries.get(parent_idx) else {
            return;
        };
        let Some(ref metrics) = self.sub_metrics else {
            return;
        };
        let Some(ref mut surf) = self.sub_surface else {
            return;
        };
        let gfx = unsafe { &*self.gfx };
        let th = &self.th;
        let hov = self.sub_hovered;
        let scroll = self.sub_scroll_y;
        let sub_entries = &parent.submenu;
        if surf
            .render_only(gfx, &mut self.sub_thumbs, self.dpi_scale, |canvas| {
                render_popup_menu_surface(
                    canvas,
                    th,
                    None,
                    sub_entries,
                    metrics,
                    hov,
                    None,
                    scroll,
                );
            })
            .is_ok()
        {
            let _ = surf.present_at(sub_hwnd, pos, 255);
        }
    }

    fn render_sub(&mut self) {
        self.render_sub_at(None);
    }

    fn open_submenu(&mut self, parent_idx: usize, focus_first: bool) {
        let Some(PopupMenuEntry::Item(parent)) = self.root_entries.get(parent_idx) else {
            return;
        };
        if parent.submenu.is_empty() || parent.disabled {
            return;
        }
        if self.active_sub_idx == Some(parent_idx) && self.sub_hwnd.is_some() {
            if focus_first {
                self.keyboard_in_sub = true;
                self.sub_hovered = first_selectable(&parent.submenu);
                if let (Some(idx), Some(ref metrics)) = (self.sub_hovered, &self.sub_metrics) {
                    ensure_row_visible(metrics, idx, &mut self.sub_scroll_y);
                }
                self.render_sub();
            }
            return;
        }

        let max_h = ((self.work_rect.bottom - self.work_rect.top) as f32 / self.dpi_scale - 16.0)
            .max(160.0);
        let sub_metrics = measure_popup_menu(self.gfx(), None, &parent.submenu, max_h);
        let px_w = (sub_metrics.surface_w * self.dpi_scale).round().max(80.0) as i32;
        let px_h = (sub_metrics.surface_h * self.dpi_scale).round().max(40.0) as i32;

        // Compute screen position attached seamlessly beside parent row
        let root_rc = get_window_rect(self.root_hwnd).unwrap_or(RECT::default());
        let pad_px = (POPUP_SHADOW_PAD * self.dpi_scale).round() as i32;
        let root_panel_left = root_rc.left + pad_px;
        let root_panel_right = root_rc.right - pad_px;
        let row_y_dip = self
            .root_metrics
            .row_rects
            .iter()
            .find(|(i, _)| *i == parent_idx)
            .map(|(_, r)| r.y)
            .unwrap_or(PAD_Y);
        let row_screen_y = root_rc.top
            + ((POPUP_SHADOW_PAD + self.root_metrics.header_h + row_y_dip - self.root_scroll_y
                - PAD_Y)
                * self.dpi_scale)
                .round() as i32;

        let sub_panel_px_w = (sub_metrics.panel_w * self.dpi_scale).round() as i32;
        let sub_panel_px_h = (sub_metrics.panel_h * self.dpi_scale).round() as i32;
        let overlap_px = (2.0 * self.dpi_scale).round() as i32;
        let margin_px = (6.0 * self.dpi_scale).round() as i32;

        let right_candidate = root_panel_right - overlap_px;
        let (panel_x, on_right) =
            if right_candidate + sub_panel_px_w <= self.work_rect.right - margin_px {
                (right_candidate, true)
            } else {
                let left_candidate = root_panel_left - sub_panel_px_w + overlap_px;
                if left_candidate >= self.work_rect.left + margin_px {
                    (left_candidate, false)
                } else {
                    (
                        (self.work_rect.right - margin_px - sub_panel_px_w)
                            .max(self.work_rect.left),
                        true,
                    )
                }
            };

        let panel_y = row_screen_y.clamp(
            self.work_rect.top + margin_px,
            (self.work_rect.bottom - margin_px - sub_panel_px_h)
                .max(self.work_rect.top + margin_px),
        );
        let win_x = panel_x - pad_px;
        let win_y = panel_y - pad_px;

        // Lazily create submenu HWND (with WS_EX_NOACTIVATE so root stays active!)
        if self.sub_hwnd.is_none() {
            unsafe {
                if let Ok(hinst) = GetModuleHandleW(None) {
                    if let Ok(h) = CreateWindowExW(
                        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_NOACTIVATE,
                        POPUP_CLASS_NAME,
                        w!("CopyBox Submenu"),
                        WS_POPUP,
                        win_x,
                        win_y,
                        px_w,
                        px_h,
                        None,
                        None,
                        hinst,
                        None,
                    ) {
                        self.sub_hwnd = Some(h);
                    }
                }
            }
        }
        let Some(sub_hwnd) = self.sub_hwnd else {
            return;
        };

        if self.sub_surface.is_none() {
            self.sub_surface = LayeredSurface::new(self.gfx(), px_w as u32, px_h as u32).ok();
        }
        let Some(ref mut surf) = self.sub_surface else {
            // Never show an unrendered blank ghost window if surface creation failed!
            return;
        };
        if surf.ensure_size(px_w as u32, px_h as u32).is_err() {
            return;
        }

        self.active_sub_idx = Some(parent_idx);
        self.sub_metrics = Some(sub_metrics);
        self.sub_scroll_y = 0.0;
        self.sub_on_right = on_right;
        self.sub_panel_rect_px = Some(RECT {
            left: panel_x,
            top: panel_y,
            right: panel_x + sub_panel_px_w,
            bottom: panel_y + sub_panel_px_h,
        });
        self.sub_aim_anchor = None;
        self.sub_hovered = if focus_first {
            first_selectable(&parent.submenu)
        } else {
            None
        };
        self.keyboard_in_sub = focus_first;
        self.pending_hover_after_sub = None;
        unsafe {
            let _ = KillTimer(self.root_hwnd, TIMER_SUB_CLOSE);
        }
        // Render new submenu pixels and present atomically at `(win_x, win_y)` BEFORE revealing,
        // eliminating 1-frame ghost flicker when switching directly between two submenus!
        self.render_sub_at(Some(POINT { x: win_x, y: win_y }));
        unsafe {
            let _ = ShowWindow(sub_hwnd, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(
                sub_hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            );
        }
        self.render_root();
    }

    fn close_submenu(&mut self) {
        unsafe {
            let _ = KillTimer(self.root_hwnd, TIMER_SUB_CLOSE);
        }
        self.pending_hover_after_sub = None;
        self.sub_aim_anchor = None;
        self.sub_panel_rect_px = None;
        self.keyboard_in_sub = false;
        if self.active_sub_idx.take().is_some() {
            self.sub_hovered = None;
            self.sub_metrics = None;
            self.sub_tracking_leave = false;
            if let Some(sh) = self.sub_hwnd {
                unsafe {
                    let _ = ShowWindow(sh, SW_HIDE);
                }
            }
            self.render_root();
        }
    }

    fn point_in_hwnd_panel(&self, hwnd: HWND, screen_pt: POINT) -> bool {
        let pad = (POPUP_SHADOW_PAD * self.dpi_scale).round() as i32;
        if let Some(rc) = get_window_rect(hwnd) {
            screen_pt.x >= rc.left + pad
                && screen_pt.x <= rc.right - pad
                && screen_pt.y >= rc.top + pad
                && screen_pt.y <= rc.bottom - pad
        } else {
            false
        }
    }

    fn point_inside_any_popup(&self, screen_pt: POINT) -> bool {
        if self.point_in_hwnd_panel(self.root_hwnd, screen_pt) {
            return true;
        }
        if self.active_sub_idx.is_some() {
            if let Some(sh) = self.sub_hwnd {
                if self.point_in_hwnd_panel(sh, screen_pt) {
                    return true;
                }
            }
        }
        false
    }

    fn handle_mouse_move(&mut self, hwnd: HWND, dip_x: f32, dip_y: f32) {
        if hwnd == self.root_hwnd {
            if !self.root_tracking_leave {
                self.root_tracking_leave = true;
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                unsafe {
                    let _ = TrackMouseEvent(&mut tme);
                }
            }

            let cur_screen = get_cursor_pos();
            let hit = Self::hit_test_entries(
                &self.root_entries,
                &self.root_metrics,
                self.root_scroll_y,
                dip_x,
                dip_y,
            );

            // Standard Safe Triangle diagonal-aim grace period (DPI & polling-rate independent!)
            if let Some(active_sub) = self.active_sub_idx {
                if hit == Some(active_sub) {
                    // Refresh anchor while still inside the parent submenu row
                    self.sub_aim_anchor = cur_screen;
                    unsafe {
                        let _ = KillTimer(self.root_hwnd, TIMER_SUB_CLOSE);
                    }
                    self.pending_hover_after_sub = None;
                } else if let (Some(cur), Some(anchor), Some(sub_rc)) =
                    (cur_screen, self.sub_aim_anchor, self.sub_panel_rect_px)
                {
                    let edge_x = if self.sub_on_right {
                        sub_rc.left
                    } else {
                        sub_rc.right
                    };
                    let v_pad = (12.0 * self.dpi_scale).round() as i32;
                    let c_top = POINT {
                        x: edge_x,
                        y: sub_rc.top - v_pad,
                    };
                    let c_bot = POINT {
                        x: edge_x,
                        y: sub_rc.bottom + v_pad,
                    };
                    if point_in_triangle(cur, anchor, c_top, c_bot) {
                        self.pending_hover_after_sub = hit;
                        unsafe {
                            let _ = SetTimer(self.root_hwnd, TIMER_SUB_CLOSE, 220, None);
                        }
                        return;
                    }
                }
            }

            self.apply_root_hover(hit);
        } else if Some(hwnd) == self.sub_hwnd {
            if !self.sub_tracking_leave {
                self.sub_tracking_leave = true;
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                unsafe {
                    let _ = TrackMouseEvent(&mut tme);
                }
            }
            unsafe {
                let _ = KillTimer(self.root_hwnd, TIMER_SUB_CLOSE);
            }
            self.pending_hover_after_sub = None;
            let Some(parent_idx) = self.active_sub_idx else {
                return;
            };
            let Some(PopupMenuEntry::Item(parent)) = self.root_entries.get(parent_idx) else {
                return;
            };
            let Some(ref metrics) = self.sub_metrics else {
                return;
            };
            let hit =
                Self::hit_test_entries(&parent.submenu, metrics, self.sub_scroll_y, dip_x, dip_y);
            if hit.is_some() {
                // Keep mouse & keyboard navigation seamlessly unified inside open submenu
                self.keyboard_in_sub = true;
            }
            if hit != self.sub_hovered {
                self.sub_hovered = hit;
                self.render_sub();
            }
        }
    }

    fn apply_root_hover(&mut self, hit: Option<usize>) {
        unsafe {
            let _ = KillTimer(self.root_hwnd, TIMER_SUB_CLOSE);
        }
        self.pending_hover_after_sub = None;
        self.keyboard_in_sub = false;

        let changed = hit != self.root_hovered;
        self.root_hovered = hit;

        if let Some(idx) = hit {
            let has_sub = matches!(
                self.root_entries.get(idx),
                Some(PopupMenuEntry::Item(it)) if !it.submenu.is_empty() && !it.disabled
            );
            if has_sub {
                if self.active_sub_idx != Some(idx) {
                    self.open_submenu(idx, false);
                    return;
                }
            } else if self.active_sub_idx.is_some() {
                self.close_submenu();
                return;
            }
        }
        if changed {
            self.render_root();
        }
    }

    fn handle_mouse_leave(&mut self, hwnd: HWND) {
        if hwnd == self.root_hwnd {
            self.root_tracking_leave = false;
            if self.root_hovered.is_some() {
                self.root_hovered = None;
                self.render_root();
            }
        } else if Some(hwnd) == self.sub_hwnd {
            self.sub_tracking_leave = false;
            if self.sub_hovered.is_some() {
                self.sub_hovered = None;
                self.render_sub();
            }
        }
    }

    fn handle_click(&mut self, hwnd: HWND, dip_x: f32, dip_y: f32) {
        if hwnd == self.root_hwnd {
            let hit = Self::hit_test_entries(
                &self.root_entries,
                &self.root_metrics,
                self.root_scroll_y,
                dip_x,
                dip_y,
            );
            if let Some(idx) = hit {
                if let Some(PopupMenuEntry::Item(it)) = self.root_entries.get(idx) {
                    if !it.submenu.is_empty() {
                        self.open_submenu(idx, false);
                    } else if !it.disabled && it.id != 0 {
                        self.selected_cmd = Some(it.id);
                        self.done = true;
                    }
                }
            }
        } else if Some(hwnd) == self.sub_hwnd {
            if let (Some(parent_idx), Some(ref metrics)) = (self.active_sub_idx, &self.sub_metrics) {
                if let Some(PopupMenuEntry::Item(parent)) = self.root_entries.get(parent_idx) {
                    if let Some(idx) = Self::hit_test_entries(
                        &parent.submenu,
                        metrics,
                        self.sub_scroll_y,
                        dip_x,
                        dip_y,
                    ) {
                        if let Some(PopupMenuEntry::Item(it)) = parent.submenu.get(idx) {
                            if !it.disabled && it.id != 0 {
                                self.selected_cmd = Some(it.id);
                                self.done = true;
                            }
                        }
                    }
                }
            }
        }
    }

    fn handle_wheel(&mut self, delta: f32, screen_pt: POINT) {
        let step = -delta * self.root_metrics.row_h.max(ROW_H) * 1.5;
        let over_sub = self.active_sub_idx.is_some()
            && self
                .sub_hwnd
                .is_some_and(|sh| self.point_in_hwnd_panel(sh, screen_pt));
        let over_root = self.point_in_hwnd_panel(self.root_hwnd, screen_pt);
        let scroll_sub = over_sub || (!over_root && self.keyboard_in_sub && self.active_sub_idx.is_some());

        if scroll_sub {
            if let Some(ref metrics) = self.sub_metrics {
                let max_scroll = (metrics.content_h - metrics.panel_h).max(0.0);
                if max_scroll > 0.5 {
                    self.sub_scroll_y = (self.sub_scroll_y + step).clamp(0.0, max_scroll);
                    self.render_sub();
                }
            }
        } else {
            let view_h = (self.root_metrics.panel_h - self.root_metrics.header_h).max(20.0);
            let max_scroll = (self.root_metrics.content_h - view_h).max(0.0);
            if max_scroll > 0.5 {
                let next = (self.root_scroll_y + step).clamp(0.0, max_scroll);
                if (next - self.root_scroll_y).abs() > 0.1 {
                    self.root_scroll_y = next;
                    if self.active_sub_idx.is_some() {
                        self.close_submenu();
                    } else {
                        self.render_root();
                    }
                }
            }
        }
    }

    fn handle_keydown(&mut self, vk: u16) {
        if vk == VK_ESCAPE.0 {
            if self.keyboard_in_sub {
                if let Some(parent_idx) = self.active_sub_idx {
                    self.close_submenu();
                    self.root_hovered = Some(parent_idx);
                    self.render_root();
                    return;
                }
            }
            self.selected_cmd = None;
            self.done = true;
            return;
        }

        if self.keyboard_in_sub {
            if let Some(parent_idx) = self.active_sub_idx {
                if let Some(PopupMenuEntry::Item(parent)) = self.root_entries.get(parent_idx) {
                    if vk == VK_LEFT.0 {
                        self.close_submenu();
                        self.root_hovered = Some(parent_idx);
                        self.render_root();
                        return;
                    }
                    if vk == VK_RIGHT.0 {
                        // Already inside submenu: do not fall through & reset selection to item 0!
                        return;
                    }
                    if vk == VK_DOWN.0 || vk == VK_UP.0 {
                        let next =
                            step_selectable(&parent.submenu, self.sub_hovered, vk == VK_DOWN.0);
                        if next != self.sub_hovered {
                            self.sub_hovered = next;
                            if let (Some(idx), Some(ref metrics)) = (next, &self.sub_metrics) {
                                ensure_row_visible(metrics, idx, &mut self.sub_scroll_y);
                            }
                            self.render_sub();
                        }
                        return;
                    }
                    if vk == VK_RETURN.0 || vk == VK_SPACE.0 {
                        if let Some(idx) = self.sub_hovered {
                            if let Some(PopupMenuEntry::Item(it)) = parent.submenu.get(idx) {
                                if !it.disabled && it.id != 0 {
                                    self.selected_cmd = Some(it.id);
                                    self.done = true;
                                }
                            }
                        }
                        return;
                    }
                }
            }
        }

        if vk == VK_DOWN.0 || vk == VK_UP.0 {
            let cur = self.root_hovered.or(self.active_sub_idx);
            let next = step_selectable(&self.root_entries, cur, vk == VK_DOWN.0);
            if next != self.root_hovered {
                self.root_hovered = next;
                if let Some(idx) = next {
                    ensure_row_visible(&self.root_metrics, idx, &mut self.root_scroll_y);
                }
                if self.active_sub_idx.is_some() && self.active_sub_idx != next {
                    self.close_submenu();
                } else {
                    self.render_root();
                }
            }
        } else if vk == VK_RIGHT.0 {
            if let Some(idx) = self.root_hovered.or(self.active_sub_idx) {
                if matches!(
                    self.root_entries.get(idx),
                    Some(PopupMenuEntry::Item(it)) if !it.submenu.is_empty() && !it.disabled
                ) {
                    self.open_submenu(idx, true);
                }
            }
        } else if vk == VK_RETURN.0 || vk == VK_SPACE.0 {
            if let Some(idx) = self.root_hovered {
                if let Some(PopupMenuEntry::Item(it)) = self.root_entries.get(idx) {
                    if !it.submenu.is_empty() {
                        self.open_submenu(idx, true);
                    } else if !it.disabled && it.id != 0 {
                        self.selected_cmd = Some(it.id);
                        self.done = true;
                    }
                }
            }
        }
    }
}

fn first_selectable(entries: &[PopupMenuEntry]) -> Option<usize> {
    entries.iter().position(|e| {
        matches!(
            e,
            PopupMenuEntry::Item(it) if !it.disabled
        )
    })
}

fn step_selectable(entries: &[PopupMenuEntry], cur: Option<usize>, forward: bool) -> Option<usize> {
    let selectable: Vec<usize> = entries
        .iter()
        .enumerate()
        .filter_map(|(i, e)| match e {
            PopupMenuEntry::Item(it) if !it.disabled => Some(i),
            _ => None,
        })
        .collect();
    if selectable.is_empty() {
        return None;
    }
    let Some(c) = cur else {
        return if forward {
            selectable.first().copied()
        } else {
            selectable.last().copied()
        };
    };
    let pos = selectable.iter().position(|&x| x == c);
    match pos {
        Some(p) => {
            let next_p = if forward {
                (p + 1) % selectable.len()
            } else {
                (p + selectable.len() - 1) % selectable.len()
            };
            Some(selectable[next_p])
        }
        None => selectable.first().copied(),
    }
}

unsafe extern "system" fn popup_mouse_ll_proc(
    ncode: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if ncode >= 0 {
        let msg = wparam.0 as u32;
        if matches!(
            msg,
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_NCLBUTTONDOWN | WM_NCRBUTTONDOWN
        ) {
            let ptr = ACTIVE_SESSION.with(|c| c.get());
            if !ptr.is_null() {
                if let Ok(s) = (*ptr).try_borrow() {
                    let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
                    if !s.point_inside_any_popup(info.pt) {
                        // NEVER call WindowFromPoint() inside WH_MOUSE_LL (it sends synchronous
                        // cross-process WM_NCHITTEST and can freeze the global mouse on hung apps!).
                        // Instead check CopyBox's own main window bounds via non-blocking GetWindowRect.
                        // Only left-clicks on the visible, non-minimized main window arm the guard,
                        // matching WM_LBUTTONDOWN consumption strictly.
                        if msg == WM_LBUTTONDOWN {
                            let main_raw = HOST_MAIN_HWND.load(Ordering::Relaxed);
                            if main_raw != 0 {
                                let main_hwnd = HWND(main_raw as *mut _);
                                if IsWindowVisible(main_hwnd).as_bool()
                                    && !IsIconic(main_hwnd).as_bool()
                                {
                                    if let Some(wr) = get_window_rect(main_hwnd) {
                                        if info.pt.x >= wr.left
                                            && info.pt.x <= wr.right
                                            && info.pt.y >= wr.top
                                            && info.pt.y <= wr.bottom
                                        {
                                            SUPPRESS_NEXT_MAIN_CLICK_MS
                                                .store(popup_mono_ms(), Ordering::Release);
                                        }
                                    }
                                }
                            }
                        }
                        let _ = PostMessageW(s.root_hwnd, WM_POPUP_DISMISS, WPARAM(0), LPARAM(0));
                    }
                }
            }
        }
    }
    CallNextHookEx(None, ncode, wparam, lparam)
}

unsafe extern "system" fn popup_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = ACTIVE_SESSION.with(|c| c.get());
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    // Safe re-entrancy guard: synchronous layout/creation messages (WM_WINDOWPOSCHANGED,
    // WM_SHOWWINDOW, WM_NCCREATE) fired while `PopupSession` is mutably borrowed fall cleanly
    // through to `DefWindowProcW` with ZERO `&mut` aliasing UB!
    let Ok(mut s) = (*ptr).try_borrow_mut() else {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    };

    match msg {
        WM_MOUSEACTIVATE => {
            if Some(hwnd) == s.sub_hwnd {
                return LRESULT(MA_NOACTIVATE as isize);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_MOUSEMOVE => {
            let dip_x = (lparam.0 & 0xFFFF) as i16 as f32 / s.dpi_scale;
            let dip_y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / s.dpi_scale;
            s.handle_mouse_move(hwnd, dip_x, dip_y);
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            s.handle_mouse_leave(hwnd);
            LRESULT(0)
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
            s.pressed_in_popup = Some((hwnd, msg));
            LRESULT(0)
        }
        WM_LBUTTONUP | WM_RBUTTONUP => {
            let expected_down = if msg == WM_LBUTTONUP {
                WM_LBUTTONDOWN
            } else {
                WM_RBUTTONDOWN
            };
            let matched = s.pressed_in_popup.take() == Some((hwnd, expected_down));
            if matched {
                let dip_x = (lparam.0 & 0xFFFF) as i16 as f32 / s.dpi_scale;
                let dip_y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / s.dpi_scale;
                s.handle_click(hwnd, dip_x, dip_y);
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) as i16) as f32 / 120.0;
            let screen_pt = POINT {
                x: (lparam.0 & 0xFFFF) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
            };
            s.handle_wheel(delta, screen_pt);
            LRESULT(0)
        }
        WM_KEYDOWN => {
            s.handle_keydown((wparam.0 & 0xFFFF) as u16);
            LRESULT(0)
        }
        WM_TIMER => {
            if hwnd == s.root_hwnd && wparam.0 == TIMER_SUB_CLOSE {
                let _ = KillTimer(hwnd, TIMER_SUB_CLOSE);
                let pending = s.pending_hover_after_sub.take();
                s.apply_root_hover(pending);
            } else if hwnd == s.root_hwnd && wparam.0 == TIMER_FG_WATCH {
                // Fallback Alt+Tab / focus-switch dismissal when an elevated window blocked SetForegroundWindow
                let fg = GetForegroundWindow();
                if !fg.0.is_null()
                    && fg != s.root_hwnd
                    && Some(fg) != s.sub_hwnd
                    && fg != s.initial_fg
                {
                    s.done = true;
                }
            }
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if hwnd == s.root_hwnd && (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE {
                let other = HWND(lparam.0 as *mut _);
                if Some(other) != s.sub_hwnd {
                    s.done = true;
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            s.done = true;
            LRESULT(0)
        }
        WM_DESTROY => {
            if hwnd == s.root_hwnd {
                s.root_hwnd = HWND::default();
                s.done = true;
            } else if Some(hwnd) == s.sub_hwnd {
                s.sub_hwnd = None;
            }
            LRESULT(0)
        }
        WM_CANCELMODE | WM_POPUP_DISMISS => {
            s.done = true;
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Computes `(panel_x, panel_y)` in physical screen coordinates for either `TrayUpward` or `CursorStandard`.
/// Handles bottom/top/left/right taskbars, tray overflow popups, negative secondary-monitor coordinates, and HiDPI.
pub fn compute_popup_panel_origin(
    cursor: POINT,
    clamp_rect: RECT,
    panel_px_w: i32,
    panel_px_h: i32,
    margin_px: i32,
    placement: PopupPlacement,
) -> (i32, i32) {
    let min_x = clamp_rect.left + margin_px;
    let max_x = (clamp_rect.right - margin_px - panel_px_w).max(min_x);
    let min_y = clamp_rect.top + margin_px;
    let max_y = (clamp_rect.bottom - margin_px - panel_px_h).max(min_y);

    match placement {
        PopupPlacement::TrayUpward => {
            let x = if cursor.x + panel_px_w <= clamp_rect.right - margin_px {
                cursor.x
            } else {
                clamp_rect.right - margin_px - panel_px_w
            }
            .clamp(min_x, max_x);
            let above = cursor.y.min(clamp_rect.bottom) - panel_px_h - margin_px;
            let y = if above >= min_y {
                above
            } else {
                // Top taskbar / tray overflow panel / upper left-right taskbar -> open below cursor!
                (cursor.y.max(clamp_rect.top) + margin_px).clamp(min_y, max_y)
            };
            (x, y)
        }
        PopupPlacement::CursorStandard => {
            let mut x = cursor.x;
            if x + panel_px_w > clamp_rect.right - margin_px {
                x = cursor.x - panel_px_w;
            }
            let x = x.clamp(min_x, max_x);
            let mut y = cursor.y;
            if y + panel_px_h > clamp_rect.bottom - margin_px {
                y = cursor.y - panel_px_h;
            }
            let y = y.clamp(min_y, max_y);
            (x, y)
        }
    }
}

/// Shows a CopyBox theme-matched Direct2D floating popup menu at the current cursor position
/// (with full submenu flyout, keyboard navigation, HiDPI scaling, and instant outside-click dismissal).
pub fn show_themed_popup_menu(
    gfx: &GfxContext,
    st: &AppState,
    header: Option<PopupMenuHeader>,
    entries: Vec<PopupMenuEntry>,
    placement: PopupPlacement,
) -> Option<u32> {
    show_themed_popup_menu_with_theme_zoom(
        gfx,
        ThemeRuntime::from_state(st),
        st.settings_mgr.settings.effective_ui_zoom(),
        header,
        entries,
        placement,
    )
}

pub fn show_themed_popup_menu_with_theme(
    gfx: &GfxContext,
    th: ThemeRuntime,
    header: Option<PopupMenuHeader>,
    entries: Vec<PopupMenuEntry>,
    placement: PopupPlacement,
) -> Option<u32> {
    show_themed_popup_menu_with_theme_zoom(gfx, th, 1.0, header, entries, placement)
}

pub fn show_themed_popup_menu_with_theme_zoom(
    gfx: &GfxContext,
    th: ThemeRuntime,
    ui_zoom: f32,
    header: Option<PopupMenuHeader>,
    entries: Vec<PopupMenuEntry>,
    placement: PopupPlacement,
) -> Option<u32> {
    if entries.is_empty() {
        return None;
    }
    if !ACTIVE_SESSION.with(|c| c.get().is_null()) {
        return None;
    }

    clear_suppressed_outside_click();
    let cursor = get_cursor_pos().unwrap_or(POINT { x: 400, y: 300 });
    let mon = get_monitor_bounds_at_point(cursor);
    let dpi_scale = ((mon.dpi_scale_x.max(1.0) as f32) * ui_zoom.clamp(0.85, 1.40)).max(0.85);
    let initial_fg = unsafe { GetForegroundWindow() };

    let clamp_rect = mon.work_rect;
    let max_panel_h = ((clamp_rect.bottom - clamp_rect.top) as f32 / dpi_scale - 16.0).max(160.0);
    let metrics = measure_popup_menu(gfx, header.as_ref(), &entries, max_panel_h);

    let px_w = (metrics.surface_w * dpi_scale).round().max(80.0) as i32;
    let px_h = (metrics.surface_h * dpi_scale).round().max(40.0) as i32;
    let panel_px_w = (metrics.panel_w * dpi_scale).round() as i32;
    let panel_px_h = (metrics.panel_h * dpi_scale).round() as i32;
    let pad_px = (POPUP_SHADOW_PAD * dpi_scale).round() as i32;
    let margin_px = (6.0 * dpi_scale).round() as i32;

    let (panel_x, panel_y) =
        compute_popup_panel_origin(cursor, clamp_rect, panel_px_w, panel_px_h, margin_px, placement);

    let win_x = panel_x - pad_px;
    let win_y = panel_y - pad_px;

    let root_hwnd = unsafe {
        let Ok(hinst) = GetModuleHandleW(None) else {
            return None;
        };
        REGISTER_POPUP_CLASS.call_once(|| {
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(popup_wnd_proc),
                hInstance: hinst.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: POPUP_CLASS_NAME,
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);
        });
        let Ok(h) = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            POPUP_CLASS_NAME,
            w!("CopyBox Menu"),
            WS_POPUP,
            win_x,
            win_y,
            px_w,
            px_h,
            None,
            None,
            hinst,
            None,
        ) else {
            return None;
        };
        h
    };

    let Ok(root_surface) = LayeredSurface::new(gfx, px_w as u32, px_h as u32) else {
        unsafe {
            let _ = DestroyWindow(root_hwnd);
        }
        return None;
    };

    let session = Box::new(RefCell::new(PopupSession {
        gfx: gfx as *const GfxContext,
        th,
        dpi_scale,
        work_rect: clamp_rect,
        initial_fg,
        root_hwnd,
        root_surface,
        root_thumbs: ThumbCache::with_budget(2, 512 * 1024),
        root_header: header,
        root_entries: entries,
        root_metrics: metrics,
        root_hovered: None,
        root_scroll_y: 0.0,
        root_tracking_leave: false,
        sub_hwnd: None,
        sub_surface: None,
        sub_thumbs: ThumbCache::with_budget(2, 512 * 1024),
        active_sub_idx: None,
        sub_metrics: None,
        sub_hovered: None,
        sub_scroll_y: 0.0,
        sub_tracking_leave: false,
        sub_on_right: true,
        sub_panel_rect_px: None,
        sub_aim_anchor: None,
        pending_hover_after_sub: None,
        keyboard_in_sub: false,
        pressed_in_popup: None,
        selected_cmd: None,
        done: false,
    }));

    session.borrow_mut().render_root();

    ACTIVE_SESSION.with(|c| c.set(&*session as *const RefCell<PopupSession>));
    ACTIVE_POPUP_ROOT_HWND.store(root_hwnd.0 as isize, Ordering::Release);
    let _session_guard = SessionGuard;

    let hook_guard = unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let h = SetWindowsHookExW(WH_MOUSE_LL, Some(popup_mouse_ll_proc), hinst, 0).ok();
        HookGuard(h)
    };

    unsafe {
        let _ = SetWindowPos(root_hwnd, HWND_TOPMOST, win_x, win_y, px_w, px_h, SWP_NOACTIVATE);
        let _ = ShowWindow(root_hwnd, SW_SHOW);
        bring_window_to_front(root_hwnd);
        let _ = SetFocus(root_hwnd);
        let _ = SetTimer(root_hwnd, TIMER_FG_WATCH, 120, None);

        let mut msg = MSG::default();
        while !session.borrow().done {
            let ret = GetMessageW(&mut msg, HWND::default(), 0, 0);
            if ret.0 <= 0 {
                if ret.0 == 0 {
                    // Preserve WM_QUIT for outer app loop
                    windows::Win32::UI::WindowsAndMessaging::PostQuitMessage(msg.wParam.0 as i32);
                }
                break;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    // Explicitly unhook mouse hook BEFORE dropping session / destroying HWNDs
    drop(hook_guard);
    let result = session.borrow().selected_cmd;
    // `_session_guard` drops first (clearing TLS + atomic), then `session` drops (destroying HWNDs)
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tray_upward_placement_handles_bottom_top_and_overflow() {
        let work = RECT {
            left: 0,
            top: 48,
            right: 1920,
            bottom: 1080,
        };
        // Top taskbar overflow panel click at y=110 (below top+12!), menu height=400 -> MUST open BELOW cursor, not teleport to bottom!
        let (x, y) = compute_popup_panel_origin(
            POINT { x: 1700, y: 110 },
            work,
            260,
            400,
            6,
            PopupPlacement::TrayUpward,
        );
        assert!(y >= 110 && y <= 140, "expected menu below top overflow cursor, got y={y}");
        assert!(x + 260 <= work.right - 6);

        // Standard bottom taskbar click -> opens cleanly ABOVE cursor
        let work_bot = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1032,
        };
        let (_, y2) = compute_popup_panel_origin(
            POINT { x: 1800, y: 1050 },
            work_bot,
            260,
            400,
            6,
            PopupPlacement::TrayUpward,
        );
        assert_eq!(y2, 1032 - 400 - 6);
    }

    #[test]
    fn test_safe_triangle_diagonal_submenu_aim() {
        let anchor = POINT { x: 200, y: 120 };
        let top = POINT { x: 300, y: 80 };
        let bot = POINT { x: 300, y: 360 };
        // Diagonal point heading toward bottom of submenu (even with 1px vertical step) is INSIDE
        assert!(point_in_triangle(POINT { x: 240, y: 180 }, anchor, top, bot));
        assert!(point_in_triangle(POINT { x: 210, y: 140 }, anchor, top, bot));
        // Moving straight down below anchor away from triangle is OUTSIDE
        assert!(!point_in_triangle(POINT { x: 195, y: 200 }, anchor, top, bot));
    }

    #[test]
    fn test_suppressed_outside_click_ttl_and_clear() {
        assert!(!is_suppressed_click_fresh(0, 100));
        assert!(is_suppressed_click_fresh(100, 100));
        assert!(is_suppressed_click_fresh(100, 100 + SUPPRESS_MAIN_CLICK_TTL_MS));
        assert!(!is_suppressed_click_fresh(100, 100 + SUPPRESS_MAIN_CLICK_TTL_MS + 1));

        SUPPRESS_NEXT_MAIN_CLICK_MS.store(popup_mono_ms(), Ordering::Release);
        clear_suppressed_outside_click();
        assert!(!take_suppressed_outside_click());

        SUPPRESS_NEXT_MAIN_CLICK_MS.store(popup_mono_ms(), Ordering::Release);
        assert!(take_suppressed_outside_click());
        assert!(!take_suppressed_outside_click());
    }
}
