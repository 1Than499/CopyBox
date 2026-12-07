use copybox_core::hotkeys::{count_bound_hotkeys, effective_binding, HotkeyAction};
use copybox_core::i18n::{tr, tr_fmt1, tr_fmt2, tr_fmt3};
use copybox_core::models::ClipboardItem;
use copybox_core::theme::Rgba;

use crate::gfx::{Canvas, FontRole, RectF, TextAlign};
use crate::icons::{draw_icon, IconKind};
use crate::state::{ActiveOverlay, AppState, FocusedField, SidebarView, UiAction};
use crate::widgets::{
    draw_card, draw_drop_hover_overlay, draw_external_batch_bar, draw_icon_btn,
    draw_multi_select_bar, draw_pill_btn, draw_scrollbar, draw_segmented, draw_slider_row,
    draw_text_input, draw_toast, draw_toggle_row, draw_toolbar_icon_btn, draw_window_chrome,
    multi_select_bar_height, RgbaAlphaExt, ThemeRuntime,
};

pub fn card_height_sidebar(item: &ClipboardItem, font_scale: f32) -> f32 {
    let fs = font_scale.clamp(0.85, 1.40);
    let grow = (fs - 1.0).max(0.0);
    let shrink = (1.0 - fs).max(0.0);

    if item.is_image() {
        if item.has_ocr_text() {
            (136.0 + grow * 16.0).round()
        } else {
            (118.0 + grow * 8.0).round()
        }
    } else if item.is_file() {
        (80.0 + grow * 22.0).round()
    } else if copybox_core::card_meta::parse_color_swatch(&item.content).is_some() {
        (80.0 + grow * 22.0).round()
    } else if item.is_code() {
        (98.0 * (1.0 + grow * 0.78 - shrink * 0.35)).round()
    } else {
        let lines = item.content.lines().count();
        let chars = item.content.chars().count();
        if lines >= 3 || chars > 86 {
            (92.0 * (1.0 + grow * 0.82 - shrink * 0.40)).round()
        } else if lines == 2 || chars > 38 {
            (76.0 * (1.0 + grow * 0.68 - shrink * 0.35)).round()
        } else {
            (66.0 * (1.0 + grow * 0.50 - shrink * 0.28)).round()
        }
    }
}

pub fn render_sidebar(
    c: &mut Canvas<'_>,
    st: &mut AppState,
    dip_w: f32,
    dip_h: f32,
    hover_pt: Option<(f32, f32)>,
) {
    st.hit_zones.clear();
    st.hit_clip_stack.clear();
    st.hovered_card_idx = None;
    st.hovered_card_rect = None;
    let th = ThemeRuntime::from_state(st);
    let bounds = RectF::new(0.0, 0.0, dip_w, dip_h);

    draw_window_chrome(c, st, &th, bounds, 0.0);

    // Top bar (46px)
    let header_h = 46.0;
    let header_r = RectF::new(0.0, 0.0, dip_w, header_h);
    c.fill_rect(header_r, th.header_bg);
    c.draw_line(0.0, header_h - 0.5, dip_w, header_h - 0.5, 1.0, th.border);

    let lang = st.lang().to_string();
    if st.sidebar_view == SidebarView::Settings || st.sidebar_view == SidebarView::Hotkeys {
        let is_hotkeys = st.sidebar_view == SidebarView::Hotkeys;
        let back_lbl = if lang == "en-US" { "Back" } else { "返回" };
        let back_r = RectF::new(10.0, 9.0, 66.0, 28.0);
        let back_h = hover_pt.map(|(x, y)| back_r.contains(x, y)).unwrap_or(false);
        c.fill_rounded(back_r, 7.0, if back_h { th.card_hover } else { th.card_bg });
        c.stroke_rounded(back_r.inset(0.5), 7.0, 1.0, if back_h { th.accent.with_alpha_override(130) } else { th.border });
        draw_icon(
            c,
            IconKind::Back,
            RectF::new(back_r.x + 8.0, back_r.y + 7.0, 14.0, 14.0),
            if back_h { th.accent } else { th.text_primary },
        );
        c.draw_text(
            back_lbl,
            RectF::new(back_r.x + 24.0, back_r.y, back_r.w - 28.0, back_r.h),
            FontRole::Ui115Med,
            if back_h { th.accent } else { th.text_primary },
            TextAlign::Left,
            true,
        );
        st.push_hit(
            back_r,
            if is_hotkeys {
                UiAction::CloseHotkeysView
            } else {
                UiAction::CloseSettings
            },
            true,
        );

        let hdr_title = if is_hotkeys {
            tr(&lang, "HotkeysSectionTitle")
        } else {
            tr(&lang, "SettingsTitle")
        };
        c.draw_text(
            hdr_title,
            RectF::new(86.0, 0.0, 150.0, header_h),
            FontRole::Title13Semi,
            th.text_primary,
            TextAlign::Left,
            true,
        );
        if is_hotkeys {
            let rst_w = if lang == "en-US" { 58.0 } else { 68.0 };
            let rst_r = RectF::new(dip_w - 10.0 - rst_w, 10.0, rst_w, 26.0);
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
        } else {
            let ver_badge = format!("v{}", copybox_core::APP_VERSION);
            c.draw_text(
                &ver_badge,
                RectF::new(dip_w - 72.0, 0.0, 60.0, header_h),
                FontRole::Mono10,
                th.text_secondary,
                TextAlign::Right,
                true,
            );
        }
    } else {
        // Tactile segmented button capsule for [Clipboard | Actions] with full half-zone hitboxes
        let right_tools_w = 118.0;
        let seg_r = RectF::new(10.0, 7.0, (dip_w - right_tools_w - 14.0).max(142.0), 32.0);
        c.fill_rounded(seg_r, 8.0, th.input_bg);
        c.stroke_rounded(seg_r.inset(0.5), 8.0, 1.0, th.border);

        let inner_pad = 3.0;
        let half_w = (seg_r.w - inner_pad * 2.0) * 0.5;
        let btn_h = seg_r.h - inner_pad * 2.0;

        let tab_defs = [
            (
                RectF::new(seg_r.x + inner_pad, seg_r.y + inner_pad, half_w, btn_h),
                SidebarView::Clipboard,
                IconKind::Clipboard,
                tr(&lang, "SidebarClipboard"),
            ),
            (
                RectF::new(seg_r.x + inner_pad + half_w, seg_r.y + inner_pad, half_w, btn_h),
                SidebarView::Actions,
                IconKind::Grid,
                tr(&lang, "SidebarActions"),
            ),
        ];

        for (tr_rect, view, ic, label) in tab_defs {
            let active = st.sidebar_view == view;
            let hov = hover_pt.map(|(x, y)| tr_rect.contains(x, y)).unwrap_or(false);
            if active {
                c.fill_rounded(tr_rect, 6.0, th.card_bg);
                c.stroke_rounded(
                    tr_rect.inset(0.5),
                    6.0,
                    1.0,
                    th.accent.with_alpha_override(125),
                );
            } else if hov {
                c.fill_rounded(tr_rect, 6.0, th.card_hover);
            }
            let fg = if active {
                th.accent
            } else if hov {
                th.text_primary
            } else {
                th.text_secondary
            };
            let tw = c.gfx.measure_text_width(label, FontRole::Ui115Med);
            let total_w = 14.0 + 6.0 + tw;
            let sx = tr_rect.x + (tr_rect.w - total_w) * 0.5;
            draw_icon(
                c,
                ic,
                RectF::new(sx, tr_rect.y + (tr_rect.h - 14.0) * 0.5, 14.0, 14.0),
                fg,
            );
            c.draw_text(
                label,
                RectF::new(sx + 20.0, tr_rect.y, tw + 4.0, tr_rect.h),
                if active {
                    FontRole::Ui115Med
                } else {
                    FontRole::Ui115
                },
                if active { th.text_primary } else { fg },
                TextAlign::Left,
                true,
            );
            st.push_hit(tr_rect, UiAction::SwitchTab(view), true);
        }

        // Right chrome buttons: LAN Phone, Quick Theme (Light/Dark), Pin, Settings (sliders icon)
        let btn_y = 11.0;
        let bs = 24.0;
        let gap = 3.0;
        let set_r = RectF::new(dip_w - 8.0 - bs, btn_y, bs, bs);
        let pin_r = RectF::new(set_r.x - gap - bs, btn_y, bs, bs);
        let thm_r = RectF::new(pin_r.x - gap - bs, btn_y, bs, bs);
        let lan_r = RectF::new(thm_r.x - gap - bs, btn_y, bs, bs);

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
            false,
            false,
            hover_pt.map(|(x, y)| set_r.contains(x, y)).unwrap_or(false),
            UiAction::OpenSettings,
        );
    }

    // Footer (30px)
    let footer_h = 30.0;
    let footer_r = RectF::new(0.0, dip_h - footer_h, dip_w, footer_h);
    let content_r = RectF::new(0.0, header_h, dip_w, (dip_h - header_h - footer_h).max(40.0));

    match st.sidebar_view {
        SidebarView::Clipboard => draw_sidebar_clipboard(c, st, &th, content_r, hover_pt),
        SidebarView::Actions => draw_sidebar_actions(c, st, &th, content_r, hover_pt),
        SidebarView::Settings => draw_settings_content(c, st, &th, content_r, hover_pt),
        SidebarView::Hotkeys => draw_hotkeys_content(c, st, &th, content_r, hover_pt),
    }

    // Footer bar
    c.fill_rect(footer_r, th.header_bg);
    c.draw_line(0.0, footer_r.y + 0.5, dip_w, footer_r.y + 0.5, 1.0, th.border);
    let count_str = tr_fmt1(&lang, "SidebarRecordCount", st.cards.len());
    let count_w = c.gfx.measure_text_width(&count_str, FontRole::Ui105);
    c.draw_text(
        &count_str,
        RectF::new(12.0, footer_r.y, count_w + 4.0, footer_h),
        FontRole::Ui105,
        th.text_secondary,
        TextAlign::Left,
        true,
    );
    let dot_x = 12.0 + count_w + 6.0;
    c.draw_text(
        "·",
        RectF::new(dot_x, footer_r.y, 10.0, footer_h),
        FontRole::Ui105,
        th.text_secondary,
        TextAlign::Center,
        true,
    );
    let mem_str = st.memory_text.clone();
    let mem_w = c.gfx.measure_text_width(&mem_str, FontRole::Mono10) + 10.0;
    let mem_r = RectF::new(dot_x + 10.0, footer_r.y + 4.0, mem_w, footer_h - 8.0);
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

    let main_hk_tip = effective_binding(&st.settings_mgr.settings, HotkeyAction::ToggleWindow);
    let hk_display = if main_hk_tip.is_empty() {
        tr(&lang, "HotkeysUnbound").to_string()
    } else {
        main_hk_tip
    };
    c.draw_text(
        &hk_display,
        RectF::new(dip_w - 110.0, footer_r.y, 98.0, footer_h),
        FontRole::Mono10,
        th.text_secondary,
        TextAlign::Right,
        true,
    );

    // Modals / Overlays
    draw_active_overlay(c, st, &th, bounds, hover_pt);

    // External drag-in highlight
    draw_drop_hover_overlay(c, st, &th, bounds, 0.0);

    // Floating Toast
    draw_toast(c, st, &th, bounds);
}

