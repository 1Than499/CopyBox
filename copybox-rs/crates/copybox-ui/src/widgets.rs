use chrono::Local;
use copybox_core::card_meta::{format_file_size, shorten_dir_path, CodeTokenKind};
use copybox_core::i18n::{tr, tr_fmt1, tr_fmt2};
use copybox_core::models::{ClipboardItem, FileOutputMode, RichOutputMode};
use copybox_core::pinyin_search::extract_highlight_keyword;
use copybox_core::queue::format_queue_preview;
use copybox_core::sensitive::inspect_and_mask;
use copybox_core::theme::{
    compute_alphas, get_spec_with_system, is_light_theme_with_system, normalize_window_opacity,
    PaletteSpec, Rgb, Rgba,
};

use crate::gfx::{Canvas, FontRole, RectF, TextAlign};
use crate::icons::{draw_icon, IconKind};
use crate::multiline_input::char_to_utf16;
use crate::state::{
    AppState, FocusedField, MiddleAutoScrollDir, MiddleScrollAxis, ScrollbarGeometry,
    ScrollbarTarget, UiAction,
};
use crate::text_input::TextFieldState;
use windows::Win32::Graphics::DirectWrite::{DWRITE_HIT_TEST_METRICS, DWRITE_TEXT_METRICS};

/// Returns `Some(title)` when ANY card type (Text, Code, Image, or File) carries a
/// user-customized name/note distinct from CopyBox's auto-generated summary.
pub fn custom_card_title(item: &ClipboardItem) -> Option<&str> {
    item.custom_title()
}

pub struct ThemeRuntime {
    pub spec: PaletteSpec,
    pub canvas_bg: Rgba,
    pub header_bg: Rgba,
    pub card_bg: Rgba,
    pub card_hover: Rgba,
    pub border: Rgba,
    pub text_primary: Rgba,
    pub text_secondary: Rgba,
    pub accent: Rgba,
    pub accent_soft: Rgba,
    pub danger: Rgba,
    pub code_bg: Rgba,
    pub input_bg: Rgba,
}

fn lerp_rgb(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let k = t.clamp(0.0, 1.0);
    let mix = |u: u8, v: u8| -> u8 {
        (u as f32 + (v as f32 - u as f32) * k)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Rgb::new(mix(a.r, b.r), mix(a.g, b.g), mix(a.b, b.b))
}

impl ThemeRuntime {
    pub fn from_state(st: &AppState) -> Self {
        let s = &st.settings_mgr.settings;
        let spec = get_spec_with_system(&s.theme_mode, st.system_is_light_theme);
        Self::from_spec(spec, &s.backdrop_material, s.window_opacity)
    }

    pub fn from_spec(spec: PaletteSpec, backdrop_material: &str, window_opacity: f64) -> Self {
        let op = normalize_window_opacity(window_opacity);
        let alphas = compute_alphas(backdrop_material, op);
        let border_a = if spec.is_light {
            (85.0 + op * 150.0).round().clamp(85.0, 235.0) as u8
        } else {
            (75.0 + op * 145.0).round().clamp(75.0, 220.0) as u8
        };
        let input_a = ((alphas.card_alpha as f64) + 16.0 * op.sqrt())
            .round()
            .clamp(0.0, 255.0) as u8;
        let code_a = ((alphas.card_alpha as f64) + 24.0 * op.sqrt())
            .round()
            .clamp(0.0, 255.0) as u8;
        let hover_a = alphas
            .card_alpha
            .saturating_add(if op < 0.05 { 22 } else { 28 });
        // Boost foreground contrast as background becomes translucent so secondary text, icons,
        // and accent links stay crisp even when CopyBox floats over a bright white desktop,
        // while keeping ALL foreground text & icons strictly 100% opaque (alpha = 255).
        let transp_t = ((0.90 - op) / 0.90).clamp(0.0, 1.0) as f32;
        let sec_boost = if spec.is_light {
            transp_t * 0.55
        } else {
            transp_t * 0.78
        };
        let sec_rgb = lerp_rgb(spec.text_secondary, spec.text_primary, sec_boost);
        let accent_rgb = if spec.is_light {
            lerp_rgb(spec.accent, Rgb::new(0x00, 0x4A, 0xB8), transp_t * 0.25)
        } else {
            lerp_rgb(spec.accent, Rgb::new(0xFF, 0xFF, 0xFF), transp_t * 0.28)
        };
        let accent_soft_a = if spec.is_light {
            (32.0 + transp_t * 28.0).round() as u8
        } else {
            (42.0 + transp_t * 36.0).round() as u8
        };
        let accent_soft = spec.accent.with_alpha(accent_soft_a);
        Self {
            spec,
            canvas_bg: spec.canvas.with_alpha(alphas.canvas_alpha),
            header_bg: spec.header.with_alpha(alphas.header_alpha),
            card_bg: spec.surface.with_alpha(alphas.card_alpha),
            card_hover: spec.surface_hover.with_alpha(hover_a),
            border: spec.border.with_alpha(border_a),
            text_primary: spec.text_primary.with_alpha(255),
            text_secondary: sec_rgb.with_alpha(255),
            accent: accent_rgb.with_alpha(255),
            accent_soft,
            danger: Rgba::new(0xEF, 0x44, 0x44, 255),
            code_bg: spec.code_bg.with_alpha(code_a),
            input_bg: spec.input_bg.with_alpha(input_a),
        }
    }
}

pub fn format_relative_time(lang: &str, item: &ClipboardItem) -> String {
    let dt = item.parsed_created_at();
    let secs = (Local::now() - dt).num_seconds().max(0);
    if secs < 60 {
        tr(lang, "TimeJustNow").to_string()
    } else if secs < 3600 {
        tr_fmt1(lang, "TimeMinsAgo", secs / 60)
    } else if secs < 86_400 {
        tr_fmt1(lang, "TimeHoursAgo", secs / 3600)
    } else {
        tr_fmt1(lang, "TimeDaysAgo", secs / 86_400)
    }
}

pub fn draw_window_chrome(
    c: &mut Canvas<'_>,
    st: &AppState,
    th: &ThemeRuntime,
    bounds: RectF,
    radius: f32,
) {
    let s = &st.settings_mgr.settings;
    let is_custom = s.theme_mode.eq_ignore_ascii_case("Custom")
        && !s.custom_background_image_path.trim().is_empty();
    let op = normalize_window_opacity(s.window_opacity);

    // Always clear to true alpha=0 transparency so BOTH Sidebar and Centered per-pixel
    // UpdateLayeredWindow(ULW_ALPHA) surfaces (as well as Win11 Mica/Acrylic) render
    // background translucency completely independently of 100% opaque foreground text & icons!
    c.clear(Rgba::new(0, 0, 0, 0));

    if is_custom {
        // Keep alpha >= 1 backing at extreme transparency so UpdateLayeredWindow never passes clicks through
        if op < 0.02 {
            if radius > 0.5 {
                c.fill_rounded(bounds, radius, th.canvas_bg);
            } else {
                c.fill_rect(bounds, th.canvas_bg);
            }
        }
        let drew_img = if radius > 0.5 {
            c.draw_image_cover_rounded_alpha(
                &s.custom_background_image_path,
                bounds,
                radius,
                1280,
                op as f32,
            )
        } else {
            c.push_clip(bounds);
            let ok =
                c.draw_image_cover_alpha(&s.custom_background_image_path, bounds, 1280, op as f32);
            c.pop_clip();
            ok
        };
        if !drew_img {
            if radius > 0.5 {
                c.fill_rounded(bounds, radius, th.canvas_bg);
            } else {
                c.fill_rect(bounds, th.canvas_bg);
            }
        }
        let ov_a = (s.background_overlay_opacity.clamp(0.15, 0.92) * op.powf(1.5) * 255.0)
            .round()
            .clamp(0.0, 255.0) as u8;
        if ov_a > 0 {
            if radius > 0.5 {
                c.fill_rounded(bounds, radius, Rgba::new(0x10, 0x10, 0x14, ov_a));
            } else {
                c.fill_rect(bounds, Rgba::new(0x10, 0x10, 0x14, ov_a));
            }
        }
    } else if radius > 0.5 {
        c.fill_rounded(bounds, radius, th.canvas_bg);
    } else {
        c.fill_rect(bounds, th.canvas_bg);
    }

    if radius <= 0.5 {
        c.stroke_rounded(bounds.inset(0.5), 0.0, 1.0, th.border);
    }
}

/// Top-docked Sidebar chrome: flush straight edge along screen top (`y=0`) + smooth bottom R-corners.
pub fn draw_window_chrome_bottom_rounded(
    c: &mut Canvas<'_>,
    st: &AppState,
    th: &ThemeRuntime,
    bounds: RectF,
    radius: f32,
) {
    let s = &st.settings_mgr.settings;
    let is_custom = s.theme_mode.eq_ignore_ascii_case("Custom")
        && !s.custom_background_image_path.trim().is_empty();
    let op = normalize_window_opacity(s.window_opacity);

    c.clear(Rgba::new(0, 0, 0, 0));

    if is_custom {
        // Keep alpha >= 1 backing at extreme transparency so UpdateLayeredWindow never passes clicks through
        if op < 0.02 {
            c.fill_bottom_rounded(bounds, radius, th.canvas_bg);
        }
        c.push_clip(bounds);
        let ext = RectF::new(bounds.x, bounds.y - radius, bounds.w, bounds.h + radius);
        let drew_img = if radius > 0.5 {
            c.draw_image_cover_rounded_alpha(
                &s.custom_background_image_path,
                ext,
                radius,
                1280,
                op as f32,
            )
        } else {
            c.draw_image_cover_alpha(&s.custom_background_image_path, bounds, 1280, op as f32)
        };
        c.pop_clip();
        if !drew_img {
            c.fill_bottom_rounded(bounds, radius, th.canvas_bg);
        }
        let ov_a = (s.background_overlay_opacity.clamp(0.15, 0.92) * op.powf(1.5) * 255.0)
            .round()
            .clamp(0.0, 255.0) as u8;
        if ov_a > 0 {
            c.fill_bottom_rounded(bounds, radius, Rgba::new(0x10, 0x10, 0x14, ov_a));
        }
    } else {
        c.fill_bottom_rounded(bounds, radius, th.canvas_bg);
    }
}

pub fn draw_icon_btn(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    rect: RectF,
    icon: IconKind,
    active: bool,
    danger: bool,
    hovered: bool,
    action: UiAction,
) {
    if active {
        c.fill_rounded(rect, 6.0, th.accent_soft);
    } else if hovered {
        let bg = if danger {
            Rgba::new(0xEF, 0x44, 0x44, 34)
        } else {
            th.card_hover
        };
        c.fill_rounded(rect, 6.0, bg);
    }
    let col = if danger && hovered {
        th.danger
    } else if active {
        th.accent
    } else if hovered {
        th.text_primary
    } else {
        th.text_secondary
    };
    let ir = RectF::new(
        rect.x + (rect.w - 14.0) * 0.5,
        rect.y + (rect.h - 14.0) * 0.5,
        14.0,
        14.0,
    );
    draw_icon(c, icon, ir, col);
    st.push_hit(rect, action, true);
}

/// Toolbar icon button that adds a subtle frosted glass chip when the window canvas is translucent,
/// ensuring icons floating over bare canvas stay crisp even above a pure-white desktop.
pub fn draw_toolbar_icon_btn(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    rect: RectF,
    icon: IconKind,
    active: bool,
    hovered: bool,
    action: UiAction,
) {
    if !active && !hovered && th.canvas_bg.a < 225 {
        c.fill_rounded(rect, 6.0, th.card_bg);
        c.stroke_rounded(rect.inset(0.5), 6.0, 1.0, th.border);
    }
    draw_icon_btn(c, st, th, rect, icon, active, false, hovered, action);
}

pub fn draw_pill_btn(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    rect: RectF,
    label: &str,
    active: bool,
    primary_accent: bool,
    danger: bool,
    hovered: bool,
    action: UiAction,
) {
    let (bg, border, fg) = if primary_accent {
        (
            if hovered {
                Rgba::new(
                    th.accent.r.saturating_add(14),
                    th.accent.g.saturating_add(14),
                    th.accent.b.saturating_add(14),
                    255,
                )
            } else {
                th.accent
            },
            th.accent,
            Rgba::new(255, 255, 255, 255),
        )
    } else if danger {
        (
            if hovered {
                Rgba::new(0xEF, 0x44, 0x44, 42)
            } else {
                Rgba::new(0xEF, 0x44, 0x44, 22)
            },
            Rgba::new(0xEF, 0x44, 0x44, 110),
            th.danger,
        )
    } else if active {
        (th.accent_soft, th.accent.with_alpha_override(115), th.accent)
    } else if hovered {
        (th.card_hover, th.border, th.text_primary)
    } else {
        (th.card_bg, th.border, th.text_secondary)
    };
    c.fill_rounded(rect, 6.0, bg);
    c.stroke_rounded(rect.inset(0.5), 6.0, 1.0, border);
    c.draw_text(
        label,
        RectF::new(rect.x + 6.0, rect.y, (rect.w - 12.0).max(4.0), rect.h),
        if active || primary_accent {
            FontRole::Ui115Med
        } else {
            FontRole::Ui115
        },
        fg,
        TextAlign::Center,
        true,
    );
    st.push_hit(rect, action, true);
}

pub fn draw_segmented(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    rect: RectF,
    items: &[(&str, bool, UiAction)],
    hover_pt: Option<(f32, f32)>,
) {
    if items.is_empty() {
        return;
    }
    c.fill_rounded(rect, 7.0, th.input_bg);
    c.stroke_rounded(rect.inset(0.5), 7.0, 1.0, th.border);
    let pad = 2.0;
    let cell_w = (rect.w - pad * 2.0) / items.len() as f32;
    for (i, (label, active, action)) in items.iter().enumerate() {
        let cr = RectF::new(
            rect.x + pad + i as f32 * cell_w,
            rect.y + pad,
            cell_w,
            rect.h - pad * 2.0,
        );
        let hov = hover_pt.map(|(x, y)| cr.contains(x, y)).unwrap_or(false);
        if *active {
            let (act_fill, act_border) = if th.card_bg.a < 42 {
                (th.accent_soft, th.accent.with_alpha_override(175))
            } else {
                (th.card_bg, th.border)
            };
            c.fill_rounded(cr, 5.0, act_fill);
            c.stroke_rounded(cr.inset(0.5), 5.0, 1.0, act_border);
        } else if hov {
            c.fill_rounded(cr, 5.0, th.card_hover);
        }
        let base_role = if *active {
            FontRole::Ui115Med
        } else {
            FontRole::Ui115
        };
        let label_role = if c.gfx.measure_text_width(label, base_role) > (cell_w - 6.0).max(12.0) {
            FontRole::Ui10
        } else {
            base_role
        };
        c.draw_text(
            label,
            cr,
            label_role,
            if *active || hov {
                th.text_primary
            } else {
                th.text_secondary
            },
            TextAlign::Center,
            true,
        );
        st.push_hit(cr, action.clone(), true);
    }
}

pub fn draw_settings_group_header(
    c: &Canvas<'_>,
    th: &ThemeRuntime,
    x: f32,
    y: f32,
    w: f32,
    title: &str,
) -> f32 {
    c.draw_text(
        title,
        RectF::new(x + 2.0, y, w.max(40.0), 20.0),
        FontRole::Ui115Med,
        th.text_primary,
        TextAlign::Left,
        true,
    );
    y + 23.0
}

pub fn draw_settings_card_bg(c: &Canvas<'_>, th: &ThemeRuntime, rect: RectF) {
    c.fill_rounded(rect, 8.0, th.card_bg);
    c.stroke_rounded(rect.inset(0.5), 7.5, 1.0, th.border);
}

pub fn draw_help_badge(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    x: f32,
    center_y: f32,
    tip_key: &'static str,
    hover_pt: Option<(f32, f32)>,
) -> RectF {
    let sz = 15.0;
    let r = RectF::new(x, center_y - sz * 0.5, sz, sz);
    let hov = hover_pt.is_some_and(|(hx, hy)| r.inset(-2.0).contains(hx, hy));
    let bg = if hov { th.accent_soft } else { th.input_bg };
    let border = if hov { th.accent } else { th.border };
    let fg = if hov { th.accent } else { th.text_secondary };
    c.fill_circle(r.x + sz * 0.5, center_y, sz * 0.5, bg);
    c.stroke_circle(r.x + sz * 0.5, center_y, sz * 0.5 - 0.5, 1.0, border);
    c.draw_text("?", r, FontRole::Ui10, fg, TextAlign::Center, true);
    st.push_hit(r.inset(-2.0), UiAction::SettingsHelpTip(tip_key), true);
    r
}

pub fn draw_field_label_with_tip(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    x: f32,
    y: f32,
    w: f32,
    label: &str,
    tip_key: Option<&'static str>,
    hover_pt: Option<(f32, f32)>,
) -> f32 {
    let h = 20.0;
    let reserve_tip = if tip_key.is_some() { 22.0 } else { 0.0 };
    let max_lbl_w = (w - reserve_tip).max(24.0);
    let measured = c.gfx.measure_text_width(label, FontRole::Ui115).ceil();
    let drawn_w = measured.min(max_lbl_w);
    c.draw_text(
        label,
        RectF::new(x, y, max_lbl_w, h),
        FontRole::Ui115,
        th.text_primary,
        TextAlign::Left,
        true,
    );
    if let Some(tk) = tip_key {
        let bx = (x + drawn_w + 6.0).min((x + w - 16.0).max(x));
        draw_help_badge(c, st, th, bx, y + h * 0.5, tk, hover_pt);
    }
    y + 22.0
}

pub fn draw_toggle_row(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    rect: RectF,
    label: &str,
    checked: bool,
    hover_pt: Option<(f32, f32)>,
    action: UiAction,
) {
    draw_toggle_row_with_tip(c, st, th, rect, label, checked, None, hover_pt, action);
}

#[allow(clippy::too_many_arguments)]
pub fn draw_toggle_row_with_tip(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    rect: RectF,
    label: &str,
    checked: bool,
    tip_key: Option<&'static str>,
    hover_pt: Option<(f32, f32)>,
    action: UiAction,
) {
    let sw_w = 32.0;
    let sw_h = 18.0;
    let sw = RectF::new(
        rect.x + rect.w - sw_w - 6.0,
        rect.y + (rect.h - sw_h) * 0.5,
        sw_w,
        sw_h,
    );
    let hov = hover_pt.map(|(x, y)| rect.contains(x, y)).unwrap_or(false);
    if hov {
        c.fill_rounded(rect, 6.0, th.card_hover);
    }
    let reserve_tip = if tip_key.is_some() { 22.0 } else { 0.0 };
    let max_lbl_w = (sw.x - rect.x - 14.0 - reserve_tip).max(20.0);
    let measured = c.gfx.measure_text_width(label, FontRole::Ui115).ceil();
    let drawn_w = measured.min(max_lbl_w);
    c.draw_text(
        label,
        RectF::new(rect.x + 6.0, rect.y, max_lbl_w, rect.h),
        FontRole::Ui115,
        th.text_primary,
        TextAlign::Left,
        true,
    );
    let track_col = if checked {
        th.accent
    } else if th.spec.is_light {
        Rgba::new(0xCB, 0xCB, 0xD2, 255)
    } else {
        Rgba::new(0x34, 0x34, 0x3E, 255)
    };
    c.fill_rounded(sw, 9.0, track_col);
    let kx = if checked {
        sw.x + sw.w - 9.0
    } else {
        sw.x + 9.0
    };
    c.fill_circle(kx, sw.y + sw.h * 0.5, 6.5, Rgba::new(255, 255, 255, 255));
    st.push_hit(rect, action, true);
    if let Some(tk) = tip_key {
        let bx = (rect.x + 6.0 + drawn_w + 6.0).min((sw.x - 21.0).max(rect.x + 6.0));
        draw_help_badge(c, st, th, bx, rect.y + rect.h * 0.5, tk, hover_pt);
    }
}

pub fn draw_slider_row(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    rect: RectF,
    icon: Option<IconKind>,
    label: &str,
    value_text: &str,
    ratio: f32,
    action: UiAction,
) -> RectF {
    draw_slider_row_with_tip(c, st, th, rect, icon, label, value_text, ratio, None, None, action)
}

#[allow(clippy::too_many_arguments)]
pub fn draw_slider_row_with_tip(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    rect: RectF,
    icon: Option<IconKind>,
    label: &str,
    value_text: &str,
    ratio: f32,
    tip_key: Option<&'static str>,
    hover_pt: Option<(f32, f32)>,
    action: UiAction,
) -> RectF {
    let r = ratio.clamp(0.0, 1.0);
    let mut lx = rect.x + 4.0;
    if let Some(ic) = icon {
        draw_icon(
            c,
            ic,
            RectF::new(lx, rect.y + 3.0, 14.0, 14.0),
            th.text_secondary,
        );
        lx += 20.0;
    }
    let avail_w = (rect.x + rect.w - 4.0 - lx).max(60.0);
    let val_w = (c.gfx.measure_text_width(value_text, FontRole::Mono10) + 6.0)
        .clamp(48.0, (avail_w * 0.50).max(48.0));
    let reserve_tip = if tip_key.is_some() { 22.0 } else { 0.0 };
    let lbl_w = (avail_w - val_w - 6.0 - reserve_tip).max(36.0);
    let measured = c.gfx.measure_text_width(label, FontRole::Ui115).ceil();
    let drawn_w = measured.min(lbl_w);
    c.draw_text(
        label,
        RectF::new(lx, rect.y, lbl_w, 20.0),
        FontRole::Ui115,
        th.text_primary,
        TextAlign::Left,
        true,
    );
    if let Some(tk) = tip_key {
        let bx = (lx + drawn_w + 6.0).min((rect.x + rect.w - 4.0 - val_w - 21.0).max(lx));
        draw_help_badge(c, st, th, bx, rect.y + 10.0, tk, hover_pt);
    }
    c.draw_text(
        value_text,
        RectF::new(rect.x + rect.w - 4.0 - val_w, rect.y, val_w, 20.0),
        FontRole::Mono10,
        th.text_secondary,
        TextAlign::Right,
        true,
    );

    let track_hit = RectF::new(rect.x + 4.0, rect.y + 20.0, rect.w - 8.0, 18.0);
    let ty = track_hit.y + track_hit.h * 0.5;
    let bar = RectF::new(track_hit.x, ty - 2.0, track_hit.w, 4.0);
    c.fill_rounded(bar, 2.0, th.border);
    let fill_w = (bar.w * r).max(4.0);
    c.fill_rounded(RectF::new(bar.x, bar.y, fill_w, bar.h), 2.0, th.accent);

    let tx = bar.x + bar.w * r;
    c.fill_circle(tx, ty, 6.0, Rgba::new(255, 255, 255, 255));
    c.stroke_circle(tx, ty, 6.0, 1.5, th.accent);
    st.push_hit(track_hit, action, true);
    track_hit
}

pub fn draw_text_input(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    rect: RectF,
    field: FocusedField,
    state: &TextFieldState,
    placeholder: &str,
    leading_icon: Option<IconKind>,
    multiline: bool,
) {
    let focused = st.focused == field;
    let noact_search = focused
        && st.noactivate_search_mode
        && matches!(field, FocusedField::Search | FocusedField::SnippetSearch);
    let active_accent = if noact_search {
        if th.spec.is_light {
            Rgba::new(5, 150, 105, 255)
        } else {
            Rgba::new(52, 211, 153, 255)
        }
    } else {
        th.accent
    };
    c.fill_rounded(rect, 7.0, th.input_bg);
    c.stroke_rounded(
        rect.inset(0.5),
        7.0,
        if noact_search { 1.25 } else { 1.0 },
        if focused { active_accent } else { th.border },
    );

    let mut tx = rect.x + 10.0;
    if let Some(ic) = leading_icon {
        draw_icon(
            c,
            ic,
            RectF::new(rect.x + 9.0, rect.y + (rect.h - 14.0) * 0.5, 14.0, 14.0),
            if focused {
                active_accent
            } else {
                th.text_secondary
            },
        );
        tx += 20.0;
    }

    let minimal_persistent_close =
        field == FocusedField::Search && st.settings_mgr.settings.minimal_ui_mode;
    let right_pad = if !multiline
        && leading_icon == Some(IconKind::Search)
        && (!state.text.is_empty() || minimal_persistent_close)
    {
        26.0
    } else {
        10.0
    };
    let text_rect = RectF::new(
        tx,
        if multiline { rect.y + 6.0 } else { rect.y },
        (rect.x + rect.w - tx - right_pad).max(16.0),
        if multiline {
            (rect.h - 12.0).max(16.0)
        } else {
            rect.h
        },
    );

    let role = if multiline {
        FontRole::Ui12
    } else {
        FontRole::Ui115
    };
    let line_pitch = (12.0 * c.gfx.font_scale * 1.42).max(15.0);
    let caret_h = (15.0 * c.gfx.ui_font_scale).clamp(13.0, 20.0);

    // Smooth non-jittering horizontal scroll for long single-line inputs while focused
    let total_w = if !multiline && !state.text.is_empty() {
        c.gfx.measure_text_width(&state.text, role)
    } else {
        0.0
    };
    let scroll_x = if multiline || !focused || total_w <= text_rect.w - 2.0 {
        0.0
    } else {
        let prev_sx = st.text_field_scroll_x.get(&field).copied().unwrap_or(0.0);
        let max_sx = (total_w - text_rect.w + 6.0).max(0.0);
        let caret_x = c.gfx.measure_text_width(state.prefix_up_to_cursor(), role);
        let mut sx = prev_sx.clamp(0.0, max_sx);
        if caret_x < sx + 2.0 {
            sx = (caret_x - 2.0).max(0.0);
        } else if caret_x > sx + text_rect.w - 4.0 {
            sx = (caret_x - (text_rect.w - 4.0)).clamp(0.0, max_sx);
        }
        sx
    };
    st.text_field_scroll_x.insert(field, scroll_x);
    st.text_field_layouts.push((
        field,
        crate::state::TextFieldLayout {
            text_rect,
            role,
            multiline,
            scroll_x,
        },
    ));

    c.push_clip(text_rect);

    if multiline {
        if state.text.is_empty() {
            c.draw_text(
                placeholder,
                text_rect,
                role,
                th.text_secondary,
                TextAlign::Left,
                false,
            );
            if focused {
                let cx = text_rect.x;
                let cy1 = text_rect.y;
                c.draw_line(cx, cy1, cx, cy1 + caret_h, 1.3, th.accent);
                st.caret_anchor_dip = (cx, cy1 + caret_h + 3.0);
            }
        } else if let Some(ml_layout) =
            c.gfx
                .create_text_input_multiline_layout(&state.text, role, text_rect.w)
        {
            if focused {
                if let Some((sel_lo, sel_hi)) = state.selection_range() {
                    let u16_lo = crate::multiline_input::char_to_utf16(&state.text, sel_lo);
                    let u16_hi = crate::multiline_input::char_to_utf16(&state.text, sel_hi);
                    let sel_bg = th.accent.with_alpha_override(if th.spec.is_light {
                        72
                    } else {
                        102
                    });
                    c.draw_layout_range_highlights(
                        &ml_layout,
                        text_rect.x,
                        text_rect.y,
                        text_rect,
                        &[(u16_lo, u16_hi.saturating_sub(u16_lo))],
                        sel_bg,
                    );
                }
            }
            c.draw_text_layout(&ml_layout, text_rect.x, text_rect.y, th.text_primary);
            if focused {
                let (cx, cy1, ch) =
                    if let Some((lx, ly, lh)) =
                        crate::gfx::GfxContext::caret_pos_in_layout(&ml_layout, &state.text, state.cursor)
                    {
                        let ch = lh.clamp(13.0, 22.0);
                        (
                            (text_rect.x + lx).clamp(text_rect.x, text_rect.x + text_rect.w - 1.0),
                            (text_rect.y + ly).clamp(
                                text_rect.y,
                                (text_rect.y + text_rect.h - ch).max(text_rect.y),
                            ),
                            ch,
                        )
                    } else {
                        let prefix = state.prefix_up_to_cursor();
                        let last_line = prefix.rsplit('\n').next().unwrap_or("");
                        let line_idx = prefix.matches('\n').count() as f32;
                        let cx_off = c.gfx.measure_text_width(last_line, role);
                        (
                            (text_rect.x + cx_off).clamp(text_rect.x, text_rect.x + text_rect.w - 1.0),
                            (text_rect.y + line_idx * line_pitch)
                                .min((text_rect.y + text_rect.h - caret_h).max(text_rect.y)),
                            caret_h,
                        )
                    };
                c.draw_line(cx, cy1, cx, cy1 + ch, 1.3, th.accent);
                st.caret_anchor_dip = (cx, cy1 + ch + 3.0);
            }
        }
    } else {
        // Single-line input: draw crisp selection highlight behind text when focused
        if focused {
            if let Some((sel_lo, sel_hi)) = state.selection_range() {
                let sel_bg = active_accent.with_alpha_override(if th.spec.is_light {
                    72
                } else {
                    102
                });
                let x0 = text_rect.x - scroll_x
                    + c.gfx
                        .measure_text_width(state.prefix_up_to_char(sel_lo), role);
                let x1 = text_rect.x - scroll_x
                    + c.gfx
                        .measure_text_width(state.prefix_up_to_char(sel_hi), role);
                let sx0 = x0.clamp(text_rect.x, text_rect.x + text_rect.w);
                let sx1 = x1.clamp(sx0, text_rect.x + text_rect.w);
                let sel_h = (caret_h + 4.0).min(rect.h - 4.0).max(12.0);
                let sel_y = rect.y + (rect.h - sel_h) * 0.5;
                if sx1 > sx0 + 0.5 {
                    c.fill_rounded(RectF::new(sx0, sel_y, sx1 - sx0, sel_h), 3.0, sel_bg);
                }
            }
        }

        if state.text.is_empty() {
            let (effective_ph, ph_color) = if noact_search {
                let key = if text_rect.w >= 195.0 {
                    "NoFocusSearchPlaceholderWide"
                } else {
                    "NoFocusSearchPlaceholderNarrow"
                };
                (
                    tr(st.lang(), key),
                    active_accent.with_alpha_override(if th.spec.is_light { 225 } else { 230 }),
                )
            } else {
                (placeholder, th.text_secondary)
            };
            c.draw_text(
                effective_ph,
                text_rect,
                role,
                ph_color,
                TextAlign::Left,
                true,
            );
        } else if focused && total_w > text_rect.w - 2.0 {
            // Render full unwrapped & untrimmed text shifted by `scroll_x` inside the clip rect
            let draw_r = RectF::new(
                text_rect.x - scroll_x,
                text_rect.y,
                (total_w + 48.0).max(text_rect.w),
                text_rect.h,
            );
            c.draw_text_untrimmed(
                &state.text,
                draw_r,
                role,
                th.text_primary,
                TextAlign::Left,
                true,
            );
        } else {
            c.draw_text(
                &state.text,
                text_rect,
                role,
                th.text_primary,
                TextAlign::Left,
                true,
            );
        }

        if focused {
            let cx_off = c.gfx.measure_text_width(state.prefix_up_to_cursor(), role);
            let cx =
                (text_rect.x + cx_off - scroll_x).clamp(text_rect.x, text_rect.x + text_rect.w - 1.0);
            let cy1 = rect.y + (rect.h - caret_h) * 0.5;
            c.draw_line(cx, cy1, cx, cy1 + caret_h, 1.3, active_accent);
            st.caret_anchor_dip = (cx, cy1 + caret_h + 3.0);
        }
    }

    c.pop_clip();

    st.push_hit(rect, UiAction::FocusField(field), false);
}

fn rgb_to_hsl_card(r: u8, g: u8, b: u8) -> (u16, u8, u8) {
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let l = (max + min) * 0.5;
    let d = max - min;
    if d < 1e-5 {
        return (0, 0, (l * 100.0).round() as u8);
    }
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let mut h = if (max - rf).abs() < 1e-5 {
        (gf - bf) / d + if gf < bf { 6.0 } else { 0.0 }
    } else if (max - gf).abs() < 1e-5 {
        (bf - rf) / d + 2.0
    } else {
        (rf - gf) / d + 4.0
    };
    h *= 60.0;
    (
        (h.round() as i32).rem_euclid(360) as u16,
        (s * 100.0).round().clamp(0.0, 100.0) as u8,
        (l * 100.0).round().clamp(0.0, 100.0) as u8,
    )
}

/// Draws a subtle low-contrast checkerboard inside `rect` with ZERO `ID2D1Layer` offscreen allocation
/// so scrolling image-heavy lists stays ultra-fast even on software `ID2D1DCRenderTarget`!
fn draw_subtle_checkerboard(c: &Canvas<'_>, rect: RectF, radius: f32, is_light: bool) {
    let base = if is_light {
        Rgba::new(0xEC, 0xEE, 0xF2, 255)
    } else {
        Rgba::new(0x1C, 0x1E, 0x24, 255)
    };
    let alt = if is_light {
        Rgba::new(0xE1, 0xE4, 0xEB, 255)
    } else {
        Rgba::new(0x24, 0x27, 0x30, 255)
    };
    c.fill_rounded(rect, radius, base);
    // Draw sparse inset tiles safely inside the rounded corner radius (no PushLayer / Geometry alloc!)
    let pad = (radius * 0.45).clamp(1.5, 4.0);
    let inner = rect.inset(pad);
    if inner.w < 12.0 || inner.h < 12.0 {
        return;
    }
    let cell = 16.0f32;
    let cols = ((inner.w / cell).ceil() as usize).min(18);
    let rows = ((inner.h / cell).ceil() as usize).min(8);
    for r in 0..rows {
        let start_col = r % 2;
        let y = inner.y + r as f32 * cell;
        let h = (inner.y + inner.h - y).min(cell);
        let mut col = start_col;
        while col < cols {
            let x = inner.x + col as f32 * cell;
            let w = (inner.x + inner.w - x).min(cell);
            c.fill_rect(RectF::new(x, y, w, h), alt);
            col += 2;
        }
    }
}

/// Computes Direction-A (content-first + quiet footer) card height in DIP for both
/// `Comfortable` (`compact_density = false`) and `Compact` (`compact_density = true`) tiers.
/// Shared by both Sidebar single-column and Wide row-adaptive multi-column grids.
pub fn card_height_for_density(
    item: &ClipboardItem,
    file_meta: Option<&copybox_core::card_meta::FileCardMeta>,
    font_scale: f32,
    compact_density: bool,
) -> f32 {
    let fs = font_scale.clamp(0.70, 1.40);
    let grow = (fs - 1.0).max(0.0);
    let shrink = (1.0 - fs).max(0.0);
    let title_bonus = if custom_card_title(item).is_some() {
        let base_t = if compact_density { 16.0 } else { 18.0 };
        (base_t + grow * 10.0).round()
    } else {
        0.0
    };

    if item.is_image() {
        let (base_plain, base_ocr) = if compact_density {
            (92.0, 108.0)
        } else {
            (112.0, 128.0)
        };
        if item.has_ocr_text() {
            (base_ocr + grow * 14.0 + title_bonus).round()
        } else {
            (base_plain + grow * 8.0 + title_bonus).round()
        }
    } else if file_meta.is_some_and(|fm| fm.is_single_local_image()) {
        let mode_bar = if item.is_file() { 23.0 } else { 0.0 };
        let base = if compact_density { 98.0 } else { 118.0 };
        (base + grow * 12.0 + title_bonus + mode_bar).round()
    } else if file_meta.is_some_and(|fm| fm.total_count > 1 && fm.first_image_entry().is_some()) {
        let mode_bar = if item.is_file() { 23.0 } else { 0.0 };
        let base = if compact_density { 74.0 } else { 88.0 };
        (base + grow * 14.0 + title_bonus + mode_bar).round()
    } else if item.is_file() {
        let base = if compact_density { 86.0 } else { 96.0 };
        (base + grow * 18.0 + title_bonus).round()
    } else if copybox_core::card_meta::parse_color_swatch(&item.content).is_some() {
        let base = if compact_density { 64.0 } else { 76.0 };
        let rich_bonus = if item.has_rich_formats() { 22.0 } else { 0.0 };
        (base + grow * 18.0 + title_bonus + rich_bonus).round()
    } else if item.is_code() {
        let base = if compact_density { 78.0 } else { 96.0 };
        let rich_bonus = if item.has_rich_formats() { 22.0 } else { 0.0 };
        (base * (1.0 + grow * 0.72 - shrink * 0.30) + title_bonus + rich_bonus).round()
    } else {
        // Strictly O(1) bounded inspection — NEVER scan 100KB+ strings end-to-end!
        // Weight wide CJK characters as 2 visual columns so Chinese text never wraps awkwardly short.
        let lines = item.content.lines().take(3).count();
        let mut visual_cols = 0usize;
        for ch in item.content.chars().take(120) {
            if ch == '\n' || ch == '\r' {
                continue;
            }
            visual_cols += if ch as u32 > 0x2E7F { 2 } else { 1 };
            if visual_cols > 110 {
                break;
            }
        }
        let (h3, h2, h1) = if compact_density {
            (76.0, 66.0, 50.0)
        } else {
            (90.0, 74.0, 58.0)
        };
        let base = if lines >= 3 || visual_cols > 96 {
            h3 * (1.0 + grow * 0.76 - shrink * 0.34)
        } else if lines == 2 || visual_cols > 42 {
            h2 * (1.0 + grow * 0.62 - shrink * 0.30)
        } else {
            h1 * (1.0 + grow * 0.45 - shrink * 0.22)
        };
        let rich_bonus = if item.has_rich_formats() { 22.0 } else { 0.0 };
        (base + title_bonus + rich_bonus).round()
    }
}

/// Renders a crisp 16x16 source-application icon (real `.exe` icon when resolved,
/// or a clean content-type vector fallback) shared across Minimal, Card, and Single-Line views.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_source_app_icon(
    c: &mut Canvas<'_>,
    th: &ThemeRuntime,
    icon_path: Option<&str>,
    icon_r: RectF,
    item_is_image: bool,
    item_is_file: bool,
    item_is_code: bool,
    is_url: bool,
) {
    let drew = icon_path
        .map(|p| c.draw_icon_bitmap(p, icon_r))
        .unwrap_or(false);
    if !drew {
        let fallback_icon = if item_is_image {
            IconKind::Image
        } else if item_is_file {
            IconKind::Folder
        } else if item_is_code {
            IconKind::Code
        } else if is_url {
            IconKind::Link
        } else {
            IconKind::AppWindow
        };
        draw_icon(
            c,
            fallback_icon,
            icon_r.inset(1.5),
            th.text_secondary.with_alpha_override(145),
        );
    }
}

