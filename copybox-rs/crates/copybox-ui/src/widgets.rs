use chrono::Local;
use copybox_core::card_meta::{
    analyze_card_meta, format_file_size, inspect_file_paths, shorten_dir_path,
    tokenize_code_preview, CodeTokenKind,
};
use copybox_core::i18n::{tr, tr_fmt1};
use copybox_core::models::ClipboardItem;
use copybox_core::sensitive::inspect_and_mask;
use copybox_core::theme::{compute_alphas, get_spec, normalize_window_opacity, PaletteSpec, Rgb, Rgba};

use crate::gfx::{Canvas, FontRole, RectF, TextAlign};
use crate::icons::{draw_icon, IconKind};
use crate::state::{AppState, FocusedField, UiAction};
use crate::text_input::TextFieldState;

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
        let spec = get_spec(&s.theme_mode);
        let op = normalize_window_opacity(s.window_opacity);
        let alphas = compute_alphas(&s.backdrop_material, op);
        let border_a = if spec.is_light {
            (150.0 + op * 85.0).round().clamp(145.0, 235.0) as u8
        } else {
            (135.0 + op * 85.0).round().clamp(130.0, 220.0) as u8
        };
        let input_a = alphas.card_alpha.saturating_add(16).max(68);
        let code_a = alphas.card_alpha.saturating_add(24).max(78);
        let hover_a = alphas.card_alpha.saturating_add(28);
        // Boost foreground contrast as background becomes translucent so secondary text, icons,
        // and accent links stay crisp even when CopyBox floats over a bright white desktop,
        // while keeping ALL foreground text & icons strictly 100% opaque (alpha = 255).
        let transp_t = ((0.90 - op) / 0.75).clamp(0.0, 1.0) as f32;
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
        c.push_clip(bounds);
        let drew_img =
            c.draw_image_cover_alpha(&s.custom_background_image_path, bounds, 1280, op as f32);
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
        c.pop_clip();
    } else if radius > 0.5 {
        c.fill_rounded(bounds, radius, th.canvas_bg);
    } else {
        c.fill_rect(bounds, th.canvas_bg);
    }

    if radius <= 0.5 {
        c.stroke_rounded(bounds.inset(0.5), 0.0, 1.0, th.border);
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
            c.fill_rounded(cr, 5.0, th.card_bg);
            c.stroke_rounded(cr.inset(0.5), 5.0, 1.0, th.border);
        } else if hov {
            c.fill_rounded(cr, 5.0, th.card_hover);
        }
        c.draw_text(
            label,
            cr,
            if *active {
                FontRole::Ui115Med
            } else {
                FontRole::Ui115
            },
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
    let hov = hover_pt.map(|(x, y)| rect.contains(x, y)).unwrap_or(false);
    if hov {
        c.fill_rounded(rect, 6.0, th.card_hover);
    }
    c.draw_text(
        label,
        RectF::new(rect.x + 6.0, rect.y, (rect.w - 48.0).max(20.0), rect.h),
        FontRole::Ui115,
        th.text_primary,
        TextAlign::Left,
        true,
    );
    let sw_w = 32.0;
    let sw_h = 18.0;
    let sw = RectF::new(
        rect.x + rect.w - sw_w - 6.0,
        rect.y + (rect.h - sw_h) * 0.5,
        sw_w,
        sw_h,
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
    c.draw_text(
        label,
        RectF::new(lx, rect.y, rect.w * 0.55, 20.0),
        FontRole::Ui115,
        th.text_primary,
        TextAlign::Left,
        true,
    );
    c.draw_text(
        value_text,
        RectF::new(rect.x + rect.w - 56.0, rect.y, 52.0, 20.0),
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
    c.fill_rounded(rect, 7.0, th.input_bg);
    c.stroke_rounded(
        rect.inset(0.5),
        7.0,
        1.0,
        if focused { th.accent } else { th.border },
    );

    let mut tx = rect.x + 10.0;
    if let Some(ic) = leading_icon {
        draw_icon(
            c,
            ic,
            RectF::new(rect.x + 9.0, rect.y + (rect.h - 14.0) * 0.5, 14.0, 14.0),
            if focused {
                th.accent
            } else {
                th.text_secondary
            },
        );
        tx += 20.0;
    }

    let text_rect = RectF::new(
        tx,
        if multiline { rect.y + 6.0 } else { rect.y },
        (rect.x + rect.w - tx - 10.0).max(16.0),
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
    if state.text.is_empty() {
        c.draw_text(
            placeholder,
            text_rect,
            role,
            th.text_secondary,
            TextAlign::Left,
            !multiline,
        );
    } else {
        c.draw_text(
            &state.text,
            text_rect,
            role,
            th.text_primary,
            TextAlign::Left,
            !multiline,
        );
    }

    if focused {
        let prefix = state.prefix_up_to_cursor();
        let last_line = prefix.rsplit('\n').next().unwrap_or("");
        let line_idx = if multiline {
            prefix.matches('\n').count() as f32
        } else {
            0.0
        };
        let cx_off = c.gfx.measure_text_width(last_line, role);
        let cx = (text_rect.x + cx_off).min(text_rect.x + text_rect.w - 1.0);
        let line_pitch = (12.0 * c.gfx.font_scale * 1.42).max(15.0);
        let caret_h = (15.0 * c.gfx.ui_font_scale).clamp(13.0, 20.0);
        let cy1 = if multiline {
            (text_rect.y + line_idx * line_pitch).min(text_rect.y + text_rect.h - caret_h)
        } else {
            rect.y + (rect.h - caret_h) * 0.5
        };
        c.draw_line(cx, cy1, cx, cy1 + caret_h, 1.3, th.accent);
        st.caret_anchor_dip = (cx, cy1 + caret_h + 3.0);
    }

    st.push_hit(rect, UiAction::FocusField(field), false);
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
    let item = match st.cards.get(idx) {
        Some(it) => it.clone(),
        None => return,
    };
    let lang = st.lang().to_string();
    let is_selected = st.selected_index == idx;
    let multi_pos = st.multi_select_position(item.id);
    let is_hovered = hover_pt.map(|(x, y)| rect.contains(x, y)).unwrap_or(false);
    if is_hovered {
        st.hovered_card_idx = Some(idx);
        st.hovered_card_rect = Some(rect);
    }

    let bg = if is_hovered { th.card_hover } else { th.card_bg };
    let border = if multi_pos.is_some() || is_selected {
        th.accent
    } else if item.is_pinned {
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

    // Base card hit zone (added BEFORE top-right action buttons so buttons win hit-test)
    st.push_card_hit(rect, idx);

    // Smart metadata & sensitive detection
    let meta = analyze_card_meta(&item.content, item.is_image(), item.is_file());
    let file_meta = if item.is_file() {
        st.file_meta_cache
            .get(&item.id)
            .cloned()
            .or_else(|| inspect_file_paths(&item.content, 6))
    } else {
        None
    };
    let sens = if !item.is_image() && !item.is_file() && st.settings_mgr.settings.auto_mask_sensitive_data {
        let ins = inspect_and_mask(&item.content);
        if ins.is_sensitive { Some(ins) } else { None }
    } else {
        None
    };
    let is_masked = sens.is_some() && !st.revealed_masks.contains(&item.id);
    let in_queue = st.paste_queue.iter().any(|q| q.id == item.id);

    // Top metadata row (scales gently with ui_font_scale)
    let pad_x = 10.0;
    let ui_sc = c.gfx.ui_font_scale;
    let extra_top = ((ui_sc - 1.0).max(0.0) * 14.0).round();
    let chip_h = 16.0 + ((ui_sc - 1.0).max(0.0) * 8.0).round();
    let top_y = rect.y + 7.0;
    let mut chip_x = rect.x + pad_x;

    // Multi-select numbered badge or checkbox
    if let Some(order) = multi_pos {
        let bw = if order >= 10 { 22.0 } else { 17.0 };
        let br = RectF::new(chip_x, top_y + 0.5, bw, chip_h + 1.0);
        c.fill_rounded(br, 4.5, th.accent);
        c.draw_text(
            &order.to_string(),
            br,
            FontRole::Mono10,
            Rgba::new(255, 255, 255, 255),
            TextAlign::Center,
            true,
        );
        st.push_hit(br, UiAction::ToggleCardMultiSelect(idx), true);
        chip_x += bw + 5.0;
    } else if st.multi_select_mode {
        let cb_r = RectF::new(chip_x, top_y + 1.0, 15.0, 15.0);
        c.fill_rounded(cb_r, 4.0, th.input_bg);
        c.stroke_rounded(cb_r.inset(0.5), 4.0, 1.1, th.border);
        st.push_hit(cb_r, UiAction::ToggleCardMultiSelect(idx), true);
        chip_x += 20.0;
    }

    // Pinned accent dot
    if item.is_pinned {
        c.fill_circle(chip_x + 3.5, top_y + chip_h * 0.5 + 1.0, 3.0, th.accent);
        chip_x += 11.0;
    }

    // Tag pill
    if item.has_custom_tag() {
        let tw = (c.gfx.measure_text_width(&item.custom_tag, FontRole::Ui10) + 12.0).min(96.0);
        let tr_rect = RectF::new(chip_x, top_y + 1.0, tw, chip_h);
        c.fill_rounded(tr_rect, 4.0, th.accent_soft);
        c.draw_text(
            &item.custom_tag,
            RectF::new(tr_rect.x + 5.0, tr_rect.y, tr_rect.w - 10.0, tr_rect.h),
            FontRole::Ui10,
            th.accent,
            TextAlign::Center,
            true,
        );
        chip_x += tw + 5.0;
    }

    // OCR matched badge
    if item.is_ocr_keyword_matched {
        let badge = tr(&lang, "OcrMatchedBadge");
        let bw = (c.gfx.measure_text_width(badge, FontRole::Ui10) + 10.0).max(32.0);
        let br = RectF::new(chip_x, top_y + 1.0, bw, chip_h);
        c.fill_rounded(br, 4.0, Rgba::new(0x10, 0xB9, 0x81, 36));
        c.draw_text(
            badge,
            br,
            FontRole::Ui10,
            Rgba::new(0x10, 0xB9, 0x81, 255),
            TextAlign::Center,
            true,
        );
        chip_x += bw + 5.0;
    }

    // Sensitive badge
    if let Some(ref sk) = sens {
        let label = tr(&lang, sk.badge_key);
        let bw = (c.gfx.measure_text_width(label, FontRole::Ui10) + 12.0).min(78.0);
        let br = RectF::new(chip_x, top_y + 1.0, bw, chip_h);
        c.fill_rounded(br, 4.0, Rgba::new(0xF5, 0x9E, 0x0B, 34));
        c.draw_text(
            label,
            br,
            FontRole::Ui10,
            Rgba::new(0xF5, 0x9E, 0x0B, 255),
            TextAlign::Center,
            true,
        );
        chip_x += bw + 5.0;
    }

    // File missing / multi-file badge
    if let Some(ref fm) = file_meta {
        if fm.existing_count == 0 {
            let lbl = tr(&lang, "FileBadgeMissing");
            let bw = (c.gfx.measure_text_width(lbl, FontRole::Ui10) + 12.0).max(40.0);
            let br = RectF::new(chip_x, top_y + 1.0, bw, chip_h);
            c.fill_rounded(br, 4.0, Rgba::new(0xEF, 0x44, 0x44, 38));
            c.draw_text(
                lbl,
                br,
                FontRole::Ui10,
                th.danger,
                TextAlign::Center,
                true,
            );
            chip_x += bw + 5.0;
        } else if fm.total_count > 1 {
            let lbl = if lang == "en-US" {
                format!("{} items", fm.total_count)
            } else {
                format!("{} 项", fm.total_count)
            };
            let bw = (c.gfx.measure_text_width(&lbl, FontRole::Ui10) + 10.0).max(34.0);
            let br = RectF::new(chip_x, top_y + 1.0, bw, chip_h);
            c.fill_rounded(br, 4.0, th.accent_soft);
            c.draw_text(
                &lbl,
                br,
                FontRole::Ui10,
                th.accent,
                TextAlign::Center,
                true,
            );
            chip_x += bw + 5.0;
        }
    }

    // Queue badge
    if in_queue {
        let br = RectF::new(chip_x, top_y + 1.0, 20.0, chip_h);
        c.fill_rounded(br, 4.0, th.accent_soft);
        c.draw_text("Q", br, FontRole::Ui10, th.accent, TextAlign::Center, true);
        chip_x += 24.0;
    }

    // Source app quiet label when room permits
    if !item.source_app.is_empty() && !is_hovered {
        let avail = (rect.x + rect.w - 86.0 - chip_x).max(0.0);
        if avail > 36.0 {
            c.draw_text(
                &item.source_app,
                RectF::new(chip_x, top_y, avail, 18.0),
                FontRole::Ui10,
                th.text_secondary,
                TextAlign::Left,
                true,
            );
        }
    }

    // Right side of top row: either hover action bar or quiet timestamp + [1..9] shortcut badge
    if is_hovered {
        let mut bx = rect.x + rect.w - 8.0;
        let btn_s = 21.0;
        let by = top_y - 2.0;

        let mut push_btn = |c: &Canvas<'_>, st: &mut AppState, icon: IconKind, active: bool, danger: bool, act: UiAction| {
            bx -= btn_s;
            let r = RectF::new(bx, by, btn_s, btn_s);
            let h = hover_pt.map(|(x, y)| r.contains(x, y)).unwrap_or(false);
            draw_icon_btn(c, st, th, r, icon, active, danger, h, act);
            bx -= 2.0;
        };

        push_btn(c, st, IconKind::Trash, false, true, UiAction::CardDelete(item.id));
        push_btn(c, st, IconKind::More, false, false, UiAction::CardContextMenu(item.id));
        push_btn(c, st, IconKind::Tag, item.has_custom_tag(), false, UiAction::CardAssignTagMenu(item.id));
        push_btn(c, st, IconKind::Pin, item.is_pinned, false, UiAction::CardTogglePin(item.id));
        push_btn(c, st, IconKind::Copy, false, false, UiAction::CardCopy(item.id));

        if item.is_image() {
            push_btn(c, st, IconKind::PinScreen, false, false, UiAction::CardPinScreen(item.id));
            push_btn(c, st, IconKind::Ocr, item.has_ocr_text(), false, UiAction::CardExtractOcr(item.id));
        } else if item.is_file() {
            push_btn(c, st, IconKind::FolderOpen, false, false, UiAction::CardRevealFile(item.id));
            push_btn(c, st, IconKind::FileDoc, false, false, UiAction::CardOpenFile(item.id));
        } else if meta.extracted_url.is_some() {
            push_btn(c, st, IconKind::Link, false, false, UiAction::CardOpenUrl(item.id));
        } else if sens.is_some() {
            push_btn(c, st, IconKind::Eye, !is_masked, false, UiAction::CardToggleMask(item.id));
        }
    } else {
        let mut rx = rect.x + rect.w - 10.0;
        if idx < 9 {
            let bw = 16.0;
            let br = RectF::new(rx - bw, top_y + 1.0, bw, 16.0);
            c.fill_rounded(br, 4.0, th.input_bg);
            c.stroke_rounded(br.inset(0.5), 4.0, 1.0, th.border);
            c.draw_text(
                &(idx + 1).to_string(),
                br,
                FontRole::Mono10,
                th.text_secondary,
                TextAlign::Center,
                true,
            );
            rx -= bw + 6.0;
        }
        let rel = format_relative_time(&lang, &item);
        c.draw_text(
            &rel,
            RectF::new(rx - 68.0, top_y, 68.0, 18.0),
            FontRole::Ui10,
            th.text_secondary,
            TextAlign::Right,
            true,
        );
    }

    // Body region (adapts top offset to font scale so chips never collide with body text)
    let body_top = 30.0 + extra_top;
    let body = RectF::new(
        rect.x + pad_x,
        rect.y + body_top,
        rect.w - pad_x * 2.0,
        (rect.h - body_top - 8.0).max(20.0),
    );

    if item.is_image() {
        let has_ocr = item.has_ocr_text();
        let img_rect = if has_ocr {
            RectF::new(body.x, body.y, body.w, (body.h - 18.0).max(32.0))
        } else {
            body
        };
        c.fill_rounded(img_rect, 6.0, th.input_bg);
        let ok = c.draw_image_fit(&item.full_image_path, img_rect.inset(2.0), 420);
        if !ok {
            c.draw_text(
                &item.summary,
                img_rect,
                FontRole::Ui115,
                th.text_secondary,
                TextAlign::Center,
                true,
            );
        }
        if has_ocr {
            let ocr_line = item.ocr_text.replace(['\r', '\n'], " ");
            c.draw_text(
                &ocr_line,
                RectF::new(body.x, img_rect.y + img_rect.h + 3.0, body.w, 15.0),
                FontRole::Ui10,
                th.text_secondary,
                TextAlign::Left,
                true,
            );
        }
    } else if let Some(ref fm) = file_meta {
        let icon_s = (36.0 + ((c.gfx.font_scale - 1.0).max(0.0) * 14.0).round()).clamp(34.0, 44.0);
        let box_r = RectF::new(body.x, body.y + 4.0, icon_s, icon_s);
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
        c.fill_rounded(box_r, 8.0, tint_bg);
        c.stroke_rounded(box_r.inset(0.5), 8.0, 1.0, tint_fg.with_alpha_override(95));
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

        let tx = body.x + icon_s + 10.0;
        let tw = (body.w - icon_s - 10.0).max(40.0);
        let line1_h = (20.0 * c.gfx.font_scale).clamp(18.0, 26.0);
        let line2_h = (16.0 * c.gfx.ui_font_scale).clamp(15.0, 22.0);
        let title_str = if fm.total_count > 1 {
            format!(
                "{}  {}",
                fm.first.name,
                tr_fmt1(&lang, "FileCountMore", fm.total_count)
            )
        } else {
            fm.first.name.clone()
        };
        c.draw_text(
            &title_str,
            RectF::new(tx, body.y + 3.0, tw, line1_h),
            FontRole::Ui115Med,
            if fm.existing_count == 0 {
                th.text_secondary
            } else {
                th.text_primary
            },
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
            RectF::new(tx, body.y + 3.0 + line1_h + 1.0, tw, line2_h),
            FontRole::Ui10,
            th.text_secondary,
            TextAlign::Left,
            true,
        );
    } else if let Some(swatch) = meta.color_swatch {
        let sw_s = (36.0 + ((c.gfx.font_scale - 1.0).max(0.0) * 14.0).round()).clamp(34.0, 44.0);
        let sw = RectF::new(body.x, body.y + 4.0, sw_s, sw_s);
        c.fill_rounded(sw, 8.0, swatch);
        c.stroke_rounded(sw.inset(0.5), 8.0, 1.0, th.border);
        let line1_h = (20.0 * c.gfx.font_scale).clamp(18.0, 26.0);
        let line2_h = (16.0 * c.gfx.ui_font_scale).clamp(15.0, 22.0);
        c.draw_text(
            item.content.trim(),
            RectF::new(body.x + sw_s + 10.0, body.y + 3.0, body.w - sw_s - 10.0, line1_h),
            FontRole::Mono11,
            th.text_primary,
            TextAlign::Left,
            true,
        );
        c.draw_text(
            &format!("RGB({}, {}, {})", swatch.r, swatch.g, swatch.b),
            RectF::new(
                body.x + sw_s + 10.0,
                body.y + 3.0 + line1_h + 1.0,
                body.w - sw_s - 10.0,
                line2_h,
            ),
            FontRole::Ui105,
            th.text_secondary,
            TextAlign::Left,
            true,
        );
    } else if is_masked {
        let masked = &sens.as_ref().unwrap().masked_text;
        c.draw_text(
            masked,
            body,
            FontRole::Mono11,
            th.text_secondary,
            TextAlign::Left,
            false,
        );
    } else if item.is_code() || meta.is_json {
        c.fill_rounded(body, 6.0, th.code_bg);
        c.stroke_rounded(body.inset(0.5), 6.0, 1.0, th.border.with_alpha_override(120));
        let tokens = tokenize_code_preview(&item.content);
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
        c.draw_colored_runs(&runs, body.inset(6.0), FontRole::Mono11);
    } else {
        let preview = if item.is_file() {
            if !item.summary.is_empty() {
                item.summary.as_str()
            } else {
                item.content.as_str()
            }
        } else {
            item.content.as_str()
        };
        let snippet: String = if preview.chars().count() > 260 {
            let mut s: String = preview.chars().take(260).collect();
            s.push_str("...");
            s
        } else {
            preview.to_string()
        };
        c.draw_text(
            &snippet,
            body,
            if compact_grid {
                FontRole::Ui12
            } else {
                FontRole::Ui12
            },
            if meta.extracted_url.is_some() {
                th.accent
            } else {
                th.text_primary
            },
            TextAlign::Left,
            false,
        );
    }
}

pub fn multi_select_bar_height(width: f32) -> f32 {
    if width >= 480.0 {
        34.0
    } else {
        62.0
    }
}

fn multi_sep_label<'a>(lang: &str, sep: &str) -> &'a str {
    match sep {
        " " => tr(lang, "MultiSepSpace"),
        ", " => tr(lang, "MultiSepComma"),
        _ => tr(lang, "MultiSepNewline"),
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
    let count = st.external_batch_items.len();
    let emerald = Rgba::new(0x10, 0xB9, 0x81, 255);
    c.fill_rounded(rect, 8.0, Rgba::new(0x10, 0xB9, 0x81, 28));
    c.stroke_rounded(rect.inset(0.5), 8.0, 1.0, Rgba::new(0x10, 0xB9, 0x81, 125));

    // Active green pulse dot + count title
    c.fill_circle(rect.x + 12.0, rect.y + rect.h * 0.5, 4.0, emerald);
    let title = tr_fmt1(&lang, "ExtBatchTitle", count);
    let btns_w = if rect.w >= 480.0 { 200.0 } else { 148.0 };
    c.draw_text(
        &title,
        RectF::new(rect.x + 22.0, rect.y, (rect.w - btns_w - 28.0).max(40.0), rect.h),
        FontRole::Ui115Med,
        emerald,
        TextAlign::Left,
        true,
    );

    let bh = 22.0;
    let by = rect.y + (rect.h - bh) * 0.5;
    let gap = 4.0;
    let stop_w = if rect.w >= 480.0 { 54.0 } else { 44.0 };
    let queue_w = if rect.w >= 480.0 { 56.0 } else { 44.0 };
    let copy_w = if rect.w >= 480.0 { 74.0 } else { 48.0 };

    let stop_r = RectF::new(rect.x + rect.w - 6.0 - stop_w, by, stop_w, bh);
    let queue_r = RectF::new(stop_r.x - gap - queue_w, by, queue_w, bh);
    let copy_r = RectF::new(queue_r.x - gap - copy_w, by, copy_w, bh);

    draw_pill_btn(
        c,
        st,
        th,
        copy_r,
        if rect.w >= 480.0 {
            tr(&lang, "MultiCopyMerged")
        } else {
            tr(&lang, "MenuCopy")
        },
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
        queue_r,
        tr(&lang, "MultiQueueBtn"),
        false,
        false,
        false,
        hover_pt.map(|(x, y)| queue_r.contains(x, y)).unwrap_or(false),
        UiAction::ExternalBatchQueue,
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
    let sep_lbl = multi_sep_label(&lang, &st.settings_mgr.settings.multi_copy_separator);
    let count_lbl = tr_fmt1(&lang, "MultiSelectedCount", count);

    c.fill_rounded(rect, 8.0, th.accent_soft);
    c.stroke_rounded(rect.inset(0.5), 8.0, 1.0, th.accent.with_alpha_override(105));

    if rect.w >= 480.0 {
        // Wide single-row layout (Centered mode)
        let bh = 22.0;
        let by = rect.y + (rect.h - bh) * 0.5;
        c.draw_text(
            &count_lbl,
            RectF::new(rect.x + 10.0, rect.y, 108.0, rect.h),
            FontRole::Ui115Med,
            th.accent,
            TextAlign::Left,
            true,
        );
        let sep_r = RectF::new(rect.x + 114.0, by, 54.0, bh);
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
        let del_r = RectF::new(cls_r.x - gap - 50.0, by, 50.0, bh);
        let q_r = RectF::new(del_r.x - gap - 54.0, by, 54.0, bh);
        let paste_r = RectF::new(q_r.x - gap - 78.0, by, 78.0, bh);
        let copy_r = RectF::new(paste_r.x - gap - 78.0, by, 78.0, bh);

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
        // Compact 2-row layout (Sidebar mode, ~316px wide, zero clipping)
        let row1_y = rect.y + 5.0;
        let row1_h = 22.0;
        c.draw_text(
            &count_lbl,
            RectF::new(rect.x + 10.0, row1_y, rect.w - 102.0, row1_h),
            FontRole::Ui115Med,
            th.accent,
            TextAlign::Left,
            true,
        );
        let cls_r = RectF::new(rect.x + rect.w - 6.0 - 22.0, row1_y, 22.0, row1_h);
        let sep_r = RectF::new(cls_r.x - 5.0 - 52.0, row1_y, 52.0, row1_h);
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

        // Row 2: 4 proportional action buttons
        let row2_y = rect.y + 32.0;
        let row2_h = 24.0;
        let pad = 6.0;
        let gap = 5.0;
        let iw = (rect.w - pad * 2.0 - gap * 3.0).max(120.0);
        let w_copy = (iw * 0.30).round();
        let w_paste = (iw * 0.30).round();
        let w_queue = (iw * 0.20).round();
        let w_del = (iw - w_copy - w_paste - w_queue).max(36.0);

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

pub fn draw_scrollbar(
    c: &Canvas<'_>,
    th: &ThemeRuntime,
    track: RectF,
    scroll_y: f32,
    max_scroll: f32,
) {
    if max_scroll <= 1.0 || track.h < 24.0 {
        return;
    }
    let total_h = track.h + max_scroll;
    let thumb_h = ((track.h / total_h) * track.h).clamp(24.0, track.h * 0.75);
    let ratio = (scroll_y / max_scroll).clamp(0.0, 1.0);
    let ty = track.y + (track.h - thumb_h) * ratio;
    c.fill_rounded(
        RectF::new(track.x + track.w - 4.5, ty, 3.0, thumb_h),
        1.5,
        th.text_secondary.with_alpha_override(95),
    );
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
    if radius > 0.5 {
        c.fill_rounded(bounds, radius, tint);
        c.stroke_rounded(bounds.inset(2.0), (radius - 2.0).max(2.0), 2.0, th.accent);
    } else {
        c.fill_rect(bounds, tint);
        c.stroke_rounded(bounds.inset(2.0), 4.0, 2.0, th.accent);
    }
    let hint = tr(lang, "DropZoneHint");
    let tw = (c.gfx.measure_text_width(hint, FontRole::Ui115Med) + 44.0).clamp(160.0, bounds.w - 32.0);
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

pub fn draw_toast(c: &Canvas<'_>, st: &mut AppState, th: &ThemeRuntime, bounds: RectF) {
    let Some(msg) = st.active_toast().map(|s| s.to_string()) else {
        return;
    };
    let tw = (c.gfx.measure_text_width(&msg, FontRole::Ui115Med) + 28.0).clamp(80.0, bounds.w - 40.0);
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

pub trait RgbaAlphaExt {
    fn with_alpha_override(self, a: u8) -> Rgba;
}

impl RgbaAlphaExt for Rgba {
    fn with_alpha_override(self, a: u8) -> Rgba {
        Rgba::new(self.r, self.g, self.b, a)
    }
}