fn draw_sidebar_clipboard(
    c: &mut Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    area: RectF,
    hover_pt: Option<(f32, f32)>,
) {
    let lang = st.lang().to_string();
    let pad = 12.0;
    let mut y = area.y + 10.0;

    // Search row + [In-app Multi-Select] + [External Batch Collect] + [Scratchpad]
    let search_h = 32.0;
    let btn_w = 28.0;
    let btn_gap = 4.0;
    let tools_w = btn_w * 3.0 + btn_gap * 2.0;
    let search_r = RectF::new(area.x + pad, y, (area.w - pad * 2.0 - tools_w - 6.0).max(110.0), search_h);
    let search_state = st.search_input.clone();
    draw_text_input(
        c,
        st,
        th,
        search_r,
        FocusedField::Search,
        &search_state,
        tr(&lang, "SidebarSearchPlaceholder"),
        Some(IconKind::Search),
        false,
    );
    if !search_state.text.is_empty() {
        let clr_r = RectF::new(search_r.x + search_r.w - 24.0, search_r.y + 5.0, 20.0, 22.0);
        let h = hover_pt.map(|(x, y)| clr_r.contains(x, y)).unwrap_or(false);
        draw_icon_btn(c, st, th, clr_r, IconKind::Close, false, false, h, UiAction::ClearSearch);
    }

    let multi_r = RectF::new(search_r.x + search_r.w + 6.0, y, btn_w, search_h);
    let ext_r = RectF::new(multi_r.x + btn_w + btn_gap, y, btn_w, search_h);
    let note_r = RectF::new(ext_r.x + btn_w + btn_gap, y, btn_w, search_h);

    let multi_active = st.multi_select_mode || !st.selected_card_ids.is_empty();
    draw_toolbar_icon_btn(
        c,
        st,
        th,
        multi_r,
        IconKind::CheckSquare,
        multi_active,
        hover_pt.map(|(x, y)| multi_r.contains(x, y)).unwrap_or(false),
        UiAction::ToggleMultiSelectMode,
    );
    draw_toolbar_icon_btn(
        c,
        st,
        th,
        ext_r,
        IconKind::LayersPlus,
        st.external_batch_active,
        hover_pt.map(|(x, y)| ext_r.contains(x, y)).unwrap_or(false),
        UiAction::ToggleExternalBatch,
    );
    draw_toolbar_icon_btn(
        c,
        st,
        th,
        note_r,
        IconKind::Note,
        st.scratchpad_expanded,
        hover_pt.map(|(x, y)| note_r.contains(x, y)).unwrap_or(false),
        UiAction::ToggleScratchpad,
    );
    y += search_h + 8.0;

    // Filter pills row
    let pills_r = RectF::new(area.x + pad, y, area.w - pad * 2.0, 24.0);
    draw_category_pills(c, st, th, pills_r, hover_pt);
    y += 32.0;

    // External Batch Copy active status banner
    if st.external_batch_active {
        let eb_h = 32.0;
        let eb_r = RectF::new(area.x + pad, y, area.w - pad * 2.0, eb_h);
        draw_external_batch_bar(c, st, th, eb_r, hover_pt);
        y += eb_h + 8.0;
    }

    // In-app Multi-Select action bar
    if st.multi_select_mode || !st.selected_card_ids.is_empty() {
        let bar_w = area.w - pad * 2.0;
        let ms_h = multi_select_bar_height(bar_w);
        let ms_r = RectF::new(area.x + pad, y, bar_w, ms_h);
        draw_multi_select_bar(c, st, th, ms_r, hover_pt);
        y += ms_h + 8.0;
    }

    // Collapsible Scratchpad
    if st.scratchpad_expanded {
        let sp_h = 84.0;
        let sp_r = RectF::new(area.x + pad, y, area.w - pad * 2.0, sp_h);
        c.fill_rounded(sp_r, 8.0, th.card_bg);
        c.stroke_rounded(sp_r.inset(0.5), 8.0, 1.0, th.border);
        let sp_hdr_r = RectF::new(sp_r.x, sp_r.y, sp_r.w - 96.0, 24.0);
        st.push_hit(sp_hdr_r, UiAction::ToggleScratchpad, true);
        c.draw_text(
            tr(&lang, "ScratchpadTitle"),
            RectF::new(sp_r.x + 10.0, sp_r.y + 4.0, 80.0, 20.0),
            FontRole::Ui105,
            th.text_secondary,
            TextAlign::Left,
            true,
        );
        let copy_r = RectF::new(sp_r.x + sp_r.w - 92.0, sp_r.y + 4.0, 42.0, 19.0);
        let clr_r = RectF::new(sp_r.x + sp_r.w - 46.0, sp_r.y + 4.0, 40.0, 19.0);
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
            false,
            hover_pt.map(|(x, y)| clr_r.contains(x, y)).unwrap_or(false),
            UiAction::ClearScratchpad,
        );
        let input_r = RectF::new(sp_r.x + 6.0, sp_r.y + 26.0, sp_r.w - 12.0, sp_h - 32.0);
        let sp_state = st.scratchpad_input.clone();
        draw_text_input(
            c,
            st,
            th,
            input_r,
            FocusedField::Scratchpad,
            &sp_state,
            tr(&lang, "ScratchpadPlaceholder"),
            None,
            true,
        );
        y += sp_h + 8.0;
    }

    // Paste Queue bar
    if !st.paste_queue.is_empty() {
        let q_h = 30.0;
        let q_r = RectF::new(area.x + pad, y, area.w - pad * 2.0, q_h);
        c.fill_rounded(q_r, 7.0, th.accent_soft);
        c.stroke_rounded(q_r.inset(0.5), 7.0, 1.0, th.accent.with_alpha_override(90));
        let q_lbl = tr_fmt1(&lang, "QueueCount", st.paste_queue.len());
        c.draw_text(
            &q_lbl,
            RectF::new(q_r.x + 10.0, q_r.y, 110.0, q_h),
            FontRole::Ui115Med,
            th.accent,
            TextAlign::Left,
            true,
        );
        let next_r = RectF::new(q_r.x + q_r.w - 108.0, q_r.y + 4.0, 58.0, 22.0);
        let clr_r = RectF::new(q_r.x + q_r.w - 46.0, q_r.y + 4.0, 40.0, 22.0);
        draw_pill_btn(
            c,
            st,
            th,
            next_r,
            tr(&lang, "QueuePasteNext"),
            false,
            true,
            false,
            hover_pt.map(|(x, y)| next_r.contains(x, y)).unwrap_or(false),
            UiAction::PasteNextQueue,
        );
        draw_pill_btn(
            c,
            st,
            th,
            clr_r,
            tr(&lang, "QueueClear"),
            false,
            false,
            false,
            hover_pt.map(|(x, y)| clr_r.contains(x, y)).unwrap_or(false),
            UiAction::ClearQueue,
        );
        y += q_h + 8.0;
    }

    // Virtualized Card List (adapts card heights cleanly to live font_scale)
    let list_r = RectF::new(area.x, y, area.w, (area.y + area.h - y).max(40.0));
    let font_sc = c.gfx.font_scale;
    let gap = 7.0;
    let total_h: f32 = st
        .cards
        .iter()
        .map(|it| card_height_sidebar(it, font_sc) + gap)
        .sum::<f32>()
        + 10.0;
    st.list_max_scroll = (total_h - list_r.h).max(0.0);
    st.list_scroll_y = st.list_scroll_y.clamp(0.0, st.list_max_scroll);

    c.push_clip(list_r);
    st.push_hit_clip(list_r);
    let mut cur_y = list_r.y + 2.0 - st.list_scroll_y;
    let card_w = list_r.w - pad * 2.0;
    let count = st.cards.len();
    for idx in 0..count {
        let ch = card_height_sidebar(&st.cards[idx], font_sc);
        let next_y = cur_y + ch + gap;
        if cur_y + ch >= list_r.y - 20.0 && cur_y <= list_r.y + list_r.h + 20.0 {
            let cr = RectF::new(list_r.x + pad, cur_y, card_w, ch);
            let card_hover = hover_pt.filter(|&(hx, hy)| list_r.contains(hx, hy));
            draw_card(c, st, th, cr, idx, card_hover, false);
        }
        cur_y = next_y;
    }
    st.pop_hit_clip();
    c.pop_clip();
    draw_scrollbar(c, th, list_r, st.list_scroll_y, st.list_max_scroll);
}