pub fn draw_card(
    c: &mut Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    rect: RectF,
    idx: usize,
    hover_pt: Option<(f32, f32)>,
    compact_grid: bool,
) {
const QUICK_IDX_LABELS: [&str; 9] = ["1", "2", "3", "4", "5", "6", "7", "8", "9"];

    // Extract ONLY lightweight header fields — NEVER clone full `item.content` or unused strings per frame!
    let show_right_source_icon = st.settings_mgr.settings.is_card_source_icon_mode();
    let (
        item_id,
        item_is_image,
        item_is_file,
        item_is_code,
        item_is_pinned,
        item_has_rich,
        item_rich_badge,
        item_rich_bytes,
        item_has_custom_tag,
        item_custom_tag,
        item_is_ocr_matched,
        item_has_ocr_text,
        item_source_app,
        item_source_proc,
        item_summary,
        item_full_image_path,
        item_ocr_text,
        item_rel_time,
    ) = {
        let Some(it) = st.cards.get(idx) else {
            return;
        };
        let is_img = it.is_image();
        let has_tag = it.has_custom_tag();
        let has_ocr = is_img && it.has_ocr_text();
        let rel = format_relative_time(st.lang(), it);
        (
            it.id,
            is_img,
            it.is_file(),
            it.is_code(),
            it.is_pinned,
            it.has_rich_formats(),
            it.rich_format_badge(),
            it.rich_total_bytes,
            has_tag,
            if has_tag { it.custom_tag.clone() } else { String::new() },
            it.is_ocr_keyword_matched,
            has_ocr,
            if !show_right_source_icon && !it.source_app.is_empty() {
                it.source_app.clone()
            } else {
                String::new()
            },
            if show_right_source_icon {
                it.source_process.clone()
            } else {
                String::new()
            },
            if is_img { it.summary.clone() } else { String::new() },
            if is_img { it.full_image_path.clone() } else { String::new() },
            if has_ocr { it.ocr_text.clone() } else { String::new() },
            rel,
        )
    };
    st.card_rects.push((idx, rect));
    let lang = st.lang().to_string();
    let is_reordering = st.card_reorder.is_some();
    let is_drag_slot = st
        .card_reorder
        .as_ref()
        .map(|d| d.item_id == item_id)
        .unwrap_or(false);
    if is_drag_slot {
        let slot_bg = th.accent.with_alpha_override(if th.spec.is_light { 28 } else { 38 });
        c.fill_rounded(rect, 8.0, slot_bg);
        c.stroke_rounded(rect.inset(1.0), 7.5, 1.6, th.accent);

        let pos_lbl = format!("#{}", idx + 1);
        let pos_w = (c.gfx.measure_text_width(&pos_lbl, FontRole::Mono10) + 12.0).max(24.0);
        let pos_r = RectF::new(rect.x + 10.0, rect.y + 8.0, pos_w, 16.0);
        c.fill_rounded(pos_r, 4.0, th.accent);
        c.draw_text(
            &pos_lbl,
            pos_r,
            FontRole::Mono10,
            Rgba::new(255, 255, 255, 255),
            TextAlign::Center,
            true,
        );

        let drop_hint = tr_fmt1(&lang, "CardDragDropHere", idx + 1);
        c.draw_text(
            &drop_hint,
            RectF::new(rect.x + 12.0, rect.y + 6.0, (rect.w - 24.0).max(20.0), rect.h - 12.0),
            FontRole::Ui115Med,
            th.accent,
            TextAlign::Center,
            true,
        );
        return;
    }

    let is_selected = !is_reordering && st.selected_index == idx;
    let multi_pos = st.multi_select_position(item_id);
    let is_hovered = !is_reordering && hover_pt.map(|(x, y)| rect.contains(x, y)).unwrap_or(false);
    if is_hovered {
        st.hovered_card_idx = Some(idx);
        st.hovered_card_rect = Some(rect);
    }

    let bg = if is_hovered { th.card_hover } else { th.card_bg };
    let border = if multi_pos.is_some() || is_selected {
        th.accent
    } else if item_is_pinned {
        th.accent.with_alpha_override(110)
    } else {
        th.border
    };
    c.fill_rounded(rect, 8.0, bg);
    if multi_pos.is_some() {
        c.fill_rounded(rect, 8.0, th.accent_soft);
    }
    c.stroke_rounded(
        rect.inset(0.5),
        8.0,
        if multi_pos.is_some() {
            1.6
        } else if is_selected {
            1.3
        } else {
            1.0
        },
        border,
    );

    // Crisp left accent bar for pinned items (unified with Snippets & Compact Single-Row modes!)
    if item_is_pinned {
        c.fill_rounded(
            RectF::new(rect.x + 2.0, rect.y + 7.0, 3.0, (rect.h - 14.0).max(12.0)),
            1.5,
            if is_selected {
                th.accent
            } else {
                th.accent.with_alpha_override(210)
            },
        );
    }

    // Base card hit zone (added BEFORE footer multi-select & floating hover toolbar so controls win!)
    st.push_card_hit(rect, idx);

    // Cached smart metadata, sensitive masking, code tokens & preview snippet (O(1) Arc clone per frame!)
    let Some(visual) = st.get_or_build_card_visual(idx) else {
        return;
    };
    let meta = &visual.meta;
    let file_meta = if item_is_image {
        None
    } else {
        st.ensure_file_meta_for_card(idx);
        st.file_meta_cache.get(&item_id).cloned()
    };
    let sens = visual.sensitive.as_ref();
    let is_masked = sens.is_some() && !st.revealed_masks.contains(&item_id);
    let queue_positions = st.paste_queue.queue_positions_for_card_id(item_id);
    let is_compact_density = st.settings_mgr.settings.is_compact_card_density();
    let app_icon_path = if show_right_source_icon && !is_hovered {
        st.resolve_app_icon_cached(&item_source_proc)
    } else {
        None
    };

    // Direction A geometry: Content FIRST at top + Quiet Metadata Footer at bottom (zero flicker on hover!)
    let pad_l = if item_is_pinned { 12.0 } else { 10.0 };
    let pad_r = 10.0;
    let ui_sc = c.gfx.ui_font_scale;
    let extra_ui = ((ui_sc - 1.0).max(0.0) * 6.0).round();
    let pad_top = if is_compact_density { 6.0 } else { 8.0 };
    let pad_bot = if is_compact_density { 4.5 } else { 5.5 };
    let footer_h = (if is_compact_density { 16.0 } else { 18.0 }) + extra_ui;
    let footer_y = rect.y + rect.h - pad_bot - footer_h;
    let file_mode_bar_h = if item_is_file || item_has_rich { 23.0 } else { 0.0 };
    let body_gap = if is_compact_density { 3.5 } else { 4.5 };
    let right_source_icon_reserve = if show_right_source_icon { 22.0 } else { 0.0 };

    let search_q = extract_highlight_keyword(&st.search_input.text);
    let hl_bg = th.accent.with_alpha_override(if th.spec.is_light { 58 } else { 84 });

    let mut body = RectF::new(
        rect.x + pad_l,
        rect.y + pad_top,
        (rect.w - pad_l - pad_r - right_source_icon_reserve).max(40.0),
        (footer_y - body_gap - file_mode_bar_h - (rect.y + pad_top)).max(18.0),
    );

    // Optional user-customized card note / title rendered prominently above body content
    if let Some(ref title) = visual.custom_title {
        let title_h = (if is_compact_density { 15.5 } else { 17.0 } * ui_sc).clamp(15.0, 22.0);
        let title_r = RectF::new(body.x, body.y, body.w, title_h);
        c.draw_text_highlighted(
            title,
            &search_q,
            title_r,
            FontRole::Ui115Med,
            th.accent,
            hl_bg,
            TextAlign::Left,
            true,
        );
        body.y += title_h + 2.0;
        body.h = (body.h - title_h - 2.0).max(16.0);
    }

    if item_is_image {
        let has_ocr = item_has_ocr_text;
        let ocr_h = if has_ocr { 16.0 } else { 0.0 };
        let img_rect = if has_ocr {
            RectF::new(body.x, body.y, body.w, (body.h - ocr_h - 2.0).max(32.0))
        } else {
            body
        };
        draw_subtle_checkerboard(c, img_rect, 6.0, th.spec.is_light);
        let ok = c.draw_image_fit(&item_full_image_path, img_rect.inset(2.0), 420);
        c.stroke_rounded(
            img_rect.inset(0.5),
            6.0,
            1.0,
            th.border.with_alpha_override(120),
        );
        if !ok {
            c.draw_text(
                &item_summary,
                img_rect,
                FontRole::Ui115,
                th.text_secondary,
                TextAlign::Center,
                true,
            );
        } else if let Some((iw, ih)) = visual.image_dims {
            if img_rect.w >= 110.0 && img_rect.h >= 36.0 {
                let dim_lbl = format!("{iw}×{ih}");
                let dw = (c.gfx.measure_text_width(&dim_lbl, FontRole::Mono10) + 10.0)
                    .min(img_rect.w * 0.45);
                let dr = RectF::new(
                    img_rect.x + img_rect.w - dw - 4.0,
                    img_rect.y + img_rect.h - 18.0,
                    dw,
                    14.5,
                );
                c.fill_rounded(dr, 4.0, Rgba::new(0x11, 0x13, 0x18, 185));
                c.draw_text(
                    &dim_lbl,
                    dr,
                    FontRole::Mono10,
                    Rgba::new(248, 248, 250, 240),
                    TextAlign::Center,
                    true,
                );
            }
        }
        if has_ocr {
            let ocr_line = item_ocr_text.replace(['\r', '\n'], " ");
            c.draw_text_highlighted(
                &ocr_line,
                &search_q,
                RectF::new(body.x, img_rect.y + img_rect.h + 2.0, body.w, ocr_h),
                FontRole::Ui10,
                th.text_secondary,
                hl_bg,
                TextAlign::Left,
                true,
            );
        }
    } else if let Some(ref fm) = file_meta {
        let mut rendered_local_img_card = false;

        // Case 1: Single existing local image file (or local image path) -> crisp full-width thumbnail + compact caption
        if fm.is_single_local_image() && body.h >= 50.0 {
            let cap_h = 15.0;
            let img_rect = RectF::new(body.x, body.y, body.w, (body.h - cap_h - 3.0).max(32.0));
            draw_subtle_checkerboard(c, img_rect, 6.0, th.spec.is_light);
            if c.draw_image_fit(&fm.first.path, img_rect.inset(2.0), 420) {
                c.stroke_rounded(
                    img_rect.inset(0.5),
                    6.0,
                    1.0,
                    th.border.with_alpha_override(120),
                );
                let mut meta_parts: Vec<String> = Vec::new();
                if !fm.first.ext_upper.is_empty() {
                    meta_parts.push(fm.first.ext_upper.clone());
                }
                if let Some(sz) = fm.first.size_bytes {
                    meta_parts.push(format_file_size(sz));
                }
                let meta_str = meta_parts.join(" · ");
                let meta_w = if meta_str.is_empty() {
                    0.0
                } else {
                    (c.gfx.measure_text_width(&meta_str, FontRole::Mono10) + 6.0)
                        .min(body.w * 0.42)
                };
                let cap_y = img_rect.y + img_rect.h + 3.0;
                c.draw_text_highlighted(
                    &fm.first.name,
                    &search_q,
                    RectF::new(body.x, cap_y, (body.w - meta_w - 6.0).max(40.0), cap_h),
                    FontRole::Ui105,
                    th.text_primary,
                    hl_bg,
                    TextAlign::Left,
                    true,
                );
                if meta_w > 0.0 {
                    c.draw_text(
                        &meta_str,
                        RectF::new(body.x + body.w - meta_w, cap_y, meta_w, cap_h),
                        FontRole::Mono10,
                        th.text_secondary,
                        TextAlign::Right,
                        true,
                    );
                }
                rendered_local_img_card = true;
            }
        }

        // Case 2: Multiple local image files copied together -> clean horizontal thumbnail strip + count caption
        if !rendered_local_img_card && fm.total_count > 1 && body.h >= 46.0 {
            let img_list = fm.image_entries(3);
            if img_list.len() >= 2 && img_list.len() == fm.existing_count.min(3) {
                let cap_h = 15.0;
                let strip_h = (body.h - cap_h - 3.0).max(28.0);
                let slots = img_list.len();
                let gap = 5.0;
                let slot_w = ((body.w - gap * (slots as f32 - 1.0)) / slots as f32).max(28.0);
                let mut any_ok = false;
                for (si, entry) in img_list.iter().enumerate() {
                    let sr = RectF::new(
                        body.x + si as f32 * (slot_w + gap),
                        body.y,
                        slot_w,
                        strip_h,
                    );
                    draw_subtle_checkerboard(c, sr, 6.0, th.spec.is_light);
                    if c.draw_image_fit(&entry.path, sr.inset(2.0), 220) {
                        any_ok = true;
                    }
                    c.stroke_rounded(sr.inset(0.5), 6.0, 1.0, th.border.with_alpha_override(120));
                    if si + 1 == slots && fm.total_count > slots {
                        let extra = format!("+{}", fm.total_count - slots);
                        let bw = (c.gfx.measure_text_width(&extra, FontRole::Mono10) + 10.0)
                            .clamp(24.0, (slot_w - 6.0).max(24.0));
                        let br = RectF::new(sr.x + sr.w - bw - 4.0, sr.y + sr.h - 18.0, bw, 14.5);
                        c.fill_rounded(br, 4.0, Rgba::new(0x11, 0x13, 0x18, 200));
                        c.draw_text(
                            &extra,
                            br,
                            FontRole::Mono10,
                            Rgba::new(255, 255, 255, 245),
                            TextAlign::Center,
                            true,
                        );
                    }
                }
                if any_ok {
                    let cap_y = body.y + strip_h + 3.0;
                    let title_str = format!(
                        "{}  {}",
                        fm.first.name,
                        tr_fmt1(&lang, "FileCountMore", fm.total_count)
                    );
                    let sz_str = fm
                        .total_size_bytes
                        .map(format_file_size)
                        .unwrap_or_default();
                    let sz_w = if sz_str.is_empty() {
                        0.0
                    } else {
                        (c.gfx.measure_text_width(&sz_str, FontRole::Mono10) + 6.0)
                            .min(body.w * 0.32)
                    };
                    c.draw_text_highlighted(
                        &title_str,
                        &search_q,
                        RectF::new(body.x, cap_y, (body.w - sz_w - 6.0).max(40.0), cap_h),
                        FontRole::Ui105,
                        th.text_primary,
                        hl_bg,
                        TextAlign::Left,
                        true,
                    );
                    if sz_w > 0.0 {
                        c.draw_text(
                            &sz_str,
                            RectF::new(body.x + body.w - sz_w, cap_y, sz_w, cap_h),
                            FontRole::Mono10,
                            th.text_secondary,
                            TextAlign::Right,
                            true,
                        );
                    }
                    rendered_local_img_card = true;
                }
            }
        }

        if !rendered_local_img_card {
            let lead_img = fm.first_image_entry();
            let base_icon = if lead_img.is_some() {
                if is_compact_density { 34.0 } else { 40.0 }
            } else if is_compact_density {
                30.0
            } else {
                34.0
            };
            let icon_s = (base_icon + ((c.gfx.font_scale - 1.0).max(0.0) * 10.0).round())
                .min(body.h)
                .clamp(28.0, 46.0);
            let box_r = RectF::new(
                body.x,
                body.y + ((body.h - icon_s) * 0.5).max(0.0),
                icon_s,
                icon_s,
            );
            let mut drew_thumb_icon = false;
            if let Some(img_e) = lead_img {
                c.fill_rounded(box_r, 7.0, th.input_bg);
                if c.draw_image_fit(&img_e.path, box_r.inset(1.5), 180) {
                    c.stroke_rounded(
                        box_r.inset(0.5),
                        7.0,
                        1.0,
                        th.border.with_alpha_override(135),
                    );
                    drew_thumb_icon = true;
                }
            }
            if !drew_thumb_icon {
                let ext = fm.first.ext_upper.as_str();
                let (tint_bg, tint_fg, icon_kind) = if fm.existing_count == 0 {
                    (Rgba::new(0xEF, 0x44, 0x44, 34), th.danger, if fm.first.is_dir { IconKind::Folder } else { IconKind::FileDoc })
                } else if fm.first.is_dir {
                    (Rgba::new(0xF5, 0x9E, 0x0B, 38), Rgba::new(0xF5, 0x9E, 0x0B, 255), IconKind::Folder)
                } else if matches!(ext, "ZIP" | "7Z" | "RAR" | "TAR" | "GZ" | "XZ") {
                    (Rgba::new(0x8B, 0x5C, 0xF6, 38), Rgba::new(0xA7, 0x8B, 0xFA, 255), IconKind::FileDoc)
                } else if matches!(
                    ext,
                    "RS" | "TS" | "JS" | "PY" | "GO" | "CS" | "CPP" | "C" | "H" | "JSON" | "TOML" | "YAML"
                        | "YML" | "XML" | "HTML" | "CSS" | "MD" | "SQL" | "SH" | "PS1"
                ) {
                    (Rgba::new(0x10, 0xB9, 0x81, 36), Rgba::new(0x10, 0xB9, 0x81, 255), IconKind::FileDoc)
                } else if matches!(ext, "PNG" | "JPG" | "JPEG" | "WEBP" | "GIF" | "BMP" | "SVG" | "MP4" | "MP3" | "WAV") {
                    (Rgba::new(0x0E, 0xA5, 0xE9, 38), Rgba::new(0x0E, 0xA5, 0xE9, 255), IconKind::FileDoc)
                } else {
                    (th.accent_soft, th.accent, IconKind::FileDoc)
                };
                c.fill_rounded(box_r, 7.5, tint_bg);
                c.stroke_rounded(box_r.inset(0.5), 7.5, 1.0, tint_fg.with_alpha_override(95));
                let glyph_pad = (icon_s * 0.25).round();
                draw_icon(
                    c,
                    icon_kind,
                    RectF::new(
                        box_r.x + glyph_pad,
                        box_r.y + glyph_pad,
                        icon_s - glyph_pad * 2.0,
                        icon_s - glyph_pad * 2.0,
                    ),
                    tint_fg,
                );
            }

            let tx = body.x + icon_s + 10.0;
            let tw = (body.w - icon_s - 10.0).max(40.0);
            let line1_h = (18.0 * c.gfx.font_scale).clamp(16.0, 24.0);
            let line2_h = (15.0 * ui_sc).clamp(14.0, 20.0);
            let stack_y = body.y + ((body.h - (line1_h + line2_h + 1.0)) * 0.5).max(0.0);
            let title_str = if fm.total_count > 1 {
                format!(
                    "{}  {}",
                    fm.first.name,
                    tr_fmt1(&lang, "FileCountMore", fm.total_count)
                )
            } else {
                fm.first.name.clone()
            };
            c.draw_text_highlighted(
                &title_str,
                &search_q,
                RectF::new(tx, stack_y, tw, line1_h),
                FontRole::Ui115Med,
                if fm.existing_count == 0 {
                    th.text_secondary
                } else {
                    th.text_primary
                },
                hl_bg,
                TextAlign::Left,
                true,
            );

            let mut parts: Vec<String> = Vec::new();
            if fm.total_count == 1 {
                if fm.first.is_dir {
                    parts.push(tr(&lang, "FileBadgeFolder").to_string());
                } else if !fm.first.ext_upper.is_empty() {
                    parts.push(fm.first.ext_upper.clone());
                }
            }
            if let Some(sz) = fm.total_size_bytes {
                parts.push(format_file_size(sz));
            }
            if !fm.first.parent_dir.is_empty() {
                parts.push(shorten_dir_path(&fm.first.parent_dir, 30));
            }
            let sub_str = parts.join(" · ");
            c.draw_text(
                &sub_str,
                RectF::new(tx, stack_y + line1_h + 1.0, tw, line2_h),
                FontRole::Ui10,
                th.text_secondary,
                TextAlign::Left,
                true,
            );
        }

        // Per-card 4-way File output mode pill bar neatly above the bottom footer
        if item_is_file {
            let active_mode = st.effective_file_mode(item_id);
            let modes = [
                (FileOutputMode::File, tr(&lang, "FileModeFile")),
                (FileOutputMode::Path, tr(&lang, "FileModePath")),
                (FileOutputMode::Both, tr(&lang, "FileModeBoth")),
                (FileOutputMode::Sequential, tr(&lang, "FileModeSequential")),
            ];
            let max_lbl_w = modes
                .iter()
                .map(|(_, l)| c.gfx.measure_text_width(l, FontRole::Ui10))
                .fold(24.0f32, f32::max);
            let bar_h = 19.0;
            let bar_y = footer_y - bar_h - 3.0;
            let bar_x = rect.x + pad_l;
            let max_bar = (rect.w - pad_l - pad_r).clamp(80.0, 178.0);
            let bar_w = ((max_lbl_w + 10.0) * 4.0 + 4.0).clamp(max_bar.min(130.0), max_bar);
            let bar_r = RectF::new(bar_x, bar_y, bar_w, bar_h);
            c.fill_rounded(bar_r, 5.5, th.input_bg);
            c.stroke_rounded(bar_r.inset(0.5), 5.0, 1.0, th.border.with_alpha_override(160));

            let seg_w = (bar_w - 4.0) / 4.0;
            for (mi, (mode, lbl)) in modes.iter().enumerate() {
                let sr = RectF::new(
                    bar_x + 2.0 + mi as f32 * seg_w,
                    bar_y + 2.0,
                    seg_w,
                    bar_h - 4.0,
                );
                let active = active_mode == *mode;
                let hovered = hover_pt.map(|(hx, hy)| sr.contains(hx, hy)).unwrap_or(false);
                let (bg, bd, fg) = if active {
                    match mode {
                        FileOutputMode::File => (
                            th.accent_soft,
                            th.accent.with_alpha_override(135),
                            th.accent,
                        ),
                        FileOutputMode::Path => (
                            Rgba::new(0x10, 0xB9, 0x81, if th.spec.is_light { 36 } else { 48 }),
                            Rgba::new(0x10, 0xB9, 0x81, 145),
                            if th.spec.is_light {
                                Rgba::new(0x05, 0x96, 0x69, 255)
                            } else {
                                Rgba::new(0x34, 0xD3, 0x99, 255)
                            },
                        ),
                        FileOutputMode::Both => (
                            Rgba::new(0x8B, 0x5C, 0xF6, if th.spec.is_light { 34 } else { 52 }),
                            Rgba::new(0x8B, 0x5C, 0xF6, 150),
                            if th.spec.is_light {
                                Rgba::new(0x7C, 0x3A, 0xED, 255)
                            } else {
                                Rgba::new(0xA7, 0x8B, 0xFA, 255)
                            },
                        ),
                        FileOutputMode::Sequential => (
                            Rgba::new(0xF5, 0x9E, 0x0B, if th.spec.is_light { 36 } else { 52 }),
                            Rgba::new(0xF5, 0x9E, 0x0B, 155),
                            if th.spec.is_light {
                                Rgba::new(0xB4, 0x53, 0x09, 255)
                            } else {
                                Rgba::new(0xFB, 0xBF, 0x24, 255)
                            },
                        ),
                    }
                } else if hovered {
                    (
                        th.card_hover,
                        th.border.with_alpha_override(110),
                        th.text_primary,
                    )
                } else {
                    (
                        Rgba::new(0, 0, 0, 0),
                        Rgba::new(0, 0, 0, 0),
                        th.text_secondary,
                    )
                };
                if bg.a > 0 {
                    c.fill_rounded(sr, 4.0, bg);
                }
                if bd.a > 0 {
                    c.stroke_rounded(sr.inset(0.5), 3.5, 1.0, bd);
                }
                c.draw_text(lbl, sr, FontRole::Ui10, fg, TextAlign::Center, true);
                st.push_hit(sr, UiAction::SetCardFileMode(item_id, *mode), true);
            }

            let hint_x = bar_r.x + bar_r.w + 8.0;
            let hint_w = (rect.x + rect.w - pad_r - hint_x).max(0.0);
            if hint_w >= 54.0 {
                let hint_key = match active_mode {
                    FileOutputMode::File => "FileModeHintFile",
                    FileOutputMode::Path => "FileModeHintPath",
                    FileOutputMode::Both => "FileModeHintBoth",
                    FileOutputMode::Sequential => "FileModeHintSequential",
                };
                c.draw_text(
                    tr(&lang, hint_key),
                    RectF::new(hint_x, bar_y, hint_w, bar_h),
                    FontRole::Ui10,
                    th.text_secondary,
                    TextAlign::Right,
                    true,
                );
            }
        }
    } else if let Some(swatch) = meta.color_swatch {
        // Truly vertically centered Color Swatch + HEX / RGB / HSL values
        let sw_s = (body.h - 2.0)
            .min(if is_compact_density { 32.0 } else { 40.0 } + ((c.gfx.font_scale - 1.0).max(0.0) * 10.0).round())
            .clamp(26.0, 44.0);
        let sw_y = body.y + ((body.h - sw_s) * 0.5).max(0.0);
        let sw = RectF::new(body.x, sw_y, sw_s, sw_s);
        c.fill_rounded(sw, 7.5, swatch);
        c.stroke_rounded(sw.inset(0.5), 7.5, 1.0, th.border);
        let line1_h = (18.5 * c.gfx.font_scale).clamp(16.0, 24.0);
        let line2_h = (15.0 * ui_sc).clamp(14.0, 20.0);
        let stack_y = body.y + ((body.h - (line1_h + line2_h + 1.0)) * 0.5).max(0.0);
        let ix = body.x + sw_s + 10.0;
        let iw = (body.w - sw_s - 10.0).max(40.0);
        c.draw_text_highlighted(
            &visual.color_label,
            &search_q,
            RectF::new(ix, stack_y, iw, line1_h),
            FontRole::Mono11,
            th.text_primary,
            hl_bg,
            TextAlign::Left,
            true,
        );
        let (h, s, l) = rgb_to_hsl_card(swatch.r, swatch.g, swatch.b);
        let sub_color = if iw >= 185.0 {
            format!("RGB({}, {}, {}) · HSL({}°, {}%, {}%)", swatch.r, swatch.g, swatch.b, h, s, l)
        } else {
            format!("RGB({}, {}, {})", swatch.r, swatch.g, swatch.b)
        };
        c.draw_text(
            &sub_color,
            RectF::new(ix, stack_y + line1_h + 1.0, iw, line2_h),
            FontRole::Ui10,
            th.text_secondary,
            TextAlign::Left,
            true,
        );
    } else if is_masked {
        let masked = &sens.unwrap().masked_text;
        let amber = Rgba::new(0xF5, 0x9E, 0x0B, 255);
        let is_single_masked = !masked.contains('\n');
        let box_r = if is_single_masked && body.h > 36.0 {
            let bh = 34.0;
            RectF::new(body.x, body.y + (body.h - bh) * 0.5, body.w, bh)
        } else {
            body
        };
        c.fill_rounded(box_r, 6.0, amber.with_alpha_override(18));
        c.stroke_rounded(box_r.inset(0.5), 6.0, 1.0, amber.with_alpha_override(72));
        c.draw_text(
            masked,
            RectF::new(
                box_r.x + 8.0,
                box_r.y + 3.0,
                (box_r.w - 16.0).max(20.0),
                (box_r.h - 6.0).max(14.0),
            ),
            FontRole::Mono11,
            th.text_secondary,
            TextAlign::Left,
            is_single_masked || box_r.h <= 34.0,
        );
    } else if item_is_code || meta.is_json {
        c.fill_rounded(body, 6.0, th.code_bg);
        c.stroke_rounded(body.inset(0.5), 6.0, 1.0, th.border.with_alpha_override(125));
        let pad_v = if is_compact_density { 4.0 } else { 5.0 };
        let inner = RectF::new(
            body.x + 7.0,
            body.y + pad_v,
            (body.w - 14.0).max(20.0),
            (body.h - pad_v * 2.0).max(14.0),
        );
        if let Some(ref tokens) = visual.code_tokens {
            let mut runs: Vec<(&str, Rgba)> = Vec::with_capacity(tokens.len());
            for tk in tokens {
                let col = match tk.kind {
                    CodeTokenKind::Key => th.spec.code_key.with_alpha(255),
                    CodeTokenKind::Colon | CodeTokenKind::Brace => th.spec.code_brace.with_alpha(255),
                    CodeTokenKind::StringLit => th.spec.code_str.with_alpha(255),
                    CodeTokenKind::NumberOrKeyword => th.spec.code_num.with_alpha(255),
                    CodeTokenKind::Plain => th.spec.code_text.with_alpha(255),
                };
                runs.push((tk.text.as_str(), col));
            }
            c.draw_colored_runs_highlighted(&runs, &search_q, inner, FontRole::Mono11, hl_bg);
        }
        // Subtle JSON/CODE corner tag inside code box (hidden when hover toolbar occupies top-right)
        if !is_hovered && body.w >= 140.0 && body.h >= 34.0 {
            let kind_lbl = if meta.is_json { "JSON" } else { "CODE" };
            let kw = (c.gfx.measure_text_width(kind_lbl, FontRole::Mono10) + 8.0).clamp(28.0, 44.0);
            let kr = RectF::new(body.x + body.w - kw - 4.0, body.y + 4.0, kw, 14.0);
            c.fill_rounded(kr, 3.5, th.input_bg.with_alpha_override(210));
            c.draw_text(
                kind_lbl,
                kr,
                FontRole::Mono10,
                th.text_secondary.with_alpha_override(210),
                TextAlign::Center,
                true,
            );
        }
    } else if meta.extracted_url.is_some() {
        // Recognizable URL card with soft-accent miniature link icon badge on the left
        let ic_s = 16.0;
        let ic_r = RectF::new(body.x, body.y + 2.0, ic_s, ic_s);
        c.fill_rounded(ic_r, 4.5, th.accent_soft);
        draw_icon(c, IconKind::Link, ic_r.inset(3.0), th.accent);
        let text_r = RectF::new(body.x + ic_s + 6.0, body.y, (body.w - ic_s - 6.0).max(30.0), body.h);
        let v_center = visual.line_count <= 1 && body.h <= 26.0 * c.gfx.font_scale.max(1.0);
        c.draw_text_highlighted(
            &visual.preview_snippet,
            &search_q,
            text_r,
            FontRole::Ui12,
            th.accent,
            hl_bg,
            TextAlign::Left,
            v_center,
        );
    } else {
        let v_center = visual.line_count <= 1
            && visual.char_count <= 36
            && body.h <= 26.0 * c.gfx.font_scale.max(1.0);
        c.draw_text_highlighted(
            &visual.preview_snippet,
            &search_q,
            body,
            if compact_grid { FontRole::Ui12 } else { FontRole::Ui12 },
            th.text_primary,
            hl_bg,
            TextAlign::Left,
            v_center,
        );
    }

    // Per-card Rich Text output mode switcher (`原格式 | 纯文本`) neatly above footer — matching File 4-way pills!
    if item_has_rich && !item_is_file && !item_is_image {
        let active_rm = st.effective_rich_mode(item_id);
        let modes = [
            (RichOutputMode::Rich, tr(&lang, "RichModeRich")),
            (RichOutputMode::Plain, tr(&lang, "RichModePlain")),
        ];
        let max_lbl_w = modes
            .iter()
            .map(|(_, l)| c.gfx.measure_text_width(l, FontRole::Ui10))
            .fold(32.0f32, f32::max);
        let bar_h = 19.0;
        let bar_y = footer_y - bar_h - 3.0;
        let bar_x = rect.x + pad_l;
        let max_bar = (rect.w - pad_l - pad_r).clamp(80.0, 128.0);
        let bar_w = ((max_lbl_w + 14.0) * 2.0 + 4.0).clamp(max_bar.min(92.0), max_bar);
        let bar_r = RectF::new(bar_x, bar_y, bar_w, bar_h);
        c.fill_rounded(bar_r, 5.5, th.input_bg);
        c.stroke_rounded(bar_r.inset(0.5), 5.0, 1.0, th.border.with_alpha_override(160));

        let seg_w = (bar_w - 4.0) / 2.0;
        for (mi, (mode, lbl)) in modes.iter().enumerate() {
            let sr = RectF::new(
                bar_x + 2.0 + mi as f32 * seg_w,
                bar_y + 2.0,
                seg_w,
                bar_h - 4.0,
            );
            let active = active_rm == *mode;
            let hovered = hover_pt.map(|(hx, hy)| sr.contains(hx, hy)).unwrap_or(false);
            let (bg, bd, fg) = if active {
                match mode {
                    RichOutputMode::Rich => (
                        Rgba::new(0x8B, 0x5C, 0xF6, if th.spec.is_light { 34 } else { 52 }),
                        Rgba::new(0x8B, 0x5C, 0xF6, 150),
                        if th.spec.is_light {
                            Rgba::new(0x7C, 0x3A, 0xED, 255)
                        } else {
                            Rgba::new(0xA7, 0x8B, 0xFA, 255)
                        },
                    ),
                    RichOutputMode::Plain => (
                        Rgba::new(0x10, 0xB9, 0x81, if th.spec.is_light { 36 } else { 48 }),
                        Rgba::new(0x10, 0xB9, 0x81, 145),
                        if th.spec.is_light {
                            Rgba::new(0x05, 0x96, 0x69, 255)
                        } else {
                            Rgba::new(0x34, 0xD3, 0x99, 255)
                        },
                    ),
                }
            } else if hovered {
                (
                    th.card_hover,
                    th.border.with_alpha_override(110),
                    th.text_primary,
                )
            } else {
                (
                    Rgba::new(0, 0, 0, 0),
                    Rgba::new(0, 0, 0, 0),
                    th.text_secondary,
                )
            };
            if bg.a > 0 {
                c.fill_rounded(sr, 4.0, bg);
            }
            if bd.a > 0 {
                c.stroke_rounded(sr.inset(0.5), 3.5, 1.0, bd);
            }
            c.draw_text(lbl, sr, FontRole::Ui10, fg, TextAlign::Center, true);
            st.push_hit(sr, UiAction::SetCardRichMode(item_id, *mode), true);
        }

        // Right quiet format & size hint (e.g. `HTML+RTF · 24 KB`)
        if let Some(badge) = item_rich_badge {
            let hint_x = bar_r.x + bar_r.w + 8.0;
            let hint_w = (rect.x + rect.w - pad_r - hint_x).max(0.0);
            if hint_w >= 46.0 {
                let hint_txt = if item_rich_bytes > 0 && hint_w >= 86.0 {
                    format!("{badge} · {}", format_file_size(item_rich_bytes as u64))
                } else {
                    badge.to_string()
                };
                c.draw_text(
                    &hint_txt,
                    RectF::new(hint_x, bar_y, hint_w, bar_h),
                    FontRole::Ui10,
                    th.text_secondary,
                    TextAlign::Right,
                    true,
                );
            }
        }
    }

    // === Quiet Bottom Metadata Footer (stationary even on hover — ZERO visual flicker!) ===
    let chip_h = (footer_h - 1.5).clamp(14.5, 20.0);
    let chip_y = footer_y + (footer_h - chip_h) * 0.5;
    let mut rx = rect.x + rect.w - pad_r;

    // Right side of footer: [1..9] quick-paste shortcut badge + quiet length + relative time
    if idx < 9 {
        let bw = 16.0;
        let br = RectF::new(rx - bw, footer_y + (footer_h - 15.0) * 0.5, bw, 15.0);
        c.fill_rounded(br, 4.0, th.input_bg);
        c.stroke_rounded(br.inset(0.5), 4.0, 0.9, th.border);
        c.draw_text(
            QUICK_IDX_LABELS[idx],
            br,
            FontRole::Mono10,
            th.text_secondary,
            TextAlign::Center,
            true,
        );
        rx -= bw + 6.0;
    }

    let len_str = if item_is_code || meta.is_json {
        if visual.line_count > 1 {
            tr_fmt1(&lang, "CardMetaLinesFmt", visual.line_count)
        } else {
            String::new()
        }
    } else if !item_is_image && !item_is_file && meta.color_swatch.is_none() && visual.char_count >= 12 {
        tr_fmt1(&lang, "CardMetaCharsFmt", visual.char_count)
    } else {
        String::new()
    };

    let right_meta = if !len_str.is_empty() && rect.w >= 245.0 {
        format!("{item_rel_time} · {len_str}")
    } else {
        item_rel_time.clone()
    };
    let right_meta_w = (c.gfx.measure_text_width(&right_meta, FontRole::Ui10) + 4.0)
        .min((rect.w * 0.42).max(48.0));
    c.draw_text(
        &right_meta,
        RectF::new(rx - right_meta_w, footer_y, right_meta_w, footer_h),
        FontRole::Ui10,
        th.text_secondary.with_alpha_override(205),
        TextAlign::Right,
        true,
    );
    let left_limit = rx - right_meta_w - 6.0;

    // Left side of footer: multi-select checkbox/order + queue + burn + sensitive + OCR + file count + tag + source app
    let mut lx = rect.x + pad_l;

    if let Some(order) = multi_pos {
        let bw = if order >= 10 { 22.0 } else { 17.0 };
        let br = RectF::new(lx, chip_y, bw, chip_h);
        c.fill_rounded(br, 4.0, th.accent);
        c.draw_text(
            &order.to_string(),
            br,
            FontRole::Mono10,
            Rgba::new(255, 255, 255, 255),
            TextAlign::Center,
            true,
        );
        st.push_hit(br, UiAction::ToggleCardMultiSelect(idx), true);
        lx += bw + 4.0;
    } else if st.multi_select_mode {
        let cb_s = 14.0;
        let cb_r = RectF::new(lx, footer_y + (footer_h - cb_s) * 0.5, cb_s, cb_s);
        c.fill_rounded(cb_r, 3.5, th.input_bg);
        c.stroke_rounded(cb_r.inset(0.5), 3.5, 1.1, th.border);
        st.push_hit(cb_r, UiAction::ToggleCardMultiSelect(idx), true);
        lx += cb_s + 5.0;
    }

    if let Some(&first_pos) = queue_positions.first() {
        let q_lbl = if queue_positions.len() > 1 {
            format!("#{first_pos}+")
        } else {
            format!("#{first_pos}")
        };
        let bw = (c.gfx.measure_text_width(&q_lbl, FontRole::Mono10) + 9.0).max(20.0);
        if lx + bw <= left_limit {
            let br = RectF::new(lx, chip_y, bw, chip_h);
            if first_pos == 1 {
                c.fill_rounded(br, 4.0, th.accent);
                c.draw_text(
                    &q_lbl,
                    br,
                    FontRole::Mono10,
                    Rgba::new(255, 255, 255, 255),
                    TextAlign::Center,
                    true,
                );
            } else {
                c.fill_rounded(br, 4.0, th.accent_soft);
                c.stroke_rounded(br.inset(0.5), 3.5, 0.9, th.accent.with_alpha_override(95));
                c.draw_text(&q_lbl, br, FontRole::Mono10, th.accent, TextAlign::Center, true);
            }
            lx += bw + 4.0;
        }
    }

    if let Some(burn_lbl) = st.cards.get(idx).and_then(|c| c.burn_countdown_badge()) {
        let pill_txt = format!("⏱ {burn_lbl}");
        let bw = (c.gfx.measure_text_width(&pill_txt, FontRole::Ui10) + 9.0).clamp(34.0, 58.0);
        if lx + bw <= left_limit {
            let br = RectF::new(lx, chip_y, bw, chip_h);
            c.fill_rounded(br, 4.0, Rgba::new(0xEF, 0x44, 0x44, 34));
            c.draw_text(&pill_txt, br, FontRole::Ui10, th.danger, TextAlign::Center, true);
            lx += bw + 4.0;
        }
    }

    if let Some(ref sk) = sens {
        let label = tr(&lang, sk.badge_key);
        let bw = (c.gfx.measure_text_width(label, FontRole::Ui10) + 10.0).min(72.0);
        if lx + bw <= left_limit {
            let br = RectF::new(lx, chip_y, bw, chip_h);
            c.fill_rounded(br, 4.0, Rgba::new(0xF5, 0x9E, 0x0B, 34));
            c.draw_text(
                label,
                br,
                FontRole::Ui10,
                Rgba::new(0xF5, 0x9E, 0x0B, 255),
                TextAlign::Center,
                true,
            );
            lx += bw + 4.0;
        }
    }

    if item_is_ocr_matched {
        let badge = tr(&lang, "OcrMatchedBadge");
        let bw = (c.gfx.measure_text_width(badge, FontRole::Ui10) + 9.0).max(30.0);
        if lx + bw <= left_limit {
            let br = RectF::new(lx, chip_y, bw, chip_h);
            c.fill_rounded(br, 4.0, Rgba::new(0x10, 0xB9, 0x81, 36));
            c.draw_text(
                badge,
                br,
                FontRole::Ui10,
                Rgba::new(0x10, 0xB9, 0x81, 255),
                TextAlign::Center,
                true,
            );
            lx += bw + 4.0;
        }
    }

    if let Some(ref fm) = file_meta {
        if fm.existing_count == 0 {
            let lbl = tr(&lang, "FileBadgeMissing");
            let bw = (c.gfx.measure_text_width(lbl, FontRole::Ui10) + 10.0).max(38.0);
            if lx + bw <= left_limit {
                let br = RectF::new(lx, chip_y, bw, chip_h);
                c.fill_rounded(br, 4.0, Rgba::new(0xEF, 0x44, 0x44, 38));
                c.draw_text(lbl, br, FontRole::Ui10, th.danger, TextAlign::Center, true);
                lx += bw + 4.0;
            }
        } else if fm.total_count > 1 {
            let lbl = if lang == "en-US" {
                format!("{} items", fm.total_count)
            } else {
                format!("{} 项", fm.total_count)
            };
            let bw = (c.gfx.measure_text_width(&lbl, FontRole::Ui10) + 9.0).max(32.0);
            if lx + bw <= left_limit {
                let br = RectF::new(lx, chip_y, bw, chip_h);
                c.fill_rounded(br, 4.0, th.accent_soft);
                c.draw_text(&lbl, br, FontRole::Ui10, th.accent, TextAlign::Center, true);
                lx += bw + 4.0;
            }
        }
    }

    if item_has_custom_tag {
        let icon_prefix = st
            .custom_tags
            .iter()
            .find(|t| t.tag_name == item_custom_tag)
            .map(|t| t.tag_icon.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or("#");
        let tag_disp = format!("{icon_prefix} {item_custom_tag}");
        let tw = (c.gfx.measure_text_width(&tag_disp, FontRole::Ui10) + 12.0).min(96.0);
        if lx + tw <= left_limit {
            let tr_rect = RectF::new(lx, chip_y, tw, chip_h);
            let (tbg, tbd, tfg) = tag_chip_colors(th.spec.is_light, false, false);
            c.fill_rounded(tr_rect, chip_h * 0.5, tbg);
            c.stroke_rounded(tr_rect.inset(0.5), (chip_h * 0.5 - 0.5).max(1.5), 0.9, tbd);
            c.draw_text(
                &tag_disp,
                RectF::new(tr_rect.x + 5.0, tr_rect.y, (tr_rect.w - 10.0).max(8.0), tr_rect.h),
                FontRole::Ui10,
                tfg,
                TextAlign::Center,
                true,
            );
            lx += tw + 5.0;
        }
    }

    if !show_right_source_icon && !item_source_app.is_empty() {
        let avail = (left_limit - lx).max(0.0);
        if avail > 28.0 {
            c.draw_text(
                &item_source_app,
                RectF::new(lx, footer_y, avail, footer_h),
                FontRole::Ui10,
                th.text_secondary.with_alpha_override(205),
                TextAlign::Left,
                true,
            );
        }
    }

    // Optional right-side source app icon (when user selected Right Icon mode for regular cards;
    // gracefully yields to the floating top-right hover action bar while hovered).
    if show_right_source_icon && !is_hovered {
        let icon_r = RectF::new(
            rect.x + rect.w - pad_r - 16.0,
            rect.y + pad_top + 1.0,
            16.0,
            16.0,
        );
        draw_source_app_icon(
            c,
            th,
            app_icon_path.as_deref(),
            icon_r,
            item_is_image,
            item_is_file,
            item_is_code || meta.is_json,
            meta.extracted_url.is_some(),
        );
    }

    // === Floating Top-Right Hover Action Toolbar (exact existing buttons, drawn on top with crisp opaque backing) ===
    if is_hovered {
        let btn_s = 21.0;
        let bgap = 2.0;
        let extra_cnt = if item_is_image || item_is_file {
            3usize
        } else if meta.extracted_url.is_some() || sens.is_some() {
            3usize
        } else {
            2usize
        };
        let total_btns = 5 + extra_cnt;
        let bar_w = total_btns as f32 * btn_s + (total_btns.saturating_sub(1) as f32) * bgap + 6.0;
        let bar_h = btn_s + 4.0;
        let bar_x = (rect.x + rect.w - 6.0 - bar_w).max(rect.x + 6.0);
        let bar_y = rect.y + 4.0;
        let bar_r = RectF::new(bar_x, bar_y, bar_w.min(rect.w - 12.0), bar_h);
        let pill_bg = th.spec.surface_hover.with_alpha(if th.spec.is_light { 246 } else { 242 });
        c.fill_rounded(bar_r, 6.5, pill_bg);
        c.stroke_rounded(bar_r.inset(0.5), 6.0, 0.9, th.border.with_alpha_override(170));

        let mut bx = bar_r.x + bar_r.w - 3.0;
        let by = bar_r.y + 2.0;

        let mut push_btn = |c: &Canvas<'_>, st: &mut AppState, icon: IconKind, active: bool, danger: bool, act: UiAction| {
            bx -= btn_s;
            let r = RectF::new(bx, by, btn_s, btn_s);
            let h = hover_pt.map(|(x, y)| r.contains(x, y)).unwrap_or(false);
            draw_icon_btn(c, st, th, r, icon, active, danger, h, act);
            bx -= bgap;
        };

        push_btn(c, st, IconKind::Trash, false, true, UiAction::CardDelete(item_id));
        push_btn(c, st, IconKind::More, false, false, UiAction::CardContextMenu(item_id));
        push_btn(c, st, IconKind::Tag, item_has_custom_tag, false, UiAction::CardAssignTagMenu(item_id));
        push_btn(c, st, IconKind::Pin, item_is_pinned, false, UiAction::CardTogglePin(item_id));
        push_btn(c, st, IconKind::Copy, false, false, UiAction::CardCopy(item_id));

        if item_is_image {
            push_btn(c, st, IconKind::Edit, false, false, UiAction::CardRename(item_id));
            push_btn(c, st, IconKind::PinScreen, false, false, UiAction::CardPinScreen(item_id));
            push_btn(c, st, IconKind::Ocr, item_has_ocr_text, false, UiAction::CardExtractOcr(item_id));
        } else if item_is_file {
            push_btn(c, st, IconKind::Edit, false, false, UiAction::CardRename(item_id));
            push_btn(c, st, IconKind::FolderOpen, false, false, UiAction::CardRevealFile(item_id));
            push_btn(c, st, IconKind::FileDoc, false, false, UiAction::CardOpenFile(item_id));
        } else {
            push_btn(c, st, IconKind::PinScreen, false, false, UiAction::CardPinScreen(item_id));
            push_btn(c, st, IconKind::Edit, false, false, UiAction::CardEdit(item_id));
            if meta.extracted_url.is_some() {
                push_btn(c, st, IconKind::Link, false, false, UiAction::CardOpenUrl(item_id));
            } else if sens.is_some() {
                push_btn(c, st, IconKind::Eye, !is_masked, false, UiAction::CardToggleMask(item_id));
            }
        }
    }
}

