use copybox_core::hotkeys::format_toggle_hotkey_display;
use copybox_core::i18n::{tr, tr_fmt1};
use copybox_core::theme::Rgba;

use crate::gfx::{Canvas, FontRole, RectF, TextAlign};
use crate::icons::{draw_icon, IconKind};
use crate::sidebar_view::{
    draw_active_overlay, draw_category_pills, draw_custom_search_toolbar_btn, draw_hotkeys_content,
    draw_inline_customize_btn, draw_main_tab_switcher, draw_settings_content, draw_sidebar_actions,
    draw_snippets_view, draw_tag_group_bar,
};
use crate::state::{
    ActiveOverlay, AppState, FocusedField, ScrollbarTarget, SidebarView, UiAction,
};
use crate::widgets::{
    card_height_for_density, compact_row_height, draw_app_logo_mark, draw_card,
    draw_card_drag_ghost, draw_clipboard_empty_state, draw_compact_row,
    draw_cursor_custom_pos_picker_overlay, draw_drop_hover_overlay, draw_external_batch_bar,
    draw_hover_tooltip, draw_icon_btn, draw_linked_snippets_strip, draw_multi_select_bar,
    draw_paste_queue_bar, draw_pill_btn, draw_resize_badge, draw_scroll_to_top_btn,
    draw_scrollbar, draw_text_input, draw_toast, draw_update_available_banner, draw_window_chrome,
    draw_window_chrome_bottom_rounded, external_batch_bar_height, linked_snippets_strip_height,
    multi_select_bar_height, paste_queue_bar_height, ThemeRuntime,
};

/// Single source of truth for responsive multi-column card grids in Centered, Cursor Wide, and
/// Top-Docked Sidebar modes. Top-docked horizontal drawers scale smoothly up to 5 columns on wide displays!
pub fn compute_wide_grid_cols(dip_w: f32, is_single_line: bool, is_top_dock: bool) -> usize {
    if is_top_dock {
        if is_single_line {
            if dip_w >= 1320.0 {
                4
            } else if dip_w >= 960.0 {
                3
            } else if dip_w >= 640.0 {
                2
            } else {
                1
            }
        } else if dip_w >= 1440.0 {
            5
        } else if dip_w >= 1120.0 {
            4
        } else if dip_w >= 820.0 {
            3
        } else if dip_w >= 540.0 {
            2
        } else {
            1
        }
    } else if is_single_line {
        if dip_w < 680.0 {
            1
        } else if dip_w >= 1100.0 {
            3
        } else {
            2
        }
    } else if dip_w < 540.0 {
        1
    } else if dip_w >= 960.0 {
        3
    } else {
        2
    }
}

/// Computes and caches O(1) prefix-sum row offsets for the Wide / Centered grid where
/// each row adapts cleanly to the tallest card in that row (1, 2, or 3 columns!).
fn ensure_wide_layout(st: &mut AppState, cols: usize, font_sc: f32, gap: f32, density_code: u8) {
    let cols = cols.max(1);
    let fs_bits = font_sc.to_bits();
    let count = st.cards.len();
    let rows = (count + cols - 1) / cols;
    if st.wide_layout_ver == st.cards_version
        && st.wide_layout_fs_bits == fs_bits
        && st.wide_layout_cols == cols
        && st.wide_layout_density == density_code
        && st.wide_row_heights.len() == rows
        && st.wide_row_offsets.len() == rows
    {
        return;
    }
    st.wide_row_heights.clear();
    st.wide_row_offsets.clear();
    st.wide_row_heights.reserve(rows);
    st.wide_row_offsets.reserve(rows);

    let single_h = compact_row_height(font_sc) + 2.0;
    let is_compact = density_code == 1;
    let is_single = density_code == 2;
    let mut y = 0.0f32;
    for row in 0..rows {
        let row_h = if is_single {
            single_h
        } else {
            let start = row * cols;
            let end = (start + cols).min(count);
            let mut max_h = 0.0f32;
            for it in &st.cards[start..end] {
                let h = card_height_for_density(
                    it,
                    st.file_meta_cache.get(&it.id).map(|m| m.as_ref()),
                    font_sc,
                    is_compact,
                );
                if h > max_h {
                    max_h = h;
                }
            }
            max_h.max(48.0)
        };
        st.wide_row_offsets.push(y);
        st.wide_row_heights.push(row_h);
        y += row_h + gap;
    }
    st.wide_total_h = y + 12.0;
    st.wide_layout_ver = st.cards_version;
    st.wide_layout_fs_bits = fs_bits;
    st.wide_layout_cols = cols;
    st.wide_layout_density = density_code;
}