pub fn draw_category_pills(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    area: RectF,
    hover_pt: Option<(f32, f32)>,
) {
    let lang = st.lang().to_string();
    let built_ins = [
        ("all", tr(&lang, "SidebarFilterAll").to_string()),
        ("text", tr(&lang, "SidebarFilterText").to_string()),
        ("image", tr(&lang, "SidebarFilterImage").to_string()),
        ("file", tr(&lang, "SidebarFilterFile").to_string()),
        ("code", tr(&lang, "SidebarFilterCode").to_string()),
        ("pinned", tr(&lang, "SidebarFilterPinned").to_string()),
    ];
    let tags: Vec<String> = st.custom_tags.iter().map(|t| t.tag_name.clone()).collect();
    let active_cat = st.active_category.clone();

    let plus_w = 24.0;
    let clip_area = RectF::new(area.x, area.y, (area.w - plus_w - 4.0).max(40.0), area.h);
    c.push_clip(clip_area);
    st.push_hit_clip(clip_area);
    let mut x = clip_area.x - st.pills_scroll_x;
    for (cat_id, label) in built_ins {
        let pw = (c.gfx.measure_text_width(&label, FontRole::Ui115) + 18.0).max(40.0);
        let r = RectF::new(x, clip_area.y, pw, clip_area.h);
        if r.x + r.w >= clip_area.x && r.x <= clip_area.x + clip_area.w {
            let hov = hover_pt
                .filter(|&(hx, hy)| clip_area.contains(hx, hy))
                .map(|(hx, hy)| r.contains(hx, hy))
                .unwrap_or(false);
            draw_pill_btn(
                c,
                st,
                th,
                r,
                &label,
                active_cat == cat_id,
                false,
                false,
                hov,
                UiAction::SelectCategory(cat_id.to_string()),
            );
        }
        x += pw + 5.0;
    }

    for tag_name in tags {
        let cat_key = format!("tag:{tag_name}");
        let pw = (c.gfx.measure_text_width(&tag_name, FontRole::Ui115) + 18.0).clamp(42.0, 110.0);
        let r = RectF::new(x, clip_area.y, pw, clip_area.h);
        if r.x + r.w >= clip_area.x && r.x <= clip_area.x + clip_area.w {
            let hov = hover_pt
                .filter(|&(hx, hy)| clip_area.contains(hx, hy))
                .map(|(hx, hy)| r.contains(hx, hy))
                .unwrap_or(false);
            draw_pill_btn(
                c,
                st,
                th,
                r,
                &tag_name,
                active_cat == cat_key,
                false,
                false,
                hov,
                UiAction::SelectCategory(cat_key),
            );
        }
        x += pw + 5.0;
    }
    st.pop_hit_clip();
    c.pop_clip();

    // Pinned '+' add-group button on right edge (always accessible)
    let plus_r = RectF::new(area.x + area.w - plus_w, area.y, plus_w, area.h);
    let plus_hov = hover_pt.map(|(hx, hy)| plus_r.contains(hx, hy)).unwrap_or(false);
    draw_toolbar_icon_btn(
        c,
        st,
        th,
        plus_r,
        IconKind::Plus,
        false,
        plus_hov,
        UiAction::OpenAddTagOverlay,
    );
}