/// Height (in DIP) of a single high-density Ditto-style compact strip row.
pub fn compact_row_height(font_scale: f32) -> f32 {
    let fs = font_scale.clamp(0.70, 1.40);
    (34.0 + (fs - 1.0).max(0.0) * 14.0).round()
}

/// Renders a high-density single-row horizontal strip item (Ditto-style compact list mode)
/// with full parity for hover preview popup, drag-reorder, OLE drag, multi-select, queue badges,
/// custom names (for Text, Image, and File cards), mini thumbnails, and quick hover actions.
pub fn draw_compact_row(
    c: &mut Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    rect: RectF,
    idx: usize,
    hover_pt: Option<(f32, f32)>,
) {
    let show_right_source_icon = st.settings_mgr.settings.is_card_source_icon_mode();
    let (
        item_id,
        item_is_image,
        item_is_file,
        item_is_code,
        item_is_pinned,
        item_has_rich,
        item_has_custom_tag,
        item_custom_tag,
        item_has_ocr_text,
        item_source_proc,
        item_summary,
        item_full_image_path,
        item_ocr_text,
        item_rel_time,
    ) = {
        let Some(it) = st.cards.get(idx) else {
            return;
        };
        let is_img = it.is_image();
        let has_tag = it.has_custom_tag();
        let has_ocr = is_img && it.has_ocr_text();
        let rel = format_relative_time(st.lang(), it);
        (
            it.id,
            is_img,
            it.is_file(),
            it.is_code(),
            it.is_pinned,
            it.has_rich_formats(),
            has_tag,
            if has_tag { it.custom_tag.clone() } else { String::new() },
            has_ocr,
            if show_right_source_icon {
                it.source_process.clone()
            } else {
                String::new()
            },
            if is_img { it.summary.clone() } else { String::new() },
            if is_img { it.full_image_path.clone() } else { String::new() },
            if has_ocr { it.ocr_text.clone() } else { String::new() },
            rel,
        )
    };
    st.card_rects.push((idx, rect));
    let lang = st.lang().to_string();
    let is_reordering = st.card_reorder.is_some();
    let is_drag_slot = st
        .card_reorder
        .as_ref()
        .map(|d| d.item_id == item_id)
        .unwrap_or(false);
    if is_drag_slot {
        let slot_bg = th.accent.with_alpha_override(if th.spec.is_light { 28 } else { 38 });
        c.fill_rounded(rect, 6.5, slot_bg);
        c.stroke_rounded(rect.inset(0.8), 6.0, 1.5, th.accent);
        let pos_lbl = format!("#{}", idx + 1);
        let pos_w = (c.gfx.measure_text_width(&pos_lbl, FontRole::Mono10) + 10.0).max(22.0);
        let pos_r = RectF::new(rect.x + 8.0, rect.y + (rect.h - 16.0) * 0.5, pos_w, 16.0);
        c.fill_rounded(pos_r, 4.0, th.accent);
        c.draw_text(
            &pos_lbl,
            pos_r,
            FontRole::Mono10,
            Rgba::new(255, 255, 255, 255),
            TextAlign::Center,
            true,
        );
        let drop_hint = tr_fmt1(&lang, "CardDragDropHere", idx + 1);
        c.draw_text(
            &drop_hint,
            RectF::new(
                pos_r.x + pos_r.w + 8.0,
                rect.y,
                (rect.x + rect.w - pos_r.x - pos_r.w - 16.0).max(20.0),
                rect.h,
            ),
            FontRole::Ui115Med,
            th.accent,
            TextAlign::Left,
            true,
        );
        return;
    }

    let is_selected = !is_reordering && st.selected_index == idx;
    let multi_pos = st.multi_select_position(item_id);
    let is_hovered = !is_reordering && hover_pt.map(|(x, y)| rect.contains(x, y)).unwrap_or(false);
    if is_hovered {
        st.hovered_card_idx = Some(idx);
        st.hovered_card_rect = Some(rect);
    }

    let bg = if is_hovered { th.card_hover } else { th.card_bg };
    let border = if multi_pos.is_some() || is_selected {
        th.accent
    } else if item_is_pinned {
        th.accent.with_alpha_override(115)
    } else {
        th.border.with_alpha_override(155)
    };
    c.fill_rounded(rect, 6.5, bg);
    if multi_pos.is_some() {
        c.fill_rounded(rect, 6.5, th.accent_soft);
    }
    c.stroke_rounded(
        rect.inset(0.5),
        6.0,
        if multi_pos.is_some() {
            1.5
        } else if is_selected {
            1.25
        } else {
            0.9
        },
        border,
    );

    // Crisp left accent indicator bar for pinned items
    if item_is_pinned {
        c.fill_rounded(
            RectF::new(rect.x + 2.5, rect.y + 6.0, 2.5, (rect.h - 12.0).max(10.0)),
            1.25,
            th.accent,
        );
    }

    // Register base card hit zone BEFORE right hover buttons
    st.push_card_hit(rect, idx);

    let Some(visual) = st.get_or_build_card_visual(idx) else {
        return;
    };
    let meta = &visual.meta;
    let file_meta = if item_is_image {
        None
    } else {
        st.ensure_file_meta_for_card(idx);
        st.file_meta_cache.get(&item_id).cloned()
    };
    let sens = visual.sensitive.as_ref();
    let is_masked = sens.is_some() && !st.revealed_masks.contains(&item_id);
    let queue_positions = st.paste_queue.queue_positions_for_card_id(item_id);
    let app_icon_path = if show_right_source_icon && !is_hovered {
        st.resolve_app_icon_cached(&item_source_proc)
    } else {
        None
    };

    const QUICK_IDX_LABELS: [&str; 9] = ["1", "2", "3", "4", "5", "6", "7", "8", "9"];
    let cy = rect.y + rect.h * 0.5;
    let mut lx = rect.x + if item_is_pinned { 9.0 } else { 7.0 };

    // Reserve & draw Right Zone FIRST so narrow windows never overlap left badges/tag pills
    // into hover actions or right-side metadata!
    let mut rx = rect.x + rect.w - 6.0;
    if is_hovered {
        let btn_s = 20.0;
        let by = cy - btn_s * 0.5;
        let mut push_btn = |c: &Canvas<'_>, st: &mut AppState, icon: IconKind, active: bool, danger: bool, act: UiAction| {
            rx -= btn_s;
            let r = RectF::new(rx, by, btn_s, btn_s);
            let h = hover_pt.map(|(x, y)| r.contains(x, y)).unwrap_or(false);
            draw_icon_btn(c, st, th, r, icon, active, danger, h, act);
            rx -= 2.0;
        };
        push_btn(c, st, IconKind::Trash, false, true, UiAction::CardDelete(item_id));
        push_btn(c, st, IconKind::More, false, false, UiAction::CardContextMenu(item_id));
        push_btn(c, st, IconKind::Pin, item_is_pinned, false, UiAction::CardTogglePin(item_id));
        if !item_is_file {
            push_btn(c, st, IconKind::PinScreen, false, false, UiAction::CardPinScreen(item_id));
        }
        if item_is_image || item_is_file {
            push_btn(c, st, IconKind::Edit, false, false, UiAction::CardRename(item_id));
        } else {
            push_btn(c, st, IconKind::Edit, false, false, UiAction::CardEdit(item_id));
        }
        push_btn(c, st, IconKind::Copy, false, false, UiAction::CardCopy(item_id));
        rx -= 3.0;
    } else {
        if show_right_source_icon {
            let icon_r = RectF::new(rx - 16.0, cy - 8.0, 16.0, 16.0);
            draw_source_app_icon(
                c,
                th,
                app_icon_path.as_deref(),
                icon_r,
                item_is_image,
                item_is_file,
                item_is_code || meta.is_json,
                meta.extracted_url.is_some(),
            );
            rx -= 21.0;
        }
        if idx < 9 {
            let bw = 15.0;
            let br = RectF::new(rx - bw, cy - 7.5, bw, 15.0);
            c.fill_rounded(br, 3.5, th.input_bg);
            c.stroke_rounded(br.inset(0.5), 3.0, 0.9, th.border);
            c.draw_text(
                QUICK_IDX_LABELS[idx],
                br,
                FontRole::Mono10,
                th.text_secondary,
                TextAlign::Center,
                true,
            );
            rx -= bw + 5.0;
        }
        if rect.w >= 230.0 {
            let tw = (c.gfx.measure_text_width(&item_rel_time, FontRole::Ui10) + 4.0).min(52.0);
            c.draw_text(
                &item_rel_time,
                RectF::new(rx - tw, rect.y, tw, rect.h),
                FontRole::Ui10,
                th.text_secondary,
                TextAlign::Right,
                true,
            );
            rx -= tw + 6.0;
        }
        if item_is_file && rect.w >= 300.0 {
            let active_mode = st.effective_file_mode(item_id);
            if active_mode != FileOutputMode::File {
                let m_lbl = match active_mode {
                    FileOutputMode::File => tr(&lang, "FileModeFile"),
                    FileOutputMode::Path => tr(&lang, "FileModePath"),
                    FileOutputMode::Both => tr(&lang, "FileModeBoth"),
                    FileOutputMode::Sequential => tr(&lang, "FileModeSequential"),
                };
                let mw = (c.gfx.measure_text_width(m_lbl, FontRole::Ui10) + 8.0).clamp(24.0, 44.0);
                let mr = RectF::new(rx - mw, cy - 7.5, mw, 15.0);
                c.fill_rounded(mr, 4.0, th.accent_soft);
                c.draw_text(m_lbl, mr, FontRole::Ui10, th.accent, TextAlign::Center, true);
                rx -= mw + 5.0;
            }
        } else if item_has_rich && rect.w >= 270.0 {
            // Compact single-line 1-click toggle pill between Original rich format & Plain text
            let cur_rm = st.effective_rich_mode(item_id);
            let next_rm = match cur_rm {
                RichOutputMode::Rich => RichOutputMode::Plain,
                RichOutputMode::Plain => RichOutputMode::Rich,
            };
            let r_lbl = match cur_rm {
                RichOutputMode::Rich => tr(&lang, "RichModeRich"),
                RichOutputMode::Plain => tr(&lang, "RichModePlain"),
            };
            let rw = (c.gfx.measure_text_width(r_lbl, FontRole::Ui10) + 10.0).clamp(32.0, 52.0);
            let rr = RectF::new(rx - rw, cy - 8.0, rw, 16.0);
            let (bg, fg) = match cur_rm {
                RichOutputMode::Rich => (
                    Rgba::new(0x8B, 0x5C, 0xF6, if th.spec.is_light { 34 } else { 52 }),
                    if th.spec.is_light {
                        Rgba::new(0x7C, 0x3A, 0xED, 255)
                    } else {
                        Rgba::new(0xA7, 0x8B, 0xFA, 255)
                    },
                ),
                RichOutputMode::Plain => (
                    Rgba::new(0x10, 0xB9, 0x81, if th.spec.is_light { 34 } else { 46 }),
                    if th.spec.is_light {
                        Rgba::new(0x05, 0x96, 0x69, 255)
                    } else {
                        Rgba::new(0x34, 0xD3, 0x99, 255)
                    },
                ),
            };
            c.fill_rounded(rr, 4.0, bg);
            c.draw_text(r_lbl, rr, FontRole::Ui10, fg, TextAlign::Center, true);
            st.push_hit(rr, UiAction::SetCardRichMode(item_id, next_rm), true);
            rx -= rw + 5.0;
        }
    }

    // Multi-select numbered badge or checkbox
    if let Some(order) = multi_pos {
        let bw = if order >= 10 { 20.0 } else { 16.0 };
        if lx + bw <= rx {
            let br = RectF::new(lx, cy - 8.0, bw, 16.0);
            c.fill_rounded(br, 4.0, th.accent);
            c.draw_text(
                &order.to_string(),
                br,
                FontRole::Mono10,
                Rgba::new(255, 255, 255, 255),
                TextAlign::Center,
                true,
            );
            st.push_hit(br, UiAction::ToggleCardMultiSelect(idx), true);
            lx += bw + 5.0;
        }
    } else if st.multi_select_mode && lx + 15.0 <= rx {
        let cb_r = RectF::new(lx, cy - 7.5, 15.0, 15.0);
        c.fill_rounded(cb_r, 3.5, th.input_bg);
        c.stroke_rounded(cb_r.inset(0.5), 3.5, 1.0, th.border);
        st.push_hit(cb_r, UiAction::ToggleCardMultiSelect(idx), true);
        lx += 19.0;
    }

    // Queue position badge (#1 / #2+)
    if let Some(&first_pos) = queue_positions.first() {
        let q_lbl = if queue_positions.len() > 1 {
            format!("#{first_pos}+")
        } else {
            format!("#{first_pos}")
        };
        let bw = (c.gfx.measure_text_width(&q_lbl, FontRole::Mono10) + 8.0).max(20.0);
        if lx + bw + 18.0 <= rx {
            let br = RectF::new(lx, cy - 8.0, bw, 16.0);
            if first_pos == 1 {
                c.fill_rounded(br, 4.0, th.accent);
                c.draw_text(
                    &q_lbl,
                    br,
                    FontRole::Mono10,
                    Rgba::new(255, 255, 255, 255),
                    TextAlign::Center,
                    true,
                );
            } else {
                c.fill_rounded(br, 4.0, th.accent_soft);
                c.stroke_rounded(br.inset(0.5), 3.5, 0.9, th.accent.with_alpha_override(95));
                c.draw_text(&q_lbl, br, FontRole::Mono10, th.accent, TextAlign::Center, true);
            }
            lx += bw + 5.0;
        }
    }

    // Leading media thumbnail / swatch / type badge (only if horizontal budget remains!)
    let local_img_path = file_meta
        .as_ref()
        .and_then(|fm| fm.first_image_entry())
        .map(|e| e.path.as_str());
    if item_is_image || local_img_path.is_some() {
        let thumb_w = 26.0;
        if lx + thumb_w + 14.0 <= rx {
            let thumb_h = (rect.h - 10.0).clamp(20.0, 26.0);
            let tr_r = RectF::new(lx, cy - thumb_h * 0.5, thumb_w, thumb_h);
            c.fill_rounded(tr_r, 4.5, th.input_bg);
            let img_path = if item_is_image {
                item_full_image_path.as_str()
            } else {
                local_img_path.unwrap_or("")
            };
            let _ = c.draw_image_fit(img_path, tr_r.inset(1.0), 96);
            c.stroke_rounded(tr_r.inset(0.5), 4.0, 0.9, th.border.with_alpha_override(135));
            lx += thumb_w + 6.0;
        }
    } else if let Some(swatch) = meta.color_swatch {
        if lx + 21.0 + 14.0 <= rx {
            let sw = RectF::new(lx, cy - 8.0, 16.0, 16.0);
            c.fill_rounded(sw, 4.5, swatch);
            c.stroke_rounded(sw.inset(0.5), 4.0, 1.0, th.border);
            lx += 21.0;
        }
    } else if let Some(ref fm) = file_meta {
        let box_s = 20.0;
        if lx + box_s + 14.0 <= rx {
            let br = RectF::new(lx, cy - box_s * 0.5, box_s, box_s);
            let (tbg, tfg, ik) = if fm.existing_count == 0 {
                (
                    Rgba::new(0xEF, 0x44, 0x44, 34),
                    th.danger,
                    if fm.first.is_dir { IconKind::Folder } else { IconKind::FileDoc },
                )
            } else if fm.first.is_dir {
                (
                    Rgba::new(0xF5, 0x9E, 0x0B, 38),
                    Rgba::new(0xF5, 0x9E, 0x0B, 255),
                    IconKind::Folder,
                )
            } else {
                (th.accent_soft, th.accent, IconKind::FileDoc)
            };
            c.fill_rounded(br, 5.0, tbg);
            draw_icon(c, ik, br.inset(3.5), tfg);
            lx += box_s + 6.0;
        }
    } else if is_masked {
        if lx + 22.0 + 14.0 <= rx {
            let br = RectF::new(lx, cy - 8.0, 17.0, 16.0);
            c.fill_rounded(br, 4.0, Rgba::new(0xF5, 0x9E, 0x0B, 34));
            draw_icon(c, IconKind::Eye, br.inset(2.5), Rgba::new(0xF5, 0x9E, 0x0B, 255));
            lx += 22.0;
        }
    } else if meta.extracted_url.is_some() {
        if lx + 22.0 + 14.0 <= rx {
            let br = RectF::new(lx, cy - 8.0, 17.0, 16.0);
            c.fill_rounded(br, 4.0, th.accent_soft);
            draw_icon(c, IconKind::Link, br.inset(2.5), th.accent);
            lx += 22.0;
        }
    } else if item_is_code || meta.is_json {
        if lx + 27.0 + 14.0 <= rx {
            let br = RectF::new(lx, cy - 8.0, 22.0, 16.0);
            c.fill_rounded(br, 4.0, th.code_bg);
            c.stroke_rounded(br.inset(0.5), 3.5, 0.9, th.border.with_alpha_override(130));
            c.draw_text(
                "</>",
                br,
                FontRole::Mono10,
                th.spec.code_key.with_alpha(255),
                TextAlign::Center,
                true,
            );
            lx += 27.0;
        }
    }

    // Optional compact Tag pill (only when leaving >= 36 DIP for center preview text!)
    if item_has_custom_tag && rect.w >= 260.0 {
        let icon_prefix = st
            .custom_tags
            .iter()
            .find(|t| t.tag_name == item_custom_tag)
            .map(|t| t.tag_icon.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or("#");
        let tag_disp = format!("{icon_prefix} {item_custom_tag}");
        let tw = (c.gfx.measure_text_width(&tag_disp, FontRole::Ui10) + 10.0).min(64.0);
        if lx + tw + 40.0 <= rx {
            let tr_r = RectF::new(lx, cy - 7.5, tw, 15.0);
            let (tbg, tbd, tfg) = tag_chip_colors(th.spec.is_light, false, false);
            c.fill_rounded(tr_r, 7.5, tbg);
            c.stroke_rounded(tr_r.inset(0.5), 7.0, 0.9, tbd);
            c.draw_text(
                &tag_disp,
                RectF::new(tr_r.x + 4.0, tr_r.y, (tr_r.w - 8.0).max(8.0), tr_r.h),
                FontRole::Ui10,
                tfg,
                TextAlign::Center,
                true,
            );
            lx += tw + 5.0;
        }
    }

    // Center single-line content area: Custom Name (prioritized) + inline preview (zero overlap!)
    let cw = (rx - lx).max(0.0);
    if cw < 8.0 {
        return;
    }
    let search_q = extract_highlight_keyword(&st.search_input.text);
    let hl_bg = th.accent.with_alpha_override(if th.spec.is_light { 58 } else { 84 });

    let (body_line, body_role, body_color): (std::borrow::Cow<'_, str>, FontRole, Rgba) =
        if item_is_image {
            if item_has_ocr_text {
                let ocr_1l: String = item_ocr_text.split_whitespace().collect::<Vec<_>>().join(" ");
                (std::borrow::Cow::Owned(ocr_1l), FontRole::Ui115, th.text_primary)
            } else if visual.custom_title.is_some() {
                (std::borrow::Cow::Borrowed(""), FontRole::Ui105, th.text_secondary)
            } else if !item_summary.trim().is_empty() {
                (std::borrow::Cow::Owned(item_summary), FontRole::Ui105, th.text_secondary)
            } else {
                (
                    std::borrow::Cow::Borrowed(tr(&lang, "CompactImageFallback")),
                    FontRole::Ui105,
                    th.text_secondary,
                )
            }
        } else if let Some(ref fm) = file_meta {
            let mut s = if fm.total_count > 1 {
                format!("{} (+{})", fm.first.name, fm.total_count - 1)
            } else {
                fm.first.name.clone()
            };
            if let Some(sz) = fm.total_size_bytes {
                s.push_str(" · ");
                s.push_str(&format_file_size(sz));
            }
            let col = if fm.existing_count == 0 {
                th.text_secondary
            } else {
                th.text_primary
            };
            (std::borrow::Cow::Owned(s), FontRole::Ui115, col)
        } else if is_masked {
            let masked_1l: String = sens
                .unwrap()
                .masked_text
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            (std::borrow::Cow::Owned(masked_1l), FontRole::Mono10, th.text_secondary)
        } else if let Some(sw) = meta.color_swatch {
            (
                std::borrow::Cow::Owned(format!(
                    "{}  RGB({}, {}, {})",
                    visual.color_label, sw.r, sw.g, sw.b
                )),
                FontRole::Mono11,
                th.text_primary,
            )
        } else {
            let role = if item_is_code || meta.is_json {
                FontRole::Mono11
            } else {
                FontRole::Ui115
            };
            let col = if meta.extracted_url.is_some() {
                th.accent
            } else {
                th.text_primary
            };
            (std::borrow::Cow::Borrowed(visual.single_line_snippet.as_str()), role, col)
        };

    if let Some(ref title) = visual.custom_title {
        if body_line.is_empty() || cw < 120.0 {
            c.draw_text_highlighted(
                title,
                &search_q,
                RectF::new(lx, rect.y, cw, rect.h),
                FontRole::Ui115Med,
                th.accent,
                hl_bg,
                TextAlign::Left,
                true,
            );
        } else {
            let max_tw = (cw * 0.62).max(64.0).min(cw);
            let title_w = (c.gfx.measure_text_width(title, FontRole::Ui115Med) + 4.0).min(max_tw);
            c.draw_text_highlighted(
                title,
                &search_q,
                RectF::new(lx, rect.y, title_w, rect.h),
                FontRole::Ui115Med,
                th.accent,
                hl_bg,
                TextAlign::Left,
                true,
            );
            let rem_x = lx + title_w + 4.0;
            let rem_w = rx - rem_x;
            if rem_w >= 26.0 {
                let sec = format!("· {body_line}");
                c.draw_text_highlighted(
                    &sec,
                    &search_q,
                    RectF::new(rem_x, rect.y, rem_w, rect.h),
                    FontRole::Ui105,
                    th.text_secondary,
                    hl_bg,
                    TextAlign::Left,
                    true,
                );
            }
        }
    } else {
        c.draw_text_highlighted(
            &body_line,
            &search_q,
            RectF::new(lx, rect.y, cw, rect.h),
            body_role,
            body_color,
            hl_bg,
            TextAlign::Left,
            true,
        );
    }
}

pub fn multi_select_bar_height(width: f32) -> f32 {
    if width >= 540.0 {
        34.0
    } else {
        62.0
    }
}

fn multi_sep_label<'a>(lang: &str, sep: &str) -> &'a str {
    match sep {
        " " => tr(lang, "MultiSepSpace"),
        "\t" => tr(lang, "MultiSepTab"),
        ", " => tr(lang, "MultiSepComma"),
        _ => tr(lang, "MultiSepNewline"),
    }
}

pub fn external_batch_bar_height(width: f32) -> f32 {
    if width >= 540.0 {
        32.0
    } else {
        58.0
    }
}

pub fn draw_external_batch_bar(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    rect: RectF,
    hover_pt: Option<(f32, f32)>,
) {
    let lang = st.lang().to_string();
    let auto_queue = st.settings_mgr.settings.external_batch_auto_queue();
    let count = if auto_queue {
        st.paste_queue.len()
    } else {
        st.external_batch_items.len()
    };
    let emerald = Rgba::new(0x10, 0xB9, 0x81, 255);
    c.fill_rounded(rect, 8.0, Rgba::new(0x10, 0xB9, 0x81, 28));
    c.stroke_rounded(rect.inset(0.5), 8.0, 1.0, Rgba::new(0x10, 0xB9, 0x81, 125));

    let mode_lbl = if auto_queue {
        tr(&lang, "ExtBatchModeQueue")
    } else {
        tr(&lang, "ExtBatchModeMerge")
    };
    let sep_lbl = multi_sep_label(&lang, &st.settings_mgr.settings.multi_copy_separator);
    let title = tr_fmt1(&lang, "ExtBatchTitle", count);

    if rect.w >= 540.0 {
        let bh = 22.0;
        let by = rect.y + (rect.h - bh) * 0.5;
        let gap = 4.0;
        c.fill_circle(rect.x + 12.0, rect.y + rect.h * 0.5, 4.0, emerald);
        c.draw_text(
            &title,
            RectF::new(rect.x + 22.0, rect.y, 118.0, rect.h),
            FontRole::Ui115Med,
            emerald,
            TextAlign::Left,
            true,
        );
        let mode_w = (c.gfx.measure_text_width(mode_lbl, FontRole::Ui10) + 14.0).clamp(56.0, 82.0);
        let mode_r = RectF::new(rect.x + 142.0, by, mode_w, bh);
        draw_pill_btn(
            c,
            st,
            th,
            mode_r,
            mode_lbl,
            auto_queue,
            false,
            false,
            hover_pt.map(|(x, y)| mode_r.contains(x, y)).unwrap_or(false),
            UiAction::ExternalBatchToggleMode,
        );
        if !auto_queue {
            let sep_w = (c.gfx.measure_text_width(sep_lbl, FontRole::Ui10) + 12.0).clamp(36.0, 56.0);
            let sep_r = RectF::new(mode_r.x + mode_r.w + gap, by, sep_w, bh);
            draw_pill_btn(
                c,
                st,
                th,
                sep_r,
                sep_lbl,
                false,
                false,
                false,
                hover_pt.map(|(x, y)| sep_r.contains(x, y)).unwrap_or(false),
                UiAction::CycleMultiCopySeparator,
            );
        }

        let stop_w = 50.0;
        let undo_w = 48.0;
        let act_w = if auto_queue { 62.0 } else { 72.0 };
        let stop_r = RectF::new(rect.x + rect.w - 6.0 - stop_w, by, stop_w, bh);
        let undo_r = RectF::new(stop_r.x - gap - undo_w, by, undo_w, bh);
        let act_r = RectF::new(undo_r.x - gap - act_w, by, act_w, bh);

        if auto_queue {
            draw_pill_btn(
                c,
                st,
                th,
                act_r,
                tr(&lang, "QueuePasteNext"),
                false,
                count > 0,
                false,
                hover_pt.map(|(x, y)| act_r.contains(x, y)).unwrap_or(false),
                UiAction::PasteNextQueue,
            );
        } else {
            draw_pill_btn(
                c,
                st,
                th,
                act_r,
                tr(&lang, "MultiCopyMerged"),
                false,
                count > 0,
                false,
                hover_pt.map(|(x, y)| act_r.contains(x, y)).unwrap_or(false),
                UiAction::ExternalBatchCopyMerged,
            );
            let q_w = 48.0;
            let q_r = RectF::new(act_r.x - gap - q_w, by, q_w, bh);
            draw_pill_btn(
                c,
                st,
                th,
                q_r,
                tr(&lang, "MultiQueueBtn"),
                false,
                false,
                false,
                hover_pt.map(|(x, y)| q_r.contains(x, y)).unwrap_or(false),
                UiAction::ExternalBatchQueue,
            );
        }
        draw_pill_btn(
            c,
            st,
            th,
            undo_r,
            tr(&lang, "ExtBatchUndoBtn"),
            false,
            false,
            false,
            hover_pt.map(|(x, y)| undo_r.contains(x, y)).unwrap_or(false),
            UiAction::ExternalBatchUndoLast,
        );
        draw_pill_btn(
            c,
            st,
            th,
            stop_r,
            tr(&lang, "ExtBatchStopBtn"),
            false,
            false,
            false,
            hover_pt.map(|(x, y)| stop_r.contains(x, y)).unwrap_or(false),
            UiAction::ExternalBatchStop,
        );
    } else {
        // Compact 2-row layout for narrow Sidebar / Cursor panel
        let bh = 22.0;
        let r1_y = rect.y + 4.0;
        let gap = 4.0;
        c.fill_circle(rect.x + 11.0, r1_y + bh * 0.5, 4.0, emerald);
        let stop_w = 42.0;
        let mode_w = (c.gfx.measure_text_width(mode_lbl, FontRole::Ui10) + 12.0).clamp(52.0, 78.0);
        let stop_r = RectF::new(rect.x + rect.w - 6.0 - stop_w, r1_y, stop_w, bh);
        let mode_r = RectF::new(stop_r.x - gap - mode_w, r1_y, mode_w, bh);
        c.draw_text(
            &title,
            RectF::new(
                rect.x + 20.0,
                r1_y,
                (mode_r.x - rect.x - 24.0).max(36.0),
                bh,
            ),
            FontRole::Ui115Med,
            emerald,
            TextAlign::Left,
            true,
        );
        draw_pill_btn(
            c,
            st,
            th,
            mode_r,
            mode_lbl,
            auto_queue,
            false,
            false,
            hover_pt.map(|(x, y)| mode_r.contains(x, y)).unwrap_or(false),
            UiAction::ExternalBatchToggleMode,
        );
        draw_pill_btn(
            c,
            st,
            th,
            stop_r,
            tr(&lang, "ExtBatchStopBtn"),
            false,
            false,
            false,
            hover_pt.map(|(x, y)| stop_r.contains(x, y)).unwrap_or(false),
            UiAction::ExternalBatchStop,
        );

        let r2_y = rect.y + 31.0;
        let iw = rect.w - 12.0;
        if auto_queue {
            let w_paste = ((iw - gap) * 0.60).round();
            let w_undo = (iw - gap - w_paste).max(40.0);
            let p_r = RectF::new(rect.x + 6.0, r2_y, w_paste, bh);
            let u_r = RectF::new(p_r.x + w_paste + gap, r2_y, w_undo, bh);
            draw_pill_btn(
                c,
                st,
                th,
                p_r,
                tr(&lang, "QueuePasteNext"),
                false,
                count > 0,
                false,
                hover_pt.map(|(x, y)| p_r.contains(x, y)).unwrap_or(false),
                UiAction::PasteNextQueue,
            );
            draw_pill_btn(
                c,
                st,
                th,
                u_r,
                tr(&lang, "ExtBatchUndoBtn"),
                false,
                false,
                false,
                hover_pt.map(|(x, y)| u_r.contains(x, y)).unwrap_or(false),
                UiAction::ExternalBatchUndoLast,
            );
        } else {
            let w_sep = 40.0;
            let w_undo = 42.0;
            let w_q = 44.0;
            let w_copy = (iw - w_sep - w_undo - w_q - gap * 3.0).max(52.0);
            let sep_r = RectF::new(rect.x + 6.0, r2_y, w_sep, bh);
            let copy_r = RectF::new(sep_r.x + w_sep + gap, r2_y, w_copy, bh);
            let q_r = RectF::new(copy_r.x + w_copy + gap, r2_y, w_q, bh);
            let u_r = RectF::new(q_r.x + w_q + gap, r2_y, w_undo, bh);
            draw_pill_btn(
                c,
                st,
                th,
                sep_r,
                sep_lbl,
                false,
                false,
                false,
                hover_pt.map(|(x, y)| sep_r.contains(x, y)).unwrap_or(false),
                UiAction::CycleMultiCopySeparator,
            );
            draw_pill_btn(
                c,
                st,
                th,
                copy_r,
                tr(&lang, "MultiCopyMerged"),
                false,
                count > 0,
                false,
                hover_pt.map(|(x, y)| copy_r.contains(x, y)).unwrap_or(false),
                UiAction::ExternalBatchCopyMerged,
            );
            draw_pill_btn(
                c,
                st,
                th,
                q_r,
                tr(&lang, "MultiQueueBtn"),
                false,
                false,
                false,
                hover_pt.map(|(x, y)| q_r.contains(x, y)).unwrap_or(false),
                UiAction::ExternalBatchQueue,
            );
            draw_pill_btn(
                c,
                st,
                th,
                u_r,
                tr(&lang, "ExtBatchUndoBtn"),
                false,
                false,
                false,
                hover_pt.map(|(x, y)| u_r.contains(x, y)).unwrap_or(false),
                UiAction::ExternalBatchUndoLast,
            );
        }
    }
}

pub fn paste_queue_bar_height(st: &AppState, _width: f32) -> f32 {
    if st.paste_queue.is_empty() {
        return if st.paste_queue.can_step_back() {
            30.0
        } else {
            0.0
        };
    }
    let base = 58.0;
    if st.queue_expanded {
        let total = st.paste_queue.len();
        let rows = total.min(6) as f32;
        let pager = if total > 6 { 24.0 } else { 0.0 };
        base + rows * 24.0 + pager + 6.0
    } else {
        base
    }
}

pub fn draw_paste_queue_bar(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    rect: RectF,
    hover_pt: Option<(f32, f32)>,
) {
    let lang = st.lang().to_string();
    if st.paste_queue.is_empty() {
        if !st.paste_queue.can_step_back() {
            return;
        }
        // Slim 1-row recovery strip after pasting the final item so misfires can still step back!
        c.fill_rounded(rect, 8.0, th.accent_soft);
        c.stroke_rounded(rect.inset(0.5), 8.0, 1.0, th.accent.with_alpha_override(90));
        let bh = 22.0;
        let by = rect.y + (rect.h - bh) * 0.5;
        let cls_r = RectF::new(rect.x + rect.w - 28.0, by, 22.0, bh);
        let back_lbl = tr(&lang, "QueueStepBackBtn");
        let back_w = (c.gfx.measure_text_width(back_lbl, FontRole::Ui10) + 16.0).clamp(84.0, 140.0);
        let back_r = RectF::new(cls_r.x - 4.0 - back_w, by, back_w, bh);
        c.draw_text(
            tr(&lang, "QueueFinishedHint"),
            RectF::new(rect.x + 10.0, rect.y, (back_r.x - rect.x - 14.0).max(40.0), rect.h),
            FontRole::Ui115Med,
            th.accent,
            TextAlign::Left,
            true,
        );
        draw_pill_btn(
            c,
            st,
            th,
            back_r,
            back_lbl,
            false,
            true,
            false,
            hover_pt.map(|(x, y)| back_r.contains(x, y)).unwrap_or(false),
            UiAction::StepBackQueue,
        );
        draw_pill_btn(
            c,
            st,
            th,
            cls_r,
            "×",
            false,
            false,
            false,
            hover_pt.map(|(x, y)| cls_r.contains(x, y)).unwrap_or(false),
            UiAction::DismissStepBackBanner,
        );
        return;
    }
    let count = st.paste_queue.len();
    let is_rev = st.paste_queue.reverse();
    let is_loop = st.paste_queue.loop_mode();
    let mask_sens = st.settings_mgr.settings.auto_mask_sensitive_data;
    let use_enter = st.settings_mgr.settings.queue_batch_uses_enter();
    let expanded = st.queue_expanded;

    c.fill_rounded(rect, 8.0, th.accent_soft);
    c.stroke_rounded(rect.inset(0.5), 8.0, 1.0, th.accent.with_alpha_override(105));

    let gap = 4.0;
    let bh = 22.0;

    // Row 1: Expand toggle + Queue count + live next-item preview + Order toggle + Loop toggle
    let r1_y = rect.y + 4.0;
    let loop_lbl = if is_loop {
        tr(&lang, "QueueLoopOn")
    } else {
        tr(&lang, "QueueLoopOff")
    };
    let ord_lbl = if is_rev {
        tr(&lang, "QueueOrderLifo")
    } else {
        tr(&lang, "QueueOrderFifo")
    };
    let loop_w = (c.gfx.measure_text_width(loop_lbl, FontRole::Ui10) + 12.0).clamp(38.0, 56.0);
    let ord_w = (c.gfx.measure_text_width(ord_lbl, FontRole::Ui10) + 12.0).clamp(38.0, 56.0);
    let loop_r = RectF::new(rect.x + rect.w - 6.0 - loop_w, r1_y, loop_w, bh);
    let ord_r = RectF::new(loop_r.x - gap - ord_w, r1_y, ord_w, bh);
    let save_grp_r = if count >= 2 {
        Some(RectF::new(ord_r.x - gap - bh, r1_y, bh, bh))
    } else {
        None
    };
    let right_limit_x = save_grp_r.map(|r| r.x).unwrap_or(ord_r.x);

    let caret_ch = if expanded { "▾" } else { "▸" };
    let hdr_lbl = format!("{caret_ch} {}", tr_fmt1(&lang, "QueueCount", count));
    let hdr_w = (c.gfx.measure_text_width(&hdr_lbl, FontRole::Ui115Med) + 10.0).clamp(62.0, 96.0);
    let hdr_r = RectF::new(rect.x + 6.0, r1_y, hdr_w, bh);
    let hdr_hov = hover_pt.map(|(x, y)| hdr_r.contains(x, y)).unwrap_or(false);
    if hdr_hov {
        c.fill_rounded(hdr_r, 5.0, th.accent.with_alpha_override(28));
    }
    st.push_hit(hdr_r, UiAction::ToggleQueueExpanded, true);
    c.draw_text(
        &hdr_lbl,
        RectF::new(hdr_r.x + 4.0, hdr_r.y, hdr_r.w - 4.0, hdr_r.h),
        FontRole::Ui115Med,
        th.accent,
        TextAlign::Left,
        true,
    );

    // Live next-item preview right beside header!
    let prev_x = hdr_r.x + hdr_r.w + 4.0;
    let prev_w = (right_limit_x - prev_x - 6.0).max(0.0);
    if prev_w > 34.0 {
        if let Some(next_it) = st.paste_queue.peek_next() {
            let max_c = ((prev_w / 7.0) as usize).clamp(8, 36);
            let snip = format_queue_preview(next_it, mask_sens, max_c);
            let prev_txt = tr_fmt1(&lang, "QueueNextPrefix", &snip);
            c.draw_text(
                &prev_txt,
                RectF::new(prev_x, r1_y, prev_w, bh),
                FontRole::Ui10,
                th.text_secondary,
                TextAlign::Left,
                true,
            );
        }
    }

    if let Some(sgr) = save_grp_r {
        draw_icon_btn(
            c,
            st,
            th,
            sgr,
            IconKind::Star,
            false,
            false,
            hover_pt.map(|(x, y)| sgr.contains(x, y)).unwrap_or(false),
            UiAction::SaveQueueAsSnippetGroup,
        );
    }
    draw_pill_btn(
        c,
        st,
        th,
        ord_r,
        ord_lbl,
        is_rev,
        false,
        false,
        hover_pt.map(|(x, y)| ord_r.contains(x, y)).unwrap_or(false),
        UiAction::ToggleQueueOrder,
    );
    draw_pill_btn(
        c,
        st,
        th,
        loop_r,
        loop_lbl,
        is_loop,
        false,
        false,
        hover_pt.map(|(x, y)| loop_r.contains(x, y)).unwrap_or(false),
        UiAction::ToggleQueueLoop,
    );

    // Row 2: Action buttons — Paste Next | StepBack/Undo | Skip | Auto-Fill All (Tab/Enter) | Sep | Clear
    let can_back = st.paste_queue.can_step_back();
    let r2_y = rect.y + 31.0;
    let iw = (rect.w - 12.0).max(120.0);
    let ultra_narrow = iw < 210.0;
    let compact_bar = iw < 260.0;
    let r2_gap = if ultra_narrow {
        2.0
    } else if compact_bar {
        2.5
    } else {
        gap
    };
    let (w_next, w_back, w_skip, w_all, w_sep, w_clear) = if ultra_narrow {
        // Proportionally share tight 140-209 DIP width (e.g. 300px Minimal @ 140% scale) with zero right-edge overflow!
        let avail = (iw - r2_gap * 5.0).max(108.0);
        let w_sep = (avail * 0.12).round().clamp(16.0, 22.0);
        let w_clr = (avail * 0.145).round().clamp(20.0, 32.0);
        let w_bk = (avail * 0.145).round().clamp(20.0, 32.0);
        let w_sk = (avail * 0.145).round().clamp(20.0, 32.0);
        let w_al = (avail * 0.155).round().clamp(20.0, 36.0);
        let w_nx = (avail - w_sep - w_clr - w_bk - w_sk - w_al).max(24.0);
        (w_nx, w_bk, w_sk, w_al, w_sep, w_clr)
    } else {
        let w_clear = if compact_bar { 35.0 } else { 38.0 };
        let w_back = if compact_bar { 35.0 } else { 38.0 };
        let w_sep = if compact_bar { 22.0 } else { 28.0 };
        let w_skip = if compact_bar { 35.0 } else { 38.0 };
        let fixed_w = w_clear + w_back + w_sep + w_skip + r2_gap * 5.0;
        let rem = (iw - fixed_w).max(60.0);
        let w_next = if compact_bar {
            (rem * 0.52).round().max(32.0)
        } else {
            (rem * 0.48).round().max(30.0)
        };
        let w_all = (rem - w_next).max(30.0);
        (w_next, w_back, w_skip, w_all, w_sep, w_clear)
    };

    let next_r = RectF::new(rect.x + 6.0, r2_y, w_next, bh);
    let back_r = RectF::new(next_r.x + w_next + r2_gap, r2_y, w_back, bh);
    let skip_r = RectF::new(back_r.x + w_back + r2_gap, r2_y, w_skip, bh);
    let all_r = RectF::new(skip_r.x + w_skip + r2_gap, r2_y, w_all, bh);
    let sep_r = RectF::new(all_r.x + w_all + r2_gap, r2_y, w_sep, bh);
    let clr_r = RectF::new(sep_r.x + w_sep + r2_gap, r2_y, w_clear, bh);

    let next_lbl = if ultra_narrow && w_next < 44.0 {
        if lang == "en-US" { "Next" } else { "粘贴" }
    } else {
        tr(&lang, "QueuePasteNext")
    };
    draw_pill_btn(
        c,
        st,
        th,
        next_r,
        next_lbl,
        false,
        true,
        false,
        hover_pt.map(|(x, y)| next_r.contains(x, y)).unwrap_or(false),
        UiAction::PasteNextQueue,
    );
    let back_lbl = if ultra_narrow && w_back < 32.0 {
        if lang == "en-US" { "Bk" } else { "退" }
    } else if can_back {
        tr(&lang, "QueueStepBack")
    } else {
        tr(&lang, "QueueUndo")
    };
    draw_pill_btn(
        c,
        st,
        th,
        back_r,
        back_lbl,
        false,
        false,
        false,
        hover_pt.map(|(x, y)| back_r.contains(x, y)).unwrap_or(false),
        if can_back {
            UiAction::StepBackQueue
        } else {
            UiAction::UndoLastQueue
        },
    );
    let skip_lbl = if ultra_narrow && w_skip < 32.0 {
        if lang == "en-US" { "Sk" } else { "跳" }
    } else {
        tr(&lang, "QueueSkip")
    };
    draw_pill_btn(
        c,
        st,
        th,
        skip_r,
        skip_lbl,
        false,
        false,
        false,
        hover_pt.map(|(x, y)| skip_r.contains(x, y)).unwrap_or(false),
        UiAction::SkipNextQueue,
    );
    let all_lbl = if ultra_narrow && w_all < 34.0 {
        if lang == "en-US" { "All" } else { "连" }
    } else if compact_bar && w_all < 58.0 {
        if lang == "en-US" { "All" } else { "连贴" }
    } else if use_enter {
        tr(&lang, "QueuePasteAllEnter")
    } else {
        tr(&lang, "QueuePasteAllTab")
    };
    draw_pill_btn(
        c,
        st,
        th,
        all_r,
        all_lbl,
        false,
        false,
        false,
        hover_pt.map(|(x, y)| all_r.contains(x, y)).unwrap_or(false),
        UiAction::PasteAllQueue,
    );
    draw_pill_btn(
        c,
        st,
        th,
        sep_r,
        if use_enter { "↵" } else { "⇥" },
        false,
        false,
        false,
        hover_pt.map(|(x, y)| sep_r.contains(x, y)).unwrap_or(false),
        UiAction::ToggleQueueBatchSep,
    );
    let clr_lbl = if ultra_narrow && w_clear < 32.0 {
        if lang == "en-US" { "×" } else { "清" }
    } else {
        tr(&lang, "QueueClear")
    };
    draw_pill_btn(
        c,
        st,
        th,
        clr_r,
        clr_lbl,
        false,
        false,
        true,
        hover_pt.map(|(x, y)| clr_r.contains(x, y)).unwrap_or(false),
        UiAction::ClearQueue,
    );

    // Optional Expanded Inline Mini Queue Drawer (paginated 6/page + click row to jump-paste + ↑/↓/×)
    if expanded {
        let order = st.paste_queue.display_order_raw_indices();
        let total_slots = order.len();
        let page_size = 6usize;
        let max_off = total_slots.saturating_sub(page_size);
        let offset = st.queue_drawer_offset.min(max_off);
        st.queue_drawer_offset = offset;
        let end = (offset + page_size).min(total_slots);

        let mut ry = rect.y + 58.0;
        let sep_line_y = ry - 2.0;
        c.fill_rect(
            RectF::new(rect.x + 8.0, sep_line_y, rect.w - 16.0, 1.0),
            th.accent.with_alpha_override(55),
        );
        for disp_i in offset..end {
            let raw_i = order[disp_i];
            let row_r = RectF::new(rect.x + 6.0, ry + 1.0, rect.w - 12.0, 22.0);
            let del_r = RectF::new(row_r.x + row_r.w - 20.0, row_r.y + 2.0, 18.0, 18.0);
            let dn_r = RectF::new(del_r.x - 20.0, row_r.y + 2.0, 18.0, 18.0);
            let up_r = RectF::new(dn_r.x - 20.0, row_r.y + 2.0, 18.0, 18.0);
            let jump_r = RectF::new(row_r.x, row_r.y, (up_r.x - row_r.x - 2.0).max(36.0), row_r.h);
            let row_hov = hover_pt.map(|(x, y)| jump_r.contains(x, y)).unwrap_or(false);

            if disp_i == 0 {
                c.fill_rounded(row_r, 5.0, th.accent.with_alpha_override(if row_hov { 42 } else { 26 }));
            } else if row_hov {
                c.fill_rounded(row_r, 5.0, th.accent.with_alpha_override(20));
            }
            st.push_hit(jump_r, UiAction::QueueJumpPasteSlot(disp_i), true);

            let num_lbl = format!("#{}", disp_i + 1);
            let num_r = RectF::new(row_r.x + 3.0, row_r.y + 3.0, 24.0, 16.0);
            if disp_i == 0 {
                c.fill_rounded(num_r, 4.0, th.accent);
                c.draw_text(
                    &num_lbl,
                    num_r,
                    FontRole::Mono10,
                    Rgba::new(255, 255, 255, 255),
                    TextAlign::Center,
                    true,
                );
            } else {
                c.draw_text(&num_lbl, num_r, FontRole::Mono10, th.accent, TextAlign::Center, true);
            }

            if let Some(item) = st.paste_queue.items().get(raw_i) {
                let text_w = (up_r.x - (num_r.x + num_r.w + 6.0)).max(24.0);
                let preview = format_queue_preview(item, mask_sens, ((text_w / 6.8) as usize).clamp(8, 48));
                c.draw_text(
                    &preview,
                    RectF::new(num_r.x + num_r.w + 4.0, row_r.y, text_w, row_r.h),
                    FontRole::Ui10,
                    if disp_i == 0 || row_hov { th.text_primary } else { th.text_secondary },
                    TextAlign::Left,
                    true,
                );
            }

            if disp_i > 0 {
                draw_pill_btn(
                    c,
                    st,
                    th,
                    up_r,
                    "↑",
                    false,
                    false,
                    false,
                    hover_pt.map(|(x, y)| up_r.contains(x, y)).unwrap_or(false),
                    UiAction::QueueMoveSlot(disp_i, -1),
                );
            }
            if disp_i + 1 < total_slots {
                draw_pill_btn(
                    c,
                    st,
                    th,
                    dn_r,
                    "↓",
                    false,
                    false,
                    false,
                    hover_pt.map(|(x, y)| dn_r.contains(x, y)).unwrap_or(false),
                    UiAction::QueueMoveSlot(disp_i, 1),
                );
            }
            draw_pill_btn(
                c,
                st,
                th,
                del_r,
                "×",
                false,
                false,
                true,
                hover_pt.map(|(x, y)| del_r.contains(x, y)).unwrap_or(false),
                UiAction::QueueRemoveSlot(disp_i),
            );
            ry += 24.0;
        }

        if total_slots > page_size {
            let pg_y = ry + 2.0;
            let prev_r = RectF::new(rect.x + 8.0, pg_y, 26.0, 20.0);
            let next_pg_r = RectF::new(rect.x + rect.w - 34.0, pg_y, 26.0, 20.0);
            if offset > 0 {
                draw_pill_btn(
                    c,
                    st,
                    th,
                    prev_r,
                    "◀",
                    false,
                    false,
                    false,
                    hover_pt.map(|(x, y)| prev_r.contains(x, y)).unwrap_or(false),
                    UiAction::QueueDrawerPage(-1),
                );
            }
            let remaining_after = total_slots.saturating_sub(end);
            let pg_lbl = if remaining_after > 0 {
                format!(
                    "{}–{} / {} · {}",
                    offset + 1,
                    end,
                    total_slots,
                    tr_fmt1(&lang, "QueueDrawerMore", remaining_after)
                )
            } else {
                format!("{}–{} / {}", offset + 1, end, total_slots)
            };
            c.draw_text(
                &pg_lbl,
                RectF::new(prev_r.x + 30.0, pg_y, (next_pg_r.x - prev_r.x - 34.0).max(40.0), 20.0),
                FontRole::Ui10,
                th.text_secondary,
                TextAlign::Center,
                true,
            );
            if end < total_slots {
                draw_pill_btn(
                    c,
                    st,
                    th,
                    next_pg_r,
                    "▶",
                    false,
                    false,
                    false,
                    hover_pt.map(|(x, y)| next_pg_r.contains(x, y)).unwrap_or(false),
                    UiAction::QueueDrawerPage(1),
                );
            }
        }
    }
}

pub fn draw_multi_select_bar(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    rect: RectF,
    hover_pt: Option<(f32, f32)>,
) {
    let lang = st.lang().to_string();
    let count = st.selected_card_ids.len();
    let all_selected = st.are_all_visible_cards_selected();
    let sel_all_lbl = tr(
        &lang,
        if all_selected {
            "MultiUnselectAllBtn"
        } else {
            "MultiSelectAllBtn"
        },
    );
    let sep_lbl = multi_sep_label(&lang, &st.settings_mgr.settings.multi_copy_separator);
    let count_lbl = tr_fmt1(&lang, "MultiSelectedCount", count);

    c.fill_rounded(rect, 8.0, th.accent_soft);
    c.stroke_rounded(rect.inset(0.5), 8.0, 1.0, th.accent.with_alpha_override(105));

    if rect.w >= 540.0 {
        // Wide single-row layout (Centered / Cursor Wide mode)
        let bh = 22.0;
        let by = rect.y + (rect.h - bh) * 0.5;
        c.draw_text(
            &count_lbl,
            RectF::new(rect.x + 10.0, rect.y, 86.0, rect.h),
            FontRole::Ui115Med,
            th.accent,
            TextAlign::Left,
            true,
        );
        let sel_all_w =
            (c.gfx.measure_text_width(sel_all_lbl, FontRole::Ui10) + 14.0).clamp(44.0, 62.0);
        let sel_all_r = RectF::new(rect.x + 98.0, by, sel_all_w, bh);
        draw_pill_btn(
            c,
            st,
            th,
            sel_all_r,
            sel_all_lbl,
            all_selected,
            false,
            false,
            hover_pt.map(|(x, y)| sel_all_r.contains(x, y)).unwrap_or(false),
            UiAction::MultiToggleSelectAll,
        );
        let sep_r = RectF::new(sel_all_r.x + sel_all_r.w + 5.0, by, 50.0, bh);
        draw_pill_btn(
            c,
            st,
            th,
            sep_r,
            sep_lbl,
            false,
            false,
            false,
            hover_pt.map(|(x, y)| sep_r.contains(x, y)).unwrap_or(false),
            UiAction::CycleMultiCopySeparator,
        );

        let gap = 5.0;
        let cls_r = RectF::new(rect.x + rect.w - 6.0 - 22.0, by, 22.0, bh);
        let del_r = RectF::new(cls_r.x - gap - 48.0, by, 48.0, bh);
        let q_r = RectF::new(del_r.x - gap - 52.0, by, 52.0, bh);
        let paste_r = RectF::new(q_r.x - gap - 74.0, by, 74.0, bh);
        let copy_r = RectF::new(paste_r.x - gap - 74.0, by, 74.0, bh);

        draw_pill_btn(
            c,
            st,
            th,
            copy_r,
            tr(&lang, "MultiCopyMerged"),
            false,
            count > 0,
            false,
            hover_pt.map(|(x, y)| copy_r.contains(x, y)).unwrap_or(false),
            UiAction::MultiCopyMerged,
        );
        draw_pill_btn(
            c,
            st,
            th,
            paste_r,
            tr(&lang, "MultiPasteMerged"),
            false,
            false,
            false,
            hover_pt.map(|(x, y)| paste_r.contains(x, y)).unwrap_or(false),
            UiAction::MultiPasteMerged,
        );
        draw_pill_btn(
            c,
            st,
            th,
            q_r,
            tr(&lang, "MultiQueueBtn"),
            false,
            false,
            false,
            hover_pt.map(|(x, y)| q_r.contains(x, y)).unwrap_or(false),
            UiAction::MultiAddToQueue,
        );
        draw_pill_btn(
            c,
            st,
            th,
            del_r,
            tr(&lang, "MultiDeleteBtn"),
            false,
            false,
            true,
            hover_pt.map(|(x, y)| del_r.contains(x, y)).unwrap_or(false),
            UiAction::MultiDeleteSelected,
        );
        draw_icon_btn(
            c,
            st,
            th,
            cls_r,
            IconKind::Close,
            false,
            false,
            hover_pt.map(|(x, y)| cls_r.contains(x, y)).unwrap_or(false),
            UiAction::ClearMultiSelect,
        );
    } else {
        // Compact 2-row layout (Sidebar / Cursor Compact / Minimal narrow scaled mode, zero clipping)
        let row1_y = rect.y + 5.0;
        let row1_h = 22.0;
        let cls_r = RectF::new(rect.x + rect.w - 6.0 - 22.0, row1_y, 22.0, row1_h);
        let sep_w = 46.0_f32.min((rect.w * 0.24).max(34.0));
        let sep_r = RectF::new(cls_r.x - 4.0 - sep_w, row1_y, sep_w, row1_h);
        let sel_all_w = (c.gfx.measure_text_width(sel_all_lbl, FontRole::Ui10) + 12.0)
            .clamp(38.0, 56.0)
            .min((sep_r.x - rect.x - 10.0).max(34.0));
        let sel_all_r = RectF::new((sep_r.x - 4.0 - sel_all_w).max(rect.x + 6.0), row1_y, sel_all_w, row1_h);
        let count_avail = (sel_all_r.x - rect.x - 14.0).max(0.0);
        if count_avail >= 26.0 {
            c.draw_text(
                &count_lbl,
                RectF::new(rect.x + 10.0, row1_y, count_avail, row1_h),
                FontRole::Ui115Med,
                th.accent,
                TextAlign::Left,
                true,
            );
        }
        draw_pill_btn(
            c,
            st,
            th,
            sel_all_r,
            sel_all_lbl,
            all_selected,
            false,
            false,
            hover_pt.map(|(x, y)| sel_all_r.contains(x, y)).unwrap_or(false),
            UiAction::MultiToggleSelectAll,
        );
        draw_pill_btn(
            c,
            st,
            th,
            sep_r,
            sep_lbl,
            false,
            false,
            false,
            hover_pt.map(|(x, y)| sep_r.contains(x, y)).unwrap_or(false),
            UiAction::CycleMultiCopySeparator,
        );
        draw_icon_btn(
            c,
            st,
            th,
            cls_r,
            IconKind::Close,
            false,
            false,
            hover_pt.map(|(x, y)| cls_r.contains(x, y)).unwrap_or(false),
            UiAction::ClearMultiSelect,
        );

        // Row 2: 4 proportional action buttons strictly bounded inside rect.w
        let row2_y = rect.y + 32.0;
        let row2_h = 24.0;
        let pad = 6.0;
        let gap = 4.0;
        let iw = (rect.w - pad * 2.0 - gap * 3.0).max(64.0);
        let w_copy = (iw * 0.30).floor().max(16.0);
        let w_paste = (iw * 0.30).floor().max(16.0);
        let w_queue = (iw * 0.20).floor().max(16.0);
        let w_del = (iw - w_copy - w_paste - w_queue).max(16.0);

        let r_copy = RectF::new(rect.x + pad, row2_y, w_copy, row2_h);
        let r_paste = RectF::new(r_copy.x + w_copy + gap, row2_y, w_paste, row2_h);
        let r_queue = RectF::new(r_paste.x + w_paste + gap, row2_y, w_queue, row2_h);
        let r_del = RectF::new(r_queue.x + w_queue + gap, row2_y, w_del, row2_h);

        draw_pill_btn(
            c,
            st,
            th,
            r_copy,
            tr(&lang, "MultiCopyMerged"),
            false,
            count > 0,
            false,
            hover_pt.map(|(x, y)| r_copy.contains(x, y)).unwrap_or(false),
            UiAction::MultiCopyMerged,
        );
        draw_pill_btn(
            c,
            st,
            th,
            r_paste,
            tr(&lang, "MultiPasteMerged"),
            false,
            false,
            false,
            hover_pt.map(|(x, y)| r_paste.contains(x, y)).unwrap_or(false),
            UiAction::MultiPasteMerged,
        );
        draw_pill_btn(
            c,
            st,
            th,
            r_queue,
            tr(&lang, "MultiQueueBtn"),
            false,
            false,
            false,
            hover_pt.map(|(x, y)| r_queue.contains(x, y)).unwrap_or(false),
            UiAction::MultiAddToQueue,
        );
        draw_pill_btn(
            c,
            st,
            th,
            r_del,
            tr(&lang, "MultiDeleteBtn"),
            false,
            false,
            true,
            hover_pt.map(|(x, y)| r_del.contains(x, y)).unwrap_or(false),
            UiAction::MultiDeleteSelected,
        );
    }
}

/// Computes interactive scrollbar geometry: `(hit_rect, track_pill_rect, thumb_idle_rect, thumb_active_rect)`.
/// When `reserve_right_resize_edge` is true (Left-docked Sidebar, Cursor Follow, Centered),
/// the scrollbar is cleanly inset from the outermost 3.5 DIP window resize border while staying
/// clear of card content (`pad >= 12 DIP`), eliminating resize-vs-scroll overlap.
pub fn compute_scrollbar_layout(
    track: RectF,
    scroll_y: f32,
    max_scroll: f32,
    reserve_right_resize_edge: bool,
) -> Option<(RectF, RectF, RectF, RectF)> {
    if max_scroll <= 1.0 || track.h < 24.0 {
        return None;
    }
    let total_h = track.h + max_scroll;
    let max_thumb = (track.h * 0.75).max(12.0);
    let min_thumb = 28.0_f32.min(max_thumb);
    let thumb_h = ((track.h / total_h) * track.h).clamp(min_thumb, max_thumb);
    let travel = (track.h - thumb_h).max(1.0);
    let ratio = (scroll_y / max_scroll).clamp(0.0, 1.0);
    let ty = track.y + travel * ratio;
    let right = track.x + track.w;
    let track_pill_h = (track.h - 2.0).max(1.0);

    if reserve_right_resize_edge {
        let hit_rect = RectF::new(right - 12.0, track.y, 8.5, track.h);
        let track_pill = RectF::new(right - 11.0, track.y + 1.0, 7.5, track_pill_h);
        let thumb_idle = RectF::new(right - 8.5, ty, 4.0, thumb_h);
        let thumb_active = RectF::new(right - 10.0, ty, 6.0, thumb_h);
        Some((hit_rect, track_pill, thumb_idle, thumb_active))
    } else {
        let hit_rect = RectF::new(right - 12.0, track.y, 12.0, track.h);
        let track_pill = RectF::new(right - 9.5, track.y + 1.0, 8.0, track_pill_h);
        let thumb_idle = RectF::new(right - 6.5, ty, 4.0, thumb_h);
        let thumb_active = RectF::new(right - 8.5, ty, 6.5, thumb_h);
        Some((hit_rect, track_pill, thumb_idle, thumb_active))
    }
}

pub fn draw_scrollbar(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    target: ScrollbarTarget,
    track: RectF,
    scroll_y: f32,
    max_scroll: f32,
    hover_pt: Option<(f32, f32)>,
    reserve_right_resize_edge: bool,
) {
    let Some((hit_rect, track_pill, thumb_idle, thumb_active)) =
        compute_scrollbar_layout(track, scroll_y, max_scroll, reserve_right_resize_edge)
    else {
        return;
    };
    let is_dragging = st.dragging_scrollbar == Some(target);
    let is_hovered =
        is_dragging || hover_pt.map(|(x, y)| hit_rect.contains(x, y)).unwrap_or(false);

    if is_hovered {
        c.fill_rounded(
            track_pill,
            track_pill.w * 0.5,
            th.text_secondary
                .with_alpha_override(if is_dragging { 38 } else { 22 }),
        );
    }

    let thumb_rect = if is_hovered { thumb_active } else { thumb_idle };
    let thumb_color = if is_dragging {
        th.accent.with_alpha_override(225)
    } else if is_hovered {
        th.text_secondary.with_alpha_override(188)
    } else {
        th.text_secondary.with_alpha_override(115)
    };
    c.fill_rounded(thumb_rect, thumb_rect.w * 0.5, thumb_color);

    st.active_scrollbars.push(ScrollbarGeometry {
        target,
        track,
        hit_rect,
        thumb_rect,
        max_scroll,
    });
    st.push_hit(hit_rect, UiAction::Scrollbar(target), false);
}

pub fn draw_drop_hover_overlay(
    c: &Canvas<'_>,
    st: &AppState,
    th: &ThemeRuntime,
    bounds: RectF,
    radius: f32,
) {
    if !st.drag_drop_hover {
        return;
    }
    let lang = st.lang();
    let tint = th.accent.with_alpha_override(28);
    if st.settings_mgr.settings.is_sidebar_top_dock() && radius > 0.5 {
        c.fill_bottom_rounded(bounds, radius, tint);
        c.stroke_bottom_rounded(bounds.inset(2.0), (radius - 2.0).max(2.0), 2.0, th.accent);
    } else if radius > 0.5 {
        c.fill_rounded(bounds, radius, tint);
        c.stroke_rounded(bounds.inset(2.0), (radius - 2.0).max(2.0), 2.0, th.accent);
    } else {
        c.fill_rect(bounds, tint);
        c.stroke_rounded(bounds.inset(2.0), 4.0, 2.0, th.accent);
    }
    let hint = tr(lang, "DropZoneHint");
    let tw = (c.gfx.measure_text_width(hint, FontRole::Ui115Med) + 44.0)
        .clamp(120.0, (bounds.w - 32.0).max(120.0));
    let ph = 36.0;
    let pr = RectF::new(
        bounds.x + (bounds.w - tw) * 0.5,
        bounds.y + (bounds.h - ph) * 0.5,
        tw,
        ph,
    );
    let pill_bg = th.spec.surface.with_alpha(246);
    c.fill_rounded(pr, 10.0, pill_bg);
    c.stroke_rounded(pr.inset(0.5), 10.0, 1.4, th.accent);
    draw_icon(
        c,
        IconKind::LayersPlus,
        RectF::new(pr.x + 12.0, pr.y + (ph - 15.0) * 0.5, 15.0, 15.0),
        th.accent,
    );
    c.draw_text(
        hint,
        RectF::new(pr.x + 32.0, pr.y, tw - 42.0, ph),
        FontRole::Ui115Med,
        th.text_primary,
        TextAlign::Left,
        true,
    );
}

pub fn draw_multiline_editor(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    rect: RectF,
    role: FontRole,
    hover_pt: Option<(f32, f32)>,
) {
    let is_focused = st.focused == FocusedField::EditCardBody;
    c.fill_rounded(rect, 8.0, th.input_bg);
    c.stroke_rounded(
        rect.inset(0.5),
        8.0,
        if is_focused { 1.4 } else { 1.0 },
        if is_focused { th.accent } else { th.border },
    );

    let pad_x = 10.0;
    let pad_y = 8.0;
    let inner = RectF::new(
        rect.x + pad_x,
        rect.y + pad_y,
        (rect.w - pad_x * 2.0 - 6.0).max(24.0),
        (rect.h - pad_y * 2.0).max(24.0),
    );
    st.edit_body_input.last_viewport = rect;
    st.edit_body_input.last_text_rect = inner;

    let text = st.edit_body_input.text.clone();
    let sel_range = st.edit_body_input.selection_range();
    let cursor_ci = st.edit_body_input.cursor;

    if let Some(layout) = c.gfx.create_multiline_layout(&text, role, inner.w) {
        unsafe {
            let mut tm = DWRITE_TEXT_METRICS::default();
            if layout.GetMetrics(&mut tm).is_ok() {
                st.edit_body_input.max_scroll_y = (tm.height + 10.0 - inner.h).max(0.0);
            }
        }
        st.edit_body_input.scroll_y = st
            .edit_body_input
            .scroll_y
            .clamp(0.0, st.edit_body_input.max_scroll_y);
        let scroll_y = st.edit_body_input.scroll_y;
        let origin_x = inner.x;
        let origin_y = inner.y - scroll_y;

        c.push_clip(inner);
        if let Some((lo, hi)) = sel_range {
            let s16 = char_to_utf16(&text, lo);
            let e16 = char_to_utf16(&text, hi);
            if e16 > s16 {
                c.draw_layout_range_highlights(
                    &layout,
                    origin_x,
                    origin_y,
                    inner,
                    &[(s16, e16 - s16)],
                    th.accent.with_alpha_override(92),
                );
            }
        }

        c.draw_text_layout(&layout, origin_x, origin_y, th.text_primary);

        if is_focused {
            let u16_pos = char_to_utf16(&text, cursor_ci);
            let mut cx = 0.0f32;
            let mut cy = 0.0f32;
            let mut hm = DWRITE_HIT_TEST_METRICS::default();
            let caret_ok = unsafe {
                layout
                    .HitTestTextPosition(u16_pos, false, &mut cx, &mut cy, &mut hm)
                    .is_ok()
            };
            let (draw_x, draw_y, caret_h) = if caret_ok {
                (origin_x + cx, origin_y + cy, hm.height.max(15.0))
            } else {
                (origin_x, origin_y, 17.0)
            };
            if draw_y + caret_h >= inner.y && draw_y <= inner.y + inner.h {
                c.fill_rect(RectF::new(draw_x, draw_y + 1.0, 1.8, (caret_h - 2.0).max(12.0)), th.accent);
            }
            st.caret_anchor_dip = (
                draw_x.clamp(inner.x, inner.x + inner.w),
                (draw_y + caret_h).clamp(inner.y, inner.y + inner.h),
            );
        }
        c.pop_clip();
    }

    st.push_hit(rect, UiAction::FocusField(FocusedField::EditCardBody), false);
    let sb_scroll = st.edit_body_input.scroll_y;
    let sb_max = st.edit_body_input.max_scroll_y;
    draw_scrollbar(
        c,
        st,
        th,
        ScrollbarTarget::EditCardBody,
        RectF::new(rect.x, rect.y + 4.0, rect.w - 1.0, rect.h - 8.0),
        sb_scroll,
        sb_max,
        hover_pt,
        false,
    );
}

/// Unified Concept-A layered glass clipboard brand logo mark (20×20 DIP).
pub fn draw_app_logo_mark(c: &Canvas<'_>, lx: f32, ly: f32) {
    let ls = 20.0;
    c.fill_rounded(RectF::new(lx, ly, ls, ls), 5.5, Rgba::new(0x25, 0x63, 0xEB, 255));
    c.stroke_rounded(
        RectF::new(lx + 0.5, ly + 0.5, ls - 1.0, ls - 1.0),
        5.0,
        0.9,
        Rgba::new(0x7D, 0xD3, 0xFC, 145),
    );
    // Frosted back card peeking to the left
    c.fill_rounded(
        RectF::new(lx + 3.4, ly + 6.0, 8.2, 10.2),
        2.0,
        Rgba::new(255, 255, 255, 115),
    );
    // Crisp pure-white front clipboard card + top pill clip + 2 minimal lines
    c.fill_rounded(
        RectF::new(lx + 6.4, ly + 4.8, 9.6, 11.4),
        2.2,
        Rgba::new(255, 255, 255, 250),
    );
    c.fill_rounded(
        RectF::new(lx + 8.6, ly + 3.4, 5.2, 2.4),
        1.2,
        Rgba::new(0xBF, 0xDB, 0xFE, 255),
    );
    c.draw_line(
        lx + 8.6,
        ly + 9.4,
        lx + 13.8,
        ly + 9.4,
        1.1,
        Rgba::new(0x94, 0xA3, 0xB8, 175),
    );
    c.draw_line(
        lx + 8.6,
        ly + 12.2,
        lx + 12.4,
        ly + 12.2,
        1.1,
        Rgba::new(0x94, 0xA3, 0xB8, 150),
    );
}

pub fn draw_resize_badge(c: &Canvas<'_>, st: &mut AppState, th: &ThemeRuntime, bounds: RectF) {
    let Some((dip_w, dip_h, cols, scale_pct)) = st.active_resize_badge() else {
        return;
    };
    let lang = st.lang();
    let mut label = if let Some(n) = cols {
        format!("{dip_w} × {dip_h} · {}", tr_fmt1(lang, "ResizeColsSuffix", n))
    } else {
        format!("{dip_w} × {dip_h}")
    };
    if let Some(pct) = scale_pct {
        label.push_str(&format!(" · UI {pct}%"));
    }
    let tw = (c.gfx.measure_text_width(&label, FontRole::Mono10) + 18.0)
        .clamp(74.0, (bounds.w - 24.0).max(74.0));
    let bh = 22.0;
    let r = RectF::new(
        bounds.x + bounds.w - tw - 10.0,
        bounds.y + bounds.h - 36.0 - bh,
        tw,
        bh,
    );
    let bg = if th.spec.is_light {
        Rgba::new(0x1D, 0x1D, 0x1F, 224)
    } else {
        Rgba::new(0x14, 0x16, 0x1C, 232)
    };
    let fg = Rgba::new(255, 255, 255, 245);
    c.fill_rounded(r, 11.0, bg);
    c.stroke_rounded(r.inset(0.5), 10.5, 1.0, th.accent.with_alpha_override(165));
    c.draw_text(&label, r, FontRole::Mono10, fg, TextAlign::Center, true);
}

pub fn draw_card_drag_ghost(
    c: &mut Canvas<'_>,
    st: &AppState,
    th: &ThemeRuntime,
    bounds: RectF,
) {
    let Some(ref drag) = st.card_reorder else {
        return;
    };
    let Some(item) = st
        .cards
        .get(drag.current_index)
        .filter(|it| it.id == drag.item_id)
        .or_else(|| drag.orig_cards.get(drag.orig_index))
    else {
        return;
    };
    let lang = st.lang();
    let max_w = (bounds.w - 24.0).max(160.0).min(300.0);
    let gw = drag.card_size_dip.0.clamp(192.0_f32.min(max_w), max_w);
    let gh = 60.0;
    let gx = (drag.cursor_dip.0 - drag.grab_offset_dip.0.min(gw * 0.65))
        .clamp(bounds.x + 8.0, (bounds.x + bounds.w - gw - 8.0).max(bounds.x + 8.0));
    let gy = (drag.cursor_dip.1 - 24.0)
        .clamp(bounds.y + 8.0, (bounds.y + bounds.h - gh - 8.0).max(bounds.y + 8.0));
    let gr = RectF::new(gx, gy, gw, gh);

    // Subtle 2-layer lift shadow
    let sh_outer = Rgba::new(0, 0, 0, if th.spec.is_light { 34 } else { 84 });
    let sh_inner = Rgba::new(0, 0, 0, if th.spec.is_light { 22 } else { 58 });
    c.fill_rounded(RectF::new(gr.x, gr.y + 5.0, gr.w, gr.h), 10.0, sh_outer);
    c.fill_rounded(RectF::new(gr.x, gr.y + 2.0, gr.w, gr.h), 9.5, sh_inner);

    // Elevated frosted card body
    let body_bg = th.spec.surface.with_alpha(244);
    c.fill_rounded(gr, 9.0, body_bg);
    c.fill_rounded(gr, 9.0, th.accent.with_alpha_override(if th.spec.is_light { 14 } else { 22 }));
    c.stroke_rounded(gr.inset(0.6), 8.6, 1.6, th.accent);

    // Top row: live position pill (#orig → #cur) + boundary / drag-out cue
    let pad_x = 10.0;
    let top_y = gr.y + 7.0;
    let badge_lbl = if drag.current_index != drag.orig_index {
        format!("#{} → #{}", drag.orig_index + 1, drag.current_index + 1)
    } else {
        format!("#{}", drag.current_index + 1)
    };
    let bw = (c.gfx.measure_text_width(&badge_lbl, FontRole::Mono10) + 12.0).max(26.0);
    let br = RectF::new(gr.x + pad_x, top_y, bw, 16.0);
    c.fill_rounded(br, 4.5, th.accent);
    c.draw_text(
        &badge_lbl,
        br,
        FontRole::Mono10,
        Rgba::new(255, 255, 255, 255),
        TextAlign::Center,
        true,
    );

    let cue_x = br.x + br.w + 6.0;
    let cue_w = (gr.x + gr.w - pad_x - cue_x).max(20.0);
    if drag.blocked_cross_pin {
        let warn_lbl = tr(lang, "CardDragPinBoundary");
        let ww = (c.gfx.measure_text_width(warn_lbl, FontRole::Ui10) + 12.0).min(cue_w);
        let wr = RectF::new(gr.x + gr.w - pad_x - ww, top_y, ww, 16.0);
        c.fill_rounded(wr, 4.0, Rgba::new(0xF5, 0x9E, 0x0B, 42));
        c.draw_text(
            warn_lbl,
            wr,
            FontRole::Ui10,
            Rgba::new(0xF5, 0x9E, 0x0B, 255),
            TextAlign::Center,
            true,
        );
    } else {
        c.draw_text(
            tr(lang, "CardDragHint"),
            RectF::new(cue_x, top_y, cue_w, 16.0),
            FontRole::Ui10,
            th.text_secondary,
            TextAlign::Right,
            true,
        );
    }

    // Bottom row: concise card content preview
    let bot_y = gr.y + 28.0;
    let bot_h = 24.0;
    if item.is_image() {
        let thumb_r = RectF::new(gr.x + pad_x, bot_y + 1.0, 28.0, 22.0);
        c.fill_rounded(thumb_r, 4.0, th.input_bg);
        let _ = c.draw_image_fit(&item.full_image_path, thumb_r.inset(1.0), 120);
        let tx = thumb_r.x + thumb_r.w + 8.0;
        let label = if let Some(title) = custom_card_title(item) {
            title.to_string()
        } else if item.has_ocr_text() {
            item.ocr_text.replace(['\r', '\n'], " ")
        } else {
            item.summary.clone()
        };
        c.draw_text(
            &label,
            RectF::new(tx, bot_y, (gr.x + gr.w - pad_x - tx).max(20.0), bot_h),
            FontRole::Ui115Med,
            th.text_primary,
            TextAlign::Left,
            true,
        );
    } else if item.is_file() {
        let ic_r = RectF::new(gr.x + pad_x, bot_y + 4.0, 15.0, 15.0);
        draw_icon(c, IconKind::FileDoc, ic_r, th.accent);
        let title = if let Some(ct) = custom_card_title(item) {
            ct.to_string()
        } else {
            st.file_meta_cache
                .get(&item.id)
                .map(|m| m.first.name.clone())
                .unwrap_or_else(|| item.summary.clone())
        };
        c.draw_text(
            &title,
            RectF::new(ic_r.x + 20.0, bot_y, (gr.w - pad_x * 2.0 - 20.0).max(20.0), bot_h),
            FontRole::Ui115Med,
            th.text_primary,
            TextAlign::Left,
            true,
        );
    } else {
        // Bound prefix scan to 256 chars BEFORE running sensitive regex or whitespace collapsing
        // so dragging a multi-megabyte text card never stalls 60 FPS animation!
        let sample: String = item.content.chars().take(256).collect();
        let sens = if st.settings_mgr.settings.auto_mask_sensitive_data {
            let ins = inspect_and_mask(&sample);
            if ins.is_sensitive && !st.revealed_masks.contains(&item.id) {
                Some(ins.masked_text)
            } else {
                None
            }
        } else {
            None
        };
        let preview = if let Some(masked) = sens {
            masked.chars().take(72).collect()
        } else if let Some(title) = custom_card_title(item) {
            title.to_string()
        } else {
            sample
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(72)
                .collect()
        };
        c.draw_text(
            &preview,
            RectF::new(gr.x + pad_x, bot_y, (gr.w - pad_x * 2.0).max(20.0), bot_h),
            FontRole::Ui115Med,
            th.text_primary,
            TextAlign::Left,
            true,
        );
    }
}

pub fn draw_toast(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    bounds: RectF,
    hover_pt: Option<(f32, f32)>,
) {
    let lang = st.lang().to_string();
    let active_msg = st.active_toast().map(|s| s.to_string());
    let undo_cnt = st.active_undo_delete_count();

    if active_msg.is_none() {
        if let Some(cnt) = undo_cnt {
            let msg = if cnt <= 1 {
                tr(&lang, "ToastDeletedSingle").to_string()
            } else {
                tr_fmt1(&lang, "ToastDeletedMulti", cnt)
            };
            let btn_lbl = tr(&lang, "ToastUndoBtn");
            let msg_w = c.gfx.measure_text_width(&msg, FontRole::Ui115Med);
            let btn_w = (c.gfx.measure_text_width(btn_lbl, FontRole::Ui105) + 16.0).clamp(62.0, 108.0);
            let pad_l = 14.0;
            let gap = 10.0;
            let pad_r = 6.0;
            let tw = (pad_l + msg_w + gap + btn_w + pad_r).clamp(168.0, (bounds.w - 24.0).max(168.0));
            let th_h = 32.0;
            let r = RectF::new(
                bounds.x + (bounds.w - tw) * 0.5,
                bounds.y + bounds.h - 42.0 - th_h,
                tw,
                th_h,
            );
            let bg = if th.spec.is_light {
                Rgba::new(0x1D, 0x1D, 0x1F, 242)
            } else {
                Rgba::new(0x22, 0x24, 0x2C, 246)
            };
            let fg = Rgba::new(255, 255, 255, 250);
            c.fill_rounded(r, 16.0, bg);
            c.stroke_rounded(r.inset(0.5), 15.5, 1.0, th.accent.with_alpha_override(140));

            let btn_r = RectF::new(r.x + r.w - pad_r - btn_w, r.y + 5.0, btn_w, th_h - 10.0);
            let msg_r = RectF::new(r.x + pad_l, r.y, (btn_r.x - r.x - pad_l - 6.0).max(40.0), th_h);
            c.draw_text(&msg, msg_r, FontRole::Ui115Med, fg, TextAlign::Left, true);

            let btn_hov = hover_pt.map(|(x, y)| btn_r.contains(x, y)).unwrap_or(false);
            let btn_bg = if btn_hov {
                th.accent
            } else {
                th.accent.with_alpha_override(220)
            };
            c.fill_rounded(btn_r, 11.0, btn_bg);
            c.draw_text(
                btn_lbl,
                btn_r,
                FontRole::Ui105,
                Rgba::new(255, 255, 255, 255),
                TextAlign::Center,
                true,
            );
            st.push_hit(btn_r, UiAction::UndoLastDelete, true);
            return;
        }
        return;
    }

    let msg = active_msg.unwrap();
    let tw = (c.gfx.measure_text_width(&msg, FontRole::Ui115Med) + 28.0)
        .clamp(80.0, (bounds.w - 40.0).max(80.0));
    let th_h = 28.0;
    let r = RectF::new(
        bounds.x + (bounds.w - tw) * 0.5,
        bounds.y + bounds.h - 42.0 - th_h,
        tw,
        th_h,
    );
    let bg = if th.spec.is_light {
        Rgba::new(0x1D, 0x1D, 0x1F, 236)
    } else {
        Rgba::new(0xF4, 0xF4, 0xF5, 240)
    };
    let fg = if th.spec.is_light {
        Rgba::new(255, 255, 255, 255)
    } else {
        Rgba::new(0x11, 0x11, 0x14, 255)
    };
    c.fill_rounded(r, 14.0, bg);
    c.draw_text(&msg, r, FontRole::Ui115Med, fg, TextAlign::Center, true);
}

pub fn tag_chip_colors(is_light: bool, active: bool, hovered: bool) -> (Rgba, Rgba, Rgba) {
    if active {
        if is_light {
            (
                Rgba::new(0x7C, 0x3A, 0xED, 240),
                Rgba::new(0x6D, 0x28, 0xD9, 255),
                Rgba::new(255, 255, 255, 255),
            )
        } else {
            (
                Rgba::new(0x8B, 0x5C, 0xF6, 238),
                Rgba::new(0xA7, 0x8B, 0xFA, 255),
                Rgba::new(255, 255, 255, 255),
            )
        }
    } else if hovered {
        if is_light {
            (
                Rgba::new(0x7C, 0x3A, 0xED, 36),
                Rgba::new(0x7C, 0x3A, 0xED, 130),
                Rgba::new(0x5B, 0x21, 0xB6, 255),
            )
        } else {
            (
                Rgba::new(0xA7, 0x8B, 0xFA, 48),
                Rgba::new(0xA7, 0x8B, 0xFA, 150),
                Rgba::new(0xE9, 0xD5, 0xFF, 255),
            )
        }
    } else if is_light {
        (
            Rgba::new(0x7C, 0x3A, 0xED, 18),
            Rgba::new(0x7C, 0x3A, 0xED, 78),
            Rgba::new(0x6D, 0x28, 0xD9, 255),
        )
    } else {
        (
            Rgba::new(0xA7, 0x8B, 0xFA, 24),
            Rgba::new(0xA7, 0x8B, 0xFA, 88),
            Rgba::new(0xD8, 0xB4, 0xFE, 255),
        )
    }
}

/// Computes a window-clamped tooltip rectangle anchored above or below `anchor`.
pub fn compute_tooltip_rect(anchor: RectF, tip_w: f32, tip_h: f32, bounds: RectF) -> RectF {
    let pad = 8.0;
    let gap = 6.0;
    let max_x = (bounds.x + bounds.w - tip_w - pad).max(bounds.x + pad);
    let tx = (anchor.x + anchor.w * 0.5 - tip_w * 0.5).clamp(bounds.x + pad, max_x);

    let below_y = anchor.y + anchor.h + gap;
    let above_y = anchor.y - tip_h - gap;
    let fits_above = above_y >= bounds.y + pad;
    let fits_below = below_y + tip_h <= bounds.y + bounds.h - pad;
    let space_above = (anchor.y - gap) - (bounds.y + pad);
    let space_below = (bounds.y + bounds.h - pad) - (anchor.y + anchor.h + gap);

    let raw_y = if fits_above {
        above_y
    } else if fits_below {
        below_y
    } else if space_below >= space_above {
        below_y
    } else {
        above_y
    };
    let max_y = (bounds.y + bounds.h - tip_h - pad).max(bounds.y + pad);
    let ty = raw_y.clamp(bounds.y + pad, max_y);
    RectF::new(tx, ty, tip_w, tip_h)
}

/// Maps any hovered interactive icon/toolbar/card button to its localized functional tooltip.
pub fn tooltip_for_action(st: &AppState, action: &UiAction, zone_rect: RectF) -> Option<&'static str> {
    let lang = st.lang();
    let key = match action {
        UiAction::SettingsHelpTip(k) => k,
        UiAction::ToggleCursorPanelStyle => {
            if st.settings_mgr.settings.uses_compact_layout() {
                "TipLayoutToWide"
            } else {
                "TipLayoutToCompact"
            }
        }
        UiAction::ToggleMinimalUiMode => {
            if st.settings_mgr.settings.minimal_ui_mode {
                "TipExitMinimalMode"
            } else {
                "TipToggleMinimalMode"
            }
        }
        UiAction::ToggleMinimalSearch => "TipMinimalSearch",
        UiAction::OpenMinimalTagFilterMenu => "TipMinimalTagFilter",
        UiAction::OpenMinimalQuickToolsMenu => "TipMinimalQuickTools",
        UiAction::ToggleMinimalRailCategory(id) => {
            if st.settings_mgr.settings.is_minimal_rail_category(id) {
                "TipToggleMinimalRailCatOn"
            } else {
                "TipToggleMinimalRailCatOff"
            }
        }
        UiAction::TogglePauseMonitoring => {
            if st
                .clip_guard
                .is_paused
                .load(std::sync::atomic::Ordering::Relaxed)
            {
                "TipToolPauseOn"
            } else {
                "TipToolPauseOff"
            }
        }
        UiAction::ToggleRichDefaultOutputMode => {
            if st.settings_mgr.settings.preserve_rich_text
                && st.settings_mgr.settings.effective_default_rich_output_mode()
                    == RichOutputMode::Rich
            {
                "TipToolRichKeep"
            } else {
                "TipToolRichPlain"
            }
        }
        UiAction::ToggleAutoMask => {
            if st.settings_mgr.settings.auto_mask_sensitive_data {
                "TipToolAutoMaskOn"
            } else {
                "TipToolAutoMaskOff"
            }
        }
        UiAction::ToggleCardSourceDisplayQuick => {
            if st.settings_mgr.settings.minimal_ui_mode {
                if st.settings_mgr.settings.minimal_show_source_icon {
                    "TipToolMinimalSourceOn"
                } else {
                    "TipToolMinimalSourceOff"
                }
            } else if st.settings_mgr.settings.is_card_source_icon_mode() {
                "TipToolSourceIcon"
            } else {
                "TipToolSourceText"
            }
        }
        UiAction::CycleWindowMode => "TipToolWindowMode",
        UiAction::ToggleHoverPreview => {
            if st.settings_mgr.settings.enable_hover_preview {
                "TipToolHoverPreviewOn"
            } else {
                "TipToolHoverPreviewOff"
            }
        }
        UiAction::ToggleManualDnd => {
            if st.settings_mgr.settings.is_manual_dnd_mode {
                "TipToolDndOn"
            } else {
                "TipToolDndOff"
            }
        }
        UiAction::CycleTextExpanderPrefix => "TipCycleExpanderPrefix",
        UiAction::ToggleLinkClipboardSnippetsSearch => {
            if st
                .settings_mgr
                .settings
                .link_clipboard_and_snippets_search
            {
                "TipToolLinkSearchOn"
            } else {
                "TipToolLinkSearchOff"
            }
        }
        UiAction::ToggleSoundEffects => {
            if st.settings_mgr.settings.enable_sound_effects {
                "TipToolSoundOn"
            } else {
                "TipToolSoundOff"
            }
        }
        UiAction::OpenEditCategoryOverlay(_) => "TipEditCategory",
        UiAction::DeleteCustomCategory(_) => "TipDeleteCategory",
        UiAction::OpenManageToolbarButtonsOverlay => "TipManageToolbarButtons",
        UiAction::OpenManageCategoriesOverlay => "TipManageCategories",
        UiAction::SwitchTab(crate::state::SidebarView::Snippets)
            if st.settings_mgr.settings.minimal_ui_mode =>
        {
            "TipMinimalSnippets"
        }
        UiAction::ToggleLanOverlay => {
            if st.lan_server.is_some() {
                "TipLanSyncActive"
            } else {
                "TipLanSync"
            }
        }
        UiAction::QuickToggleTheme => {
            if is_light_theme_with_system(
                &st.settings_mgr.settings.theme_mode,
                st.system_is_light_theme,
            ) {
                "TipThemeToDark"
            } else {
                "TipThemeToLight"
            }
        }
        UiAction::TogglePinWindow => {
            if st.is_pinned {
                "TipPinWindowOff"
            } else {
                "TipPinWindowOn"
            }
        }
        UiAction::OpenSettings => "TipOpenSettings",
        UiAction::CloseSettings | UiAction::CloseHotkeysView => "TipBack",
        UiAction::MinimizeWindow => "TipMinimizeWindow",
        UiAction::CloseWindow => "TipCloseWindow",
        UiAction::ClearSearch | UiAction::ClearSnippetSearch | UiAction::ClearSettingsSearch => {
            "TipClearSearch"
        }
        UiAction::OpenNewSnippetOverlay => "TipNewSnippet",
        UiAction::SysClearClipboard => "TipClearSysClip",
        UiAction::SnippetCopy(_) | UiAction::PinnedFavCopy(_) => "TipSnippetCopy",
        UiAction::SnippetTogglePin(id) => {
            let pinned = st.snippets.iter().any(|s| s.id == *id && s.is_pinned);
            if pinned {
                "TipSnippetUnpin"
            } else {
                "TipSnippetPin"
            }
        }
        UiAction::OpenEditSnippetOverlay(_) => "TipSnippetEdit",
        UiAction::SnippetDelete(_) => "TipSnippetDelete",
        UiAction::PinnedFavUnpin(_) => "TipCardUnpin",
        UiAction::PinnedFavContextMenu(_) => "TipCardMore",
        UiAction::SaveQueueAsSnippetGroup => "TipQueueSaveGroup",
        UiAction::OpenEditAutoRuleOverlay(_) => "TipEditRule",
        UiAction::DeleteAutoRule(_) => "TipDeleteRule",
        UiAction::ToggleMultiSelectMode => {
            if st.multi_select_mode || !st.selected_card_ids.is_empty() {
                "TipMultiSelectOff"
            } else {
                "TipMultiSelectOn"
            }
        }
        UiAction::ToggleExternalBatch => {
            if st.external_batch_active {
                "TipExtBatchOff"
            } else {
                "TipExtBatchOn"
            }
        }
        UiAction::ToggleScratchpad => {
            if st.scratchpad_expanded {
                "TipScratchpadClose"
            } else {
                "TipScratchpadOpen"
            }
        }
        UiAction::ToggleCompactListMode => match st.settings_mgr.settings.effective_card_density() {
            "Compact" => "TipDensityCompact",
            "SingleLine" => "TipDensitySingleLine",
            _ => "TipDensityComfortable",
        },
        UiAction::OpenAddTagOverlay => "TipAddTagGroup",
        UiAction::SelectCategory(cat) if cat.starts_with("tag:") => "TipCustomTagRightClick",
        UiAction::SelectCategory(cat)
            if st.settings_mgr.settings.minimal_ui_mode
                && zone_rect.x + zone_rect.w <= crate::minimal_view::MINIMAL_RAIL_W + 1.0 =>
        {
            match cat.as_str() {
                "all" => "TipMinimalFilterAll",
                "text" => "TipMinimalFilterText",
                "link" => "MinimalTagMenuLink",
                "image" => "TipMinimalFilterImage",
                "file" => "TipMinimalFilterFile",
                _ => return None,
            }
        }
        UiAction::MultiToggleSelectAll => "TipMultiToggleSelectAll",
        UiAction::CycleMultiCopySeparator => "TipCycleSeparator",
        UiAction::ClearMultiSelect => "TipClearMultiSelect",
        UiAction::CardCopy(_) => "TipCardCopy",
        UiAction::CardTogglePin(id) => {
            let pinned = st.cards.iter().any(|c| c.id == *id && c.is_pinned);
            if pinned {
                "TipCardUnpin"
            } else {
                "TipCardPin"
            }
        }
        UiAction::CardAssignTagMenu(_) => "TipCardAssignTag",
        UiAction::CardContextMenu(_) => "TipCardMore",
        UiAction::CardDelete(_) => "TipCardDelete",
        UiAction::CardEdit(_) => "TipCardEdit",
        UiAction::CardRename(_) => "TipCardRename",
        UiAction::CardOpenUrl(_) => "TipCardOpenUrl",
        UiAction::CardToggleMask(id) => {
            if st.revealed_masks.contains(id) {
                "TipCardHideMask"
            } else {
                "TipCardRevealMask"
            }
        }
        UiAction::SnippetToggleMask(id) => {
            if st.revealed_snippet_masks.contains(id) {
                "TipSnippetHideMask"
            } else {
                "TipSnippetRevealMask"
            }
        }
        UiAction::CardExtractOcr(_) => "TipCardOcr",
        UiAction::CardPinScreen(_) | UiAction::SnippetPinScreen(_) => "TipCardPinScreen",
        UiAction::CardOpenFile(_) => "TipCardOpenFile",
        UiAction::CardRevealFile(_) => "TipCardRevealFile",
        UiAction::SetCardFileMode(_, FileOutputMode::File) => "TipFileModeFile",
        UiAction::SetCardFileMode(_, FileOutputMode::Path) => "TipFileModePath",
        UiAction::SetCardFileMode(_, FileOutputMode::Both) => "TipFileModeBoth",
        UiAction::SetCardFileMode(_, FileOutputMode::Sequential) => "TipFileModeSequential",
        UiAction::SetCardRichMode(_, RichOutputMode::Rich) => "TipRichModeRich",
        UiAction::SetCardRichMode(_, RichOutputMode::Plain) => "TipRichModePlain",
        UiAction::MediaPrev => "TipMediaPrev",
        UiAction::MediaPlayPause => {
            if st.media.is_playing {
                "TipMediaPause"
            } else {
                "TipMediaPlay"
            }
        }
        UiAction::MediaNext => "TipMediaNext",
        UiAction::ToggleVolumeMute => {
            if st.vol_muted {
                "TipVolumeUnmute"
            } else {
                "TipVolumeMute"
            }
        }
        UiAction::DeleteCustomAction(_) => "TipDeleteAction",
        UiAction::ClearHotkey(_) => "TipClearHotkey",
        UiAction::TrimMemoryNow => "TipTrimMemory",
        UiAction::ScrollToTop(_) => "TipScrollToTop",
        UiAction::OpenGithubReleases => "TipOpenGithubReleases",
        UiAction::OpenGithubRepo => "TipOpenGithubRepo",
        UiAction::CheckForUpdatesManual => "TipCheckUpdates",
        UiAction::OpenUpdateOverlay => "TipOpenUpdateSummary",
        UiAction::StartSelfUpdate => "TipStartSelfUpdate",
        UiAction::OpenUpdateDownloadUrl => "TipOpenUpdateGithub",
        UiAction::OpenWebDavModal => "TipOpenWebDav",
        UiAction::WebDavSyncNow => "TipWebDavSyncNow",
        UiAction::OverlayCancel if zone_rect.w <= 60.0 && zone_rect.h <= 60.0 => "TipCloseOverlay",
        _ => return None,
    };
    Some(tr(lang, key))
}

