use std::path::Path;
use std::sync::Once;

use copybox_core::card_meta::{
    analyze_card_meta, format_file_size, inspect_file_paths, inspect_local_image_text_path,
    shorten_dir_path, tokenize_code_with_limit, CodeTokenKind, FileCardMeta,
};
use copybox_core::i18n::{tr, tr_fmt1, tr_fmt2};
use copybox_core::models::ClipboardItem;
use copybox_core::sensitive::inspect_and_mask;
use copybox_core::theme::Rgba;
use copybox_win::window_fx::MonitorBounds;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, SetWindowPos, ShowWindow,
    CS_HREDRAW, CS_VREDRAW, HWND_TOPMOST, MA_NOACTIVATE, SWP_NOACTIVATE, SW_HIDE,
    SW_SHOWNOACTIVATE, WM_MOUSEACTIVATE, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::gfx::{Canvas, FontRole, GfxContext, LayeredSurface, RectF, TextAlign, ThumbCache};
use crate::icons::{draw_icon, IconKind};
use crate::state::AppState;
use crate::widgets::{format_relative_time, RgbaAlphaExt, ThemeRuntime};

static REGISTER_PREVIEW_CLASS: Once = Once::new();
const PREVIEW_CLASS_NAME: PCWSTR = w!("CopyBoxHoverPreviewPopup");

const SHADOW_PAD: f32 = 5.0;
const CARD_RADIUS: f32 = 12.0;

pub struct PreviewPopup {
    hwnd: Option<HWND>,
    surface: Option<LayeredSurface>,
    thumbs: ThumbCache,
    visible: bool,
    shown_card_id: Option<i64>,
}