fn draw_sidebar_actions(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    area: RectF,
    hover_pt: Option<(f32, f32)>,
) {
    let lang = st.lang().to_string();
    let pad = 12.0;
    let w = area.w - pad * 2.0;
    let mut y = area.y + 12.0;

    // Now Playing Media Bar
    if st.media.has_media {
        let mr = RectF::new(area.x + pad, y, w, 52.0);
        c.fill_rounded(mr, 8.0, th.card_bg);
        c.stroke_rounded(mr.inset(0.5), 8.0, 1.0, th.border);
        let title = if st.media.title.is_empty() {
            "Media".to_string()
        } else {
            st.media.title.clone()
        };
        let artist = st.media.artist.clone();
        c.draw_text(
            &title,
            RectF::new(mr.x + 10.0, mr.y + 7.0, mr.w - 102.0, 18.0),
            FontRole::Ui115Med,
            th.text_primary,
            TextAlign::Left,
            true,
        );
        c.draw_text(
            &artist,
            RectF::new(mr.x + 10.0, mr.y + 27.0, mr.w - 102.0, 16.0),
            FontRole::Ui10,
            th.text_secondary,
            TextAlign::Left,
            true,
        );
        let b1 = RectF::new(mr.x + mr.w - 86.0, mr.y + 13.0, 24.0, 26.0);
        let b2 = RectF::new(mr.x + mr.w - 58.0, mr.y + 13.0, 24.0, 26.0);
        let b3 = RectF::new(mr.x + mr.w - 30.0, mr.y + 13.0, 24.0, 26.0);
        let play_ic = if st.media.is_playing {
            IconKind::Pause
        } else {
            IconKind::Play
        };
        draw_icon_btn(
            c,
            st,
            th,
            b1,
            IconKind::Prev,
            false,
            false,
            hover_pt.map(|(x, y)| b1.contains(x, y)).unwrap_or(false),
            UiAction::MediaPrev,
        );
        draw_icon_btn(
            c,
            st,
            th,
            b2,
            play_ic,
            st.media.is_playing,
            false,
            hover_pt.map(|(x, y)| b2.contains(x, y)).unwrap_or(false),
            UiAction::MediaPlayPause,
        );
        draw_icon_btn(
            c,
            st,
            th,
            b3,
            IconKind::Next,
            false,
            false,
            hover_pt.map(|(x, y)| b3.contains(x, y)).unwrap_or(false),
            UiAction::MediaNext,
        );
        y += 62.0;
    }

    // Section: System Core Controls
    c.draw_text(
        tr(&lang, "SidebarCoreActions"),
        RectF::new(area.x + pad + 2.0, y, w, 18.0),
        FontRole::Ui105,
        th.text_secondary,
        TextAlign::Left,
        true,
    );
    y += 22.0;

    let tiles = [
        (IconKind::Wifi, "Wi-Fi", UiAction::SysOpenWifi),
        (
            IconKind::Bluetooth,
            if lang == "en-US" { "Bluetooth" } else { "蓝牙" },
            UiAction::SysOpenBluetooth,
        ),
        (
            IconKind::Settings,
            tr(&lang, "ToolTipSettings"),
            UiAction::SysOpenSettings,
        ),
        (
            IconKind::Scissors,
            if lang == "en-US" { "Snip" } else { "截图" },
            UiAction::SysOpenSnip,
        ),
        (
            IconKind::Moon,
            tr(&lang, "TileWinTheme"),
            UiAction::SysToggleWinTheme,
        ),
        (
            IconKind::Mic,
            tr(&lang, "TileMicMute"),
            UiAction::SysToggleMicMute,
        ),
    ];

    let cols = 3;
    let gap = 7.0;
    let tile_w = (w - gap * (cols as f32 - 1.0)) / cols as f32;
    let tile_h = 54.0;
    for (i, (ic, lbl, act)) in tiles.into_iter().enumerate() {
        let col = i % cols;
        let row = i / cols;
        let tr_rect = RectF::new(
            area.x + pad + col as f32 * (tile_w + gap),
            y + row as f32 * (tile_h + gap),
            tile_w,
            tile_h,
        );
        let hov = hover_pt.map(|(x, y)| tr_rect.contains(x, y)).unwrap_or(false);
        c.fill_rounded(tr_rect, 8.0, if hov { th.card_hover } else { th.card_bg });
        c.stroke_rounded(tr_rect.inset(0.5), 8.0, 1.0, th.border);
        draw_icon(
            c,
            ic,
            RectF::new(tr_rect.x + (tr_rect.w - 16.0) * 0.5, tr_rect.y + 10.0, 16.0, 16.0),
            if hov { th.accent } else { th.text_primary },
        );
        c.draw_text(
            lbl,
            RectF::new(tr_rect.x + 4.0, tr_rect.y + 30.0, tr_rect.w - 8.0, 16.0),
            FontRole::Ui105,
            if hov { th.text_primary } else { th.text_secondary },
            TextAlign::Center,
            true,
        );
        st.push_hit(tr_rect, act, true);
    }
    y += 2.0 * (tile_h + gap) + 2.0;

    // Clear system clipboard sleek button
    let clr_clip_r = RectF::new(area.x + pad, y, w, 30.0);
    draw_pill_btn(
        c,
        st,
        th,
        clr_clip_r,
        tr(&lang, "TileClearClip"),
        false,
        false,
        false,
        hover_pt.map(|(x, y)| clr_clip_r.contains(x, y)).unwrap_or(false),
        UiAction::SysClearClipboard,
    );
    y += 38.0;

    // Hardware Sliders Card (Brightness + Volume)
    let sl_card = RectF::new(area.x + pad, y, w, 92.0);
    c.fill_rounded(sl_card, 8.0, th.card_bg);
    c.stroke_rounded(sl_card.inset(0.5), 8.0, 1.0, th.border);
    let br_val = st.brightness;
    let vol_val = st.volume;
    let vol_muted = st.vol_muted;
    let _ = draw_slider_row(
        c,
        st,
        th,
        RectF::new(sl_card.x + 8.0, sl_card.y + 6.0, sl_card.w - 16.0, 38.0),
        Some(IconKind::Sun),
        tr(&lang, "SidebarBrightness"),
        &format!("{br_val}%"),
        br_val as f32 / 100.0,
        UiAction::SliderBrightness,
    );
    let vol_lbl = if vol_muted {
        format!("{} (M)", tr(&lang, "SidebarVolume"))
    } else {
        tr(&lang, "SidebarVolume").to_string()
    };
    let _ = draw_slider_row(
        c,
        st,
        th,
        RectF::new(sl_card.x + 8.0, sl_card.y + 46.0, sl_card.w - 16.0, 38.0),
        Some(IconKind::Volume),
        &vol_lbl,
        &format!("{vol_val}%"),
        vol_val as f32 / 100.0,
        UiAction::SliderVolume,
    );
    // Click volume icon to toggle mute
    st.push_hit(
        RectF::new(sl_card.x + 8.0, sl_card.y + 46.0, 26.0, 22.0),
        UiAction::ToggleVolumeMute,
        true,
    );
    y += 102.0;

    // Section: Custom Actions
    c.draw_text(
        tr(&lang, "SidebarCustomActions"),
        RectF::new(area.x + pad + 2.0, y, w - 70.0, 24.0),
        FontRole::Ui105,
        th.text_secondary,
        TextAlign::Left,
        true,
    );
    let add_r = RectF::new(area.x + pad + w - 58.0, y, 58.0, 24.0);
    draw_pill_btn(
        c,
        st,
        th,
        add_r,
        &format!("+ {}", tr(&lang, "SidebarAddAction")),
        false,
        false,
        false,
        hover_pt.map(|(x, y)| add_r.contains(x, y)).unwrap_or(false),
        UiAction::OpenAddActionOverlay,
    );
    y += 30.0;

    let actions = st.settings_mgr.settings.custom_actions.clone();
    let avail_h = (area.y + area.h - y - 8.0).max(20.0);
    let avail_r = RectF::new(area.x, y, area.w, avail_h);
    c.push_clip(avail_r);
    st.push_hit_clip(avail_r);
    for (i, act) in actions.iter().enumerate() {
        let row_r = RectF::new(area.x + pad, y, w, 36.0);
        if row_r.y + row_r.h > area.y + area.h {
            break;
        }
        let hov = hover_pt.map(|(x, y)| row_r.contains(x, y)).unwrap_or(false);
        c.fill_rounded(row_r, 7.0, if hov { th.card_hover } else { th.card_bg });
        c.stroke_rounded(row_r.inset(0.5), 7.0, 1.0, th.border);
        c.draw_text(
            &act.name,
            RectF::new(row_r.x + 12.0, row_r.y, row_r.w - 96.0, row_r.h),
            FontRole::Ui115Med,
            th.text_primary,
            TextAlign::Left,
            true,
        );
        if !act.hotkey.is_empty() {
            c.draw_text(
                &act.hotkey,
                RectF::new(row_r.x + row_r.w - 92.0, row_r.y, 60.0, row_r.h),
                FontRole::Mono10,
                th.text_secondary,
                TextAlign::Right,
                true,
            );
        }
        st.push_hit(row_r, UiAction::RunCustomAction(i), true);

        if hov {
            let del_r = RectF::new(row_r.x + row_r.w - 28.0, row_r.y + 7.0, 22.0, 22.0);
            let dh = hover_pt.map(|(x, y)| del_r.contains(x, y)).unwrap_or(false);
            draw_icon_btn(
                c,
                st,
                th,
                del_r,
                IconKind::Trash,
                false,
                true,
                dh,
                UiAction::DeleteCustomAction(i),
            );
        }
        y += 42.0;
    }
    st.pop_hit_clip();
    c.pop_clip();
}