/// Renders a slim, non-intrusive new-version banner above the clipboard feed when a newer
/// GitHub release has been detected. Clicking the banner or its pill opens the release summary modal.
pub fn draw_update_available_banner(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    rect: RectF,
    hover_pt: Option<(f32, f32)>,
) {
    let Some(version) = st.available_update.as_ref().map(|u| u.version.clone()) else {
        return;
    };
    let lang = st.lang().to_string();
    let hovered = hover_pt.map(|(x, y)| rect.contains(x, y)).unwrap_or(false);
    let bg_alpha = if th.spec.is_light {
        if hovered { 36 } else { 24 }
    } else if hovered {
        56
    } else {
        38
    };
    let bg = th.accent.with_alpha_override(bg_alpha);
    c.fill_rounded(rect, 7.0, bg);
    c.stroke_rounded(
        rect.inset(0.5),
        7.0,
        1.0,
        th.accent.with_alpha_override(if hovered { 150 } else { 95 }),
    );

    let close_r = RectF::new(
        rect.x + rect.w - 22.0,
        rect.y + (rect.h - 18.0) * 0.5,
        18.0,
        18.0,
    );
    let btn_lbl = tr(&lang, "UpdateBannerBtn");
    let show_btn = rect.w >= 230.0;
    let btn_w = if show_btn {
        (c.gfx.measure_text_width(btn_lbl, FontRole::Ui10) + 14.0).clamp(58.0, 96.0)
    } else {
        0.0
    };
    let btn_r = RectF::new(
        close_r.x - 4.0 - btn_w,
        rect.y + (rect.h - 20.0) * 0.5,
        btn_w,
        20.0,
    );

    // Whole left+middle area opens the release summary modal
    let open_hit = RectF::new(rect.x, rect.y, (close_r.x - rect.x - 2.0).max(40.0), rect.h);
    st.push_hit(open_hit, UiAction::OpenUpdateOverlay, true);

    // Subtle accent indicator dot
    let dot_cx = rect.x + 11.0;
    let dot_cy = rect.y + rect.h * 0.5;
    c.fill_circle(dot_cx, dot_cy, 3.2, th.accent);

    let label = match &st.self_update_state {
        crate::state::SelfUpdateUiState::Downloading { downloaded, total } => {
            let pct = if *total > 0 {
                ((*downloaded as f64 / *total as f64) * 100.0).clamp(0.0, 100.0) as u32
            } else {
                0
            };
            tr_fmt2(&lang, "UpdateBannerDownloadingFmt", &version, pct)
        }
        crate::state::SelfUpdateUiState::Verifying => {
            tr(&lang, "UpdateStatusVerifying").to_string()
        }
        crate::state::SelfUpdateUiState::Installing => {
            tr(&lang, "UpdateStatusInstalling").to_string()
        }
        _ => tr_fmt1(&lang, "UpdateBannerFmt", &version),
    };
    let text_right = if show_btn { btn_r.x - 6.0 } else { close_r.x - 4.0 };
    c.draw_text(
        &label,
        RectF::new(rect.x + 19.0, rect.y, (text_right - rect.x - 19.0).max(40.0), rect.h),
        FontRole::Ui105,
        th.text_primary,
        TextAlign::Left,
        true,
    );

    if show_btn {
        let bh = hover_pt.map(|(x, y)| btn_r.contains(x, y)).unwrap_or(false);
        c.fill_rounded(
            btn_r,
            5.0,
            if bh {
                th.accent
            } else {
                th.accent.with_alpha_override(220)
            },
        );
        c.draw_text(
            btn_lbl,
            btn_r,
            FontRole::Ui10,
            Rgba::new(255, 255, 255, 255),
            TextAlign::Center,
            true,
        );
    }

    let ch = hover_pt.map(|(x, y)| close_r.contains(x, y)).unwrap_or(false);
    draw_icon_btn(
        c,
        st,
        th,
        close_r,
        IconKind::Close,
        false,
        false,
        ch,
        UiAction::DismissUpdateBanner,
    );
}

