use copybox_core::card_meta::{format_file_size, shorten_dir_path};
use copybox_core::i18n::{tr, tr_fmt1};
use copybox_core::models::{FileOutputMode, RichOutputMode};
use copybox_core::pinyin_search::extract_highlight_keyword;
use copybox_core::theme::Rgba;

use crate::gfx::{Canvas, FontRole, RectF, TextAlign};
use crate::icons::{draw_icon, IconKind};
use crate::sidebar_view::{
    draw_active_overlay, draw_custom_search_toolbar_btn, draw_hotkeys_content,
    draw_inline_customize_btn, draw_settings_content, draw_snippets_view, toolbar_button_meta,
};
use crate::state::{ActiveOverlay, AppState, FocusedField, ScrollbarTarget, SidebarView, UiAction};
use crate::widgets::{
    custom_card_title, draw_card_drag_ghost, draw_clipboard_empty_state,
    draw_cursor_custom_pos_picker_overlay, draw_drop_hover_overlay, draw_external_batch_bar,
    draw_hover_tooltip, draw_icon_btn, draw_linked_snippets_strip, draw_multi_select_bar,
    draw_paste_queue_bar, draw_pill_btn, draw_resize_badge, draw_scroll_to_top_btn,
    draw_scrollbar, draw_source_app_icon, draw_text_input, draw_toast,
    draw_update_available_banner, draw_window_chrome, draw_window_chrome_bottom_rounded,
    external_batch_bar_height, linked_snippets_strip_height, multi_select_bar_height,
    paste_queue_bar_height, RgbaAlphaExt, ThemeRuntime,
};

pub const MINIMAL_RAIL_W: f32 = 40.0;
const ROW_PAD_L: f32 = 15.0;
const ROW_RIGHT_RESERVE_WITH_ICON: f32 = 52.0; // 16px app icon + 4px gap + 18px `⋮` button + 14px card inset
const ROW_RIGHT_RESERVE_NO_ICON: f32 = 32.0; // 18px `⋮` button + 14px card inset
const SENSITIVE_EYE_EXTRA_RESERVE: f32 = 22.0;
const ROW_PAD_V: f32 = 8.0; // 2.5px top/bottom inter-card gap + 5.5px crisp interior breathing room
const IMG_MAX_H: f32 = 114.0;
const FILE_IMG_MAX_H: f32 = 74.0;
const MINIMAL_SB_RESERVE: f32 = 11.0;

fn minimal_right_reserve(show_source_icon: bool, is_sensitive: bool) -> f32 {
    let base = if show_source_icon {
        ROW_RIGHT_RESERVE_WITH_ICON
    } else {
        ROW_RIGHT_RESERVE_NO_ICON
    };
    if is_sensitive {
        base + SENSITIVE_EYE_EXTRA_RESERVE
    } else {
        base
    }
}

fn minimal_file_mode_bar_h(ui_sc: f32) -> f32 {
    (20.0 * ui_sc).round().clamp(20.0, 25.0)
}

/// Pure-RAM O(1) initial row-height estimator (zero disk stat, zero DirectWrite COM layout,
/// zero card_visual_cache churn). Keeps opening & resizing 1000-5000 item lists under 0.3ms!
fn estimate_minimal_row_height_fast(
    st: &AppState,
    idx: usize,
    row_w: f32,
    font_sc: f32,
    ui_sc: f32,
) -> f32 {
    let Some(item) = st.cards.get(idx) else {
        return 36.0;
    };
    let bar_h = minimal_file_mode_bar_h(ui_sc);
    let title_extra = if custom_card_title(item).is_some() {
        (16.0 * ui_sc).clamp(15.0, 20.0) + 2.0
    } else {
        0.0
    };

    if item.is_image() {
        return (ROW_PAD_V * 2.0 + title_extra + 96.0).ceil();
    }
    if item.is_file() {
        if let Some(fm) = st.file_meta_cache.get(&item.id) {
            if fm.is_single_local_image() {
                let name_h = (15.5 * ui_sc).clamp(14.5, 19.0);
                return (ROW_PAD_V * 2.0 + title_extra + 62.0 + 4.0 + name_h + 5.0 + bar_h).ceil();
            }
        }
        let line1_h = (17.5 * font_sc).clamp(16.0, 22.0);
        return (ROW_PAD_V * 2.0 + title_extra + line1_h + 6.0 + bar_h).ceil();
    }

    let is_code = item.is_code();
    let line_h = if is_code {
        (11.0 * font_sc * 1.38).max(11.0 * font_sc + 3.0)
    } else {
        (12.0 * font_sc * 1.42).max(12.0 * font_sc + 3.0)
    };
    let base_right_reserve = minimal_right_reserve(
        st.settings_mgr.settings.minimal_show_source_icon,
        false,
    );
    let body_w = (row_w - ROW_PAD_L - base_right_reserve).max(80.0);
    let approx_char_w = (if is_code { 6.8 } else { 6.6 }) * font_sc;
    let cols_per_line = (body_w / approx_char_w).max(12.0);

    let mut lines = 1usize;
    let mut cur_cols = 0.0f32;
    for ch in item.content.trim().chars().take(180) {
        if ch == '\n' {
            lines += 1;
            cur_cols = 0.0;
            if lines >= 3 {
                break;
            }
        } else if ch != '\r' {
            cur_cols += if ch.is_ascii() { 1.0 } else { 1.95 };
            if cur_cols > cols_per_line {
                lines += 1;
                cur_cols = if ch.is_ascii() { 1.0 } else { 1.95 };
                if lines >= 3 {
                    break;
                }
            }
        }
    }
    let text_h = (lines.clamp(1, 3) as f32 * line_h).ceil();
    let rich_extra = if item.has_rich_formats() {
        5.0 + minimal_file_mode_bar_h(ui_sc)
    } else {
        0.0
    };
    (ROW_PAD_V * 2.0 + title_extra + text_h + rich_extra)
        .ceil()
        .max(34.0)
}

/// Exact DirectWrite + file-meta row-height measurement invoked lazily ONLY for rows inside
/// (or immediately adjacent to) the live viewport.
fn measure_minimal_row_height_exact(
    c: &Canvas<'_>,
    st: &mut AppState,
    idx: usize,
    row_w: f32,
) -> f32 {
    let font_sc = c.gfx.font_scale;
    let ui_sc = c.gfx.ui_font_scale;
    let bar_h = minimal_file_mode_bar_h(ui_sc);

    st.ensure_file_meta_for_card(idx);
    let Some(visual) = st.get_or_build_card_visual(idx) else {
        return 38.0;
    };
    let item = &st.cards[idx];
    let item_id = item.id;
    let item_is_image = item.is_image();
    let item_is_file = item.is_file();
    let item_has_rich = item.has_rich_formats();
    let has_file_meta = st.file_meta_cache.contains_key(&item_id);
    let item_is_code = item.is_code();
    let is_sensitive = visual.sensitive.is_some();
    let show_source_icon = st.settings_mgr.settings.minimal_show_source_icon;
    let right_reserve = minimal_right_reserve(show_source_icon, is_sensitive);
    let body_w = (row_w - ROW_PAD_L - right_reserve).max(70.0);

    let title_extra = if visual.custom_title.is_some() {
        (16.0 * ui_sc).clamp(15.0, 20.0) + 2.0
    } else {
        0.0
    };

    if item_is_image {
        let img_h = if let Some((iw, ih)) = visual.image_dims {
            if iw > 0 && ih > 0 {
                let scale = (body_w / iw as f32).min(IMG_MAX_H / ih as f32).min(1.0);
                (ih as f32 * scale).clamp(34.0, IMG_MAX_H)
            } else {
                86.0
            }
        } else {
            86.0
        };
        return (ROW_PAD_V * 2.0 + title_extra + img_h).ceil();
    }

    if item_is_file || has_file_meta {
        let mode_bar_extra = if item_is_file { 5.0 + bar_h } else { 0.0 };
        let is_single_img = st
            .file_meta_cache
            .get(&item_id)
            .map(|fm| fm.is_single_local_image())
            .unwrap_or(false);
        if is_single_img {
            let thumb_h = if let Some((iw, ih)) = visual.image_dims {
                if iw > 0 && ih > 0 {
                    let scale = (body_w / iw as f32)
                        .min(FILE_IMG_MAX_H / ih as f32)
                        .min(1.0);
                    (ih as f32 * scale).clamp(38.0, FILE_IMG_MAX_H)
                } else {
                    60.0
                }
            } else {
                60.0
            };
            let name_h = (15.5 * ui_sc).clamp(14.5, 19.0);
            return (ROW_PAD_V * 2.0 + title_extra + thumb_h + 4.0 + name_h + mode_bar_extra)
                .ceil();
        }
        let line1_h = (17.5 * font_sc).clamp(16.0, 22.0);
        return (ROW_PAD_V * 2.0
            + title_extra
            + line1_h
            + if item_is_file { 6.0 + bar_h } else { 0.0 })
        .ceil();
    }

    if visual.meta.color_swatch.is_some() {
        return (ROW_PAD_V * 2.0 + title_extra + (19.0 * font_sc).clamp(18.0, 24.0)).ceil();
    }

    let is_masked = is_sensitive
        && st.settings_mgr.settings.auto_mask_sensitive_data
        && !st.revealed_masks.contains(&item_id);
    if is_masked {
        return (ROW_PAD_V * 2.0 + title_extra + 22.0).ceil();
    }

    let role = if item_is_code {
        FontRole::Mono11
    } else {
        FontRole::Ui12
    };
    let line_h = if item_is_code {
        (11.0 * font_sc * 1.38).max(11.0 * font_sc + 3.0)
    } else {
        (12.0 * font_sc * 1.42).max(12.0 * font_sc + 3.0)
    };
    let max_text_h = (line_h * 3.0).ceil();
    let measured = c
        .gfx
        .measure_text_height(&visual.preview_snippet, role, body_w);
    let text_h = measured.clamp(line_h, max_text_h);
    let rich_extra = if item_has_rich { 5.0 + bar_h } else { 0.0 };
    (ROW_PAD_V * 2.0 + title_extra + text_h + rich_extra)
        .ceil()
        .max(34.0)
}