/// Shared Settings scroll view used by both SidebarWindow and CenteredWindow overlay.
pub fn draw_settings_content(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    area: RectF,
    hover_pt: Option<(f32, f32)>,
) {
    let lang = st.lang().to_string();
    let s = st.settings_mgr.settings.clone();
    let pad = 14.0;
    let w = area.w - pad * 2.0;

    c.push_clip(area);
    st.push_hit_clip(area);
    let hover_in = hover_pt.filter(|&(hx, hy)| area.contains(hx, hy));
    let start_y = area.y + 10.0 - st.settings_scroll_y;
    let mut y = start_y;

    let section_title = |c: &Canvas<'_>, y: &mut f32, title: &str| {
        c.draw_text(
            title,
            RectF::new(area.x + pad + 2.0, *y, w, 18.0),
            FontRole::Ui105,
            th.text_secondary,
            TextAlign::Left,
            true,
        );
        *y += 22.0;
    };

    // 1. General
    section_title(c, &mut y, tr(&lang, "WindowModeTitle"));
    draw_segmented(
        c,
        st,
        th,
        RectF::new(area.x + pad, y, w, 28.0),
        &[
            (
                tr(&lang, "WindowModeSidebar"),
                s.window_mode.eq_ignore_ascii_case("Sidebar"),
                UiAction::SetWindowMode("Sidebar"),
            ),
            (
                tr(&lang, "WindowModeCentered"),
                s.window_mode.eq_ignore_ascii_case("Centered"),
                UiAction::SetWindowMode("Centered"),
            ),
        ],
        hover_in,
    );
    y += 34.0;

    // Main Hotkey quick presets + All-Features Shortcut Customizer entry button
    let cur_hk = effective_binding(&s, HotkeyAction::ToggleWindow);
    draw_segmented(
        c,
        st,
        th,
        RectF::new(area.x + pad, y, w, 26.0),
        &[
            (
                "Alt+V",
                cur_hk.eq_ignore_ascii_case("Alt+V"),
                UiAction::SetMainHotkey("Alt", "V"),
            ),
            (
                "Ctrl+Shift+V",
                cur_hk.eq_ignore_ascii_case("Ctrl+Shift+V")
                    || cur_hk.eq_ignore_ascii_case("Control+Shift+V"),
                UiAction::SetMainHotkey("Ctrl+Shift", "V"),
            ),
            (
                "Alt+Q",
                cur_hk.eq_ignore_ascii_case("Alt+Q"),
                UiAction::SetMainHotkey("Alt", "Q"),
            ),
        ],
        hover_in,
    );
    y += 32.0;

    let bound_cnt = count_bound_hotkeys(&s);
    let hk_btn_lbl = tr_fmt1(&lang, "HotkeysManageBtn", bound_cnt);
    let hk_btn_r = RectF::new(area.x + pad, y, w, 28.0);
    draw_pill_btn(
        c,
        st,
        th,
        hk_btn_r,
        &hk_btn_lbl,
        true,
        false,
        false,
        hover_in.map(|(x, y)| hk_btn_r.contains(x, y)).unwrap_or(false),
        UiAction::OpenHotkeysView,
    );
    y += 34.0;

    // Language
    draw_segmented(
        c,
        st,
        th,
        RectF::new(area.x + pad, y, w, 28.0),
        &[
            (tr(&lang, "LangZh"), s.language != "en-US", UiAction::SetLanguage("zh-CN")),
            (tr(&lang, "LangEn"), s.language == "en-US", UiAction::SetLanguage("en-US")),
        ],
        hover_in,
    );
    y += 34.0;

    // Dock Edge (Left / Right / Auto cursor-follow)
    let half = (w - 8.0) * 0.5;
    c.draw_text(
        tr(&lang, "DockEdgeLabel"),
        RectF::new(area.x + pad + 2.0, y, w, 16.0),
        FontRole::Ui10,
        th.text_secondary,
        TextAlign::Left,
        true,
    );
    y += 18.0;
    let is_left = s.dock_edge.eq_ignore_ascii_case("Left");
    let is_auto = s.dock_edge.eq_ignore_ascii_case("Auto");
    let is_right = !is_left && !is_auto;
    draw_segmented(
        c,
        st,
        th,
        RectF::new(area.x + pad, y, w, 26.0),
        &[
            (tr(&lang, "DockEdgeLeft"), is_left, UiAction::SetDockEdge("Left")),
            (tr(&lang, "DockEdgeRight"), is_right, UiAction::SetDockEdge("Right")),
            (tr(&lang, "DockEdgeAuto"), is_auto, UiAction::SetDockEdge("Auto")),
        ],
        hover_in,
    );
    y += 32.0;

    // Monitor Strategy
    c.draw_text(
        tr(&lang, "MonitorStrategyLabel"),
        RectF::new(area.x + pad + 2.0, y, w, 16.0),
        FontRole::Ui10,
        th.text_secondary,
        TextAlign::Left,
        true,
    );
    y += 18.0;
    draw_segmented(
        c,
        st,
        th,
        RectF::new(area.x + pad, y, w, 26.0),
        &[
            (
                tr(&lang, "MonitorFollowCursor"),
                !s.monitor_strategy.eq_ignore_ascii_case("PrimaryOnly"),
                UiAction::SetMonitorStrategy("FollowCursor"),
            ),
            (
                tr(&lang, "MonitorPrimaryOnly"),
                s.monitor_strategy.eq_ignore_ascii_case("PrimaryOnly"),
                UiAction::SetMonitorStrategy("PrimaryOnly"),
            ),
        ],
        hover_in,
    );
    y += 32.0;

    // Sidebar custom height slider (45%..100%) + quick presets
    let sb_h_pct = s.sidebar_height_percent.clamp(45, 100);
    let _ = draw_slider_row(
        c,
        st,
        th,
        RectF::new(area.x + pad, y, w, 38.0),
        None,
        tr(&lang, "SidebarHeightLabel"),
        &format!("{sb_h_pct}%"),
        ((sb_h_pct - 45) as f32 / 55.0).clamp(0.0, 1.0),
        UiAction::SliderSidebarHeight,
    );
    y += 40.0;
    draw_segmented(
        c,
        st,
        th,
        RectF::new(area.x + pad, y, w, 24.0),
        &[
            ("60%", sb_h_pct == 60, UiAction::SetSidebarHeight(60)),
            ("75%", sb_h_pct == 75, UiAction::SetSidebarHeight(75)),
            ("90%", sb_h_pct == 90, UiAction::SetSidebarHeight(90)),
            ("100%", sb_h_pct == 100, UiAction::SetSidebarHeight(100)),
        ],
        hover_in,
    );
    y += 30.0;

    // Sidebar vertical alignment (Top down / Center / Bottom up)
    let is_align_top = s.sidebar_vertical_align.eq_ignore_ascii_case("Top");
    let is_align_bottom = s.sidebar_vertical_align.eq_ignore_ascii_case("Bottom");
    let is_align_center = !is_align_top && !is_align_bottom;
    draw_segmented(
        c,
        st,
        th,
        RectF::new(area.x + pad, y, w, 26.0),
        &[
            (
                tr(&lang, "SidebarAlignTop"),
                is_align_top,
                UiAction::SetSidebarVerticalAlign("Top"),
            ),
            (
                tr(&lang, "SidebarAlignCenter"),
                is_align_center,
                UiAction::SetSidebarVerticalAlign("Center"),
            ),
            (
                tr(&lang, "SidebarAlignBottom"),
                is_align_bottom,
                UiAction::SetSidebarVerticalAlign("Bottom"),
            ),
        ],
        hover_in,
    );
    y += 32.0;

    draw_toggle_row(
        c,
        st,
        th,
        RectF::new(area.x + pad, y, w, 28.0),
        tr(&lang, "ChkHoverPreview"),
        s.enable_hover_preview,
        hover_in,
        UiAction::ToggleHoverPreview,
    );
    y += 30.0;

    draw_toggle_row(
        c,
        st,
        th,
        RectF::new(area.x + pad, y, w, 28.0),
        tr(&lang, "StartWithWindows"),
        s.start_with_windows,
        hover_in,
        UiAction::ToggleStartWithWindows,
    );
    y += 36.0;

    // 2. Appearance
    section_title(c, &mut y, tr(&lang, "AppearanceTitle"));
    let themes: [(&'static str, &str); 6] = [
        ("Dark", tr(&lang, "ThemeDarkShort")),
        ("Light", tr(&lang, "ThemeLightShort")),
        ("Aurora", tr(&lang, "ThemeAuroraShort")),
        ("Sunset", tr(&lang, "ThemeSunsetShort")),
        ("Ocean", tr(&lang, "ThemeOceanShort")),
        ("Custom", tr(&lang, "ThemeCustomShort")),
    ];
    let t_gap = 6.0;
    let t_w = (w - t_gap * 2.0) / 3.0;
    for (i, (id, lbl)) in themes.into_iter().enumerate() {
        let r = RectF::new(
            area.x + pad + (i % 3) as f32 * (t_w + t_gap),
            y + (i / 3) as f32 * 32.0,
            t_w,
            26.0,
        );
        let active = s.theme_mode.eq_ignore_ascii_case(id);
        let hov = hover_in.map(|(x, y)| r.contains(x, y)).unwrap_or(false);
        let act = if id == "Custom" {
            UiAction::BrowseWallpaper
        } else {
            UiAction::SetTheme(id)
        };
        draw_pill_btn(c, st, th, r, lbl, active, false, false, hov, act);
    }
    y += 68.0;

    // Font size slider (85%..140%) + 4 quick presets
    let font_pct = s.font_size_percent.clamp(85, 140);
    let _ = draw_slider_row(
        c,
        st,
        th,
        RectF::new(area.x + pad, y, w, 38.0),
        None,
        tr(&lang, "FontSizeLabel"),
        &format!("{font_pct}%"),
        ((font_pct - 85) as f32 / 55.0).clamp(0.0, 1.0),
        UiAction::SliderFontSize,
    );
    y += 40.0;
    draw_segmented(
        c,
        st,
        th,
        RectF::new(area.x + pad, y, w, 24.0),
        &[
            (
                tr(&lang, "FontSizeSmall"),
                font_pct == 90,
                UiAction::SetFontSizePercent(90),
            ),
            (
                tr(&lang, "FontSizeNormal"),
                font_pct == 100,
                UiAction::SetFontSizePercent(100),
            ),
            (
                tr(&lang, "FontSizeLarge"),
                font_pct == 115,
                UiAction::SetFontSizePercent(115),
            ),
            (
                tr(&lang, "FontSizeXLarge"),
                font_pct == 130,
                UiAction::SetFontSizePercent(130),
            ),
        ],
        hover_in,
    );
    y += 32.0;

    // Transparency slider (0% = opaque 1.0, 85% = 0.15)
    let op_norm = copybox_core::theme::normalize_window_opacity(s.window_opacity);
    let transp_pct = ((1.0 - op_norm) * 100.0).round().clamp(0.0, 85.0) as i32;
    let _ = draw_slider_row(
        c,
        st,
        th,
        RectF::new(area.x + pad, y, w, 38.0),
        None,
        tr(&lang, "OpacityLabel"),
        &format!("{transp_pct}%"),
        (transp_pct as f32 / 85.0).clamp(0.0, 1.0),
        UiAction::SliderOpacity,
    );
    y += 44.0;

    // Backdrop material
    draw_segmented(
        c,
        st,
        th,
        RectF::new(area.x + pad, y, w, 26.0),
        &[
            (
                tr(&lang, "BackdropDefault"),
                !s.backdrop_material.eq_ignore_ascii_case("Mica")
                    && !s.backdrop_material.eq_ignore_ascii_case("Acrylic"),
                UiAction::SetBackdrop("Default"),
            ),
            (
                tr(&lang, "BackdropMica"),
                s.backdrop_material.eq_ignore_ascii_case("Mica"),
                UiAction::SetBackdrop("Mica"),
            ),
            (
                tr(&lang, "BackdropAcrylic"),
                s.backdrop_material.eq_ignore_ascii_case("Acrylic"),
                UiAction::SetBackdrop("Acrylic"),
            ),
        ],
        hover_in,
    );
    y += 32.0;

    draw_toggle_row(
        c,
        st,
        th,
        RectF::new(area.x + pad, y, w, 28.0),
        tr(&lang, "ChkSoundEffects"),
        s.enable_sound_effects,
        hover_in,
        UiAction::ToggleSoundEffects,
    );
    y += 36.0;

    // 3. Privacy & DND
    section_title(c, &mut y, tr(&lang, "SmartGuardTitle"));
    draw_toggle_row(
        c,
        st,
        th,
        RectF::new(area.x + pad, y, w, 28.0),
        tr(&lang, "ChkFullscreenDnd"),
        s.enable_fullscreen_dnd,
        hover_in,
        UiAction::ToggleFullscreenDnd,
    );
    y += 30.0;
    draw_toggle_row(
        c,
        st,
        th,
        RectF::new(area.x + pad, y, w, 28.0),
        tr(&lang, "ChkManualDnd"),
        s.is_manual_dnd_mode,
        hover_in,
        UiAction::ToggleManualDnd,
    );
    y += 30.0;
    draw_toggle_row(
        c,
        st,
        th,
        RectF::new(area.x + pad, y, w, 28.0),
        tr(&lang, "ChkAutoMaskSensitive"),
        s.auto_mask_sensitive_data,
        hover_in,
        UiAction::ToggleAutoMask,
    );
    y += 30.0;
    draw_toggle_row(
        c,
        st,
        th,
        RectF::new(area.x + pad, y, w, 28.0),
        tr(&lang, "ChkIgnorePasswordManagers"),
        s.ignore_password_managers,
        hover_in,
        UiAction::ToggleIgnorePwdManagers,
    );
    y += 32.0;
    let bl_state = st.blacklist_input.clone();
    draw_text_input(
        c,
        st,
        th,
        RectF::new(area.x + pad, y, w, 28.0),
        FocusedField::Blacklist,
        &bl_state,
        &format!("{} (e.g. keepass, 1password)", tr(&lang, "PrivacyBlacklistLabel")),
        None,
        false,
    );
    y += 38.0;

    // 4. Storage & Behavior
    section_title(c, &mut y, tr(&lang, "StoragePathTitle"));
    draw_toggle_row(
        c,
        st,
        th,
        RectF::new(area.x + pad, y, w, 28.0),
        tr(&lang, "ChkDeduplicateOnCopy"),
        s.deduplicate_on_copy,
        hover_in,
        UiAction::ToggleDeduplicate,
    );
    y += 32.0;

    draw_segmented(
        c,
        st,
        th,
        RectF::new(area.x + pad, y, w, 26.0),
        &[
            ("200", s.max_history_count == 200, UiAction::SetMaxHistory(200)),
            ("500", s.max_history_count == 500, UiAction::SetMaxHistory(500)),
            ("1000", s.max_history_count == 1000, UiAction::SetMaxHistory(1000)),
            (
                tr(&lang, "MaxHistoryUnlimited"),
                s.max_history_count <= 0,
                UiAction::SetMaxHistory(0),
            ),
        ],
        hover_in,
    );
    y += 34.0;

    draw_segmented(
        c,
        st,
        th,
        RectF::new(area.x + pad, y, w, 26.0),
        &[
            (
                tr(&lang, "DoubleClickCopy"),
                !s.double_click_action.eq_ignore_ascii_case("PasteAndHide"),
                UiAction::SetDoubleClickAction("CopyOnly"),
            ),
            (
                tr(&lang, "DoubleClickPaste"),
                s.double_click_action.eq_ignore_ascii_case("PasteAndHide"),
                UiAction::SetDoubleClickAction("PasteAndHide"),
            ),
        ],
        hover_in,
    );
    y += 32.0;

    let is_exit_close = s.close_action.eq_ignore_ascii_case("Exit")
        || s.close_action.eq_ignore_ascii_case("ExitApp");
    draw_segmented(
        c,
        st,
        th,
        RectF::new(area.x + pad, y, w, 26.0),
        &[
            (
                tr(&lang, "CloseActionTray"),
                !is_exit_close,
                UiAction::SetCloseAction("MinimizeToTray"),
            ),
            (
                tr(&lang, "CloseActionExit"),
                is_exit_close,
                UiAction::SetCloseAction("ExitApp"),
            ),
        ],
        hover_in,
    );
    y += 32.0;

    draw_toggle_row(
        c,
        st,
        th,
        RectF::new(area.x + pad, y, w, 28.0),
        tr(&lang, "DeactivateTitle"),
        s.hide_on_deactivate,
        hover_in,
        UiAction::ToggleHideOnDeactivate,
    );
    y += 30.0;

    draw_toggle_row(
        c,
        st,
        th,
        RectF::new(area.x + pad, y, w, 28.0),
        tr(&lang, "FollowAppDirCheck"),
        s.follow_app_directory,
        hover_in,
        UiAction::ToggleFollowAppDir,
    );
    y += 30.0;

    // Storage path display + Change button
    let path_r = RectF::new(area.x + pad, y, w - 66.0, 26.0);
    c.fill_rounded(path_r, 6.0, th.input_bg);
    c.draw_text(
        &s.storage_directory,
        RectF::new(path_r.x + 8.0, path_r.y, path_r.w - 16.0, path_r.h),
        FontRole::Mono10,
        th.text_secondary,
        TextAlign::Left,
        true,
    );
    let br_r = RectF::new(area.x + pad + w - 60.0, y, 60.0, 26.0);
    draw_pill_btn(
        c,
        st,
        th,
        br_r,
        tr(&lang, "BrowseButton"),
        false,
        false,
        false,
        hover_in.map(|(x, y)| br_r.contains(x, y)).unwrap_or(false),
        UiAction::BrowseStorageDir,
    );
    y += 36.0;

    // 5. Tools: OCR Backfill, Backup Export/Import, Stats, Clear & Exit
    let ocr_lbl = if let Some((done, total)) = st.ocr_backfill_progress {
        tr_fmt2(&lang, "BtnBackfillOcrWorking", done, total)
    } else {
        tr(&lang, "BtnBackfillOcr").to_string()
    };
    let ocr_r = RectF::new(area.x + pad, y, w, 28.0);
    draw_pill_btn(
        c,
        st,
        th,
        ocr_r,
        &ocr_lbl,
        st.ocr_backfill_progress.is_some(),
        false,
        false,
        hover_in.map(|(x, y)| ocr_r.contains(x, y)).unwrap_or(false),
        UiAction::StartBackfillOcr,
    );
    y += 34.0;

    let exp_r = RectF::new(area.x + pad, y, half, 28.0);
    let imp_r = RectF::new(area.x + pad + half + 8.0, y, half, 28.0);
    draw_pill_btn(
        c,
        st,
        th,
        exp_r,
        tr(&lang, "BtnExportBackup"),
        false,
        false,
        false,
        hover_in.map(|(x, y)| exp_r.contains(x, y)).unwrap_or(false),
        UiAction::ExportBackup,
    );
    draw_pill_btn(
        c,
        st,
        th,
        imp_r,
        tr(&lang, "BtnImportBackup"),
        false,
        false,
        false,
        hover_in.map(|(x, y)| imp_r.contains(x, y)).unwrap_or(false),
        UiAction::ImportBackup,
    );
    y += 36.0;

    let stats_str = tr_fmt3(
        &lang,
        "StatusInfoFormat",
        st.stats.total_count,
        st.stats.pinned_count,
        st.stats.image_count,
    );
    c.draw_text(
        &stats_str,
        RectF::new(area.x + pad, y, w, 18.0),
        FontRole::Ui105,
        th.text_secondary,
        TextAlign::Center,
        true,
    );
    y += 24.0;

    let admin_r = RectF::new(area.x + pad, y, w, 28.0);
    if st.is_elevated {
        c.fill_rounded(admin_r, 6.0, th.accent_soft);
        c.stroke_rounded(admin_r.inset(0.5), 6.0, 1.0, th.accent.with_alpha_override(120));
        c.draw_text(
            tr(&lang, "BadgeRunningAsAdmin"),
            admin_r,
            FontRole::Ui115Med,
            th.accent,
            TextAlign::Center,
            true,
        );
    } else {
        draw_pill_btn(
            c,
            st,
            th,
            admin_r,
            tr(&lang, "BtnRestartAsAdmin"),
            false,
            false,
            false,
            hover_in.map(|(x, y)| admin_r.contains(x, y)).unwrap_or(false),
            UiAction::RestartAsAdmin,
        );
    }
    y += 34.0;

    let clr_r = RectF::new(area.x + pad, y, half, 28.0);
    let exit_r = RectF::new(area.x + pad + half + 8.0, y, half, 28.0);
    draw_pill_btn(
        c,
        st,
        th,
        clr_r,
        tr(&lang, "TrayClear"),
        false,
        false,
        true,
        hover_in.map(|(x, y)| clr_r.contains(x, y)).unwrap_or(false),
        UiAction::ClearHistoryConfirm,
    );
    draw_pill_btn(
        c,
        st,
        th,
        exit_r,
        tr(&lang, "BtnExitApp"),
        false,
        false,
        true,
        hover_in.map(|(x, y)| exit_r.contains(x, y)).unwrap_or(false),
        UiAction::ExitApp,
    );
    y += 40.0;

    let total_content_h = y - start_y;
    st.settings_max_scroll = (total_content_h - area.h).max(0.0);
    st.settings_scroll_y = st.settings_scroll_y.clamp(0.0, st.settings_max_scroll);

    st.pop_hit_clip();
    c.pop_clip();
    draw_scrollbar(c, th, area, st.settings_scroll_y, st.settings_max_scroll);
}