/// Renders a crisp, edge-clamped hover tooltip for the top-most hovered icon/action button.
/// Renders a crisp, informative empty state when the clipboard list/grid has zero matching items,
/// offering a one-click reset button whenever search or category filtering is active.
pub fn draw_clipboard_empty_state(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    area: RectF,
    hover_pt: Option<(f32, f32)>,
) {
    let lang = st.lang().to_string();
    let has_search = !st.search_input.text.trim().is_empty();
    let has_filter = !st.active_category.trim().is_empty()
        && !st.active_category.eq_ignore_ascii_case("all");

    let top = area.y + ((area.h - 128.0) * 0.36).clamp(24.0, 96.0);
    let cx = area.x + area.w * 0.5;

    let icon_d = 40.0;
    let icon_r = RectF::new(cx - icon_d * 0.5, top, icon_d, icon_d);
    c.fill_rounded(icon_r, icon_d * 0.5, th.input_bg);
    c.stroke_rounded(icon_r.inset(0.5), icon_d * 0.5, 1.0, th.border.with_alpha_override(130));
    draw_icon(
        c,
        if has_search {
            IconKind::Search
        } else {
            IconKind::Clipboard
        },
        icon_r.inset(11.0),
        th.text_secondary,
    );

    let (title_key, hint_key) = if has_search {
        ("EmptySearchTitle", "EmptySearchHint")
    } else if has_filter {
        ("EmptyCategoryTitle", "EmptyCategoryHint")
    } else {
        ("EmptyClipboardTitle", "EmptyClipboardHint")
    };
    let text_w = (area.w - 32.0).max(120.0);
    c.draw_text(
        tr(&lang, title_key),
        RectF::new(area.x + 16.0, top + 50.0, text_w, 22.0),
        FontRole::Title13Semi,
        th.text_primary,
        TextAlign::Center,
        true,
    );
    c.draw_text(
        tr(&lang, hint_key),
        RectF::new(area.x + 16.0, top + 74.0, text_w, 18.0),
        FontRole::Ui105,
        th.text_secondary,
        TextAlign::Center,
        true,
    );

    if has_search || has_filter {
        let (btn_lbl, action) = if has_search {
            (tr(&lang, "BtnClearSearch"), UiAction::ClearSearch)
        } else {
            (
                tr(&lang, "BtnShowAllItems"),
                UiAction::SelectCategory("all".to_string()),
            )
        };
        let bw = (c.gfx.measure_text_width(btn_lbl, FontRole::Ui115Med) + 24.0).clamp(84.0, 148.0);
        let br = RectF::new(cx - bw * 0.5, top + 102.0, bw, 28.0);
        let bh = hover_pt.map(|(x, y)| br.contains(x, y)).unwrap_or(false);
        draw_pill_btn(c, st, th, br, btn_lbl, true, false, false, bh, action);
    }
}