fn ensure_minimal_layout_estimated(c: &Canvas<'_>, st: &mut AppState, row_w: f32) {
    let w_bucket = row_w.round() as u32;
    let fs_bits = c.gfx.font_scale.to_bits();
    let ui_fs_bits = c.gfx.ui_font_scale.to_bits();
    let auto_mask = st.settings_mgr.settings.auto_mask_sensitive_data;
    let show_source_icon = st.settings_mgr.settings.minimal_show_source_icon;
    let count = st.cards.len();
    if st.minimal_layout_ver == st.cards_version
        && st.minimal_layout_w_bits == w_bucket
        && st.minimal_layout_fs_bits == fs_bits
        && st.minimal_layout_ui_fs_bits == ui_fs_bits
        && st.minimal_layout_auto_mask == auto_mask
        && st.minimal_layout_show_source_icon == show_source_icon
        && st.minimal_row_heights.len() == count
        && st.minimal_row_offsets.len() == count
        && st.minimal_row_measured.len() == count
    {
        return;
    }
    st.minimal_row_heights.clear();
    st.minimal_row_offsets.clear();
    st.minimal_row_measured.clear();
    st.minimal_row_heights.reserve(count);
    st.minimal_row_offsets.reserve(count);
    st.minimal_row_measured.resize(count, false);

    let font_sc = c.gfx.font_scale;
    let ui_sc = c.gfx.ui_font_scale;
    let mut y = 0.0f32;
    for idx in 0..count {
        let h = estimate_minimal_row_height_fast(st, idx, row_w, font_sc, ui_sc);
        st.minimal_row_offsets.push(y);
        st.minimal_row_heights.push(h);
        y += h;
    }
    st.minimal_total_h = y + 6.0;
    st.minimal_grid_cols = 0; // force multi-column prefix cache rebuild if active
    st.minimal_layout_ver = st.cards_version;
    st.minimal_layout_w_bits = w_bucket;
    st.minimal_layout_fs_bits = fs_bits;
    st.minimal_layout_ui_fs_bits = ui_fs_bits;
    st.minimal_layout_auto_mask = auto_mask;
    st.minimal_layout_show_source_icon = show_source_icon;
}

/// Cached multi-column row-height & prefix-sum builder for Top-Docked Minimal Grid.
/// Reuses existing `Vec` storage so steady-state frames do ZERO O(N) heap allocations!
fn ensure_minimal_grid_layout(st: &mut AppState, cols: usize) {
    let count = st.cards.len();
    let rows = (count + cols - 1) / cols;
    if st.minimal_grid_cols == cols
        && st.minimal_grid_row_heights.len() == rows
        && st.minimal_grid_row_offsets.len() == rows
    {
        return;
    }
    st.minimal_grid_row_heights.clear();
    st.minimal_grid_row_offsets.clear();
    if st.minimal_grid_row_heights.capacity() < rows {
        st.minimal_grid_row_heights
            .reserve(rows - st.minimal_grid_row_heights.capacity());
    }
    if st.minimal_grid_row_offsets.capacity() < rows {
        st.minimal_grid_row_offsets
            .reserve(rows - st.minimal_grid_row_offsets.capacity());
    }
    let mut acc_y = 2.0f32;
    for r_idx in 0..rows {
        let start = r_idx * cols;
        let end = (start + cols).min(count);
        let mut max_h = 44.0f32;
        for i in start..end {
            let h = st.minimal_row_heights[i];
            if h > max_h {
                max_h = h;
            }
        }
        st.minimal_grid_row_offsets.push(acc_y);
        st.minimal_grid_row_heights.push(max_h);
        acc_y += max_h;
    }
    st.minimal_grid_total_h = acc_y + 6.0;
    st.minimal_grid_cols = cols;
}

/// Lazily refines exact DirectWrite & file-meta heights ONLY for visible rows in Top-Docked
/// multi-column Minimal mode, updating `minimal_grid_row_*` in place with scroll compensation.
fn refine_visible_minimal_grid_rows(
    c: &Canvas<'_>,
    st: &mut AppState,
    cols: usize,
    col_w: f32,
    viewport_h: f32,
) {
    let count = st.cards.len();
    let rows = st.minimal_grid_row_offsets.len();
    if count == 0 || rows == 0 {
        return;
    }
    let visible_top = st.list_scroll_y;
    let visible_bot = st.list_scroll_y + viewport_h;
    let first_row = st
        .minimal_grid_row_offsets
        .partition_point(|&off| off < visible_top)
        .saturating_sub(1);
    let mut last_row = first_row;
    while last_row < rows && st.minimal_grid_row_offsets[last_row] <= visible_bot + 120.0 {
        last_row += 1;
    }
    let row_start = first_row.saturating_sub(1);
    let row_end = (last_row + 2).min(rows);

    let mut any_row_changed = false;
    let mut above_delta = 0.0f32;
    for r_idx in row_start..row_end {
        let start = r_idx * cols;
        let end = (start + cols).min(count);
        for idx in start..end {
            if st.minimal_row_measured[idx] {
                continue;
            }
            let exact_h = measure_minimal_row_height_exact(c, st, idx, col_w);
            st.minimal_row_measured[idx] = true;
            st.minimal_row_heights[idx] = exact_h;
        }
        let mut new_max = 44.0f32;
        for idx in start..end {
            if st.minimal_row_heights[idx] > new_max {
                new_max = st.minimal_row_heights[idx];
            }
        }
        let old_max = st.minimal_grid_row_heights[r_idx];
        let diff = new_max - old_max;
        if diff.abs() > 0.5 {
            st.minimal_grid_row_heights[r_idx] = new_max;
            any_row_changed = true;
            if r_idx < first_row {
                above_delta += diff;
            }
        }
    }
    if any_row_changed {
        let mut acc = if row_start == 0 {
            2.0
        } else {
            st.minimal_grid_row_offsets[row_start - 1] + st.minimal_grid_row_heights[row_start - 1]
        };
        for r_idx in row_start..rows {
            st.minimal_grid_row_offsets[r_idx] = acc;
            acc += st.minimal_grid_row_heights[r_idx];
        }
        st.minimal_grid_total_h = acc + 6.0;
        if above_delta.abs() > 0.5 && st.list_scroll_y > 0.0 {
            st.list_scroll_y = (st.list_scroll_y + above_delta).max(0.0);
        }
    }
    // Keep layout version synchronized when lazy file-meta inspection bumps `cards_version`
    st.minimal_layout_ver = st.cards_version;
}

/// Lazily refines row heights ONLY for rows intersecting the live viewport (+ small prefetch margin),
/// adjusting suffix offsets in-place and compensating `list_scroll_y` for rows above the top edge.
fn refine_visible_minimal_rows(
    c: &Canvas<'_>,
    st: &mut AppState,
    row_w: f32,
    viewport_h: f32,
) {
    let count = st.cards.len();
    if count == 0 {
        return;
    }
    let visible_top = st.list_scroll_y;
    let visible_bot = st.list_scroll_y + viewport_h;
    let first_vis = st
        .minimal_row_offsets
        .partition_point(|&off| off < visible_top)
        .saturating_sub(1);
    let mut last_vis = first_vis;
    while last_vis < count && st.minimal_row_offsets[last_vis] <= visible_bot + 120.0 {
        last_vis += 1;
    }
    let range_start = first_vis.saturating_sub(2);
    let range_end = (last_vis + 4).min(count);

    let mut any_changed = false;
    let mut above_delta = 0.0f32;
    for idx in range_start..range_end {
        if st.minimal_row_measured[idx] {
            continue;
        }
        let exact_h = measure_minimal_row_height_exact(c, st, idx, row_w);
        st.minimal_row_measured[idx] = true;
        let old_h = st.minimal_row_heights[idx];
        let diff = exact_h - old_h;
        if diff.abs() > 0.5 {
            st.minimal_row_heights[idx] = exact_h;
            any_changed = true;
            if idx < first_vis {
                above_delta += diff;
            }
        }
    }
    if any_changed {
        let mut acc = if range_start == 0 {
            0.0
        } else {
            st.minimal_row_offsets[range_start - 1] + st.minimal_row_heights[range_start - 1]
        };
        for i in range_start..count {
            st.minimal_row_offsets[i] = acc;
            acc += st.minimal_row_heights[i];
        }
        st.minimal_total_h = acc + 6.0;
        if above_delta.abs() > 0.5 && st.list_scroll_y > 0.0 {
            st.list_scroll_y = (st.list_scroll_y + above_delta).max(0.0);
        }
    }
    // Keep layout version synchronized when lazy file-meta inspection bumps `cards_version`
    // inside this exact refinement pass so the next frame doesn't wipe all 1k-5k row heights!
    st.minimal_layout_ver = st.cards_version;
}

