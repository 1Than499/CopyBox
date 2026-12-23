use std::sync::Once;

use copybox_core::theme::Rgba;
use copybox_win::window_fx::MonitorBounds;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, SetWindowPos, ShowWindow,
    CS_HREDRAW, CS_VREDRAW, HWND_TOPMOST, MA_NOACTIVATE, SWP_NOACTIVATE, SW_HIDE,
    SW_SHOWNOACTIVATE, WM_MOUSEACTIVATE, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::gfx::{Canvas, FontRole, GfxContext, LayeredSurface, RectF, TextAlign, ThumbCache};
use crate::state::AppState;
use crate::widgets::{RgbaAlphaExt, ThemeRuntime};

static REGISTER_HUD_CLASS: Once = Once::new();
const HUD_CLASS_NAME: PCWSTR = w!("CopyBoxQueueHudOverlay");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HudTone {
    Collect,
    Paste,
    Done,
    Warn,
    Neutral,
}

/// Click-through, zero-focus (`WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOPMOST`)
/// Direct2D HUD overlay floating at the bottom-center of the active monitor during
/// sequential copy (`Ctrl+Alt+C`) and sequential paste (`Ctrl+Alt+V`).
pub struct QueueHudWindow {
    hwnd: Option<HWND>,
    surface: Option<LayeredSurface>,
    thumbs: ThumbCache,
    visible: bool,
}

impl QueueHudWindow {
    pub fn new() -> Self {
        Self {
            hwnd: None,
            surface: None,
            thumbs: ThumbCache::with_budget(2, 512 * 1024),
            visible: false,
        }
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    fn ensure_window(&mut self) -> Option<HWND> {
        if let Some(h) = self.hwnd {
            if !h.0.is_null() {
                return Some(h);
            }
        }
        unsafe {
            let hinst = GetModuleHandleW(None).ok()?;
            REGISTER_HUD_CLASS.call_once(|| {
                let wc = WNDCLASSW {
                    style: CS_HREDRAW | CS_VREDRAW,
                    lpfnWndProc: Some(hud_wnd_proc),
                    hInstance: hinst.into(),
                    lpszClassName: HUD_CLASS_NAME,
                    ..Default::default()
                };
                let _ = RegisterClassW(&wc);
            });

            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST
                    | WS_EX_TOOLWINDOW
                    | WS_EX_LAYERED
                    | WS_EX_NOACTIVATE
                    | WS_EX_TRANSPARENT,
                HUD_CLASS_NAME,
                w!("CopyBox HUD"),
                WS_POPUP,
                -32000,
                -32000,
                340,
                64,
                None,
                None,
                hinst,
                None,
            )
            .ok()?;
            self.hwnd = Some(hwnd);
            Some(hwnd)
        }
    }

    pub fn show(
        &mut self,
        gfx: &GfxContext,
        st: &AppState,
        tone: HudTone,
        badge: &str,
        title: &str,
        subtitle: &str,
        mon: &MonitorBounds,
        dpi_scale: f32,
    ) {
        let Some(hwnd) = self.ensure_window() else {
            return;
        };
        let th = ThemeRuntime::from_state(st);
        let has_sub = !subtitle.trim().is_empty();
        let badge_w = (gfx.measure_text_width(badge, FontRole::Ui10) + 18.0).clamp(44.0, 92.0);
        let title_w = gfx.measure_text_width(title, FontRole::Ui115Med);
        let sub_w = if has_sub {
            gfx.measure_text_width(subtitle, FontRole::Ui10)
        } else {
            0.0
        };
        let content_w = title_w.max(sub_w);
        let dip_w = (badge_w + content_w + 46.0).clamp(240.0, 440.0);
        let dip_h = if has_sub { 58.0 } else { 42.0 };

        let px_w = (dip_w * dpi_scale).round().max(120.0) as i32;
        let px_h = (dip_h * dpi_scale).round().max(36.0) as i32;

        let work = mon.work_rect;
        let margin_b = (42.0 * dpi_scale).round() as i32;
        let margin_x = (12.0 * dpi_scale).round() as i32;
        let x = (work.left + ((work.right - work.left - px_w) / 2))
            .clamp(work.left + margin_x, (work.right - px_w - margin_x).max(work.left + margin_x));
        let y = (work.bottom - px_h - margin_b).max(work.top + margin_x);

        if self.surface.is_none() {
            self.surface = LayeredSurface::new(gfx, px_w as u32, px_h as u32).ok();
        }
        let Some(ref mut surf) = self.surface else {
            return;
        };
        if surf.ensure_size(px_w as u32, px_h as u32).is_err() {
            return;
        }

        unsafe {
            let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, px_w, px_h, SWP_NOACTIVATE);
        }