pub fn draw_hover_tooltip(
    c: &Canvas<'_>,
    st: &AppState,
    th: &ThemeRuntime,
    bounds: RectF,
    hover_pt: Option<(f32, f32)>,
) {
    if st.card_reorder.is_some() || st.dragging_slider.is_some() {
        return;
    }
    let Some((hx, hy)) = hover_pt else {
        return;
    };
    let Some((_, zone)) = st.hit_test(hx, hy) else {
        return;
    };
    let dynamic_tip: Option<String> = match &zone.action {
        UiAction::SelectCategory(cat)
            if st.settings_mgr.settings.minimal_ui_mode
                && zone.rect.x + zone.rect.w <= crate::minimal_view::MINIMAL_RAIL_W + 1.0 =>
        {
            st.settings_mgr
                .settings
                .resolve_category_label(st.lang(), cat)
        }
        _ => None,
    };
    let static_tip = if dynamic_tip.is_none() {
        tooltip_for_action(st, &zone.action, zone.rect)
    } else {
        None
    };
    let Some(text) = dynamic_tip.as_deref().or(static_tip) else {
        return;
    };

    let max_tip_w = (bounds.w - 16.0).clamp(140.0, 272.0);
    let single_w = c.gfx.measure_text_width(text, FontRole::Ui105) + 18.0;
    let multiline = single_w > max_tip_w;
    let (tip_w, tip_h) = if multiline {
        let inner_w = (max_tip_w - 16.0).max(80.0);
        let text_h = c
            .gfx
            .measure_text_height(text, FontRole::Ui105, inner_w)
            .ceil();
        (max_tip_w, (text_h + 12.0).clamp(28.0, 140.0))
    } else {
        (single_w.clamp(48.0, max_tip_w), 24.0)
    };
    let r = compute_tooltip_rect(zone.rect, tip_w, tip_h, bounds);

    // Subtle elevation shadow
    let sh = Rgba::new(0, 0, 0, if th.spec.is_light { 38 } else { 96 });
    c.fill_rounded(RectF::new(r.x, r.y + 2.0, r.w, r.h), 6.5, sh);

    // High-contrast crisp floating pill/card
    let (bg, border, fg) = if th.spec.is_light {
        (
            Rgba::new(0x1C, 0x1E, 0x26, 246),
            Rgba::new(0x3F, 0x44, 0x54, 215),
            Rgba::new(255, 255, 255, 252),
        )
    } else {
        (
            Rgba::new(0x20, 0x24, 0x30, 250),
            Rgba::new(0x64, 0x74, 0x8B, 180),
            Rgba::new(0xF8, 0xFA, 0xFC, 255),
        )
    };
    c.fill_rounded(r, 6.0, bg);
    c.stroke_rounded(r.inset(0.5), 5.5, 1.0, border);
    if multiline {
        c.draw_text_wrapped(
            text,
            RectF::new(r.x + 8.0, r.y + 6.0, (r.w - 16.0).max(20.0), (r.h - 12.0).max(16.0)),
            FontRole::Ui105,
            fg,
            TextAlign::Left,
            false,
        );
    } else {
        c.draw_text(
            text,
            RectF::new(r.x + 7.0, r.y, (r.w - 14.0).max(16.0), r.h),
            FontRole::Ui105,
            fg,
            TextAlign::Center,
            true,
        );
    }
}