pub fn render_centered(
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
    let lang = st.lang();
    let corner_r = 12.0;
    let is_cursor = st.settings_mgr.settings.is_cursor_mode();
    let is_top_dock = st.settings_mgr.settings.is_sidebar_top_dock();

    // Top-docked Sidebar sits flush against screen top with smooth bottom R-corners;
    // Centered & Cursor Wide use full 4-corner 12px R-corners.
    if is_top_dock {
        draw_window_chrome_bottom_rounded(c, st, &th, bounds, corner_r);
    } else {
        draw_window_chrome(c, st, &th, bounds, corner_r);
    }

    // Suppress hover feedback on all underlying controls whenever a modal/drawer overlay is active
    let base_hover = if st.overlay != ActiveOverlay::None {
        None
    } else {
        hover_pt
    };

    // 1. Header bar (compact 38px in top-docked horizontal drawer to maximize card visibility; 46px in Centered/Cursor)
    let header_h = if is_top_dock { 38.0 } else { 46.0 };
    if is_top_dock {
        c.fill_rect(RectF::new(0.0, 0.0, dip_w, header_h), th.header_bg);
    } else {
        c.fill_top_rounded(RectF::new(0.0, 0.0, dip_w, header_h), corner_r, th.header_bg);
    }
    c.draw_line(0.0, header_h - 0.5, dip_w, header_h - 0.5, 1.0, th.border);

    // Full header blank area draggable ONLY for floating modes (Top-docked drawer stays anchored at screen top)
    if !is_top_dock {
        let drag_r = RectF::new(0.0, 0.0, dip_w, header_h);
        st.push_hit(drag_r, UiAction::DragWindowHeader, false);
    }

    // Unified v5.0.0 Top Segmented Tabs ([Clipboard | Snippets] + optional legacy [Actions]).
    // ALWAYS visible across ALL legal Wide widths (down to 420 DIP in Cursor Wide mode!):
    // when header space is tight, keep the crisp Concept-A logo mark and hide the "CopyBox" text
    // so the segmented capsule still gets its full comfortable width with zero overlap.
    let show_legacy = st.settings_mgr.settings.enable_legacy_system_actions;
    let ultra_narrow_hdr = dip_w < 380.0;
    let compact_hdr_btns = dip_w < 520.0 || is_top_dock;
    let bs = if ultra_narrow_hdr {
        20.0
    } else if compact_hdr_btns {
        22.0
    } else {
        26.0
    };
    let b_gap = if ultra_narrow_hdr {
        1.5
    } else if is_top_dock {
        3.0
    } else if compact_hdr_btns {
        2.0
    } else {
        4.0
    };
    let r_margin = if ultra_narrow_hdr { 8.0 } else { 12.0 };
    let by = (header_h - bs) * 0.5;
    let show_min_btn =
        !is_cursor && !is_top_dock && st.settings_mgr.settings.centered_show_in_taskbar;
    let right_ctrl_count = if is_cursor || show_min_btn { 7.0 } else { 6.0 };
    let right_ctrl_left = dip_w
        - r_margin
        - (right_ctrl_count * bs + (right_ctrl_count - 1.0) * b_gap)
        - if ultra_narrow_hdr { 6.0 } else { 8.0 };
    let seg_pref_w = if show_legacy { 236.0 } else { 184.0 };
    let seg_min_with_title = if show_legacy { 196.0 } else { 150.0 };
    let show_title = (right_ctrl_left - 118.0) >= seg_min_with_title;
    let show_logo =
        show_title || (right_ctrl_left - 40.0) >= if show_legacy { 116.0 } else { 86.0 };

    // Unified Concept-A layered glass clipboard logo mark (+ title when header has comfortable room)
    if show_logo {
        draw_app_logo_mark(c, if show_title { 14.0 } else { 12.0 }, (header_h - 20.0) * 0.5);
    }
    if show_title {
        c.draw_text(
            tr(&lang, "AppTitle"),
            RectF::new(42.0, 0.0, 74.0, header_h),
            FontRole::Title13Semi,
            th.text_primary,
            TextAlign::Left,
            true,
        );
    }

    let seg_x = if show_title {
        118.0
    } else if show_logo {
        40.0
    } else {
        8.0
    };
    let seg_avail = (right_ctrl_left - seg_x).max(52.0);
    let seg_w = seg_avail.min(seg_pref_w);
    let seg_h = if is_top_dock { 28.0 } else { 32.0 };
    let seg_y = (header_h - seg_h) * 0.5;
    draw_main_tab_switcher(c, st, &th, RectF::new(seg_x, seg_y, seg_w, seg_h), base_hover);

    // Right controls (100% consistent left-to-right order between Compact & Wide!):
    // - Centered:      [MinimalMode] [LAN] [Theme] [Pin] [Settings] [Minimize] [Close]
    // - Cursor (Wide): [LayoutSwitch] [MinimalMode] [LAN] [Theme] [Pin] [Settings] [Close]
    // - Sidebar (Top): [MinimalMode] [LAN] [Theme] [Pin] [Settings] [Close]
    let mut rx = dip_w - r_margin;
    let close_r = RectF::new(rx - bs, by, bs, bs);
    rx -= bs + b_gap;
    if is_cursor {
        let set_r = RectF::new(rx - bs, by, bs, bs);
        rx -= bs + b_gap;
        let pin_r = RectF::new(rx - bs, by, bs, bs);
        rx -= bs + b_gap;
        let thm_r = RectF::new(rx - bs, by, bs, bs);
        rx -= bs + b_gap;
        let lan_r = RectF::new(rx - bs, by, bs, bs);
        rx -= bs + b_gap;
        let min_r = RectF::new(rx - bs, by, bs, bs);
        rx -= bs + b_gap;
        let lay_r = RectF::new(rx - bs, by, bs, bs);

        draw_icon_btn(
            c,
            st,
            &th,
            lay_r,
            IconKind::LayoutSwitch,
            false,
            false,
            base_hover.map(|(x, y)| lay_r.contains(x, y)).unwrap_or(false),
            UiAction::ToggleCursorPanelStyle,
        );
        draw_icon_btn(
            c,
            st,
            &th,
            min_r,
            IconKind::MinimalMode,
            st.settings_mgr.settings.minimal_ui_mode,
            false,
            base_hover.map(|(x, y)| min_r.contains(x, y)).unwrap_or(false),
            UiAction::ToggleMinimalUiMode,
        );
        draw_icon_btn(
            c,
            st,
            &th,
            lan_r,
            IconKind::Phone,
            st.lan_server.is_some(),
            false,
            base_hover.map(|(x, y)| lan_r.contains(x, y)).unwrap_or(false),
            UiAction::ToggleLanOverlay,
        );
        draw_icon_btn(
            c,
            st,
            &th,
            thm_r,
            if th.spec.is_light {
                IconKind::Moon
            } else {
                IconKind::Sun
            },
            false,
            false,
            base_hover.map(|(x, y)| thm_r.contains(x, y)).unwrap_or(false),
            UiAction::QuickToggleTheme,
        );
        draw_icon_btn(
            c,
            st,
            &th,
            pin_r,
            IconKind::Pin,
            st.is_pinned,
            false,
            base_hover.map(|(x, y)| pin_r.contains(x, y)).unwrap_or(false),
            UiAction::TogglePinWindow,
        );
        draw_icon_btn(
            c,
            st,
            &th,
            set_r,
            IconKind::Settings,
            st.overlay == ActiveOverlay::CenteredSettings
                || st.overlay == ActiveOverlay::CenteredHotkeys,
            false,
            base_hover.map(|(x, y)| set_r.contains(x, y)).unwrap_or(false),
            UiAction::OpenSettings,
        );
        draw_icon_btn(
            c,
            st,
            &th,
            close_r,
            IconKind::Close,
            false,
            true,
            base_hover.map(|(x, y)| close_r.contains(x, y)).unwrap_or(false),
            UiAction::CloseWindow,
        );
    } else if !show_min_btn {
        let set_r = RectF::new(rx - bs, by, bs, bs);
        rx -= bs + b_gap;
        let pin_r = RectF::new(rx - bs, by, bs, bs);
        rx -= bs + b_gap;
        let thm_r = RectF::new(rx - bs, by, bs, bs);
        rx -= bs + b_gap;
        let lan_r = RectF::new(rx - bs, by, bs, bs);
        rx -= bs + b_gap;
        let minimal_r = RectF::new(rx - bs, by, bs, bs);

        draw_icon_btn(
            c,
            st,
            &th,
            minimal_r,
            IconKind::MinimalMode,
            st.settings_mgr.settings.minimal_ui_mode,
            false,
            base_hover.map(|(x, y)| minimal_r.contains(x, y)).unwrap_or(false),
            UiAction::ToggleMinimalUiMode,
        );
        draw_icon_btn(
            c,
            st,
            &th,
            lan_r,
            IconKind::Phone,
            st.lan_server.is_some(),
            false,
            base_hover.map(|(x, y)| lan_r.contains(x, y)).unwrap_or(false),
            UiAction::ToggleLanOverlay,
        );
        draw_icon_btn(
            c,
            st,
            &th,
            thm_r,
            if th.spec.is_light {
                IconKind::Moon
            } else {
                IconKind::Sun
            },
            false,
            false,
            base_hover.map(|(x, y)| thm_r.contains(x, y)).unwrap_or(false),
            UiAction::QuickToggleTheme,
        );
        draw_icon_btn(
            c,
            st,
            &th,
            pin_r,
            IconKind::Pin,
            st.is_pinned,
            false,
            base_hover.map(|(x, y)| pin_r.contains(x, y)).unwrap_or(false),
            UiAction::TogglePinWindow,
        );
        draw_icon_btn(
            c,
            st,
            &th,
            set_r,
            IconKind::Settings,
            st.overlay == ActiveOverlay::CenteredSettings
                || st.overlay == ActiveOverlay::CenteredHotkeys,
            false,
            base_hover.map(|(x, y)| set_r.contains(x, y)).unwrap_or(false),
            UiAction::OpenSettings,
        );
        draw_icon_btn(
            c,
            st,
            &th,
            close_r,
            IconKind::Close,
            false,
            true,
            base_hover.map(|(x, y)| close_r.contains(x, y)).unwrap_or(false),
            UiAction::CloseWindow,
        );
    } else {
        let min_r = RectF::new(rx - bs, by, bs, bs);
        rx -= bs + b_gap;
        let set_r = RectF::new(rx - bs, by, bs, bs);
        rx -= bs + b_gap;
        let pin_r = RectF::new(rx - bs, by, bs, bs);
        rx -= bs + b_gap;
        let thm_r = RectF::new(rx - bs, by, bs, bs);
        rx -= bs + b_gap;
        let lan_r = RectF::new(rx - bs, by, bs, bs);
        rx -= bs + b_gap;
        let minimal_r = RectF::new(rx - bs, by, bs, bs);

        draw_icon_btn(
            c,
            st,
            &th,
            minimal_r,
            IconKind::MinimalMode,
            st.settings_mgr.settings.minimal_ui_mode,
            false,
            base_hover.map(|(x, y)| minimal_r.contains(x, y)).unwrap_or(false),
            UiAction::ToggleMinimalUiMode,
        );
        draw_icon_btn(
            c,
            st,
            &th,
            lan_r,
            IconKind::Phone,
            st.lan_server.is_some(),
            false,
            base_hover.map(|(x, y)| lan_r.contains(x, y)).unwrap_or(false),
            UiAction::ToggleLanOverlay,
        );
        draw_icon_btn(
            c,
            st,
            &th,
            thm_r,
            if th.spec.is_light {
                IconKind::Moon
            } else {
                IconKind::Sun
            },
            false,
            false,
            base_hover.map(|(x, y)| thm_r.contains(x, y)).unwrap_or(false),
            UiAction::QuickToggleTheme,
        );
        draw_icon_btn(
            c,
            st,
            &th,
            pin_r,
            IconKind::Pin,
            st.is_pinned,
            false,
            base_hover.map(|(x, y)| pin_r.contains(x, y)).unwrap_or(false),
            UiAction::TogglePinWindow,
        );
        draw_icon_btn(
            c,
            st,
            &th,
            set_r,
            IconKind::Settings,
            st.overlay == ActiveOverlay::CenteredSettings
                || st.overlay == ActiveOverlay::CenteredHotkeys,
            false,
            base_hover.map(|(x, y)| set_r.contains(x, y)).unwrap_or(false),
            UiAction::OpenSettings,
        );
        draw_icon_btn(
            c,
            st,
            &th,
            min_r,
            IconKind::Minimize,
            false,
            false,
            base_hover.map(|(x, y)| min_r.contains(x, y)).unwrap_or(false),
            UiAction::MinimizeWindow,
        );
        draw_icon_btn(
            c,
            st,
            &th,
            close_r,
            IconKind::Close,
            false,
            true,
            base_hover.map(|(x, y)| close_r.contains(x, y)).unwrap_or(false),
            UiAction::CloseWindow,
        );
    }

    // 2. Main Body routed by unified top-level tab (Clipboard / Snippets / legacy Actions)
    let footer_h = if is_top_dock { 24.0 } else { 30.0 };
    let body_r = RectF::new(0.0, header_h, dip_w, (dip_h - header_h - footer_h).max(60.0));
    if st.sidebar_view == SidebarView::Snippets {
        draw_snippets_view(c, st, &th, body_r, base_hover, true);
    } else if st.sidebar_view == SidebarView::Actions
        && st.settings_mgr.settings.enable_legacy_system_actions
    {
        let aw = (dip_w - 32.0).clamp(280.0, 460.0);
        let ar = RectF::new((dip_w - aw) * 0.5, body_r.y, aw, body_r.h);
        draw_sidebar_actions(c, st, &th, ar, base_hover);
    } else {
    // 2a. Toolbar: Search + Category Pills + User-customized quick action buttons + inline right-end edit button (`✎`)
    let pad = if dip_w < 340.0 {
        10.0
    } else if is_top_dock {
        14.0
    } else {
        16.0
    };
    let mut y = header_h + if is_top_dock { 7.0 } else { 12.0 };
    let row_h = if is_top_dock { 28.0 } else { 32.0 };
    let btn_w = if dip_w < 340.0 {
        24.0
    } else if is_top_dock {
        26.0
    } else {
        29.0
    };
    let edit_btn_w = if dip_w < 340.0 { 21.0 } else { 24.0 };
    let btn_gap = if dip_w < 340.0 {
        3.0
    } else if is_top_dock {
        4.0
    } else {
        5.0
    };
    let visible_btns: Vec<String> = st.settings_mgr.settings.search_toolbar_buttons.clone();
    let btn_count = visible_btns.len();
    let avail_w = (dip_w - pad * 2.0).max(120.0);

    // Keep Search + Categories + quick buttons + edit trigger on 1 ultra-clean row on wide windows;
    // in Top-Docked wide drawers (>=900 DIP) allow up to 6 buttons on the same row to maximize vertical card height!
    let wide_toolbar =
        (dip_w >= 760.0 && btn_count <= 4) || (is_top_dock && dip_w >= 900.0 && btn_count <= 6);
    let tools_lead = if dip_w < 340.0 { 6.0 } else { 8.0 };
    let min_search_w = if dip_w >= 560.0 {
        210.0
    } else if dip_w >= 400.0 {
        140.0
    } else {
        92.0
    };
    let all_inline_w = if btn_count == 0 {
        edit_btn_w
    } else {
        btn_w * btn_count as f32 + btn_gap * btn_count as f32 + edit_btn_w
    };
    let inline_budget = (avail_w - min_search_w - tools_lead).max(0.0);
    let (inline_cnt, edit_is_inline) = if wide_toolbar || all_inline_w <= inline_budget + 0.5 {
        (btn_count, true)
    } else {
        let cap = ((inline_budget + btn_gap) / (btn_w + btn_gap))
            .floor()
            .max(0.0) as usize;
        (btn_count.min(cap), false)
    };
    let inline_tools_w = if edit_is_inline {
        all_inline_w
    } else if inline_cnt == 0 {
        0.0
    } else {
        btn_w * inline_cnt as f32 + btn_gap * (inline_cnt - 1) as f32
    };
    let tools_left_x = dip_w - pad - inline_tools_w;
    let search_w = if wide_toolbar {
        (dip_w * 0.30).clamp(192.0, 285.0)
    } else if inline_tools_w <= 0.5 {
        avail_w
    } else {
        (tools_left_x - tools_lead - pad).max(80.0)
    };
    let search_r = RectF::new(pad, y, search_w, row_h);
    let search_state = st.search_input.clone();
    draw_text_input(
        c,
        st,
        &th,
        search_r,
        FocusedField::Search,
        &search_state,
        tr(&lang, "SearchPlaceholder"),
        Some(IconKind::Search),
        false,
    );
    if !search_state.text.is_empty() {
        let clr_r = RectF::new(
            search_r.x + search_r.w - 24.0,
            search_r.y + (row_h - 22.0) * 0.5,
            20.0,
            22.0,
        );
        let h = base_hover.map(|(x, y)| clr_r.contains(x, y)).unwrap_or(false);
        draw_icon_btn(c, st, &th, clr_r, IconKind::Close, false, false, h, UiAction::ClearSearch);
    }

    for (bi, btn_id) in visible_btns.iter().take(inline_cnt).enumerate() {
        let br = RectF::new(
            tools_left_x + bi as f32 * (btn_w + btn_gap),
            y,
            btn_w,
            row_h,
        );
        draw_custom_search_toolbar_btn(c, st, &th, br, btn_id, base_hover);
    }
    if edit_is_inline {
        let ex = if inline_cnt == 0 {
            tools_left_x
        } else {
            tools_left_x + inline_cnt as f32 * (btn_w + btn_gap)
        };
        draw_inline_customize_btn(
            c,
            st,
            &th,
            RectF::new(ex, y + (row_h - 24.0) * 0.5, edit_btn_w, 24.0),
            base_hover,
            UiAction::OpenManageToolbarButtonsOverlay,
        );
    }

    if wide_toolbar {
        let pills_x = search_r.x + search_r.w + 12.0;
        let pills_right = tools_left_x - 10.0;
        let pills_r = RectF::new(
            pills_x,
            y + (row_h - 24.0) * 0.5,
            (pills_right - pills_x).max(80.0),
            24.0,
        );
        draw_category_pills(c, st, &th, pills_r, base_hover);
        y += row_h + if is_top_dock { 5.0 } else { 6.0 };
        if !is_top_dock || !st.custom_tags.is_empty() || dip_h >= 290.0 {
            let tags_r = RectF::new(pad, y, (dip_w - pad * 2.0).max(100.0), 20.0);
            draw_tag_group_bar(c, st, &th, tags_r, base_hover);
            y += if is_top_dock { 24.0 } else { 30.0 };
        }
    } else {
        y += row_h + 6.0;
        if !edit_is_inline {
            let wrap_btn_w = if dip_w < 340.0 { 24.0 } else { 28.0 };
            let wrap_btn_h = 26.0;
            let wrap_gap = if dip_w < 340.0 { 3.5 } else { 5.0 };
            let mut bx = pad;
            let max_x = dip_w - pad;
            for btn_id in &visible_btns[inline_cnt..] {
                if bx + wrap_btn_w > max_x + 0.5 && bx > pad {
                    bx = pad;
                    y += wrap_btn_h + 4.0;
                }
                let br = RectF::new(bx, y, wrap_btn_w, wrap_btn_h);
                draw_custom_search_toolbar_btn(c, st, &th, br, btn_id, base_hover);
                bx += wrap_btn_w + wrap_gap;
            }
            if bx + edit_btn_w > max_x + 0.5 && bx > pad {
                bx = pad;
                y += wrap_btn_h + 4.0;
            }
            draw_inline_customize_btn(
                c,
                st,
                &th,
                RectF::new(bx, y + 1.0, edit_btn_w, wrap_btn_h - 2.0),
                base_hover,
                UiAction::OpenManageToolbarButtonsOverlay,
            );
            y += wrap_btn_h + 7.0;
        }
        let pills_r = RectF::new(pad, y, (dip_w - pad * 2.0).max(100.0), 24.0);
        draw_category_pills(c, st, &th, pills_r, base_hover);
        y += 29.0;
        let tags_r = RectF::new(pad, y, (dip_w - pad * 2.0).max(100.0), 22.0);
        draw_tag_group_bar(c, st, &th, tags_r, base_hover);
        y += 29.0;
    }

    // Non-intrusive new-version update banner (0px when up to date or dismissed)
    if st.should_show_update_banner() {
        let up_r = RectF::new(pad, y, dip_w - pad * 2.0, if is_top_dock { 26.0 } else { 28.0 });
        draw_update_available_banner(c, st, &th, up_r, base_hover);
        y += up_r.h + if is_top_dock { 5.0 } else { 7.0 };
    }

    // External Batch Copy active status banner
    if st.external_batch_active {
        let bar_w = dip_w - pad * 2.0;
        let eb_h = external_batch_bar_height(bar_w);
        let eb_r = RectF::new(pad, y, bar_w, eb_h);
        draw_external_batch_bar(c, st, &th, eb_r, base_hover);
        y += eb_h + 8.0;
    }

    // In-app Multi-Select action bar
    if st.multi_select_mode || !st.selected_card_ids.is_empty() {
        let bar_w = dip_w - pad * 2.0;
        let ms_h = multi_select_bar_height(bar_w);
        let ms_r = RectF::new(pad, y, bar_w, ms_h);
        draw_multi_select_bar(c, st, &th, ms_r, base_hover);
        y += ms_h + 8.0;
    }

    // Optional Scratchpad
    if st.scratchpad_expanded {
        let sp_h = 74.0;
        let sp_r = RectF::new(pad, y, dip_w - pad * 2.0, sp_h);
        c.fill_rounded(sp_r, 8.0, th.card_bg);
        c.stroke_rounded(sp_r.inset(0.5), 8.0, 1.0, th.border);
        let sp_hdr_r = RectF::new(sp_r.x, sp_r.y, sp_r.w - 98.0, 24.0);
        st.push_hit(sp_hdr_r, UiAction::ToggleScratchpad, true);
        let copy_r = RectF::new(sp_r.x + sp_r.w - 94.0, sp_r.y + 6.0, 42.0, 20.0);
        let clr_r = RectF::new(sp_r.x + sp_r.w - 48.0, sp_r.y + 6.0, 40.0, 20.0);
        c.draw_text(
            tr(&lang, "ScratchpadTitle"),
            RectF::new(sp_r.x + 10.0, sp_r.y + 6.0, 80.0, 20.0),
            FontRole::Ui105,
            th.text_secondary,
            TextAlign::Left,
            true,
        );
        draw_pill_btn(
            c,
            st,
            &th,
            copy_r,
            tr(&lang, "ScratchpadCopy"),
            false,
            false,
            false,
            base_hover.map(|(x, y)| copy_r.contains(x, y)).unwrap_or(false),
            UiAction::CopyScratchpad,
        );
        draw_pill_btn(
            c,
            st,
            &th,
            clr_r,
            tr(&lang, "ScratchpadClear"),
            false,
            false,
            false,
            base_hover.map(|(x, y)| clr_r.contains(x, y)).unwrap_or(false),
            UiAction::ClearScratchpad,
        );
        let sp_state = st.scratchpad_input.clone();
        draw_text_input(
            c,
            st,
            &th,
            RectF::new(sp_r.x + 8.0, sp_r.y + 28.0, sp_r.w - 16.0, sp_h - 34.0),
            FocusedField::Scratchpad,
            &sp_state,
            tr(&lang, "ScratchpadPlaceholder"),
            None,
            true,
        );
        y += sp_h + 10.0;
    }

    // Optional Paste Queue Bar (upgraded with live preview, FIFO/LIFO, Loop, StepBack, Skip, Tab/Enter Auto-Fill & paginated drawer)
    if !st.paste_queue.is_empty() || st.paste_queue.can_step_back() {
        let bar_w = dip_w - pad * 2.0;
        let q_h = paste_queue_bar_height(st, bar_w);
        if q_h > 0.0 {
            let q_r = RectF::new(pad, y, bar_w, q_h);
            draw_paste_queue_bar(c, st, &th, q_r, base_hover);
            y += q_h + 8.0;
        }
    }

    // Linked cross-search hits from Snippets ("来自常用")
    let linked_h = linked_snippets_strip_height(st, 3);
    if linked_h > 0.0 {
        let lr = RectF::new(pad, y, dip_w - pad * 2.0, linked_h);
        draw_linked_snippets_strip(c, st, &th, lr, base_hover, 3);
        y += linked_h + 8.0;
    }

    // 3. Responsive 1/2/3-Column Virtualized Row-Adaptive Card Grid (or High-Density Single-Line Strip List)
    let grid_r = RectF::new(0.0, y, dip_w, (dip_h - footer_h - y).max(0.0));
    st.list_viewport = grid_r;
    let density_code = st.settings_mgr.settings.card_density_code();
    let is_single_line = density_code == 2;
    let cols = compute_wide_grid_cols(dip_w, is_single_line, is_top_dock);
    st.wide_cols = cols;
    let gap = match density_code {
        2 => 5.0,
        1 => 7.0,
        _ => 8.0,
    };
    let col_w = ((dip_w - pad * 2.0 - gap * (cols as f32 - 1.0)) / cols as f32).max(160.0);
    let font_sc = c.gfx.font_scale;
    ensure_wide_layout(st, cols, font_sc, gap, density_code);
    st.list_max_scroll = (st.wide_total_h - grid_r.h).max(0.0);
    st.list_scroll_y = st.list_scroll_y.clamp(0.0, st.list_max_scroll);

    c.push_clip(grid_r);
    st.push_hit_clip(grid_r);
    let grid_hover = base_hover.filter(|&(hx, hy)| grid_r.contains(hx, hy));
    let count = st.cards.len();
    if count == 0 && st.linked_snippet_hits.is_empty() {
        draw_clipboard_empty_state(c, st, &th, grid_r, grid_hover);
    }
    let rows = st.wide_row_offsets.len();
    let vis_top = (st.list_scroll_y - 22.0).max(0.0);
    let vis_bot = st.list_scroll_y + grid_r.h + 22.0;

    // O(log N) binary search for first visible row in row-adaptive layout
    let mut lo = 0usize;
    let mut hi = rows;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if st.wide_row_offsets[mid] + st.wide_row_heights[mid] < vis_top {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }

    // Pass 1: warm file/local-image metadata for visible rows BEFORE drawing so row heights & scroll
    // stay 100% consistent across all cards drawn in this frame.
    let pre_ver = st.cards_version;
    for row in lo..rows {
        if st.wide_row_offsets[row] > vis_bot {
            break;
        }
        let start = row * cols;
        let end = (start + cols).min(count);
        for idx in start..end {
            st.ensure_file_meta_for_card(idx);
        }
    }
    if st.cards_version != pre_ver {
        ensure_wide_layout(st, cols, font_sc, gap, density_code);
        st.list_max_scroll = (st.wide_total_h - grid_r.h).max(0.0);
        st.list_scroll_y = st.list_scroll_y.clamp(0.0, st.list_max_scroll);
    }
    let rows = st.wide_row_offsets.len();
    let vis_bot = st.list_scroll_y + grid_r.h + 22.0;

    // Pass 2: render visible rows with coherent geometry
    for row in lo..rows {
        let start = row * cols;
        let end = (start + cols).min(count);
        let row_top = st.wide_row_offsets[row];
        let row_h = st.wide_row_heights[row];
        if row_top > vis_bot {
            break;
        }
        let cy = grid_r.y + 2.0 + row_top - st.list_scroll_y;
        for idx in start..end {
            let col = idx - start;
            let cx = pad + col as f32 * (col_w + gap);
            let item_r = RectF::new(cx, cy, col_w, row_h);
            if is_single_line {
                draw_compact_row(c, st, &th, item_r, idx, grid_hover);
            } else {
                draw_card(c, st, &th, item_r, idx, grid_hover, true);
            }
        }
    }
    st.pop_hit_clip();
    c.pop_clip();
    let sb_scroll = st.list_scroll_y;
    let sb_max = st.list_max_scroll;
    let sb_reserve = st.has_right_resize_edge;
    if grid_r.h > 20.0 {
        draw_scrollbar(
            c,
            st,
            &th,
            ScrollbarTarget::CardList,
            grid_r,
            sb_scroll,
            sb_max,
            base_hover,
            sb_reserve,
        );
        draw_scroll_to_top_btn(
            c,
            st,
            &th,
            ScrollbarTarget::CardList,
            grid_r,
            sb_scroll,
            sb_max,
            base_hover,
            sb_reserve,
        );
    }
    }

    // 4. Footer Bar (24px top-docked / 30px floating)
    let footer_r = RectF::new(0.0, dip_h - footer_h, dip_w, footer_h);
    // Lift top-docked footer text by 2px so centered bottom grip pill never touches text baselines
    let footer_text_h = if is_top_dock { footer_h - 4.0 } else { footer_h };
    c.fill_bottom_rounded(footer_r, corner_r, th.header_bg);
    c.draw_line(0.0, footer_r.y + 0.5, dip_w, footer_r.y + 0.5, 1.0, th.border);

    let hk_tip = format_toggle_hotkey_display(&st.settings_mgr.settings);
    let hk_display = if hk_tip.is_empty() {
        tr(&lang, "HotkeysUnbound").to_string()
    } else {
        hk_tip
    };
    let hk_w = (c.gfx.measure_text_width(&hk_display, FontRole::Mono10) + 6.0).clamp(44.0, 140.0);
    let hk_x = dip_w - 16.0 - hk_w;
    c.draw_text(
        &hk_display,
        RectF::new(hk_x, footer_r.y, hk_w, footer_text_h),
        FontRole::Mono10,
        th.text_secondary,
        TextAlign::Right,
        true,
    );
    let sep_x = hk_x - 10.0;
    c.draw_text(
        "·",
        RectF::new(sep_x, footer_r.y, 10.0, footer_text_h),
        FontRole::Ui105,
        th.text_secondary,
        TextAlign::Center,
        true,
    );

    let mem_str = st.memory_text.clone();
    let mem_w = c.gfx.measure_text_width(&mem_str, FontRole::Mono10) + 12.0;
    let mem_y = footer_r.y + if is_top_dock { 2.0 } else { 4.0 };
    let mem_h_px = (footer_text_h - if is_top_dock { 4.0 } else { 8.0 }).max(14.0);
    let mem_r = RectF::new(sep_x - 2.0 - mem_w, mem_y, mem_w, mem_h_px);
    let mem_h = base_hover.map(|(x, y)| mem_r.contains(x, y)).unwrap_or(false);
    if mem_h {
        c.fill_rounded(mem_r, 4.0, th.card_hover);
    }
    c.draw_text(
        &mem_str,
        mem_r,
        FontRole::Mono10,
        if mem_h { th.accent } else { th.text_secondary },
        TextAlign::Center,
        true,
    );
    st.push_hit(mem_r, UiAction::TrimMemoryNow, true);

    let count_str = if st.sidebar_view == SidebarView::Snippets {
        format!("{} ·", tr_fmt1(&lang, "SnippetsCountFmt", st.snippets_nav_total()))
    } else {
        format!("{} ·", tr_fmt1(&lang, "SidebarRecordCount", st.cards.len()))
    };
    c.draw_text(
        &count_str,
        RectF::new(mem_r.x - 86.0, footer_r.y, 82.0, footer_text_h),
        FontRole::Ui105,
        th.text_secondary,
        TextAlign::Right,
        true,
    );

    let tips_w = (mem_r.x - 96.0 - 16.0).max(0.0);
    if tips_w >= 88.0 {
        c.draw_text(
            tr(&lang, "BottomTips"),
            RectF::new(16.0, footer_r.y, tips_w, footer_text_h),
            FontRole::Ui105,
            th.text_secondary,
            TextAlign::Left,
            true,
        );
    }
    if is_top_dock {
        // Subtle centered bottom grip bar signaling that the bottom edge can be dragged vertically to resize
        let grip_w = 38.0;
        let grip_r = RectF::new((dip_w - grip_w) * 0.5, dip_h - 4.5, grip_w, 2.5);
        c.fill_rounded(
            grip_r,
            1.25,
            Rgba::new(th.text_secondary.r, th.text_secondary.g, th.text_secondary.b, 95),
        );
    }

    // 5. Centered Settings / Hotkeys Drawer Overlay (shares 100% of settings state & live preview!)
    if st.overlay == ActiveOverlay::CenteredSettings || st.overlay == ActiveOverlay::CenteredHotkeys {
        let is_hotkeys = st.overlay == ActiveOverlay::CenteredHotkeys;
        let op = copybox_core::theme::normalize_window_opacity(st.settings_mgr.settings.window_opacity);
        let dim_a = (12.0 + op * 103.0).round().clamp(12.0, 115.0) as u8;
        let drawer_a = (176.0 + op * 74.0).round().clamp(176.0, 250.0) as u8;
        if is_top_dock {
            c.fill_bottom_rounded(bounds, 12.0, Rgba::new(0, 0, 0, dim_a));
        } else {
            c.fill_rounded(bounds, 12.0, Rgba::new(0, 0, 0, dim_a));
        }
        st.push_hit(bounds, UiAction::CloseSettings, false);

        let base_dw: f32 = if is_hotkeys { 430.0 } else { 386.0 };
        let dw = base_dw.min((dip_w - 20.0).max(200.0));
        let dr = RectF::new(dip_w - dw - 10.0, 10.0, dw, dip_h - 20.0);
        c.fill_rounded(dr, 10.0, th.spec.canvas.with_alpha(drawer_a));
        c.stroke_rounded(dr.inset(0.5), 10.0, 1.0, th.border);
        st.push_hit(dr, UiAction::FocusField(FocusedField::None), false);

        // Drawer header
        let dh = 42.0;
        if is_hotkeys {
            let back_lbl = if lang == "en-US" { "Back" } else { "返回" };
            let back_r = RectF::new(dr.x + 10.0, dr.y + 8.0, 62.0, 26.0);
            let back_h = hover_pt.map(|(x, y)| back_r.contains(x, y)).unwrap_or(false);
            c.fill_rounded(back_r, 6.0, if back_h { th.card_hover } else { th.card_bg });
            c.stroke_rounded(back_r.inset(0.5), 6.0, 1.0, th.border);
            draw_icon(
                c,
                IconKind::Back,
                RectF::new(back_r.x + 7.0, back_r.y + 6.0, 14.0, 14.0),
                if back_h { th.accent } else { th.text_primary },
            );
            c.draw_text(
                back_lbl,
                RectF::new(back_r.x + 22.0, back_r.y, back_r.w - 26.0, back_r.h),
                FontRole::Ui115Med,
                if back_h { th.accent } else { th.text_primary },
                TextAlign::Left,
                true,
            );
            st.push_hit(back_r, UiAction::CloseHotkeysView, true);

            let rst_w = if lang == "en-US" { 58.0 } else { 68.0 };
            let rst_r = RectF::new(dr.x + dw - 12.0 - rst_w, dr.y + 8.0, rst_w, 26.0);
            c.draw_text(
                tr(&lang, "HotkeysSectionTitle"),
                RectF::new(dr.x + 82.0, dr.y, (rst_r.x - dr.x - 86.0).max(40.0), dh),
                FontRole::Title13Semi,
                th.text_primary,
                TextAlign::Left,
                true,
            );
            draw_pill_btn(
                c,
                st,
                &th,
                rst_r,
                tr(&lang, "HotkeysResetAll"),
                false,
                false,
                false,
                hover_pt.map(|(x, y)| rst_r.contains(x, y)).unwrap_or(false),
                UiAction::ResetAllHotkeys,
            );
            c.draw_line(dr.x, dr.y + dh, dr.x + dw, dr.y + dh, 1.0, th.border);
            draw_hotkeys_content(
                c,
                st,
                &th,
                RectF::new(dr.x, dr.y + dh, dw, dr.h - dh),
                hover_pt,
            );
        } else {
            let done_r = RectF::new(dr.x + dw - 66.0, dr.y + 8.0, 54.0, 26.0);
            let ver_badge = format!("v{}", copybox_core::APP_DISPLAY_VERSION);
            let vw = (c.gfx.measure_text_width(&ver_badge, FontRole::Mono10) + 14.0).clamp(52.0, 86.0);
            let ver_r = RectF::new(done_r.x - vw - 8.0, dr.y + 10.0, vw, 22.0);
            c.draw_text(
                tr(&lang, "SettingsTitle"),
                RectF::new(dr.x + 16.0, dr.y, (ver_r.x - dr.x - 20.0).max(40.0), dh),
                FontRole::Title13Semi,
                th.text_primary,
                TextAlign::Left,
                true,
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
            draw_pill_btn(
                c,
                st,
                &th,
                done_r,
                tr(&lang, "BtnDone"),
                false,
                true,
                false,
                hover_pt.map(|(x, y)| done_r.contains(x, y)).unwrap_or(false),
                UiAction::CloseSettings,
            );
            c.draw_line(dr.x, dr.y + dh, dr.x + dw, dr.y + dh, 1.0, th.border);

            draw_settings_content(
                c,
                st,
                &th,
                RectF::new(dr.x, dr.y + dh, dw, dr.h - dh),
                hover_pt,
            );
        }
    }

    draw_active_overlay(c, st, &th, bounds, hover_pt);
    draw_cursor_custom_pos_picker_overlay(c, st, &th, bounds, corner_r, hover_pt);
    draw_drop_hover_overlay(c, st, &th, bounds, corner_r);
    draw_resize_badge(c, st, &th, bounds);
    draw_card_drag_ghost(c, st, &th, bounds);
    draw_toast(c, st, &th, bounds, hover_pt);
    draw_hover_tooltip(c, st, &th, bounds, hover_pt);

    // Crisp anti-aliased 1px outer border (top-flush bottom-rounded for top-docked drawer; full 12px R-corner otherwise)
    if is_top_dock {
        c.stroke_bottom_rounded(bounds.inset(0.5), corner_r - 0.5, 1.0, th.border);
    } else {
        c.stroke_rounded(bounds.inset(0.5), corner_r - 0.5, 1.0, th.border);
    }
}