/// Shared All-Features Keyboard Shortcuts customizer used by both Sidebar and Centered drawer.
pub fn draw_hotkeys_content(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    area: RectF,
    hover_pt: Option<(f32, f32)>,
) {
    let lang = st.lang().to_string();
    let s = st.settings_mgr.settings.clone();
    let recording = st.recording_hotkey;
    let pad = 12.0;
    let w = (area.w - pad * 2.0).max(160.0);

    // Sticky top guidance / recording status banner (28px)
    let banner_h = 28.0;
    let banner_r = RectF::new(area.x + pad, area.y + 8.0, w, banner_h);
    let is_rec = recording.is_some();
    c.fill_rounded(
        banner_r,
        6.0,
        if is_rec { th.accent_soft } else { th.input_bg },
    );
    c.stroke_rounded(
        banner_r.inset(0.5),
        6.0,
        1.0,
        if is_rec {
            th.accent.with_alpha_override(140)
        } else {
            th.border
        },
    );
    let banner_txt = if let Some(act) = recording {
        let act_name = tr(&lang, act.i18n_key());
        format!("{} · {}", tr(&lang, "HotkeysPressKey"), act_name)
    } else {
        tr(&lang, "HotkeysHint").to_string()
    };
    c.draw_text(
        &banner_txt,
        RectF::new(banner_r.x + 8.0, banner_r.y, banner_r.w - 16.0, banner_h),
        FontRole::Ui10,
        if is_rec { th.accent } else { th.text_secondary },
        TextAlign::Center,
        true,
    );

    let scroll_area = RectF::new(
        area.x,
        banner_r.y + banner_h + 8.0,
        area.w,
        (area.y + area.h - (banner_r.y + banner_h + 8.0)).max(40.0),
    );
    c.push_clip(scroll_area);
    st.push_hit_clip(scroll_area);
    let hover_in = hover_pt.filter(|&(hx, hy)| scroll_area.contains(hx, hy));

    let start_y = scroll_area.y + 2.0 - st.hotkeys_scroll_y;
    let mut y = start_y;

    let groups: [(&str, &[HotkeyAction]); 2] = [
        (tr(&lang, "HotkeysGlobalGroup"), HotkeyAction::ALL_GLOBAL),
        (tr(&lang, "HotkeysInAppGroup"), HotkeyAction::ALL_IN_APP),
    ];

    let ui_grow = (c.gfx.ui_font_scale - 1.0).max(0.0);
    let row_h = (32.0 + (ui_grow * 18.0).round()).max(32.0);
    let row_gap = 4.0;

    for (gi, (group_title, actions)) in groups.into_iter().enumerate() {
        if gi > 0 {
            y += 10.0;
        }
        if y + 20.0 >= scroll_area.y - 20.0 && y <= scroll_area.y + scroll_area.h + 20.0 {
            c.draw_text(
                group_title,
                RectF::new(scroll_area.x + pad + 2.0, y, w, 18.0),
                FontRole::Ui105,
                th.text_secondary,
                TextAlign::Left,
                true,
            );
        }
        y += 22.0;

        for &act in actions {
            let row_r = RectF::new(scroll_area.x + pad, y, w, row_h);
            let next_y = y + row_h + row_gap;
            if row_r.y + row_r.h >= scroll_area.y - 20.0
                && row_r.y <= scroll_area.y + scroll_area.h + 20.0
            {
                let is_this_rec = recording == Some(act);
                let row_hov = hover_in.map(|(hx, hy)| row_r.contains(hx, hy)).unwrap_or(false);
                let binding = effective_binding(&s, act);
                let has_binding = !binding.is_empty();

                c.fill_rounded(
                    row_r,
                    7.0,
                    if is_this_rec {
                        th.accent_soft
                    } else if row_hov {
                        th.card_hover
                    } else {
                        th.card_bg
                    },
                );
                c.stroke_rounded(
                    row_r.inset(0.5),
                    7.0,
                    if is_this_rec { 1.3 } else { 1.0 },
                    if is_this_rec { th.accent } else { th.border },
                );

                // Clear [×] button on far right when bound & not recording
                let mut right_edge = row_r.x + row_r.w - 6.0;
                if has_binding && !is_this_rec {
                    let clr_s = 20.0;
                    let clr_r = RectF::new(
                        right_edge - clr_s,
                        row_r.y + (row_h - clr_s) * 0.5,
                        clr_s,
                        clr_s,
                    );
                    let ch = hover_in.map(|(hx, hy)| clr_r.contains(hx, hy)).unwrap_or(false);
                    draw_icon_btn(
                        c,
                        st,
                        th,
                        clr_r,
                        IconKind::Close,
                        false,
                        true,
                        ch,
                        UiAction::ClearHotkey(act),
                    );
                    right_edge = clr_r.x - 4.0;
                }

                // Keycap pill button
                let cap_label = if is_this_rec {
                    tr(&lang, "HotkeysPressKey").to_string()
                } else if has_binding {
                    binding
                } else {
                    tr(&lang, "HotkeysUnbound").to_string()
                };
                let cap_font = if is_this_rec || !has_binding {
                    FontRole::Ui10
                } else {
                    FontRole::Mono10
                };
                let cap_w = (c.gfx.measure_text_width(&cap_label, cap_font) + 16.0)
                    .clamp(54.0, (w * 0.44).max(96.0));
                let cap_h = (22.0 + (ui_grow * 10.0).round()).max(22.0);
                let cap_r = RectF::new(
                    right_edge - cap_w,
                    row_r.y + (row_h - cap_h) * 0.5,
                    cap_w,
                    cap_h,
                );
                let cap_hov = hover_in.map(|(hx, hy)| cap_r.contains(hx, hy)).unwrap_or(false);

                let (cap_bg, cap_bd, cap_fg) = if is_this_rec {
                    (th.accent, th.accent, Rgba::new(255, 255, 255, 255))
                } else if has_binding {
                    (
                        if cap_hov { th.card_bg } else { th.input_bg },
                        if cap_hov { th.accent } else { th.border },
                        if cap_hov { th.accent } else { th.text_primary },
                    )
                } else {
                    (
                        if cap_hov { th.card_bg } else { th.input_bg.with_alpha_override(120) },
                        if cap_hov { th.accent.with_alpha_override(140) } else { th.border.with_alpha_override(140) },
                        if cap_hov { th.text_primary } else { th.text_secondary },
                    )
                };
                c.fill_rounded(cap_r, 5.0, cap_bg);
                c.stroke_rounded(cap_r.inset(0.5), 5.0, 1.0, cap_bd);
                c.draw_text(
                    &cap_label,
                    RectF::new(cap_r.x + 4.0, cap_r.y, (cap_r.w - 8.0).max(8.0), cap_r.h),
                    cap_font,
                    cap_fg,
                    TextAlign::Center,
                    true,
                );
                st.push_hit(cap_r, UiAction::StartRecordHotkey(act), true);

                // Feature name on left
                let lbl_w = (cap_r.x - (row_r.x + 10.0) - 6.0).max(40.0);
                c.draw_text(
                    tr(&lang, act.i18n_key()),
                    RectF::new(row_r.x + 10.0, row_r.y, lbl_w, row_h),
                    FontRole::Ui115,
                    th.text_primary,
                    TextAlign::Left,
                    true,
                );
            }
            y = next_y;
        }
    }

    y += 12.0;
    let total_h = y - start_y;
    st.hotkeys_max_scroll = (total_h - scroll_area.h).max(0.0);
    st.hotkeys_scroll_y = st.hotkeys_scroll_y.clamp(0.0, st.hotkeys_max_scroll);

    st.pop_hit_clip();
    c.pop_clip();
    draw_scrollbar(c, th, scroll_area, st.hotkeys_scroll_y, st.hotkeys_max_scroll);
}