/// Floating "Back to Top" circular pill button displayed cleanly in the bottom-right corner
/// of a scrolled viewport (Clipboard, Snippets, Minimal feed, or Settings). Automatically lifts
/// above any active Toast so controls never overlap.
pub fn draw_scroll_to_top_btn(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    target: ScrollbarTarget,
    viewport: RectF,
    scroll_y: f32,
    max_scroll: f32,
    hover_pt: Option<(f32, f32)>,
    has_right_resize_edge: bool,
) {
    let threshold = if target == ScrollbarTarget::Settings {
        220.0
    } else {
        96.0
    };
    if scroll_y <= threshold || max_scroll <= threshold || viewport.w < 110.0 || viewport.h < 90.0 {
        return;
    }
    let btn_sz = if viewport.w < 260.0 { 28.0 } else { 30.0 };
    let right_pad = if max_scroll > 1.0 {
        if has_right_resize_edge {
            21.0
        } else {
            16.0
        }
    } else {
        10.0
    };
    let has_toast = st.active_toast().is_some() || st.active_undo_delete_count().is_some();
    let bot_pad = if has_toast {
        if st.settings_mgr.settings.minimal_ui_mode && target == ScrollbarTarget::CardList {
            78.0
        } else {
            54.0
        }
    } else {
        12.0
    };
    let bx = (viewport.x + viewport.w - right_pad - btn_sz).max(viewport.x + 8.0);
    let by = (viewport.y + viewport.h - bot_pad - btn_sz).max(viewport.y + 8.0);
    let r = RectF::new(bx, by, btn_sz, btn_sz);
    let hov = hover_pt.map(|(x, y)| r.contains(x, y)).unwrap_or(false);
    if hov {
        // Prevent floating Back-to-Top button from triggering underlying card hover preview
        st.hovered_card_idx = None;
        st.hovered_card_rect = None;
    }
    let rad = btn_sz * 0.5;

    // Soft elevation shadow
    c.fill_rounded(
        RectF::new(r.x, r.y + 2.0, r.w, r.h),
        rad,
        Rgba::new(0, 0, 0, if th.spec.is_light { 34 } else { 92 }),
    );
    let (bg, border, icon_col) = if hov {
        (
            th.accent,
            th.accent,
            Rgba::new(255, 255, 255, 255),
        )
    } else {
        (
            th.card_bg.with_alpha_override(if th.spec.is_light { 246 } else { 238 }),
            th.border.with_alpha_override(if th.spec.is_light { 215 } else { 195 }),
            th.text_primary,
        )
    };
    c.fill_rounded(r, rad, bg);
    c.stroke_rounded(r.inset(0.5), rad - 0.5, 1.1, border);
    draw_icon(c, IconKind::ArrowUp, r.inset(7.5), icon_col);
    st.push_hit(r, UiAction::ScrollToTop(target), true);
}