        if surf
            .render_and_present(hwnd, gfx, &mut self.thumbs, dpi_scale, |canvas| {
                render_hud_pill(canvas, &th, tone, badge, title, subtitle, dip_w, dip_h);
            })
            .is_err()
        {
            self.surface = None;
            return;
        }

        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, px_w, px_h, SWP_NOACTIVATE);
        }
        let _ = POINT { x, y };
        self.visible = true;
    }

    /// Displays an ultra-compact, semi-transparent, click-through persistent badge in the bottom-right
    /// corner while the paste queue is non-empty (or sequential copy is active), so the user can
    /// always glance at the upcoming item BEFORE pressing `Ctrl+Alt+V`.
    pub fn show_mini_persistent(
        &mut self,
        gfx: &GfxContext,
        st: &AppState,
        tone: HudTone,
        badge: &str,
        preview: &str,
        mon: &MonitorBounds,
        dpi_scale: f32,
    ) {
        let Some(hwnd) = self.ensure_window() else {
            return;
        };
        let th = ThemeRuntime::from_state(st);
        let badge_w = (gfx.measure_text_width(badge, FontRole::Ui10) + 14.0).clamp(44.0, 88.0);
        let text_w = gfx.measure_text_width(preview, FontRole::Ui10);
        let dip_w = (badge_w + text_w + 34.0).clamp(160.0, 320.0);
        let dip_h = 32.0;

        let px_w = (dip_w * dpi_scale).round().max(110.0) as i32;
        let px_h = (dip_h * dpi_scale).round().max(26.0) as i32;

        let work = mon.work_rect;
        let margin_r = (14.0 * dpi_scale).round() as i32;
        let margin_b = (12.0 * dpi_scale).round() as i32;
        let x = (work.right - px_w - margin_r).max(work.left + margin_r);
        let y = (work.bottom - px_h - margin_b).max(work.top + margin_b);

        if self.surface.is_none() {
            self.surface = LayeredSurface::new(gfx, px_w as u32, px_h as u32).ok();
        }
        let Some(ref mut surf) = self.surface else {
            return;
        };
        if surf.ensure_size(px_w as u32, px_h as u32).is_err() {
            return;
        }

        unsafe {
            let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, px_w, px_h, SWP_NOACTIVATE);
        }

        if surf
            .render_and_present(hwnd, gfx, &mut self.thumbs, dpi_scale, |canvas| {
                render_mini_hud_pill(canvas, &th, tone, badge, preview, dip_w, dip_h);
            })
            .is_err()
        {
            self.surface = None;
            return;
        }

        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, px_w, px_h, SWP_NOACTIVATE);
        }
        self.visible = true;
    }

    pub fn hide(&mut self) {
        if !self.visible {
            return;
        }
        if let Some(hwnd) = self.hwnd {
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
        self.visible = false;
    }

    /// Releases offscreen DIB + Software D2D surface while HUD is hidden so idle Private Bytes drop.
    pub fn reclaim_resources(&mut self) {
        if !self.visible {
            self.thumbs.clear_and_shrink();
            self.surface = None;
        }
    }

    pub fn destroy(&mut self) {
        self.hide();
        self.thumbs.clear();
        self.surface = None;
        if let Some(hwnd) = self.hwnd.take() {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
    }
}

impl Drop for QueueHudWindow {
    fn drop(&mut self) {
        self.destroy();
    }
}

pub fn render_hud_pill(
    c: &Canvas<'_>,
    th: &ThemeRuntime,
    tone: HudTone,
    badge: &str,
    title: &str,
    subtitle: &str,
    dip_w: f32,
    dip_h: f32,
) {
    c.clear(Rgba::new(0, 0, 0, 0));
    let pad = 4.0;
    let body = RectF::new(pad, pad, dip_w - pad * 2.0, dip_h - pad * 2.0);
    let r = 12.0;

    let accent = match tone {
        HudTone::Collect => Rgba::new(0x10, 0xB9, 0x81, 255),
        HudTone::Paste => th.accent,
        HudTone::Done => Rgba::new(0x05, 0x96, 0x69, 255),
        HudTone::Warn => Rgba::new(0xD9, 0x77, 0x06, 255),
        HudTone::Neutral => Rgba::new(0x64, 0x74, 0x8B, 255),
    };

    // Subtle soft drop shadow halo
    c.fill_rounded(
        RectF::new(body.x, body.y + 1.5, body.w, body.h),
        r,
        Rgba::new(0, 0, 0, if th.spec.is_light { 34 } else { 96 }),
    );
    let bg = if th.spec.is_light {
        Rgba::new(252, 253, 255, 246)
    } else {
        Rgba::new(22, 26, 36, 246)
    };
    c.fill_rounded(body, r, bg);
    c.stroke_rounded(body.inset(0.5), r - 0.5, 1.2, accent.with_alpha_override(165));

    // Left colored badge pill
    let badge_w = (c.gfx.measure_text_width(badge, FontRole::Ui10) + 16.0).clamp(42.0, 90.0);
    let badge_h = 22.0;
    let badge_r = RectF::new(
        body.x + 10.0,
        body.y + (body.h - badge_h) * 0.5,
        badge_w,
        badge_h,
    );
    c.fill_rounded(badge_r, 6.0, accent);
    c.draw_text(
        badge,
        badge_r,
        FontRole::Ui10,
        Rgba::new(255, 255, 255, 255),
        TextAlign::Center,
        true,
    );

    let tx = badge_r.x + badge_r.w + 10.0;
    let tw = (body.x + body.w - tx - 12.0).max(40.0);
    let has_sub = !subtitle.trim().is_empty();
    if has_sub {
        c.draw_text(
            title,
            RectF::new(tx, body.y + 7.0, tw, 18.0),
            FontRole::Ui115Med,
            th.text_primary,
            TextAlign::Left,
            true,
        );
        c.draw_text(
            subtitle,
            RectF::new(tx, body.y + 26.0, tw, 16.0),
            FontRole::Ui10,
            th.text_secondary,
            TextAlign::Left,
            true,
        );
    } else {
        c.draw_text(
            title,
            RectF::new(tx, body.y, tw, body.h),
            FontRole::Ui115Med,
            th.text_primary,
            TextAlign::Left,
            true,
        );
    }
}

pub fn render_mini_hud_pill(
    c: &Canvas<'_>,
    th: &ThemeRuntime,
    tone: HudTone,
    badge: &str,
    preview: &str,
    dip_w: f32,
    dip_h: f32,
) {
    c.clear(Rgba::new(0, 0, 0, 0));
    let pad = 3.0;
    let body = RectF::new(pad, pad, dip_w - pad * 2.0, dip_h - pad * 2.0);
    let r = body.h * 0.5;
    let accent = match tone {
        HudTone::Collect => Rgba::new(0x10, 0xB9, 0x81, 255),
        HudTone::Paste => th.accent,
        HudTone::Done => Rgba::new(0x05, 0x96, 0x69, 255),
        HudTone::Warn => Rgba::new(0xD9, 0x77, 0x06, 255),
        HudTone::Neutral => Rgba::new(0x64, 0x74, 0x8B, 255),
    };
    let bg = if th.spec.is_light {
        Rgba::new(252, 253, 255, 228)
    } else {
        Rgba::new(22, 26, 36, 224)
    };
    c.fill_rounded(body, r, bg);
    c.stroke_rounded(body.inset(0.5), r - 0.5, 1.0, accent.with_alpha_override(150));

    let badge_w = (c.gfx.measure_text_width(badge, FontRole::Ui10) + 12.0).clamp(40.0, 84.0);
    let badge_h = 18.0;
    let badge_r = RectF::new(
        body.x + 5.0,
        body.y + (body.h - badge_h) * 0.5,
        badge_w,
        badge_h,
    );
    c.fill_rounded(badge_r, badge_h * 0.5, accent);
    c.draw_text(
        badge,
        badge_r,
        FontRole::Ui10,
        Rgba::new(255, 255, 255, 255),
        TextAlign::Center,
        true,
    );

    let tx = badge_r.x + badge_r.w + 7.0;
    let tw = (body.x + body.w - tx - 8.0).max(24.0);
    c.draw_text(
        preview,
        RectF::new(tx, body.y, tw, body.h),
        FontRole::Ui10,
        th.text_primary,
        TextAlign::Left,
        true,
    );
}

unsafe extern "system" fn hud_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