pub fn draw_active_overlay(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    bounds: RectF,
    hover_pt: Option<(f32, f32)>,
) {
    let ov = st.overlay;
    if ov == ActiveOverlay::None
        || ov == ActiveOverlay::CenteredSettings
        || ov == ActiveOverlay::CenteredHotkeys
    {
        return;
    }

    // Dim backdrop (catches clicks outside modal)
    c.fill_rect(bounds, Rgba::new(0, 0, 0, 140));
    st.push_hit(bounds, UiAction::OverlayCancel, false);

    let lang = st.lang().to_string();
    match ov {
        ActiveOverlay::LanSync => {
            let mw = (bounds.w - 36.0).clamp(240.0, 312.0);
            let mh = 344.0;
            let mr = RectF::new(
                bounds.x + (bounds.w - mw) * 0.5,
                bounds.y + (bounds.h - mh) * 0.5,
                mw,
                mh,
            );
            c.fill_rounded(mr, 12.0, th.spec.surface.with_alpha(252));
            c.stroke_rounded(mr.inset(0.5), 12.0, 1.0, th.border);
            st.push_hit(mr, UiAction::FocusField(FocusedField::None), false);

            c.draw_text(
                tr(&lang, "LanSyncTitle"),
                RectF::new(mr.x + 16.0, mr.y + 14.0, mw - 32.0, 22.0),
                FontRole::Title13Semi,
                th.text_primary,
                TextAlign::Center,
                true,
            );
            c.draw_text(
                tr(&lang, "LanSyncSubTitle"),
                RectF::new(mr.x + 16.0, mr.y + 38.0, mw - 32.0, 18.0),
                FontRole::Ui105,
                th.text_secondary,
                TextAlign::Center,
                true,
            );

            // Render crisp QR vector matrix inside white frame
            let qr_box_s = 164.0;
            let qr_box = RectF::new(mr.x + (mw - qr_box_s) * 0.5, mr.y + 64.0, qr_box_s, qr_box_s);
            c.fill_rounded(qr_box, 10.0, Rgba::new(255, 255, 255, 255));
            if let Some(ref qr) = st.lan_qr {
                let quiet = 2;
                let total = (qr.size + quiet * 2) as f32;
                let cell = (qr_box_s - 12.0) / total;
                let ox = qr_box.x + 6.0;
                let oy = qr_box.y + 6.0;
                let dark = Rgba::new(0x11, 0x11, 0x14, 255);
                for row in 0..qr.size {
                    for col in 0..qr.size {
                        if qr.get(col, row) {
                            c.fill_rect(
                                RectF::new(
                                    ox + (col + quiet) as f32 * cell,
                                    oy + (row + quiet) as f32 * cell,
                                    cell + 0.35,
                                    cell + 0.35,
                                ),
                                dark,
                            );
                        }
                    }
                }
            }

            let url_str = st
                .lan_server
                .as_ref()
                .map(|s| s.pairing_url())
                .unwrap_or_else(|| st.lan_status.clone());
            c.draw_text(
                &url_str,
                RectF::new(mr.x + 14.0, mr.y + 238.0, mw - 28.0, 20.0),
                FontRole::Mono10,
                th.accent,
                TextAlign::Center,
                true,
            );

            let btn_y1 = mr.y + 266.0;
            let copy_r = RectF::new(mr.x + 16.0, btn_y1, mw - 32.0, 28.0);
            draw_pill_btn(
                c,
                st,
                th,
                copy_r,
                tr(&lang, "LanSyncCopyUrl"),
                false,
                true,
                false,
                hover_pt.map(|(x, y)| copy_r.contains(x, y)).unwrap_or(false),
                UiAction::LanCopyUrl,
            );
            let btn_y2 = mr.y + 302.0;
            let hw = (mw - 40.0) * 0.5;
            let hide_r = RectF::new(mr.x + 16.0, btn_y2, hw, 28.0);
            let stop_r = RectF::new(mr.x + 24.0 + hw, btn_y2, hw, 28.0);
            draw_pill_btn(
                c,
                st,
                th,
                hide_r,
                tr(&lang, "BtnDone"),
                false,
                false,
                false,
                hover_pt.map(|(x, y)| hide_r.contains(x, y)).unwrap_or(false),
                UiAction::LanHideOverlay,
            );
            draw_pill_btn(
                c,
                st,
                th,
                stop_r,
                tr(&lang, "LanSyncStopBtn"),
                false,
                false,
                true,
                hover_pt.map(|(x, y)| stop_r.contains(x, y)).unwrap_or(false),
                UiAction::LanStopService,
            );
        }
        ActiveOverlay::AddTag => {
            let mw = (bounds.w - 36.0).clamp(260.0, 324.0);
            let mh = 250.0;
            let mr = RectF::new(
                bounds.x + (bounds.w - mw) * 0.5,
                bounds.y + (bounds.h - mh) * 0.5,
                mw,
                mh,
            );
            c.fill_rounded(mr, 12.0, th.spec.surface.with_alpha(252));
            c.stroke_rounded(mr.inset(0.5), 12.0, 1.0, th.border);
            st.push_hit(mr, UiAction::FocusField(FocusedField::None), false);

            c.draw_text(
                tr(&lang, "AddTagDialogTitle"),
                RectF::new(mr.x + 16.0, mr.y + 14.0, mw - 32.0, 22.0),
                FontRole::Title13Semi,
                th.text_primary,
                TextAlign::Left,
                true,
            );
            let name_s = st.add_tag_name.clone();
            let icon_s = st.add_tag_icon.clone();
            let tpl_s = st.add_tag_template.clone();

            draw_text_input(
                c,
                st,
                th,
                RectF::new(mr.x + 16.0, mr.y + 46.0, mw - 92.0, 30.0),
                FocusedField::AddTagName,
                &name_s,
                if lang == "en-US" { "Group name" } else { "分组名称" },
                None,
                false,
            );
            draw_text_input(
                c,
                st,
                th,
                RectF::new(mr.x + mw - 68.0, mr.y + 46.0, 52.0, 30.0),
                FocusedField::AddTagIcon,
                &icon_s,
                "#",
                None,
                false,
            );
            draw_text_input(
                c,
                st,
                th,
                RectF::new(mr.x + 16.0, mr.y + 86.0, mw - 32.0, 104.0),
                FocusedField::AddTagTemplate,
                &tpl_s,
                if lang == "en-US" {
                    "Optional snippet template ({{date}}, {{input:Name=Default}})"
                } else {
                    "可选短语模板（支持 {{date}}、{{input:字段=默认}}）"
                },
                None,
                true,
            );

            let cancel_r = RectF::new(mr.x + mw - 148.0, mr.y + mh - 42.0, 62.0, 28.0);
            let save_r = RectF::new(mr.x + mw - 78.0, mr.y + mh - 42.0, 62.0, 28.0);
            draw_pill_btn(
                c,
                st,
                th,
                cancel_r,
                tr(&lang, "BtnCancel"),
                false,
                false,
                false,
                hover_pt.map(|(x, y)| cancel_r.contains(x, y)).unwrap_or(false),
                UiAction::OverlayCancel,
            );
            draw_pill_btn(
                c,
                st,
                th,
                save_r,
                tr(&lang, "BtnSaveTag"),
                false,
                true,
                false,
                hover_pt.map(|(x, y)| save_r.contains(x, y)).unwrap_or(false),
                UiAction::AddTagSave,
            );
        }
        ActiveOverlay::AddAction => {
            let mw = (bounds.w - 36.0).clamp(260.0, 324.0);
            let mh = 244.0;
            let mr = RectF::new(
                bounds.x + (bounds.w - mw) * 0.5,
                bounds.y + (bounds.h - mh) * 0.5,
                mw,
                mh,
            );
            c.fill_rounded(mr, 12.0, th.spec.surface.with_alpha(252));
            c.stroke_rounded(mr.inset(0.5), 12.0, 1.0, th.border);
            st.push_hit(mr, UiAction::FocusField(FocusedField::None), false);

            c.draw_text(
                tr(&lang, "SidebarAddAction"),
                RectF::new(mr.x + 16.0, mr.y + 14.0, mw - 32.0, 22.0),
                FontRole::Title13Semi,
                th.text_primary,
                TextAlign::Left,
                true,
            );
            let name_s = st.add_action_name.clone();
            let cmd_s = st.add_action_cmd.clone();
            let hk_s = st.add_action_hotkey.clone();
            draw_text_input(
                c,
                st,
                th,
                RectF::new(mr.x + 16.0, mr.y + 46.0, mw - 32.0, 30.0),
                FocusedField::AddActionName,
                &name_s,
                if lang == "en-US" { "Action name" } else { "动作名称" },
                None,
                false,
            );
            draw_text_input(
                c,
                st,
                th,
                RectF::new(mr.x + 16.0, mr.y + 84.0, mw - 32.0, 30.0),
                FocusedField::AddActionCmd,
                &cmd_s,
                if lang == "en-US" {
                    "Command / EXE path / URL"
                } else {
                    "命令 / 程序路径 / 网址"
                },
                None,
                false,
            );
            draw_text_input(
                c,
                st,
                th,
                RectF::new(mr.x + 16.0, mr.y + 122.0, mw - 32.0, 30.0),
                FocusedField::AddActionHotkey,
                &hk_s,
                if lang == "en-US" {
                    "Optional global hotkey (e.g. Ctrl+Alt+T)"
                } else {
                    "可选全局快捷键（如 Ctrl+Alt+T）"
                },
                None,
                false,
            );
            draw_toggle_row(
                c,
                st,
                th,
                RectF::new(mr.x + 16.0, mr.y + 160.0, mw - 32.0, 28.0),
                if lang == "en-US" {
                    "Activate running window"
                } else {
                    "优先唤醒已运行窗口"
                },
                st.add_action_activate,
                hover_pt,
                UiAction::AddActionToggleActivate,
            );

            let cancel_r = RectF::new(mr.x + mw - 148.0, mr.y + mh - 42.0, 62.0, 28.0);
            let save_r = RectF::new(mr.x + mw - 78.0, mr.y + mh - 42.0, 62.0, 28.0);
            draw_pill_btn(
                c,
                st,
                th,
                cancel_r,
                tr(&lang, "BtnCancel"),
                false,
                false,
                false,
                hover_pt.map(|(x, y)| cancel_r.contains(x, y)).unwrap_or(false),
                UiAction::OverlayCancel,
            );
            draw_pill_btn(
                c,
                st,
                th,
                save_r,
                tr(&lang, "BtnSaveTag"),
                false,
                true,
                false,
                hover_pt.map(|(x, y)| save_r.contains(x, y)).unwrap_or(false),
                UiAction::AddActionSave,
            );
        }
        ActiveOverlay::None
        | ActiveOverlay::CenteredSettings
        | ActiveOverlay::CenteredHotkeys => {}
    }
}