/// Computes height needed for the inline "From Snippets (N)" cross-search strip shown inside
/// the Clipboard tab when linked search is enabled and matches snippets. Returns 0 when hidden.
pub fn linked_snippets_strip_height(st: &AppState, max_rows: usize) -> f32 {
    if !st.settings_mgr.settings.link_clipboard_and_snippets_search
        || st.search_input.text.trim().is_empty()
        || st.linked_snippet_hits.is_empty()
    {
        return 0.0;
    }
    let shown = st.linked_snippet_hits.len().min(max_rows.max(1));
    22.0 + shown as f32 * 26.0 + (shown.saturating_sub(1) as f32) * 4.0 + 8.0
}

/// Renders a sleek, compact "From Snippets (N)" cross-search results panel at the top of the
/// Clipboard view (Sidebar, Centered, or Minimal) when linked search is enabled.
/// Clicking any row immediately activates/pastes the snippet; right-clicking opens its menu.
pub fn draw_linked_snippets_strip(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    area: RectF,
    hover_pt: Option<(f32, f32)>,
    max_rows: usize,
) {
    if area.h <= 10.0 || st.linked_snippet_hits.is_empty() {
        return;
    }
    let lang = st.lang().to_string();
    let total = st.linked_snippet_hits.len();
    let shown = total.min(max_rows.max(1));
    let mut hits: Vec<(i64, String, String, String, bool, bool)> = Vec::with_capacity(shown);
    for i in 0..shown {
        let s = st.linked_snippet_hits[i].clone();
        let is_text_like = !s.is_image() && !s.is_file() && !s.is_queue_group();
        let (sens, _) =
            st.get_or_build_snippet_visual(s.id, &s.content, s.is_sensitive, is_text_like);
        let has_sens = sens.is_some();
        let is_masked = has_sens && !st.revealed_snippet_masks.contains(&s.id);
        let title = if s.title.trim().is_empty() {
            if is_masked {
                "••••••••".to_string()
            } else {
                s.content
                    .split_whitespace()
                    .take(10)
                    .collect::<Vec<_>>()
                    .join(" ")
            }
        } else {
            s.title.trim().to_string()
        };
        let preview: String = if is_masked {
            sens.as_ref()
                .map(|inf| inf.masked_text.replace('\n', " "))
                .unwrap_or_else(|| "••••••••".to_string())
        } else {
            s.content
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(48)
                .collect()
        };
        hits.push((s.id, title, preview, s.folder.clone(), has_sens, is_masked));
    }

    c.fill_rounded(
        area,
        8.0,
        th.accent_soft
            .with_alpha_override(if th.spec.is_light { 24 } else { 32 }),
    );
    c.stroke_rounded(
        area.inset(0.5),
        7.5,
        1.0,
        th.accent.with_alpha_override(if th.spec.is_light { 85 } else { 95 }),
    );

    // Header row: Star icon + "来自常用 (N)" + right-side "查看全部 →"
    let hdr_r = RectF::new(area.x + 8.0, area.y + 3.0, area.w - 16.0, 18.0);
    draw_icon(
        c,
        IconKind::Star,
        RectF::new(hdr_r.x, hdr_r.y + 3.0, 12.0, 12.0),
        th.accent,
    );
    let view_all_lbl = tr(&lang, "LinkedSnippetsViewAll");
    let va_w = (c.gfx.measure_text_width(view_all_lbl, FontRole::Ui10) + 10.0).clamp(48.0, 84.0);
    let va_r = RectF::new(hdr_r.x + hdr_r.w - va_w, hdr_r.y, va_w, hdr_r.h);
    let va_h = hover_pt.map(|(x, y)| va_r.contains(x, y)).unwrap_or(false);
    let heading = tr_fmt1(&lang, "LinkedSnippetsHeading", total);
    c.draw_text(
        &heading,
        RectF::new(hdr_r.x + 16.0, hdr_r.y, (va_r.x - hdr_r.x - 20.0).max(40.0), hdr_r.h),
        FontRole::Ui105,
        th.accent,
        TextAlign::Left,
        true,
    );
    if va_h {
        c.fill_rounded(va_r, 4.0, th.accent_soft);
    }
    c.draw_text(
        view_all_lbl,
        va_r,
        FontRole::Ui10,
        th.accent,
        TextAlign::Right,
        true,
    );
    st.push_hit(va_r, UiAction::JumpLinkedSnippets, true);

    let mut ry = area.y + 23.0;
    for (id, title, preview, folder, has_sens, is_masked) in hits {
        let row_r = RectF::new(area.x + 6.0, ry, (area.w - 12.0).max(40.0), 26.0);
        let rh = hover_pt.map(|(x, y)| row_r.contains(x, y)).unwrap_or(false);
        c.fill_rounded(
            row_r,
            5.5,
            if rh {
                th.card_hover
            } else {
                th.card_bg.with_alpha_override(if th.spec.is_light { 235 } else { 215 })
            },
        );
        c.stroke_rounded(
            row_r.inset(0.5),
            5.0,
            1.0,
            if rh {
                th.accent.with_alpha_override(140)
            } else {
                th.border.with_alpha_override(130)
            },
        );
        // Push row activate hit BEFORE the eye toggle button so clicking the eye never pastes!
        st.push_hit(row_r, UiAction::SnippetActivate(id), true);

        let mut right_edge = row_r.x + row_r.w - 6.0;
        if !folder.trim().is_empty() && row_r.w >= 180.0 {
            let fw = (c.gfx.measure_text_width(&folder, FontRole::Ui10) + 10.0).clamp(28.0, 62.0);
            let fr = RectF::new(right_edge - fw, row_r.y + 4.0, fw, 18.0);
            c.fill_rounded(fr, 4.0, th.input_bg);
            c.draw_text(
                &folder,
                fr,
                FontRole::Ui10,
                th.text_secondary,
                TextAlign::Center,
                true,
            );
            right_edge = fr.x - 5.0;
        }
        if has_sens {
            let eye_r = RectF::new(right_edge - 18.0, row_r.y + 4.0, 18.0, 18.0);
            let eye_h = hover_pt.map(|(x, y)| eye_r.contains(x, y)).unwrap_or(false);
            draw_icon_btn(
                c,
                st,
                th,
                eye_r,
                IconKind::Eye,
                !is_masked,
                false,
                eye_h,
                UiAction::SnippetToggleMask(id),
            );
            right_edge = eye_r.x - 4.0;
        }
        let line = if preview.is_empty() || preview == title {
            title
        } else {
            format!("{title}  ·  {preview}")
        };
        c.draw_text(
            &line,
            RectF::new(row_r.x + 8.0, row_r.y, (right_edge - row_r.x - 8.0).max(30.0), row_r.h),
            FontRole::Ui115,
            th.text_primary,
            TextAlign::Left,
            true,
        );
        ry += 30.0;
    }
}

pub fn draw_cursor_custom_pos_picker_overlay(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    bounds: RectF,
    corner_r: f32,
    hover_pt: Option<(f32, f32)>,
) {
    if !st.picking_cursor_custom_pos {
        return;
    }
    let lang = st.lang().to_string();
    let scrim = if th.spec.is_light {
        Rgba::new(0x0F, 0x17, 0x2A, 68)
    } else {
        Rgba::new(0x05, 0x07, 0x0C, 128)
    };
    if corner_r > 0.5 {
        c.fill_rounded(bounds, corner_r, scrim);
        c.stroke_rounded(bounds.inset(1.0), (corner_r - 1.0).max(1.0), 2.0, th.accent);
    } else {
        c.fill_rect(bounds, scrim);
        c.stroke_rounded(bounds.inset(1.0), 2.0, 2.0, th.accent);
    }
    // Dragging anywhere on the picker backdrop repositions the real window smoothly!
    st.push_hit(bounds, UiAction::DragWindowHeader, false);

    let max_card_w = (bounds.w - 10.0).max(168.0);
    let card_w = (bounds.w - 28.0).clamp(240.0_f32.min(max_card_w), 352.0_f32.min(max_card_w));
    let card_h = 122.0_f32.min((bounds.h - 12.0).max(104.0));
    let card_r = RectF::new(
        bounds.x + (bounds.w - card_w) * 0.5,
        bounds.y + (bounds.h - card_h) * 0.42,
        card_w,
        card_h,
    );
    let sh = Rgba::new(0, 0, 0, if th.spec.is_light { 42 } else { 115 });
    c.fill_rounded(RectF::new(card_r.x, card_r.y + 4.0, card_r.w, card_r.h), 12.0, sh);
    let card_solid_bg = if th.spec.is_light {
        Rgba::new(255, 255, 255, 255)
    } else {
        Rgba::new(0x1B, 0x1E, 0x26, 255)
    };
    c.fill_rounded(card_r, 12.0, card_solid_bg);
    c.stroke_rounded(card_r.inset(0.5), 11.5, 1.25, th.accent);
    st.push_hit(card_r, UiAction::DragWindowHeader, false);

    let (px, py) = st.picking_cursor_pos_live;
    let title_r = RectF::new(card_r.x + 14.0, card_r.y + 14.0, card_r.w - 28.0, 20.0);
    c.draw_text(
        tr(&lang, "CursorCustomPickerTitle"),
        title_r,
        FontRole::Title13Semi,
        th.text_primary,
        TextAlign::Center,
        true,
    );

    let coord_pill = RectF::new(card_r.x + 14.0, card_r.y + 41.0, card_r.w - 28.0, 28.0);
    c.fill_rounded(coord_pill, 7.0, th.accent_soft);
    let sub_txt = tr_fmt2(&lang, "CursorCustomPickerSub", px, py);
    c.draw_text(
        &sub_txt,
        RectF::new(coord_pill.x + 8.0, coord_pill.y, (coord_pill.w - 16.0).max(40.0), coord_pill.h),
        FontRole::Ui105,
        th.accent,
        TextAlign::Center,
        true,
    );

    let btn_gap = 8.0;
    let btn_y = card_r.y + card_r.h - 40.0;
    let btn_h = 28.0;
    let total_btn_w = card_r.w - 28.0;
    let cancel_w = (total_btn_w * 0.36).clamp(72.0, 108.0);
    let save_w = (total_btn_w - cancel_w - btn_gap).max(96.0);
    let save_r = RectF::new(card_r.x + 14.0, btn_y, save_w, btn_h);
    let cancel_r = RectF::new(save_r.x + save_w + btn_gap, btn_y, cancel_w, btn_h);

    draw_pill_btn(
        c,
        st,
        th,
        save_r,
        tr(&lang, "CursorCustomPickerSaveBtn"),
        false,
        true,
        false,
        hover_pt.map(|(x, y)| save_r.contains(x, y)).unwrap_or(false),
        UiAction::ConfirmPickCursorCustomPos,
    );
    draw_pill_btn(
        c,
        st,
        th,
        cancel_r,
        tr(&lang, "CursorCustomPickerCancelBtn"),
        false,
        false,
        false,
        hover_pt.map(|(x, y)| cancel_r.contains(x, y)).unwrap_or(false),
        UiAction::CancelPickCursorCustomPos,
    );
}

/// Draws the browser-style middle-click auto-scroll anchor badge centered at the press point.
pub fn draw_middle_autoscroll_anchor(
    c: &mut Canvas<'_>,
    st: &AppState,
    dip_w: f32,
    dip_h: f32,
) {
    let Some(vis) = st.middle_autoscroll_visual else {
        return;
    };
    let th = ThemeRuntime::from_state(st);
    let is_light = is_light_theme_with_system(
        &st.settings_mgr.settings.theme_mode,
        st.system_is_light_theme,
    );
    let cx = vis.anchor_x_dip.clamp(18.0, (dip_w - 18.0).max(18.0));
    let cy = vis.anchor_y_dip.clamp(18.0, (dip_h - 18.0).max(18.0));

    // Soft outer shadow
    c.fill_circle(
        cx,
        cy + 1.0,
        15.8,
        Rgba::new(0, 0, 0, if is_light { 42 } else { 115 }),
    );
    // Translucent circular disc
    c.fill_circle(cx, cy, 14.0, th.card_bg.with_alpha_override(242));
    // Outer ring
    let active = vis.locked || vis.dir != MiddleAutoScrollDir::Idle;
    let ring_col = if active { th.accent } else { th.border };
    c.stroke_circle(cx, cy, 14.0, if active { 1.5 } else { 1.2 }, ring_col);
    // Center dot
    c.fill_circle(
        cx,
        cy,
        2.5,
        if active {
            th.accent
        } else {
            th.text_secondary
        },
    );

    let draw_chevron = |tip_x: f32, tip_y: f32, ax: f32, ay: f32, bx: f32, by: f32, hi: bool| {
        let col = if hi {
            th.accent
        } else {
            th.text_secondary.with_alpha_override(165)
        };
        let stroke = if hi { 1.8 } else { 1.35 };
        c.draw_line(tip_x, tip_y, ax, ay, stroke, col);
        c.draw_line(tip_x, tip_y, bx, by, stroke, col);
    };

    match vis.axis {
        MiddleScrollAxis::Vertical => {
            draw_chevron(
                cx,
                cy - 9.2,
                cx - 3.4,
                cy - 5.8,
                cx + 3.4,
                cy - 5.8,
                vis.dir == MiddleAutoScrollDir::Negative,
            );
            draw_chevron(
                cx,
                cy + 9.2,
                cx - 3.4,
                cy + 5.8,
                cx + 3.4,
                cy + 5.8,
                vis.dir == MiddleAutoScrollDir::Positive,
            );
        }
        MiddleScrollAxis::Horizontal => {
            draw_chevron(
                cx - 9.2,
                cy,
                cx - 5.8,
                cy - 3.4,
                cx - 5.8,
                cy + 3.4,
                vis.dir == MiddleAutoScrollDir::Negative,
            );
            draw_chevron(
                cx + 9.2,
                cy,
                cx + 5.8,
                cy - 3.4,
                cx + 5.8,
                cy + 3.4,
                vis.dir == MiddleAutoScrollDir::Positive,
            );
        }
    }
}

pub trait RgbaAlphaExt {
    fn with_alpha_override(self, a: u8) -> Rgba;
}

impl RgbaAlphaExt for Rgba {
    fn with_alpha_override(self, a: u8) -> Rgba {
        Rgba::new(self.r, self.g, self.b, a)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_tooltip_rect_flips_for_tall_multiline_tips() {
        let bounds = RectF::new(0.0, 0.0, 420.0, 320.0);
        // Tall 3-line tooltip anchored near top (y=70 > legacy 58.0) cannot fit above -> must flip below.
        let top_anchor = RectF::new(160.0, 70.0, 20.0, 20.0);
        let tip_top = compute_tooltip_rect(top_anchor, 220.0, 68.0, bounds);
        assert!(tip_top.y >= top_anchor.y + top_anchor.h + 5.9);
        assert!(tip_top.y + tip_top.h <= bounds.h - 8.0);

        // Near bottom -> fits above.
        let bottom_anchor = RectF::new(160.0, 270.0, 20.0, 20.0);
        let tip_bot = compute_tooltip_rect(bottom_anchor, 220.0, 68.0, bounds);
        assert!(tip_bot.y + tip_bot.h <= bottom_anchor.y - 5.9);
        assert!(tip_bot.y >= 8.0);

        // Tight container where neither side fits completely -> picks larger side & clamps inside bounds.
        let tight = RectF::new(0.0, 0.0, 300.0, 100.0);
        let mid_top_anchor = RectF::new(100.0, 30.0, 18.0, 18.0);
        let tip_tight = compute_tooltip_rect(mid_top_anchor, 180.0, 70.0, tight);
        assert!(tip_tight.y >= 8.0);
        assert!(tip_tight.y + tip_tight.h <= tight.h - 8.0);
    }
}