pub fn render_minimal(
    c: &mut Canvas<'_>,
    st: &mut AppState,
    dip_w: f32,
    dip_h: f32,
    hover_pt: Option<(f32, f32)>,
) {
    st.hit_zones.clear();
    st.hit_clip_stack.clear();
    st.active_scrollbars.clear();
    st.text_field_layouts.clear();
    st.card_rects.clear();
    st.list_viewport = RectF::default();
    st.snippet_list_viewport = RectF::default();
    st.pills_rect = RectF::default();
    st.snippet_pills_rect = RectF::default();
    st.tags_rect = RectF::default();
    st.hovered_card_idx = None;
    st.hovered_card_rect = None;

    let th = ThemeRuntime::from_state(st);
    let bounds = RectF::new(0.0, 0.0, dip_w, dip_h);
    let is_floating = !st.settings_mgr.settings.is_sidebar_mode();
    let is_top_dock = st.settings_mgr.settings.is_sidebar_top_dock();
    let corner_r = if is_floating || is_top_dock { 12.0 } else { 0.0 };

    if is_top_dock {
        draw_window_chrome_bottom_rounded(c, st, &th, bounds, corner_r);
    } else {
        draw_window_chrome(c, st, &th, bounds, corner_r);
    }

    let rail_r = RectF::new(0.0, 0.0, MINIMAL_RAIL_W, dip_h);
    let right_r = RectF::new(
        MINIMAL_RAIL_W,
        0.0,
        (dip_w - MINIMAL_RAIL_W).max(80.0),
        dip_h,
    );

    // Subtle left rail fill clipped cleanly to left slice so floating / top-docked 12px R-corners stay razor sharp
    c.push_clip(rail_r);
    let rail_bg = if th.spec.is_light {
        th.header_bg
    } else {
        Rgba::new(
            th.header_bg.r.saturating_sub(4),
            th.header_bg.g.saturating_sub(4),
            th.header_bg.b.saturating_sub(4),
            th.header_bg.a,
        )
    };
    if is_top_dock {
        c.fill_bottom_rounded(
            RectF::new(0.0, 0.0, MINIMAL_RAIL_W + corner_r, dip_h),
            corner_r,
            rail_bg,
        );
    } else if corner_r > 0.5 {
        c.fill_rounded(
            RectF::new(0.0, 0.0, MINIMAL_RAIL_W + corner_r, dip_h),
            corner_r,
            rail_bg,
        );
    } else {
        c.fill_rect(rail_r, rail_bg);
    }
    c.pop_clip();
    c.draw_line(
        MINIMAL_RAIL_W - 0.5,
        0.0,
        MINIMAL_RAIL_W - 0.5,
        dip_h,
        1.0,
        th.border.with_alpha_override(130),
    );

    if is_floating {
        // Dragging any empty space on the left rail smoothly moves the floating minimal window
        st.push_hit(rail_r, UiAction::DragWindowHeader, false);
    }

    let base_hover = if st.overlay != ActiveOverlay::None {
        None
    } else {
        hover_pt
    };

    let active_shown_on_rail = draw_left_icon_rail(c, st, &th, rail_r, base_hover);

    match st.sidebar_view {
        SidebarView::Settings | SidebarView::Hotkeys => {
            draw_minimal_settings_or_hotkeys(c, st, &th, right_r, corner_r, base_hover);
        }
        SidebarView::Snippets => {
            // Keep bottom safe breathing inset so floating/top-docked 12px bottom-right R-corner is never clipped
            let sn_r = if corner_r > 0.5 {
                RectF::new(right_r.x, right_r.y + 2.0, right_r.w, (right_r.h - 8.0).max(40.0))
            } else {
                right_r
            };
            draw_snippets_view(c, st, &th, sn_r, base_hover, is_top_dock && right_r.w >= 580.0);
        }
        SidebarView::Clipboard | SidebarView::Actions => {
            draw_minimal_clipboard_feed(c, st, &th, right_r, base_hover, active_shown_on_rail);
        }
    }

    // Shared overlays, interactive custom position picker, DnD highlight, toast & tooltips
    draw_active_overlay(c, st, &th, bounds, hover_pt);
    draw_cursor_custom_pos_picker_overlay(c, st, &th, bounds, corner_r, hover_pt);
    draw_drop_hover_overlay(c, st, &th, bounds, corner_r);
    draw_resize_badge(c, st, &th, bounds);
    // Keep drag ghost strictly inside the right feed pane so it never covers the left icon rail
    draw_card_drag_ghost(c, st, &th, right_r);
    draw_toast(c, st, &th, bounds, hover_pt);
    draw_hover_tooltip(c, st, &th, bounds, hover_pt);

    if is_top_dock {
        let grip_w = 36.0;
        let grip_r = RectF::new(
            right_r.x + (right_r.w - grip_w) * 0.5,
            dip_h - 5.5,
            grip_w,
            3.0,
        );
        c.fill_rounded(grip_r, 1.5, th.text_secondary.with_alpha_override(95));
        c.stroke_bottom_rounded(bounds.inset(0.5), corner_r - 0.5, 1.0, th.border);
    } else if is_floating {
        c.stroke_rounded(bounds.inset(0.5), corner_r - 0.5, 1.0, th.border);
    }
}

enum RailVisual {
    Icon(IconKind),
    Glyph(String),
}

#[allow(clippy::too_many_arguments)]
fn draw_rail_visual_btn(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    r: RectF,
    visual: RailVisual,
    active: bool,
    dot_accent: bool,
    hover_pt: Option<(f32, f32)>,
    action: UiAction,
) {
    let hovered = hover_pt.map(|(x, y)| r.contains(x, y)).unwrap_or(false);
    let rad = (r.w * 0.25).clamp(5.0, 7.0);
    if active {
        c.fill_rounded(r, rad, th.accent_soft);
        let ind_h = (r.h * 0.5).clamp(10.0, 14.0);
        c.fill_rounded(
            RectF::new(0.0, r.y + (r.h - ind_h) * 0.5, 2.5, ind_h),
            1.25,
            th.accent,
        );
    } else if hovered {
        c.fill_rounded(r, rad, th.card_hover);
    }
    let col = if active {
        th.accent
    } else if hovered {
        th.text_primary
    } else {
        th.text_secondary
    };
    match visual {
        RailVisual::Icon(icon) => {
            let inset = ((r.w - 15.0) * 0.5).clamp(4.0, 6.5);
            draw_icon(c, icon, r.inset(inset), col);
        }
        RailVisual::Glyph(glyph) => {
            let is_tiny = r.w <= 23.5;
            let badge_r = r.inset(if is_tiny { 2.0 } else { 3.5 });
            c.stroke_rounded(
                badge_r,
                if is_tiny { 3.5 } else { 4.5 },
                1.0,
                if active {
                    th.accent.with_alpha_override(185)
                } else {
                    th.border.with_alpha_override(175)
                },
            );
            c.draw_text(
                &glyph,
                badge_r,
                if is_tiny { FontRole::Ui10 } else { FontRole::Ui105 },
                col,
                TextAlign::Center,
                true,
            );
        }
    }
    if dot_accent {
        c.fill_circle(r.x + r.w - 5.0, r.y + 5.0, 2.3, th.accent);
    }
    st.push_hit(r, action, true);
}

#[allow(clippy::too_many_arguments)]
fn draw_rail_btn(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    r: RectF,
    icon: IconKind,
    active: bool,
    dot_accent: bool,
    hover_pt: Option<(f32, f32)>,
    action: UiAction,
) {
    draw_rail_visual_btn(
        c,
        st,
        th,
        r,
        RailVisual::Icon(icon),
        active,
        dot_accent,
        hover_pt,
        action,
    );
}

struct MinimalRailLayout {
    bs: f32,
    top_y: f32,
    top_div_y: f32,
    mid_top: f32,
    mid_limit: f32,
    bot_div_y: f32,
    more_y: f32,
    pin_y: f32,
    exit_y: f32,
    ideal_step: f32,
    max_fit: usize,
}

/// Shared responsive rail geometry so button spacing, breathing whitespace, and overflow-category
/// detection stay strictly aligned across every window height.
fn compute_minimal_rail_layout(rail_h: f32) -> MinimalRailLayout {
    let (bs, top_y, div_gap, bot_gap, ideal_gap, min_breath_gap) = if rail_h >= 400.0 {
        (28.0f32, 10.0f32, 9.0f32, 6.0f32, 9.0f32, 32.0f32)
    } else if rail_h >= 320.0 {
        (24.0f32, 6.0f32, 6.0f32, 4.0f32, 5.0f32, 14.0f32)
    } else {
        (22.0f32, 5.0f32, 4.0f32, 3.0f32, 3.0f32, 6.0f32)
    };

    let top_div_y = top_y + bs + div_gap;
    let exit_y = (rail_h - top_y - bs).max(top_div_y + 18.0);
    let pin_y = (exit_y - bot_gap - bs).max(top_div_y + 12.0);
    let more_y = (pin_y - bot_gap - bs).max(top_div_y + 6.0);
    let bot_div_y = (more_y - div_gap).max(top_div_y + 2.0);
    let mid_top = top_div_y + div_gap;
    let hard_limit = (bot_div_y - div_gap).max(mid_top);
    let breath_limit = (bot_div_y - min_breath_gap).max(mid_top);

    let min_step = bs + (ideal_gap * 0.5).max(3.0);
    let breath_avail = (breath_limit - mid_top).max(0.0);
    let breath_fit = if breath_avail >= bs {
        1 + ((breath_avail - bs) / min_step).floor() as usize
    } else {
        0
    };
    let (mid_limit, max_fit) = if breath_fit >= 3 {
        (breath_limit, breath_fit)
    } else {
        let hard_avail = (hard_limit - mid_top).max(0.0);
        let hard_fit = if hard_avail >= bs {
            1 + ((hard_avail - bs) / (bs + 2.0)).floor() as usize
        } else {
            0
        };
        (hard_limit, hard_fit)
    };

    MinimalRailLayout {
        bs,
        top_y,
        top_div_y,
        mid_top,
        mid_limit,
        bot_div_y,
        more_y,
        pin_y,
        exit_y,
        ideal_step: bs + ideal_gap,
        max_fit,
    }
}

