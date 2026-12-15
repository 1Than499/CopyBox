use copybox_core::hotkeys::format_toggle_hotkey_display;
use copybox_core::i18n::{tr, tr_fmt1};
use copybox_core::theme::Rgba;

use crate::gfx::{Canvas, FontRole, RectF, TextAlign};
use crate::icons::{draw_icon, IconKind};
use crate::sidebar_view::{
    draw_active_overlay, draw_category_pills, draw_hotkeys_content, draw_settings_content,
    draw_tag_group_bar,
};
use crate::state::{ActiveOverlay, AppState, FocusedField, ScrollbarTarget, UiAction};
use crate::widgets::{
    compact_row_height, draw_app_logo_mark, draw_card, draw_card_drag_ghost, draw_compact_row,
    draw_drop_hover_overlay, draw_external_batch_bar, draw_hover_tooltip, draw_icon_btn,
    draw_multi_select_bar, draw_paste_queue_bar, draw_pill_btn, draw_resize_badge, draw_scrollbar,
    draw_text_input, draw_toast, draw_toolbar_icon_btn, draw_window_chrome,
    external_batch_bar_height, multi_select_bar_height, paste_queue_bar_height, ThemeRuntime,
};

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
    st.card_rects.clear();
    st.list_viewport = RectF::default();
    st.pills_rect = RectF::default();
    st.tags_rect = RectF::default();
    st.hovered_card_idx = None;
    st.hovered_card_rect = None;
    let th = ThemeRuntime::from_state(st);
    let bounds = RectF::new(0.0, 0.0, dip_w, dip_h);
    let lang = st.lang().to_string();
    let corner_r = 12.0;

    // Clear outside R-corners to true alpha=0 transparency; zero-layer rounded primitives
    // (FillRoundedRectangle + top/bottom-rounded header/footer + BitmapBrush wallpaper) deliver
    // razor-sharp anti-aliased 12px R-corners with ZERO ID2D1Layer offscreen bitmap allocations!
    c.clear(Rgba::new(0, 0, 0, 0));
    draw_window_chrome(c, st, &th, bounds, corner_r);

    let is_cursor = st.settings_mgr.settings.is_cursor_mode();

    // 1. Header bar (46px)
    let header_h = 46.0;
    c.fill_top_rounded(RectF::new(0.0, 0.0, dip_w, header_h), corner_r, th.header_bg);
    c.draw_line(0.0, header_h - 0.5, dip_w, header_h - 0.5, 1.0, th.border);

    // Full header blank area draggable (all buttons pushed after this cleanly override their own rects)
    let drag_r = RectF::new(0.0, 0.0, dip_w, header_h);
    st.push_hit(drag_r, UiAction::DragWindowHeader, false);

    // Unified Concept-A layered glass clipboard logo mark + title
    draw_app_logo_mark(c, 14.0, 13.0);
    c.draw_text(
        tr(&lang, "AppTitle"),
        RectF::new(42.0, 0.0, 120.0, header_h),
        FontRole::Title13Semi,
        th.text_primary,
        TextAlign::Left,
        true,
    );

    // Right controls (100% consistent left-to-right order between Compact & Wide!):
    // - Centered:      [LAN] [Theme] [Settings] [Minimize] [Close]
    // - Cursor (Wide): [Beta] [LayoutSwitch] [LAN] [Theme] [Pin] [Settings] [Close]
    let by = 10.0;
    let bs = 26.0;
    let mut rx = dip_w - 12.0;
    let close_r = RectF::new(rx - bs, by, bs, bs);
    rx -= bs + 4.0;
    if is_cursor {
        let set_r = RectF::new(rx - bs, by, bs, bs);
        rx -= bs + 4.0;
        let pin_r = RectF::new(rx - bs, by, bs, bs);
        rx -= bs + 4.0;
        let thm_r = RectF::new(rx - bs, by, bs, bs);
        rx -= bs + 4.0;
        let lan_r = RectF::new(rx - bs, by, bs, bs);
        rx -= bs + 4.0;
        let lay_r = RectF::new(rx - bs, by, bs, bs);

        draw_icon_btn(
            c,
            st,
            &th,
            lay_r,
            IconKind::LayoutSwitch,
            false,
            false,
            hover_pt.map(|(x, y)| lay_r.contains(x, y)).unwrap_or(false),
            UiAction::ToggleCursorPanelStyle,
        );
        draw_icon_btn(
            c,
            st,
            &th,
            lan_r,
            IconKind::Phone,
            st.lan_server.is_some(),
            false,
            hover_pt.map(|(x, y)| lan_r.contains(x, y)).unwrap_or(false),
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
            hover_pt.map(|(x, y)| thm_r.contains(x, y)).unwrap_or(false),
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
            hover_pt.map(|(x, y)| pin_r.contains(x, y)).unwrap_or(false),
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
            hover_pt.map(|(x, y)| set_r.contains(x, y)).unwrap_or(false),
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
            hover_pt.map(|(x, y)| close_r.contains(x, y)).unwrap_or(false),
            UiAction::CloseWindow,
        );
    } else {
        let min_r = RectF::new(rx - bs, by, bs, bs);
        rx -= bs + 4.0;
        let set_r = RectF::new(rx - bs, by, bs, bs);
        rx -= bs + 4.0;
        let thm_r = RectF::new(rx - bs, by, bs, bs);
        rx -= bs + 4.0;
        let lan_r = RectF::new(rx - bs, by, bs, bs);

        draw_icon_btn(
            c,
            st,
            &th,
            lan_r,
            IconKind::Phone,
            st.lan_server.is_some(),
            false,
            hover_pt.map(|(x, y)| lan_r.contains(x, y)).unwrap_or(false),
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
            hover_pt.map(|(x, y)| thm_r.contains(x, y)).unwrap_or(false),
            UiAction::QuickToggleTheme,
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
            hover_pt.map(|(x, y)| set_r.contains(x, y)).unwrap_or(false),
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
            hover_pt.map(|(x, y)| min_r.contains(x, y)).unwrap_or(false),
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
            hover_pt.map(|(x, y)| close_r.contains(x, y)).unwrap_or(false),
            UiAction::CloseWindow,
        );
    }

    // 2. Toolbar: Search + Category Pills + Compact/Multi/Batch/Scratchpad (responsive 1-row or 2-row when narrow!)
    let pad = 16.0;
    let mut y = header_h + 12.0;
    let btn_w = 29.0;
    let btn_gap = 5.0;
    let note_r = RectF::new(dip_w - pad - btn_w, y, btn_w, 32.0);
    let ext_r = RectF::new(note_r.x - btn_gap - btn_w, y, btn_w, 32.0);
    let multi_r = RectF::new(ext_r.x - btn_gap - btn_w, y, btn_w, 32.0);
    let compact_r = RectF::new(multi_r.x - btn_gap - btn_w, y, btn_w, 32.0);

    // Only share Search + Categories on 1 row when there is generous room (>= 760 DIP)
    // so all 6 built-in category pills never get clipped on medium-width windows (e.g. 638px)!
    let wide_toolbar = dip_w >= 760.0;
    let search_w = if wide_toolbar {
        (dip_w * 0.32).clamp(200.0, 295.0)
    } else {
        (compact_r.x - 8.0 - pad).max(112.0)
    };
    let search_r = RectF::new(pad, y, search_w, 32.0);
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
        let clr_r = RectF::new(search_r.x + search_r.w - 24.0, search_r.y + 5.0, 20.0, 22.0);
        let h = hover_pt.map(|(x, y)| clr_r.contains(x, y)).unwrap_or(false);
        draw_icon_btn(c, st, &th, clr_r, IconKind::Close, false, false, h, UiAction::ClearSearch);
    }

    let compact_active = st.settings_mgr.settings.compact_list_mode;
    draw_toolbar_icon_btn(
        c,
        st,
        &th,
        compact_r,
        IconKind::CompactList,
        compact_active,
        hover_pt.map(|(x, y)| compact_r.contains(x, y)).unwrap_or(false),
        UiAction::ToggleCompactListMode,
    );
    let multi_active = st.multi_select_mode || !st.selected_card_ids.is_empty();
    draw_toolbar_icon_btn(
        c,
        st,
        &th,
        multi_r,
        IconKind::CheckSquare,
        multi_active,
        hover_pt.map(|(x, y)| multi_r.contains(x, y)).unwrap_or(false),
        UiAction::ToggleMultiSelectMode,
    );
    draw_toolbar_icon_btn(
        c,
        st,
        &th,
        ext_r,
        IconKind::LayersPlus,
        st.external_batch_active,
        hover_pt.map(|(x, y)| ext_r.contains(x, y)).unwrap_or(false),
        UiAction::ToggleExternalBatch,
    );
    draw_toolbar_icon_btn(
        c,
        st,
        &th,
        note_r,
        IconKind::Note,
        st.scratchpad_expanded,
        hover_pt.map(|(x, y)| note_r.contains(x, y)).unwrap_or(false),
        UiAction::ToggleScratchpad,
    );

    if wide_toolbar {
        let pills_x = search_r.x + search_r.w + 12.0;
        let pills_r = RectF::new(pills_x, y + 4.0, (compact_r.x - 10.0 - pills_x).max(80.0), 24.0);
        draw_category_pills(c, st, &th, pills_r, hover_pt);
        y += 38.0;
        let tags_r = RectF::new(pad, y, (dip_w - pad * 2.0).max(100.0), 22.0);
        draw_tag_group_bar(c, st, &th, tags_r, hover_pt);
        y += 30.0;
    } else {
        y += 38.0;
        let pills_r = RectF::new(pad, y, (dip_w - pad * 2.0).max(100.0), 24.0);
        draw_category_pills(c, st, &th, pills_r, hover_pt);
        y += 29.0;
        let tags_r = RectF::new(pad, y, (dip_w - pad * 2.0).max(100.0), 22.0);
        draw_tag_group_bar(c, st, &th, tags_r, hover_pt);
        y += 29.0;
    }

    // External Batch Copy active status banner
    if st.external_batch_active {
        let bar_w = dip_w - pad * 2.0;
        let eb_h = external_batch_bar_height(bar_w);
        let eb_r = RectF::new(pad, y, bar_w, eb_h);
        draw_external_batch_bar(c, st, &th, eb_r, hover_pt);
        y += eb_h + 8.0;
    }

    // In-app Multi-Select action bar
    if st.multi_select_mode || !st.selected_card_ids.is_empty() {
        let bar_w = dip_w - pad * 2.0;
        let ms_h = multi_select_bar_height(bar_w);
        let ms_r = RectF::new(pad, y, bar_w, ms_h);
        draw_multi_select_bar(c, st, &th, ms_r, hover_pt);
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
            hover_pt.map(|(x, y)| copy_r.contains(x, y)).unwrap_or(false),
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
            hover_pt.map(|(x, y)| clr_r.contains(x, y)).unwrap_or(false),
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
            draw_paste_queue_bar(c, st, &th, q_r, hover_pt);
            y += q_h + 8.0;
        }
    }

    // 3. Responsive 1/2/3-Column Virtualized Card Grid (or High-Density Compact Strip List)
    let footer_h = 30.0;
    let grid_r = RectF::new(0.0, y, dip_w, (dip_h - footer_h - y).max(60.0));
    st.list_viewport = grid_r;
    let is_compact_list = st.settings_mgr.settings.compact_list_mode;
    let cols = if is_compact_list {
        if dip_w < 680.0 {
            1usize
        } else if dip_w >= 1100.0 {
            3usize
        } else {
            2usize
        }
    } else if dip_w < 540.0 {
        1usize
    } else if dip_w >= 960.0 {
        3usize
    } else {
        2usize
    };
    st.wide_cols = cols;
    let gap = if is_compact_list { 5.0 } else { 10.0 };
    let col_w = ((dip_w - pad * 2.0 - gap * (cols as f32 - 1.0)) / cols as f32).max(160.0);
    let card_h = if is_compact_list {
        compact_row_height(c.gfx.font_scale) + 2.0
    } else {
        (122.0 * (1.0 + (c.gfx.font_scale - 1.0) * 0.65))
            .clamp(108.0, 158.0)
            .round()
    };
    let rows = (st.cards.len() + cols - 1) / cols;
    let total_h = rows as f32 * (card_h + gap) + 12.0;
    st.list_max_scroll = (total_h - grid_r.h).max(0.0);
    st.list_scroll_y = st.list_scroll_y.clamp(0.0, st.list_max_scroll);

    c.push_clip(grid_r);
    st.push_hit_clip(grid_r);
    let grid_hover = hover_pt.filter(|&(hx, hy)| grid_r.contains(hx, hy));
    let count = st.cards.len();
    let row_stride = (card_h + gap).max(1.0);
    let first_row = ((st.list_scroll_y - 22.0).max(0.0) / row_stride).floor() as usize;
    let last_row = ((st.list_scroll_y + grid_r.h + 22.0).max(0.0) / row_stride).ceil() as usize;
    let start_idx = first_row.saturating_mul(cols).min(count);
    let end_idx = last_row.saturating_add(1).saturating_mul(cols).min(count);
    for idx in start_idx..end_idx {
        let row = idx / cols;
        let col = idx % cols;
        let cy = grid_r.y + 2.0 + row as f32 * row_stride - st.list_scroll_y;
        let cx = pad + col as f32 * (col_w + gap);
        let item_r = RectF::new(cx, cy, col_w, card_h);
        if is_compact_list {
            draw_compact_row(c, st, &th, item_r, idx, grid_hover);
        } else {
            draw_card(c, st, &th, item_r, idx, grid_hover, true);
        }
    }
    st.pop_hit_clip();
    c.pop_clip();
    let sb_scroll = st.list_scroll_y;
    let sb_max = st.list_max_scroll;
    let sb_reserve = st.has_right_resize_edge;
    draw_scrollbar(
        c,
        st,
        &th,
        ScrollbarTarget::CardList,
        grid_r,
        sb_scroll,
        sb_max,
        hover_pt,
        sb_reserve,
    );

    // 4. Footer Bar (30px)
    let footer_r = RectF::new(0.0, dip_h - footer_h, dip_w, footer_h);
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
        RectF::new(hk_x, footer_r.y, hk_w, footer_h),
        FontRole::Mono10,
        th.text_secondary,
        TextAlign::Right,
        true,
    );
    let sep_x = hk_x - 10.0;
    c.draw_text(
        "·",
        RectF::new(sep_x, footer_r.y, 10.0, footer_h),
        FontRole::Ui105,
        th.text_secondary,
        TextAlign::Center,
        true,
    );

    let mem_str = st.memory_text.clone();
    let mem_w = c.gfx.measure_text_width(&mem_str, FontRole::Mono10) + 12.0;
    let mem_r = RectF::new(sep_x - 2.0 - mem_w, footer_r.y + 4.0, mem_w, footer_h - 8.0);
    let mem_h = hover_pt.map(|(x, y)| mem_r.contains(x, y)).unwrap_or(false);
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

    let count_str = format!("{} ·", tr_fmt1(&lang, "SidebarRecordCount", st.cards.len()));
    c.draw_text(
        &count_str,
        RectF::new(mem_r.x - 86.0, footer_r.y, 82.0, footer_h),
        FontRole::Ui105,
        th.text_secondary,
        TextAlign::Right,
        true,
    );

    let tips_w = (mem_r.x - 96.0 - 16.0).max(0.0);
    if tips_w >= 88.0 {
        c.draw_text(
            tr(&lang, "BottomTips"),
            RectF::new(16.0, footer_r.y, tips_w, footer_h),
            FontRole::Ui105,
            th.text_secondary,
            TextAlign::Left,
            true,
        );
    }

    // 5. Centered Settings / Hotkeys Drawer Overlay (shares 100% of settings state & live preview!)
    if st.overlay == ActiveOverlay::CenteredSettings || st.overlay == ActiveOverlay::CenteredHotkeys {
        let is_hotkeys = st.overlay == ActiveOverlay::CenteredHotkeys;
        let op = copybox_core::theme::normalize_window_opacity(st.settings_mgr.settings.window_opacity);
        let dim_a = (36.0 + op * 79.0).round().clamp(36.0, 115.0) as u8;
        let drawer_a = (176.0 + op * 74.0).round().clamp(176.0, 250.0) as u8;
        c.fill_rounded(bounds, 12.0, Rgba::new(0, 0, 0, dim_a));
        st.push_hit(bounds, UiAction::CloseSettings, false);

        let base_dw: f32 = if is_hotkeys { 430.0 } else { 386.0 };
        let dw = base_dw.min((dip_w - 20.0).max(260.0));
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

            c.draw_text(
                tr(&lang, "HotkeysSectionTitle"),
                RectF::new(dr.x + 82.0, dr.y, 180.0, dh),
                FontRole::Title13Semi,
                th.text_primary,
                TextAlign::Left,
                true,
            );
            let rst_w = if lang == "en-US" { 58.0 } else { 68.0 };
            let rst_r = RectF::new(dr.x + dw - 12.0 - rst_w, dr.y + 8.0, rst_w, 26.0);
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
            c.draw_text(
                tr(&lang, "SettingsTitle"),
                RectF::new(dr.x + 16.0, dr.y, 140.0, dh),
                FontRole::Title13Semi,
                th.text_primary,
                TextAlign::Left,
                true,
            );
            let done_r = RectF::new(dr.x + dw - 66.0, dr.y + 8.0, 54.0, 26.0);
            let ver_badge = format!("v{}", copybox_core::APP_VERSION);
            let vw = (c.gfx.measure_text_width(&ver_badge, FontRole::Mono10) + 14.0).clamp(48.0, 68.0);
            let ver_r = RectF::new(done_r.x - vw - 8.0, dr.y + 10.0, vw, 22.0);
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
    draw_drop_hover_overlay(c, st, &th, bounds, corner_r);
    draw_resize_badge(c, st, &th, bounds);
    draw_card_drag_ghost(c, st, &th, bounds);
    draw_toast(c, st, &th, bounds, hover_pt);
    draw_hover_tooltip(c, st, &th, bounds, hover_pt);

    // Crisp anti-aliased 1px outer border along the true 12px R-corner perimeter (concentric radius = corner_r - 0.5)
    c.stroke_rounded(bounds.inset(0.5), corner_r - 0.5, 1.0, th.border);
}