impl PreviewPopup {
    pub fn new() -> Self {
        Self {
            hwnd: None,
            surface: None,
            thumbs: ThumbCache::with_budget(6, 4 * 1024 * 1024),
            visible: false,
            shown_card_id: None,
        }
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    pub fn shown_card_id(&self) -> Option<i64> {
        if self.visible {
            self.shown_card_id
        } else {
            None
        }
    }

    fn ensure_window(&mut self) -> Option<HWND> {
        if let Some(h) = self.hwnd {
            if !h.0.is_null() {
                return Some(h);
            }
        }
        unsafe {
            let hinst = GetModuleHandleW(None).ok()?;
            REGISTER_PREVIEW_CLASS.call_once(|| {
                let wc = WNDCLASSW {
                    style: CS_HREDRAW | CS_VREDRAW,
                    lpfnWndProc: Some(preview_wnd_proc),
                    hInstance: hinst.into(),
                    lpszClassName: PREVIEW_CLASS_NAME,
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
                PREVIEW_CLASS_NAME,
                w!("CopyBox Preview"),
                WS_POPUP,
                -32000,
                -32000,
                320,
                160,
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

    pub fn show_for_item(
        &mut self,
        gfx: &GfxContext,
        st: &AppState,
        item: &ClipboardItem,
        owner_rect: RECT,
        card_rect_dip: RectF,
        dock_left: bool,
        is_centered: bool,
        mon: &MonitorBounds,
        dpi_scale: f32,
    ) {
        let Some(hwnd) = self.ensure_window() else {
            return;
        };
        let s = &st.settings_mgr.settings;
        let spec = copybox_core::theme::get_spec_with_system(&s.theme_mode, st.system_is_light_theme);
        let preview_op = copybox_core::theme::normalize_window_opacity(s.window_opacity).max(0.92);
        let th = ThemeRuntime::from_spec(spec, "Default", preview_op);
        let lang = st.lang();
        let is_masked = compute_is_masked(st, item);
        let (mut dip_w, mut dip_h) = compute_preview_dip_size(gfx, item, is_masked);

        // Smart monitor-clamped placement beside the Sidebar, Minimal, Cursor, or Centered window
        let gap = (8.0 * dpi_scale).round() as i32;
        let margin = (8.0 * dpi_scale).round() as i32;
        let work = mon.work_rect;

        let max_work_w_dip = ((work.right - work.left - margin * 2).max(160) as f32) / dpi_scale;
        let max_work_h_dip = ((work.bottom - work.top - margin * 2).max(140) as f32) / dpi_scale;
        dip_w = dip_w.min(max_work_w_dip).max(80.0);
        dip_h = dip_h.min(max_work_h_dip).max(80.0);

        let avail_right = work.right - margin - (owner_rect.right + gap);
        let avail_left = (owner_rect.left - gap) - (work.left + margin);
        let max_side_px = avail_right.max(avail_left).max(0);
        let raw_px_w = (dip_w * dpi_scale).round().max(80.0) as i32;
        let min_fit_px = (240.0 * dpi_scale).round() as i32;
        if raw_px_w > max_side_px && max_side_px >= min_fit_px {
            dip_w = (max_side_px as f32 / dpi_scale).clamp(240.0, dip_w).floor();
        }

        let px_w = (dip_w * dpi_scale).round().max(80.0) as i32;
        let px_h = (dip_h * dpi_scale).round().max(80.0) as i32;

        let place_right = owner_rect.right + gap;
        let place_left = owner_rect.left - px_w - gap;
        let owner_w_dip = ((owner_rect.right - owner_rect.left).max(1) as f32 / dpi_scale).max(120.0);

        let popup_x = if is_centered {
            let prefer_right = if card_rect_dip.w < owner_w_dip * 0.62 {
                card_rect_dip.x + card_rect_dip.w * 0.5 > owner_w_dip * 0.5
            } else {
                avail_right >= avail_left
            };
            if prefer_right {
                if place_right + px_w <= work.right - margin {
                    place_right
                } else if place_left >= work.left + margin {
                    place_left
                } else {
                    (work.right - px_w - margin).max(work.left + margin)
                }
            } else if place_left >= work.left + margin {
                place_left
            } else if place_right + px_w <= work.right - margin {
                place_right
            } else {
                work.left + margin
            }
        } else if dock_left {
            if place_right + px_w <= work.right - margin {
                place_right
            } else {
                (work.right - px_w - margin).max(work.left + margin)
            }
        } else if place_left >= work.left + margin {
            place_left
        } else if place_right + px_w <= work.right - margin {
            place_right
        } else {
            work.left + margin
        };

        let card_top_px = owner_rect.top + (card_rect_dip.y * dpi_scale).round() as i32;
        let min_y = work.top + margin;
        let max_y = (work.bottom - px_h - margin).max(min_y);
        let popup_y = (card_top_px - (SHADOW_PAD * dpi_scale).round() as i32).clamp(min_y, max_y);

        // Ensure layered backing surface matches target physical pixel size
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
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                popup_x,
                popup_y,
                px_w,
                px_h,
                SWP_NOACTIVATE,
            );
        }

        if surf
            .render_and_present(hwnd, gfx, &mut self.thumbs, dpi_scale, |canvas| {
                render_preview_card(canvas, &th, lang, item, is_masked, dip_w, dip_h);
            })
            .is_err()
        {
            self.surface = None;
            return;
        }

        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        self.visible = true;
        self.shown_card_id = Some(item.id);
    }

    pub fn clear_cache(&mut self) {
        self.thumbs.clear_and_shrink();
    }

    /// Releases decoded preview thumbnails AND the offscreen DIB + Software D2D surface while hidden.
    pub fn reclaim_resources(&mut self) {
        self.thumbs.clear_and_shrink();
        if !self.visible {
            self.surface = None;
        }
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
        self.shown_card_id = None;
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

impl Drop for PreviewPopup {
    fn drop(&mut self) {
        self.destroy();
    }
}

unsafe extern "system" fn preview_wnd_proc(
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

/// Bounds regex/JSON scanning on huge clipboard items (e.g. 5 MB logs) so hovering NEVER freezes UI.
fn safe_scan_slice(raw: &str, max_bytes: usize) -> &str {
    if raw.len() <= max_bytes {
        return raw;
    }
    let mut end = max_bytes;
    while end > 0 && !raw.is_char_boundary(end) {
        end -= 1;
    }
    &raw[..end]
}

pub fn compute_is_masked(st: &AppState, item: &ClipboardItem) -> bool {
    if item.is_image() || item.is_file() || !st.settings_mgr.settings.auto_mask_sensitive_data {
        return false;
    }
    if st.revealed_masks.contains(&item.id) {
        return false;
    }
    inspect_and_mask(safe_scan_slice(&item.content, 16_384)).is_sensitive
}

fn probe_image_dimensions(gfx: &GfxContext, path: &Path) -> Option<(u32, u32)> {
    crate::gfx::probe_wic_image_dimensions(&gfx.wic, path)
}

fn truncate_chars(raw: &str, max_chars: usize) -> String {
    let mut it = raw.chars();
    let mut out = String::new();
    for _ in 0..max_chars {
        let Some(ch) = it.next() else {
            return raw.to_string();
        };
        out.push(ch);
    }
    if it.next().is_some() {
        out.push_str("\n...");
    }
    out
}

fn resolve_local_image_preview(item: &ClipboardItem) -> Option<(String, FileCardMeta)> {
    if item.is_image() {
        return None;
    }
    let fm = if item.is_file() {
        inspect_file_paths(&item.content, 8)?
    } else {
        inspect_local_image_text_path(&item.content)?
    };
    let img = fm.first_image_entry()?.path.clone();
    Some((img, fm))
}

/// Computes optimal DIP dimensions `(width, height)` including outer `SHADOW_PAD` for a preview popup.
pub fn compute_preview_dip_size(
    gfx: &GfxContext,
    item: &ClipboardItem,
    is_masked: bool,
) -> (f32, f32) {
    let fs = gfx.font_scale.clamp(0.70, 1.40);
    let ui_sc = gfx.ui_font_scale.clamp(0.70, 1.24);
    let width_grow = 1.0 + (fs - 1.0).max(0.0) * 0.22;
    let chrome_overhead = 34.0 + 24.0 + SHADOW_PAD * 2.0;
    let scan_slice = safe_scan_slice(&item.content, 16_384);
    let meta = analyze_card_meta(scan_slice, item.is_image(), item.is_file());

    if item.is_image() {
        let (raw_iw, raw_ih) = probe_image_dimensions(gfx, Path::new(&item.full_image_path))
            .unwrap_or((360, 240));
        let (iw, ih) = (raw_iw.max(1), raw_ih.max(1));
        let max_img_w = 400.0f32;
        let max_img_h = if item.has_ocr_text() { 268.0 } else { 320.0 };
        let scale = (max_img_w / iw as f32).min(max_img_h / ih as f32).min(1.0);
        let disp_w = (iw as f32 * scale).clamp(220.0, max_img_w);
        let disp_h = (ih as f32 * scale).clamp(110.0, max_img_h);
        let ocr_h = if item.has_ocr_text() {
            (54.0 * ui_sc).round()
        } else {
            0.0
        };
        let w = (disp_w + 24.0 + SHADOW_PAD * 2.0).clamp(280.0, 440.0);
        let h = (chrome_overhead + disp_h + 20.0 + ocr_h).clamp(170.0, 488.0);
        return (w.round(), h.round());
    }

    if let Some((img_path, _)) = resolve_local_image_preview(item) {
        let (raw_iw, raw_ih) = probe_image_dimensions(gfx, Path::new(&img_path)).unwrap_or((360, 240));
        let (iw, ih) = (raw_iw.max(1), raw_ih.max(1));
        let max_img_w = 400.0f32;
        let max_img_h = 296.0f32;
        let scale = (max_img_w / iw as f32).min(max_img_h / ih as f32).min(1.0);
        let disp_w = (iw as f32 * scale).clamp(240.0, max_img_w);
        let disp_h = (ih as f32 * scale).clamp(110.0, max_img_h);
        let cap_h = (34.0 * ui_sc).round();
        let w = (disp_w + 24.0 + SHADOW_PAD * 2.0).clamp(300.0, 444.0);
        let h = (chrome_overhead + disp_h + 22.0 + cap_h).clamp(190.0, 488.0);
        return (w.round(), h.round());
    }

    if meta.color_swatch.is_some() {
        return (
            (292.0 * width_grow).round(),
            (154.0 + (fs - 1.0).max(0.0) * 34.0).round(),
        );
    }

    if is_masked {
        return ((350.0 * width_grow).round(), (134.0 + (fs - 1.0).max(0.0) * 28.0).round());
    }

    if item.is_file() {
        let lines = item
            .content
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .count();
        let extra_path_row = usize::from(lines == 1);
        let visible = lines.min(14).max(1) + usize::from(lines > 14) + extra_path_row;
        let row_pitch = (21.0 * ui_sc).max(19.0);
        let h = (chrome_overhead + 20.0 + visible as f32 * row_pitch).clamp(124.0, 456.0);
        return ((408.0 * width_grow).min(480.0).round(), h.round());
    }

    if item.is_code() || meta.is_json {
        let snippet = truncate_chars(&item.content, 1800);
        let dip_w = (424.0 * width_grow).min(488.0).round();
        let text_w = dip_w - SHADOW_PAD * 2.0 - 38.0;
        let measured = gfx.measure_text_height(&snippet, FontRole::Mono11, text_w);
        // Account for body vertical margin (18px) + code box inset (14px) + bottom breathing room (10px)
        let h = (chrome_overhead + 44.0 + measured).clamp(132.0, 496.0);
        return (dip_w, h.round());
    }

    // Plain text / URL
    let snippet = truncate_chars(&item.content, 2000);
    let short_probe = safe_scan_slice(&item.content, 512);
    let char_cnt = if item.content.len() > 512 {
        512
    } else {
        short_probe.chars().count()
    };
    let line_cnt = short_probe.lines().take(3).count();
    let base_w = if char_cnt < 90 && line_cnt <= 2 {
        328.0
    } else {
        408.0
    };
    let dip_w = (base_w * width_grow).min(476.0).round();
    let text_w = dip_w - SHADOW_PAD * 2.0 - 28.0;
    let measured = gfx.measure_text_height(&snippet, FontRole::Ui12, text_w);
    let h = (chrome_overhead + 30.0 + measured).clamp(116.0, 496.0);
    (dip_w, h.round())
}

/// Renders the full hover preview card onto any Direct2D `Canvas` (live `LayeredSurface` or offscreen test PNG).
pub fn render_preview_card(
    c: &mut Canvas<'_>,
    th: &ThemeRuntime,
    lang: &str,
    item: &ClipboardItem,
    is_masked: bool,
    dip_w: f32,
    dip_h: f32,
) {
    c.clear(Rgba::new(0, 0, 0, 0));

    let card_r = RectF::new(
        SHADOW_PAD,
        SHADOW_PAD,
        (dip_w - SHADOW_PAD * 2.0).max(40.0),
        (dip_h - SHADOW_PAD * 2.0).max(40.0),
    );

    // Subtle 2-layer elevation shadow outside R-corners
    let sh_alpha_outer = if th.spec.is_light { 24 } else { 52 };
    let sh_alpha_inner = if th.spec.is_light { 36 } else { 78 };
    c.fill_rounded(
        RectF::new(card_r.x - 2.0, card_r.y + 1.0, card_r.w + 4.0, card_r.h + 3.0),
        CARD_RADIUS + 2.0,
        Rgba::new(0, 0, 0, sh_alpha_outer),
    );
    c.fill_rounded(
        RectF::new(card_r.x - 1.0, card_r.y + 0.5, card_r.w + 2.0, card_r.h + 1.5),
        CARD_RADIUS + 1.0,
        Rgba::new(0, 0, 0, sh_alpha_inner),
    );

    let masked_clip = c.push_rounded_clip(card_r, CARD_RADIUS);

    // High-legibility card canvas background
    c.fill_rounded(card_r, CARD_RADIUS, th.spec.canvas.with_alpha(248));

    let ui_sc = c.gfx.ui_font_scale.clamp(0.70, 1.24);
    let font_sc = c.gfx.font_scale.clamp(0.70, 1.40);
    let meta = analyze_card_meta(
        safe_scan_slice(&item.content, 16_384),
        item.is_image(),
        item.is_file(),
    );
    let header_h = 34.0;
    let footer_h = 24.0;

    // 1. Header bar
    let header_r = RectF::new(card_r.x, card_r.y, card_r.w, header_h);
    c.fill_rect(header_r, th.spec.header.with_alpha(245));
    c.draw_line(
        card_r.x,
        card_r.y + header_h - 0.5,
        card_r.x + card_r.w,
        card_r.y + header_h - 0.5,
        1.0,
        th.border,
    );

    // Type pill on left
    let type_label = if item.is_image() {
        tr(lang, "SidebarFilterImage")
    } else if item.is_file() {
        tr(lang, "SidebarFilterFile")
    } else if meta.color_swatch.is_some() {
        if lang == "en-US" { "Color" } else { "色值" }
    } else if item.is_link() {
        tr(lang, "SidebarFilterLink")
    } else if item.is_code() || meta.is_json {
        tr(lang, "SidebarFilterCode")
    } else {
        tr(lang, "SidebarFilterText")
    };
    let pill_h = (18.0 * ui_sc).clamp(18.0, header_h - 8.0).round();
    let pill_w = (c.gfx.measure_text_width(type_label, FontRole::Ui10) + 14.0)
        .clamp(38.0, (86.0 * ui_sc).round());
    let pill_r = RectF::new(card_r.x + 12.0, card_r.y + (header_h - pill_h) * 0.5, pill_w, pill_h);
    c.fill_rounded(pill_r, 5.0, th.accent_soft);
    c.draw_text(
        type_label,
        pill_r,
        FontRole::Ui10,
        th.accent,
        TextAlign::Center,
        true,
    );

    // Custom card title (prioritized) or source app name next to type pill
    let app_x = pill_r.x + pill_r.w + 8.0;
    let rel_time = format_relative_time(lang, item);
    let time_w = (c.gfx.measure_text_width(&rel_time, FontRole::Ui10) + 8.0)
        .clamp(44.0, (96.0 * ui_sc).round());
    let hdr_w = (card_r.x + card_r.w - 12.0 - time_w - app_x).max(20.0);
    if let Some(custom_title) = item.custom_title() {
        let hdr_txt = if !item.source_app.is_empty() {
            format!("{custom_title} · {}", item.source_app)
        } else {
            custom_title.to_string()
        };
        c.draw_text(
            &hdr_txt,
            RectF::new(app_x, card_r.y, hdr_w, header_h),
            FontRole::Ui115Med,
            th.accent,
            TextAlign::Left,
            true,
        );
    } else if !item.source_app.is_empty() {
        c.draw_text(
            &item.source_app,
            RectF::new(app_x, card_r.y, hdr_w, header_h),
            FontRole::Ui115Med,
            th.text_primary,
            TextAlign::Left,
            true,
        );
    }
    c.draw_text(
        &rel_time,
        RectF::new(card_r.x + card_r.w - 12.0 - time_w, card_r.y, time_w, header_h),
        FontRole::Ui10,
        th.text_secondary,
        TextAlign::Right,
        true,
    );

    // 2. Body area
    let body = RectF::new(
        card_r.x + 12.0,
        card_r.y + header_h + 9.0,
        (card_r.w - 24.0).max(20.0),
        (card_r.h - header_h - footer_h - 18.0).max(20.0),
    );

    let mut img_dims: Option<(u32, u32)> = None;
    let local_img_preview = resolve_local_image_preview(item);

    if item.is_image() {
        img_dims = probe_image_dimensions(c.gfx, Path::new(&item.full_image_path));
        let has_ocr = item.has_ocr_text();
        let ocr_box_h = (48.0 * ui_sc).round().max(46.0);
        let ocr_lbl_h = (14.0 * ui_sc).round().max(14.0);
        let img_r = if has_ocr {
            RectF::new(body.x, body.y, body.w, (body.h - ocr_box_h - 6.0).max(60.0))
        } else {
            body
        };
        c.fill_rounded(img_r, 8.0, th.input_bg);
        let ok = c.draw_image_fit(&item.full_image_path, img_r.inset(3.0), 640);
        if !ok {
            c.draw_text(
                &item.summary,
                img_r,
                FontRole::Ui115,
                th.text_secondary,
                TextAlign::Center,
                true,
            );
        }
        if has_ocr {
            let ocr_box = RectF::new(body.x, img_r.y + img_r.h + 6.0, body.w, ocr_box_h);
            c.fill_rounded(ocr_box, 6.0, th.card_bg);
            c.stroke_rounded(ocr_box.inset(0.5), 6.0, 1.0, th.border.with_alpha_override(130));
            c.draw_text(
                tr(lang, "PreviewOcrLabel"),
                RectF::new(ocr_box.x + 8.0, ocr_box.y + 3.0, ocr_box.w - 16.0, ocr_lbl_h),
                FontRole::Ui10,
                th.accent,
                TextAlign::Left,
                true,
            );
            let ocr_clean = item.ocr_text.replace(['\r', '\n'], " ");
            c.draw_text(
                &ocr_clean,
                RectF::new(
                    ocr_box.x + 8.0,
                    ocr_box.y + 3.0 + ocr_lbl_h,
                    ocr_box.w - 16.0,
                    (ocr_box_h - ocr_lbl_h - 6.0).max(16.0),
                ),
                FontRole::Ui105,
                th.text_primary,
                TextAlign::Left,
                false,
            );
        }
    } else if let Some((ref img_path, ref fm)) = local_img_preview {
        img_dims = probe_image_dimensions(c.gfx, Path::new(img_path));
        let title_h = (17.0 * ui_sc).round().max(16.0);
        let dir_h = (15.0 * ui_sc).round().max(14.0);
        let cap_h = title_h + dir_h + 2.0;
        let img_r = RectF::new(body.x, body.y, body.w, (body.h - cap_h - 6.0).max(60.0));
        c.fill_rounded(img_r, 8.0, th.input_bg);
        let ok = c.draw_image_fit(img_path, img_r.inset(3.0), 640);
        if !ok {
            c.draw_text(
                &fm.first.name,
                img_r,
                FontRole::Ui115,
                th.text_secondary,
                TextAlign::Center,
                true,
            );
        }
        let cap_y = img_r.y + img_r.h + 5.0;
        let title_str = if fm.total_count > 1 {
            format!(
                "{}  {}",
                fm.first.name,
                tr_fmt1(lang, "FileCountMore", fm.total_count)
            )
        } else {
            fm.first.name.clone()
        };
        c.draw_text(
            &title_str,
            RectF::new(body.x, cap_y, body.w, title_h),
            FontRole::Ui115Med,
            th.text_primary,
            TextAlign::Left,
            true,
        );
        if !fm.first.parent_dir.is_empty() {
            let dir_str = shorten_dir_path(&fm.first.parent_dir, 54);
            c.draw_text(
                &dir_str,
                RectF::new(body.x, cap_y + title_h + 1.0, body.w, dir_h),
                FontRole::Mono10,
                th.text_secondary,
                TextAlign::Left,
                true,
            );
        }
    } else if let Some(swatch) = meta.color_swatch {
        let t_h = (22.0 * font_sc).clamp(22.0, 30.0).round();
        let m1_h = (18.0 * font_sc).clamp(18.0, 25.0).round();
        let m2_h = (16.0 * font_sc).clamp(16.0, 23.0).round();
        let sw_s = (t_h + m1_h + m2_h + 4.0).clamp(62.0, (body.h - 4.0).max(62.0));
        let sw = RectF::new(body.x, body.y + 2.0, sw_s, sw_s);
        c.fill_rounded(sw, 10.0, swatch);
        c.stroke_rounded(sw.inset(0.5), 10.0, 1.0, th.border);
        let info_x = sw.x + sw.w + 14.0;
        let info_w = (body.x + body.w - info_x).max(40.0);
        c.draw_text(
            item.content.trim(),
            RectF::new(info_x, body.y + 2.0, info_w, t_h),
            FontRole::Title13Semi,
            th.text_primary,
            TextAlign::Left,
            true,
        );
        c.draw_text(
            &format!("RGB({}, {}, {})", swatch.r, swatch.g, swatch.b),
            RectF::new(info_x, body.y + 4.0 + t_h, info_w, m1_h),
            FontRole::Mono11,
            th.text_secondary,
            TextAlign::Left,
            true,
        );
        c.draw_text(
            &format!("HEX #{:02X}{:02X}{:02X}", swatch.r, swatch.g, swatch.b),
            RectF::new(info_x, body.y + 6.0 + t_h + m1_h, info_w, m2_h),
            FontRole::Mono10,
            th.text_secondary,
            TextAlign::Left,
            true,
        );
    } else if is_masked {
        let masked = inspect_and_mask(safe_scan_slice(&item.content, 8_192)).masked_text;
        let box_r = RectF::new(body.x, body.y, body.w, body.h);
        c.fill_rounded(box_r, 7.0, Rgba::new(0xF5, 0x9E, 0x0B, 22));
        c.stroke_rounded(box_r.inset(0.5), 7.0, 1.0, Rgba::new(0xF5, 0x9E, 0x0B, 90));
        c.draw_text(
            &masked,
            box_r.inset(8.0),
            FontRole::Mono11,
            th.text_primary,
            TextAlign::Left,
            false,
        );
    } else if item.is_file() {
        let max_show = 14usize;
        let row_pitch = (21.0 * c.gfx.ui_font_scale).max(19.0);
        let mut fy = body.y;
        if let Some(fm) = inspect_file_paths(&item.content, max_show) {
            for entry in fm.entries.iter().take(max_show) {
                let ic = if entry.is_dir {
                    IconKind::Folder
                } else {
                    IconKind::FileDoc
                };
                let ic_col = if !entry.exists {
                    th.danger
                } else if entry.is_dir {
                    Rgba::new(0xF5, 0x9E, 0x0B, 255)
                } else {
                    th.accent
                };
                draw_icon(
                    c,
                    ic,
                    RectF::new(body.x, fy + (row_pitch - 13.0) * 0.5, 13.0, 13.0),
                    ic_col,
                );
                let right_lbl = if !entry.exists {
                    tr(lang, "FileBadgeMissing").to_string()
                } else if entry.is_dir {
                    tr(lang, "FileBadgeFolder").to_string()
                } else if let Some(sz) = entry.size_bytes {
                    format_file_size(sz)
                } else {
                    entry.ext_upper.clone()
                };
                let rw = if right_lbl.is_empty() {
                    0.0
                } else {
                    (c.gfx.measure_text_width(&right_lbl, FontRole::Mono10) + 8.0).clamp(36.0, 82.0)
                };
                c.draw_text(
                    &entry.name,
                    RectF::new(body.x + 18.0, fy, (body.w - 22.0 - rw).max(30.0), row_pitch),
                    FontRole::Ui115,
                    if entry.exists {
                        th.text_primary
                    } else {
                        th.text_secondary
                    },
                    TextAlign::Left,
                    true,
                );
                if rw > 0.0 {
                    c.draw_text(
                        &right_lbl,
                        RectF::new(body.x + body.w - rw, fy, rw, row_pitch),
                        FontRole::Mono10,
                        if !entry.exists {
                            th.danger
                        } else {
                            th.text_secondary
                        },
                        TextAlign::Right,
                        true,
                    );
                }
                fy += row_pitch;
                if fy + row_pitch * 0.7 > body.y + body.h {
                    break;
                }
            }
            let tail_h = (17.0 * ui_sc).round().max(16.0);
            if fm.total_count == 1
                && !fm.first.parent_dir.is_empty()
                && fy + tail_h <= body.y + body.h + 4.0
            {
                let dir_str = shorten_dir_path(&fm.first.parent_dir, 46);
                c.draw_text(
                    &dir_str,
                    RectF::new(body.x + 18.0, fy + 2.0, (body.w - 18.0).max(20.0), tail_h),
                    FontRole::Mono10,
                    th.text_secondary,
                    TextAlign::Left,
                    true,
                );
            } else if fm.total_count > max_show && fy + tail_h <= body.y + body.h + 4.0 {
                let more = if lang == "en-US" {
                    format!("+{} more items...", fm.total_count - max_show)
                } else {
                    format!("以及另外 {} 项...", fm.total_count - max_show)
                };
                c.draw_text(
                    &more,
                    RectF::new(body.x + 18.0, fy, (body.w - 18.0).max(20.0), tail_h),
                    FontRole::Ui105,
                    th.text_secondary,
                    TextAlign::Left,
                    true,
                );
            }
        }
    } else if item.is_code() || meta.is_json {
        c.fill_rounded(body, 7.0, th.code_bg);
        c.stroke_rounded(body.inset(0.5), 7.0, 1.0, th.border.with_alpha_override(130));
        let tokens = tokenize_code_with_limit(&item.content, 1800);
        let mut runs: Vec<(&str, Rgba)> = Vec::with_capacity(tokens.len());
        for tk in &tokens {
            let col = match tk.kind {
                CodeTokenKind::Key => th.spec.code_key.with_alpha(255),
                CodeTokenKind::Colon | CodeTokenKind::Brace => th.spec.code_brace.with_alpha(255),
                CodeTokenKind::StringLit => th.spec.code_str.with_alpha(255),
                CodeTokenKind::NumberOrKeyword => th.spec.code_num.with_alpha(255),
                CodeTokenKind::Plain => th.spec.code_text.with_alpha(255),
            };
            runs.push((tk.text.as_str(), col));
        }
        c.draw_colored_runs(&runs, body.inset(7.0), FontRole::Mono11);
    } else {
        let snippet = truncate_chars(&item.content, 2000);
        c.draw_text(
            &snippet,
            body,
            FontRole::Ui12,
            if meta.extracted_url.is_some() {
                th.accent
            } else {
                th.text_primary
            },
            TextAlign::Left,
            false,
        );
    }

    // 3. Footer bar
    let footer_r = RectF::new(card_r.x, card_r.y + card_r.h - footer_h, card_r.w, footer_h);
    c.fill_rect(footer_r, th.spec.header.with_alpha(230));
    c.draw_line(
        card_r.x,
        footer_r.y + 0.5,
        card_r.x + card_r.w,
        footer_r.y + 0.5,
        1.0,
        th.border.with_alpha_override(160),
    );

    let meta_left = if item.is_image() {
        if let Some((w, h)) = img_dims {
            format!("{w} × {h} px")
        } else {
            item.summary.clone()
        }
    } else if let Some((_, ref fm)) = local_img_preview {
        let mut parts: Vec<String> = Vec::new();
        if let Some((w, h)) = img_dims {
            parts.push(format!("{w} × {h} px"));
        }
        if let Some(sz) = fm.total_size_bytes {
            parts.push(format_file_size(sz));
        }
        if fm.total_count > 1 {
            parts.push(tr_fmt1(lang, "PreviewFilesCount", fm.total_count));
        }
        parts.join(" · ")
    } else if item.is_file() {
        let count = item
            .content
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .count();
        tr_fmt1(lang, "PreviewFilesCount", count)
    } else {
        let chars = if item.char_count > 0 {
            item.char_count as usize
        } else {
            safe_scan_slice(&item.content, 65_536).chars().count()
        };
        let lines = safe_scan_slice(&item.content, 65_536).lines().count().max(1);
        let lines_disp = if item.content_truncated {
            format!("{lines}+")
        } else {
            lines.to_string()
        };
        tr_fmt2(lang, "PreviewCharsLines", chars, lines_disp)
    };
    c.draw_text(
        &meta_left,
        RectF::new(footer_r.x + 12.0, footer_r.y, footer_r.w * 0.65, footer_h),
        FontRole::Mono10,
        th.text_secondary,
        TextAlign::Left,
        true,
    );

    if item.has_custom_tag() {
        c.draw_text(
            &format!("#{}", item.custom_tag),
            RectF::new(footer_r.x + footer_r.w - 112.0, footer_r.y, 100.0, footer_h),
            FontRole::Ui10,
            th.accent,
            TextAlign::Right,
            true,
        );
    }

    if masked_clip {
        c.pop_rounded_clip();
    }

    // Crisp outer rounded border (drawn cleanly after clip pop!)
    c.stroke_rounded(
        card_r.inset(0.5),
        CARD_RADIUS,
        1.0,
        th.accent.with_alpha_override(115),
    );
}