fn draw_left_icon_rail(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    rail_r: RectF,
    hover_pt: Option<(f32, f32)>,
) -> bool {
    let in_settings = matches!(
        st.sidebar_view,
        SidebarView::Settings | SidebarView::Hotkeys
    );
    let in_snippets = st.sidebar_view == SidebarView::Snippets;
    let in_clip = !in_settings && !in_snippets;
    let active_cat = st.active_category.clone();
    let search_open = st.minimal_search_open
        || !st.search_input.text.is_empty()
        || st.focused == FocusedField::Search;

    let lay = compute_minimal_rail_layout(rail_r.h);
    let bs = lay.bs;
    let bx = rail_r.x + (rail_r.w - bs) * 0.5;

    // 1. Top single primary utility: Search (or Back when inside Settings / Hotkeys)
    let top_r = RectF::new(bx, lay.top_y, bs, bs);
    if in_settings {
        let back_act = if st.sidebar_view == SidebarView::Hotkeys {
            UiAction::CloseHotkeysView
        } else {
            UiAction::CloseSettings
        };
        draw_rail_btn(
            c,
            st,
            th,
            top_r,
            IconKind::Back,
            true,
            false,
            hover_pt,
            back_act,
        );
    } else {
        draw_rail_btn(
            c,
            st,
            th,
            top_r,
            IconKind::Search,
            in_clip && search_open,
            !st.search_input.text.is_empty(),
            hover_pt,
            UiAction::ToggleMinimalSearch,
        );
    }

    c.draw_line(
        rail_r.x + 11.0,
        lay.top_div_y,
        rail_r.x + rail_r.w - 11.0,
        lay.top_div_y,
        1.0,
        th.border.with_alpha_override(125),
    );

    // 2. Middle curated navigation: All + user-pinned Minimal rail categories (default: Image & File) + Tag/Filter + Snippets
    let pinned_cats = st.settings_mgr.settings.effective_minimal_rail_categories();
    let mut rail_cats: Vec<(RailVisual, String)> = Vec::with_capacity(pinned_cats.len());
    for cat in &pinned_cats {
        match cat.as_str() {
            "text" => rail_cats.push((RailVisual::Icon(IconKind::Note), cat.clone())),
            "link" => rail_cats.push((RailVisual::Icon(IconKind::Link), cat.clone())),
            "image" => rail_cats.push((RailVisual::Icon(IconKind::Image), cat.clone())),
            "file" => rail_cats.push((RailVisual::Icon(IconKind::Folder), cat.clone())),
            "code" => rail_cats.push((RailVisual::Icon(IconKind::Code), cat.clone())),
            "pinned" => rail_cats.push((RailVisual::Icon(IconKind::Pin), cat.clone())),
            other => {
                if let Some(cc) = st.settings_mgr.settings.find_custom_category(other) {
                    rail_cats.push((RailVisual::Glyph(cc.rail_glyph()), cat.clone()));
                }
            }
        }
    }

    let cat_budget = lay.max_fit.saturating_sub(3);
    let shown_cats: Vec<(RailVisual, String)> = rail_cats.into_iter().take(cat_budget).collect();
    let active_shown_on_rail =
        active_cat == "all" || shown_cats.iter().any(|(_, id)| id == &active_cat);
    let is_extra_cat = !active_shown_on_rail;

    let mut items: Vec<(RailVisual, bool, bool, UiAction)> = Vec::with_capacity(8);
    if lay.max_fit >= 2 {
        items.push((
            RailVisual::Icon(IconKind::Clipboard),
            in_clip && active_cat == "all",
            false,
            UiAction::SelectCategory("all".to_string()),
        ));
    }
    for (vis, id) in shown_cats {
        let is_act = in_clip && active_cat == id;
        items.push((vis, is_act, false, UiAction::SelectCategory(id)));
    }
    if lay.max_fit >= 3 {
        items.push((
            RailVisual::Icon(IconKind::Tag),
            in_clip && is_extra_cat,
            is_extra_cat,
            UiAction::OpenMinimalTagFilterMenu,
        ));
    }
    if lay.max_fit >= 1 {
        items.push((
            RailVisual::Icon(IconKind::Star),
            in_snippets,
            false,
            UiAction::SwitchTab(SidebarView::Snippets),
        ));
    }

    let n = items.len();
    let avail_mid = (lay.mid_limit - lay.mid_top).max(0.0);
    let step = if n <= 1 {
        bs
    } else {
        let max_step = (avail_mid - bs) / (n - 1) as f32;
        lay.ideal_step.min(max_step).max(bs + 2.0)
    };
    for (pos, (visual, active, dot, act)) in items.into_iter().enumerate() {
        let y = lay.mid_top + pos as f32 * step;
        if y + bs <= lay.mid_limit + 1.0 {
            draw_rail_visual_btn(
                c,
                st,
                th,
                RectF::new(bx, y, bs, bs),
                visual,
                active,
                dot,
                hover_pt,
                act,
            );
        }
    }

    // 3. Bottom divider + calm 3-button system cluster: `⋯` More (Quick tools / Settings) + Pin + Exit Minimal
    if lay.bot_div_y > lay.top_div_y + 12.0 {
        c.draw_line(
            rail_r.x + 11.0,
            lay.bot_div_y,
            rail_r.x + rail_r.w - 11.0,
            lay.bot_div_y,
            1.0,
            th.border.with_alpha_override(125),
        );
    }

    let any_tool_active = st
        .settings_mgr
        .settings
        .search_toolbar_buttons
        .iter()
        .any(|id| {
            matches!(
                id.as_str(),
                "multi_select"
                    | "external_batch"
                    | "scratchpad"
                    | "pause_monitor"
                    | "dnd_mode"
            ) && toolbar_button_meta(st, id)
                .map(|(_, act, _)| act)
                .unwrap_or(false)
        });
    let more_r = RectF::new(bx, lay.more_y, bs, bs);
    draw_rail_btn(
        c,
        st,
        th,
        more_r,
        IconKind::More,
        in_settings,
        any_tool_active,
        hover_pt,
        UiAction::OpenMinimalQuickToolsMenu,
    );

    let pin_r = RectF::new(bx, lay.pin_y, bs, bs);
    draw_rail_btn(
        c,
        st,
        th,
        pin_r,
        IconKind::Pin,
        st.is_pinned,
        false,
        hover_pt,
        UiAction::TogglePinWindow,
    );

    let exit_r = RectF::new(bx, lay.exit_y, bs, bs);
    draw_rail_btn(
        c,
        st,
        th,
        exit_r,
        IconKind::ExpandView,
        false,
        false,
        hover_pt,
        UiAction::ToggleMinimalUiMode,
    );
    active_shown_on_rail
}

fn draw_minimal_settings_or_hotkeys(
    c: &mut Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    right_r: RectF,
    corner_r: f32,
    hover_pt: Option<(f32, f32)>,
) {
    let lang = st.lang().to_string();
    let is_hotkeys = st.sidebar_view == SidebarView::Hotkeys;
    let is_floating = !st.settings_mgr.settings.is_sidebar_mode();
    let hdr_h = 40.0;
    let hdr_r = RectF::new(right_r.x, right_r.y, right_r.w, hdr_h);
    if is_floating && corner_r > 0.5 {
        c.push_clip(hdr_r);
        c.fill_top_rounded(
            RectF::new(right_r.x - corner_r, right_r.y, right_r.w + corner_r, hdr_h),
            corner_r,
            th.header_bg,
        );
        c.pop_clip();
    } else {
        c.fill_rect(hdr_r, th.header_bg);
    }
    c.draw_line(
        hdr_r.x,
        hdr_r.y + hdr_h - 0.5,
        hdr_r.x + hdr_r.w,
        hdr_r.y + hdr_h - 0.5,
        1.0,
        th.border,
    );
    if is_floating && corner_r > 0.5 {
        st.push_hit(hdr_r, UiAction::DragWindowHeader, false);
    }

    let hdr_title = if is_hotkeys {
        tr(&lang, "HotkeysSectionTitle")
    } else {
        tr(&lang, "SettingsTitle")
    };
    c.draw_text(
        hdr_title,
        RectF::new(hdr_r.x + 12.0, hdr_r.y, (hdr_r.w - 92.0).max(60.0), hdr_h),
        FontRole::Title13Semi,
        th.text_primary,
        TextAlign::Left,
        true,
    );

    if is_hotkeys {
        let rst_w = if lang == "en-US" { 58.0 } else { 68.0 };
        let rst_r = RectF::new(hdr_r.x + hdr_r.w - 10.0 - rst_w, hdr_r.y + 7.0, rst_w, 26.0);
        draw_pill_btn(
            c,
            st,
            th,
            rst_r,
            tr(&lang, "HotkeysResetAll"),
            false,
            false,
            false,
            hover_pt.map(|(x, y)| rst_r.contains(x, y)).unwrap_or(false),
            UiAction::ResetAllHotkeys,
        );
    } else {
        let ver_badge = format!("v{}", copybox_core::APP_DISPLAY_VERSION);
        let vw = (c.gfx.measure_text_width(&ver_badge, FontRole::Mono10) + 14.0).clamp(52.0, 86.0);
        let ver_r = RectF::new(
            hdr_r.x + hdr_r.w - 10.0 - vw,
            hdr_r.y + (hdr_h - 22.0) * 0.5,
            vw,
            22.0,
        );
        let ver_h = hover_pt.map(|(x, y)| ver_r.contains(x, y)).unwrap_or(false);
        c.fill_rounded(ver_r, 6.0, if ver_h { th.accent_soft } else { th.card_bg });
        c.stroke_rounded(
            ver_r.inset(0.5),
            6.0,
            1.0,
            if ver_h { th.accent } else { th.border },
        );
        c.draw_text(
            &ver_badge,
            ver_r,
            FontRole::Mono10,
            if ver_h { th.accent } else { th.text_secondary },
            TextAlign::Center,
            true,
        );
        st.push_hit(ver_r, UiAction::OpenGithubReleases, true);
    }

    let bot_pad = if corner_r > 0.5 { 6.0 } else { 0.0 };
    let body_r = RectF::new(
        right_r.x,
        right_r.y + hdr_h,
        right_r.w,
        (right_r.h - hdr_h - bot_pad).max(40.0),
    );
    if is_hotkeys {
        draw_hotkeys_content(c, st, th, body_r, hover_pt);
    } else {
        draw_settings_content(c, st, th, body_r, hover_pt);
    }
}

fn draw_minimal_clipboard_feed(
    c: &mut Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    area: RectF,
    hover_pt: Option<(f32, f32)>,
    active_shown_on_rail: bool,
) {
    let lang = st.lang();
    let is_floating = !st.settings_mgr.settings.is_sidebar_mode();
    let mut y = area.y + if is_floating { 4.0 } else { 0.0 };

    // On-demand slim search strip + user-customized quick action buttons (0px wasted when idle!)
    let show_search = st.minimal_search_open
        || !st.search_input.text.is_empty()
        || st.focused == FocusedField::Search;
    if show_search {
        let search_r = RectF::new(area.x + 8.0, y + 5.0, (area.w - 16.0).max(80.0), 28.0);
        let search_state = st.search_input.clone();
        draw_text_input(
            c,
            st,
            th,
            search_r,
            FocusedField::Search,
            &search_state,
            tr(&lang, "MinimalSearchPlaceholder"),
            Some(IconKind::Search),
            false,
        );
        let close_r = RectF::new(search_r.x + search_r.w - 23.0, search_r.y + 4.0, 20.0, 20.0);
        let close_h = hover_pt.map(|(hx, hy)| close_r.contains(hx, hy)).unwrap_or(false);
        let close_act = if search_state.text.is_empty() {
            UiAction::ToggleMinimalSearch
        } else {
            UiAction::ClearSearch
        };
        draw_icon_btn(
            c,
            st,
            th,
            close_r,
            IconKind::Close,
            false,
            false,
            close_h,
            close_act,
        );
        y += 37.0;

        // Show user-customized quick action buttons + inline `✎` customize trigger inside Minimal's
        // expanded search drawer when vertical height allows (>= 380 DIP); tiny windows still have the rail ⚡ menu.
        let quick_btns: Vec<String> = st.settings_mgr.settings.search_toolbar_buttons.clone();
        if area.h >= 380.0 {
            let bw = 24.0;
            let bh = 23.0;
            let gap = 4.0;
            let mut bx = area.x + 8.0;
            let max_x = area.x + area.w - 8.0;
            for btn_id in &quick_btns {
                if btn_id == "density" {
                    continue;
                }
                if bx + bw > max_x + 0.5 && bx > area.x + 8.0 {
                    bx = area.x + 8.0;
                    y += bh + 3.0;
                }
                let br = RectF::new(bx, y + 1.0, bw, bh);
                draw_custom_search_toolbar_btn(c, st, th, br, btn_id, hover_pt);
                bx += bw + gap;
            }
            if bx + 22.0 > max_x + 0.5 && bx > area.x + 8.0 {
                bx = area.x + 8.0;
                y += bh + 3.0;
            }
            draw_inline_customize_btn(
                c,
                st,
                th,
                RectF::new(bx, y + 1.5, 22.0, bh - 1.0),
                hover_pt,
                UiAction::OpenManageToolbarButtonsOverlay,
            );
            y += bh + 6.0;
        }
        c.draw_line(
            area.x + 6.0,
            y - 0.5,
            area.x + area.w - 6.0,
            y - 0.5,
            1.0,
            th.border.with_alpha_override(125),
        );
    }

    // Active tag / extended / custom category ribbon when selected filter isn't directly on the rail
    let active_cat = st.active_category.clone();
    let extra_filter_label = if let Some(tag) = active_cat.strip_prefix("tag:") {
        Some(format!("#{tag}"))
    } else if active_cat == "color" {
        Some(tr(&lang, "MinimalTagMenuColor").to_string())
    } else if active_cat != "all" && !active_shown_on_rail {
        st.settings_mgr
            .settings
            .resolve_category_label(lang, &active_cat)
            .or_else(|| Some(active_cat.clone()))
    } else {
        None
    };
    if let Some(lbl) = extra_filter_label {
        let strip_h = 24.0;
        let strip_r = RectF::new(area.x + 6.0, y + 2.0, (area.w - 12.0).max(60.0), strip_h - 2.0);
        c.fill_rounded(strip_r, 6.0, th.accent_soft.with_alpha_override(32));
        c.draw_text(
            &lbl,
            RectF::new(strip_r.x + 8.0, strip_r.y, (strip_r.w - 34.0).max(40.0), strip_r.h),
            FontRole::Ui105,
            th.accent,
            TextAlign::Left,
            true,
        );
        let clr_r = RectF::new(strip_r.x + strip_r.w - 22.0, strip_r.y + 2.0, 18.0, 18.0);
        let clr_h = hover_pt.map(|(hx, hy)| clr_r.contains(hx, hy)).unwrap_or(false);
        draw_icon_btn(
            c,
            st,
            th,
            clr_r,
            IconKind::Close,
            false,
            false,
            clr_h,
            UiAction::SelectCategory("all".to_string()),
        );
        y += strip_h + 2.0;
    }

    // On-demand action bars (Update banner / External batch / In-app multi-select / Scratchpad / Paste queue) — 0px when idle
    let bar_w = (area.w - 12.0).max(80.0);
    if st.should_show_update_banner() {
        let ur = RectF::new(area.x + 6.0, y + 4.0, bar_w, 26.0);
        draw_update_available_banner(c, st, th, ur, hover_pt);
        y += 32.0;
    }
    if st.external_batch_active {
        let bh = external_batch_bar_height(bar_w);
        let br = RectF::new(area.x + 6.0, y + 4.0, bar_w, bh);
        draw_external_batch_bar(c, st, th, br, hover_pt);
        y += bh + 6.0;
    }
    if st.multi_select_mode || !st.selected_card_ids.is_empty() {
        let bh = multi_select_bar_height(bar_w);
        let br = RectF::new(area.x + 6.0, y + 4.0, bar_w, bh);
        draw_multi_select_bar(c, st, th, br, hover_pt);
        y += bh + 6.0;
    }
    if st.scratchpad_expanded {
        let sp_h = 76.0;
        let sp_r = RectF::new(area.x + 6.0, y + 4.0, bar_w, sp_h);
        c.fill_rounded(sp_r, 7.5, th.card_bg);
        c.stroke_rounded(sp_r.inset(0.5), 7.0, 1.0, th.border);
        let sp_hdr_r = RectF::new(sp_r.x, sp_r.y, (sp_r.w - 78.0).max(40.0), 22.0);
        st.push_hit(sp_hdr_r, UiAction::ToggleScratchpad, true);
        c.draw_text(
            tr(&lang, "ScratchpadTitle"),
            RectF::new(sp_r.x + 8.0, sp_r.y + 3.0, (sp_r.w - 86.0).max(40.0), 18.0),
            FontRole::Ui105,
            th.text_secondary,
            TextAlign::Left,
            true,
        );
        let copy_r = RectF::new(sp_r.x + sp_r.w - 74.0, sp_r.y + 2.0, 34.0, 18.0);
        let clr_r = RectF::new(sp_r.x + sp_r.w - 37.0, sp_r.y + 2.0, 32.0, 18.0);
        draw_pill_btn(
            c,
            st,
            th,
            copy_r,
            tr(&lang, "ScratchpadCopy"),
            false,
            false,
            false,
            hover_pt.map(|(x, y)| copy_r.contains(x, y)).unwrap_or(false),
            UiAction::CopyScratchpad,
        );
        draw_pill_btn(
            c,
            st,
            th,
            clr_r,
            tr(&lang, "ScratchpadClear"),
            false,
            false,
            true,
            hover_pt.map(|(x, y)| clr_r.contains(x, y)).unwrap_or(false),
            UiAction::ClearScratchpad,
        );
        let sp_state = st.scratchpad_input.clone();
        draw_text_input(
            c,
            st,
            th,
            RectF::new(sp_r.x + 6.0, sp_r.y + 24.0, (sp_r.w - 12.0).max(40.0), sp_h - 30.0),
            FocusedField::Scratchpad,
            &sp_state,
            tr(&lang, "ScratchpadPlaceholder"),
            None,
            true,
        );
        y += sp_h + 8.0;
    }

    // Linked cross-search hits from Snippets ("来自常用")
    let linked_h = linked_snippets_strip_height(st, 3);
    if linked_h > 0.0 {
        let lr = RectF::new(area.x + 6.0, y + 4.0, bar_w, linked_h);
        draw_linked_snippets_strip(c, st, th, lr, hover_pt, 3);
        y += linked_h + 6.0;
    }

    let show_queue_bar = !st.paste_queue.is_empty() || st.paste_queue.can_step_back();
    let queue_h = if show_queue_bar {
        paste_queue_bar_height(st, bar_w) + 6.0
    } else {
        0.0
    };
    let is_top_dock = st.settings_mgr.settings.is_sidebar_top_dock();
    let bot_pad = if is_top_dock {
        12.0
    } else if is_floating {
        6.0
    } else {
        0.0
    };
    let list_r = RectF::new(
        area.x,
        y,
        area.w,
        (area.y + area.h - bot_pad - y - queue_h).max(0.0),
    );
    st.list_viewport = list_r;

    if list_r.h <= 1.0 {
        st.list_max_scroll = 0.0;
        st.list_scroll_y = 0.0;
    } else if st.cards.is_empty() {
        st.wide_cols = 1;
        st.minimal_grid_cols = 1;
        st.list_max_scroll = 0.0;
        st.list_scroll_y = 0.0;
        if st.linked_snippet_hits.is_empty() {
            c.push_clip(list_r);
            st.push_hit_clip(list_r);
            draw_clipboard_empty_state(c, st, th, list_r, hover_pt);
            st.pop_hit_clip();
            c.pop_clip();
        }
    } else if is_top_dock && list_r.w >= 580.0 {
        // Multi-column horizontal Minimal grid for Top-Docked Sidebar (2..4 crisp columns)
        let cols: usize = if list_r.w >= 1320.0 {
            4
        } else if list_r.w >= 940.0 {
            3
        } else {
            2
        };
        st.wide_cols = cols;
        let layout_col_w = ((list_r.w - MINIMAL_SB_RESERVE) / cols as f32).max(180.0);
        ensure_minimal_layout_estimated(c, st, layout_col_w);
        ensure_minimal_grid_layout(st, cols);
        st.list_max_scroll = (st.minimal_grid_total_h - list_r.h).max(0.0);
        st.list_scroll_y = st.list_scroll_y.clamp(0.0, st.list_max_scroll);

        // Lazily refine ONLY visible rows (exact DirectWrite wrapping + file-meta hydration)
        refine_visible_minimal_grid_rows(c, st, cols, layout_col_w, list_r.h);
        st.list_max_scroll = (st.minimal_grid_total_h - list_r.h).max(0.0);
        st.list_scroll_y = st.list_scroll_y.clamp(0.0, st.list_max_scroll);

        let count = st.cards.len();
        let rows = st.minimal_grid_row_offsets.len();
        let sb_reserve = if st.list_max_scroll > 1.0 {
            MINIMAL_SB_RESERVE
        } else {
            2.0
        };
        let col_w = ((list_r.w - sb_reserve) / cols as f32).max(160.0);
        let visible_top = st.list_scroll_y;
        let visible_bot = st.list_scroll_y + list_r.h;
        let first_row = st
            .minimal_grid_row_offsets
            .partition_point(|&off| off < visible_top)
            .saturating_sub(1);

        let reorder_dragging_id = st.card_reorder.as_ref().map(|d| d.item_id);
        let search_q = extract_highlight_keyword(&st.search_input.text);
        let ui_sc = c.gfx.ui_font_scale;
        let file_bar_h = minimal_file_mode_bar_h(ui_sc);
        let max_file_lbl_w = [
            tr(&lang, "FileModeFile"),
            tr(&lang, "FileModePath"),
            tr(&lang, "FileModeBoth"),
            tr(&lang, "FileModeSequential"),
        ]
        .iter()
        .map(|l| c.gfx.measure_text_width(l, FontRole::Ui10))
        .fold(24.0f32, f32::max);

        c.push_clip(list_r);
        st.push_hit_clip(list_r);
        for r_idx in first_row..rows {
            let off_y = st.minimal_grid_row_offsets[r_idx];
            if off_y > visible_bot + 16.0 {
                break;
            }
            let rh = st.minimal_grid_row_heights[r_idx];
            if off_y + rh < visible_top - 16.0 {
                continue;
            }
            let start = r_idx * cols;
            let end = (start + cols).min(count);
            let cy = list_r.y + off_y - st.list_scroll_y;
            for idx in start..end {
                let col = idx - start;
                let cell_r = RectF::new(list_r.x + col as f32 * col_w, cy, col_w, rh);
                let hovered = hover_pt
                    .filter(|&(hx, hy)| list_r.contains(hx, hy))
                    .map(|(hx, hy)| cell_r.contains(hx, hy))
                    .unwrap_or(false);
                if hovered {
                    st.hovered_card_idx = Some(idx);
                    let vis_top = cell_r.y.max(list_r.y);
                    let vis_bot = (cell_r.y + cell_r.h).min(list_r.y + list_r.h);
                    st.hovered_card_rect = Some(RectF::new(
                        cell_r.x,
                        vis_top,
                        cell_r.w,
                        (vis_bot - vis_top).max(12.0),
                    ));
                }
                st.card_rects.push((idx, cell_r));
                if reorder_dragging_id == Some(st.cards[idx].id) {
                    let slot_r = RectF::new(
                        cell_r.x + 4.0,
                        cell_r.y + 1.5,
                        (cell_r.w - 8.0).max(40.0),
                        (cell_r.h - 3.5).max(16.0),
                    );
                    c.fill_rounded(slot_r, 6.0, th.accent_soft.with_alpha_override(42));
                    continue;
                }
                draw_minimal_feed_row(
                    c,
                    st,
                    th,
                    &lang,
                    idx,
                    cell_r,
                    hovered,
                    hover_pt,
                    &search_q,
                    file_bar_h,
                    max_file_lbl_w,
                );
            }
        }
        st.pop_hit_clip();
        c.pop_clip();

        if st.list_max_scroll > 1.0 {
            draw_scrollbar(
                c,
                st,
                th,
                ScrollbarTarget::CardList,
                list_r,
                st.list_scroll_y,
                st.list_max_scroll,
                hover_pt,
                st.has_right_resize_edge,
            );
            let sb_scroll = st.list_scroll_y;
            let sb_max = st.list_max_scroll;
            let sb_res = st.has_right_resize_edge;
            draw_scroll_to_top_btn(
                c,
                st,
                th,
                ScrollbarTarget::CardList,
                list_r,
                sb_scroll,
                sb_max,
                hover_pt,
                sb_res,
            );
        }
    } else {
        st.wide_cols = 1;
        st.minimal_grid_cols = 1;
        // Reserve consistent scrollbar lane width across layout & paint so wrapping NEVER mismatches
        let layout_row_w = (list_r.w - MINIMAL_SB_RESERVE).max(80.0);
        ensure_minimal_layout_estimated(c, st, layout_row_w);
        st.list_max_scroll = (st.minimal_total_h - list_r.h).max(0.0);
        st.list_scroll_y = st.list_scroll_y.clamp(0.0, st.list_max_scroll);

        // Lazily refine ONLY visible (+ nearby) rows using exact DirectWrite & file-meta metrics
        refine_visible_minimal_rows(c, st, layout_row_w, list_r.h);
        st.list_max_scroll = (st.minimal_total_h - list_r.h).max(0.0);
        st.list_scroll_y = st.list_scroll_y.clamp(0.0, st.list_max_scroll);

        let sb_reserve = if st.list_max_scroll > 1.0 {
            MINIMAL_SB_RESERVE
        } else {
            2.0
        };
        let row_w = (list_r.w - sb_reserve).max(80.0);

        let visible_top = st.list_scroll_y;
        let visible_bot = st.list_scroll_y + list_r.h;
        let first_vis = st
            .minimal_row_offsets
            .partition_point(|&off| off < visible_top)
            .saturating_sub(1);

        let reorder_dragging_id = st.card_reorder.as_ref().map(|d| d.item_id);
        let search_q = extract_highlight_keyword(&st.search_input.text);

        // Pre-compute the static 4-way File output pill bar metrics ONCE per frame (not per row!)
        let ui_sc = c.gfx.ui_font_scale;
        let file_bar_h = minimal_file_mode_bar_h(ui_sc);
        let max_file_lbl_w = [
            tr(&lang, "FileModeFile"),
            tr(&lang, "FileModePath"),
            tr(&lang, "FileModeBoth"),
            tr(&lang, "FileModeSequential"),
        ]
        .iter()
        .map(|l| c.gfx.measure_text_width(l, FontRole::Ui10))
        .fold(24.0f32, f32::max);

        c.push_clip(list_r);
        st.push_hit_clip(list_r);
        for idx in first_vis..st.cards.len() {
            let off_y = st.minimal_row_offsets[idx];
            if off_y > visible_bot + 16.0 {
                break;
            }
            let rh = st.minimal_row_heights[idx];
            if off_y + rh < visible_top - 16.0 {
                continue;
            }
            let row_r = RectF::new(list_r.x, list_r.y + off_y - st.list_scroll_y, row_w, rh);
            let hovered = hover_pt
                .filter(|&(hx, hy)| list_r.contains(hx, hy))
                .map(|(hx, hy)| row_r.contains(hx, hy))
                .unwrap_or(false);
            if hovered {
                st.hovered_card_idx = Some(idx);
                // Clamp hovered_card_rect vertically to visible viewport so hover preview NEVER flies above window!
                let vis_top = row_r.y.max(list_r.y);
                let vis_bot = (row_r.y + row_r.h).min(list_r.y + list_r.h);
                st.hovered_card_rect = Some(RectF::new(
                    row_r.x,
                    vis_top,
                    row_r.w,
                    (vis_bot - vis_top).max(12.0),
                ));
            }
            st.card_rects.push((idx, row_r));

            if reorder_dragging_id == Some(st.cards[idx].id) {
                let slot_r = RectF::new(
                    row_r.x + 4.0,
                    row_r.y + 1.5,
                    (row_r.w - 8.0).max(40.0),
                    (row_r.h - 3.5).max(16.0),
                );
                c.fill_rounded(slot_r, 6.0, th.accent_soft.with_alpha_override(42));
                c.draw_line(
                    row_r.x + 10.0,
                    row_r.y + row_r.h - 0.5,
                    row_r.x + row_r.w - 8.0,
                    row_r.y + row_r.h - 0.5,
                    1.0,
                    th.accent.with_alpha_override(120),
                );
                continue;
            }

            draw_minimal_feed_row(
                c,
                st,
                th,
                &lang,
                idx,
                row_r,
                hovered,
                hover_pt,
                &search_q,
                file_bar_h,
                max_file_lbl_w,
            );
        }
        st.pop_hit_clip();
        c.pop_clip();

        if st.list_max_scroll > 1.0 {
            draw_scrollbar(
                c,
                st,
                th,
                ScrollbarTarget::CardList,
                list_r,
                st.list_scroll_y,
                st.list_max_scroll,
                hover_pt,
                st.has_right_resize_edge,
            );
            let sb_scroll = st.list_scroll_y;
            let sb_max = st.list_max_scroll;
            let sb_res = st.has_right_resize_edge;
            draw_scroll_to_top_btn(
                c,
                st,
                th,
                ScrollbarTarget::CardList,
                list_r,
                sb_scroll,
                sb_max,
                hover_pt,
                sb_res,
            );
        }
    }

    if queue_h > 0.0 {
        let qr = RectF::new(
            area.x + 6.0,
            area.y + area.h - bot_pad - queue_h + 2.0,
            bar_w,
            queue_h - 6.0,
        );
        draw_paste_queue_bar(c, st, th, qr, hover_pt);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_minimal_feed_row(
    c: &mut Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    lang: &str,
    idx: usize,
    row_r: RectF,
    hovered: bool,
    hover_pt: Option<(f32, f32)>,
    search_q: &str,
    file_bar_h: f32,
    max_file_lbl_w: f32,
) {
    let Some(visual) = st.get_or_build_card_visual(idx) else {
        return;
    };

    let item_id = st.cards[idx].id;
    let item_is_pinned = st.cards[idx].is_pinned;
    let item_is_image = st.cards[idx].is_image();
    let item_is_code = st.cards[idx].is_code();
    let item_is_file = st.cards[idx].is_file();
    let item_has_rich = st.cards[idx].has_rich_formats();
    let item_rich_badge = st.cards[idx].rich_format_badge();
    let item_rich_bytes = st.cards[idx].rich_total_bytes;
    let show_source_icon = st.settings_mgr.settings.minimal_show_source_icon;
    let app_icon_path = if show_source_icon {
        let item_source_proc = st.cards[idx].source_process.clone();
        st.resolve_app_icon_cached(&item_source_proc)
    } else {
        None
    };

    let is_selected = idx == st.selected_index;
    let multi_pos = st.multi_select_position(item_id);
    let is_sensitive = visual.sensitive.is_some();
    let is_masked = is_sensitive
        && st.settings_mgr.settings.auto_mask_sensitive_data
        && !st.revealed_masks.contains(&item_id);

    // Crisp compact rounded mini-card surface so every item is unmistakably distinct from neighbors
    // while keeping minimal mode's zero-header / zero-footer ultra-clean content density!
    let card_r = RectF::new(
        row_r.x + 6.0,
        row_r.y + 2.5,
        (row_r.w - 10.0).max(40.0),
        (row_r.h - 5.0).max(24.0),
    );
    let base_card_bg = if th.spec.is_light {
        th.card_bg
    } else {
        // Gentle luminance lift in dark themes so every minimal card separates crisply from canvas
        Rgba::new(
            th.card_bg.r.saturating_add(4),
            th.card_bg.g.saturating_add(4),
            th.card_bg.b.saturating_add(5),
            th.card_bg.a,
        )
    };
    let (card_fill, card_border, border_w) = if multi_pos.is_some() {
        (
            th.accent_soft
                .with_alpha_override(if th.spec.is_light { 46 } else { 58 }),
            th.accent.with_alpha_override(190),
            1.2,
        )
    } else if hovered {
        (
            th.card_hover,
            th.accent.with_alpha_override(if th.spec.is_light { 135 } else { 150 }),
            1.1,
        )
    } else if is_selected {
        (
            base_card_bg,
            th.accent.with_alpha_override(if th.spec.is_light { 185 } else { 205 }),
            1.2,
        )
    } else if item_is_pinned {
        let pin_bd = if th.spec.is_light {
            Rgba::new(0xD9, 0x77, 0x06, 130)
        } else {
            Rgba::new(0xFB, 0xBF, 0x24, 115)
        };
        (base_card_bg, pin_bd, 1.0)
    } else {
        let std_bd = if th.spec.is_light {
            Rgba::new(
                th.border.r.saturating_sub(14),
                th.border.g.saturating_sub(14),
                th.border.b.saturating_sub(12),
                215,
            )
        } else {
            Rgba::new(
                th.border.r.saturating_add(14),
                th.border.g.saturating_add(14),
                th.border.b.saturating_add(16),
                195,
            )
        };
        (base_card_bg, std_bd, 1.0)
    };
    c.fill_rounded(card_r, 7.5, card_fill);
    if is_selected && multi_pos.is_none() && !hovered {
        c.fill_rounded(
            card_r,
            7.5,
            th.accent_soft
                .with_alpha_override(if th.spec.is_light { 20 } else { 30 }),
        );
    }
    c.stroke_rounded(card_r.inset(0.5), 7.0, border_w, card_border);

    // Crisp left accent bar tucked neatly inside the card for selected or pinned items
    if is_selected {
        c.fill_rounded(
            RectF::new(
                card_r.x + 2.5,
                card_r.y + 5.0,
                2.5,
                (card_r.h - 10.0).max(8.0),
            ),
            1.25,
            th.accent,
        );
    } else if item_is_pinned {
        let pin_col = if th.spec.is_light {
            Rgba::new(0xD9, 0x77, 0x06, 220)
        } else {
            Rgba::new(0xFB, 0xBF, 0x24, 220)
        };
        c.fill_rounded(
            RectF::new(
                card_r.x + 2.5,
                card_r.y + 6.0,
                2.2,
                (card_r.h - 12.0).max(8.0),
            ),
            1.1,
            pin_col,
        );
    }

    // Base row hit zone (pushed first so inline buttons like 4-mode pills and `⋮` win hit-testing)
    st.push_card_hit(card_r, idx);

    let hl_bg = th
        .accent
        .with_alpha_override(if th.spec.is_light { 56 } else { 82 });
    let ui_sc = c.gfx.ui_font_scale;
    let body_x = row_r.x + ROW_PAD_L;
    let right_reserve = minimal_right_reserve(show_source_icon, is_sensitive);
    let body_w = (row_r.w - ROW_PAD_L - right_reserve).max(70.0);
    let mut cy = row_r.y + ROW_PAD_V;

    // Optional user-customized card note / title
    if let Some(ref title) = visual.custom_title {
        let title_h = (16.0 * ui_sc).clamp(15.0, 20.0);
        c.draw_text_highlighted(
            title,
            search_q,
            RectF::new(body_x, cy, body_w, title_h),
            FontRole::Ui115Med,
            th.accent,
            hl_bg,
            TextAlign::Left,
            true,
        );
        cy += title_h + 2.0;
    }

    let body_h = (row_r.y + row_r.h - ROW_PAD_V - cy).max(16.0);
    let has_file_meta = st.file_meta_cache.contains_key(&item_id);

    // Main content rendering
    if item_is_image {
        let img_box = RectF::new(body_x, cy, body_w, body_h.min(IMG_MAX_H));
        let img_path = st.cards[idx].full_image_path.clone();
        if let Some(fitted) = c.draw_image_left_fit(&img_path, img_box, 360) {
            c.stroke_rounded(
                fitted.inset(0.5),
                3.0,
                1.0,
                th.border
                    .with_alpha_override(if th.spec.is_light { 125 } else { 110 }),
            );
        } else {
            let summary = st.cards[idx].summary.clone();
            c.draw_text(
                &summary,
                img_box,
                FontRole::Ui115,
                th.text_secondary,
                TextAlign::Left,
                true,
            );
        }
    } else if item_is_file || has_file_meta {
        // File & Text-File-Path rows: keep compact 4-mode switcher right inside the minimal row!
        let mode_bar_y = (row_r.y + row_r.h - ROW_PAD_V - file_bar_h).max(cy + 18.0);
        let top_h = if item_is_file {
            (mode_bar_y - cy - 5.0).max(16.0)
        } else {
            body_h
        };

        if let Some(fm) = st.file_meta_cache.get(&item_id).cloned() {
            if fm.is_single_local_image() && top_h >= 46.0 {
                let cap_h = (15.5 * ui_sc).clamp(14.5, 19.0);
                let img_box = RectF::new(body_x, cy, body_w, (top_h - cap_h - 3.0).max(28.0));
                if let Some(fitted) = c.draw_image_left_fit(&fm.first.path, img_box, 360) {
                    c.stroke_rounded(
                        fitted.inset(0.5),
                        3.0,
                        1.0,
                        th.border.with_alpha_override(120),
                    );
                }
                let mut cap = fm.first.name.clone();
                if let Some(sz) = fm.total_size_bytes {
                    cap.push_str(&format!(" · {}", format_file_size(sz)));
                }
                c.draw_text_highlighted(
                    &cap,
                    search_q,
                    RectF::new(body_x, cy + img_box.h + 3.0, body_w, cap_h),
                    FontRole::Ui105,
                    th.text_secondary,
                    hl_bg,
                    TextAlign::Left,
                    true,
                );
            } else {
                let icon_kind = if fm.first.is_dir {
                    IconKind::Folder
                } else {
                    IconKind::FileDoc
                };
                let icon_col = if fm.first.is_dir {
                    Rgba::new(0xD9, 0x77, 0x06, 255)
                } else {
                    th.accent
                };
                draw_icon(
                    c,
                    icon_kind,
                    RectF::new(body_x, cy + (top_h - 15.0) * 0.5, 15.0, 15.0),
                    icon_col,
                );
                let mut title = if fm.total_count > 1 {
                    format!(
                        "{}  {}",
                        fm.first.name,
                        tr_fmt1(lang, "FileCountMore", fm.total_count)
                    )
                } else {
                    fm.first.name.clone()
                };
                if let Some(sz) = fm.total_size_bytes {
                    title.push_str(&format!(" · {}", format_file_size(sz)));
                } else if !fm.first.parent_dir.is_empty() {
                    title.push_str(&format!(" · {}", shorten_dir_path(&fm.first.parent_dir, 22)));
                }
                c.draw_text_highlighted(
                    &title,
                    search_q,
                    RectF::new(body_x + 20.0, cy, (body_w - 20.0).max(40.0), top_h),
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
            }
        } else {
            let summary = st.cards[idx].summary.clone();
            draw_icon(
                c,
                IconKind::FileDoc,
                RectF::new(body_x, cy + (top_h - 15.0) * 0.5, 15.0, 15.0),
                th.accent,
            );
            c.draw_text_highlighted(
                &summary,
                search_q,
                RectF::new(body_x + 20.0, cy, (body_w - 20.0).max(40.0), top_h),
                FontRole::Ui115Med,
                th.text_primary,
                hl_bg,
                TextAlign::Left,
                true,
            );
        }

        // Compact 4-way File output mode switcher (`文件 | 路径 | 共存 | 连贴`)
        if item_is_file {
            draw_minimal_file_mode_bar(
                c,
                st,
                th,
                lang,
                item_id,
                RectF::new(
                    body_x,
                    mode_bar_y,
                    (row_r.w - ROW_PAD_L - 12.0).max(80.0),
                    file_bar_h,
                ),
                max_file_lbl_w,
                hover_pt,
            );
        }
    } else if let Some(swatch) = visual.meta.color_swatch {
        let sw_r = RectF::new(body_x, cy + (body_h - 15.0) * 0.5, 15.0, 15.0);
        c.fill_rounded(sw_r, 4.0, swatch);
        c.stroke_rounded(sw_r.inset(0.5), 3.5, 1.0, th.border);
        c.draw_text_highlighted(
            &visual.color_label,
            search_q,
            RectF::new(body_x + 22.0, cy, (body_w - 22.0).max(40.0), body_h),
            FontRole::Mono11,
            th.text_primary,
            hl_bg,
            TextAlign::Left,
            true,
        );
    } else if is_masked {
        let pill_h = 20.0;
        let pill_r = RectF::new(
            body_x,
            cy + (body_h - pill_h) * 0.5,
            body_w.min(180.0),
            pill_h,
        );
        c.fill_rounded(pill_r, 5.0, th.input_bg);
        let mask_lbl = if let Some(ref s) = visual.sensitive {
            format!("{}  ({})", s.masked_text, tr(lang, s.badge_key))
        } else {
            "••••••••".to_string()
        };
        c.draw_text(
            &mask_lbl,
            RectF::new(pill_r.x + 8.0, pill_r.y, (pill_r.w - 16.0).max(30.0), pill_h),
            FontRole::Ui105,
            th.text_secondary,
            TextAlign::Left,
            true,
        );
    } else {
        let role = if item_is_code {
            FontRole::Mono11
        } else {
            FontRole::Ui12
        };
        let fg = if visual.meta.extracted_url.is_some() {
            th.accent
        } else {
            th.text_primary
        };
        let line_h = if item_is_code {
            (11.0 * c.gfx.font_scale * 1.38).max(11.0 * c.gfx.font_scale + 3.0)
        } else {
            (12.0 * c.gfx.font_scale * 1.42).max(12.0 * c.gfx.font_scale + 3.0)
        };
        let rich_bar_reserve = if item_has_rich { file_bar_h + 5.0 } else { 0.0 };
        let text_body_h = (body_h - rich_bar_reserve).max(16.0);
        // Only vertically center when row truly fits on a single line (never top/bottom clip multi-line wraps!)
        let is_single_line = text_body_h <= line_h * 1.25 && !visual.preview_snippet.contains('\n');
        c.draw_text_highlighted(
            &visual.preview_snippet,
            search_q,
            RectF::new(body_x, cy, body_w, text_body_h),
            role,
            fg,
            hl_bg,
            TextAlign::Left,
            is_single_line,
        );
        if item_has_rich {
            let rich_y = (row_r.y + row_r.h - ROW_PAD_V - file_bar_h).max(cy + 16.0);
            draw_minimal_rich_mode_bar(
                c,
                st,
                th,
                lang,
                item_id,
                item_rich_badge,
                item_rich_bytes,
                RectF::new(
                    body_x,
                    rich_y,
                    (row_r.w - ROW_PAD_L - 12.0).max(80.0),
                    file_bar_h,
                ),
                hover_pt,
            );
        }
    }

    // Top-right corner inside the rounded mini-card: [Optional Sensitive Eye] + [16x16 Source App Icon] + [`⋮` More Menu]
    let more_r = RectF::new(card_r.x + card_r.w - 22.0, card_r.y + 5.0, 18.0, 22.0);
    let more_h = hover_pt.map(|(hx, hy)| more_r.contains(hx, hy)).unwrap_or(false);
    if more_h {
        c.fill_rounded(more_r, 4.5, th.input_bg);
    }
    draw_icon(
        c,
        IconKind::MoreVertical,
        RectF::new(more_r.x + 2.0, more_r.y + 4.0, 14.0, 14.0),
        if more_h {
            th.text_primary
        } else if hovered {
            th.text_secondary
        } else {
            th.text_secondary.with_alpha_override(155)
        },
    );
    st.push_hit(more_r, UiAction::CardContextMenu(item_id), true);

    let eye_anchor_x = if show_source_icon {
        let app_icon_r = RectF::new(more_r.x - 19.0, card_r.y + 8.0, 16.0, 16.0);
        draw_source_app_icon(
            c,
            th,
            app_icon_path.as_deref(),
            app_icon_r,
            item_is_image,
            item_is_file,
            item_is_code,
            visual.meta.extracted_url.is_some(),
        );
        app_icon_r.x
    } else {
        more_r.x
    };

    // Sensitive quick peek toggle (safe inside reserved eye slot — zero overlap with text/pill)
    if is_sensitive && (hovered || !is_masked) {
        let eye_r = RectF::new(eye_anchor_x - 21.0, row_r.y + 8.0, 18.0, 18.0);
        let eye_h = hover_pt.map(|(hx, hy)| eye_r.contains(hx, hy)).unwrap_or(false);
        draw_icon_btn(
            c,
            st,
            th,
            eye_r,
            IconKind::Eye,
            !is_masked,
            false,
            eye_h,
            UiAction::CardToggleMask(item_id),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_minimal_file_mode_bar(
    c: &mut Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    lang: &str,
    item_id: i64,
    area: RectF,
    max_lbl_w: f32,
    hover_pt: Option<(f32, f32)>,
) {
    let active_mode = st.effective_file_mode(item_id);
    let modes = [
        (FileOutputMode::File, tr(lang, "FileModeFile")),
        (FileOutputMode::Path, tr(lang, "FileModePath")),
        (FileOutputMode::Both, tr(lang, "FileModeBoth")),
        (FileOutputMode::Sequential, tr(lang, "FileModeSequential")),
    ];
    let max_bar = area.w.clamp(96.0, 196.0);
    let bar_w = ((max_lbl_w + 10.0) * 4.0 + 4.0).clamp(max_bar.min(132.0), max_bar);
    let bar_r = RectF::new(area.x, area.y, bar_w, area.h);
    c.fill_rounded(bar_r, 5.5, th.input_bg);
    c.stroke_rounded(
        bar_r.inset(0.5),
        5.0,
        1.0,
        th.border.with_alpha_override(155),
    );

    let seg_w = (bar_w - 4.0) / 4.0;
    for (mi, (mode, lbl)) in modes.iter().enumerate() {
        let sr = RectF::new(
            bar_r.x + 2.0 + mi as f32 * seg_w,
            bar_r.y + 2.0,
            seg_w,
            (bar_r.h - 4.0).max(12.0),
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
}

#[allow(clippy::too_many_arguments)]
fn draw_minimal_rich_mode_bar(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    lang: &str,
    item_id: i64,
    rich_badge: Option<&'static str>,
    rich_bytes: i64,
    area: RectF,
    hover_pt: Option<(f32, f32)>,
) {
    let active_rm = st.effective_rich_mode(item_id);
    let modes = [
        (RichOutputMode::Rich, tr(lang, "RichModeRich")),
        (RichOutputMode::Plain, tr(lang, "RichModePlain")),
    ];
    let max_lbl_w = modes
        .iter()
        .map(|(_, l)| c.gfx.measure_text_width(l, FontRole::Ui10))
        .fold(30.0f32, f32::max);
    let max_bar = area.w.clamp(76.0, 128.0);
    let bar_w = ((max_lbl_w + 14.0) * 2.0 + 4.0).clamp(max_bar.min(88.0), max_bar);
    let bar_r = RectF::new(area.x, area.y, bar_w, area.h);
    c.fill_rounded(bar_r, 5.5, th.input_bg);
    c.stroke_rounded(
        bar_r.inset(0.5),
        5.0,
        1.0,
        th.border.with_alpha_override(155),
    );

    let seg_w = (bar_w - 4.0) / 2.0;
    for (mi, (mode, lbl)) in modes.iter().enumerate() {
        let sr = RectF::new(
            bar_r.x + 2.0 + mi as f32 * seg_w,
            bar_r.y + 2.0,
            seg_w,
            (bar_r.h - 4.0).max(12.0),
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

    if let Some(badge) = rich_badge {
        let hx = bar_r.x + bar_r.w + 7.0;
        let hw = (area.x + area.w - hx).max(0.0);
        if hw >= 42.0 {
            let txt = if rich_bytes > 0 && hw >= 84.0 {
                format!("{badge} · {}", format_file_size(rich_bytes as u64))
            } else {
                badge.to_string()
            };
            c.draw_text(
                &txt,
                RectF::new(hx, area.y, hw, area.h),
                FontRole::Ui10,
                th.text_secondary,
                TextAlign::Left,
                true,
            );
        }
    }
}
