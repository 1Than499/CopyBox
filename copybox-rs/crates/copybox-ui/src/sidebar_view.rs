use copybox_core::card_meta::{format_file_size, FileCardMeta};
use copybox_core::hotkeys::{
    count_bound_hotkeys, effective_binding, format_toggle_hotkey_display, HotkeyAction,
};
use copybox_core::i18n::{tr, tr_fmt1, tr_fmt2, tr_fmt3};
use copybox_core::models::{
    ClipboardItem, DoubleTapWakeMode, FileOutputMode, MouseWakeMode, RichOutputMode, SnippetItem,
    ALL_CUSTOMIZABLE_CATEGORIES, ALL_SEARCH_TOOLBAR_BUTTONS,
};
use copybox_core::qrcode::truncate_utf8_bytes;
use copybox_core::sensitive::inspect_if_sensitive;
use copybox_core::theme::Rgba;
use copybox_core::updater::UpdateLineKind;
use copybox_core::webdav::parse_webdav_url;
use copybox_platform::startup::StartupHealth;

use crate::gfx::{Canvas, FontRole, RectF, TextAlign};
use crate::icons::{draw_icon, IconKind};
use crate::state::{
    ActiveOverlay, AppState, FocusedField, PendingDeleteConfirm, ScrollbarTarget,
    SelfUpdateUiState, SidebarView, UiAction,
};
use crate::widgets::{
    card_height_for_density, compact_row_height, custom_card_title, draw_card,
    draw_card_drag_ghost, draw_clipboard_empty_state, draw_compact_row,
    draw_cursor_custom_pos_picker_overlay, draw_drop_hover_overlay, draw_external_batch_bar,
    draw_field_label_with_tip, draw_help_badge, draw_hover_tooltip, draw_icon_btn,
    draw_linked_snippets_strip, draw_multi_select_bar, draw_multiline_editor,
    draw_paste_queue_bar, draw_pill_btn, draw_resize_badge, draw_scroll_to_top_btn,
    draw_scrollbar, draw_segmented, draw_settings_group_header, draw_slider_row,
    draw_slider_row_with_tip, draw_text_input, draw_toast, draw_toggle_row,
    draw_toggle_row_with_tip, draw_toolbar_icon_btn, draw_update_available_banner,
    draw_window_chrome, external_batch_bar_height, linked_snippets_strip_height,
    multi_select_bar_height, paste_queue_bar_height, tag_chip_colors, RgbaAlphaExt, ThemeRuntime,
};

pub fn card_height_sidebar(
    item: &ClipboardItem,
    file_meta: Option<&FileCardMeta>,
    font_scale: f32,
) -> f32 {
    card_height_for_density(item, file_meta, font_scale, false)
}

fn ensure_sidebar_layout(st: &mut AppState, font_sc: f32, gap: f32, density_code: u8) {
    let fs_bits = font_sc.to_bits();
    let count = st.cards.len();
    if st.sidebar_layout_ver == st.cards_version
        && st.sidebar_layout_fs_bits == fs_bits
        && st.sidebar_layout_density == density_code
        && st.sidebar_card_heights.len() == count
        && st.sidebar_card_offsets.len() == count
    {
        return;
    }
    st.sidebar_card_heights.clear();
    st.sidebar_card_offsets.clear();
    st.sidebar_card_heights.reserve(count);
    st.sidebar_card_offsets.reserve(count);
    let mut y = 0.0f32;
    let single_h = compact_row_height(font_sc);
    let is_compact = density_code == 1;
    let is_single = density_code == 2;
    for it in &st.cards {
        let ch = if is_single {
            single_h
        } else {
            card_height_for_density(
                it,
                st.file_meta_cache.get(&it.id).map(|m| m.as_ref()),
                font_sc,
                is_compact,
            )
        };
        st.sidebar_card_offsets.push(y);
        st.sidebar_card_heights.push(ch);
        y += ch + gap;
    }
    st.sidebar_total_h = y + 10.0;
    st.sidebar_layout_ver = st.cards_version;
    st.sidebar_layout_fs_bits = fs_bits;
    st.sidebar_layout_density = density_code;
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
    let is_cursor = st.settings_mgr.settings.is_cursor_mode();
    let corner_r = if is_cursor { 12.0 } else { 0.0 };

    draw_window_chrome(c, st, &th, bounds, corner_r);

    // Top bar (46px) — zero-layer top-rounded fill gives exact 12px R-corners with 0 D2D Layer RAM!
    let header_h = 46.0;
    let header_r = RectF::new(0.0, 0.0, dip_w, header_h);
    c.fill_top_rounded(header_r, corner_r, th.header_bg);
    c.draw_line(0.0, header_h - 0.5, dip_w, header_h - 0.5, 1.0, th.border);
    if is_cursor {
        // Dragging any empty space on the floating popover header moves the window cleanly
        st.push_hit(header_r, UiAction::DragWindowHeader, false);
    }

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
        let right_edge = if is_hotkeys {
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
            rst_r.x
        } else {
            let ver_badge = format!("v{}", copybox_core::APP_DISPLAY_VERSION);
            let vw = (c.gfx.measure_text_width(&ver_badge, FontRole::Mono10) + 14.0).clamp(52.0, 86.0);
            let ver_r = RectF::new(dip_w - 10.0 - vw, (header_h - 22.0) * 0.5, vw, 22.0);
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
            ver_r.x
        };
        c.draw_text(
            hdr_title,
            RectF::new(86.0, 0.0, (right_edge - 92.0).max(32.0), header_h),
            FontRole::Title13Semi,
            th.text_primary,
            TextAlign::Left,
            true,
        );
    } else {
        let show_legacy = st.settings_mgr.settings.enable_legacy_system_actions;
        let ultra_compact = dip_w < 290.0;
        let bs = if ultra_compact {
            20.0
        } else if dip_w < 380.0 && (is_cursor || dip_w < 340.0) {
            22.0
        } else {
            24.0
        };
        let gap = if ultra_compact {
            1.5
        } else if dip_w < 380.0 && (is_cursor || dip_w < 340.0) {
            2.0
        } else {
            3.0
        };
        let r_margin = if ultra_compact { 6.0 } else { 8.0 };
        let seg_x = if ultra_compact { 8.0 } else { 10.0 };
        let btn_cnt = if is_cursor { 6.0 } else { 5.0 };
        let right_tools_w = btn_cnt * bs + (btn_cnt - 1.0) * gap + r_margin + 4.0;

        let seg_max_w = if show_legacy { 236.0 } else { 192.0 };
        let seg_avail = (dip_w - right_tools_w - seg_x - 4.0).max(56.0);
        let seg_w = seg_avail.min(seg_max_w);
        let seg_r = RectF::new(seg_x, 7.0, seg_w, 32.0);
        draw_main_tab_switcher(c, st, &th, seg_r, hover_pt);

        // Right chrome buttons: [LayoutSwitch (Cursor only)], MinimalMode, LAN Phone, Quick Theme, Pin, Settings
        let btn_y = (header_h - bs) * 0.5;
        let set_r = RectF::new(dip_w - r_margin - bs, btn_y, bs, bs);
        let pin_r = RectF::new(set_r.x - gap - bs, btn_y, bs, bs);
        let thm_r = RectF::new(pin_r.x - gap - bs, btn_y, bs, bs);
        let lan_r = RectF::new(thm_r.x - gap - bs, btn_y, bs, bs);
        let min_r = RectF::new(lan_r.x - gap - bs, btn_y, bs, bs);

        if is_cursor {
            let lay_r = RectF::new(min_r.x - gap - bs, btn_y, bs, bs);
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
        }
        draw_icon_btn(
            c,
            st,
            &th,
            min_r,
            IconKind::MinimalMode,
            st.settings_mgr.settings.minimal_ui_mode,
            false,
            hover_pt.map(|(x, y)| min_r.contains(x, y)).unwrap_or(false),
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

    let base_hover = if st.overlay != ActiveOverlay::None {
        None
    } else {
        hover_pt
    };
    match st.sidebar_view {
        SidebarView::Clipboard => draw_sidebar_clipboard(c, st, &th, content_r, base_hover),
        SidebarView::Snippets => draw_snippets_view(c, st, &th, content_r, base_hover, false),
        SidebarView::Actions if st.settings_mgr.settings.enable_legacy_system_actions => {
            draw_sidebar_actions(c, st, &th, content_r, base_hover)
        }
        SidebarView::Actions => draw_sidebar_clipboard(c, st, &th, content_r, base_hover),
        SidebarView::Settings => draw_settings_content(c, st, &th, content_r, base_hover),
        SidebarView::Hotkeys => draw_hotkeys_content(c, st, &th, content_r, base_hover),
    }

    // Footer bar (zero-layer bottom-rounded fill)
    c.fill_bottom_rounded(footer_r, corner_r, th.header_bg);
    c.draw_line(0.0, footer_r.y + 0.5, dip_w, footer_r.y + 0.5, 1.0, th.border);
    let main_hk_tip = format_toggle_hotkey_display(&st.settings_mgr.settings);
    let hk_display = if main_hk_tip.is_empty() {
        tr(&lang, "HotkeysUnbound").to_string()
    } else {
        main_hk_tip
    };
    let hk_w = (c.gfx.measure_text_width(&hk_display, FontRole::Mono10) + 6.0)
        .clamp(48.0, (dip_w * 0.46).clamp(80.0, 148.0));
    let hk_x = dip_w - 12.0 - hk_w;

    let count_str = if st.sidebar_view == SidebarView::Snippets {
        tr_fmt1(&lang, "SnippetsCountFmt", st.snippets_nav_total())
    } else {
        tr_fmt1(&lang, "SidebarRecordCount", st.cards.len())
    };
    let count_w = c.gfx.measure_text_width(&count_str, FontRole::Ui105);
    let max_count_w = (hk_x - 18.0).max(36.0);
    let draw_count_w = (count_w + 4.0).min(max_count_w);
    c.draw_text(
        &count_str,
        RectF::new(12.0, footer_r.y, draw_count_w, footer_h),
        FontRole::Ui105,
        th.text_secondary,
        TextAlign::Left,
        true,
    );
    let dot_x = 12.0 + draw_count_w + 4.0;
    let mem_str = st.memory_text.clone();
    let mem_w = c.gfx.measure_text_width(&mem_str, FontRole::Mono10) + 10.0;
    let mem_avail = hk_x - (dot_x + 10.0) - 6.0;
    if mem_avail >= 36.0 {
        c.draw_text(
            "·",
            RectF::new(dot_x, footer_r.y, 10.0, footer_h),
            FontRole::Ui105,
            th.text_secondary,
            TextAlign::Center,
            true,
        );
        let mem_r = RectF::new(dot_x + 10.0, footer_r.y + 4.0, mem_w.min(mem_avail), footer_h - 8.0);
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
    }

    c.draw_text(
        &hk_display,
        RectF::new(hk_x, footer_r.y, hk_w, footer_h),
        FontRole::Mono10,
        th.text_secondary,
        TextAlign::Right,
        true,
    );

    // Modals / Overlays
    draw_active_overlay(c, st, &th, bounds, hover_pt);

    // Interactive WYSIWYG custom cursor-popup position picker overlay
    draw_cursor_custom_pos_picker_overlay(c, st, &th, bounds, corner_r, hover_pt);

    // External drag-in highlight
    draw_drop_hover_overlay(c, st, &th, bounds, corner_r);

    // Live edge-resize dimensions pill
    draw_resize_badge(c, st, &th, bounds);

    // Floating in-app card drag-to-reorder ghost
    draw_card_drag_ghost(c, st, &th, bounds);

    // Floating Toast (including interactive 5s Undo Delete toast)
    draw_toast(c, st, &th, bounds, hover_pt);

    // Edge-clamped hover tooltip for icon & action buttons
    draw_hover_tooltip(c, st, &th, bounds, hover_pt);

    if is_cursor {
        c.stroke_rounded(bounds.inset(0.5), corner_r - 0.5, 1.0, th.border);
    }
}

fn draw_sidebar_clipboard(
    c: &mut Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    area: RectF,
    hover_pt: Option<(f32, f32)>,
) {
    let lang = st.lang().to_string();
    let pad = if area.w < 250.0 { 8.0 } else { 12.0 };
    let mut y = area.y + 10.0;

    // Search row + user-customized quick action buttons + inline right-end customize button (`✎`)
    let search_h = 32.0;
    let btn_w = if area.w < 260.0 { 22.0 } else { 26.0 };
    let edit_btn_w = if area.w < 260.0 { 20.0 } else { 22.0 };
    let btn_gap = if area.w < 260.0 { 2.5 } else { 3.5 };
    let visible_btns: Vec<String> = st.settings_mgr.settings.search_toolbar_buttons.clone();
    let btn_count = visible_btns.len();
    let avail_w = (area.w - pad * 2.0).max(100.0);
    let tools_lead = if area.w < 260.0 { 4.5 } else { 6.0 };
    // Smooth proportional minimum search width avoids abrupt 320px breakpoint jumps that kick
    // a single trailing customize (`✎`) icon onto an orphan second row.
    let min_search_w = (avail_w * 0.44).clamp(84.0, 156.0);
    let inline_budget = (avail_w - min_search_w - tools_lead).max(0.0);
    let all_inline_w = if btn_count == 0 {
        edit_btn_w
    } else {
        btn_w * btn_count as f32 + btn_gap * btn_count as f32 + edit_btn_w
    };
    let (inline_cnt, edit_is_inline) = if all_inline_w <= inline_budget + 0.5 {
        (btn_count, true)
    } else {
        let cap = ((inline_budget + btn_gap) / (btn_w + btn_gap))
            .floor()
            .max(0.0) as usize;
        (btn_count.min(cap), false)
    };
    let tools_w = if edit_is_inline {
        all_inline_w
    } else if inline_cnt == 0 {
        0.0
    } else {
        btn_w * inline_cnt as f32 + btn_gap * (inline_cnt - 1) as f32
    };
    let search_r = RectF::new(
        area.x + pad,
        y,
        if tools_w <= 0.5 {
            avail_w
        } else {
            (avail_w - tools_w - tools_lead).max(64.0)
        },
        search_h,
    );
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

    let tools_start_x = search_r.x + search_r.w + tools_lead;
    for (bi, btn_id) in visible_btns.iter().take(inline_cnt).enumerate() {
        let br = RectF::new(
            tools_start_x + bi as f32 * (btn_w + btn_gap),
            y,
            btn_w,
            search_h,
        );
        draw_custom_search_toolbar_btn(c, st, th, br, btn_id, hover_pt);
    }
    if edit_is_inline {
        let ex = if inline_cnt == 0 {
            tools_start_x
        } else {
            tools_start_x + inline_cnt as f32 * (btn_w + btn_gap)
        };
        draw_inline_customize_btn(
            c,
            st,
            th,
            RectF::new(ex, y + 3.0, edit_btn_w, search_h - 6.0),
            hover_pt,
            UiAction::OpenManageToolbarButtonsOverlay,
        );
    }
    y += search_h + 7.0;

    if !edit_is_inline {
        let wrap_btn_w = if area.w < 260.0 { 22.0 } else { 26.0 };
        let wrap_btn_h = 25.0;
        let wrap_gap = if area.w < 260.0 { 3.0 } else { 4.0 };
        let mut bx = area.x + pad;
        let max_x = area.x + area.w - pad;
        for btn_id in &visible_btns[inline_cnt..] {
            if bx + wrap_btn_w > max_x + 0.5 && bx > area.x + pad {
                bx = area.x + pad;
                y += wrap_btn_h + 4.0;
            }
            let br = RectF::new(bx, y, wrap_btn_w, wrap_btn_h);
            draw_custom_search_toolbar_btn(c, st, th, br, btn_id, hover_pt);
            bx += wrap_btn_w + wrap_gap;
        }
        if bx + edit_btn_w > max_x + 0.5 && bx > area.x + pad {
            bx = area.x + pad;
            y += wrap_btn_h + 4.0;
        }
        draw_inline_customize_btn(
            c,
            st,
            th,
            RectF::new(bx, y + 1.0, edit_btn_w, wrap_btn_h - 2.0),
            hover_pt,
            UiAction::OpenManageToolbarButtonsOverlay,
        );
        y += wrap_btn_h + 7.0;
    }

    // Row 1: Built-in type category filters (分类)
    let pills_r = RectF::new(area.x + pad, y, area.w - pad * 2.0, 24.0);
    draw_category_pills(c, st, th, pills_r, hover_pt);
    y += 29.0;

    // Row 2: Dedicated custom tag groups bar (标签分组)
    let tags_r = RectF::new(area.x + pad, y, area.w - pad * 2.0, 22.0);
    draw_tag_group_bar(c, st, th, tags_r, hover_pt);
    y += 29.0;

    // Non-intrusive new-version update banner (0px when up to date or dismissed)
    if st.should_show_update_banner() {
        let up_r = RectF::new(area.x + pad, y, area.w - pad * 2.0, 28.0);
        draw_update_available_banner(c, st, th, up_r, hover_pt);
        y += 34.0;
    }

    // External Batch Copy active status banner
    if st.external_batch_active {
        let bar_w = area.w - pad * 2.0;
        let eb_h = external_batch_bar_height(bar_w);
        let eb_r = RectF::new(area.x + pad, y, bar_w, eb_h);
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

    // Paste Queue bar (upgraded with live preview, FIFO/LIFO, Loop, StepBack, Skip, Tab/Enter Auto-Fill & paginated drawer)
    if !st.paste_queue.is_empty() || st.paste_queue.can_step_back() {
        let bar_w = area.w - pad * 2.0;
        let q_h = paste_queue_bar_height(st, bar_w);
        if q_h > 0.0 {
            let q_r = RectF::new(area.x + pad, y, bar_w, q_h);
            draw_paste_queue_bar(c, st, th, q_r, hover_pt);
            y += q_h + 8.0;
        }
    }

    // Linked cross-search hits from Snippets ("来自常用")
    let linked_h = linked_snippets_strip_height(st, 3);
    if linked_h > 0.0 {
        let lr = RectF::new(area.x + pad, y, area.w - pad * 2.0, linked_h);
        draw_linked_snippets_strip(c, st, th, lr, hover_pt, 3);
        y += linked_h + 8.0;
    }

    // Virtualized Card List: O(1) cached prefix-sum layout + O(log N) binary-search viewport slice!
    let list_r = RectF::new(area.x, y, area.w, (area.y + area.h - y).max(40.0));
    st.list_viewport = list_r;
    let font_sc = c.gfx.font_scale;
    let density_code = st.settings_mgr.settings.card_density_code();
    let is_single_line = density_code == 2;
    let gap = match density_code {
        2 => 4.0,
        1 => 6.0,
        _ => 7.0,
    };
    ensure_sidebar_layout(st, font_sc, gap, density_code);
    st.list_max_scroll = (st.sidebar_total_h - list_r.h).max(0.0);
    st.list_scroll_y = st.list_scroll_y.clamp(0.0, st.list_max_scroll);

    c.push_clip(list_r);
    st.push_hit_clip(list_r);
    let card_w = list_r.w - pad * 2.0;
    let count = st.cards.len();
    let vis_top = (st.list_scroll_y - 22.0).max(0.0);
    let vis_bot = st.list_scroll_y + list_r.h + 22.0;
    let mut lo = 0usize;
    let mut hi = count;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if st.sidebar_card_offsets[mid] + st.sidebar_card_heights[mid] < vis_top {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    let card_hover = hover_pt.filter(|&(hx, hy)| list_r.contains(hx, hy));
    if count == 0 && st.linked_snippet_hits.is_empty() {
        draw_clipboard_empty_state(c, st, th, list_r, card_hover);
    }
    // Pass 1: lazily warm file/local-image metadata for visible cards BEFORE drawing so layout
    // & scroll clamping stay 100% consistent across every card rendered in this frame.
    let pre_ver = st.cards_version;
    for idx in lo..count {
        if st.sidebar_card_offsets[idx] > vis_bot {
            break;
        }
        st.ensure_file_meta_for_card(idx);
    }
    if st.cards_version != pre_ver {
        ensure_sidebar_layout(st, font_sc, gap, density_code);
        st.list_max_scroll = (st.sidebar_total_h - list_r.h).max(0.0);
        st.list_scroll_y = st.list_scroll_y.clamp(0.0, st.list_max_scroll);
    }
    let vis_bot = st.list_scroll_y + list_r.h + 22.0;

    // Pass 2: render visible cards with a single coherent scroll offset
    for idx in lo..count {
        let top = st.sidebar_card_offsets[idx];
        let ch = st.sidebar_card_heights[idx];
        if top > vis_bot {
            break;
        }
        let cur_y = list_r.y + 2.0 + top - st.list_scroll_y;
        let cr = RectF::new(list_r.x + pad, cur_y, card_w, ch);
        if is_single_line {
            draw_compact_row(c, st, th, cr, idx, card_hover);
        } else {
            draw_card(c, st, th, cr, idx, card_hover, false);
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
        th,
        ScrollbarTarget::CardList,
        list_r,
        sb_scroll,
        sb_max,
        hover_pt,
        sb_reserve,
    );
    draw_scroll_to_top_btn(
        c,
        st,
        th,
        ScrollbarTarget::CardList,
        list_r,
        sb_scroll,
        sb_max,
        hover_pt,
        sb_reserve,
    );
}

/// Localized label for any customizable quick action button ID (shared by Settings & Minimal menus).
pub fn toolbar_button_label(lang: &str, id: &str) -> &'static str {
    match id {
        "density" => tr(lang, "ToolBtnDensity"),
        "multi_select" => tr(lang, "ToolBtnMultiSelect"),
        "external_batch" => tr(lang, "ToolBtnExternalBatch"),
        "scratchpad" => tr(lang, "ToolBtnScratchpad"),
        "pause_monitor" => tr(lang, "ToolBtnPauseMonitor"),
        "rich_mode" => tr(lang, "ToolBtnRichMode"),
        "auto_mask" => tr(lang, "ToolBtnAutoMask"),
        "source_display" => tr(lang, "ToolBtnSourceDisplay"),
        "window_mode" => tr(lang, "ToolBtnWindowMode"),
        "hover_preview" => tr(lang, "ToolBtnHoverPreview"),
        "dnd_mode" => tr(lang, "ToolBtnDndMode"),
        "link_search" => tr(lang, "ToolBtnLinkSearch"),
        "sound_effects" => tr(lang, "ToolBtnSoundEffects"),
        "clear_clipboard" => tr(lang, "ToolBtnClearClipboard"),
        _ => tr(lang, "ToolBtnDensity"),
    }
}

/// Resolves `(icon, is_active, action)` for any customizable quick action button ID.
/// Single source of truth reused identically across Sidebar, Centered, Cursor, and Minimal views!
pub fn toolbar_button_meta(st: &AppState, btn_id: &str) -> Option<(IconKind, bool, UiAction)> {
    let s = &st.settings_mgr.settings;
    Some(match btn_id {
        "density" => {
            let (icon, active) = match s.effective_card_density() {
                "Compact" => (IconKind::DensityCompact, true),
                "SingleLine" => (IconKind::CompactList, true),
                _ => (IconKind::DensityComfortable, false),
            };
            (icon, active, UiAction::ToggleCompactListMode)
        }
        "multi_select" => (
            IconKind::CheckSquare,
            st.multi_select_mode || !st.selected_card_ids.is_empty(),
            UiAction::ToggleMultiSelectMode,
        ),
        "external_batch" => (
            IconKind::LayersPlus,
            st.external_batch_active,
            UiAction::ToggleExternalBatch,
        ),
        "scratchpad" => (
            IconKind::Note,
            st.scratchpad_expanded,
            UiAction::ToggleScratchpad,
        ),
        "pause_monitor" => {
            let paused = st
                .clip_guard
                .is_paused
                .load(std::sync::atomic::Ordering::Relaxed);
            (
                if paused { IconKind::Play } else { IconKind::Pause },
                paused,
                UiAction::TogglePauseMonitoring,
            )
        }
        "rich_mode" => {
            let is_rich = s.preserve_rich_text
                && s.effective_default_rich_output_mode()
                    == copybox_core::models::RichOutputMode::Rich;
            (
                IconKind::Sparkles,
                is_rich,
                UiAction::ToggleRichDefaultOutputMode,
            )
        }
        "auto_mask" => (
            IconKind::Shield,
            s.auto_mask_sensitive_data,
            UiAction::ToggleAutoMask,
        ),
        "source_display" => {
            let active = if s.minimal_ui_mode {
                s.minimal_show_source_icon
            } else {
                s.is_card_source_icon_mode()
            };
            (
                IconKind::AppWindow,
                active,
                UiAction::ToggleCardSourceDisplayQuick,
            )
        }
        "window_mode" => (IconKind::LayoutSwitch, false, UiAction::CycleWindowMode),
        "hover_preview" => (
            IconKind::Eye,
            s.enable_hover_preview,
            UiAction::ToggleHoverPreview,
        ),
        "dnd_mode" => (
            IconKind::BellOff,
            s.is_manual_dnd_mode,
            UiAction::ToggleManualDnd,
        ),
        "link_search" => (
            IconKind::Link,
            s.link_clipboard_and_snippets_search,
            UiAction::ToggleLinkClipboardSnippetsSearch,
        ),
        "sound_effects" => (
            IconKind::Volume,
            s.enable_sound_effects,
            UiAction::ToggleSoundEffects,
        ),
        "clear_clipboard" => (IconKind::Broom, false, UiAction::SysClearClipboard),
        _ => return None,
    })
}

/// Subtle inline customize trigger (`✎`) pinned at the right end of main-view Category pills
/// and Quick Action button bars so users can add/rename/toggle right from the main screen.
pub fn draw_inline_customize_btn(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    r: RectF,
    hover_pt: Option<(f32, f32)>,
    action: UiAction,
) {
    let hov = hover_pt.map(|(x, y)| r.contains(x, y)).unwrap_or(false);
    let bg = if hov {
        th.accent_soft
    } else {
        th.input_bg
            .with_alpha_override(if th.spec.is_light { 160 } else { 145 })
    };
    let bd = if hov {
        th.accent.with_alpha_override(190)
    } else {
        th.border.with_alpha_override(155)
    };
    let fg = if hov {
        th.accent
    } else {
        th.text_secondary
    };
    c.fill_rounded(r, 6.0, bg);
    c.stroke_rounded(r.inset(0.5), 5.5, 1.0, bd);
    let icon_s = (r.w.min(r.h) * 0.54).clamp(10.5, 13.5);
    let ir = RectF::new(
        r.x + (r.w - icon_s) * 0.5,
        r.y + (r.h - icon_s) * 0.5,
        icon_s,
        icon_s,
    );
    draw_icon(c, IconKind::Edit, ir, fg);
    st.push_hit(r, action, true);
}

/// Shared renderer for a single customizable quick action button, reused identically across
/// Sidebar, Cursor, Centered, and Minimal views.
pub fn draw_custom_search_toolbar_btn(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    r: RectF,
    btn_id: &str,
    hover_pt: Option<(f32, f32)>,
) {
    let hov = hover_pt.map(|(x, y)| r.contains(x, y)).unwrap_or(false);
    if let Some((icon, active, action)) = toolbar_button_meta(st, btn_id) {
        draw_toolbar_icon_btn(c, st, th, r, icon, active, hov, action);
    }
}

/// Row 1: User-customizable category filters (`全部` pinned first + enabled built-in & custom
/// categories in custom order, supporting user renames), visually separated from Tag Groups.
pub fn draw_category_pills(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    area: RectF,
    hover_pt: Option<(f32, f32)>,
) {
    let lang = st.lang().to_string();
    let mut pills: Vec<(String, String)> =
        Vec::with_capacity(1 + st.settings_mgr.settings.visible_categories.len());
    let all_lbl = st
        .settings_mgr
        .settings
        .resolve_category_label(&lang, "all")
        .unwrap_or_else(|| tr(&lang, "SidebarFilterAll").to_string());
    pills.push(("all".to_string(), all_lbl));
    for cat_id in &st.settings_mgr.settings.visible_categories {
        if let Some(label) = st
            .settings_mgr
            .settings
            .resolve_category_label(&lang, cat_id)
        {
            pills.push((cat_id.clone(), label));
        }
    }
    let active_cat = st.active_category.clone();
    st.pills_rect = area;

    // Quiet leading section label ("分类" / "Type") + hairline divider
    let lbl = tr(&lang, "FilterTypeLabel");
    let lbl_w = (c.gfx.measure_text_width(lbl, FontRole::Ui10) + 2.0).max(24.0);
    c.draw_text(
        lbl,
        RectF::new(area.x, area.y, lbl_w, area.h),
        FontRole::Ui10,
        th.text_secondary,
        TextAlign::Left,
        true,
    );
    let div_x = area.x + lbl_w + 5.0;
    c.draw_line(
        div_x,
        area.y + 5.0,
        div_x,
        area.y + area.h - 5.0,
        1.0,
        th.border.with_alpha_override(170),
    );

    let edit_s = 22.0;
    let edit_r = RectF::new(
        area.x + area.w - edit_s,
        area.y + (area.h - edit_s) * 0.5,
        edit_s,
        edit_s,
    );
    let clip_x = div_x + 6.0;
    let clip_w = (edit_r.x - 4.0 - clip_x).max(32.0);
    let clip_area = RectF::new(clip_x, area.y, clip_w, area.h);
    let measured_pills: Vec<(String, String, f32)> = pills
        .into_iter()
        .map(|(cat_id, label)| {
            let pw = (c.gfx.measure_text_width(&label, FontRole::Ui115) + 13.0).max(34.0);
            (cat_id, label, pw)
        })
        .collect();
    let total_w: f32 = measured_pills
        .iter()
        .map(|(_, _, pw)| *pw + 4.0)
        .sum::<f32>()
        .saturating_sub_f32(4.0);
    st.pills_max_scroll = (total_w - clip_area.w).max(0.0);
    st.pills_scroll_x = st.pills_scroll_x.clamp(0.0, st.pills_max_scroll);

    c.push_clip(clip_area);
    st.push_hit_clip(clip_area);
    let mut x = clip_area.x - st.pills_scroll_x;
    for (cat_id, label, pw) in measured_pills {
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
                UiAction::SelectCategory(cat_id),
            );
        }
        x += pw + 4.0;
    }
    st.pop_hit_clip();
    c.pop_clip();

    // Pinned right-end customize trigger (`✎`) — never scrolled off-screen!
    draw_inline_customize_btn(
        c,
        st,
        th,
        edit_r,
        hover_pt,
        UiAction::OpenManageCategoriesOverlay,
    );
}

/// Row 2: Dedicated custom Tag Groups row (`🏷 标签 | (# 工作) (★ 常用) [+]`),
/// with distinct violet full-capsule chips & custom tag icons so tags never blend with type filters.
pub fn draw_tag_group_bar(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    area: RectF,
    hover_pt: Option<(f32, f32)>,
) {
    let lang = st.lang().to_string();
    let tags: Vec<(String, String)> = st
        .custom_tags
        .iter()
        .map(|t| {
            let ic = t.tag_icon.trim();
            (
                t.tag_name.clone(),
                if ic.is_empty() {
                    "#".to_string()
                } else {
                    ic.to_string()
                },
            )
        })
        .collect();
    let active_cat = st.active_category.clone();
    st.tags_rect = area;

    let (_, _, tag_accent) = tag_chip_colors(th.spec.is_light, false, false);

    // Leading tag icon + "标签" / "Tags" section label + hairline divider
    let ic_s = 11.0;
    draw_icon(
        c,
        IconKind::Tag,
        RectF::new(area.x, area.y + (area.h - ic_s) * 0.5, ic_s, ic_s),
        tag_accent,
    );
    let lbl = tr(&lang, "FilterTagsLabel");
    let lbl_w = (c.gfx.measure_text_width(lbl, FontRole::Ui10) + 2.0).max(22.0);
    c.draw_text(
        lbl,
        RectF::new(area.x + ic_s + 3.0, area.y, lbl_w, area.h),
        FontRole::Ui10,
        tag_accent.with_alpha_override(220),
        TextAlign::Left,
        true,
    );
    let div_x = area.x + ic_s + 3.0 + lbl_w + 5.0;
    c.draw_line(
        div_x,
        area.y + 4.0,
        div_x,
        area.y + area.h - 4.0,
        1.0,
        th.border.with_alpha_override(170),
    );

    let start_x = div_x + 6.0;
    let rad = area.h * 0.5;

    if tags.is_empty() {
        st.tags_max_scroll = 0.0;
        st.tags_scroll_x = 0.0;
        let new_lbl = format!("+ {}", tr(&lang, "FilterNewTagPill"));
        let nw = (c.gfx.measure_text_width(&new_lbl, FontRole::Ui105) + 16.0)
            .clamp(64.0, (area.x + area.w - start_x).max(64.0));
        let nr = RectF::new(start_x, area.y, nw, area.h);
        let hov = hover_pt.map(|(hx, hy)| nr.contains(hx, hy)).unwrap_or(false);
        let (bg, border, fg) = tag_chip_colors(th.spec.is_light, false, hov);
        c.fill_rounded(nr, rad, bg);
        c.stroke_rounded(nr.inset(0.5), (rad - 0.5).max(1.5), 1.0, border);
        c.draw_text(
            &new_lbl,
            RectF::new(nr.x + 6.0, nr.y, (nr.w - 12.0).max(12.0), nr.h),
            FontRole::Ui105,
            fg,
            TextAlign::Center,
            true,
        );
        st.push_hit(nr, UiAction::OpenAddTagOverlay, true);
        return;
    }

    let plus_w = 24.0;
    let clip_area = RectF::new(
        start_x,
        area.y,
        (area.x + area.w - start_x - plus_w - 5.0).max(40.0),
        area.h,
    );
    let measured_tags: Vec<(String, String, f32)> = tags
        .into_iter()
        .map(|(name, ic)| {
            let disp = format!("{ic} {name}");
            let pw = (c.gfx.measure_text_width(&disp, FontRole::Ui115Med) + 18.0).clamp(48.0, 136.0);
            (name, disp, pw)
        })
        .collect();
    let total_w: f32 = measured_tags
        .iter()
        .map(|(_, _, pw)| *pw + 5.0)
        .sum::<f32>()
        .saturating_sub_f32(5.0);
    st.tags_max_scroll = (total_w - clip_area.w).max(0.0);
    st.tags_scroll_x = st.tags_scroll_x.clamp(0.0, st.tags_max_scroll);

    c.push_clip(clip_area);
    st.push_hit_clip(clip_area);
    let mut x = clip_area.x - st.tags_scroll_x;
    for (tag_name, disp, pw) in measured_tags {
        let cat_key = format!("tag:{tag_name}");
        let r = RectF::new(x, clip_area.y, pw, clip_area.h);
        if r.x + r.w >= clip_area.x && r.x <= clip_area.x + clip_area.w {
            let active = active_cat == cat_key;
            let hov = hover_pt
                .filter(|&(hx, hy)| clip_area.contains(hx, hy))
                .map(|(hx, hy)| r.contains(hx, hy))
                .unwrap_or(false);
            let (bg, border, fg) = tag_chip_colors(th.spec.is_light, active, hov);
            c.fill_rounded(r, rad, bg);
            c.stroke_rounded(r.inset(0.5), (rad - 0.5).max(1.5), 1.0, border);
            c.draw_text(
                &disp,
                RectF::new(r.x + 6.0, r.y, (r.w - 12.0).max(10.0), r.h),
                if active {
                    FontRole::Ui115Med
                } else {
                    FontRole::Ui105
                },
                fg,
                TextAlign::Center,
                true,
            );
            st.push_hit(r, UiAction::SelectCategory(cat_key), true);
        }
        x += pw + 5.0;
    }
    st.pop_hit_clip();
    c.pop_clip();

    // Pinned '+' new-tag capsule button on the right edge of the Tag Groups row
    let plus_r = RectF::new(area.x + area.w - plus_w, area.y, plus_w, area.h);
    let plus_hov = hover_pt.map(|(hx, hy)| plus_r.contains(hx, hy)).unwrap_or(false);
    let (pbg, pbd, pfg) = tag_chip_colors(th.spec.is_light, false, plus_hov);
    c.fill_rounded(plus_r, rad, pbg);
    c.stroke_rounded(plus_r.inset(0.5), (rad - 0.5).max(1.5), 1.0, pbd);
    let ir = RectF::new(
        plus_r.x + (plus_r.w - 12.0) * 0.5,
        plus_r.y + (plus_r.h - 12.0) * 0.5,
        12.0,
        12.0,
    );
    draw_icon(c, IconKind::Plus, ir, pfg);
    st.push_hit(plus_r, UiAction::OpenAddTagOverlay, true);
}

trait F32SubClamp {
    fn saturating_sub_f32(self, rhs: f32) -> f32;
}

impl F32SubClamp for f32 {
    fn saturating_sub_f32(self, rhs: f32) -> f32 {
        (self - rhs).max(0.0)
    }
}

/// Shared top segmented tab capsule across Sidebar, Centered, and Cursor modes:
/// Default: `[ Clipboard | Snippets ]`; when legacy compat switch is enabled: `[ Clipboard | Snippets | Actions ]`.
pub fn draw_main_tab_switcher(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    seg_r: RectF,
    hover_pt: Option<(f32, f32)>,
) {
    let lang = st.lang().to_string();
    let show_legacy = st.settings_mgr.settings.enable_legacy_system_actions;
    c.fill_rounded(seg_r, 8.0, th.input_bg);
    c.stroke_rounded(seg_r.inset(0.5), 8.0, 1.0, th.border);

    let inner_pad = 3.0;
    let btn_h = seg_r.h - inner_pad * 2.0;
    let mut tabs: Vec<(SidebarView, IconKind, &str)> = vec![
        (
            SidebarView::Clipboard,
            IconKind::Clipboard,
            tr(&lang, "SidebarClipboard"),
        ),
        (
            SidebarView::Snippets,
            IconKind::Star,
            tr(&lang, "SidebarSnippets"),
        ),
    ];
    if show_legacy {
        tabs.push((
            SidebarView::Actions,
            IconKind::Grid,
            tr(&lang, "SidebarActions"),
        ));
    }

    let tab_w = (seg_r.w - inner_pad * 2.0) / tabs.len() as f32;
    let active_tab = match st.sidebar_view {
        SidebarView::Snippets => SidebarView::Snippets,
        SidebarView::Actions if show_legacy => SidebarView::Actions,
        _ => SidebarView::Clipboard,
    };

    for (idx, (view, ic, label)) in tabs.into_iter().enumerate() {
        let tr_rect = RectF::new(
            seg_r.x + inner_pad + idx as f32 * tab_w,
            seg_r.y + inner_pad,
            tab_w,
            btn_h,
        );
        let active = active_tab == view;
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
        let show_icon_and_text = tr_rect.w >= tw + 24.0;
        let show_text_only = !show_icon_and_text && tr_rect.w >= tw + 8.0;
        if show_icon_and_text {
            let total_w = 14.0 + 5.0 + tw;
            let sx = tr_rect.x + (tr_rect.w - total_w) * 0.5;
            draw_icon(
                c,
                ic,
                RectF::new(sx, tr_rect.y + (tr_rect.h - 14.0) * 0.5, 14.0, 14.0),
                fg,
            );
            c.draw_text(
                label,
                RectF::new(sx + 19.0, tr_rect.y, tw + 4.0, tr_rect.h),
                if active {
                    FontRole::Ui115Med
                } else {
                    FontRole::Ui115
                },
                if active { th.text_primary } else { fg },
                TextAlign::Left,
                true,
            );
        } else if show_text_only {
            c.draw_text(
                label,
                tr_rect,
                if active {
                    FontRole::Ui115Med
                } else {
                    FontRole::Ui115
                },
                if active { th.text_primary } else { fg },
                TextAlign::Center,
                true,
            );
        } else {
            draw_icon(
                c,
                ic,
                RectF::new(
                    tr_rect.x + (tr_rect.w - 15.0) * 0.5,
                    tr_rect.y + (tr_rect.h - 15.0) * 0.5,
                    15.0,
                    15.0,
                ),
                fg,
            );
        }
        st.push_hit(tr_rect, UiAction::SwitchTab(view), true);
    }
}

/// Shared v5.0.0 Reusable Snippets & Pinned Favorites Workbench rendered identically in
/// Sidebar, Cursor (Compact/Wide), and Centered modes.
pub fn draw_snippets_view(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    area: RectF,
    hover_pt: Option<(f32, f32)>,
    wide_mode: bool,
) {
    if !st.snippets_loaded {
        st.refresh_snippets();
    }
    let lang = st.lang().to_string();
    let pad = if wide_mode { 16.0 } else { 10.0 };
    let content_w = (area.w - pad * 2.0).max(120.0);
    let mut y = area.y + if wide_mode { 12.0 } else { 10.0 };

    // 1. Top Search + [+ New] + [Clear System Clipboard] bar
    let row_h = if wide_mode { 32.0 } else { 30.0 };
    let broom_w = 28.0;
    let new_lbl = format!("+ {}", tr(&lang, "SnippetsNewBtn"));
    let new_w = (c.gfx.measure_text_width(&new_lbl, FontRole::Ui115Med) + 20.0).clamp(58.0, 86.0);
    let gap = 5.0;
    let broom_r = RectF::new(area.x + area.w - pad - broom_w, y, broom_w, row_h);
    let new_r = RectF::new(broom_r.x - gap - new_w, y, new_w, row_h);
    let search_w = (new_r.x - gap - (area.x + pad)).max(48.0);
    let search_r = RectF::new(area.x + pad, y, search_w, row_h);

    let sq_state = st.snippet_search_input.clone();
    draw_text_input(
        c,
        st,
        th,
        search_r,
        FocusedField::SnippetSearch,
        &sq_state,
        tr(&lang, "SnippetsSearchPlaceholder"),
        Some(IconKind::Search),
        false,
    );
    if !sq_state.text.is_empty() {
        let clr_r = RectF::new(search_r.x + search_r.w - 24.0, search_r.y + 4.0, 20.0, row_h - 8.0);
        let h = hover_pt.map(|(x, y)| clr_r.contains(x, y)).unwrap_or(false);
        draw_icon_btn(
            c,
            st,
            th,
            clr_r,
            IconKind::Close,
            false,
            false,
            h,
            UiAction::ClearSnippetSearch,
        );
    }

    draw_pill_btn(
        c,
        st,
        th,
        new_r,
        &new_lbl,
        false,
        true,
        false,
        hover_pt.map(|(x, y)| new_r.contains(x, y)).unwrap_or(false),
        UiAction::OpenNewSnippetOverlay,
    );
    draw_toolbar_icon_btn(
        c,
        st,
        th,
        broom_r,
        IconKind::Broom,
        false,
        hover_pt.map(|(x, y)| broom_r.contains(x, y)).unwrap_or(false),
        UiAction::SysClearClipboard,
    );
    y += row_h + 8.0;

    // 2. Horizontal scrollable Sub-Filter Pill Strip: [All] [Snippets] [Pinned (N)] + dynamic folders
    let pills_r = RectF::new(area.x + pad, y, content_w, 24.0);
    draw_snippet_filter_pills(c, st, th, pills_r, hover_pt);
    y += 30.0;

    // 3. Scrollable Virtual/Clipped Content Viewport
    let list_r = RectF::new(area.x, y, area.w, (area.y + area.h - y).max(40.0));
    st.snippet_list_viewport = list_r;

    let filter = st.snippet_filter.clone();
    let show_snippets = !filter.eq_ignore_ascii_case("pinned");
    let show_pinned = filter.eq_ignore_ascii_case("all") || filter.eq_ignore_ascii_case("pinned");
    // Zero-copy temporary take so hovering / scrolling never deep-clones all snippet bodies per frame!
    let snippets = std::mem::take(&mut st.snippets);
    let pinned_items = std::mem::take(&mut st.pinned_favorites);
    let has_search = !st.snippet_search_input.text.trim().is_empty();
    let auto_mask = st.settings_mgr.settings.auto_mask_sensitive_data;

    let cols = if !wide_mode {
        1usize
    } else if area.w < 540.0 {
        1usize
    } else if area.w >= 960.0 {
        3usize
    } else {
        2usize
    };
    st.wide_cols = cols;
    let grid_gap = if wide_mode { 10.0 } else { 7.0 };
    let col_w = ((content_w - grid_gap * (cols as f32 - 1.0)) / cols as f32).max(150.0);
    let snip_card_h = (92.0 * (1.0 + (c.gfx.font_scale - 1.0) * 0.55))
        .clamp(84.0, 118.0)
        .round();
    let pin_card_h = (68.0 * (1.0 + (c.gfx.font_scale - 1.0) * 0.50))
        .clamp(62.0, 88.0)
        .round();

    c.push_clip(list_r);
    st.push_hit_clip(list_r);
    let hover_in = hover_pt.filter(|&(hx, hy)| list_r.contains(hx, hy));
    let start_y = list_r.y + 4.0 - st.snippet_scroll_y;
    let mut cy = start_y;

    let is_completely_empty_snippets = show_snippets
        && snippets.is_empty()
        && !has_search
        && (filter.eq_ignore_ascii_case("all") || filter.eq_ignore_ascii_case("snippets"));

    if is_completely_empty_snippets && (!show_pinned || pinned_items.is_empty()) {
        // Rich onboarding / empty-state card with 1-click Create + 1-click Load 3 Starter Templates
        let card_w = content_w.min(480.0);
        let cx = area.x + (area.w - card_w) * 0.5;
        let eh = if card_w < 300.0 { 226.0 } else { 196.0 };
        let er = RectF::new(cx, cy + 12.0, card_w, eh);
        c.fill_rounded(er, 10.0, th.card_bg);
        c.stroke_rounded(er.inset(0.5), 10.0, 1.0, th.border);

        let badge_r = RectF::new(er.x + (er.w - 36.0) * 0.5, er.y + 18.0, 36.0, 36.0);
        c.fill_rounded(badge_r, 18.0, th.accent_soft);
        draw_icon(
            c,
            IconKind::Star,
            RectF::new(badge_r.x + 9.0, badge_r.y + 9.0, 18.0, 18.0),
            th.accent,
        );
        c.draw_text(
            tr(&lang, "SnippetsEmptyTitle"),
            RectF::new(er.x + 16.0, er.y + 62.0, er.w - 32.0, 22.0),
            FontRole::Title13Semi,
            th.text_primary,
            TextAlign::Center,
            true,
        );
        c.draw_text_wrapped(
            tr(&lang, "SnippetsEmptyDesc"),
            RectF::new(er.x + 18.0, er.y + 88.0, er.w - 36.0, 56.0),
            FontRole::Ui105,
            th.text_secondary,
            TextAlign::Center,
            false,
        );

        let btn1_lbl = tr(&lang, "SnippetsEmptyNewBtn");
        let btn2_lbl = tr(&lang, "SnippetsEmptySeedBtn");
        if card_w < 300.0 {
            let b1 = RectF::new(er.x + 18.0, er.y + eh - 72.0, er.w - 36.0, 28.0);
            let b2 = RectF::new(er.x + 18.0, er.y + eh - 38.0, er.w - 36.0, 28.0);
            draw_pill_btn(
                c,
                st,
                th,
                b1,
                btn1_lbl,
                false,
                true,
                false,
                hover_in.map(|(x, y)| b1.contains(x, y)).unwrap_or(false),
                UiAction::OpenNewSnippetOverlay,
            );
            draw_pill_btn(
                c,
                st,
                th,
                b2,
                btn2_lbl,
                false,
                false,
                false,
                hover_in.map(|(x, y)| b2.contains(x, y)).unwrap_or(false),
                UiAction::SeedStarterSnippets,
            );
        } else {
            let bw = ((er.w - 44.0) * 0.5).min(176.0);
            let total_bw = bw * 2.0 + 10.0;
            let bx = er.x + (er.w - total_bw) * 0.5;
            let by = er.y + eh - 42.0;
            let b1 = RectF::new(bx, by, bw, 30.0);
            let b2 = RectF::new(bx + bw + 10.0, by, bw, 30.0);
            draw_pill_btn(
                c,
                st,
                th,
                b1,
                btn1_lbl,
                false,
                true,
                false,
                hover_in.map(|(x, y)| b1.contains(x, y)).unwrap_or(false),
                UiAction::OpenNewSnippetOverlay,
            );
            draw_pill_btn(
                c,
                st,
                th,
                b2,
                btn2_lbl,
                false,
                false,
                false,
                hover_in.map(|(x, y)| b2.contains(x, y)).unwrap_or(false),
                UiAction::SeedStarterSnippets,
            );
        }
        cy += eh + 24.0;
    } else {
        // Section A: Reusable Snippets
        if show_snippets {
            if !snippets.is_empty() {
                let sec_lbl = format!(
                    "{} ({})",
                    tr(&lang, "SnippetsSectionSnippets"),
                    snippets.len()
                );
                c.draw_text(
                    &sec_lbl,
                    RectF::new(area.x + pad + 2.0, cy, content_w, 18.0),
                    FontRole::Ui105,
                    th.text_secondary,
                    TextAlign::Left,
                    true,
                );
                cy += 22.0;

                let sel_snip_idx = st.snippet_selected_idx;
                for (idx, snip) in snippets.iter().enumerate() {
                    let row = idx / cols;
                    let col = idx % cols;
                    let rx = area.x + pad + col as f32 * (col_w + grid_gap);
                    let ry = cy + row as f32 * (snip_card_h + grid_gap);
                    let cr = RectF::new(rx, ry, col_w, snip_card_h);
                    if cr.y + cr.h >= list_r.y - 16.0 && cr.y <= list_r.y + list_r.h + 16.0 {
                        draw_snippet_card(
                            c,
                            st,
                            th,
                            cr,
                            snip,
                            idx == sel_snip_idx,
                            hover_in,
                            &lang,
                        );
                    }
                }
                let rows = (snippets.len() + cols - 1) / cols;
                cy += rows as f32 * (snip_card_h + grid_gap) + 8.0;
            } else if is_completely_empty_snippets {
                // User has pinned clipboard items in "All", show compact starter banner above Pinned
                let br = RectF::new(area.x + pad, cy, content_w, 42.0);
                c.fill_rounded(br, 8.0, th.card_bg);
                c.stroke_rounded(br.inset(0.5), 8.0, 1.0, th.border);
                let seed_lbl = tr(&lang, "SnippetsEmptySeedBtn");
                let seed_w = (c.gfx.measure_text_width(seed_lbl, FontRole::Ui105) + 18.0).clamp(96.0, 152.0);
                let seed_r = RectF::new(br.x + br.w - 8.0 - seed_w, br.y + 8.0, seed_w, 26.0);
                c.draw_text(
                    tr(&lang, "SnippetsEmptyTitle"),
                    RectF::new(br.x + 12.0, br.y, (seed_r.x - br.x - 18.0).max(60.0), br.h),
                    FontRole::Ui115,
                    th.text_secondary,
                    TextAlign::Left,
                    true,
                );
                draw_pill_btn(
                    c,
                    st,
                    th,
                    seed_r,
                    seed_lbl,
                    false,
                    false,
                    false,
                    hover_in.map(|(x, y)| seed_r.contains(x, y)).unwrap_or(false),
                    UiAction::SeedStarterSnippets,
                );
                cy += 52.0;
            }
        }

        // Section B: Pinned Clipboard History Favorites (Issue #22 fusion!)
        if show_pinned && !pinned_items.is_empty() {
            let sec_lbl = format!(
                "{} ({})",
                tr(&lang, "SnippetsSectionPinned"),
                pinned_items.len()
            );
            c.draw_text(
                &sec_lbl,
                RectF::new(area.x + pad + 2.0, cy, content_w, 18.0),
                FontRole::Ui105,
                th.text_secondary,
                TextAlign::Left,
                true,
            );
            cy += 22.0;

            let pinned_nav_offset = if show_snippets { snippets.len() } else { 0 };
            let sel_snip_idx = st.snippet_selected_idx;
            for (idx, item) in pinned_items.iter().enumerate() {
                let row = idx / cols;
                let col = idx % cols;
                let rx = area.x + pad + col as f32 * (col_w + grid_gap);
                let ry = cy + row as f32 * (pin_card_h + grid_gap);
                let cr = RectF::new(rx, ry, col_w, pin_card_h);
                if cr.y + cr.h >= list_r.y - 16.0 && cr.y <= list_r.y + list_r.h + 16.0 {
                    draw_pinned_fav_card(
                        c,
                        st,
                        th,
                        cr,
                        item,
                        pinned_nav_offset + idx == sel_snip_idx,
                        auto_mask,
                        hover_in,
                        &lang,
                    );
                }
            }
            let rows = (pinned_items.len() + cols - 1) / cols;
            cy += rows as f32 * (pin_card_h + grid_gap) + 8.0;
        }

        // Section C: Linked cross-search matches from Clipboard History (when user enabled linked search!)
        let linked_clips = std::mem::take(&mut st.linked_clipboard_hits);
        let show_linked_clips = st.settings_mgr.settings.link_clipboard_and_snippets_search
            && has_search
            && !linked_clips.is_empty();
        if show_linked_clips {
            let sec_lbl = tr_fmt1(&lang, "LinkedClipboardHeading", linked_clips.len());
            c.draw_text(
                &sec_lbl,
                RectF::new(area.x + pad + 2.0, cy, content_w, 18.0),
                FontRole::Ui105,
                th.accent,
                TextAlign::Left,
                true,
            );
            cy += 22.0;

            for (idx, item) in linked_clips.iter().enumerate() {
                let row = idx / cols;
                let col = idx % cols;
                let rx = area.x + pad + col as f32 * (col_w + grid_gap);
                let ry = cy + row as f32 * (pin_card_h + grid_gap);
                let cr = RectF::new(rx, ry, col_w, pin_card_h);
                if cr.y + cr.h >= list_r.y - 16.0 && cr.y <= list_r.y + list_r.h + 16.0 {
                    draw_linked_clipboard_card(c, st, th, cr, item, auto_mask, hover_in, &lang);
                }
            }
            let rows = (linked_clips.len() + cols - 1) / cols;
            cy += rows as f32 * (pin_card_h + grid_gap) + 8.0;
        }

        // Filtered / Search empty message
        let nothing_shown = (!show_snippets || snippets.is_empty())
            && (!show_pinned || pinned_items.is_empty())
            && !show_linked_clips;
        st.linked_clipboard_hits = linked_clips;
        if nothing_shown {
            let msg = if filter.eq_ignore_ascii_case("pinned") && !has_search {
                tr(&lang, "SnippetsPinnedEmptyDesc")
            } else {
                tr(&lang, "SnippetsEmptyFilterDesc")
            };
            c.draw_text_wrapped(
                msg,
                RectF::new(area.x + pad + 8.0, cy + 28.0, content_w - 16.0, 48.0),
                FontRole::Ui115,
                th.text_secondary,
                TextAlign::Center,
                false,
            );
            cy += 84.0;
        }
    }

    st.snippets = snippets;
    st.pinned_favorites = pinned_items;

    st.pop_hit_clip();
    c.pop_clip();

    let total_h = (cy - start_y) + 12.0;
    st.snippet_max_scroll = (total_h - list_r.h).max(0.0);
    st.snippet_scroll_y = st.snippet_scroll_y.clamp(0.0, st.snippet_max_scroll);

    let sb_scroll = st.snippet_scroll_y;
    let sb_max = st.snippet_max_scroll;
    let sb_reserve = st.has_right_resize_edge;
    draw_scrollbar(
        c,
        st,
        th,
        ScrollbarTarget::SnippetList,
        list_r,
        sb_scroll,
        sb_max,
        hover_pt,
        sb_reserve,
    );
    draw_scroll_to_top_btn(
        c,
        st,
        th,
        ScrollbarTarget::SnippetList,
        list_r,
        sb_scroll,
        sb_max,
        hover_pt,
        sb_reserve,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_linked_clipboard_card(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    r: RectF,
    item: &ClipboardItem,
    auto_mask: bool,
    hover_pt: Option<(f32, f32)>,
    lang: &str,
) {
    let hovered = hover_pt.map(|(x, y)| r.contains(x, y)).unwrap_or(false);
    let bg = if hovered { th.card_hover } else { th.card_bg };
    let border = if hovered { th.accent } else { th.border };
    c.fill_rounded(r, 8.0, bg);
    c.stroke_rounded(r.inset(0.5), 7.5, 1.0, border);
    st.push_hit(r, UiAction::LinkedClipActivate(item.id), true);

    draw_icon(
        c,
        IconKind::Clipboard,
        RectF::new(r.x + 9.0, r.y + 8.0, 13.0, 13.0),
        th.accent,
    );
    let hdr_txt = custom_card_title(item)
        .map(|s| s.to_string())
        .unwrap_or_else(|| {
            if item.source_app.trim().is_empty() {
                tr(lang, "SidebarClipboard").to_string()
            } else {
                item.source_app.clone()
            }
        });
    let actions_w = if hovered { 54.0 } else { 8.0 };
    c.draw_text(
        &hdr_txt,
        RectF::new(r.x + 26.0, r.y + 5.0, (r.w - 34.0 - actions_w).max(32.0), 19.0),
        FontRole::Ui105,
        th.text_secondary,
        TextAlign::Left,
        true,
    );

    let body_text = if item.is_image() || item.is_file() {
        item.summary.clone()
    } else if auto_mask && !st.revealed_masks.contains(&item.id) {
        if let Some(sens) = inspect_if_sensitive(&item.content) {
            sens.masked_text
        } else {
            item.content
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(120)
                .collect()
        }
    } else {
        item.content
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(120)
            .collect()
    };
    c.draw_text_wrapped(
        &body_text,
        RectF::new(r.x + 10.0, r.y + 25.0, (r.w - 20.0).max(40.0), (r.h - 30.0).max(18.0)),
        FontRole::Ui115,
        th.text_primary,
        TextAlign::Left,
        false,
    );

    if hovered {
        let more_r = RectF::new(r.x + r.w - 26.0, r.y + 5.0, 20.0, 20.0);
        let copy_r = RectF::new(more_r.x - 22.0, r.y + 5.0, 20.0, 20.0);
        let ch = hover_pt.map(|(x, y)| copy_r.contains(x, y)).unwrap_or(false);
        let mh = hover_pt.map(|(x, y)| more_r.contains(x, y)).unwrap_or(false);
        draw_icon_btn(c, st, th, copy_r, IconKind::Copy, false, false, ch, UiAction::CardCopy(item.id));
        draw_icon_btn(c, st, th, more_r, IconKind::More, false, false, mh, UiAction::CardContextMenu(item.id));
    }
}

fn draw_snippet_filter_pills(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    rect: RectF,
    hover_pt: Option<(f32, f32)>,
) {
    let lang = st.lang().to_string();
    st.snippet_pills_rect = rect;
    let active = st.snippet_filter.clone();
    let pinned_cnt = st.pinned_favorites.len();
    let folders = st.snippet_folders.clone();

    let mut pills: Vec<(String, String)> = vec![
        ("all".to_string(), tr(&lang, "SnippetsFilterAll").to_string()),
        (
            "snippets".to_string(),
            tr(&lang, "SnippetsFilterOnly").to_string(),
        ),
        (
            "pinned".to_string(),
            if pinned_cnt > 0 {
                format!("{} ({pinned_cnt})", tr(&lang, "SnippetsFilterPinned"))
            } else {
                tr(&lang, "SnippetsFilterPinned").to_string()
            },
        ),
    ];
    for f in folders {
        pills.push((format!("folder:{f}"), f));
    }

    let mut total_w = 0.0f32;
    let mut widths: Vec<f32> = Vec::with_capacity(pills.len());
    for (_, lbl) in &pills {
        let w = (c.gfx.measure_text_width(lbl, FontRole::Ui115Med) + 22.0).clamp(44.0, 140.0);
        widths.push(w);
        total_w += w + 5.0;
    }
    st.snippet_pills_max_scroll = (total_w - rect.w).max(0.0);
    st.snippet_pills_scroll_x = st
        .snippet_pills_scroll_x
        .clamp(0.0, st.snippet_pills_max_scroll);

    c.push_clip(rect);
    st.push_hit_clip(rect);
    let hover_in = hover_pt.filter(|&(hx, hy)| rect.contains(hx, hy));
    let mut px = rect.x - st.snippet_pills_scroll_x;
    for ((key, lbl), pw) in pills.into_iter().zip(widths.into_iter()) {
        let pr = RectF::new(px, rect.y + 1.0, pw, rect.h - 2.0);
        let is_act = active.eq_ignore_ascii_case(&key);
        let hov = hover_in.map(|(x, y)| pr.contains(x, y)).unwrap_or(false);
        draw_pill_btn(
            c,
            st,
            th,
            pr,
            &lbl,
            is_act,
            false,
            false,
            hov,
            UiAction::SelectSnippetFilter(key),
        );
        px += pw + 5.0;
    }
    st.pop_hit_clip();
    c.pop_clip();
}

fn draw_snippet_card(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    rect: RectF,
    snip: &SnippetItem,
    is_selected: bool,
    hover_pt: Option<(f32, f32)>,
    lang: &str,
) {
    let hov = hover_pt.map(|(x, y)| rect.contains(x, y)).unwrap_or(false);
    let bg = if hov { th.card_hover } else { th.card_bg };
    c.fill_rounded(rect, 8.0, bg);
    c.stroke_rounded(
        rect.inset(0.5),
        8.0,
        if is_selected { 1.35 } else { 1.0 },
        if is_selected {
            th.accent.with_alpha_override(185)
        } else if hov {
            th.accent.with_alpha_override(120)
        } else if snip.is_pinned {
            th.accent.with_alpha_override(85)
        } else {
            th.border
        },
    );
    if snip.is_pinned {
        c.fill_rounded(
            RectF::new(rect.x + 1.0, rect.y + 8.0, 3.0, rect.h - 16.0),
            1.5,
            th.accent,
        );
    }

    // Main card click target (pushed BEFORE hover buttons so buttons take priority!)
    st.push_hit(rect, UiAction::SnippetActivate(snip.id), true);

    let pad_l = if snip.is_pinned { 12.0 } else { 10.0 };
    let pad_r = 10.0;
    let inner_w = (rect.w - pad_l - pad_r).max(60.0);

    let is_text_like = !snip.is_image() && !snip.is_file() && !snip.is_queue_group();
    let (sens, snip_char_count) =
        st.get_or_build_snippet_visual(snip.id, &snip.content, snip.is_sensitive, is_text_like);
    let has_sensitive = sens.is_some();
    let is_masked = has_sensitive && !st.revealed_snippet_masks.contains(&snip.id);

    // Header row: Title + optional Sensitive / Macro / Folder / Alias pills (when not hovering over buttons)
    let title = if is_masked && snip.title.trim().is_empty() {
        format!("{} · ••••••", tr(lang, "MaskTagHidden"))
    } else {
        snip.display_title()
    };
    let can_pin_screen = !snip.is_file();
    let reserve_right = if hov {
        let mut cnt = 4.0f32;
        if can_pin_screen {
            cnt += 1.0;
        }
        if has_sensitive {
            cnt += 1.0;
        }
        cnt * 23.0 + 4.0
    } else {
        0.0
    };
    let mut right_edge = rect.x + rect.w - pad_r - reserve_right;

    if !hov {
        if let Some(ref s_info) = sens {
            let slbl = tr(lang, s_info.badge_key);
            let sw = (c.gfx.measure_text_width(slbl, FontRole::Ui10) + 12.0).clamp(32.0, 68.0);
            if right_edge - sw > rect.x + pad_l + 52.0 {
                let sr = RectF::new(right_edge - sw, rect.y + 8.0, sw, 17.0);
                let amber = Rgba::new(0xF5, 0x9E, 0x0B, 255);
                let amber_bg = if th.spec.is_light {
                    Rgba::new(0xFE, 0xF3, 0xC7, 235)
                } else {
                    Rgba::new(0x78, 0x35, 0x0F, 130)
                };
                c.fill_rounded(sr, 4.0, amber_bg);
                c.stroke_rounded(sr.inset(0.5), 3.5, 0.8, amber.with_alpha_override(125));
                c.draw_text(
                    slbl,
                    sr,
                    FontRole::Ui10,
                    if th.spec.is_light {
                        Rgba::new(0xB4, 0x53, 0x09, 255)
                    } else {
                        Rgba::new(0xFC, 0xD3, 0x4D, 255)
                    },
                    TextAlign::Center,
                    true,
                );
                right_edge -= sw + 4.0;
            }
        }
        let type_badge_owned: Option<String> = if snip.is_queue_group() {
            Some(tr_fmt1(lang, "SnippetQueueGroupBadge", snip.queue_steps().len()))
        } else if snip.is_image() {
            Some(tr(lang, "SidebarFilterImage").to_string())
        } else if snip.is_file() {
            Some(tr(lang, "SidebarFilterFile").to_string())
        } else if snip.has_macros() {
            Some(tr(lang, "SnippetsMacroBadge").to_string())
        } else {
            None
        };
        if let Some(ref mlbl) = type_badge_owned {
            let mw = (c.gfx.measure_text_width(mlbl, FontRole::Ui10) + 12.0).clamp(36.0, 96.0);
            if right_edge - mw > rect.x + pad_l + 68.0 {
                let mr = RectF::new(right_edge - mw, rect.y + 8.0, mw, 17.0);
                c.fill_rounded(mr, 4.0, th.accent_soft);
                c.draw_text(mlbl, mr, FontRole::Ui10, th.accent, TextAlign::Center, true);
                right_edge -= mw + 4.0;
            }
        }
        if !snip.folder.trim().is_empty() {
            let flbl = snip.folder.trim();
            let fw = (c.gfx.measure_text_width(flbl, FontRole::Ui10) + 12.0).clamp(32.0, 68.0);
            if right_edge - fw > rect.x + pad_l + 64.0 {
                let fr = RectF::new(right_edge - fw, rect.y + 8.0, fw, 17.0);
                let (chip_bg, chip_border, chip_fg) = tag_chip_colors(th.spec.is_light, false, false);
                c.fill_rounded(fr, 4.0, chip_bg);
                c.stroke_rounded(fr.inset(0.5), 4.0, 0.8, chip_border);
                c.draw_text(flbl, fr, FontRole::Ui10, chip_fg, TextAlign::Center, true);
                right_edge -= fw + 4.0;
            }
        }
        if !snip.shortcut_alias.trim().is_empty() {
            let norm_a = st.normalize_snippet_alias(&snip.shortcut_alias);
            let albl = format!("{}{}", st.effective_expander_prefix(), norm_a);
            let aw = (c.gfx.measure_text_width(&albl, FontRole::Mono10) + 10.0).clamp(30.0, 78.0);
            if right_edge - aw > rect.x + pad_l + 64.0 {
                let ar = RectF::new(right_edge - aw, rect.y + 8.0, aw, 17.0);
                c.fill_rounded(ar, 4.0, th.input_bg);
                c.draw_text(
                    &albl,
                    ar,
                    FontRole::Mono10,
                    th.text_secondary,
                    TextAlign::Center,
                    true,
                );
                right_edge -= aw + 4.0;
            }
        }
    }

    let title_w = (right_edge - (rect.x + pad_l) - 4.0).max(52.0);
    c.draw_text(
        &title,
        RectF::new(rect.x + pad_l, rect.y + 7.0, title_w, 19.0),
        FontRole::Ui115Med,
        th.text_primary,
        TextAlign::Left,
        true,
    );

    // Body 2-line preview (handles Sensitive Mask / QueueGroup / Image / File / Text cleanly!)
    let preview: String = if is_masked {
        sens.as_ref()
            .map(|s| s.masked_text.clone())
            .unwrap_or_else(|| "••••••••".to_string())
    } else if snip.is_queue_group() {
        let steps = snip.queue_steps();
        steps
            .iter()
            .take(4)
            .enumerate()
            .map(|(i, s)| {
                let one: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
                let short: String = if one.chars().count() > 16 {
                    format!("{}…", one.chars().take(16).collect::<String>())
                } else {
                    one
                };
                format!("{}. {}", i + 1, short)
            })
            .collect::<Vec<_>>()
            .join("  →  ")
    } else if snip.is_image() {
        if !snip.full_image_path.is_empty() {
            snip.full_image_path.clone()
        } else {
            snip.content.clone()
        }
    } else if snip.content.chars().nth(180).is_some() {
        format!("{}...", snip.content.chars().take(180).collect::<String>())
    } else {
        snip.content.clone()
    };
    let body_y = rect.y + 29.0;
    let body_h = (rect.h - 49.0).max(24.0);
    c.draw_text_wrapped(
        &preview,
        RectF::new(rect.x + pad_l, body_y, inner_w, body_h),
        FontRole::Ui105,
        th.text_secondary,
        TextAlign::Left,
        false,
    );

    // Subtle bottom metadata line
    let meta_y = rect.y + rect.h - 18.0;
    let mut meta_parts: Vec<String> = Vec::new();
    if snip.use_count > 0 {
        meta_parts.push(tr_fmt1(lang, "SnippetsUsedFmt", snip.use_count));
    }
    meta_parts.push(format!("{} {}", snip_char_count, if lang == "en-US" { "chars" } else { "字" }));
    if snip.has_macros() && hov {
        meta_parts.push(tr(lang, "SnippetsMacroBadge").to_string());
    }
    c.draw_text(
        &meta_parts.join(" · "),
        RectF::new(rect.x + pad_l, meta_y, inner_w, 14.0),
        FontRole::Ui10,
        th.text_secondary.with_alpha_override(185),
        TextAlign::Left,
        true,
    );

    // Hover action toolbar (top-right, clean opaque backing so text never bleeds underneath)
    if hov {
        let bs = 21.0;
        let bgap = 2.0;
        let btn_cnt = 4.0 + if can_pin_screen { 1.0 } else { 0.0 } + if has_sensitive { 1.0 } else { 0.0 };
        let bar_w = bs * btn_cnt + bgap * (btn_cnt - 1.0) + 6.0;
        let bar_r = RectF::new(rect.x + rect.w - pad_r - bar_w + 4.0, rect.y + 5.0, bar_w, bs + 4.0);
        c.fill_rounded(bar_r, 6.0, bg);

        let mut bx = bar_r.x + bar_r.w - 3.0;
        let del_r = RectF::new(bx - bs, bar_r.y + 2.0, bs, bs);
        bx -= bs + bgap;
        let edit_r = RectF::new(bx - bs, bar_r.y + 2.0, bs, bs);
        bx -= bs + bgap;
        let pin_r = RectF::new(bx - bs, bar_r.y + 2.0, bs, bs);
        bx -= bs + bgap;
        if can_pin_screen {
            let ps_r = RectF::new(bx - bs, bar_r.y + 2.0, bs, bs);
            bx -= bs + bgap;
            draw_icon_btn(
                c,
                st,
                th,
                ps_r,
                IconKind::PinScreen,
                false,
                false,
                hover_pt.map(|(x, y)| ps_r.contains(x, y)).unwrap_or(false),
                UiAction::SnippetPinScreen(snip.id),
            );
        }
        let copy_r = RectF::new(bx - bs, bar_r.y + 2.0, bs, bs);
        bx -= bs + bgap;
        if has_sensitive {
            let eye_r = RectF::new(bx - bs, bar_r.y + 2.0, bs, bs);
            draw_icon_btn(
                c,
                st,
                th,
                eye_r,
                IconKind::Eye,
                !is_masked,
                false,
                hover_pt.map(|(x, y)| eye_r.contains(x, y)).unwrap_or(false),
                UiAction::SnippetToggleMask(snip.id),
            );
        }

        draw_icon_btn(
            c,
            st,
            th,
            copy_r,
            IconKind::Copy,
            false,
            false,
            hover_pt.map(|(x, y)| copy_r.contains(x, y)).unwrap_or(false),
            UiAction::SnippetCopy(snip.id),
        );
        draw_icon_btn(
            c,
            st,
            th,
            pin_r,
            IconKind::Pin,
            snip.is_pinned,
            false,
            hover_pt.map(|(x, y)| pin_r.contains(x, y)).unwrap_or(false),
            UiAction::SnippetTogglePin(snip.id),
        );
        draw_icon_btn(
            c,
            st,
            th,
            edit_r,
            IconKind::Edit,
            false,
            false,
            hover_pt.map(|(x, y)| edit_r.contains(x, y)).unwrap_or(false),
            UiAction::OpenEditSnippetOverlay(snip.id),
        );
        draw_icon_btn(
            c,
            st,
            th,
            del_r,
            IconKind::Trash,
            false,
            true,
            hover_pt.map(|(x, y)| del_r.contains(x, y)).unwrap_or(false),
            UiAction::SnippetDelete(snip.id),
        );
    }
}

fn draw_pinned_fav_card(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    rect: RectF,
    item: &ClipboardItem,
    selected: bool,
    auto_mask: bool,
    hover_pt: Option<(f32, f32)>,
    lang: &str,
) {
    let hov = hover_pt.map(|(x, y)| rect.contains(x, y)).unwrap_or(false);
    let bg = if hov { th.card_hover } else { th.card_bg };
    c.fill_rounded(rect, 8.0, bg);
    c.stroke_rounded(
        rect.inset(0.5),
        8.0,
        if selected { 1.4 } else { 1.0 },
        if selected {
            th.accent
        } else if hov {
            th.accent.with_alpha_override(120)
        } else {
            th.border
        },
    );
    c.fill_rounded(
        RectF::new(rect.x + 1.0, rect.y + 8.0, 3.0, rect.h - 16.0),
        1.5,
        if selected {
            th.accent
        } else {
            th.accent.with_alpha_override(190)
        },
    );

    st.push_hit(rect, UiAction::PinnedFavActivate(item.id), true);

    let pad_l = 12.0;
    let pad_r = 10.0;
    let type_lbl = if item.is_image() {
        tr(lang, "SidebarFilterImage")
    } else if item.is_file() {
        tr(lang, "SidebarFilterFile")
    } else if item.is_link() {
        tr(lang, "SidebarFilterLink")
    } else if item.is_code() {
        tr(lang, "SidebarFilterCode")
    } else {
        tr(lang, "SidebarFilterText")
    };
    let badge_w = (c.gfx.measure_text_width(type_lbl, FontRole::Ui10) + 12.0).clamp(32.0, 56.0);
    let badge_r = RectF::new(rect.x + pad_l, rect.y + 9.0, badge_w, 16.0);
    c.fill_rounded(badge_r, 4.0, th.accent_soft);
    c.draw_text(type_lbl, badge_r, FontRole::Ui10, th.accent, TextAlign::Center, true);

    // Bounded zero-alloc-fast-path sensitive masking (caps scan at 4KB UTF-8 so huge pinned text
    // never stalls hovering, and masks BOTH line 1 and line 2 when a custom title is set!).
    let masked_preview_opt = if auto_mask && !item.is_image() && !item.is_file() {
        let (scan_slice, _) = truncate_utf8_bytes(&item.content, 4096);
        inspect_if_sensitive(scan_slice).map(|m| m.masked_text)
    } else {
        None
    };

    let title_str = if let Some(ct) = custom_card_title(item) {
        ct.to_string()
    } else if item.is_image() {
        tr(lang, "CompactImageFallback").to_string()
    } else if item.is_file() {
        if !item.summary.trim().is_empty() {
            item.summary.clone()
        } else {
            tr(lang, "CompactFileFallback").to_string()
        }
    } else if let Some(ref masked) = masked_preview_opt {
        masked
            .split_whitespace()
            .take(18)
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        item.content
            .split_whitespace()
            .take(18)
            .collect::<Vec<_>>()
            .join(" ")
    };

    let can_pin_screen = !item.is_file();
    let right_reserve = if hov {
        if can_pin_screen { 98.0 } else { 74.0 }
    } else {
        0.0
    };
    let tx = badge_r.x + badge_r.w + 6.0;
    let tw = (rect.x + rect.w - pad_r - right_reserve - tx).max(52.0);
    c.draw_text(
        &title_str,
        RectF::new(tx, rect.y + 8.0, tw, 18.0),
        FontRole::Ui115Med,
        th.text_primary,
        TextAlign::Left,
        true,
    );

    // Secondary line: custom tag + source app / path preview (respects sensitive masking!)
    let mut sub_parts: Vec<String> = Vec::new();
    if item.has_custom_tag() {
        sub_parts.push(format!("#{}", item.custom_tag.trim()));
    }
    if !item.source_app.trim().is_empty() {
        sub_parts.push(item.source_app.trim().to_string());
    }
    if item.is_file() {
        if let Some(first_line) = item.content.lines().next() {
            sub_parts.push(first_line.trim().to_string());
        }
    } else if !item.is_image() && custom_card_title(item).is_some() {
        let src_body = masked_preview_opt.as_deref().unwrap_or(&item.content);
        let body_one: String = src_body
            .split_whitespace()
            .take(16)
            .collect::<Vec<_>>()
            .join(" ");
        if !body_one.is_empty() {
            sub_parts.push(body_one);
        }
    }
    c.draw_text(
        &sub_parts.join(" · "),
        RectF::new(
            rect.x + pad_l,
            rect.y + 32.0,
            (rect.w - pad_l - pad_r).max(60.0),
            rect.h - 38.0,
        ),
        FontRole::Ui10,
        th.text_secondary,
        TextAlign::Left,
        true,
    );

    if hov {
        let bs = 21.0;
        let bgap = 2.0;
        let btn_cnt = if can_pin_screen { 4.0 } else { 3.0 };
        let bar_w = bs * btn_cnt + bgap * (btn_cnt - 1.0) + 6.0;
        let bar_r = RectF::new(rect.x + rect.w - pad_r - bar_w + 4.0, rect.y + 5.0, bar_w, bs + 4.0);
        c.fill_rounded(bar_r, 6.0, bg);

        let mut bx = bar_r.x + bar_r.w - 3.0;
        let more_r = RectF::new(bx - bs, bar_r.y + 2.0, bs, bs);
        bx -= bs + bgap;
        let unpin_r = RectF::new(bx - bs, bar_r.y + 2.0, bs, bs);
        bx -= bs + bgap;
        if can_pin_screen {
            let ps_r = RectF::new(bx - bs, bar_r.y + 2.0, bs, bs);
            bx -= bs + bgap;
            draw_icon_btn(
                c,
                st,
                th,
                ps_r,
                IconKind::PinScreen,
                false,
                false,
                hover_pt.map(|(x, y)| ps_r.contains(x, y)).unwrap_or(false),
                UiAction::CardPinScreen(item.id),
            );
        }
        let copy_r = RectF::new(bx - bs, bar_r.y + 2.0, bs, bs);

        draw_icon_btn(
            c,
            st,
            th,
            copy_r,
            IconKind::Copy,
            false,
            false,
            hover_pt.map(|(x, y)| copy_r.contains(x, y)).unwrap_or(false),
            UiAction::PinnedFavCopy(item.id),
        );
        draw_icon_btn(
            c,
            st,
            th,
            unpin_r,
            IconKind::Pin,
            true,
            false,
            hover_pt.map(|(x, y)| unpin_r.contains(x, y)).unwrap_or(false),
            UiAction::PinnedFavUnpin(item.id),
        );
        draw_icon_btn(
            c,
            st,
            th,
            more_r,
            IconKind::More,
            false,
            false,
            hover_pt.map(|(x, y)| more_r.contains(x, y)).unwrap_or(false),
            UiAction::PinnedFavContextMenu(item.id),
        );
    }
}

pub fn draw_sidebar_actions(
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

fn str_contains_ascii_ignore_case(haystack: &str, needle: &str) -> bool {
    let hb = haystack.as_bytes();
    let nb = needle.as_bytes();
    if nb.is_empty() {
        return true;
    }
    if nb.len() > hb.len() {
        return false;
    }
    hb.windows(nb.len()).any(|w| w.eq_ignore_ascii_case(nb))
}

fn str_contains_case_insensitive(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    if needle.is_ascii() {
        return str_contains_ascii_ignore_case(haystack, needle);
    }
    if haystack.contains(needle) {
        return true;
    }
    // Non-ASCII letters with case variants (e.g. accented Latin) fall back to lowercase
    let nl = needle.to_lowercase();
    haystack.contains(&nl) || haystack.to_lowercase().contains(&nl)
}

/// Matches a multi-word settings search query against localized labels & bilingual aliases
/// without concatenating or allocating lowercased haystacks on every frame.
pub fn settings_match(query: &str, terms: &[&str]) -> bool {
    let q = query.trim();
    if q.is_empty() {
        return true;
    }
    q.split_whitespace()
        .all(|tok| terms.iter().any(|t| str_contains_case_insensitive(t, tok)))
}

/// Shared Settings view with prominent 6-tab navigation, unified rounded-card grouping,
/// consistent typography hierarchy, and hover `?` help tooltips (search spans all tabs).
pub fn draw_settings_content(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    area: RectF,
    hover_pt: Option<(f32, f32)>,
) {
    let lang = st.lang();
    let s = st.settings_mgr.settings.clone();
    let pad: f32 = if area.w < 240.0 { 8.0 } else { 14.0 };
    // Always reserve >= 13 DIP on the right edge so the 12px scrollbar never overlaps controls.
    let pad_r = pad.max(13.0);
    let w = (area.w - pad - pad_r).max(80.0);

    // Pinned top Settings Search Bar
    let search_bar_h = 44.0;
    let search_r = RectF::new(area.x + pad, area.y + 8.0, w, 28.0);
    let sq_state = st.settings_search_input.clone();
    draw_text_input(
        c,
        st,
        th,
        search_r,
        FocusedField::SettingsSearch,
        &sq_state,
        tr(&lang, "SettingsSearchPlaceholder"),
        Some(IconKind::Search),
        false,
    );
    if !sq_state.text.is_empty() {
        let clr_r = RectF::new(search_r.x + search_r.w - 23.0, search_r.y + 4.0, 20.0, 20.0);
        let h = hover_pt.map(|(x, y)| clr_r.contains(x, y)).unwrap_or(false);
        draw_icon_btn(
            c,
            st,
            th,
            clr_r,
            IconKind::Close,
            false,
            false,
            h,
            UiAction::ClearSettingsSearch,
        );
    }
    let q = sq_state.text.trim().to_string();
    let searching = !q.is_empty();

    // High-weight 6-tab navigation tray (hidden while searching across all tabs)
    let two_row_tabs = w < 260.0;
    let tab_bar_h = if searching {
        0.0
    } else if two_row_tabs {
        66.0
    } else {
        42.0
    };
    if !searching {
        let tabs: [(usize, &str); 6] = [
            (0, tr(&lang, "SectionAnchorGeneral")),
            (1, tr(&lang, "SectionAnchorAppearance")),
            (2, tr(&lang, "SectionAnchorPrivacy")),
            (3, tr(&lang, "SectionAnchorRules")),
            (4, tr(&lang, "SectionAnchorStorage")),
            (5, tr(&lang, "SectionAnchorAbout")),
        ];
        let active_tab = st.settings_active_tab.min(5);
        let tray_h = if two_row_tabs { 58.0 } else { 34.0 };
        let tray_r = RectF::new(area.x + pad, area.y + search_bar_h, w, tray_h);
        c.fill_rounded(tray_r, 8.0, th.input_bg);
        c.stroke_rounded(tray_r.inset(0.5), 7.5, 1.0, th.border);

        let pad_in = 3.0;
        let gap = 2.0;
        let cols_t = if two_row_tabs { 3usize } else { 6usize };
        let rows_t = if two_row_tabs { 2usize } else { 1usize };
        let cell_w = ((tray_r.w - pad_in * 2.0 - gap * (cols_t - 1) as f32) / cols_t as f32)
            .max(18.0);
        let cell_h = ((tray_r.h - pad_in * 2.0 - gap * (rows_t - 1) as f32) / rows_t as f32)
            .max(20.0);

        for (idx, lbl) in tabs {
            let row = idx / cols_t;
            let col = idx % cols_t;
            let pr = RectF::new(
                tray_r.x + pad_in + col as f32 * (cell_w + gap),
                tray_r.y + pad_in + row as f32 * (cell_h + gap),
                cell_w,
                cell_h,
            );
            let is_act = idx == active_tab;
            let is_hov = hover_pt.map(|(x, y)| pr.contains(x, y)).unwrap_or(false);
            let ultra_transp = th.card_bg.a < 42;
            if is_act {
                let (fill, border) = if ultra_transp {
                    (th.accent_soft, th.accent.with_alpha_override(175))
                } else {
                    (th.card_bg, th.border)
                };
                c.fill_rounded(pr, 6.0, fill);
                c.stroke_rounded(pr.inset(0.5), 5.5, 1.0, border);
                let bar_w = (pr.w * 0.56).clamp(12.0, 28.0);
                let bar_r = RectF::new(
                    pr.x + (pr.w - bar_w) * 0.5,
                    pr.y + pr.h - 2.5,
                    bar_w,
                    2.5,
                );
                c.fill_rounded(bar_r, 1.25, th.accent);
            } else if is_hov {
                c.fill_rounded(pr, 6.0, th.card_hover);
            }
            let base_role = if two_row_tabs {
                FontRole::Ui105
            } else if is_act {
                FontRole::Ui115Med
            } else {
                FontRole::Ui115
            };
            let role = if c.gfx.measure_text_width(lbl, base_role) > (cell_w - 6.0).max(12.0) {
                FontRole::Ui10
            } else {
                base_role
            };
            let fg = if is_act {
                if ultra_transp {
                    th.accent
                } else {
                    th.text_primary
                }
            } else if is_hov {
                th.text_primary
            } else {
                th.text_secondary
            };
            c.draw_text(
                lbl,
                RectF::new(pr.x, pr.y - if is_act { 0.5 } else { 0.0 }, pr.w, pr.h),
                role,
                fg,
                TextAlign::Center,
                true,
            );
            st.push_hit(pr, UiAction::JumpSettingsSection(idx), true);
        }
    }

    let top_chrome_h = search_bar_h + tab_bar_h;
    c.draw_line(
        area.x,
        area.y + top_chrome_h - 0.5,
        area.x + area.w,
        area.y + top_chrome_h - 0.5,
        1.0,
        th.border,
    );

    let scroll_area = RectF::new(
        area.x,
        area.y + top_chrome_h,
        area.w,
        (area.h - top_chrome_h).max(40.0),
    );

    c.push_clip(scroll_area);
    st.push_hit_clip(scroll_area);
    let hover_in = hover_pt.filter(|&(hx, hy)| scroll_area.contains(hx, hy));
    let start_y = scroll_area.y + 12.0 - st.settings_scroll_y;
    let mut y = start_y;

    let gx = scroll_area.x + pad;
    let gw = w;
    let inner_pad = 10.0;
    let ix = gx + inner_pad;
    let iw = (gw - inner_pad * 2.0).max(60.0);
    let ihalf = (iw - 8.0) * 0.5;

    // Unified inset-grouped card drawing helpers: consistent fill/border/radius, zero height mismatch.
    let draw_band = |c: &Canvas<'_>, by: f32, bh: f32| {
        if bh <= 0.0 {
            return;
        }
        c.fill_rect(RectF::new(gx + 1.0, by, (gw - 2.0).max(1.0), bh), th.card_bg);
        c.fill_rect(RectF::new(gx, by, 1.0, bh), th.border);
        c.fill_rect(RectF::new(gx + gw - 1.0, by, 1.0, bh), th.border);
    };
    let group_open = |c: &Canvas<'_>, y: &mut f32, title: &str| {
        *y = draw_settings_group_header(c, th, gx, *y, gw, title);
        let cap_h = 7.0;
        let cap_r = RectF::new(gx, *y, gw, cap_h);
        c.fill_top_rounded(cap_r, 8.0, th.card_bg);
        c.push_clip(cap_r);
        c.stroke_rounded(
            RectF::new(gx + 0.5, *y + 0.5, gw - 1.0, 24.0),
            8.0,
            1.0,
            th.border,
        );
        c.pop_clip();
        *y += cap_h;
    };
    let group_sep = |c: &Canvas<'_>, y: &mut f32| {
        draw_band(c, *y, 9.0);
        c.fill_rect(
            RectF::new(gx + inner_pad, *y + 4.0, (gw - inner_pad * 2.0).max(20.0), 1.0),
            th.border,
        );
        *y += 9.0;
    };
    let group_close = |c: &Canvas<'_>, y: &mut f32| {
        let cap_h = 7.0;
        let cap_r = RectF::new(gx, *y, gw, cap_h);
        c.fill_bottom_rounded(cap_r, 8.0, th.card_bg);
        c.push_clip(cap_r);
        c.stroke_rounded(
            RectF::new(gx + 0.5, *y - 17.5, gw - 1.0, 24.0),
            8.0,
            1.0,
            th.border,
        );
        c.pop_clip();
        *y += cap_h + 14.0;
    };

    let active_tab = st.settings_active_tab.min(5);
    let show_tab = |idx: usize| searching || active_tab == idx;

    // -------------------------------------------------------------------------
    // Pre-compute search match flags across all 6 tabs
    // -------------------------------------------------------------------------
    let m_mode = show_tab(0)
        && settings_match(
            &q,
            &[
                tr(&lang, "WindowModeTitle"),
                tr(&lang, "WindowModeSidebar"),
                tr(&lang, "WindowModeCentered"),
                tr(&lang, "WindowModeCursor"),
                "窗口模式 侧边栏 居中 跟随鼠标 beta window mode sidebar centered cursor",
            ],
        );
    let m_minimal = show_tab(0)
        && settings_match(
            &q,
            &[
                tr(&lang, "MinimalModeCheck"),
                tr(&lang, "MinimalModeHint"),
                tr(&lang, "MinimalShowSourceIconCheck"),
                "极简 精简 流式 无框 左侧 图标轨 简洁 来源 图标 右边 右侧 应用 minimal stream rail compact flat clean source icon right",
            ],
        );
    let m_centered_taskbar = show_tab(0)
        && (s.is_centered_mode() || searching)
        && settings_match(
            &q,
            &[
                tr(&lang, "CenteredShowInTaskbarCheck"),
                tr(&lang, "CenteredShowInTaskbarHint"),
                "居中 任务栏 图标 隐藏 显示 最小化 alt+tab taskbar centered icon hide show",
            ],
        );
    let m_cursor_style = show_tab(0)
        && (s.is_cursor_mode() || searching)
        && settings_match(
            &q,
            &[
                tr(&lang, "CursorStyleTitle"),
                tr(&lang, "CursorStyleCompact"),
                tr(&lang, "CursorStyleWide"),
                "随鼠 样式 精简 列表 宽屏 网格 cursor style compact wide",
            ],
        );
    let m_cursor_anchor = show_tab(0)
        && (s.is_cursor_mode() || searching)
        && settings_match(
            &q,
            &[
                tr(&lang, "CursorAnchorTitle"),
                tr(&lang, "CursorAnchorNear"),
                tr(&lang, "CursorAnchorRightCenter"),
                tr(&lang, "CursorAnchorCenter"),
                tr(&lang, "CursorAnchorCustom"),
                "唤出 位置 对齐 光标旁 居中靠右 右侧居中 居中对准 自定义 固定 坐标 cursor anchor near right center custom position fixed",
            ],
        );
    let m_caret = show_tab(0)
        && (s.is_cursor_mode() || searching)
        && settings_match(
            &q,
            &[
                tr(&lang, "PreferTextCaretCheck"),
                "输入光标 文字 光标 caret cursor follow",
            ],
        );
    let m_dock = show_tab(0)
        && (s.is_sidebar_mode() || searching)
        && settings_match(
            &q,
            &[
                tr(&lang, "DockEdgeLabel"),
                tr(&lang, "DockEdgeLeft"),
                tr(&lang, "DockEdgeRight"),
                tr(&lang, "DockEdgeTop"),
                tr(&lang, "DockEdgeAuto"),
                "贴边 方向 左侧 右侧 顶部 边缘 dock edge left right top auto",
            ],
        );
    let m_sb_edge_delay = show_tab(0)
        && (s.is_sidebar_mode() || searching)
        && settings_match(
            &q,
            &[
                tr(&lang, "SidebarEdgeDelayLabel"),
                "贴边 悬停 时长 延迟 停留 防误触 边缘 唤出 触发 毫秒 edge hover delay dwell duration ms sidebar",
            ],
        );
    let m_sb_hide_delay = show_tab(0)
        && (s.is_sidebar_mode() || searching)
        && settings_match(
            &q,
            &[
                tr(&lang, "SidebarHideDelayLabel"),
                "侧边栏 移出 自动 收回 隐藏 速度 时长 延迟 离开 毫秒 sidebar hide retract leave delay speed ms",
            ],
        );
    let m_monitor = show_tab(0)
        && (!s.is_cursor_mode() || searching)
        && settings_match(
            &q,
            &[
                tr(&lang, "MonitorStrategyLabel"),
                tr(&lang, "MonitorFollowCursor"),
                tr(&lang, "MonitorPrimaryOnly"),
                "显示器 屏幕 多屏 主屏 monitor display screen",
            ],
        );
    let m_sb_height = show_tab(0)
        && (s.is_sidebar_mode() || searching)
        && settings_match(
            &q,
            &[
                tr(&lang, "SidebarHeightLabel"),
                tr(&lang, "SidebarTopWidthLabel"),
                tr(&lang, "SidebarAlignTop"),
                tr(&lang, "SidebarAlignCenter"),
                tr(&lang, "SidebarAlignBottom"),
                tr(&lang, "SidebarAlignLeft"),
                tr(&lang, "SidebarAlignRight"),
                "侧边栏 顶部栏 高度 宽度 长度 对齐 顶部 底部 靠左 靠右 sidebar height width align",
            ],
        );
    let m_reset_size = show_tab(0)
        && settings_match(
            &q,
            &[
                tr(&lang, "BtnResetWindowSizes"),
                "重置 窗口 尺寸 大小 宽度 高度 缩放 reset window size resize",
            ],
        );

    let m_hotkeys = show_tab(0)
        && settings_match(
            &q,
            &[
                tr(&lang, "HotkeysSectionTitle"),
                tr(&lang, "HotkeysManageBtn"),
                tr(&lang, "TakeoverWinVCheck"),
                "快捷键 热键 win+v win v 接管 系统 剪贴板 alt+v ctrl+shift+v alt+q hotkey shortcut takeover",
            ],
        );
    let m_double_tap = show_tab(0)
        && settings_match(
            &q,
            &[
                tr(&lang, "DoubleTapWakeTitle"),
                tr(&lang, "DoubleTapV"),
                tr(&lang, "DoubleTapCtrl"),
                tr(&lang, "DoubleTapAlt"),
                if s.effective_double_tap_wake_mode() == DoubleTapWakeMode::DoubleV {
                    tr(&lang, "VvAutoEraseCheck")
                } else {
                    ""
                },
                "快捷键 热键 双击 快唤 vv v+v ctrl alt 连按 前导 清理 仿 zsclip double tap wake hotkey",
            ],
        );
    let m_mouse_wake = show_tab(0)
        && st.capabilities.supports_mouse_wake_hook
        && settings_match(
            &q,
            &[
                tr(&lang, "MouseWakeTitle"),
                tr(&lang, "MouseWakeMiddleHold"),
                tr(&lang, "MouseWakeMiddleDouble"),
                tr(&lang, "MouseWakeX1Hold"),
                tr(&lang, "MouseWakeX2Hold"),
                tr(&lang, "MouseWakeHoldFast"),
                tr(&lang, "MouseWakeHoldNormal"),
                tr(&lang, "MouseWakeHoldSteady"),
                "鼠标 快捷键 快唤 长按 中键 滚轮 双击 侧键 后退 前进 单手 呼出 250ms 350ms 500ms 触发时长 灵敏度 mouse wake middle hold xbutton side duration sensitivity",
            ],
        );

    let m_hover_preview = show_tab(0)
        && settings_match(
            &q,
            &[
                tr(&lang, "ChkHoverPreview"),
                "悬停 预览 浮窗 卡片 hover preview popup",
            ],
        );
    let m_compact_list = show_tab(0)
        && settings_match(
            &q,
            &[
                tr(&lang, "CardDensityTitle"),
                tr(&lang, "CompactListModeCheck"),
                "舒适 紧凑 单行 密度 列表 横条 高密度 视图 卡片 ditto comfortable compact single list row strip density view",
            ],
        );
    let m_card_source = show_tab(0)
        && settings_match(
            &q,
            &[
                tr(&lang, "CardSourceDisplayTitle"),
                tr(&lang, "CardSourceDisplayText"),
                tr(&lang, "CardSourceDisplayIcon"),
                "来源 应用 图标 文字 下方 右侧 右边 卡片 常规 模式 source app icon text bottom right card display",
            ],
        );
    let m_hide_pinned = show_tab(0)
        && settings_match(
            &q,
            &[
                tr(&lang, "HidePinnedInListCheck"),
                "置顶 隐藏 重复 霸屏 常用 剪贴板 时间流 pin hide pinned timeline snippets",
            ],
        );
    let m_show_actions = show_tab(0)
        && settings_match(
            &q,
            &[
                tr(&lang, "ShowActionsModuleCheck"),
                tr(&lang, "SidebarActions"),
                tr(&lang, "SidebarSnippets"),
                "兼容 旧版 快捷 看板 系统 控制 模块 页签 隐藏 显示 亮度 音量 媒体 wi-fi 蓝牙 常用 片段 legacy quick actions module tab hide show snippets",
            ],
        );
    let m_auto_focus = show_tab(0)
        && settings_match(
            &q,
            &[
                tr(&lang, "AutoFocusSearchCheck"),
                "焦点 聚焦 搜索框 抢焦点 自动聚焦 盲打 focus search open noactivate",
            ],
        );
    let m_reset_view = show_tab(0)
        && settings_match(
            &q,
            &[
                tr(&lang, "ResetViewOnShowCheck"),
                "唤出 恢复 默认 列表 重置 清空 搜索 筛选 顶部 reset default list open show clear",
            ],
        );
    let m_link_search = show_tab(0)
        && settings_match(
            &q,
            &[
                tr(&lang, "LinkSearchTitle"),
                "打通 搜索栏 常用 剪贴板 联合 搜索 同步 link search snippets clipboard sync cross",
            ],
        );
    let m_toolbar_custom = show_tab(0)
        && settings_match(
            &q,
            &[
                tr(&lang, "ToolbarCustomizeTitle"),
                "搜索栏 快捷按钮 功能按钮 工具栏 自定义 显隐 排序 排列 隐藏 toolbar quick button customize order",
            ],
        );
    let m_cat_custom = show_tab(0)
        && settings_match(
            &q,
            &[
                tr(&lang, "CategoryCustomizeTitle"),
                tr(&lang, "BtnAddCategory"),
                "分类 按钮 自定义 改名 编辑 添加 新建 显隐 排序 排列 隐藏 category filter customize rename add edit order",
            ],
        );

    let m_lang = show_tab(0)
        && settings_match(
            &q,
            &[
                tr(&lang, "LangSectionTitle"),
                tr(&lang, "LangZh"),
                tr(&lang, "LangEn"),
                "语言 中文 英文 language english chinese",
            ],
        );
    let m_startup = show_tab(0)
        && settings_match(
            &q,
            &[
                tr(&lang, "StartWithWindows"),
                tr(&lang, "BtnStartupUseTaskScheduler"),
                "开机 自启 启动 任务计划 管理员 修复 失效 startup boot launch windows task scheduler admin repair",
            ],
        );

    // Tab 1: Appearance & Fonts
    let m_theme = show_tab(1)
        && settings_match(
            &q,
            &[
                tr(&lang, "AppearanceTitle"),
                tr(&lang, "ThemeSystemShort"),
                tr(&lang, "ThemeDarkShort"),
                tr(&lang, "ThemeLightShort"),
                tr(&lang, "ThemeAuroraShort"),
                tr(&lang, "ThemeSunsetShort"),
                tr(&lang, "ThemeOceanShort"),
                tr(&lang, "ThemeCustomShort"),
                "外观 主题 跟随系统 自动 深色 浅色 极光 暮色 深海 壁纸 背景图 theme system auto dark light wallpaper",
            ],
        );
    let m_opacity = show_tab(1)
        && settings_match(
            &q,
            &[
                tr(&lang, "OpacityLabel"),
                "透明 透明度 不透明度 opacity transparent alpha",
            ],
        );
    let m_backdrop = show_tab(1)
        && st.capabilities.supports_system_backdrop
        && settings_match(
            &q,
            &[
                tr(&lang, "BackdropLabel"),
                tr(&lang, "BackdropDefault"),
                tr(&lang, "BackdropMica"),
                tr(&lang, "BackdropAcrylic"),
                "材质 云母 亚克力 毛玻璃 backdrop mica acrylic",
            ],
        );
    let m_font_family = show_tab(1)
        && settings_match(
            &q,
            &[
                tr(&lang, "FontFamilyLabel"),
                tr(&lang, "FallbackFontLabel"),
                tr(&lang, "FontSystemDefault"),
                "自定义字体 回退字体 字体 微软雅黑 思源 等线 segoe misans harmonyos font family fallback custom",
            ],
        );
    let m_font = show_tab(1)
        && settings_match(
            &q,
            &[
                tr(&lang, "FontSizeLabel"),
                tr(&lang, "UiFontScaleLabel"),
                tr(&lang, "UiOnlyScaleLabel"),
                tr(&lang, "FontSizeTextOnlyLabel"),
                tr(&lang, "ScaleModeUiAndText"),
                tr(&lang, "ScaleModeUiOnly"),
                tr(&lang, "ScaleModeTextOnly"),
                tr(&lang, "ResizeUiBehaviorLabel"),
                tr(&lang, "ResizeKeepUiFixed"),
                tr(&lang, "ResizeScaleUi"),
                tr(&lang, "FontSizeSmall"),
                tr(&lang, "FontSizeNormal"),
                tr(&lang, "FontSizeLarge"),
                tr(&lang, "FontSizeXLarge"),
                "字体 字号 大小 界面 布局 整体 缩放 比例 仅文字 仅UI 仅布局 边框 拖动 调整大小 变动 font size ui layout scale zoom border drag resize",
            ],
        );
    let m_sound = show_tab(1)
        && settings_match(
            &q,
            &[
                tr(&lang, "ChkSoundEffects"),
                "音效 声音 提示音 sound audio cue",
            ],
        );
    let m_copy_sound = show_tab(1)
        && settings_match(
            &q,
            &[
                tr(&lang, "ChkCopyCaptureSound"),
                "复制 成功 提示音 捕获 音效 声音 copy capture sound audio chime",
            ],
        );
    let m_anim = show_tab(1)
        && settings_match(
            &q,
            &[
                tr(&lang, "WindowAnimationsCheck"),
                "动画 微动效 弹出 收起 过渡 animation fade slide",
            ],
        );

    // Tab 2: Privacy & DND
    let m_fs_dnd = show_tab(2)
        && settings_match(
            &q,
            &[
                tr(&lang, "ChkFullscreenDnd"),
                "全屏 游戏 免打扰 fullscreen game dnd",
            ],
        );
    let m_manual_dnd = show_tab(2)
        && settings_match(
            &q,
            &[
                tr(&lang, "ChkManualDnd"),
                "禁用 边缘 滑出 误触 免打扰 manual dnd edge wake",
            ],
        );
    let m_auto_mask = show_tab(2)
        && settings_match(
            &q,
            &[
                tr(&lang, "ChkAutoMaskSensitive"),
                "隐私 敏感 信息 打码 遮罩 脱敏 密钥 密码 mask sensitive privacy",
            ],
        );
    let m_ignore_pwd = show_tab(2)
        && settings_match(
            &q,
            &[
                tr(&lang, "ChkIgnorePasswordManagers"),
                "密码管理器 忽略 屏蔽 隐私 password manager ignore",
            ],
        );
    let m_blacklist = show_tab(2)
        && settings_match(
            &q,
            &[
                tr(&lang, "PrivacyBlacklistLabel"),
                "黑名单 排除 应用 进程 blacklist exclude app keepass 1password",
            ],
        );

    // Tab 3: Rules & Expander
    let m_text_expander = show_tab(3)
        && st.capabilities.supports_text_expander_hook
        && settings_match(
            &q,
            &[
                tr(&lang, "AutoRulesSectionTitle"),
                tr(&lang, "TextExpanderCheck"),
                tr(&lang, "TextExpanderPrefixTitle"),
                "分号 短语 常用 触发词 别名 替换 自动展开 快捷键 快输 缩写 展开 片段 前缀 ;; // :: ,, semicolon snippet phrase trigger alias prefix text expander",
            ],
        );
    let m_auto_clean_url = show_tab(3)
        && settings_match(
            &q,
            &[
                tr(&lang, "AutoRulesSectionTitle"),
                tr(&lang, "AutoCleanUrlCheck"),
                "自动 追踪 链接 清理 净化 utm spm fbclid gclid auto clean url tracking",
            ],
        );
    let m_auto_merge_pdf = show_tab(3)
        && settings_match(
            &q,
            &[
                tr(&lang, "AutoRulesSectionTitle"),
                tr(&lang, "AutoMergePdfCheck"),
                "自动 pdf 断行 合并 换行 排版 auto merge pdf lines",
            ],
        );
    let m_auto_tag_app = show_tab(3)
        && settings_match(
            &q,
            &[
                tr(&lang, "AutoRulesSectionTitle"),
                tr(&lang, "AutoTagAppCheck"),
                "自动 归类 来源 应用 标签 打标 ide 浏览器 终端 auto tag source app",
            ],
        );
    let m_sensitive_burn = show_tab(3)
        && settings_match(
            &q,
            &[
                tr(&lang, "AutoRulesSectionTitle"),
                tr(&lang, "SensitiveBurnTitle"),
                tr(&lang, "BurnOff"),
                tr(&lang, "Burn2m"),
                tr(&lang, "Burn5m"),
                tr(&lang, "Burn15m"),
                "阅后即焚 销毁 敏感 密码 验证码 自动删除 burn sensitive expire otp",
            ],
        );
    let m_custom_rules = show_tab(3)
        && (settings_match(
            &q,
            &[
                tr(&lang, "AutoRulesSectionTitle"),
                tr(&lang, "CustomRulesTitle"),
                tr(&lang, "BtnAddRule"),
                "自定义 规则 正则 进程 关键词 自动规则 custom rule regex process keyword",
            ],
        ) || (!q.is_empty()
            && s.custom_auto_rules.iter().any(|r| {
                settings_match(
                    &q,
                    &[
                        r.name.as_str(),
                        r.match_process.as_str(),
                        r.match_keyword.as_str(),
                        r.action_tag.as_str(),
                    ],
                )
            })));

    // Tab 4: Storage, Behavior, Queue, Sync & Backup
    let m_dedup = show_tab(4)
        && settings_match(
            &q,
            &[
                tr(&lang, "ChkDeduplicateOnCopy"),
                tr(&lang, "ChkMoveToTopAfterPaste"),
                "去重 重复 合并 置顶 顶部 粘贴后 移至 deduplicate duplicate move top paste",
            ],
        );
    let m_max_hist = show_tab(4)
        && settings_match(
            &q,
            &[
                tr(&lang, "MaxHistoryLabel"),
                tr(&lang, "MaxHistoryItemsTitle"),
                tr(&lang, "MaxHistoryUnlimited"),
                "历史 上限 条数 保留 无限 200 500 1000 history limit count max items",
            ],
        );
    let m_single_click = show_tab(4)
        && settings_match(
            &q,
            &[
                tr(&lang, "SingleClickPasteCheck"),
                "单击 点击 卡片 直接 贴入 粘贴 焦点 光标 click card paste cursor focus",
            ],
        );
    let m_dblclick = show_tab(4)
        && settings_match(
            &q,
            &[
                tr(&lang, "DoubleClickTitle"),
                tr(&lang, "DoubleClickCopy"),
                tr(&lang, "DoubleClickPaste"),
                "双击 卡片 复制 贴入 double click paste copy",
            ],
        );
    let m_close_act = show_tab(4)
        && settings_match(
            &q,
            &[
                tr(&lang, "CloseActionTitle"),
                tr(&lang, "CloseActionTray"),
                tr(&lang, "CloseActionExit"),
                "关闭 托盘 退出 close action tray exit",
            ],
        );
    let m_show_tray = show_tab(4)
        && settings_match(
            &q,
            &[
                tr(&lang, "ShowTrayIconCheck"),
                tr(&lang, "TrayIconModeTitle"),
                tr(&lang, "TrayIconModeAlways"),
                tr(&lang, "TrayIconModeBgOnly"),
                tr(&lang, "TrayIconModeHide"),
                "系统托盘 状态栏 托盘图标 隐藏托盘 仅后台 前台 后台 自动隐藏 最小化 通知区 show hide tray icon statusbar taskbar notification background foreground auto",
            ],
        );
    let m_deactivate = show_tab(4)
        && settings_match(
            &q,
            &[
                tr(&lang, "DeactivateTitle"),
                "点击 外部 隐藏 失焦 blur deactivate hide",
            ],
        );
    let m_file_mode = show_tab(4)
        && settings_match(
            &q,
            &[
                tr(&lang, "DefaultFileModeTitle"),
                tr(&lang, "DetectTextFilePathsCheck"),
                tr(&lang, "FileModeFile"),
                tr(&lang, "FileModePath"),
                tr(&lang, "FileModeBoth"),
                tr(&lang, "FileModeSequential"),
                "文件 路径 地址 识别 文件地址 文本路径 转文件 两者 共存 连贴 两次 双贴 双格式 输出 粘贴 默认 file path text detect both dual seq sequential output mode",
            ],
        );
    let m_rich_text = show_tab(4)
        && settings_match(
            &q,
            &[
                tr(&lang, "RichSettingsTitle"),
                tr(&lang, "PreserveRichTextCheck"),
                tr(&lang, "RichDefaultModeLabel"),
                tr(&lang, "RichMaxSizeLabel"),
                tr(&lang, "RichMaxItemsLabel"),
                tr(&lang, "BtnCleanRichCache"),
                "富文本 原格式 纯文本 html rtf word excel wps 表格 样式 图文 缓存 rich format preserve style table",
            ],
        );
    let m_queue = show_tab(4)
        && settings_match(
            &q,
            &[
                tr(&lang, "QueueSectionTitle"),
                tr(&lang, "ExtBatchModeLabel"),
                tr(&lang, "ExtBatchModeQueue"),
                tr(&lang, "ExtBatchModeMerge"),
                tr(&lang, "QueueDefaultOrderLabel"),
                tr(&lang, "QueueBatchSepLabel"),
                tr(&lang, "QueueSpeedLabel"),
                tr(&lang, "QueueAutoAdvanceLabel"),
                tr(&lang, "ChkQueuePlainText"),
                tr(&lang, "ChkQueueLoopMode"),
                tr(&lang, "ChkQueuePersistLoop"),
                tr(&lang, "ChkQueueTrimNewline"),
                tr(&lang, "ChkQueueHud"),
                tr(&lang, "ChkQueueHudPersistent"),
                "顺序 队列 粘贴 复制 连贴 填表 正序 倒序 循环 换行 速度 极速 稳健 兼容 自动 纯文本 常驻 持久化 回退 excel hud tab enter queue batch sequential speed plain persist",
            ],
        );
    let m_storage = show_tab(4)
        && settings_match(
            &q,
            &[
                tr(&lang, "StoragePathTitle"),
                tr(&lang, "FollowAppDirCheck"),
                tr(&lang, "BrowseButton"),
                tr(&lang, "StorageUsageTitle"),
                tr(&lang, "BtnCleanOldImages"),
                tr(&lang, "BtnVacuumDb"),
                "存储 目录 路径 便携 随程序 空间 占用 磁盘 缓存 清理 大图 压缩 整理 数据库 vacuum storage directory path folder portable disk space usage cache clean compact",
            ],
        );
    let m_ocr = show_tab(4)
        && settings_match(
            &q,
            &[
                tr(&lang, "BtnBackfillOcr"),
                "ocr 识图 图片 文字 索引 image text index",
            ],
        );
    let m_backup = show_tab(4)
        && settings_match(
            &q,
            &[
                tr(&lang, "BtnExportBackup"),
                tr(&lang, "BtnImportBackup"),
                tr(&lang, "BtnExportFullData"),
                tr(&lang, "BtnImportFullData"),
                tr(&lang, "BtnImportDitto"),
                "导出 导入 备份 迁移 恢复 加密 密码 数据 文件 zip csv json 图片 ditto sqlite backup export import migrate full data file encrypt password",
            ],
        );
    let m_webdav = show_tab(4)
        && settings_match(
            &q,
            &[
                tr(&lang, "WebDavCardTitle"),
                tr(&lang, "WebDavModalSubtitle"),
                tr(&lang, "WebDavBtnConfigure"),
                tr(&lang, "WebDavBtnSyncNow"),
                "webdav 同步 云 坚果云 nextcloud nas 群晖 alist 加密 sync cloud nutstore synology",
            ],
        );

    // Tab 5: About & Maintenance
    let m_linux_tools = show_tab(5)
        && st.capabilities.display_server
            != copybox_platform::capabilities::DisplayServerKind::Windows
        && settings_match(
            &q,
            &[
                tr(&lang, "LinuxToolsSectionTitle"),
                "linux 可选 组件 依赖 环境 增强 提示音 音频 弹窗 文件选择 zenity kdialog ocr tesseract wtype ydotool curl xdg open wayland optional tools",
            ],
        );
    let m_about = show_tab(5)
        && settings_match(
            &q,
            &[
                tr(&lang, "AboutSectionTitle"),
                tr(&lang, "OfflineBadge"),
                tr(&lang, "AboutOfflineHint"),
                tr(&lang, "BtnGithubReleases"),
                tr(&lang, "BtnGithubRepo"),
                tr(&lang, "BtnCheckUpdates"),
                tr(&lang, "ChkAutoCheckUpdates"),
                "github 更新 检测 摘要 新版本 下载 版本 发布 反馈 开源 离线 官网 update check summary download release about version issue repo",
            ],
        );
    let m_admin = show_tab(5)
        && settings_match(
            &q,
            &[
                tr(&lang, "BtnRestartAsAdmin"),
                tr(&lang, "BadgeRunningAsAdmin"),
                "管理员 权限 提权 重启 拖放 uipi admin elevate restart",
            ],
        );
    let m_clear_exit = show_tab(5)
        && settings_match(
            &q,
            &[
                tr(&lang, "TrayClear"),
                tr(&lang, "BtnExitApp"),
                "清空 历史 退出 程序 clear history exit quit",
            ],
        );

    let mut matched_any = false;
    if !searching {
        st.settings_section_offsets[active_tab] = 0.0;
    }

    // =========================================================================
    // TAB 0 — General (Window & Layout / Wake & Shortcuts / Behavior / Startup)
    // =========================================================================
    let g_window = m_mode
        || m_minimal
        || m_centered_taskbar
        || m_cursor_style
        || m_cursor_anchor
        || m_caret
        || m_dock
        || m_sb_edge_delay
        || m_sb_hide_delay
        || m_monitor
        || m_sb_height
        || m_reset_size;
    if g_window {
        matched_any = true;
        group_open(c, &mut y, tr(&lang, "SettingsGroupWindow"));
        let mut need_sep = false;

        if m_mode {
            draw_band(c, y, 36.0);
            draw_segmented(
                c,
                st,
                th,
                RectF::new(ix, y + 4.0, iw, 28.0),
                &[
                    (
                        tr(&lang, "WindowModeSidebar"),
                        s.is_sidebar_mode(),
                        UiAction::SetWindowMode("Sidebar"),
                    ),
                    (
                        tr(&lang, "WindowModeCentered"),
                        s.is_centered_mode(),
                        UiAction::SetWindowMode("Centered"),
                    ),
                    (
                        tr(&lang, "WindowModeCursor"),
                        s.is_cursor_mode(),
                        UiAction::SetWindowMode("Cursor"),
                    ),
                ],
                hover_in,
            );
            y += 36.0;
            need_sep = true;
        }
        if m_minimal {
            if need_sep { group_sep(c, &mut y); }
            draw_band(c, y, 60.0);
            draw_toggle_row_with_tip(
                c,
                st,
                th,
                RectF::new(ix, y, iw, 30.0),
                tr(&lang, "MinimalModeCheck"),
                s.minimal_ui_mode,
                Some("MinimalModeHint"),
                hover_in,
                UiAction::ToggleMinimalUiMode,
            );
            draw_toggle_row_with_tip(
                c,
                st,
                th,
                RectF::new(ix + 10.0, y + 30.0, (iw - 10.0).max(60.0), 30.0),
                tr(&lang, "MinimalShowSourceIconCheck"),
                s.minimal_show_source_icon,
                None,
                hover_in,
                UiAction::ToggleMinimalShowSourceIcon,
            );
            y += 60.0;
            need_sep = true;
        }
        if m_centered_taskbar {
            if need_sep { group_sep(c, &mut y); }
            draw_band(c, y, 30.0);
            draw_toggle_row_with_tip(
                c,
                st,
                th,
                RectF::new(ix, y, iw, 30.0),
                tr(&lang, "CenteredShowInTaskbarCheck"),
                s.centered_show_in_taskbar,
                Some("CenteredShowInTaskbarHint"),
                hover_in,
                UiAction::ToggleCenteredShowInTaskbar,
            );
            y += 30.0;
            need_sep = true;
        }
        if m_cursor_style {
            if need_sep { group_sep(c, &mut y); }
            draw_band(c, y, 52.0);
            let ly = draw_field_label_with_tip(
                c, st, th, ix + 4.0, y, iw - 4.0, tr(&lang, "CursorStyleTitle"), None, hover_in,
            );
            draw_segmented(
                c,
                st,
                th,
                RectF::new(ix, ly, iw, 26.0),
                &[
                    (
                        tr(&lang, "CursorStyleCompact"),
                        !s.cursor_uses_wide(),
                        UiAction::SetCursorPanelStyle("Compact"),
                    ),
                    (
                        tr(&lang, "CursorStyleWide"),
                        s.cursor_uses_wide(),
                        UiAction::SetCursorPanelStyle("Wide"),
                    ),
                ],
                hover_in,
            );
            y += 52.0;
            need_sep = true;
        }
        if m_cursor_anchor {
            if need_sep { group_sep(c, &mut y); }
            let is_custom_anchor = s.is_cursor_custom_anchor();
            let is_center_anchor = s.cursor_anchor.eq_ignore_ascii_case("CenterOnCursor");
            let is_right_center = s.cursor_anchor.eq_ignore_ascii_case("RightCenterOfCursor")
                || s.cursor_anchor.eq_ignore_ascii_case("RightCenter");
            let extra_h = if is_custom_anchor { 64.0 } else { 0.0 };
            draw_band(c, y, 52.0 + extra_h);
            let ly = draw_field_label_with_tip(
                c, st, th, ix + 4.0, y, iw - 4.0, tr(&lang, "CursorAnchorTitle"), None, hover_in,
            );
            draw_segmented(
                c,
                st,
                th,
                RectF::new(ix, ly, iw, 26.0),
                &[
                    (
                        tr(&lang, "CursorAnchorNear"),
                        !is_center_anchor && !is_right_center && !is_custom_anchor,
                        UiAction::SetCursorAnchor("NearCursor"),
                    ),
                    (
                        tr(&lang, "CursorAnchorRightCenter"),
                        is_right_center,
                        UiAction::SetCursorAnchor("RightCenterOfCursor"),
                    ),
                    (
                        tr(&lang, "CursorAnchorCenter"),
                        is_center_anchor,
                        UiAction::SetCursorAnchor("CenterOnCursor"),
                    ),
                    (
                        tr(&lang, "CursorAnchorCustom"),
                        is_custom_anchor,
                        UiAction::SetCursorAnchor("CustomPosition"),
                    ),
                ],
                hover_in,
            );
            if is_custom_anchor {
                let box_r = RectF::new(ix, ly + 32.0, iw, 58.0);
                c.fill_rounded(box_r, 6.0, th.input_bg);
                c.stroke_rounded(box_r.inset(0.5), 5.5, 1.0, th.border);
                let saved_pos = s.cursor_custom_pos();
                let status_txt = match saved_pos {
                    Some((cx, cy)) => tr_fmt2(&lang, "CursorCustomPosSaved", cx, cy),
                    None => tr(&lang, "CursorCustomPosUnset").to_string(),
                };
                let dot_col = if saved_pos.is_some() {
                    Rgba::new(0x10, 0xB9, 0x81, 255)
                } else {
                    Rgba::new(0xF5, 0x9E, 0x0B, 255)
                };
                c.fill_circle(box_r.x + 12.0, box_r.y + 14.0, 3.0, dot_col);
                c.draw_text(
                    &status_txt,
                    RectF::new(box_r.x + 20.0, box_r.y + 5.0, (box_r.w - 28.0).max(40.0), 18.0),
                    FontRole::Ui105,
                    if saved_pos.is_some() { th.text_primary } else { th.text_secondary },
                    TextAlign::Left,
                    true,
                );
                let b_w = ((box_r.w - 22.0) * 0.5).max(40.0);
                let pick_r = RectF::new(box_r.x + 8.0, box_r.y + 27.0, b_w, 24.0);
                let now_r = RectF::new(pick_r.x + b_w + 6.0, box_r.y + 27.0, b_w, 24.0);
                let pick_lbl = if saved_pos.is_some() {
                    tr(&lang, "CursorCustomPosRepickBtn")
                } else {
                    tr(&lang, "CursorCustomPosPickBtn")
                };
                draw_pill_btn(
                    c, st, th, pick_r, pick_lbl, false, true, false,
                    hover_in.map(|(x, y)| pick_r.contains(x, y)).unwrap_or(false),
                    UiAction::StartPickCursorCustomPos,
                );
                draw_pill_btn(
                    c, st, th, now_r, tr(&lang, "CursorCustomPosUseNowBtn"), false, false, false,
                    hover_in.map(|(x, y)| now_r.contains(x, y)).unwrap_or(false),
                    UiAction::SaveCurrentAsCursorCustomPos,
                );
            }
            y += 52.0 + extra_h;
            need_sep = true;
        }
        if m_caret {
            if need_sep { group_sep(c, &mut y); }
            draw_band(c, y, 30.0);
            draw_toggle_row_with_tip(
                c,
                st,
                th,
                RectF::new(ix, y, iw, 30.0),
                tr(&lang, "PreferTextCaretCheck"),
                s.prefer_text_caret,
                None,
                hover_in,
                UiAction::TogglePreferTextCaret,
            );
            y += 30.0;
            need_sep = true;
        }
        if m_dock {
            if need_sep { group_sep(c, &mut y); }
            draw_band(c, y, 52.0);
            let ly = draw_field_label_with_tip(
                c, st, th, ix + 4.0, y, iw - 4.0, tr(&lang, "DockEdgeLabel"), None, hover_in,
            );
            let is_left = s.dock_edge.eq_ignore_ascii_case("Left");
            let is_top = s.dock_edge.eq_ignore_ascii_case("Top");
            let is_auto = s.dock_edge.eq_ignore_ascii_case("Auto");
            let is_right = !is_left && !is_top && !is_auto;
            draw_segmented(
                c,
                st,
                th,
                RectF::new(ix, ly, iw, 26.0),
                &[
                    (tr(&lang, "DockEdgeLeft"), is_left, UiAction::SetDockEdge("Left")),
                    (tr(&lang, "DockEdgeRight"), is_right, UiAction::SetDockEdge("Right")),
                    (tr(&lang, "DockEdgeTop"), is_top, UiAction::SetDockEdge("Top")),
                    (tr(&lang, "DockEdgeAuto"), is_auto, UiAction::SetDockEdge("Auto")),
                ],
                hover_in,
            );
            y += 52.0;
            need_sep = true;
        }
        if m_sb_edge_delay {
            if need_sep { group_sep(c, &mut y); }
            let delay_ms = s.effective_sidebar_edge_delay_ms() as i32;
            let delay_txt = if delay_ms == 0 {
                tr(&lang, "SidebarEdgeDelayInstant").to_string()
            } else {
                format!("{delay_ms} ms")
            };
            draw_band(c, y, 68.0);
            let _ = draw_slider_row_with_tip(
                c, st, th, RectF::new(ix, y, iw, 38.0), None,
                tr(&lang, "SidebarEdgeDelayLabel"), &delay_txt,
                (delay_ms as f32 / 2000.0).clamp(0.0, 1.0),
                Some("TipSidebarEdgeDelay"), hover_in, UiAction::SliderSidebarEdgeDelay,
            );
            draw_segmented(
                c, st, th, RectF::new(ix, y + 40.0, iw, 24.0),
                &[
                    ("100ms", delay_ms == 100, UiAction::SetSidebarEdgeDelay(100)),
                    ("300ms", delay_ms == 300, UiAction::SetSidebarEdgeDelay(300)),
                    ("500ms", delay_ms == 500, UiAction::SetSidebarEdgeDelay(500)),
                    ("1000ms", delay_ms == 1000, UiAction::SetSidebarEdgeDelay(1000)),
                ],
                hover_in,
            );
            y += 68.0;
            need_sep = true;
        }
        if m_sb_hide_delay {
            if need_sep { group_sep(c, &mut y); }
            let hide_ms = s.effective_sidebar_hide_delay_ms() as i32;
            let hide_txt = if hide_ms == 0 {
                tr(&lang, "SidebarEdgeDelayInstant").to_string()
            } else {
                format!("{hide_ms} ms")
            };
            let instant_lbl = if lang == "en-US" { "0ms" } else { "即时" };
            draw_band(c, y, 68.0);
            let _ = draw_slider_row_with_tip(
                c, st, th, RectF::new(ix, y, iw, 38.0), None,
                tr(&lang, "SidebarHideDelayLabel"), &hide_txt,
                (hide_ms as f32 / 2000.0).clamp(0.0, 1.0),
                Some("TipSidebarHideDelay"), hover_in, UiAction::SliderSidebarHideDelay,
            );
            draw_segmented(
                c, st, th, RectF::new(ix, y + 40.0, iw, 24.0),
                &[
                    (instant_lbl, hide_ms == 0, UiAction::SetSidebarHideDelay(0)),
                    ("150ms", hide_ms == 150, UiAction::SetSidebarHideDelay(150)),
                    ("350ms", hide_ms == 350, UiAction::SetSidebarHideDelay(350)),
                    ("800ms", hide_ms == 800, UiAction::SetSidebarHideDelay(800)),
                ],
                hover_in,
            );
            y += 68.0;
            need_sep = true;
        }
        if m_monitor {
            if need_sep { group_sep(c, &mut y); }
            draw_band(c, y, 52.0);
            let ly = draw_field_label_with_tip(
                c, st, th, ix + 4.0, y, iw - 4.0, tr(&lang, "MonitorStrategyLabel"), None, hover_in,
            );
            draw_segmented(
                c, st, th, RectF::new(ix, ly, iw, 26.0),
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
            y += 52.0;
            need_sep = true;
        }
        if m_sb_height {
            if need_sep { group_sep(c, &mut y); }
            let is_top_dock = s.is_sidebar_top_dock();
            let sb_h_pct = s.sidebar_height_percent.clamp(45, 100);
            let is_align_top = s.sidebar_vertical_align.eq_ignore_ascii_case("Top");
            let is_align_bottom = s.sidebar_vertical_align.eq_ignore_ascii_case("Bottom");
            let is_align_center = !is_align_top && !is_align_bottom;
            draw_band(c, y, 100.0);
            let _ = draw_slider_row_with_tip(
                c, st, th, RectF::new(ix, y, iw, 38.0), None,
                tr(&lang, if is_top_dock { "SidebarTopWidthLabel" } else { "SidebarHeightLabel" }),
                &format!("{sb_h_pct}%"),
                ((sb_h_pct - 45) as f32 / 55.0).clamp(0.0, 1.0),
                None, hover_in, UiAction::SliderSidebarHeight,
            );
            draw_segmented(
                c, st, th, RectF::new(ix, y + 40.0, iw, 24.0),
                &[
                    ("60%", sb_h_pct == 60, UiAction::SetSidebarHeight(60)),
                    ("75%", sb_h_pct == 75, UiAction::SetSidebarHeight(75)),
                    ("90%", sb_h_pct == 90, UiAction::SetSidebarHeight(90)),
                    ("100%", sb_h_pct == 100, UiAction::SetSidebarHeight(100)),
                ],
                hover_in,
            );
            draw_segmented(
                c, st, th, RectF::new(ix, y + 70.0, iw, 26.0),
                &[
                    (
                        tr(&lang, if is_top_dock { "SidebarAlignLeft" } else { "SidebarAlignTop" }),
                        is_align_top, UiAction::SetSidebarVerticalAlign("Top"),
                    ),
                    (tr(&lang, "SidebarAlignCenter"), is_align_center, UiAction::SetSidebarVerticalAlign("Center")),
                    (
                        tr(&lang, if is_top_dock { "SidebarAlignRight" } else { "SidebarAlignBottom" }),
                        is_align_bottom, UiAction::SetSidebarVerticalAlign("Bottom"),
                    ),
                ],
                hover_in,
            );
            y += 100.0;
            need_sep = true;
        }
        if m_reset_size {
            if need_sep { group_sep(c, &mut y); }
            draw_band(c, y, 34.0);
            let r = RectF::new(ix, y + 3.0, iw, 28.0);
            draw_pill_btn(
                c, st, th, r, tr(&lang, "BtnResetWindowSizes"), false, false, false,
                hover_in.map(|(x, y)| r.contains(x, y)).unwrap_or(false),
                UiAction::ResetWindowSizes,
            );
            y += 34.0;
        }
        group_close(c, &mut y);
    }

    let g_wake = m_hotkeys || m_double_tap || m_mouse_wake;
    if g_wake {
        matched_any = true;
        group_open(c, &mut y, tr(&lang, "SettingsGroupWake"));
        let mut need_sep = false;

        if m_hotkeys {
            let cur_hk = effective_binding(&s, HotkeyAction::ToggleWindow);
            let bound_cnt = count_bound_hotkeys(&s);
            let hk_btn_lbl = tr_fmt1(&lang, "HotkeysManageBtn", bound_cnt);
            draw_band(c, y, 96.0);
            draw_segmented(
                c, st, th, RectF::new(ix, y + 2.0, iw, 26.0),
                &[
                    ("Alt+V", cur_hk.eq_ignore_ascii_case("Alt+V"), UiAction::SetMainHotkey("Alt", "V")),
                    (
                        "Ctrl+Shift+V",
                        cur_hk.eq_ignore_ascii_case("Ctrl+Shift+V") || cur_hk.eq_ignore_ascii_case("Control+Shift+V"),
                        UiAction::SetMainHotkey("Ctrl+Shift", "V"),
                    ),
                    ("Alt+Q", cur_hk.eq_ignore_ascii_case("Alt+Q"), UiAction::SetMainHotkey("Alt", "Q")),
                ],
                hover_in,
            );
            let hk_btn_r = RectF::new(ix, y + 34.0, iw, 28.0);
            draw_pill_btn(
                c, st, th, hk_btn_r, &hk_btn_lbl, true, false, false,
                hover_in.map(|(x, y)| hk_btn_r.contains(x, y)).unwrap_or(false),
                UiAction::OpenHotkeysView,
            );
            let can_takeover = matches!(
                st.capabilities.display_server,
                copybox_platform::capabilities::DisplayServerKind::Windows
                    | copybox_platform::capabilities::DisplayServerKind::X11
            );
            if can_takeover {
                let is_win = st.capabilities.display_server
                    == copybox_platform::capabilities::DisplayServerKind::Windows;
                draw_toggle_row_with_tip(
                    c, st, th, RectF::new(ix, y + 66.0, iw, 30.0),
                    tr(&lang, if is_win { "TakeoverWinVCheck" } else { "TakeoverSuperVCheck" }),
                    s.takeover_win_v,
                    Some(if is_win { "TakeoverWinVHint" } else { "TakeoverSuperVHint" }),
                    hover_in, UiAction::ToggleTakeoverWinV,
                );
                y += 96.0;
            } else {
                y += 66.0;
            }
            need_sep = true;
        }
        if m_double_tap {
            if need_sep { group_sep(c, &mut y); }
            let dt_mode = s.effective_double_tap_wake_mode();
            let extra_h = if dt_mode.is_enabled() {
                if dt_mode == DoubleTapWakeMode::DoubleV { 62.0 } else { 32.0 }
            } else {
                0.0
            };
            draw_band(c, y, 52.0 + extra_h);
            let ly = draw_field_label_with_tip(
                c, st, th, ix + 4.0, y, iw - 4.0, tr(&lang, "DoubleTapWakeTitle"),
                Some("TipDoubleTapWake"), hover_in,
            );
            draw_segmented(
                c, st, th, RectF::new(ix, ly, iw, 26.0),
                &[
                    (tr(&lang, "DoubleTapOff"), dt_mode == DoubleTapWakeMode::Off, UiAction::SetDoubleTapWakeMode(DoubleTapWakeMode::Off)),
                    (tr(&lang, "DoubleTapV"), dt_mode == DoubleTapWakeMode::DoubleV, UiAction::SetDoubleTapWakeMode(DoubleTapWakeMode::DoubleV)),
                    (tr(&lang, "DoubleTapCtrl"), dt_mode == DoubleTapWakeMode::DoubleCtrl, UiAction::SetDoubleTapWakeMode(DoubleTapWakeMode::DoubleCtrl)),
                    (tr(&lang, "DoubleTapAlt"), dt_mode == DoubleTapWakeMode::DoubleAlt, UiAction::SetDoubleTapWakeMode(DoubleTapWakeMode::DoubleAlt)),
                ],
                hover_in,
            );
            if dt_mode.is_enabled() {
                let iv = s.effective_double_tap_interval_ms();
                let is_fast = iv <= 250;
                let is_relaxed = iv >= 360;
                let is_normal = !is_fast && !is_relaxed;
                draw_segmented(
                    c, st, th, RectF::new(ix, ly + 32.0, iw, 26.0),
                    &[
                        (tr(&lang, "DoubleTapSpeedFast"), is_fast, UiAction::SetDoubleTapIntervalMs(220)),
                        (tr(&lang, "DoubleTapSpeedNormal"), is_normal, UiAction::SetDoubleTapIntervalMs(300)),
                        (tr(&lang, "DoubleTapSpeedRelaxed"), is_relaxed, UiAction::SetDoubleTapIntervalMs(420)),
                    ],
                    hover_in,
                );
                if dt_mode == DoubleTapWakeMode::DoubleV {
                    draw_toggle_row_with_tip(
                        c, st, th, RectF::new(ix, ly + 62.0, iw, 30.0),
                        tr(&lang, "VvAutoEraseCheck"), s.vv_auto_erase_char,
                        None, hover_in, UiAction::ToggleVvAutoEraseChar,
                    );
                }
            }
            y += 52.0 + extra_h;
            need_sep = true;
        }
        if m_mouse_wake {
            if need_sep { group_sep(c, &mut y); }
            let mw_mode = s.effective_mouse_wake_mode();
            let extra_h = if mw_mode.is_hold_mode() { 32.0 } else { 0.0 };
            draw_band(c, y, 82.0 + extra_h);
            let ly = draw_field_label_with_tip(
                c, st, th, ix + 4.0, y, iw - 4.0, tr(&lang, "MouseWakeTitle"),
                Some("TipMouseWake"), hover_in,
            );
            draw_segmented(
                c, st, th, RectF::new(ix, ly, iw, 26.0),
                &[
                    (tr(&lang, "MouseWakeOff"), mw_mode == MouseWakeMode::Off, UiAction::SetMouseWakeMode(MouseWakeMode::Off)),
                    (tr(&lang, "MouseWakeMiddleHold"), mw_mode == MouseWakeMode::MiddleHold, UiAction::SetMouseWakeMode(MouseWakeMode::MiddleHold)),
                    (tr(&lang, "MouseWakeMiddleDouble"), mw_mode == MouseWakeMode::MiddleDouble, UiAction::SetMouseWakeMode(MouseWakeMode::MiddleDouble)),
                ],
                hover_in,
            );
            draw_segmented(
                c, st, th, RectF::new(ix, ly + 30.0, iw, 26.0),
                &[
                    (tr(&lang, "MouseWakeX1Hold"), mw_mode == MouseWakeMode::XButton1Hold, UiAction::SetMouseWakeMode(MouseWakeMode::XButton1Hold)),
                    (tr(&lang, "MouseWakeX2Hold"), mw_mode == MouseWakeMode::XButton2Hold, UiAction::SetMouseWakeMode(MouseWakeMode::XButton2Hold)),
                ],
                hover_in,
            );
            if mw_mode.is_hold_mode() {
                let hold_ms = s.effective_mouse_wake_hold_ms();
                let is_fast = hold_ms <= 280;
                let is_steady = hold_ms >= 440;
                let is_normal = !is_fast && !is_steady;
                draw_segmented(
                    c, st, th, RectF::new(ix, ly + 62.0, iw, 26.0),
                    &[
                        (tr(&lang, "MouseWakeHoldFast"), is_fast, UiAction::SetMouseWakeHoldMs(250)),
                        (tr(&lang, "MouseWakeHoldNormal"), is_normal, UiAction::SetMouseWakeHoldMs(350)),
                        (tr(&lang, "MouseWakeHoldSteady"), is_steady, UiAction::SetMouseWakeHoldMs(500)),
                    ],
                    hover_in,
                );
            }
            y += 82.0 + extra_h;
        }
        group_close(c, &mut y);
    }

    let g_behavior = m_hover_preview
        || m_compact_list
        || m_card_source
        || m_hide_pinned
        || m_show_actions
        || m_auto_focus
        || m_reset_view
        || m_link_search;
    if g_behavior {
        matched_any = true;
        group_open(c, &mut y, tr(&lang, "SettingsGroupBehavior"));
        let mut need_sep = false;

        if m_hover_preview {
            draw_band(c, y, 30.0);
            draw_toggle_row_with_tip(
                c, st, th, RectF::new(ix, y, iw, 30.0),
                tr(&lang, "ChkHoverPreview"), s.enable_hover_preview,
                None, hover_in, UiAction::ToggleHoverPreview,
            );
            y += 30.0;
            need_sep = true;
        }
        if m_compact_list {
            if need_sep { group_sep(c, &mut y); }
            let cur_density = s.effective_card_density();
            draw_band(c, y, 52.0);
            let ly = draw_field_label_with_tip(
                c, st, th, ix + 4.0, y, iw - 4.0, tr(&lang, "CardDensityTitle"),
                Some("TipCardDensity"), hover_in,
            );
            draw_segmented(
                c, st, th, RectF::new(ix, ly, iw, 26.0),
                &[
                    (tr(&lang, "CardDensityComfortable"), cur_density == "Comfortable", UiAction::SetCardDensity("Comfortable")),
                    (tr(&lang, "CardDensityCompact"), cur_density == "Compact", UiAction::SetCardDensity("Compact")),
                    (tr(&lang, "CardDensitySingleLine"), cur_density == "SingleLine", UiAction::SetCardDensity("SingleLine")),
                ],
                hover_in,
            );
            y += 52.0;
            need_sep = true;
        }
        if m_card_source {
            if need_sep { group_sep(c, &mut y); }
            let is_icon_src = s.is_card_source_icon_mode();
            draw_band(c, y, 52.0);
            let ly = draw_field_label_with_tip(
                c, st, th, ix + 4.0, y, iw - 4.0, tr(&lang, "CardSourceDisplayTitle"),
                Some("TipCardSourceDisplay"), hover_in,
            );
            draw_segmented(
                c, st, th, RectF::new(ix, ly, iw, 26.0),
                &[
                    (tr(&lang, "CardSourceDisplayText"), !is_icon_src, UiAction::SetCardSourceDisplayMode("Text")),
                    (tr(&lang, "CardSourceDisplayIcon"), is_icon_src, UiAction::SetCardSourceDisplayMode("Icon")),
                ],
                hover_in,
            );
            y += 52.0;
            need_sep = true;
        }
        if m_hide_pinned {
            if need_sep { group_sep(c, &mut y); }
            draw_band(c, y, 30.0);
            draw_toggle_row_with_tip(
                c, st, th, RectF::new(ix, y, iw, 30.0),
                tr(&lang, "HidePinnedInListCheck"), s.hide_pinned_in_clipboard_list,
                Some("HidePinnedInListHint"), hover_in, UiAction::ToggleHidePinnedInList,
            );
            y += 30.0;
            need_sep = true;
        }
        if m_show_actions {
            if need_sep { group_sep(c, &mut y); }
            draw_band(c, y, 30.0);
            draw_toggle_row_with_tip(
                c, st, th, RectF::new(ix, y, iw, 30.0),
                tr(&lang, "ShowActionsModuleCheck"), s.enable_legacy_system_actions,
                Some("ShowActionsModuleHint"), hover_in, UiAction::ToggleShowActionsModule,
            );
            y += 30.0;
            need_sep = true;
        }
        if m_auto_focus {
            if need_sep { group_sep(c, &mut y); }
            draw_band(c, y, 30.0);
            draw_toggle_row_with_tip(
                c, st, th, RectF::new(ix, y, iw, 30.0),
                tr(&lang, "AutoFocusSearchCheck"), s.auto_focus_search_on_open,
                None, hover_in, UiAction::ToggleAutoFocusSearch,
            );
            y += 30.0;
            need_sep = true;
        }
        if m_reset_view {
            if need_sep { group_sep(c, &mut y); }
            draw_band(c, y, 30.0);
            draw_toggle_row_with_tip(
                c, st, th, RectF::new(ix, y, iw, 30.0),
                tr(&lang, "ResetViewOnShowCheck"), s.reset_view_on_show,
                Some("ResetViewOnShowHint"), hover_in, UiAction::ToggleResetViewOnShow,
            );
            y += 30.0;
            need_sep = true;
        }
        if m_link_search {
            if need_sep { group_sep(c, &mut y); }
            draw_band(c, y, 30.0);
            draw_toggle_row_with_tip(
                c, st, th, RectF::new(ix, y, iw, 30.0),
                tr(&lang, "LinkSearchTitle"), s.link_clipboard_and_snippets_search,
                Some("LinkSearchHint"), hover_in, UiAction::ToggleLinkClipboardSnippetsSearch,
            );
            y += 30.0;
        }
        group_close(c, &mut y);
    }

    if m_toolbar_custom {
        matched_any = true;
        y = draw_customizable_list_section(
            c,
            st,
            th,
            gx,
            y,
            gw,
            tr(&lang, "ToolbarCustomizeTitle"),
            Some("ToolbarCustomizeHint"),
            tr(&lang, "BtnResetDefault"),
            &s.search_toolbar_buttons,
            ALL_SEARCH_TOOLBAR_BUTTONS,
            |id| toolbar_button_label(&lang, id).to_string(),
            UiAction::ToggleSearchToolbarButton,
            UiAction::MoveSearchToolbarButton,
            UiAction::ResetSearchToolbarButtons,
            hover_in,
        );
        y += 8.0;
    }

    if m_cat_custom {
        matched_any = true;
        y = draw_customizable_categories_section(c, st, th, &lang, gx, y, gw, hover_in);
        y += 8.0;
    }

    let g_startup = m_lang || m_startup;
    if g_startup {
        matched_any = true;
        group_open(c, &mut y, tr(&lang, "SettingsGroupStartup"));
        let mut need_sep = false;

        if m_lang {
            draw_band(c, y, 34.0);
            draw_segmented(
                c, st, th, RectF::new(ix, y + 3.0, iw, 28.0),
                &[
                    (tr(&lang, "LangZh"), s.language != "en-US", UiAction::SetLanguage("zh-CN")),
                    (tr(&lang, "LangEn"), s.language == "en-US", UiAction::SetLanguage("en-US")),
                ],
                hover_in,
            );
            y += 34.0;
            need_sep = true;
        }
        if m_startup {
            if need_sep { group_sep(c, &mut y); }
            let is_win_startup = st.capabilities.display_server
                == copybox_platform::capabilities::DisplayServerKind::Windows;
            let diag_health = st.startup_diag.health;
            let show_diag = s.start_with_windows || diag_health != StartupHealth::Disabled;
            let (status_key, is_warn) = match diag_health {
                StartupHealth::TaskSchedulerOk { highest_available: true } => ("StartupStatusTaskAdmin", false),
                StartupHealth::TaskSchedulerOk { highest_available: false } => ("StartupStatusTaskUser", false),
                StartupHealth::RegistryRunOk => ("StartupStatusRegistry", false),
                StartupHealth::BlockedByStartupApproved => ("StartupStatusBlockedApproved", true),
                StartupHealth::BlockedByRunAsAdmin => ("StartupStatusBlockedRunAsAdmin", true),
                StartupHealth::PathMismatchOrTaskDisabled => ("StartupStatusPathMismatch", true),
                StartupHealth::NotRegistered | StartupHealth::Disabled => ("StartupStatusNotRegistered", true),
            };
            let status_txt = tr(&lang, status_key);
            let status_h = if show_diag {
                (c.gfx.measure_text_height(status_txt, FontRole::Ui10, iw.max(60.0)) + 2.0)
                    .clamp(16.0, 52.0)
            } else {
                0.0
            };
            let startup_btn: Option<(&'static str, UiAction, bool)> = if is_win_startup {
                Some(match diag_health {
                    StartupHealth::BlockedByRunAsAdmin | StartupHealth::NotRegistered | StartupHealth::Disabled => {
                        ("BtnStartupUseTaskScheduler", UiAction::SwitchStartupToTaskScheduler, true)
                    }
                    StartupHealth::BlockedByStartupApproved | StartupHealth::PathMismatchOrTaskDisabled => {
                        ("BtnStartupRepairNow", UiAction::RepairStartupNow, true)
                    }
                    StartupHealth::RegistryRunOk => {
                        ("BtnStartupUseTaskScheduler", UiAction::SwitchStartupToTaskScheduler, false)
                    }
                    StartupHealth::TaskSchedulerOk { .. } => {
                        ("BtnStartupUseRegistry", UiAction::SwitchStartupToRegistry, false)
                    }
                })
            } else {
                match diag_health {
                    StartupHealth::PathMismatchOrTaskDisabled
                    | StartupHealth::NotRegistered
                    | StartupHealth::BlockedByStartupApproved => {
                        Some(("BtnStartupRepairNow", UiAction::RepairStartupNow, true))
                    }
                    _ => None,
                }
            };
            let extra_btn_h = if startup_btn.is_some() { 36.0 } else { 8.0 };
            let band_h = if show_diag { 30.0 + status_h + extra_btn_h } else { 30.0 };
            draw_band(c, y, band_h);
            draw_toggle_row_with_tip(
                c, st, th, RectF::new(ix, y, iw, 30.0),
                tr(&lang, "StartWithWindows"),
                s.start_with_windows,
                None, hover_in, UiAction::ToggleStartWithWindows,
            );
            if show_diag {
                let status_color = if is_warn {
                    if th.spec.is_light { Rgba::new(180, 83, 9, 255) } else { Rgba::new(251, 191, 36, 255) }
                } else if th.spec.is_light {
                    Rgba::new(22, 163, 74, 255)
                } else {
                    Rgba::new(74, 222, 128, 255)
                };
                c.draw_text_wrapped(
                    status_txt,
                    RectF::new(ix + 4.0, y + 30.0, (iw - 8.0).max(40.0), status_h),
                    FontRole::Ui10,
                    status_color,
                    TextAlign::Left,
                    false,
                );
                if let Some((btn_key, btn_action, btn_primary)) = startup_btn {
                    let btn_r = RectF::new(ix, y + 30.0 + status_h + 6.0, iw, 26.0);
                    draw_pill_btn(
                        c, st, th, btn_r, tr(&lang, btn_key), false, btn_primary, false,
                        hover_in.map(|(x, y)| btn_r.contains(x, y)).unwrap_or(false),
                        btn_action,
                    );
                }
            }
            y += band_h;
        }
        group_close(c, &mut y);
    }

    // =========================================================================
    // TAB 1 — Appearance (Theme & Opacity / Font & Scaling / Sound & Motion)
    // =========================================================================
    let g_theme = m_theme || m_opacity || m_backdrop;
    if g_theme {
        matched_any = true;
        group_open(c, &mut y, tr(&lang, "SettingsGroupTheme"));
        let mut need_sep = false;

        if m_theme {
            let row1: [(&'static str, &str); 3] = [
                ("System", tr(&lang, "ThemeSystemShort")),
                ("Dark", tr(&lang, "ThemeDarkShort")),
                ("Light", tr(&lang, "ThemeLightShort")),
            ];
            let row2: [(&'static str, &str); 4] = [
                ("Aurora", tr(&lang, "ThemeAuroraShort")),
                ("Sunset", tr(&lang, "ThemeSunsetShort")),
                ("Ocean", tr(&lang, "ThemeOceanShort")),
                ("Custom", tr(&lang, "ThemeCustomShort")),
            ];
            draw_band(c, y, 64.0);
            let t_gap = 6.0;
            let w1 = (iw - t_gap * 2.0) / 3.0;
            for (i, (id, lbl)) in row1.into_iter().enumerate() {
                let r = RectF::new(ix + i as f32 * (w1 + t_gap), y + 2.0, w1, 27.0);
                let active = s.theme_mode.eq_ignore_ascii_case(id);
                let hov = hover_in.map(|(x, y)| r.contains(x, y)).unwrap_or(false);
                draw_pill_btn(c, st, th, r, lbl, active, false, false, hov, UiAction::SetTheme(id));
            }
            let w2 = (iw - t_gap * 3.0) / 4.0;
            for (i, (id, lbl)) in row2.into_iter().enumerate() {
                let r = RectF::new(ix + i as f32 * (w2 + t_gap), y + 34.0, w2, 27.0);
                let active = s.theme_mode.eq_ignore_ascii_case(id);
                let hov = hover_in.map(|(x, y)| r.contains(x, y)).unwrap_or(false);
                let act = if id == "Custom" {
                    UiAction::BrowseWallpaper
                } else {
                    UiAction::SetTheme(id)
                };
                draw_pill_btn(c, st, th, r, lbl, active, false, false, hov, act);
            }
            y += 64.0;
            need_sep = true;
        }
        if m_opacity {
            if need_sep { group_sep(c, &mut y); }
            let op_norm = copybox_core::theme::normalize_window_opacity(s.window_opacity);
            let transp_pct = ((1.0 - op_norm) * 100.0).round().clamp(0.0, 100.0) as i32;
            let op_txt = if transp_pct == 0 {
                tr(&lang, "OpacityOpaqueLabel").to_string()
            } else if transp_pct == 100 {
                tr(&lang, "OpacityTransparentLabel").to_string()
            } else {
                format!("{transp_pct}%")
            };
            draw_band(c, y, 40.0);
            let _ = draw_slider_row_with_tip(
                c, st, th, RectF::new(ix, y, iw, 38.0), None,
                tr(&lang, "OpacityLabel"), &op_txt,
                (transp_pct as f32 / 100.0).clamp(0.0, 1.0),
                None, hover_in, UiAction::SliderOpacity,
            );
            y += 40.0;
            need_sep = true;
        }
        if m_backdrop {
            if need_sep { group_sep(c, &mut y); }
            draw_band(c, y, 34.0);
            draw_segmented(
                c, st, th, RectF::new(ix, y + 3.0, iw, 28.0),
                &[
                    (
                        tr(&lang, "BackdropDefault"),
                        !s.backdrop_material.eq_ignore_ascii_case("Mica")
                            && !s.backdrop_material.eq_ignore_ascii_case("Acrylic"),
                        UiAction::SetBackdrop("Default"),
                    ),
                    (tr(&lang, "BackdropMica"), s.backdrop_material.eq_ignore_ascii_case("Mica"), UiAction::SetBackdrop("Mica")),
                    (tr(&lang, "BackdropAcrylic"), s.backdrop_material.eq_ignore_ascii_case("Acrylic"), UiAction::SetBackdrop("Acrylic")),
                ],
                hover_in,
            );
            y += 34.0;
        }
        group_close(c, &mut y);
    }

    let g_typo = m_font_family || m_font;
    if g_typo {
        matched_any = true;
        group_open(c, &mut y, tr(&lang, "SettingsGroupTypography"));
        let mut need_sep = false;

        if m_font_family {
            let cur_cf = s.custom_font_family.trim().to_string();
            let cur_ff = s.fallback_font_family.trim().to_string();
            let cf_state = st.custom_font_input.clone();
            let ff_state = st.fallback_font_input.clone();
            let def_lbl = tr(&lang, "FontSystemDefault");
            let is_linux_ui = st.capabilities.display_server
                != copybox_platform::capabilities::DisplayServerKind::Windows;

            draw_band(c, y, 82.0);
            let ly = draw_field_label_with_tip(
                c, st, th, ix + 4.0, y, iw - 4.0,
                tr(&lang, "FontFamilyLabel"), Some("FontFamilyTip"), hover_in,
            );
            if is_linux_ui {
                draw_segmented(
                    c, st, th, RectF::new(ix, ly, iw, 24.0),
                    &[
                        (def_lbl, cur_cf.is_empty(), UiAction::SetCustomFontFamily("")),
                        ("Noto Sans", cur_cf.eq_ignore_ascii_case("Noto Sans CJK SC"), UiAction::SetCustomFontFamily("Noto Sans CJK SC")),
                        ("WenQuanYi", cur_cf.eq_ignore_ascii_case("WenQuanYi Micro Hei"), UiAction::SetCustomFontFamily("WenQuanYi Micro Hei")),
                        ("DejaVu", cur_cf.eq_ignore_ascii_case("DejaVu Sans"), UiAction::SetCustomFontFamily("DejaVu Sans")),
                    ],
                    hover_in,
                );
            } else {
                let yahei_lbl = if lang == "en-US" { "YaHei" } else { "微软雅黑" };
                let deng_lbl = if lang == "en-US" { "DengXian" } else { "等线" };
                draw_segmented(
                    c, st, th, RectF::new(ix, ly, iw, 24.0),
                    &[
                        (def_lbl, cur_cf.is_empty(), UiAction::SetCustomFontFamily("")),
                        (yahei_lbl, cur_cf.eq_ignore_ascii_case("Microsoft YaHei UI"), UiAction::SetCustomFontFamily("Microsoft YaHei UI")),
                        ("Segoe UI", cur_cf.eq_ignore_ascii_case("Segoe UI"), UiAction::SetCustomFontFamily("Segoe UI")),
                        (deng_lbl, cur_cf.eq_ignore_ascii_case("DengXian"), UiAction::SetCustomFontFamily("DengXian")),
                    ],
                    hover_in,
                );
            }
            draw_text_input(
                c, st, th, RectF::new(ix, ly + 29.0, iw, 28.0),
                FocusedField::CustomFontFamily, &cf_state,
                tr(&lang, "FontFamilyPlaceholder"), None, false,
            );
            y += 82.0;

            group_sep(c, &mut y);

            draw_band(c, y, 82.0);
            let ly2 = draw_field_label_with_tip(
                c, st, th, ix + 4.0, y, iw - 4.0,
                tr(&lang, "FallbackFontLabel"), Some("FallbackFontTip"), hover_in,
            );
            if is_linux_ui {
                draw_segmented(
                    c, st, th, RectF::new(ix, ly2, iw, 24.0),
                    &[
                        (def_lbl, cur_ff.is_empty(), UiAction::SetFallbackFontFamily("")),
                        ("Noto CJK", cur_ff.eq_ignore_ascii_case("Noto Sans CJK SC"), UiAction::SetFallbackFontFamily("Noto Sans CJK SC")),
                        ("Emoji", cur_ff.eq_ignore_ascii_case("Noto Color Emoji"), UiAction::SetFallbackFontFamily("Noto Color Emoji")),
                        ("DejaVu", cur_ff.eq_ignore_ascii_case("DejaVu Sans"), UiAction::SetFallbackFontFamily("DejaVu Sans")),
                    ],
                    hover_in,
                );
            } else {
                let yahei_lbl = if lang == "en-US" { "YaHei" } else { "微软雅黑" };
                let simhei_lbl = if lang == "en-US" { "SimHei" } else { "黑体" };
                draw_segmented(
                    c, st, th, RectF::new(ix, ly2, iw, 24.0),
                    &[
                        (def_lbl, cur_ff.is_empty(), UiAction::SetFallbackFontFamily("")),
                        (yahei_lbl, cur_ff.eq_ignore_ascii_case("Microsoft YaHei UI"), UiAction::SetFallbackFontFamily("Microsoft YaHei UI")),
                        (simhei_lbl, cur_ff.eq_ignore_ascii_case("SimHei"), UiAction::SetFallbackFontFamily("SimHei")),
                        ("Symbol", cur_ff.eq_ignore_ascii_case("Segoe UI Symbol"), UiAction::SetFallbackFontFamily("Segoe UI Symbol")),
                    ],
                    hover_in,
                );
            }
            draw_text_input(
                c, st, th, RectF::new(ix, ly2 + 29.0, iw, 28.0),
                FocusedField::FallbackFontFamily, &ff_state,
                tr(&lang, "FallbackFontPlaceholder"), None, false,
            );
            y += 82.0;
            need_sep = true;
        }
        if m_font {
            if need_sep { group_sep(c, &mut y); }
            use copybox_core::models::UiScaleMode;
            let font_pct = s.font_size_percent.clamp(85, 140);
            let scale_mode = s.effective_scale_mode();
            let scale_lbl = match scale_mode {
                UiScaleMode::UiAndText => tr(&lang, "UiFontScaleLabel"),
                UiScaleMode::UiOnly => tr(&lang, "UiOnlyScaleLabel"),
                UiScaleMode::TextOnly => tr(&lang, "FontSizeTextOnlyLabel"),
            };
            draw_band(c, y, 150.0);
            let _ = draw_slider_row_with_tip(
                c, st, th, RectF::new(ix, y, iw, 38.0), None,
                scale_lbl, &format!("{font_pct}%"),
                ((font_pct - 85) as f32 / 55.0).clamp(0.0, 1.0),
                None, hover_in, UiAction::SliderFontSize,
            );
            draw_segmented(
                c, st, th, RectF::new(ix, y + 40.0, iw, 24.0),
                &[
                    (tr(&lang, "FontSizeSmall"), font_pct == 90, UiAction::SetFontSizePercent(90)),
                    (tr(&lang, "FontSizeNormal"), font_pct == 100, UiAction::SetFontSizePercent(100)),
                    (tr(&lang, "FontSizeLarge"), font_pct == 115, UiAction::SetFontSizePercent(115)),
                    (tr(&lang, "FontSizeXLarge"), font_pct == 130, UiAction::SetFontSizePercent(130)),
                ],
                hover_in,
            );
            draw_segmented(
                c, st, th, RectF::new(ix, y + 69.0, iw, 24.0),
                &[
                    (tr(&lang, "ScaleModeUiAndText"), scale_mode == UiScaleMode::UiAndText, UiAction::SetUiScaleMode(UiScaleMode::UiAndText)),
                    (tr(&lang, "ScaleModeUiOnly"), scale_mode == UiScaleMode::UiOnly, UiAction::SetUiScaleMode(UiScaleMode::UiOnly)),
                    (tr(&lang, "ScaleModeTextOnly"), scale_mode == UiScaleMode::TextOnly, UiAction::SetUiScaleMode(UiScaleMode::TextOnly)),
                ],
                hover_in,
            );
            let rly = draw_field_label_with_tip(
                c, st, th, ix + 4.0, y + 100.0, iw - 4.0,
                tr(&lang, "ResizeUiBehaviorLabel"), Some("TipResizeUiBehavior"), hover_in,
            );
            draw_segmented(
                c, st, th, RectF::new(ix, rly, iw, 24.0),
                &[
                    (tr(&lang, "ResizeKeepUiFixed"), !s.resize_scales_ui, UiAction::SetResizeScalesUi(false)),
                    (tr(&lang, "ResizeScaleUi"), s.resize_scales_ui, UiAction::SetResizeScalesUi(true)),
                ],
                hover_in,
            );
            y += 150.0;
        }
        group_close(c, &mut y);
    }

    let g_effects = m_sound || m_copy_sound || m_anim;
    if g_effects {
        matched_any = true;
        group_open(c, &mut y, tr(&lang, "SettingsGroupEffects"));
        let mut need_sep = false;
        if m_sound {
            draw_band(c, y, 30.0);
            draw_toggle_row_with_tip(
                c, st, th, RectF::new(ix, y, iw, 30.0),
                tr(&lang, "ChkSoundEffects"), s.enable_sound_effects,
                None, hover_in, UiAction::ToggleSoundEffects,
            );
            y += 30.0;
            need_sep = true;
        }
        if m_copy_sound {
            if need_sep { group_sep(c, &mut y); }
            draw_band(c, y, 30.0);
            draw_toggle_row_with_tip(
                c, st, th, RectF::new(ix, y, iw, 30.0),
                tr(&lang, "ChkCopyCaptureSound"), s.copy_capture_sound,
                None, hover_in, UiAction::ToggleCopyCaptureSound,
            );
            y += 30.0;
            need_sep = true;
        }
        if m_anim {
            if need_sep { group_sep(c, &mut y); }
            draw_band(c, y, 30.0);
            draw_toggle_row_with_tip(
                c, st, th, RectF::new(ix, y, iw, 30.0),
                tr(&lang, "WindowAnimationsCheck"), s.enable_window_animations,
                None, hover_in, UiAction::ToggleWindowAnimations,
            );
            y += 30.0;
        }
        group_close(c, &mut y);
    }

    // =========================================================================
    // TAB 2 — Privacy & Focus
    // =========================================================================
    let g_privacy = m_fs_dnd || m_manual_dnd || m_auto_mask || m_ignore_pwd || m_blacklist;
    if g_privacy {
        matched_any = true;
        group_open(c, &mut y, tr(&lang, "SettingsGroupDnd"));
        let mut need_sep = false;
        if m_fs_dnd {
            draw_band(c, y, 30.0);
            draw_toggle_row_with_tip(
                c, st, th, RectF::new(ix, y, iw, 30.0),
                tr(&lang, "ChkFullscreenDnd"), s.enable_fullscreen_dnd,
                None, hover_in, UiAction::ToggleFullscreenDnd,
            );
            y += 30.0;
            need_sep = true;
        }
        if m_manual_dnd {
            if need_sep { group_sep(c, &mut y); }
            draw_band(c, y, 30.0);
            draw_toggle_row_with_tip(
                c, st, th, RectF::new(ix, y, iw, 30.0),
                tr(&lang, "ChkManualDnd"), s.is_manual_dnd_mode,
                None, hover_in, UiAction::ToggleManualDnd,
            );
            y += 30.0;
            need_sep = true;
        }
        if m_auto_mask {
            if need_sep { group_sep(c, &mut y); }
            draw_band(c, y, 30.0);
            draw_toggle_row_with_tip(
                c, st, th, RectF::new(ix, y, iw, 30.0),
                tr(&lang, "ChkAutoMaskSensitive"), s.auto_mask_sensitive_data,
                Some("TipAutoMaskSensitive"), hover_in, UiAction::ToggleAutoMask,
            );
            y += 30.0;
            need_sep = true;
        }
        if m_ignore_pwd {
            if need_sep { group_sep(c, &mut y); }
            draw_band(c, y, 30.0);
            draw_toggle_row_with_tip(
                c, st, th, RectF::new(ix, y, iw, 30.0),
                tr(&lang, "ChkIgnorePasswordManagers"), s.ignore_password_managers,
                Some("TipIgnorePasswordManagers"), hover_in, UiAction::ToggleIgnorePwdManagers,
            );
            y += 30.0;
            need_sep = true;
        }
        if m_blacklist {
            if need_sep { group_sep(c, &mut y); }
            let bl_state = st.blacklist_input.clone();
            draw_band(c, y, 56.0);
            let ly = draw_field_label_with_tip(
                c, st, th, ix + 4.0, y, iw - 4.0,
                tr(&lang, "PrivacyBlacklistLabel"), Some("TipBlacklist"), hover_in,
            );
            draw_text_input(
                c, st, th, RectF::new(ix, ly, iw, 28.0),
                FocusedField::Blacklist, &bl_state,
                "keepass, 1password", None, false,
            );
            y += 56.0;
        }
        group_close(c, &mut y);
    }

    // =========================================================================
    // TAB 3 — Smart Rules & Text Expander
    // =========================================================================
    if m_text_expander {
        matched_any = true;
        group_open(c, &mut y, tr(&lang, "SettingsGroupExpander"));
        let cur_pref = if s.text_expander_prefix.trim().is_empty() {
            ";;"
        } else {
            s.text_expander_prefix.trim()
        };
        let pref_input_state = st.expander_prefix_input.clone();
        let stack_pref = iw < 250.0;
        let band_h = if stack_pref { 114.0 } else { 84.0 };
        draw_band(c, y, band_h);
        draw_toggle_row_with_tip(
            c, st, th, RectF::new(ix, y, iw, 30.0),
            tr(&lang, "TextExpanderCheck"), s.enable_text_expander,
            Some("TextExpanderHint"), hover_in, UiAction::ToggleTextExpander,
        );
        let ly = draw_field_label_with_tip(
            c, st, th, ix + 4.0, y + 32.0, iw - 4.0,
            tr(&lang, "TextExpanderPrefixTitle"), None, hover_in,
        );
        if !stack_pref {
            let seg_w = (iw * 0.50).clamp(132.0, 168.0);
            let gap = 6.0;
            let inp_w = (iw - seg_w - gap).max(70.0);
            draw_segmented(
                c, st, th, RectF::new(ix, ly, seg_w, 26.0),
                &[
                    (";;", cur_pref == ";;", UiAction::SetTextExpanderPrefix(";;")),
                    ("//", cur_pref == "//", UiAction::SetTextExpanderPrefix("//")),
                    ("::", cur_pref == "::", UiAction::SetTextExpanderPrefix("::")),
                    (",,", cur_pref == ",,", UiAction::SetTextExpanderPrefix(",,")),
                ],
                hover_in,
            );
            draw_text_input(
                c, st, th, RectF::new(ix + seg_w + gap, ly, inp_w, 26.0),
                FocusedField::ExpanderPrefix, &pref_input_state,
                tr(&lang, "ExpanderPrefixCustomPlaceholder"), None, false,
            );
        } else {
            draw_segmented(
                c, st, th, RectF::new(ix, ly, iw, 26.0),
                &[
                    (";;", cur_pref == ";;", UiAction::SetTextExpanderPrefix(";;")),
                    ("//", cur_pref == "//", UiAction::SetTextExpanderPrefix("//")),
                    ("::", cur_pref == "::", UiAction::SetTextExpanderPrefix("::")),
                    (",,", cur_pref == ",,", UiAction::SetTextExpanderPrefix(",,")),
                ],
                hover_in,
            );
            draw_text_input(
                c, st, th, RectF::new(ix, ly + 31.0, iw, 26.0),
                FocusedField::ExpanderPrefix, &pref_input_state,
                tr(&lang, "ExpanderPrefixCustomPlaceholder"), None, false,
            );
        }
        y += band_h;
        group_close(c, &mut y);
    }

    let g_autoclean = m_auto_clean_url || m_auto_merge_pdf || m_auto_tag_app || m_sensitive_burn;
    if g_autoclean {
        matched_any = true;
        group_open(c, &mut y, tr(&lang, "SettingsGroupAutoClean"));
        let mut need_sep = false;
        if m_auto_clean_url {
            draw_band(c, y, 30.0);
            draw_toggle_row_with_tip(
                c, st, th, RectF::new(ix, y, iw, 30.0),
                tr(&lang, "AutoCleanUrlCheck"), s.auto_clean_url_tracking,
                None, hover_in, UiAction::ToggleAutoCleanUrl,
            );
            y += 30.0;
            need_sep = true;
        }
        if m_auto_merge_pdf {
            if need_sep { group_sep(c, &mut y); }
            draw_band(c, y, 30.0);
            draw_toggle_row_with_tip(
                c, st, th, RectF::new(ix, y, iw, 30.0),
                tr(&lang, "AutoMergePdfCheck"), s.auto_merge_pdf_lines,
                None, hover_in, UiAction::ToggleAutoMergePdf,
            );
            y += 30.0;
            need_sep = true;
        }
        if m_auto_tag_app {
            if need_sep { group_sep(c, &mut y); }
            draw_band(c, y, 30.0);
            draw_toggle_row_with_tip(
                c, st, th, RectF::new(ix, y, iw, 30.0),
                tr(&lang, "AutoTagAppCheck"), s.auto_tag_by_source_app,
                None, hover_in, UiAction::ToggleAutoTagApp,
            );
            y += 30.0;
            need_sep = true;
        }
        if m_sensitive_burn {
            if need_sep { group_sep(c, &mut y); }
            draw_band(c, y, 52.0);
            let ly = draw_field_label_with_tip(
                c, st, th, ix + 4.0, y, iw - 4.0,
                tr(&lang, "SensitiveBurnTitle"), Some("TipSensitiveBurn"), hover_in,
            );
            draw_segmented(
                c, st, th, RectF::new(ix, ly, iw, 26.0),
                &[
                    (tr(&lang, "BurnOff"), s.sensitive_burn_after_mins <= 0, UiAction::SetSensitiveBurnMins(0)),
                    (tr(&lang, "Burn2m"), s.sensitive_burn_after_mins == 2, UiAction::SetSensitiveBurnMins(2)),
                    (tr(&lang, "Burn5m"), s.sensitive_burn_after_mins == 5, UiAction::SetSensitiveBurnMins(5)),
                    (tr(&lang, "Burn15m"), s.sensitive_burn_after_mins == 15, UiAction::SetSensitiveBurnMins(15)),
                ],
                hover_in,
            );
            y += 52.0;
        }
        group_close(c, &mut y);
    }

    if m_custom_rules {
        matched_any = true;
        let add_lbl = format!("+ {}", tr(&lang, "BtnAddRule"));
        let add_w = (c.gfx.measure_text_width(&add_lbl, FontRole::Ui105) + 18.0).clamp(68.0, 96.0);
        c.draw_text(
            tr(&lang, "SettingsGroupCustomRules"),
            RectF::new(gx + 2.0, y, (gw - add_w - 8.0).max(60.0), 22.0),
            FontRole::Ui115Med,
            th.text_primary,
            TextAlign::Left,
            true,
        );
        let add_r = RectF::new(gx + gw - add_w, y, add_w, 22.0);
        draw_pill_btn(
            c, st, th, add_r, &add_lbl, false, false, false,
            hover_in.map(|(x, y)| add_r.contains(x, y)).unwrap_or(false),
            UiAction::OpenAddAutoRuleOverlay,
        );
        y += 28.0;

        for (ridx, rule) in s.custom_auto_rules.iter().enumerate() {
            let rr = RectF::new(gx, y, gw, 32.0);
            let rh = hover_in.map(|(x, y)| rr.contains(x, y)).unwrap_or(false);
            c.fill_rounded(rr, 7.0, if rh { th.card_hover } else { th.card_bg });
            c.stroke_rounded(rr.inset(0.5), 6.5, 1.0, th.border);
            let dot_r = RectF::new(rr.x + 10.0, rr.y + 11.0, 10.0, 10.0);
            c.fill_rounded(
                dot_r, 5.0,
                if rule.enabled { th.accent } else { th.text_secondary.with_alpha_override(100) },
            );
            let del_r = RectF::new(rr.x + rr.w - 28.0, rr.y + 5.0, 22.0, 22.0);
            let edit_r = RectF::new(del_r.x - 24.0, rr.y + 5.0, 22.0, 22.0);
            let mut parts: Vec<String> = Vec::new();
            if !rule.name.trim().is_empty() {
                parts.push(rule.name.trim().to_string());
            } else {
                parts.push(format!("{} {}", rule.match_process.trim(), rule.match_keyword.trim()).trim().to_string());
            }
            let mut acts: Vec<String> = Vec::new();
            if !rule.action_tag.trim().is_empty() {
                acts.push(format!("#{}", rule.action_tag.trim()));
            }
            if rule.action_clean_url {
                acts.push("URL".to_string());
            }
            if rule.action_pin {
                acts.push(if lang == "en-US" { "Pin" } else { "置顶" }.to_string());
            }
            if !acts.is_empty() {
                parts.push(format!("→ {}", acts.join("·")));
            }
            let title = parts.join("  ");
            c.draw_text(
                &title,
                RectF::new(rr.x + 26.0, rr.y, (edit_r.x - rr.x - 30.0).max(40.0), rr.h),
                FontRole::Ui115,
                if rule.enabled { th.text_primary } else { th.text_secondary },
                TextAlign::Left,
                true,
            );
            st.push_hit(rr, UiAction::ToggleAutoRuleEnabled(ridx), true);
            draw_icon_btn(
                c, st, th, edit_r, IconKind::Edit, false, false,
                hover_in.map(|(x, y)| edit_r.contains(x, y)).unwrap_or(false),
                UiAction::OpenEditAutoRuleOverlay(ridx),
            );
            draw_icon_btn(
                c, st, th, del_r, IconKind::Trash, false, true,
                hover_in.map(|(x, y)| del_r.contains(x, y)).unwrap_or(false),
                UiAction::DeleteAutoRule(ridx),
            );
            y += 38.0;
        }
        y += 8.0;
    }

    // =========================================================================
    // TAB 4 — Storage, History, Rich Text, Queue, Backup & WebDAV
    // =========================================================================
    let g_hist = m_dedup || m_max_hist || m_single_click || m_dblclick || m_close_act || m_show_tray || m_deactivate || m_file_mode;
    if g_hist {
        matched_any = true;
        group_open(c, &mut y, tr(&lang, "SettingsGroupHistory"));
        let mut need_sep = false;
        if m_dedup {
            draw_band(c, y, 60.0);
            draw_toggle_row_with_tip(
                c, st, th, RectF::new(ix, y, iw, 30.0),
                tr(&lang, "ChkDeduplicateOnCopy"), s.deduplicate_on_copy,
                None, hover_in, UiAction::ToggleDeduplicate,
            );
            draw_toggle_row_with_tip(
                c, st, th, RectF::new(ix, y + 30.0, iw, 30.0),
                tr(&lang, "ChkMoveToTopAfterPaste"), s.move_to_top_after_paste,
                Some("TipMoveToTopAfterPaste"), hover_in, UiAction::ToggleMoveToTopAfterPaste,
            );
            y += 60.0;
            need_sep = true;
        }
        if m_max_hist {
            if need_sep { group_sep(c, &mut y); }
            let lbl_200 = tr_fmt1(&lang, "MaxHistoryCountFmt", 200);
            let lbl_500 = tr_fmt1(&lang, "MaxHistoryCountFmt", 500);
            let lbl_1000 = tr_fmt1(&lang, "MaxHistoryCountFmt", 1000);
            draw_band(c, y, 52.0);
            let ly = draw_field_label_with_tip(
                c, st, th, ix + 4.0, y, iw - 4.0,
                tr(&lang, "MaxHistoryItemsTitle"), Some("MaxHistoryItemsHint"), hover_in,
            );
            draw_segmented(
                c, st, th, RectF::new(ix, ly, iw, 26.0),
                &[
                    (&lbl_200, s.max_history_count == 200, UiAction::SetMaxHistory(200)),
                    (&lbl_500, s.max_history_count == 500, UiAction::SetMaxHistory(500)),
                    (&lbl_1000, s.max_history_count == 1000, UiAction::SetMaxHistory(1000)),
                    (tr(&lang, "MaxHistoryUnlimited"), s.max_history_count <= 0, UiAction::SetMaxHistory(0)),
                ],
                hover_in,
            );
            y += 52.0;
            need_sep = true;
        }
        if m_single_click {
            if need_sep { group_sep(c, &mut y); }
            draw_band(c, y, 30.0);
            draw_toggle_row_with_tip(
                c, st, th, RectF::new(ix, y, iw, 30.0),
                tr(&lang, "SingleClickPasteCheck"), s.single_click_paste,
                Some("SingleClickPasteHint"), hover_in, UiAction::ToggleSingleClickPaste,
            );
            y += 30.0;
            need_sep = true;
        }
        if m_dblclick {
            if need_sep { group_sep(c, &mut y); }
            draw_band(c, y, 52.0);
            let ly = draw_field_label_with_tip(
                c, st, th, ix + 4.0, y, iw - 4.0,
                tr(&lang, "DoubleClickTitle"), None, hover_in,
            );
            draw_segmented(
                c, st, th, RectF::new(ix, ly, iw, 26.0),
                &[
                    (tr(&lang, "DoubleClickCopy"), !s.double_click_action.eq_ignore_ascii_case("PasteAndHide"), UiAction::SetDoubleClickAction("CopyOnly")),
                    (tr(&lang, "DoubleClickPaste"), s.double_click_action.eq_ignore_ascii_case("PasteAndHide"), UiAction::SetDoubleClickAction("PasteAndHide")),
                ],
                hover_in,
            );
            y += 52.0;
            need_sep = true;
        }
        if m_close_act {
            if need_sep { group_sep(c, &mut y); }
            let is_exit_close = s.close_action.eq_ignore_ascii_case("Exit")
                || s.close_action.eq_ignore_ascii_case("ExitApp");
            draw_band(c, y, 52.0);
            let ly = draw_field_label_with_tip(
                c, st, th, ix + 4.0, y, iw - 4.0,
                tr(&lang, "CloseActionTitle"), None, hover_in,
            );
            draw_segmented(
                c, st, th, RectF::new(ix, ly, iw, 26.0),
                &[
                    (tr(&lang, "CloseActionTray"), !is_exit_close, UiAction::SetCloseAction("MinimizeToTray")),
                    (tr(&lang, "CloseActionExit"), is_exit_close, UiAction::SetCloseAction("ExitApp")),
                ],
                hover_in,
            );
            y += 52.0;
            need_sep = true;
        }
        if m_show_tray {
            if need_sep { group_sep(c, &mut y); }
            let tray_mode = s.effective_tray_icon_mode();
            draw_band(c, y, 52.0);
            let ly = draw_field_label_with_tip(
                c, st, th, ix + 4.0, y, iw - 4.0,
                tr(&lang, "TrayIconModeTitle"), Some("TipTrayIconMode"), hover_in,
            );
            draw_segmented(
                c, st, th, RectF::new(ix, ly, iw, 26.0),
                &[
                    (tr(&lang, "TrayIconModeAlways"), tray_mode == "Always", UiAction::SetTrayIconMode("Always")),
                    (tr(&lang, "TrayIconModeBgOnly"), tray_mode == "HideWhenForeground", UiAction::SetTrayIconMode("HideWhenForeground")),
                    (tr(&lang, "TrayIconModeHide"), tray_mode == "Hide", UiAction::SetTrayIconMode("Hide")),
                ],
                hover_in,
            );
            y += 52.0;
            need_sep = true;
        }
        if m_deactivate {
            if need_sep { group_sep(c, &mut y); }
            draw_band(c, y, 30.0);
            draw_toggle_row_with_tip(
                c, st, th, RectF::new(ix, y, iw, 30.0),
                tr(&lang, "DeactivateTitle"), s.hide_on_deactivate,
                None, hover_in, UiAction::ToggleHideOnDeactivate,
            );
            y += 30.0;
            need_sep = true;
        }
        if m_file_mode {
            if need_sep { group_sep(c, &mut y); }
            let cur_fm = s.effective_default_file_output_mode();
            draw_band(c, y, 86.0);
            let ly = draw_field_label_with_tip(
                c, st, th, ix + 4.0, y, iw - 4.0,
                tr(&lang, "DefaultFileModeTitle"), Some("DefaultFileModeHint"), hover_in,
            );
            draw_segmented(
                c, st, th, RectF::new(ix, ly, iw, 26.0),
                &[
                    (tr(&lang, "FileModeFile"), cur_fm == FileOutputMode::File, UiAction::SetDefaultFileOutputMode("File")),
                    (tr(&lang, "FileModePath"), cur_fm == FileOutputMode::Path, UiAction::SetDefaultFileOutputMode("Path")),
                    (tr(&lang, "FileModeBoth"), cur_fm == FileOutputMode::Both, UiAction::SetDefaultFileOutputMode("Both")),
                    (tr(&lang, "FileModeSequential"), cur_fm == FileOutputMode::Sequential, UiAction::SetDefaultFileOutputMode("Sequential")),
                ],
                hover_in,
            );
            draw_toggle_row_with_tip(
                c, st, th, RectF::new(ix, ly + 32.0, iw, 30.0),
                tr(&lang, "DetectTextFilePathsCheck"), s.detect_text_file_paths,
                Some("DetectTextFilePathsHint"), hover_in, UiAction::ToggleDetectTextFilePaths,
            );
            y += 86.0;
        }
        group_close(c, &mut y);
    }

    if m_rich_text {
        matched_any = true;
        group_open(c, &mut y, tr(&lang, "SettingsGroupRichText"));
        let cur_rm = s.effective_default_rich_output_mode();
        let cur_mb = s.rich_text_max_item_mb.clamp(1, 16);
        let cur_r_items = s.effective_rich_text_max_items();
        draw_band(c, y, 194.0);
        draw_toggle_row_with_tip(
            c, st, th, RectF::new(ix, y, iw, 30.0),
            tr(&lang, "PreserveRichTextCheck"), s.preserve_rich_text,
            Some("PreserveRichTextHint"), hover_in, UiAction::TogglePreserveRichText,
        );
        let ly1 = draw_field_label_with_tip(
            c, st, th, ix + 4.0, y + 34.0, iw - 4.0,
            tr(&lang, "RichDefaultModeLabel"), None, hover_in,
        );
        draw_segmented(
            c, st, th, RectF::new(ix, ly1, iw, 26.0),
            &[
                (tr(&lang, "RichModeRich"), cur_rm == RichOutputMode::Rich, UiAction::SetDefaultRichOutputMode("Rich")),
                (tr(&lang, "RichModePlain"), cur_rm == RichOutputMode::Plain, UiAction::SetDefaultRichOutputMode("Plain")),
            ],
            hover_in,
        );
        let ly2 = draw_field_label_with_tip(
            c, st, th, ix + 4.0, ly1 + 32.0, iw - 4.0,
            tr(&lang, "RichMaxSizeLabel"), None, hover_in,
        );
        draw_segmented(
            c, st, th, RectF::new(ix, ly2, iw, 26.0),
            &[
                ("1 MB", cur_mb == 1, UiAction::SetRichMaxItemMb(1)),
                ("4 MB", cur_mb == 4, UiAction::SetRichMaxItemMb(4)),
                ("8 MB", cur_mb == 8, UiAction::SetRichMaxItemMb(8)),
                ("16 MB", cur_mb == 16, UiAction::SetRichMaxItemMb(16)),
            ],
            hover_in,
        );
        let ly3 = draw_field_label_with_tip(
            c, st, th, ix + 4.0, ly2 + 32.0, iw - 4.0,
            tr(&lang, "RichMaxItemsLabel"), None, hover_in,
        );
        draw_segmented(
            c, st, th, RectF::new(ix, ly3, iw, 26.0),
            &[
                ("200", cur_r_items == 200, UiAction::SetRichMaxItems(200)),
                ("500", cur_r_items == 500, UiAction::SetRichMaxItems(500)),
                ("1000", cur_r_items == 1000, UiAction::SetRichMaxItems(1000)),
                (tr(&lang, "RichMaxItemsUnlimited"), cur_r_items == 0, UiAction::SetRichMaxItems(0)),
            ],
            hover_in,
        );
        y += 194.0;
        group_close(c, &mut y);
    }

    if m_queue {
        matched_any = true;
        group_open(c, &mut y, tr(&lang, "SettingsGroupQueue"));
        let auto_q = s.external_batch_auto_queue();
        let adv = s.queue_single_auto_advance_mode();
        draw_band(c, y, 456.0);
        let ly1 = draw_field_label_with_tip(
            c, st, th, ix + 4.0, y, iw - 4.0,
            tr(&lang, "ExtBatchModeLabel"), Some("TipQueueSection"), hover_in,
        );
        draw_segmented(
            c, st, th, RectF::new(ix, ly1, iw, 26.0),
            &[
                (tr(&lang, "ExtBatchModeQueue"), auto_q, UiAction::SetExternalBatchMode("Queue")),
                (tr(&lang, "ExtBatchModeMerge"), !auto_q, UiAction::SetExternalBatchMode("Merge")),
            ],
            hover_in,
        );
        let ly2 = draw_field_label_with_tip(
            c, st, th, ix + 4.0, ly1 + 32.0, iw - 4.0,
            tr(&lang, "QueueDefaultOrderLabel"), None, hover_in,
        );
        draw_segmented(
            c, st, th, RectF::new(ix, ly2, iw, 26.0),
            &[
                (tr(&lang, "QueueOrderFifoFull"), !s.queue_paste_reverse, UiAction::SetQueueOrder(false)),
                (tr(&lang, "QueueOrderLifoFull"), s.queue_paste_reverse, UiAction::SetQueueOrder(true)),
            ],
            hover_in,
        );
        let ly3 = draw_field_label_with_tip(
            c, st, th, ix + 4.0, ly2 + 32.0, iw - 4.0,
            tr(&lang, "QueueBatchSepLabel"), None, hover_in,
        );
        draw_segmented(
            c, st, th, RectF::new(ix, ly3, iw, 26.0),
            &[
                (tr(&lang, "QueueBatchSepTab"), !s.queue_batch_uses_enter(), UiAction::SetQueueBatchSep("Tab")),
                (tr(&lang, "QueueBatchSepEnter"), s.queue_batch_uses_enter(), UiAction::SetQueueBatchSep("Enter")),
            ],
            hover_in,
        );
        let ly4 = draw_field_label_with_tip(
            c, st, th, ix + 4.0, ly3 + 32.0, iw - 4.0,
            tr(&lang, "QueueSpeedLabel"), None, hover_in,
        );
        draw_segmented(
            c, st, th, RectF::new(ix, ly4, iw, 26.0),
            &[
                (tr(&lang, "QueueSpeedFast"), s.queue_batch_speed.eq_ignore_ascii_case("Fast"), UiAction::SetQueueBatchSpeed("Fast")),
                (
                    tr(&lang, "QueueSpeedBalanced"),
                    !s.queue_batch_speed.eq_ignore_ascii_case("Fast") && !s.queue_batch_speed.eq_ignore_ascii_case("Compat"),
                    UiAction::SetQueueBatchSpeed("Balanced"),
                ),
                (tr(&lang, "QueueSpeedCompat"), s.queue_batch_speed.eq_ignore_ascii_case("Compat"), UiAction::SetQueueBatchSpeed("Compat")),
            ],
            hover_in,
        );
        let ly5 = draw_field_label_with_tip(
            c, st, th, ix + 4.0, ly4 + 32.0, iw - 4.0,
            tr(&lang, "QueueAutoAdvanceLabel"), None, hover_in,
        );
        draw_segmented(
            c, st, th, RectF::new(ix, ly5, iw, 26.0),
            &[
                (tr(&lang, "QueueAutoAdvNone"), adv == "None", UiAction::SetQueueAutoAdvance("None")),
                (tr(&lang, "QueueAutoAdvTab"), adv == "Tab", UiAction::SetQueueAutoAdvance("Tab")),
                (tr(&lang, "QueueAutoAdvEnter"), adv == "Enter", UiAction::SetQueueAutoAdvance("Enter")),
            ],
            hover_in,
        );
        let mut qy = ly5 + 34.0;
        draw_toggle_row_with_tip(c, st, th, RectF::new(ix, qy, iw, 30.0), tr(&lang, "ChkQueuePlainText"), s.queue_plain_text_only, None, hover_in, UiAction::ToggleQueuePlainText); qy += 30.0;
        draw_toggle_row_with_tip(c, st, th, RectF::new(ix, qy, iw, 30.0), tr(&lang, "ChkQueueLoopMode"), s.queue_loop_mode, None, hover_in, UiAction::ToggleQueueLoop); qy += 30.0;
        draw_toggle_row_with_tip(c, st, th, RectF::new(ix, qy, iw, 30.0), tr(&lang, "ChkQueuePersistLoop"), s.queue_persist_in_loop, None, hover_in, UiAction::ToggleQueuePersistLoop); qy += 30.0;
        draw_toggle_row_with_tip(c, st, th, RectF::new(ix, qy, iw, 30.0), tr(&lang, "ChkQueueTrimNewline"), s.queue_trim_trailing_newline, None, hover_in, UiAction::ToggleQueueTrimNewline); qy += 30.0;
        draw_toggle_row_with_tip(c, st, th, RectF::new(ix, qy, iw, 30.0), tr(&lang, "ChkQueueHud"), s.enable_queue_hud, None, hover_in, UiAction::ToggleQueueHud); qy += 30.0;
        draw_toggle_row_with_tip(c, st, th, RectF::new(ix, qy, iw, 30.0), tr(&lang, "ChkQueueHudPersistent"), s.queue_hud_persistent, None, hover_in, UiAction::ToggleQueueHudPersistent);
        y += 456.0;
        group_close(c, &mut y);
    }

    let g_data = m_storage || m_ocr || m_backup || m_webdav;
    if g_data {
        matched_any = true;
        group_open(c, &mut y, tr(&lang, "SettingsGroupDataSync"));
        let mut need_sep = false;

        if m_storage {
            let usage = st.storage_usage;
            let btn_gap = 5.0;
            let btn_iw = (iw - 16.0).max(90.0);
            let lbl_cln = tr(&lang, "BtnCleanOldImages");
            let lbl_rch = tr(&lang, "BtnCleanRichCache");
            let lbl_vac = tr(&lang, "BtnVacuumDb");
            let need_single_w = c.gfx.measure_text_width(lbl_cln, FontRole::Ui115)
                + c.gfx.measure_text_width(lbl_rch, FontRole::Ui115)
                + c.gfx.measure_text_width(lbl_vac, FontRole::Ui115)
                + 14.0 * 3.0
                + btn_gap * 2.0;
            let two_row_btns = need_single_w > btn_iw;
            let sub_h = if two_row_btns { 114.0 } else { 88.0 };
            let band_h = 72.0 + sub_h;
            draw_band(c, y, band_h);
            draw_toggle_row_with_tip(
                c, st, th, RectF::new(ix, y, iw, 30.0),
                tr(&lang, "FollowAppDirCheck"), s.follow_app_directory,
                None, hover_in, UiAction::ToggleFollowAppDir,
            );
            let path_r = RectF::new(ix, y + 34.0, (iw - 66.0).max(60.0), 26.0);
            c.fill_rounded(path_r, 6.0, th.input_bg);
            c.stroke_rounded(path_r.inset(0.5), 5.5, 1.0, th.border);
            c.draw_text(
                &s.storage_directory,
                RectF::new(path_r.x + 8.0, path_r.y, (path_r.w - 16.0).max(20.0), path_r.h),
                FontRole::Mono10,
                th.text_secondary,
                TextAlign::Left,
                true,
            );
            let br_r = RectF::new(ix + iw - 60.0, y + 34.0, 60.0, 26.0);
            draw_pill_btn(
                c, st, th, br_r, tr(&lang, "BrowseButton"), false, false, false,
                hover_in.map(|(x, y)| br_r.contains(x, y)).unwrap_or(false),
                UiAction::BrowseStorageDir,
            );
            let sub_r = RectF::new(ix, y + 68.0, iw, sub_h);
            c.fill_rounded(sub_r, 6.0, th.input_bg);
            c.stroke_rounded(sub_r.inset(0.5), 5.5, 1.0, th.border);
            let tot_str = format_file_size(usage.total_bytes());
            let tot_w = (c.gfx.measure_text_width(&tot_str, FontRole::Mono10) + 12.0).clamp(44.0, 82.0);
            let tot_r = RectF::new(sub_r.x + sub_r.w - 8.0 - tot_w, sub_r.y + 6.0, tot_w, 17.0);
            c.fill_rounded(tot_r, 4.5, th.accent_soft);
            c.draw_text(&tot_str, tot_r, FontRole::Mono10, th.accent, TextAlign::Center, true);
            c.draw_text(
                tr(&lang, "StorageUsageTitle"),
                RectF::new(sub_r.x + 8.0, sub_r.y + 6.0, (tot_r.x - sub_r.x - 14.0).max(50.0), 17.0),
                FontRole::Ui105, th.text_primary, TextAlign::Left, true,
            );
            let detail = tr_fmt3(&lang, "StorageUsageFmt", format_file_size(usage.db_bytes), usage.image_file_count, format_file_size(usage.images_bytes));
            c.draw_text(&detail, RectF::new(sub_r.x + 8.0, sub_r.y + 25.0, sub_r.w - 16.0, 15.0), FontRole::Ui10, th.text_secondary, TextAlign::Left, true);
            let rich_detail = tr_fmt2(&lang, "StorageRichUsageFmt", usage.rich_item_count, format_file_size(usage.rich_bytes));
            c.draw_text(&rich_detail, RectF::new(sub_r.x + 8.0, sub_r.y + 41.0, sub_r.w - 16.0, 15.0), FontRole::Ui10, th.text_secondary, TextAlign::Left, true);
            let (cln_r, rch_r, vac_r) = if two_row_btns {
                let half_w = ((btn_iw - btn_gap) * 0.5).floor().max(40.0);
                (
                    RectF::new(sub_r.x + 8.0, sub_r.y + 60.0, half_w, 22.0),
                    RectF::new(sub_r.x + 8.0 + half_w + btn_gap, sub_r.y + 60.0, (btn_iw - half_w - btn_gap).max(40.0), 22.0),
                    RectF::new(sub_r.x + 8.0, sub_r.y + 86.0, btn_iw, 22.0),
                )
            } else {
                let cln_w = ((btn_iw - btn_gap * 2.0) * 0.36).floor().max(26.0);
                let rch_w = ((btn_iw - btn_gap * 2.0) * 0.36).floor().max(26.0);
                let vac_w = (btn_iw - btn_gap * 2.0 - cln_w - rch_w).max(26.0);
                (
                    RectF::new(sub_r.x + 8.0, sub_r.y + 60.0, cln_w, 22.0),
                    RectF::new(sub_r.x + 8.0 + cln_w + btn_gap, sub_r.y + 60.0, rch_w, 22.0),
                    RectF::new(sub_r.x + 8.0 + cln_w + btn_gap + rch_w + btn_gap, sub_r.y + 60.0, vac_w, 22.0),
                )
            };
            draw_pill_btn(c, st, th, cln_r, lbl_cln, false, false, false, hover_in.map(|(x, y)| cln_r.contains(x, y)).unwrap_or(false), UiAction::CleanOldImages);
            draw_pill_btn(c, st, th, rch_r, lbl_rch, false, false, false, hover_in.map(|(x, y)| rch_r.contains(x, y)).unwrap_or(false), UiAction::CleanRichCacheNow);
            draw_pill_btn(c, st, th, vac_r, lbl_vac, false, false, false, hover_in.map(|(x, y)| vac_r.contains(x, y)).unwrap_or(false), UiAction::VacuumDatabaseNow);
            y += band_h;
            need_sep = true;
        }
        if m_webdav {
            if need_sep { group_sep(c, &mut y); }
            let wd_ready = s.webdav_enabled && !s.webdav_url.trim().is_empty();
            let status_line = if wd_ready {
                tr_fmt1(&lang, "WebDavStatusReady", s.webdav_url.trim())
            } else {
                tr(&lang, "WebDavStatusUnconfigured").to_string()
            };
            let last_sync_line = if wd_ready && !s.webdav_last_sync_at.trim().is_empty() {
                Some(tr_fmt1(&lang, "WebDavStatusLastSync", s.webdav_last_sync_at.trim()))
            } else {
                None
            };
            let st_h = c.gfx.measure_text_height(&status_line, FontRole::Ui10, iw.max(60.0)).ceil().max(15.0);
            let last_h = last_sync_line.as_deref().map(|t| c.gfx.measure_text_height(t, FontRole::Ui10, iw.max(60.0)).ceil().max(14.0) + 2.0).unwrap_or(0.0);
            let band_h = 24.0 + st_h + last_h + 38.0;
            draw_band(c, y, band_h);
            let _ = draw_field_label_with_tip(c, st, th, ix + 4.0, y, iw - 4.0, tr(&lang, "WebDavCardTitle"), None, hover_in);
            let mut cy = y + 22.0;
            c.draw_text_wrapped(
                &status_line, RectF::new(ix + 4.0, cy, (iw - 8.0).max(40.0), st_h + 2.0),
                FontRole::Ui10, if wd_ready { th.accent } else { th.text_secondary }, TextAlign::Left, false,
            );
            cy += st_h + 2.0;
            if let Some(ref ls) = last_sync_line {
                c.draw_text_wrapped(ls, RectF::new(ix + 4.0, cy, (iw - 8.0).max(40.0), last_h), FontRole::Ui10, th.text_secondary, TextAlign::Left, false);
                cy += last_h;
            }
            cy += 6.0;
            if wd_ready {
                let cfg_r = RectF::new(ix, cy, ihalf, 28.0);
                let sync_r = RectF::new(ix + ihalf + 8.0, cy, ihalf, 28.0);
                let sync_lbl = if st.webdav_busy { tr(&lang, "WebDavBtnSyncing") } else { tr(&lang, "WebDavBtnSyncNow") };
                draw_pill_btn(c, st, th, cfg_r, tr(&lang, "WebDavBtnConfigure"), false, false, false, hover_in.map(|(x, y)| cfg_r.contains(x, y)).unwrap_or(false), UiAction::OpenWebDavModal);
                draw_pill_btn(c, st, th, sync_r, sync_lbl, st.webdav_busy, !st.webdav_busy, false, hover_in.map(|(x, y)| sync_r.contains(x, y)).unwrap_or(false), UiAction::WebDavSyncNow);
            } else {
                let cfg_r = RectF::new(ix, cy, iw, 28.0);
                draw_pill_btn(c, st, th, cfg_r, tr(&lang, "WebDavBtnConfigure"), false, false, false, hover_in.map(|(x, y)| cfg_r.contains(x, y)).unwrap_or(false), UiAction::OpenWebDavModal);
            }
            y += band_h;
            need_sep = true;
        }
        if m_backup {
            if need_sep { group_sep(c, &mut y); }
            draw_band(c, y, 102.0);
            let exp_r = RectF::new(ix, y + 2.0, ihalf, 28.0);
            let imp_r = RectF::new(ix + ihalf + 8.0, y + 2.0, ihalf, 28.0);
            draw_pill_btn(c, st, th, exp_r, tr(&lang, "BtnExportBackup"), false, false, false, hover_in.map(|(x, y)| exp_r.contains(x, y)).unwrap_or(false), UiAction::ExportBackup);
            draw_pill_btn(c, st, th, imp_r, tr(&lang, "BtnImportBackup"), false, false, false, hover_in.map(|(x, y)| imp_r.contains(x, y)).unwrap_or(false), UiAction::ImportBackup);

            let badge_reserve = 22.0;
            let row_w = (iw - badge_reserve).max(80.0);
            let fd_half = ((row_w - 8.0) * 0.5).max(36.0);
            let exp_data_r = RectF::new(ix, y + 36.0, fd_half, 28.0);
            let imp_data_r = RectF::new(ix + fd_half + 8.0, y + 36.0, fd_half, 28.0);
            let exp_data_lbl = if st.full_data_busy { tr(&lang, "BtnFullDataWorking") } else { tr(&lang, "BtnExportFullData") };
            draw_pill_btn(c, st, th, exp_data_r, exp_data_lbl, st.full_data_busy, !st.full_data_busy, false, hover_in.map(|(x, y)| exp_data_r.contains(x, y)).unwrap_or(false), UiAction::ExportFullData);
            draw_pill_btn(c, st, th, imp_data_r, tr(&lang, "BtnImportFullData"), false, false, false, hover_in.map(|(x, y)| imp_data_r.contains(x, y)).unwrap_or(false), UiAction::ImportFullData);
            draw_help_badge(c, st, th, ix + row_w + 5.0, y + 50.0, "FullDataBackupHint", hover_in);

            let ditto_r = RectF::new(ix, y + 70.0, row_w, 28.0);
            let ditto_lbl = if st.ditto_import_busy { tr(&lang, "BtnImportDittoWorking") } else { tr(&lang, "BtnImportDitto") };
            draw_pill_btn(c, st, th, ditto_r, ditto_lbl, st.ditto_import_busy, false, false, hover_in.map(|(x, y)| ditto_r.contains(x, y)).unwrap_or(false), UiAction::ImportDitto);
            draw_help_badge(c, st, th, ix + row_w + 5.0, y + 84.0, "ImportDittoHint", hover_in);
            y += 102.0;
            need_sep = true;
        }
        if m_ocr {
            if need_sep { group_sep(c, &mut y); }
            let ocr_lbl = if let Some((done, total)) = st.ocr_backfill_progress {
                tr_fmt2(&lang, "BtnBackfillOcrWorking", done, total)
            } else {
                tr(&lang, "BtnBackfillOcr").to_string()
            };
            draw_band(c, y, 34.0);
            let ocr_r = RectF::new(ix, y + 3.0, iw, 28.0);
            draw_pill_btn(
                c, st, th, ocr_r, &ocr_lbl, st.ocr_backfill_progress.is_some(), false, false,
                hover_in.map(|(x, y)| ocr_r.contains(x, y)).unwrap_or(false),
                UiAction::StartBackfillOcr,
            );
            y += 34.0;
        }
        group_close(c, &mut y);
    }

    // =========================================================================
    // TAB 5 — About & Maintenance
    // =========================================================================
    if m_about {
        matched_any = true;
        group_open(c, &mut y, tr(&lang, "SettingsGroupAbout"));
        let has_update_ver = st.available_update.as_ref().map(|u| u.version.clone());
        let extra_up_h = if has_update_ver.is_some() { 30.0 } else { 0.0 };
        let offline_hint = tr(&lang, "AboutOfflineHint");
        let offline_hint_h = (c.gfx.measure_text_height(offline_hint, FontRole::Ui10, iw.max(60.0)) + 2.0).max(16.0);
        let stats_str = tr_fmt3(&lang, "StatusInfoFormat", st.stats.total_count, st.stats.pinned_count, st.stats.image_count);
        let band_h = 26.0 + offline_hint_h + 30.0 + extra_up_h + 62.0 + 22.0;
        draw_band(c, y, band_h);

        let offline_lbl = tr(&lang, "OfflineBadge");
        let badge_w = (c.gfx.measure_text_width(offline_lbl, FontRole::Ui10) + 14.0).clamp(62.0, 96.0);
        let badge_r = RectF::new(ix + iw - badge_w, y + 3.0, badge_w, 18.0);
        c.fill_rounded(badge_r, 9.0, th.accent_soft);
        c.stroke_rounded(badge_r.inset(0.5), 8.5, 1.0, th.accent.with_alpha_override(110));
        c.draw_text(offline_lbl, badge_r, FontRole::Ui10, th.accent, TextAlign::Center, true);

        let ver_title = format!("CopyBox v{}", copybox_core::APP_DISPLAY_VERSION);
        c.draw_text(
            &ver_title,
            RectF::new(ix + 2.0, y + 2.0, (badge_r.x - ix - 8.0).max(80.0), 20.0),
            FontRole::Ui115Med,
            th.text_primary,
            TextAlign::Left,
            true,
        );
        c.draw_text_wrapped(
            offline_hint,
            RectF::new(ix + 2.0, y + 24.0, (iw - 4.0).max(40.0), offline_hint_h),
            FontRole::Ui10,
            th.text_secondary,
            TextAlign::Left,
            false,
        );

        let mut cy = y + 26.0 + offline_hint_h;
        draw_toggle_row_with_tip(
            c, st, th, RectF::new(ix, cy, iw, 28.0),
            tr(&lang, "ChkAutoCheckUpdates"), s.auto_check_updates,
            None, hover_in, UiAction::ToggleAutoCheckUpdates,
        );
        cy += 30.0;
        if let Some(ref up_ver) = has_update_ver {
            let up_row = RectF::new(ix, cy, iw, 24.0);
            let up_h = hover_in.map(|(x, y)| up_row.contains(x, y)).unwrap_or(false);
            c.fill_rounded(up_row, 6.0, if up_h { th.card_hover } else { th.accent_soft });
            c.stroke_rounded(up_row.inset(0.5), 5.5, 1.0, th.accent.with_alpha_override(120));
            c.draw_text(&tr_fmt1(&lang, "UpdateAboutFoundFmt", up_ver), up_row, FontRole::Ui105, th.accent, TextAlign::Center, true);
            st.push_hit(up_row, UiAction::OpenUpdateOverlay, true);
            cy += 30.0;
        }
        let chk_r = RectF::new(ix, cy + 2.0, ihalf, 26.0);
        let dl_r = RectF::new(ix + ihalf + 8.0, cy + 2.0, ihalf, 26.0);
        let repo_r = RectF::new(ix, cy + 33.0, iw, 25.0);
        let chk_lbl = if st.update_checking { tr(&lang, "BtnCheckingUpdates") } else { tr(&lang, "BtnCheckUpdates") };
        draw_pill_btn(c, st, th, chk_r, chk_lbl, st.update_checking, false, false, hover_in.map(|(x, y)| chk_r.contains(x, y)).unwrap_or(false), UiAction::CheckForUpdatesManual);
        draw_pill_btn(c, st, th, dl_r, tr(&lang, "BtnGithubReleases"), false, true, false, hover_in.map(|(x, y)| dl_r.contains(x, y)).unwrap_or(false), UiAction::OpenGithubReleases);
        draw_pill_btn(c, st, th, repo_r, tr(&lang, "BtnGithubRepo"), false, false, false, hover_in.map(|(x, y)| repo_r.contains(x, y)).unwrap_or(false), UiAction::OpenGithubRepo);
        c.draw_text(&stats_str, RectF::new(ix, cy + 63.0, iw, 17.0), FontRole::Ui105, th.text_secondary, TextAlign::Center, true);
        y += band_h;
        group_close(c, &mut y);
    }

    if m_linux_tools && !st.linux_env_diag.tools.is_empty() {
        matched_any = true;
        group_open(c, &mut y, tr(&lang, "LinuxToolsSectionTitle"));
        let is_zh = lang.eq_ignore_ascii_case("zh") || lang.starts_with("zh-");
        let summary_txt = tr_fmt2(
            &lang,
            "LinuxToolsSummaryFmt",
            &st.linux_env_diag.display_label,
            &st.linux_env_diag.distro_name,
        );
        let refresh_lbl = tr(&lang, "BtnRefreshLinuxTools");
        let ref_w = (c.gfx.measure_text_width(refresh_lbl, FontRole::Ui10) + 16.0).clamp(62.0, 90.0);
        let sum_max_w = (iw - ref_w - 8.0).max(80.0);
        let sum_h = (c.gfx.measure_text_height(&summary_txt, FontRole::Ui10, sum_max_w) + 2.0).max(18.0);
        let hdr_band_h = sum_h.max(22.0) + 6.0;
        draw_band(c, y, hdr_band_h);
        c.draw_text_wrapped(
            &summary_txt,
            RectF::new(ix + 2.0, y + 3.0, sum_max_w, sum_h),
            FontRole::Ui10,
            th.text_secondary,
            TextAlign::Left,
            false,
        );
        let ref_r = RectF::new(ix + iw - ref_w, y + (hdr_band_h - 22.0) * 0.5, ref_w, 22.0);
        draw_pill_btn(
            c, st, th, ref_r, refresh_lbl, false, false, false,
            hover_in.map(|(x, y)| ref_r.contains(x, y)).unwrap_or(false),
            UiAction::RefreshLinuxOptionalTools,
        );
        y += hdr_band_h;

        let ok_col = Rgba::new(0x10, 0xB9, 0x81, 255);
        let warn_col = Rgba::new(0xF5, 0x9E, 0x0B, 255);
        let copy_cmd_lbl = tr(&lang, "BtnCopyInstallCmd");
        let copy_btn_w = (c.gfx.measure_text_width(copy_cmd_lbl, FontRole::Ui10) + 20.0).clamp(64.0, 96.0);
        let tools_snapshot: Vec<_> = st.linux_env_diag.tools.clone();
        for tool in &tools_snapshot {
            group_sep(c, &mut y);
            let purpose = if is_zh { tool.purpose_zh } else { tool.purpose_en };
            let note = if is_zh { tool.partial_note_zh.as_str() } else { tool.partial_note_en.as_str() };
            let desc = if note.is_empty() { purpose.to_string() } else { format!("{purpose}（{note}）") };
            let desc_h = (c.gfx.measure_text_height(&desc, FontRole::Ui10, (iw - 4.0).max(80.0)) + 4.0).max(16.0);
            let show_cmd = !tool.installed || !note.is_empty();
            let rh = 24.0 + desc_h + if show_cmd { 28.0 } else { 4.0 };
            draw_band(c, y, rh);

            let badge_txt = if tool.installed {
                if tool.detected_bin.is_empty() {
                    tr(&lang, "BadgeToolReady").to_string()
                } else {
                    format!("{} · {}", tr(&lang, "BadgeToolReady"), tool.detected_bin)
                }
            } else {
                tr(&lang, "BadgeToolOptional").to_string()
            };
            let badge_col = if tool.installed { ok_col } else { warn_col };
            let badge_w = (c.gfx.measure_text_width(&badge_txt, FontRole::Ui10) + 14.0).clamp(58.0, 148.0);
            let badge_r = RectF::new(ix + iw - badge_w, y + 3.0, badge_w, 16.0);
            c.fill_rounded(badge_r, 8.0, badge_col.with_alpha_override(32));
            c.stroke_rounded(badge_r.inset(0.5), 7.5, 1.0, badge_col.with_alpha_override(120));
            c.draw_text(&badge_txt, badge_r, FontRole::Ui10, badge_col, TextAlign::Center, true);

            let title = if is_zh { tool.title_zh } else { tool.title_en };
            c.draw_text(
                title,
                RectF::new(ix + 2.0, y + 2.0, (badge_r.x - ix - 8.0).max(60.0), 18.0),
                FontRole::Ui115,
                th.text_primary,
                TextAlign::Left,
                true,
            );
            c.draw_text_wrapped(
                &desc,
                RectF::new(ix + 2.0, y + 22.0, (iw - 4.0).max(60.0), desc_h),
                FontRole::Ui10,
                th.text_secondary,
                TextAlign::Left,
                false,
            );
            if show_cmd {
                let cmd_y = y + rh - 24.0;
                let cmd_txt: &'static str = match st.linux_env_diag.distro_family.as_str() {
                    "arch" => tool.install_cmd_arch,
                    "fedora" => tool.install_cmd_fedora,
                    _ => tool.install_cmd_debian,
                };
                let btn_r = RectF::new(ix + iw - copy_btn_w, cmd_y, copy_btn_w, 20.0);
                let cmd_r = RectF::new(ix, cmd_y, (btn_r.x - ix - 6.0).max(60.0), 20.0);
                c.fill_rounded(cmd_r, 5.0, th.input_bg);
                c.stroke_rounded(cmd_r.inset(0.5), 4.5, 1.0, th.border);
                c.draw_text(
                    cmd_txt,
                    RectF::new(cmd_r.x + 6.0, cmd_r.y, (cmd_r.w - 12.0).max(16.0), cmd_r.h),
                    FontRole::Mono10,
                    th.text_secondary,
                    TextAlign::Left,
                    true,
                );
                draw_pill_btn(
                    c, st, th, btn_r, copy_cmd_lbl, false, false, false,
                    hover_in.map(|(x, y)| btn_r.contains(x, y)).unwrap_or(false),
                    UiAction::CopyLinuxToolInstallCmd(cmd_txt),
                );
            }
            y += rh;
        }
        group_close(c, &mut y);
    }

    let g_maint = m_admin || m_clear_exit;
    if g_maint {
        matched_any = true;
        group_open(c, &mut y, tr(&lang, "SettingsGroupMaintenance"));
        let mut need_sep = false;
        if m_admin {
            draw_band(c, y, 34.0);
            let admin_r = RectF::new(ix, y + 3.0, iw, 28.0);
            if st.is_elevated {
                c.fill_rounded(admin_r, 6.0, th.accent_soft);
                c.stroke_rounded(admin_r.inset(0.5), 5.5, 1.0, th.accent.with_alpha_override(120));
                c.draw_text(tr(&lang, "BadgeRunningAsAdmin"), admin_r, FontRole::Ui115Med, th.accent, TextAlign::Center, true);
            } else {
                draw_pill_btn(c, st, th, admin_r, tr(&lang, "BtnRestartAsAdmin"), false, false, false, hover_in.map(|(x, y)| admin_r.contains(x, y)).unwrap_or(false), UiAction::RestartAsAdmin);
            }
            y += 34.0;
            need_sep = true;
        }
        if m_clear_exit {
            if need_sep { group_sep(c, &mut y); }
            draw_band(c, y, 34.0);
            let clr_r = RectF::new(ix, y + 3.0, ihalf, 28.0);
            let exit_r = RectF::new(ix + ihalf + 8.0, y + 3.0, ihalf, 28.0);
            draw_pill_btn(c, st, th, clr_r, tr(&lang, "TrayClear"), false, false, true, hover_in.map(|(x, y)| clr_r.contains(x, y)).unwrap_or(false), UiAction::ClearHistoryConfirm);
            draw_pill_btn(c, st, th, exit_r, tr(&lang, "BtnExitApp"), false, false, true, hover_in.map(|(x, y)| exit_r.contains(x, y)).unwrap_or(false), UiAction::ExitApp);
            y += 34.0;
        }
        group_close(c, &mut y);
    }

    if searching && !matched_any {
        c.draw_text(
            tr(&lang, "SettingsSearchEmpty"),
            RectF::new(gx, scroll_area.y + 42.0, gw, 26.0),
            FontRole::Ui115,
            th.text_secondary,
            TextAlign::Center,
            true,
        );
        y = scroll_area.y + 84.0;
    }

    let total_content_h = y - start_y;
    st.settings_max_scroll = (total_content_h - scroll_area.h).max(0.0);
    st.settings_scroll_y = st.settings_scroll_y.clamp(0.0, st.settings_max_scroll);

    st.pop_hit_clip();
    c.pop_clip();
    let sb_scroll = st.settings_scroll_y;
    let sb_max = st.settings_max_scroll;
    let sb_reserve = st.has_right_resize_edge && st.overlay == ActiveOverlay::None;
    draw_scrollbar(
        c,
        st,
        th,
        ScrollbarTarget::Settings,
        scroll_area,
        sb_scroll,
        sb_max,
        hover_pt,
        sb_reserve,
    );
    draw_scroll_to_top_btn(
        c,
        st,
        th,
        ScrollbarTarget::Settings,
        scroll_area,
        sb_scroll,
        sb_max,
        hover_pt,
        sb_reserve,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_customizable_list_section<FLabel, FToggle, FMove>(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    x: f32,
    mut y: f32,
    w: f32,
    title: &str,
    hint_key: Option<&'static str>,
    reset_lbl: &str,
    enabled_order: &[String],
    all_ids: &[&'static str],
    label_of: FLabel,
    make_toggle: FToggle,
    make_move: FMove,
    reset_action: UiAction,
    hover_in: Option<(f32, f32)>,
) -> f32
where
    FLabel: Fn(&str) -> String,
    FToggle: Fn(&'static str) -> UiAction,
    FMove: Fn(&'static str, isize) -> UiAction,
{
    let rst_w = (c.gfx.measure_text_width(reset_lbl, FontRole::Ui115) + 18.0).clamp(58.0, 92.0);
    let rst_r = RectF::new(x + w - rst_w, y, rst_w, 22.0);
    let tip_reserve = if hint_key.is_some() { 22.0 } else { 0.0 };
    let max_title_w = (w - rst_w - 6.0 - tip_reserve).max(40.0);
    let drawn_tw = c.gfx.measure_text_width(title, FontRole::Ui115Med).ceil().min(max_title_w);
    c.draw_text(
        title,
        RectF::new(x + 2.0, y, max_title_w, 22.0),
        FontRole::Ui115Med,
        th.text_primary,
        TextAlign::Left,
        true,
    );
    if let Some(tk) = hint_key {
        draw_help_badge(c, st, th, x + 2.0 + drawn_tw + 5.0, y + 11.0, tk, hover_in);
    }
    draw_pill_btn(
        c,
        st,
        th,
        rst_r,
        reset_lbl,
        false,
        false,
        false,
        hover_in.map(|(hx, hy)| rst_r.contains(hx, hy)).unwrap_or(false),
        reset_action,
    );
    y += 26.0;

    let mut enabled_items: Vec<(&'static str, usize)> = Vec::with_capacity(enabled_order.len());
    for (pos, eid) in enabled_order.iter().enumerate() {
        if let Some(&canon) = all_ids.iter().find(|&&a| a == eid.as_str()) {
            enabled_items.push((canon, pos));
        }
    }
    let mut disabled_items: Vec<&'static str> = Vec::with_capacity(all_ids.len());
    for &id in all_ids {
        if !enabled_items.iter().any(|(c_id, _)| *c_id == id) {
            disabled_items.push(id);
        }
    }

    // Enabled items: full-width sortable rows (check + label + ↑/↓ reorder)
    let enabled_len = enabled_items.len();
    for (id, pos) in enabled_items {
        let row_r = RectF::new(x, y, w, 23.0);
        let row_h = hover_in.map(|(hx, hy)| row_r.contains(hx, hy)).unwrap_or(false);
        c.fill_rounded(
            row_r,
            6.0,
            if row_h { th.card_hover } else { th.card_bg },
        );
        c.stroke_rounded(row_r.inset(0.5), 5.5, 1.0, th.border);

        let btn_area_w = if enabled_len > 1 { 46.0 } else { 6.0 };
        let toggle_r = RectF::new(row_r.x, row_r.y, (row_r.w - btn_area_w).max(40.0), row_r.h);

        let cb_r = RectF::new(row_r.x + 8.0, row_r.y + 4.5, 14.0, 14.0);
        c.fill_rounded(cb_r, 3.5, th.accent);
        draw_icon(c, IconKind::Check, cb_r.inset(2.0), Rgba::new(255, 255, 255, 255));

        let lbl = label_of(id);
        c.draw_text(
            &lbl,
            RectF::new(
                cb_r.x + cb_r.w + 7.0,
                row_r.y,
                (toggle_r.x + toggle_r.w - (cb_r.x + cb_r.w + 9.0)).max(32.0),
                row_r.h,
            ),
            FontRole::Ui105,
            th.text_primary,
            TextAlign::Left,
            true,
        );
        st.push_hit(toggle_r, make_toggle(id), true);

        if enabled_len > 1 {
            let down_r = RectF::new(row_r.x + row_r.w - 22.0, row_r.y + 1.5, 19.0, 20.0);
            let up_r = RectF::new(down_r.x - 21.0, row_r.y + 1.5, 19.0, 20.0);
            if pos > 0 {
                let uh = hover_in.map(|(hx, hy)| up_r.contains(hx, hy)).unwrap_or(false);
                draw_icon_btn(c, st, th, up_r, IconKind::ArrowUp, false, false, uh, make_move(id, -1));
            }
            if pos + 1 < enabled_len {
                let dh = hover_in.map(|(hx, hy)| down_r.contains(hx, hy)).unwrap_or(false);
                draw_icon_btn(
                    c,
                    st,
                    th,
                    down_r,
                    IconKind::ArrowDown,
                    false,
                    false,
                    dh,
                    make_move(id, 1),
                );
            }
        }
        y += 25.0;
    }

    // Disabled candidate items: ultra-compact 2-column grid (saves ~50% vertical space & easy to scan!)
    if !disabled_items.is_empty() {
        let cols = if w >= 240.0 { 2 } else { 1 };
        let col_gap = 5.0;
        let cell_w = if cols == 2 {
            ((w - col_gap) * 0.5).max(80.0)
        } else {
            w
        };
        let cell_h = 22.0;
        for chunk in disabled_items.chunks(cols) {
            for (ci, &id) in chunk.iter().enumerate() {
                let cx = x + ci as f32 * (cell_w + col_gap);
                let cell_r = RectF::new(cx, y, cell_w, cell_h);
                let ch = hover_in.map(|(hx, hy)| cell_r.contains(hx, hy)).unwrap_or(false);
                c.fill_rounded(
                    cell_r,
                    5.5,
                    if ch {
                        th.card_hover
                    } else {
                        th.input_bg
                    },
                );
                c.stroke_rounded(
                    cell_r.inset(0.5),
                    5.0,
                    1.0,
                    if ch {
                        th.accent
                    } else {
                        th.border
                    },
                );
                let cb_r = RectF::new(cell_r.x + 6.0, cell_r.y + 4.5, 13.0, 13.0);
                c.stroke_rounded(cb_r.inset(0.5), 3.0, 1.0, th.text_secondary);
                let lbl = label_of(id);
                c.draw_text(
                    &lbl,
                    RectF::new(
                        cb_r.x + cb_r.w + 5.0,
                        cell_r.y,
                        (cell_r.w - 26.0).max(24.0),
                        cell_r.h,
                    ),
                    FontRole::Ui10,
                    if ch {
                        th.text_primary
                    } else {
                        th.text_secondary
                    },
                    TextAlign::Left,
                    true,
                );
                st.push_hit(cell_r, make_toggle(id), true);
            }
            y += cell_h + 3.0;
        }
    }
    y + 6.0
}

#[allow(clippy::too_many_arguments)]
fn draw_customizable_categories_section(
    c: &Canvas<'_>,
    st: &mut AppState,
    th: &ThemeRuntime,
    lang: &str,
    x: f32,
    mut y: f32,
    w: f32,
    hover_in: Option<(f32, f32)>,
) -> f32 {
    let title = tr(lang, "CategoryCustomizeTitle");
    let add_lbl = tr(lang, "BtnAddCategory");
    let reset_lbl = tr(lang, "BtnResetDefault");

    let rst_w = (c.gfx.measure_text_width(reset_lbl, FontRole::Ui115) + 16.0).clamp(56.0, 88.0);
    let add_w = (c.gfx.measure_text_width(add_lbl, FontRole::Ui115) + 16.0).clamp(50.0, 76.0);
    let btns_total_w = add_w + 5.0 + rst_w;
    let title_avail = w - btns_total_w - 6.0 - 22.0;
    let (add_r, rst_r) = if title_avail >= 64.0 {
        let drawn_tw = c.gfx.measure_text_width(title, FontRole::Ui115Med).ceil().min(title_avail);
        c.draw_text(
            title,
            RectF::new(x + 2.0, y, title_avail, 22.0),
            FontRole::Ui115Med,
            th.text_primary,
            TextAlign::Left,
            true,
        );
        draw_help_badge(
            c,
            st,
            th,
            x + 2.0 + drawn_tw + 5.0,
            y + 11.0,
            "CategoryCustomizeHint",
            hover_in,
        );
        let rr = RectF::new(x + w - rst_w, y, rst_w, 22.0);
        let ar = RectF::new(rr.x - 5.0 - add_w, y, add_w, 22.0);
        (ar, rr)
    } else {
        // Ultra-narrow panel: stack title above action pills so title never overlaps `+ 添加`
        let max_tw = (w - 24.0).max(40.0);
        let drawn_tw = c.gfx.measure_text_width(title, FontRole::Ui115Med).ceil().min(max_tw);
        c.draw_text(
            title,
            RectF::new(x + 2.0, y, max_tw, 20.0),
            FontRole::Ui115Med,
            th.text_primary,
            TextAlign::Left,
            true,
        );
        draw_help_badge(
            c,
            st,
            th,
            x + 2.0 + drawn_tw + 5.0,
            y + 10.0,
            "CategoryCustomizeHint",
            hover_in,
        );
        y += 22.0;
        let rr = RectF::new(x + w - rst_w, y, rst_w, 22.0);
        let ar = RectF::new((rr.x - 5.0 - add_w).max(x), y, add_w, 22.0);
        (ar, rr)
    };
    draw_pill_btn(
        c,
        st,
        th,
        add_r,
        add_lbl,
        false,
        true,
        false,
        hover_in.map(|(hx, hy)| add_r.contains(hx, hy)).unwrap_or(false),
        UiAction::OpenAddCategoryOverlay,
    );
    draw_pill_btn(
        c,
        st,
        th,
        rst_r,
        reset_lbl,
        false,
        false,
        false,
        hover_in.map(|(hx, hy)| rst_r.contains(hx, hy)).unwrap_or(false),
        UiAction::ResetVisibleCategories,
    );
    y += 26.0;

    // Row 0: Pinned "All" category (always visible, user can click ✎ to customize its display label!)
    {
        let all_lbl = st
            .settings_mgr
            .settings
            .resolve_category_label(lang, "all")
            .unwrap_or_else(|| tr(lang, "SidebarFilterAll").to_string());
        let row_r = RectF::new(x, y, w, 24.0);
        c.fill_rounded(row_r, 6.0, th.card_bg);
        c.stroke_rounded(row_r.inset(0.5), 5.5, 1.0, th.border);

        let cb_r = RectF::new(row_r.x + 8.0, row_r.y + 5.0, 14.0, 14.0);
        c.fill_rounded(cb_r, 3.5, th.accent);
        draw_icon(c, IconKind::Check, cb_r.inset(2.0), Rgba::new(255, 255, 255, 255));

        let edit_r = RectF::new(row_r.x + row_r.w - 22.0, row_r.y + 2.0, 19.0, 20.0);
        let eh = hover_in.map(|(hx, hy)| edit_r.contains(hx, hy)).unwrap_or(false);
        draw_icon_btn(
            c,
            st,
            th,
            edit_r,
            IconKind::Edit,
            false,
            false,
            eh,
            UiAction::OpenEditCategoryOverlay("all".to_string()),
        );

        let badge = tr(lang, "CatPinnedBadge");
        let bw = (c.gfx.measure_text_width(badge, FontRole::Ui10) + 10.0).clamp(32.0, 52.0);
        let br = RectF::new(edit_r.x - 4.0 - bw, row_r.y + 4.0, bw, 16.0);
        c.fill_rounded(br, 4.0, th.accent_soft);
        c.draw_text(badge, br, FontRole::Ui10, th.accent, TextAlign::Center, true);

        c.draw_text(
            &all_lbl,
            RectF::new(
                cb_r.x + cb_r.w + 7.0,
                row_r.y,
                (br.x - (cb_r.x + cb_r.w + 11.0)).max(30.0),
                row_r.h,
            ),
            FontRole::Ui105,
            th.text_primary,
            TextAlign::Left,
            true,
        );
        y += 27.0;
    }

    // Build unified ordered list: enabled categories in active order first, then disabled built-ins & custom ones
    let enabled_order = st.settings_mgr.settings.visible_categories.clone();
    let custom_cats = st.settings_mgr.settings.custom_categories.clone();
    let mut rows: Vec<(String, String, Option<String>, bool, bool, usize)> = Vec::new();

    let build_meta = |id: &str| -> Option<(String, Option<String>, bool)> {
        let lbl = st.settings_mgr.settings.resolve_category_label(lang, id)?;
        if let Some(cc) = st.settings_mgr.settings.find_custom_category(id) {
            let mut parts: Vec<String> = Vec::new();
            if cc.normalized_base_type() != "all" {
                if let Some(bt_lbl) = st
                    .settings_mgr
                    .settings
                    .resolve_category_label(lang, cc.normalized_base_type())
                {
                    parts.push(bt_lbl);
                }
            }
            if !cc.match_apps.trim().is_empty() {
                parts.push(cc.match_apps.trim().to_string());
            }
            if !cc.match_keywords.trim().is_empty() {
                parts.push(cc.match_keywords.trim().to_string());
            }
            if !cc.match_tag.trim().is_empty() {
                parts.push(format!("#{}", cc.match_tag.trim()));
            }
            let sub = if parts.is_empty() {
                None
            } else {
                Some(parts.join(" · "))
            };
            Some((lbl, sub, true))
        } else {
            Some((lbl, None, false))
        }
    };

    for (pos, eid) in enabled_order.iter().enumerate() {
        if let Some((lbl, sub, is_custom)) = build_meta(eid) {
            rows.push((eid.clone(), lbl, sub, is_custom, true, pos));
        }
    }
    for &bid in ALL_CUSTOMIZABLE_CATEGORIES {
        if !rows.iter().any(|r| r.0 == bid) {
            if let Some((lbl, sub, is_custom)) = build_meta(bid) {
                rows.push((bid.to_string(), lbl, sub, is_custom, false, usize::MAX));
            }
        }
    }
    for cc in &custom_cats {
        let key = cc.category_key();
        if !rows.iter().any(|r| r.0 == key) {
            if let Some((lbl, sub, is_custom)) = build_meta(&key) {
                rows.push((key, lbl, sub, is_custom, false, usize::MAX));
            }
        }
    }

    let enabled_len = enabled_order.len();
    let mini_lbl = tr(lang, "CatMinimalBadge");
    let mini_w = (c.gfx.measure_text_width(mini_lbl, FontRole::Ui10) + 10.0).clamp(28.0, 42.0);
    for (id, lbl, sub, is_custom, is_on, pos) in rows {
        // Compute trailing controls width up-front; stack onto a crisp 2nd sub-row on very narrow
        // panes (e.g. 300px Minimal @ 125-140% UI scale) so text NEVER collides with the `极简` pill!
        let mut ctrl_w = 3.0 + 19.0 + 3.0 + mini_w;
        if is_custom {
            ctrl_w += 21.0;
        }
        if is_on && enabled_len > 1 {
            ctrl_w += 42.0;
        }
        let two_row = (w - ctrl_w - 34.0) < 76.0;
        let row_h = if two_row { 44.0 } else { 24.0 };
        let row_r = RectF::new(x, y, w, row_h);
        let row_h_hov = hover_in.map(|(hx, hy)| row_r.contains(hx, hy)).unwrap_or(false);
        c.fill_rounded(
            row_r,
            6.0,
            if row_h_hov {
                th.card_hover
            } else if is_on {
                th.card_bg
            } else {
                th.input_bg
            },
        );
        c.stroke_rounded(
            row_r.inset(0.5),
            5.5,
            1.0,
            th.border,
        );

        let top_band_h = 22.0;
        let cb_y = if two_row { row_r.y + 4.0 } else { row_r.y + 5.0 };
        let cb_r = RectF::new(row_r.x + 8.0, cb_y, 14.0, 14.0);
        if is_on {
            c.fill_rounded(cb_r, 3.5, th.accent);
            draw_icon(c, IconKind::Check, cb_r.inset(2.0), Rgba::new(255, 255, 255, 255));
        } else {
            c.stroke_rounded(cb_r.inset(0.5), 3.0, 1.0, th.text_secondary);
        }

        let toggle_r = if two_row {
            RectF::new(row_r.x, row_r.y, row_r.w, top_band_h)
        } else {
            RectF::new(row_r.x, row_r.y, (row_r.w - ctrl_w - 4.0).max(24.0), row_r.h)
        };
        let display_txt = if let Some(rule_sub) = sub {
            format!("{lbl}  ·  {rule_sub}")
        } else {
            lbl
        };
        let txt_x = cb_r.x + cb_r.w + 7.0;
        let txt_w = (toggle_r.x + toggle_r.w - txt_x - 4.0).max(0.0);
        if txt_w > 4.0 {
            c.draw_text(
                &display_txt,
                RectF::new(txt_x, row_r.y, txt_w, if two_row { top_band_h } else { row_r.h }),
                FontRole::Ui105,
                if is_on {
                    th.text_primary
                } else {
                    th.text_secondary
                },
                TextAlign::Left,
                true,
            );
        }
        // Push row-toggle hit zone FIRST so right-aligned controls pushed afterwards ALWAYS win hit_test!
        st.push_hit(toggle_r, UiAction::ToggleVisibleCategory(id.clone()), true);

        // Right-side controls from right to left: [× Delete (custom only)] [↓] [↑] [✎ Edit] [极简]
        let ctrl_y = if two_row { row_r.y + 22.0 } else { row_r.y + 2.0 };
        let mut rx = row_r.x + row_r.w - 3.0;
        if is_custom {
            rx -= 19.0;
            let del_r = RectF::new(rx, ctrl_y, 19.0, 20.0);
            let dh = hover_in.map(|(hx, hy)| del_r.contains(hx, hy)).unwrap_or(false);
            draw_icon_btn(
                c,
                st,
                th,
                del_r,
                IconKind::Trash,
                false,
                true,
                dh,
                UiAction::DeleteCustomCategory(id.clone()),
            );
            rx -= 2.0;
        }
        if is_on && enabled_len > 1 {
            rx -= 19.0;
            let down_r = RectF::new(rx, ctrl_y, 19.0, 20.0);
            if pos + 1 < enabled_len {
                let dh = hover_in.map(|(hx, hy)| down_r.contains(hx, hy)).unwrap_or(false);
                draw_icon_btn(
                    c,
                    st,
                    th,
                    down_r,
                    IconKind::ArrowDown,
                    false,
                    false,
                    dh,
                    UiAction::MoveVisibleCategory(id.clone(), 1),
                );
            }
            rx -= 21.0;
            let up_r = RectF::new(rx, ctrl_y, 19.0, 20.0);
            if pos > 0 {
                let uh = hover_in.map(|(hx, hy)| up_r.contains(hx, hy)).unwrap_or(false);
                draw_icon_btn(
                    c,
                    st,
                    th,
                    up_r,
                    IconKind::ArrowUp,
                    false,
                    false,
                    uh,
                    UiAction::MoveVisibleCategory(id.clone(), -1),
                );
            }
            rx -= 2.0;
        }
        rx -= 19.0;
        let edit_r = RectF::new(rx, ctrl_y, 19.0, 20.0);
        let eh = hover_in.map(|(hx, hy)| edit_r.contains(hx, hy)).unwrap_or(false);
        draw_icon_btn(
            c,
            st,
            th,
            edit_r,
            IconKind::Edit,
            false,
            false,
            eh,
            UiAction::OpenEditCategoryOverlay(id.clone()),
        );

        rx -= 3.0 + mini_w;
        let mini_r = RectF::new(rx, ctrl_y + 1.0, mini_w, 18.0);
        let mini_on = st.settings_mgr.settings.is_minimal_rail_category(&id);
        let mini_h = hover_in.map(|(hx, hy)| mini_r.contains(hx, hy)).unwrap_or(false);
        c.fill_rounded(
            mini_r,
            4.5,
            if mini_on {
                th.accent_soft
            } else if mini_h {
                th.card_hover
            } else {
                Rgba::new(0, 0, 0, 0)
            },
        );
        c.stroke_rounded(
            mini_r.inset(0.5),
            4.0,
            1.0,
            if mini_on {
                th.accent.with_alpha_override(190)
            } else if mini_h {
                th.border
            } else {
                th.border.with_alpha_override(125)
            },
        );
        c.draw_text(
            mini_lbl,
            mini_r,
            FontRole::Ui10,
            if mini_on {
                th.accent
            } else if mini_h {
                th.text_primary
            } else {
                th.text_secondary
            },
            TextAlign::Center,
            true,
        );
        st.push_hit(mini_r, UiAction::ToggleMinimalRailCategory(id), true);

        y += row_h + 3.0;
    }
    y + 6.0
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

    // Dedicated Win + V dual-track takeover card right at top of Hotkeys settings (Windows only)
    if st.capabilities.display_server
        == copybox_platform::capabilities::DisplayServerKind::Windows
    {
        let winv_card_r = RectF::new(scroll_area.x + pad, y, w, 52.0);
        if winv_card_r.y + winv_card_r.h >= scroll_area.y - 20.0
            && winv_card_r.y <= scroll_area.y + scroll_area.h + 20.0
        {
            c.fill_rounded(
                winv_card_r,
                8.0,
                if s.takeover_win_v {
                    th.accent_soft
                } else {
                    th.card_bg
                },
            );
            c.stroke_rounded(
                winv_card_r.inset(0.5),
                8.0,
                1.0,
                if s.takeover_win_v { th.accent } else { th.border },
            );
            draw_toggle_row(
                c,
                st,
                th,
                RectF::new(winv_card_r.x + 6.0, winv_card_r.y + 4.0, (winv_card_r.w - 12.0).max(40.0), 26.0),
                tr(&lang, "TakeoverWinVCheck"),
                s.takeover_win_v,
                hover_in,
                UiAction::ToggleTakeoverWinV,
            );
            c.draw_text(
                tr(&lang, "TakeoverWinVHint"),
                RectF::new(winv_card_r.x + 10.0, winv_card_r.y + 31.0, (winv_card_r.w - 20.0).max(40.0), 16.0),
                FontRole::Ui10,
                th.text_secondary,
                TextAlign::Left,
                true,
            );
        }
        y += 60.0;
    }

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
    let sb_scroll = st.hotkeys_scroll_y;
    let sb_max = st.hotkeys_max_scroll;
    let sb_reserve = st.has_right_resize_edge && st.overlay == ActiveOverlay::None;
    draw_scrollbar(
        c,
        st,
        th,
        ScrollbarTarget::Hotkeys,
        scroll_area,
        sb_scroll,
        sb_max,
        hover_pt,
        sb_reserve,
    );
}

fn draw_qr_matrix(c: &Canvas<'_>, qr: &copybox_core::qrcode::QrMatrix, qr_box: RectF) {
    let quiet = 4;
    let total = (qr.size + quiet * 2) as f32;
    let cell = (qr_box.w.min(qr_box.h) - 8.0).max(1.0) / total;
    let ox = qr_box.x + (qr_box.w - total * cell) * 0.5;
    let oy = qr_box.y + (qr_box.h - total * cell) * 0.5;
    let dark = Rgba::new(0x11, 0x11, 0x14, 255);
    for row in 0..qr.size {
        let mut col = 0;
        while col < qr.size {
            if !qr.get(row, col) {
                col += 1;
                continue;
            }
            let run_start = col;
            while col < qr.size && qr.get(row, col) {
                col += 1;
            }
            let run_len = (col - run_start) as f32;
            c.fill_rect(
                RectF::new(
                    ox + (run_start + quiet) as f32 * cell,
                    oy + (row + quiet) as f32 * cell,
                    run_len * cell + 0.35,
                    cell + 0.35,
                ),
                dark,
            );
        }
    }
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

    let modal_th_owned;
    let th = if th.canvas_bg.a < 200 {
        modal_th_owned = ThemeRuntime::from_spec(th.spec, "Default", 0.96);
        &modal_th_owned
    } else {
        th
    };

    // Dim backdrop (catches clicks outside modal; respects 12px rounded corners on Centered/Cursor
    // and bottom-only 12px corners on Top-Docked Sidebar so no dark square corners bleed out).
    if st.settings_mgr.settings.is_sidebar_top_dock() {
        c.fill_bottom_rounded(bounds, 12.0, Rgba::new(0, 0, 0, 140));
    } else if st.settings_mgr.settings.is_sidebar_mode() {
        c.fill_rect(bounds, Rgba::new(0, 0, 0, 140));
    } else {
        c.fill_rounded(bounds, 12.0, Rgba::new(0, 0, 0, 140));
    }
    st.push_hit(bounds, UiAction::OverlayCancel, false);

    let clamp_modal = |avail: f32, pad: f32, pref_min: f32, max_v: f32| -> f32 {
        let hard_max = (avail - 8.0).max(120.0);
        let hi = max_v.min(hard_max);
        let lo = pref_min.min(hi);
        (avail - pad).clamp(lo, hi)
    };

    let lang = st.lang().to_string();
    match ov {
        ActiveOverlay::LanSync => {
            let ui_sc = c.gfx.ui_font_scale.clamp(1.0, 1.25);
            let mw = clamp_modal(bounds.w, 28.0, 276.0, 344.0);
            let row_h = (26.0 * ui_sc).round().clamp(26.0, 31.0);
            let sec_h = (48.0 + row_h).round();
            let fixed_chrome_h = 60.0 + 8.0 + 18.0 + 6.0 + sec_h + 10.0 + 28.0 + 6.0 + 28.0 + 14.0;
            let qr_cap = (bounds.h - fixed_chrome_h - 16.0).clamp(64.0, 156.0);
            let qr_box_s = if bounds.h < 470.0 {
                128.0_f32.min(qr_cap)
            } else if bounds.h < 530.0 {
                144.0_f32.min(qr_cap)
            } else {
                156.0_f32.min(qr_cap)
            };
            let mh = (fixed_chrome_h + qr_box_s).min((bounds.h - 8.0).max(180.0));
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
                RectF::new(mr.x + 16.0, mr.y + 12.0, mw - 32.0, 22.0),
                FontRole::Title13Semi,
                th.text_primary,
                TextAlign::Center,
                true,
            );
            c.draw_text(
                tr(&lang, "LanSyncSubTitle"),
                RectF::new(mr.x + 16.0, mr.y + 35.0, mw - 32.0, 16.0),
                FontRole::Ui105,
                th.text_secondary,
                TextAlign::Center,
                true,
            );

            // Render crisp QR vector matrix inside white frame
            let qr_y = mr.y + 58.0;
            let qr_box = RectF::new(mr.x + (mw - qr_box_s) * 0.5, qr_y, qr_box_s, qr_box_s);
            c.fill_rounded(qr_box, 10.0, Rgba::new(255, 255, 255, 255));
            if let Some(ref qr) = st.lan_qr {
                draw_qr_matrix(c, qr, qr_box);
            }

            let url_y = qr_y + qr_box_s + 8.0;
            let url_str = st
                .lan_server
                .as_ref()
                .map(|s| s.pairing_url())
                .unwrap_or_else(|| st.lan_status.clone());
            c.draw_text(
                &url_str,
                RectF::new(mr.x + 14.0, url_y, mw - 28.0, 18.0),
                FontRole::Mono10,
                th.accent,
                TextAlign::Center,
                true,
            );

            // Access Key card: supports pinning current random key, custom key, or switching back to random
            let sec_y = url_y + 24.0;
            let sec_r = RectF::new(mr.x + 14.0, sec_y, mw - 28.0, sec_h);
            c.fill_rounded(sec_r, 8.0, th.card_bg);
            c.stroke_rounded(sec_r.inset(0.5), 8.0, 1.0, th.border);

            let saved_fixed = st.settings_mgr.settings.lan_fixed_token.clone();
            let is_fixed = !saved_fixed.is_empty();
            let tok_state = st.lan_token_input.clone();
            let tok_trimmed = tok_state.text.trim();
            let active_tok = st
                .lan_server
                .as_ref()
                .map(|s| s.session_token.as_str())
                .or_else(|| url_str.rsplit("?t=").next().filter(|s| *s != url_str))
                .unwrap_or(saved_fixed.as_str());
            let is_dirty = !tok_trimmed.is_empty() && !active_tok.is_empty() && tok_trimmed != active_tok;

            let badge_txt = tr(
                &lang,
                if is_fixed {
                    "LanTokenBadgeFixed"
                } else {
                    "LanTokenBadgeRandom"
                },
            );
            let badge_w =
                (c.gfx.measure_text_width(badge_txt, FontRole::Ui10) + 14.0).clamp(46.0, 96.0);
            let badge_r = RectF::new(sec_r.x + sec_r.w - 8.0 - badge_w, sec_y + 6.0, badge_w, 16.0);
            c.draw_text(
                tr(&lang, "LanTokenLabel"),
                RectF::new(sec_r.x + 9.0, sec_y + 6.0, sec_r.w - badge_w - 22.0, 16.0),
                FontRole::Ui105,
                th.text_primary,
                TextAlign::Left,
                true,
            );
            c.fill_rounded(
                badge_r,
                8.0,
                if is_fixed { th.accent_soft } else { th.input_bg },
            );
            c.stroke_rounded(
                badge_r.inset(0.5),
                8.0,
                1.0,
                if is_fixed {
                    th.accent.with_alpha_override(120)
                } else {
                    th.border
                },
            );
            c.draw_text(
                badge_txt,
                badge_r,
                FontRole::Ui10,
                if is_fixed {
                    th.accent
                } else {
                    th.text_secondary
                },
                TextAlign::Center,
                true,
            );

            let row_y = sec_y + 26.0;
            let gap = 5.0;
            let fix_label = tr(
                &lang,
                if is_fixed || is_dirty {
                    "LanTokenBtnSave"
                } else {
                    "LanTokenBtnFix"
                },
            );
            let rand_label = tr(&lang, "LanTokenBtnRandom");
            let btn_fix_w =
                (c.gfx.measure_text_width(fix_label, FontRole::Ui115Med) + 18.0).clamp(48.0, 68.0);
            let btn_rand_w =
                (c.gfx.measure_text_width(rand_label, FontRole::Ui115) + 18.0).clamp(46.0, 66.0);
            let in_x = sec_r.x + 8.0;
            let in_w = (sec_r.w - 16.0 - btn_fix_w - btn_rand_w - gap * 2.0).max(80.0);
            let tok_r = RectF::new(in_x, row_y, in_w, row_h);
            draw_text_input(
                c,
                st,
                th,
                tok_r,
                FocusedField::LanToken,
                &tok_state,
                tr(&lang, "LanTokenPlaceholder"),
                None,
                false,
            );

            let fix_r = RectF::new(in_x + in_w + gap, row_y, btn_fix_w, row_h);
            draw_pill_btn(
                c,
                st,
                th,
                fix_r,
                fix_label,
                !is_fixed && !is_dirty,
                is_dirty,
                false,
                hover_pt.map(|(x, y)| fix_r.contains(x, y)).unwrap_or(false),
                UiAction::LanSaveFixedToken,
            );

            let rand_r = RectF::new(fix_r.x + btn_fix_w + gap, row_y, btn_rand_w, row_h);
            draw_pill_btn(
                c,
                st,
                th,
                rand_r,
                rand_label,
                false,
                false,
                false,
                hover_pt.map(|(x, y)| rand_r.contains(x, y)).unwrap_or(false),
                UiAction::LanResetRandomToken,
            );

            c.draw_text(
                tr(
                    &lang,
                    if is_fixed {
                        "LanTokenHintFixed"
                    } else {
                        "LanTokenHintRandom"
                    },
                ),
                RectF::new(sec_r.x + 9.0, row_y + row_h + 3.0, sec_r.w - 18.0, 16.0),
                FontRole::Ui10,
                th.text_secondary,
                TextAlign::Left,
                true,
            );

            let btn_y1 = sec_y + sec_h + 10.0;
            let copy_r = RectF::new(mr.x + 14.0, btn_y1, mw - 28.0, 28.0);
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
            let btn_y2 = btn_y1 + 34.0;
            let hw = (mw - 36.0) * 0.5;
            let hide_r = RectF::new(mr.x + 14.0, btn_y2, hw, 28.0);
            let stop_r = RectF::new(mr.x + 22.0 + hw, btn_y2, hw, 28.0);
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
            let mw = clamp_modal(bounds.w, 36.0, 260.0, 324.0);
            let mh = 250.0_f32.min((bounds.h - 8.0).max(180.0));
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
            let mw = clamp_modal(bounds.w, 36.0, 260.0, 324.0);
            let mh = 244.0_f32.min((bounds.h - 8.0).max(180.0));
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
        ActiveOverlay::RenameCard => {
            let mw = clamp_modal(bounds.w, 36.0, 260.0, 364.0);
            let mh = 166.0_f32.min((bounds.h - 8.0).max(144.0));
            let mr = RectF::new(
                bounds.x + (bounds.w - mw) * 0.5,
                bounds.y + (bounds.h - mh) * 0.5,
                mw,
                mh,
            );
            c.fill_rounded(mr, 12.0, th.spec.surface.with_alpha(252));
            c.stroke_rounded(mr.inset(0.5), 12.0, 1.0, th.border);
            st.push_hit(mr, UiAction::FocusField(FocusedField::None), false);

            let pad = 16.0;
            let iw = mw - pad * 2.0;

            let close_r = RectF::new(mr.x + mw - pad - 22.0, mr.y + 12.0, 22.0, 22.0);
            draw_icon_btn(
                c,
                st,
                th,
                close_r,
                IconKind::Close,
                false,
                false,
                hover_pt.map(|(x, y)| close_r.contains(x, y)).unwrap_or(false),
                UiAction::OverlayCancel,
            );
            c.draw_text(
                tr(&lang, "RenameCardTitle"),
                RectF::new(mr.x + pad, mr.y + 12.0, (close_r.x - mr.x - pad - 8.0).max(80.0), 22.0),
                FontRole::Title13Semi,
                th.text_primary,
                TextAlign::Left,
                true,
            );

            let input_state = st.rename_card_input.clone();
            draw_text_input(
                c,
                st,
                th,
                RectF::new(mr.x + pad, mr.y + 46.0, iw, 32.0),
                FocusedField::RenameCardInput,
                &input_state,
                tr(&lang, "RenameCardPlaceholder"),
                None,
                false,
            );

            c.draw_text(
                tr(&lang, "RenameCardHint"),
                RectF::new(mr.x + pad, mr.y + 84.0, iw, 28.0),
                FontRole::Ui10,
                th.text_secondary,
                TextAlign::Left,
                false,
            );

            let by = mr.y + mh - 42.0;
            let bh = 28.0;
            let clear_lbl = tr(&lang, "RenameBtnClear");
            let cancel_lbl = tr(&lang, "BtnCancel");
            let save_lbl = tr(&lang, "RenameBtnSave");
            let mut clear_w = (c.gfx.measure_text_width(clear_lbl, FontRole::Ui115Med) + 20.0).clamp(58.0, 88.0);
            let mut cancel_w = (c.gfx.measure_text_width(cancel_lbl, FontRole::Ui115Med) + 20.0).clamp(54.0, 78.0);
            let mut save_w = (c.gfx.measure_text_width(save_lbl, FontRole::Ui115Med) + 24.0).clamp(58.0, 86.0);
            let gap = 6.0;
            if clear_w + cancel_w + save_w + gap * 2.0 > iw {
                let scale = ((iw - gap * 2.0) / (clear_w + cancel_w + save_w)).clamp(0.55, 1.0);
                clear_w = (clear_w * scale).floor().max(48.0);
                cancel_w = (cancel_w * scale).floor().max(42.0);
                save_w = (iw - gap * 2.0 - clear_w - cancel_w).max(46.0);
            }

            let clear_r = RectF::new(mr.x + pad, by, clear_w, bh);
            let save_r = RectF::new(mr.x + mw - pad - save_w, by, save_w, bh);
            let cancel_r = RectF::new(save_r.x - gap - cancel_w, by, cancel_w, bh);

            draw_pill_btn(
                c,
                st,
                th,
                clear_r,
                clear_lbl,
                false,
                false,
                false,
                hover_pt.map(|(x, y)| clear_r.contains(x, y)).unwrap_or(false),
                UiAction::RenameCardClear,
            );
            draw_pill_btn(
                c,
                st,
                th,
                cancel_r,
                cancel_lbl,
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
                save_lbl,
                false,
                true,
                false,
                hover_pt.map(|(x, y)| save_r.contains(x, y)).unwrap_or(false),
                UiAction::RenameCardSave,
            );
        }
        ActiveOverlay::EditCard => {
            let mw = clamp_modal(bounds.w, 24.0, 292.0, 620.0);
            let mh = clamp_modal(bounds.h, 28.0, 320.0, 480.0);
            let mr = RectF::new(
                bounds.x + (bounds.w - mw) * 0.5,
                bounds.y + (bounds.h - mh) * 0.5,
                mw,
                mh,
            );
            c.fill_rounded(mr, 12.0, th.spec.surface.with_alpha(252));
            c.stroke_rounded(mr.inset(0.5), 12.0, 1.0, th.border);
            st.push_hit(mr, UiAction::FocusField(FocusedField::None), false);

            let pad = 14.0;
            let iw = mw - pad * 2.0;

            // Header: title + live line/char stats + close button
            let close_r = RectF::new(mr.x + mw - pad - 22.0, mr.y + 11.0, 22.0, 22.0);
            draw_icon_btn(
                c,
                st,
                th,
                close_r,
                IconKind::Close,
                false,
                false,
                hover_pt.map(|(x, y)| close_r.contains(x, y)).unwrap_or(false),
                UiAction::OverlayCancel,
            );
            let stats_txt = tr_fmt2(
                &lang,
                "EditStatsFormat",
                st.edit_body_input.line_count(),
                st.edit_body_input.char_count(),
            );
            let stats_w = (c.gfx.measure_text_width(&stats_txt, FontRole::Mono10) + 6.0).min(126.0);
            c.draw_text(
                &stats_txt,
                RectF::new(close_r.x - stats_w - 6.0, mr.y + 11.0, stats_w, 22.0),
                FontRole::Mono10,
                th.text_secondary,
                TextAlign::Right,
                true,
            );
            let title_w = (close_r.x - stats_w - 14.0 - (mr.x + pad)).max(80.0);
            c.draw_text(
                tr(&lang, "EditCardTitle"),
                RectF::new(mr.x + pad, mr.y + 11.0, title_w, 22.0),
                FontRole::Title13Semi,
                th.text_primary,
                TextAlign::Left,
                true,
            );

            // Optional custom summary / title input
            let sum_y = mr.y + 40.0;
            let sum_state = st.edit_summary_input.clone();
            draw_text_input(
                c,
                st,
                th,
                RectF::new(mr.x + pad, sum_y, iw, 28.0),
                FocusedField::EditCardSummary,
                &sum_state,
                tr(&lang, "EditSummaryPlaceholder"),
                None,
                false,
            );

            // Quick transform toolbar (4 weight-tuned pills so zero labels truncate even at 320px!)
            let tb_y = sum_y + 34.0;
            let tb_h = 24.0;
            let tb_gap = 4.0;
            let avail_tb = (iw - tb_gap * 3.0).max(200.0);
            let tb_defs: [(&str, f32, UiAction); 4] = [
                (tr(&lang, "EditBtnFormatJson"), 0.295, UiAction::EditCardFormatJson),
                (tr(&lang, "EditBtnStripBlanks"), 0.195, UiAction::EditCardStripBlanks),
                (tr(&lang, "EditBtnTrimLines"), 0.275, UiAction::EditCardTrimLines),
                (tr(&lang, "EditBtnRestore"), 0.235, UiAction::EditCardRestore),
            ];
            let mut tbx = mr.x + pad;
            for (i, (lbl, weight, act)) in tb_defs.into_iter().enumerate() {
                let bw = if i == 3 {
                    (mr.x + mw - pad - tbx).max(40.0)
                } else {
                    (avail_tb * weight).round()
                };
                let r = RectF::new(tbx, tb_y, bw, tb_h);
                draw_pill_btn(
                    c,
                    st,
                    th,
                    r,
                    lbl,
                    false,
                    false,
                    false,
                    hover_pt.map(|(x, y)| r.contains(x, y)).unwrap_or(false),
                    act,
                );
                tbx += bw + tb_gap;
            }

            // Bottom action bar (1-row on >= 440px wide, clean 2-row on narrow Compact)
            let wide_footer = mw >= 440.0;
            let footer_h = if wide_footer { 40.0 } else { 68.0 };
            let ed_y = tb_y + tb_h + 8.0;
            let ed_h = (mr.y + mh - footer_h - ed_y - 6.0).max(110.0);
            let ed_r = RectF::new(mr.x + pad, ed_y, iw, ed_h);
            let ed_role = if st.edit_card_is_code {
                FontRole::Mono11
            } else {
                FontRole::Ui12
            };
            draw_multiline_editor(c, st, th, ed_r, ed_role, hover_pt);

            let lbl_cancel = tr(&lang, "BtnCancel");
            let lbl_new = tr(&lang, "EditBtnSaveAsNew");
            let lbl_save = tr(&lang, "EditBtnSave");
            let lbl_paste = tr(&lang, "EditBtnSavePaste");

            if wide_footer {
                let by = mr.y + mh - 38.0;
                let bh = 28.0;
                let cancel_w = (c.gfx.measure_text_width(lbl_cancel, FontRole::Ui115Med) + 24.0).clamp(58.0, 90.0);
                let paste_w = (c.gfx.measure_text_width(lbl_paste, FontRole::Ui115Med) + 24.0).clamp(88.0, 140.0);
                let save_w = (c.gfx.measure_text_width(lbl_save, FontRole::Ui115Med) + 22.0).clamp(82.0, 130.0);
                let new_w = (c.gfx.measure_text_width(lbl_new, FontRole::Ui115Med) + 22.0).clamp(76.0, 120.0);
                let cancel_r = RectF::new(mr.x + pad, by, cancel_w, bh);
                let paste_r = RectF::new(mr.x + mw - pad - paste_w, by, paste_w, bh);
                let save_r = RectF::new(paste_r.x - 6.0 - save_w, by, save_w, bh);
                let new_r = RectF::new(save_r.x - 6.0 - new_w, by, new_w, bh);

                draw_pill_btn(
                    c,
                    st,
                    th,
                    cancel_r,
                    lbl_cancel,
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
                    new_r,
                    lbl_new,
                    false,
                    false,
                    false,
                    hover_pt.map(|(x, y)| new_r.contains(x, y)).unwrap_or(false),
                    UiAction::EditCardSaveAsNew,
                );
                draw_pill_btn(
                    c,
                    st,
                    th,
                    save_r,
                    lbl_save,
                    true,
                    false,
                    false,
                    hover_pt.map(|(x, y)| save_r.contains(x, y)).unwrap_or(false),
                    UiAction::EditCardSave,
                );
                draw_pill_btn(
                    c,
                    st,
                    th,
                    paste_r,
                    lbl_paste,
                    false,
                    true,
                    false,
                    hover_pt.map(|(x, y)| paste_r.contains(x, y)).unwrap_or(false),
                    UiAction::EditCardSaveAndPaste,
                );
            } else {
                let bh = 26.0;
                let gap = 6.0;
                let hw = (iw - gap) * 0.5;
                let y1 = mr.y + mh - 66.0;
                let y2 = mr.y + mh - 36.0;

                let cancel_r = RectF::new(mr.x + pad, y1, hw, bh);
                let new_r = RectF::new(mr.x + pad + hw + gap, y1, hw, bh);
                let save_r = RectF::new(mr.x + pad, y2, hw, bh);
                let paste_r = RectF::new(mr.x + pad + hw + gap, y2, hw, bh);

                draw_pill_btn(
                    c,
                    st,
                    th,
                    cancel_r,
                    lbl_cancel,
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
                    new_r,
                    lbl_new,
                    false,
                    false,
                    false,
                    hover_pt.map(|(x, y)| new_r.contains(x, y)).unwrap_or(false),
                    UiAction::EditCardSaveAsNew,
                );
                draw_pill_btn(
                    c,
                    st,
                    th,
                    save_r,
                    lbl_save,
                    true,
                    false,
                    false,
                    hover_pt.map(|(x, y)| save_r.contains(x, y)).unwrap_or(false),
                    UiAction::EditCardSave,
                );
                draw_pill_btn(
                    c,
                    st,
                    th,
                    paste_r,
                    lbl_paste,
                    false,
                    true,
                    false,
                    hover_pt.map(|(x, y)| paste_r.contains(x, y)).unwrap_or(false),
                    UiAction::EditCardSaveAndPaste,
                );
            }
        }
        ActiveOverlay::EditSnippet => {
            let mw = clamp_modal(bounds.w, 24.0, 296.0, 600.0);
            let mh = clamp_modal(bounds.h, 28.0, 396.0, 536.0);
            let mr = RectF::new(
                bounds.x + (bounds.w - mw) * 0.5,
                bounds.y + (bounds.h - mh) * 0.5,
                mw,
                mh,
            );
            c.fill_rounded(mr, 12.0, th.spec.surface.with_alpha(252));
            c.stroke_rounded(mr.inset(0.5), 12.0, 1.0, th.border);
            st.push_hit(mr, UiAction::FocusField(FocusedField::None), false);

            let pad = 14.0;
            let iw = mw - pad * 2.0;

            // Header: title + live stats + close
            let close_r = RectF::new(mr.x + mw - pad - 22.0, mr.y + 11.0, 22.0, 22.0);
            draw_icon_btn(
                c,
                st,
                th,
                close_r,
                IconKind::Close,
                false,
                false,
                hover_pt.map(|(x, y)| close_r.contains(x, y)).unwrap_or(false),
                UiAction::OverlayCancel,
            );
            let stats_txt = tr_fmt2(
                &lang,
                "EditStatsFormat",
                st.edit_body_input.line_count(),
                st.edit_body_input.char_count(),
            );
            let stats_w = (c.gfx.measure_text_width(&stats_txt, FontRole::Mono10) + 6.0).min(126.0);
            c.draw_text(
                &stats_txt,
                RectF::new(close_r.x - stats_w - 6.0, mr.y + 11.0, stats_w, 22.0),
                FontRole::Mono10,
                th.text_secondary,
                TextAlign::Right,
                true,
            );
            let modal_title = if st.edit_snippet_id.is_some() {
                tr(&lang, "SnippetModalEditTitle")
            } else {
                tr(&lang, "SnippetModalNewTitle")
            };
            let title_w = (close_r.x - stats_w - 14.0 - (mr.x + pad)).max(80.0);
            c.draw_text(
                modal_title,
                RectF::new(mr.x + pad, mr.y + 11.0, title_w, 22.0),
                FontRole::Title13Semi,
                th.text_primary,
                TextAlign::Left,
                true,
            );

            // Row 1: Snippet Title
            let r1_y = mr.y + 40.0;
            let title_s = st.edit_snippet_title.clone();
            draw_text_input(
                c,
                st,
                th,
                RectF::new(mr.x + pad, r1_y, iw, 28.0),
                FocusedField::SnippetTitle,
                &title_s,
                tr(&lang, "SnippetTitlePlaceholder"),
                None,
                false,
            );

            // Row 2: Folder (55%) + Alias (45%)
            let r2_y = r1_y + 34.0;
            let f_gap = 6.0;
            let folder_w = ((iw - f_gap) * 0.55).round();
            let alias_w = (iw - f_gap - folder_w).max(80.0);
            let folder_s = st.edit_snippet_folder.clone();
            let alias_s = st.edit_snippet_alias.clone();
            draw_text_input(
                c,
                st,
                th,
                RectF::new(mr.x + pad, r2_y, folder_w, 28.0),
                FocusedField::SnippetFolder,
                &folder_s,
                tr(&lang, "SnippetFolderPlaceholder"),
                None,
                false,
            );
            draw_text_input(
                c,
                st,
                th,
                RectF::new(mr.x + pad + folder_w + f_gap, r2_y, alias_w, 28.0),
                FocusedField::SnippetAlias,
                &alias_s,
                tr(&lang, "SnippetAliasPlaceholder"),
                None,
                false,
            );

            // Live alias conflict warning / expander status + 1-click Enable or Prefix switch!
            let hint_y = r2_y + 31.0;
            let norm_alias = st.normalize_snippet_alias(&alias_s.text);
            let prefix = st.effective_expander_prefix().to_string();
            let expander_on = st.settings_mgr.settings.enable_text_expander;
            let non_ascii_alias = !norm_alias.is_empty()
                && !copybox_core::expander::is_valid_expander_alias(&norm_alias);

            // Right-side compact action pill: "Enable Now" when expander is off, or "Prefix ;;" quick switcher when on
            let right_pill_text = if !expander_on {
                tr(&lang, "SnippetExpanderEnableNow").to_string()
            } else {
                tr_fmt1(&lang, "SnippetExpanderPrefixCycleFmt", &prefix)
            };
            let right_pill_w =
                (c.gfx.measure_text_width(&right_pill_text, FontRole::Ui10) + 14.0).clamp(52.0, 96.0);
            let right_pill_r = RectF::new(mr.x + mw - pad - right_pill_w, hint_y - 1.0, right_pill_w, 18.0);
            let right_pill_hov = hover_pt
                .map(|(x, y)| right_pill_r.contains(x, y))
                .unwrap_or(false);
            let (rp_bg, rp_border, rp_fg, rp_act) = if !expander_on {
                (
                    if right_pill_hov {
                        th.accent
                    } else {
                        th.accent_soft
                    },
                    th.accent,
                    if right_pill_hov {
                        Rgba::new(255, 255, 255, 255)
                    } else {
                        th.accent
                    },
                    UiAction::ToggleTextExpander,
                )
            } else {
                (
                    if right_pill_hov {
                        th.card_hover
                    } else {
                        th.card_bg
                    },
                    th.border,
                    th.text_secondary,
                    UiAction::CycleTextExpanderPrefix,
                )
            };
            c.fill_rounded(right_pill_r, 5.0, rp_bg);
            c.stroke_rounded(right_pill_r.inset(0.5), 4.5, 1.0, rp_border);
            c.draw_text(
                &right_pill_text,
                right_pill_r,
                FontRole::Ui10,
                rp_fg,
                TextAlign::Center,
                true,
            );
            st.push_hit(right_pill_r, rp_act, true);

            let warn_col = if th.spec.is_light {
                Rgba::new(0xB4, 0x53, 0x09, 255)
            } else {
                Rgba::new(0xFB, 0xBF, 0x24, 255)
            };
            let (hint_text, hint_col) = if let Some(conflict_name) =
                st.find_conflicting_snippet_alias(&alias_s.text, st.edit_snippet_id)
            {
                (
                    tr_fmt1(&lang, "SnippetAliasConflictLiveFmt", conflict_name),
                    th.danger,
                )
            } else if non_ascii_alias {
                (tr(&lang, "SnippetAliasNonAsciiWarn").to_string(), warn_col)
            } else if !expander_on {
                if !norm_alias.is_empty() {
                    (
                        tr_fmt2(&lang, "SnippetExpanderOffWarnFmt", &prefix, &norm_alias),
                        warn_col,
                    )
                } else {
                    (
                        tr(&lang, "SnippetExpanderOffEmptyWarn").to_string(),
                        warn_col,
                    )
                }
            } else if !norm_alias.is_empty() {
                (
                    tr_fmt2(&lang, "SnippetAliasPreviewFmt", &prefix, &norm_alias),
                    th.accent,
                )
            } else {
                (
                    tr_fmt1(&lang, "SnippetAliasEmptyHintFmt", &prefix),
                    th.text_secondary,
                )
            };
            c.draw_text(
                &hint_text,
                RectF::new(
                    mr.x + pad + 2.0,
                    hint_y,
                    (right_pill_r.x - (mr.x + pad + 6.0)).max(60.0),
                    16.0,
                ),
                FontRole::Ui10,
                hint_col,
                TextAlign::Left,
                true,
            );

            // Row 3: One-click Dynamic Macro Variable Chips
            let r3_y = hint_y + 20.0;
            let chip_h = 22.0;
            let macro_chips: [(&str, &'static str); 6] = [
                (tr(&lang, "SnippetChipDate"), "{{date}}"),
                (tr(&lang, "SnippetChipTime"), "{{time}}"),
                (tr(&lang, "SnippetChipClip"), "{{clipboard}}"),
                (tr(&lang, "SnippetChipCursor"), "{{cursor}}"),
                (
                    tr(&lang, "SnippetChipInput"),
                    if lang == "en-US" {
                        "{{input:Value}}"
                    } else {
                        "{{input:内容}}"
                    },
                ),
                (tr(&lang, "SnippetChipUuid"), "{{uuid}}"),
            ];
            let chip_gap = 4.0;
            let mut mx = mr.x + pad;
            let lbl_text = tr(&lang, "SnippetMacroLabel");
            let lbl_w = c.gfx.measure_text_width(lbl_text, FontRole::Ui10) + 4.0;
            if mw >= 380.0 {
                c.draw_text(
                    lbl_text,
                    RectF::new(mx, r3_y, lbl_w, chip_h),
                    FontRole::Ui10,
                    th.text_secondary,
                    TextAlign::Left,
                    true,
                );
                mx += lbl_w + 2.0;
            }
            let max_mx = mr.x + mw - pad;
            let mut chip_y = r3_y;
            for (clbl, token) in macro_chips {
                let cw = (c.gfx.measure_text_width(clbl, FontRole::Ui115) + 18.0).clamp(42.0, 108.0);
                if mx + cw > max_mx + 1.0 && mx > mr.x + pad + 1.0 {
                    mx = mr.x + pad;
                    chip_y += chip_h + 4.0;
                }
                let cr = RectF::new(mx, chip_y, cw.min(iw), chip_h);
                draw_pill_btn(
                    c,
                    st,
                    th,
                    cr,
                    clbl,
                    false,
                    false,
                    false,
                    hover_pt.map(|(x, y)| cr.contains(x, y)).unwrap_or(false),
                    UiAction::SnippetInsertMacro(token),
                );
                mx += cw + chip_gap;
            }

            // Row 3b: Per-snippet sensitive mask toggle row (Issue #42)
            let mask_y = chip_y + chip_h + 6.0;
            let mask_row_h = 24.0;
            let mask_r = RectF::new(mr.x + pad, mask_y, iw, mask_row_h);
            let mask_on = st.edit_snippet_is_sensitive;
            let mask_hov = hover_pt.map(|(x, y)| mask_r.contains(x, y)).unwrap_or(false);
            c.fill_rounded(
                mask_r,
                6.0,
                if mask_on {
                    if th.spec.is_light {
                        Rgba::new(0xFE, 0xF3, 0xC7, 225)
                    } else {
                        Rgba::new(0x78, 0x35, 0x0F, 95)
                    }
                } else if mask_hov {
                    th.card_hover
                } else {
                    th.card_bg
                },
            );
            c.stroke_rounded(
                mask_r.inset(0.5),
                5.5,
                0.9,
                if mask_on {
                    Rgba::new(0xF5, 0x9E, 0x0B, 145)
                } else {
                    th.border
                },
            );
            let mask_fg = if mask_on {
                if th.spec.is_light {
                    Rgba::new(0xB4, 0x53, 0x09, 255)
                } else {
                    Rgba::new(0xFC, 0xD3, 0x4D, 255)
                }
            } else {
                th.text_secondary
            };
            draw_icon(
                c,
                IconKind::Eye,
                RectF::new(mask_r.x + 8.0, mask_r.y + 5.5, 13.0, 13.0),
                mask_fg,
            );
            let sw_w = 28.0;
            let sw_h = 15.0;
            let sw_r = RectF::new(
                mask_r.x + mask_r.w - sw_w - 7.0,
                mask_r.y + (mask_row_h - sw_h) * 0.5,
                sw_w,
                sw_h,
            );
            c.fill_rounded(
                sw_r,
                sw_h * 0.5,
                if mask_on {
                    Rgba::new(0xF5, 0x9E, 0x0B, 255)
                } else if th.spec.is_light {
                    Rgba::new(0xCB, 0xD5, 0xE1, 255)
                } else {
                    Rgba::new(0x47, 0x55, 0x69, 255)
                },
            );
            let knob_d = 11.0;
            let knob_x = if mask_on {
                sw_r.x + sw_r.w - knob_d - 2.0
            } else {
                sw_r.x + 2.0
            };
            c.fill_circle(
                knob_x + knob_d * 0.5,
                sw_r.y + sw_r.h * 0.5,
                knob_d * 0.5,
                Rgba::new(255, 255, 255, 255),
            );
            let mask_lbl = if mw >= 380.0 {
                tr(&lang, "SnippetSensitiveToggle")
            } else {
                tr(&lang, "SnippetSensitiveToggleShort")
            };
            let mask_lbl_w = (c.gfx.measure_text_width(mask_lbl, FontRole::Ui105) + 4.0)
                .min((sw_r.x - (mask_r.x + 28.0)).max(48.0));
            c.draw_text(
                mask_lbl,
                RectF::new(mask_r.x + 26.0, mask_r.y, mask_lbl_w, mask_row_h),
                FontRole::Ui105,
                if mask_on { mask_fg } else { th.text_primary },
                TextAlign::Left,
                true,
            );
            if mw >= 430.0 {
                let hint_x = mask_r.x + 26.0 + mask_lbl_w + 8.0;
                let hint_w = sw_r.x - hint_x - 8.0;
                if hint_w >= 80.0 {
                    c.draw_text(
                        tr(&lang, "SnippetSensitiveHint"),
                        RectF::new(hint_x, mask_r.y, hint_w, mask_row_h),
                        FontRole::Ui10,
                        th.text_secondary,
                        TextAlign::Left,
                        true,
                    );
                }
            }
            st.push_hit(mask_r, UiAction::EditSnippetToggleSensitive, true);

            // Row 4: Multiline Snippet Body Editor (reuses full IME/drag-select/scroll MultilineTextField!)
            let ed_y = mask_y + mask_row_h + 7.0;
            let footer_h = 42.0;
            let ed_h = (mr.y + mh - footer_h - ed_y - 6.0).max(96.0);
            let ed_r = RectF::new(mr.x + pad, ed_y, iw, ed_h);
            draw_multiline_editor(c, st, th, ed_r, FontRole::Ui12, hover_pt);
            if st.edit_body_input.text.is_empty() && st.focused != FocusedField::EditCardBody {
                c.draw_text(
                    tr(&lang, "SnippetBodyPlaceholder"),
                    RectF::new(ed_r.x + 10.0, ed_r.y + 8.0, ed_r.w - 20.0, 22.0),
                    FontRole::Ui115,
                    th.text_secondary.with_alpha_override(160),
                    TextAlign::Left,
                    true,
                );
            }

            // Row 5: Bottom action buttons [Cancel] ... [Save] [Save & Paste] (shrinks cleanly on narrow modals!)
            let by = mr.y + mh - 38.0;
            let bh = 28.0;
            let lbl_cancel = tr(&lang, "BtnCancel");
            let lbl_save = tr(&lang, "SnippetBtnSave");
            let lbl_paste = tr(&lang, "SnippetBtnSavePaste");
            let mut cancel_w =
                (c.gfx.measure_text_width(lbl_cancel, FontRole::Ui115Med) + 20.0).clamp(50.0, 84.0);
            let mut paste_w =
                (c.gfx.measure_text_width(lbl_paste, FontRole::Ui115Med) + 20.0).clamp(76.0, 128.0);
            let mut save_w =
                (c.gfx.measure_text_width(lbl_save, FontRole::Ui115Med) + 20.0).clamp(64.0, 114.0);
            let total_btn_w = cancel_w + save_w + paste_w + 12.0;
            if total_btn_w > iw {
                let scale = ((iw - 12.0) / (cancel_w + save_w + paste_w)).clamp(0.6, 1.0);
                cancel_w = (cancel_w * scale).floor();
                save_w = (save_w * scale).floor();
                paste_w = (iw - 12.0 - cancel_w - save_w).max(60.0);
            }

            let cancel_r = RectF::new(mr.x + pad, by, cancel_w, bh);
            let paste_r = RectF::new(mr.x + mw - pad - paste_w, by, paste_w, bh);
            let save_r = RectF::new(paste_r.x - 6.0 - save_w, by, save_w, bh);

            draw_pill_btn(
                c,
                st,
                th,
                cancel_r,
                lbl_cancel,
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
                lbl_save,
                true,
                false,
                false,
                hover_pt.map(|(x, y)| save_r.contains(x, y)).unwrap_or(false),
                UiAction::SnippetSave,
            );
            draw_pill_btn(
                c,
                st,
                th,
                paste_r,
                lbl_paste,
                false,
                true,
                false,
                hover_pt.map(|(x, y)| paste_r.contains(x, y)).unwrap_or(false),
                UiAction::SnippetSaveAndPaste,
            );
        }
        ActiveOverlay::CardQrCode => {
            let mw = clamp_modal(bounds.w, 36.0, 248.0, 326.0);
            let mh = 356.0_f32.min((bounds.h - 8.0).max(168.0));
            let mr = RectF::new(
                bounds.x + (bounds.w - mw) * 0.5,
                bounds.y + (bounds.h - mh) * 0.5,
                mw,
                mh,
            );
            c.fill_rounded(mr, 12.0, th.spec.surface.with_alpha(252));
            c.stroke_rounded(mr.inset(0.5), 12.0, 1.0, th.border);
            st.push_hit(mr, UiAction::FocusField(FocusedField::None), false);

            let close_r = RectF::new(mr.x + mw - 36.0, mr.y + 12.0, 22.0, 22.0);
            draw_icon_btn(
                c,
                st,
                th,
                close_r,
                IconKind::Close,
                false,
                false,
                hover_pt.map(|(x, y)| close_r.contains(x, y)).unwrap_or(false),
                UiAction::OverlayCancel,
            );
            let title_key = if st.qr_is_lan_share {
                if st.qr_is_file_share {
                    "QrLanModalTitleFiles"
                } else {
                    "QrLanModalTitleImage"
                }
            } else {
                "QrModalTitle"
            };
            let hint_key = if st.qr_is_lan_share {
                if st.qr_is_file_share {
                    "QrLanModalHintFiles"
                } else {
                    "QrLanModalHintImage"
                }
            } else if st.qr_truncated {
                "QrModalTooLong"
            } else {
                "QrModalHint"
            };
            c.draw_text(
                tr(&lang, title_key),
                RectF::new(mr.x + 16.0, mr.y + 12.0, mw - 56.0, 22.0),
                FontRole::Title13Semi,
                th.text_primary,
                TextAlign::Left,
                true,
            );

            let by = mr.y + mh - 38.0;
            let bh = 28.0;
            let compact_h = mh < 280.0;
            let show_preview = mh >= 276.0;
            let hint_y = mr.y + 34.0;
            let hint_h = if compact_h { 16.0 } else { 28.0 };
            let hint_rect = RectF::new(mr.x + 16.0, hint_y, mw - 32.0, hint_h);
            if compact_h {
                c.draw_text(
                    tr(&lang, hint_key),
                    hint_rect,
                    FontRole::Ui10,
                    th.text_secondary,
                    TextAlign::Left,
                    true,
                );
            } else {
                c.draw_text_wrapped(
                    tr(&lang, hint_key),
                    hint_rect,
                    FontRole::Ui10,
                    th.text_secondary,
                    TextAlign::Left,
                    false,
                );
            }

            let qr_top = hint_y + hint_h + if compact_h { 4.0 } else { 8.0 };
            let prev_reserve = if show_preview { 24.0 } else { 6.0 };
            let qr_zone_h = (by - prev_reserve - qr_top).max(60.0);
            let qr_box_s = qr_zone_h.min(mw - 32.0).min(188.0);
            let qr_y = qr_top + (qr_zone_h - qr_box_s).max(0.0) * 0.5;
            let qr_box = RectF::new(mr.x + (mw - qr_box_s) * 0.5, qr_y, qr_box_s, qr_box_s);
            c.fill_rounded(qr_box, 10.0, Rgba::new(255, 255, 255, 255));
            if let Some(ref qr) = st.qr_matrix {
                draw_qr_matrix(c, qr, qr_box);
            }

            if show_preview {
                let prev_short: String = if !st.qr_preview_label.is_empty() {
                    st.qr_preview_label.clone()
                } else {
                    let prev_one: String = st
                        .qr_text
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ");
                    if prev_one.chars().count() > 44 {
                        format!("{}...", prev_one.chars().take(44).collect::<String>())
                    } else {
                        prev_one
                    }
                };
                c.draw_text(
                    &prev_short,
                    RectF::new(mr.x + 16.0, qr_y + qr_box_s + 4.0, mw - 32.0, 18.0),
                    FontRole::Mono10,
                    th.text_secondary,
                    TextAlign::Center,
                    true,
                );
            }

            let side_pad = 16.0_f32.min((mw - 170.0).max(10.0) * 0.5);
            let gap = 6.0;
            let max_bw = ((mw - side_pad * 2.0 - gap) * 0.5).max(60.0);
            let bw = ((mw - 38.0) * 0.5).max(80.0).min(max_bw);
            let copy_r = RectF::new(mr.x + side_pad, by, bw, bh);
            let done_r = RectF::new(copy_r.x + bw + gap, by, bw, bh);
            draw_pill_btn(
                c,
                st,
                th,
                copy_r,
                tr(
                    &lang,
                    if st.qr_is_lan_share {
                        "QrCopyLinkBtn"
                    } else {
                        "QrCopyContentBtn"
                    },
                ),
                false,
                true,
                false,
                hover_pt.map(|(x, y)| copy_r.contains(x, y)).unwrap_or(false),
                UiAction::QrCopyContent,
            );
            draw_pill_btn(
                c,
                st,
                th,
                done_r,
                tr(
                    &lang,
                    if st.qr_is_lan_share {
                        "QrStopShareBtn"
                    } else {
                        "BtnDone"
                    },
                ),
                false,
                false,
                false,
                hover_pt.map(|(x, y)| done_r.contains(x, y)).unwrap_or(false),
                UiAction::OverlayCancel,
            );
        }
        ActiveOverlay::BackupPassword => {
            let is_export = st.backup_pwd_mode_export;
            let mw = clamp_modal(bounds.w, 32.0, 270.0, 386.0);
            let mh = 196.0_f32.min((bounds.h - 8.0).max(168.0));
            let mr = RectF::new(
                bounds.x + (bounds.w - mw) * 0.5,
                bounds.y + (bounds.h - mh) * 0.5,
                mw,
                mh,
            );
            c.fill_rounded(mr, 12.0, th.spec.surface.with_alpha(252));
            c.stroke_rounded(mr.inset(0.5), 12.0, 1.0, th.border);
            st.push_hit(mr, UiAction::FocusField(FocusedField::None), false);

            let pad = 16.0;
            let iw = mw - pad * 2.0;
            draw_icon(
                c,
                IconKind::Lock,
                RectF::new(mr.x + pad, mr.y + 15.0, 16.0, 16.0),
                th.accent,
            );
            c.draw_text(
                tr(
                    &lang,
                    if is_export {
                        "BackupPwdExportTitle"
                    } else {
                        "BackupPwdImportTitle"
                    },
                ),
                RectF::new(mr.x + pad + 22.0, mr.y + 12.0, iw - 24.0, 22.0),
                FontRole::Title13Semi,
                th.text_primary,
                TextAlign::Left,
                true,
            );
            c.draw_text_wrapped(
                tr(
                    &lang,
                    if is_export {
                        "BackupPwdExportHint"
                    } else {
                        "BackupPwdImportHint"
                    },
                ),
                RectF::new(mr.x + pad, mr.y + 40.0, iw, 34.0),
                FontRole::Ui10,
                th.text_secondary,
                TextAlign::Left,
                false,
            );

            // Display masked bullet dots for password security while keeping real text in state
            let mut masked_state = st.backup_pwd_input.clone();
            if !masked_state.text.is_empty() {
                let len = masked_state.text.chars().count();
                masked_state.text = "•".repeat(len);
            }
            draw_text_input(
                c,
                st,
                th,
                RectF::new(mr.x + pad, mr.y + 82.0, iw, 32.0),
                FocusedField::BackupPassword,
                &masked_state,
                tr(&lang, "BackupPwdPlaceholder"),
                None,
                false,
            );

            let by = mr.y + mh - 42.0;
            let bh = 28.0;
            if st.backup_pwd_busy {
                c.draw_text(
                    tr(&lang, "ToastBackupWorking"),
                    RectF::new(mr.x + pad, by, iw, bh),
                    FontRole::Ui115,
                    th.accent,
                    TextAlign::Center,
                    true,
                );
            } else if is_export {
                let enc_lbl = tr(&lang, "BackupBtnEncrypt");
                let plain_lbl = tr(&lang, "BackupBtnPlain");
                let mut cancel_w = 56.0f32;
                let mut enc_w =
                    (c.gfx.measure_text_width(enc_lbl, FontRole::Ui115Med) + 18.0).clamp(72.0, 118.0);
                let mut plain_w =
                    (c.gfx.measure_text_width(plain_lbl, FontRole::Ui115) + 16.0).clamp(78.0, 128.0);
                if cancel_w + plain_w + enc_w + 12.0 > iw {
                    let scale = ((iw - 12.0) / (cancel_w + plain_w + enc_w)).clamp(0.62, 1.0);
                    cancel_w = (cancel_w * scale).floor().max(44.0);
                    enc_w = (enc_w * scale).floor().max(64.0);
                    plain_w = (iw - 12.0 - cancel_w - enc_w).max(66.0);
                }
                let cancel_r = RectF::new(mr.x + pad, by, cancel_w, bh);
                let enc_r = RectF::new(mr.x + mw - pad - enc_w, by, enc_w, bh);
                let plain_r = RectF::new(enc_r.x - 6.0 - plain_w, by, plain_w, bh);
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
                    plain_r,
                    plain_lbl,
                    false,
                    false,
                    false,
                    hover_pt.map(|(x, y)| plain_r.contains(x, y)).unwrap_or(false),
                    UiAction::BackupPasswordSubmitPlain,
                );
                draw_pill_btn(
                    c,
                    st,
                    th,
                    enc_r,
                    enc_lbl,
                    false,
                    true,
                    false,
                    hover_pt.map(|(x, y)| enc_r.contains(x, y)).unwrap_or(false),
                    UiAction::BackupPasswordSubmitEncrypted,
                );
            } else {
                let dec_lbl = tr(&lang, "BackupBtnDecrypt");
                let dec_w = (c.gfx.measure_text_width(dec_lbl, FontRole::Ui115Med) + 22.0).clamp(90.0, 140.0);
                let cancel_w = 64.0;
                let dec_r = RectF::new(mr.x + mw - pad - dec_w, by, dec_w, bh);
                let cancel_r = RectF::new(dec_r.x - 6.0 - cancel_w, by, cancel_w, bh);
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
                    dec_r,
                    dec_lbl,
                    false,
                    true,
                    false,
                    hover_pt.map(|(x, y)| dec_r.contains(x, y)).unwrap_or(false),
                    UiAction::BackupPasswordSubmitEncrypted,
                );
            }
        }
        ActiveOverlay::ConfirmDelete => {
            let Some(pending) = st.pending_delete_confirm.clone() else {
                return;
            };
            let has_preview = matches!(
                pending,
                PendingDeleteConfirm::PinnedCard { .. } | PendingDeleteConfirm::Snippet { .. }
            );
            let is_mixed_batch = matches!(
                &pending,
                PendingDeleteConfirm::BatchCards { unpinned_ids, .. } if !unpinned_ids.is_empty()
            );
            let mw = clamp_modal(bounds.w, 24.0, 276.0, 412.0);
            let pad = if mw < 240.0 { 12.0 } else { 16.0 };
            let iw = (mw - pad * 2.0).max(100.0);
            let stack_3btn = is_mixed_batch && iw < 252.0;
            let base_mh: f32 = if has_preview {
                196.0
            } else if stack_3btn {
                204.0
            } else {
                170.0
            };
            let mh = base_mh.min((bounds.h - 10.0).max(148.0));
            let mr = RectF::new(
                bounds.x + (bounds.w - mw) * 0.5,
                bounds.y + (bounds.h - mh) * 0.5,
                mw,
                mh,
            );
            c.fill_rounded(mr, 12.0, th.spec.surface.with_alpha(252));
            c.stroke_rounded(mr.inset(0.5), 12.0, 1.0, th.danger.with_alpha_override(155));
            st.push_hit(mr, UiAction::FocusField(FocusedField::None), false);

            draw_icon(
                c,
                IconKind::Shield,
                RectF::new(mr.x + pad, mr.y + 15.0, 16.0, 16.0),
                th.danger,
            );
            let (title, msg, preview_opt): (&str, String, Option<String>) = match &pending {
                PendingDeleteConfirm::PinnedCard { preview, .. } => (
                    tr(&lang, "ConfirmDelPinnedTitle"),
                    tr(&lang, "ConfirmDelPinnedMsg").to_string(),
                    Some(preview.clone()),
                ),
                PendingDeleteConfirm::Snippet { title, .. } => (
                    tr(&lang, "ConfirmDelSnippetTitle"),
                    tr(&lang, "ConfirmDelSnippetMsg").to_string(),
                    Some(title.clone()),
                ),
                PendingDeleteConfirm::BatchCards {
                    all_ids,
                    unpinned_ids,
                    pinned_count,
                } => {
                    let body = if unpinned_ids.is_empty() {
                        tr_fmt1(&lang, "ConfirmDelBatchAllPinnedMsg", all_ids.len())
                    } else {
                        tr_fmt2(
                            &lang,
                            "ConfirmDelBatchMixedMsg",
                            all_ids.len(),
                            *pinned_count,
                        )
                    };
                    (tr(&lang, "ConfirmDelBatchTitle"), body, None)
                }
            };
            c.draw_text(
                title,
                RectF::new(mr.x + pad + 22.0, mr.y + 12.0, (iw - 24.0).max(40.0), 22.0),
                FontRole::Title13Semi,
                th.text_primary,
                TextAlign::Left,
                true,
            );
            c.draw_text_wrapped(
                &msg,
                RectF::new(mr.x + pad, mr.y + 42.0, iw, if has_preview { 44.0 } else { 64.0 }),
                FontRole::Ui115,
                th.text_secondary,
                TextAlign::Left,
                false,
            );

            if let Some(prev) = preview_opt {
                let pr = RectF::new(mr.x + pad, mr.y + 92.0, iw, 34.0);
                c.fill_rounded(pr, 7.0, th.input_bg);
                c.stroke_rounded(pr.inset(0.5), 7.0, 1.0, th.border);
                c.draw_text(
                    &prev,
                    RectF::new(pr.x + 10.0, pr.y, (pr.w - 20.0).max(20.0), pr.h),
                    FontRole::Ui115Med,
                    th.text_primary,
                    TextAlign::Left,
                    true,
                );
            }

            let by = mr.y + mh - 40.0;
            let bh = 28.0;
            match &pending {
                PendingDeleteConfirm::BatchCards {
                    all_ids,
                    unpinned_ids,
                    ..
                } if !unpinned_ids.is_empty() => {
                    let unpin_lbl =
                        tr_fmt1(&lang, "BtnDeleteUnpinnedOnly", unpinned_ids.len());
                    let all_lbl =
                        tr_fmt1(&lang, "BtnDeleteIncludePinned", all_ids.len());
                    let cancel_lbl = tr(&lang, "BtnCancel");
                    if stack_3btn {
                        // Narrow/scaled window: 2-row layout guarantees zero overlap between Cancel & Danger!
                        let row1_y = by - bh - 6.0;
                        let unpin_r = RectF::new(mr.x + pad, row1_y, iw, bh);
                        let half_gap = 6.0;
                        let cancel_w = ((iw - half_gap) * 0.42).floor().max(42.0);
                        let all_w = (iw - half_gap - cancel_w).max(48.0);
                        let cancel_r = RectF::new(mr.x + pad, by, cancel_w, bh);
                        let all_r = RectF::new(cancel_r.x + cancel_w + half_gap, by, all_w, bh);
                        draw_pill_btn(
                            c,
                            st,
                            th,
                            unpin_r,
                            &unpin_lbl,
                            false,
                            true,
                            false,
                            hover_pt.map(|(x, y)| unpin_r.contains(x, y)).unwrap_or(false),
                            UiAction::ConfirmDeleteProceedUnpinnedOnly,
                        );
                        draw_pill_btn(
                            c,
                            st,
                            th,
                            cancel_r,
                            cancel_lbl,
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
                            all_r,
                            &all_lbl,
                            false,
                            false,
                            true,
                            hover_pt.map(|(x, y)| all_r.contains(x, y)).unwrap_or(false),
                            UiAction::ConfirmDeleteProceedAll,
                        );
                    } else {
                        let gap = 6.0;
                        let mut cancel_w =
                            (c.gfx.measure_text_width(cancel_lbl, FontRole::Ui115) + 16.0)
                                .clamp(48.0, 68.0);
                        let mut all_w =
                            (c.gfx.measure_text_width(&all_lbl, FontRole::Ui115) + 16.0)
                                .clamp(78.0, 134.0);
                        let mut unpin_w =
                            (c.gfx.measure_text_width(&unpin_lbl, FontRole::Ui115Med) + 18.0)
                                .clamp(84.0, 146.0);
                        let avail = (iw - gap * 2.0).max(90.0);
                        if cancel_w + all_w + unpin_w > avail {
                            let scale = avail / (cancel_w + all_w + unpin_w);
                            cancel_w = (cancel_w * scale).floor();
                            all_w = (all_w * scale).floor();
                            unpin_w = (avail - cancel_w - all_w).max(24.0);
                        }
                        let cancel_r = RectF::new(mr.x + pad, by, cancel_w, bh);
                        let unpin_r = RectF::new(mr.x + mw - pad - unpin_w, by, unpin_w, bh);
                        let all_r = RectF::new(unpin_r.x - gap - all_w, by, all_w, bh);
                        draw_pill_btn(
                            c,
                            st,
                            th,
                            cancel_r,
                            cancel_lbl,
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
                            all_r,
                            &all_lbl,
                            false,
                            false,
                            true,
                            hover_pt.map(|(x, y)| all_r.contains(x, y)).unwrap_or(false),
                            UiAction::ConfirmDeleteProceedAll,
                        );
                        draw_pill_btn(
                            c,
                            st,
                            th,
                            unpin_r,
                            &unpin_lbl,
                            false,
                            true,
                            false,
                            hover_pt.map(|(x, y)| unpin_r.contains(x, y)).unwrap_or(false),
                            UiAction::ConfirmDeleteProceedUnpinnedOnly,
                        );
                    }
                }
                _ => {
                    let del_lbl = match &pending {
                        PendingDeleteConfirm::BatchCards { all_ids, .. } => {
                            tr_fmt1(&lang, "BtnDeleteIncludePinned", all_ids.len())
                        }
                        _ => tr(&lang, "BtnConfirmForceDelete").to_string(),
                    };
                    let cancel_lbl = tr(&lang, "BtnCancel");
                    let gap = 8.0;
                    let avail = (iw - gap).max(72.0);
                    let mut del_w =
                        (c.gfx.measure_text_width(&del_lbl, FontRole::Ui115Med) + 22.0)
                            .clamp(68.0, 148.0);
                    let mut cancel_w =
                        (c.gfx.measure_text_width(cancel_lbl, FontRole::Ui115) + 20.0)
                            .clamp(52.0, 84.0);
                    if del_w + cancel_w > avail {
                        let scale = avail / (del_w + cancel_w);
                        cancel_w = (cancel_w * scale).floor().max(32.0);
                        del_w = (avail - cancel_w).max(36.0);
                    }
                    let del_r = RectF::new(mr.x + mw - pad - del_w, by, del_w, bh);
                    let cancel_r = RectF::new(del_r.x - gap - cancel_w, by, cancel_w, bh);
                    draw_pill_btn(
                        c,
                        st,
                        th,
                        cancel_r,
                        cancel_lbl,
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
                        del_r,
                        &del_lbl,
                        false,
                        false,
                        true,
                        hover_pt.map(|(x, y)| del_r.contains(x, y)).unwrap_or(false),
                        UiAction::ConfirmDeleteProceedAll,
                    );
                }
            }
        }
        ActiveOverlay::AddAutoRule => {
            let mw = clamp_modal(bounds.w, 32.0, 270.0, 384.0);
            let mh = 364.0_f32.min((bounds.h - 8.0).max(200.0));
            let mr = RectF::new(
                bounds.x + (bounds.w - mw) * 0.5,
                bounds.y + (bounds.h - mh) * 0.5,
                mw,
                mh,
            );
            c.fill_rounded(mr, 12.0, th.spec.surface.with_alpha(252));
            c.stroke_rounded(mr.inset(0.5), 12.0, 1.0, th.border);
            st.push_hit(mr, UiAction::FocusField(FocusedField::None), false);

            let pad = 16.0;
            let iw = mw - pad * 2.0;
            let modal_title = if st.edit_auto_rule_idx.is_some() {
                tr(&lang, "RuleModalEditTitle")
            } else {
                tr(&lang, "RuleModalTitle")
            };
            c.draw_text(
                modal_title,
                RectF::new(mr.x + pad, mr.y + 12.0, iw, 22.0),
                FontRole::Title13Semi,
                th.text_primary,
                TextAlign::Left,
                true,
            );
            let n_s = st.add_rule_name.clone();
            let p_s = st.add_rule_proc.clone();
            let k_s = st.add_rule_keyword.clone();
            let t_s = st.add_rule_tag.clone();
            draw_text_input(
                c,
                st,
                th,
                RectF::new(mr.x + pad, mr.y + 42.0, iw, 28.0),
                FocusedField::RuleName,
                &n_s,
                tr(&lang, "RuleNamePlaceholder"),
                None,
                false,
            );
            draw_text_input(
                c,
                st,
                th,
                RectF::new(mr.x + pad, mr.y + 78.0, iw, 28.0),
                FocusedField::RuleProcess,
                &p_s,
                tr(&lang, "RuleProcPlaceholder"),
                None,
                false,
            );
            draw_text_input(
                c,
                st,
                th,
                RectF::new(mr.x + pad, mr.y + 114.0, iw, 28.0),
                FocusedField::RuleKeyword,
                &k_s,
                tr(&lang, "RuleKeywordPlaceholder"),
                None,
                false,
            );
            c.draw_text(
                tr(&lang, "RuleModalHint"),
                RectF::new(mr.x + pad + 2.0, mr.y + 145.0, iw - 4.0, 16.0),
                FontRole::Ui10,
                th.text_secondary,
                TextAlign::Left,
                true,
            );
            draw_text_input(
                c,
                st,
                th,
                RectF::new(mr.x + pad, mr.y + 165.0, iw, 28.0),
                FocusedField::RuleTag,
                &t_s,
                tr(&lang, "RuleTagPlaceholder"),
                None,
                false,
            );
            draw_toggle_row(
                c,
                st,
                th,
                RectF::new(mr.x + pad, mr.y + 201.0, iw, 28.0),
                tr(&lang, "RuleRegexCheck"),
                st.add_rule_regex,
                hover_pt,
                UiAction::RuleToggleRegex,
            );
            draw_toggle_row(
                c,
                st,
                th,
                RectF::new(mr.x + pad, mr.y + 231.0, iw, 28.0),
                tr(&lang, "RuleCleanUrlCheck"),
                st.add_rule_clean_url,
                hover_pt,
                UiAction::RuleToggleCleanUrl,
            );
            draw_toggle_row(
                c,
                st,
                th,
                RectF::new(mr.x + pad, mr.y + 261.0, iw, 28.0),
                tr(&lang, "RulePinCheck"),
                st.add_rule_pin,
                hover_pt,
                UiAction::RuleTogglePin,
            );

            let by = mr.y + mh - 42.0;
            let save_r = RectF::new(mr.x + mw - pad - 66.0, by, 66.0, 28.0);
            let cancel_r = RectF::new(save_r.x - 6.0 - 64.0, by, 64.0, 28.0);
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
                UiAction::RuleSave,
            );
        }
        ActiveOverlay::ManageToolbarButtons | ActiveOverlay::ManageCategories => {
            let is_tools = st.overlay == ActiveOverlay::ManageToolbarButtons;
            let mw = clamp_modal(bounds.w, 20.0, 286.0, 420.0);
            let mh = 436.0_f32
                .min((bounds.h - 12.0).max(160.0))
                .min(bounds.h.max(120.0));
            let mr = RectF::new(
                bounds.x + (bounds.w - mw) * 0.5,
                bounds.y + (bounds.h - mh) * 0.5,
                mw,
                mh,
            );
            c.fill_rounded(mr, 12.0, th.spec.surface.with_alpha(252));
            c.stroke_rounded(mr.inset(0.5), 12.0, 1.0, th.border);
            st.push_hit(mr, UiAction::FocusField(FocusedField::None), false);

            let pad = 14.0;
            let hdr_h = 38.0;
            let foot_h = 44.0;
            let title = tr(
                &lang,
                if is_tools {
                    "ManageToolbarModalTitle"
                } else {
                    "ManageCategoriesModalTitle"
                },
            );
            c.draw_text(
                title,
                RectF::new(mr.x + pad, mr.y + 8.0, (mw - pad * 2.0 - 28.0).max(60.0), 22.0),
                FontRole::Title13Semi,
                th.text_primary,
                TextAlign::Left,
                true,
            );
            let cls_r = RectF::new(mr.x + mw - pad - 22.0, mr.y + 8.0, 22.0, 22.0);
            let cls_h = hover_pt.map(|(x, y)| cls_r.contains(x, y)).unwrap_or(false);
            draw_icon_btn(
                c,
                st,
                th,
                cls_r,
                IconKind::Close,
                false,
                false,
                cls_h,
                UiAction::OverlayCancel,
            );
            c.draw_line(
                mr.x + 1.0,
                mr.y + hdr_h,
                mr.x + mw - 1.0,
                mr.y + hdr_h,
                1.0,
                th.border.with_alpha_override(140),
            );

            let scroll_area = RectF::new(
                mr.x,
                mr.y + hdr_h + 2.0,
                mw,
                (mh - hdr_h - foot_h - 4.0).max(80.0),
            );
            let hover_in = hover_pt.filter(|&(hx, hy)| scroll_area.contains(hx, hy));
            let content_w = (mw - pad * 2.0 - 6.0).max(160.0);

            c.push_clip(scroll_area);
            st.push_hit_clip(scroll_area);
            let start_y = scroll_area.y + 8.0 - st.manage_modal_scroll_y;
            let end_y = if is_tools {
                let btns = st.settings_mgr.settings.search_toolbar_buttons.clone();
                draw_customizable_list_section(
                    c,
                    st,
                    th,
                    mr.x + pad,
                    start_y,
                    content_w,
                    tr(&lang, "ToolbarCustomizeTitle"),
                    Some("ToolbarCustomizeHint"),
                    tr(&lang, "BtnResetDefault"),
                    &btns,
                    ALL_SEARCH_TOOLBAR_BUTTONS,
                    |id| toolbar_button_label(&lang, id).to_string(),
                    UiAction::ToggleSearchToolbarButton,
                    UiAction::MoveSearchToolbarButton,
                    UiAction::ResetSearchToolbarButtons,
                    hover_in,
                )
            } else {
                draw_customizable_categories_section(
                    c,
                    st,
                    th,
                    &lang,
                    mr.x + pad,
                    start_y,
                    content_w,
                    hover_in,
                )
            };
            st.pop_hit_clip();
            c.pop_clip();

            let total_h = (end_y - start_y + 12.0).max(0.0);
            st.manage_modal_max_scroll = (total_h - scroll_area.h).max(0.0);
            st.manage_modal_scroll_y = st
                .manage_modal_scroll_y
                .clamp(0.0, st.manage_modal_max_scroll);
            let sb_scroll = st.manage_modal_scroll_y;
            let sb_max = st.manage_modal_max_scroll;
            draw_scrollbar(
                c,
                st,
                th,
                ScrollbarTarget::ManageModal,
                scroll_area,
                sb_scroll,
                sb_max,
                hover_pt,
                false,
            );

            c.draw_line(
                mr.x + 1.0,
                mr.y + mh - foot_h,
                mr.x + mw - 1.0,
                mr.y + mh - foot_h,
                1.0,
                th.border.with_alpha_override(140),
            );
            let done_w = 72.0;
            let done_r = RectF::new(
                mr.x + mw - pad - done_w,
                mr.y + mh - foot_h + 8.0,
                done_w,
                28.0,
            );
            draw_pill_btn(
                c,
                st,
                th,
                done_r,
                tr(&lang, "BtnDone"),
                false,
                true,
                false,
                hover_pt.map(|(x, y)| done_r.contains(x, y)).unwrap_or(false),
                UiAction::OverlayCancel,
            );
        }
        ActiveOverlay::EditCategory => {
            let is_builtin = st.edit_cat_is_builtin;
            let mw = clamp_modal(bounds.w, 30.0, 260.0, 386.0);
            let desired_mh = if is_builtin {
                148.0_f32
            } else if mw < 310.0 {
                376.0_f32
            } else {
                352.0_f32
            };
            let mh = desired_mh
                .min((bounds.h - 12.0).max(136.0))
                .min(bounds.h.max(120.0));
            let mr = RectF::new(
                bounds.x + (bounds.w - mw) * 0.5,
                bounds.y + (bounds.h - mh) * 0.5,
                mw,
                mh,
            );
            c.fill_rounded(mr, 12.0, th.spec.surface.with_alpha(252));
            c.stroke_rounded(mr.inset(0.5), 12.0, 1.0, th.border);
            st.push_hit(mr, UiAction::FocusField(FocusedField::None), false);

            let pad = 16.0;
            let iw = mw - pad * 2.0;
            let by = mr.y + mh - 40.0;
            let modal_title = if is_builtin {
                tr(&lang, "CatModalRenameTitle")
            } else if st.edit_cat_target_id.is_some() {
                tr(&lang, "CatModalEditTitle")
            } else {
                tr(&lang, "CatModalAddTitle")
            };
            c.draw_text(
                modal_title,
                RectF::new(mr.x + pad, mr.y + 12.0, iw, 22.0),
                FontRole::Title13Semi,
                th.text_primary,
                TextAlign::Left,
                true,
            );

            // Clip form fields strictly above the bottom Save/Cancel row so narrow/short windows
            // never paint wrapped chips or inputs over modal action buttons!
            let form_clip = RectF::new(
                mr.x + pad - 2.0,
                mr.y + 38.0,
                iw + 4.0,
                (by - (mr.y + 38.0) - 6.0).max(20.0),
            );
            let form_hover = hover_pt.filter(|&(hx, hy)| form_clip.contains(hx, hy));
            c.push_clip(form_clip);
            st.push_hit_clip(form_clip);

            let name_s = st.edit_cat_name.clone();
            let name_ph = if is_builtin {
                tr(&lang, "CatModalRenamePlaceholder")
            } else {
                tr(&lang, "CatModalNamePlaceholder")
            };
            draw_text_input(
                c,
                st,
                th,
                RectF::new(mr.x + pad, mr.y + 42.0, iw, 28.0),
                FocusedField::CategoryName,
                &name_s,
                name_ph,
                None,
                false,
            );

            if !is_builtin {
                let mut cy = mr.y + 78.0;
                c.draw_text(
                    tr(&lang, "CatModalBaseTypeLabel"),
                    RectF::new(mr.x + pad + 2.0, cy, iw, 16.0),
                    FontRole::Ui10,
                    th.text_secondary,
                    TextAlign::Left,
                    true,
                );
                cy += 18.0;

                // 7 compact wrap-friendly base-type selector chips
                let base_choices: [(&'static str, &'static str); 7] = [
                    ("all", "SidebarFilterAll"),
                    ("text", "SidebarFilterText"),
                    ("link", "SidebarFilterLink"),
                    ("image", "SidebarFilterImage"),
                    ("file", "SidebarFilterFile"),
                    ("code", "SidebarFilterCode"),
                    ("pinned", "SidebarFilterPinned"),
                ];
                let cur_bt = st.edit_cat_base_type.clone();
                let mut cx = mr.x + pad;
                let max_x = mr.x + pad + iw;
                let chip_h = 22.0;
                for (bt_id, i18n_key) in base_choices {
                    let lbl = tr(&lang, i18n_key);
                    let cw = (c.gfx.measure_text_width(lbl, FontRole::Ui105) + 14.0).max(36.0);
                    if cx + cw > max_x + 0.5 && cx > mr.x + pad {
                        cx = mr.x + pad;
                        cy += chip_h + 4.0;
                    }
                    let cr = RectF::new(cx, cy, cw, chip_h);
                    draw_pill_btn(
                        c,
                        st,
                        th,
                        cr,
                        lbl,
                        cur_bt.eq_ignore_ascii_case(bt_id),
                        false,
                        false,
                        form_hover.map(|(hx, hy)| cr.contains(hx, hy)).unwrap_or(false),
                        UiAction::CategoryModalSetBaseType(bt_id),
                    );
                    cx += cw + 4.0;
                }
                cy += chip_h + 10.0;

                let kw_s = st.edit_cat_keywords.clone();
                let app_s = st.edit_cat_apps.clone();
                let tag_s = st.edit_cat_tag.clone();
                draw_text_input(
                    c,
                    st,
                    th,
                    RectF::new(mr.x + pad, cy, iw, 28.0),
                    FocusedField::CategoryKeywords,
                    &kw_s,
                    tr(&lang, "CatModalKeywordsPlaceholder"),
                    None,
                    false,
                );
                cy += 34.0;
                draw_text_input(
                    c,
                    st,
                    th,
                    RectF::new(mr.x + pad, cy, iw, 28.0),
                    FocusedField::CategoryApps,
                    &app_s,
                    tr(&lang, "CatModalAppsPlaceholder"),
                    None,
                    false,
                );
                cy += 34.0;
                draw_text_input(
                    c,
                    st,
                    th,
                    RectF::new(mr.x + pad, cy, iw, 28.0),
                    FocusedField::CategoryTag,
                    &tag_s,
                    tr(&lang, "CatModalTagPlaceholder"),
                    None,
                    false,
                );
                cy += 32.0;
                let rem_hint_h = (form_clip.y + form_clip.h - cy).max(0.0);
                if rem_hint_h >= 12.0 {
                    c.draw_text_wrapped(
                        tr(&lang, "CatModalHint"),
                        RectF::new(mr.x + pad + 2.0, cy, (iw - 4.0).max(40.0), rem_hint_h.min(30.0)),
                        FontRole::Ui10,
                        th.text_secondary,
                        TextAlign::Left,
                        false,
                    );
                }
            }
            st.pop_hit_clip();
            c.pop_clip();

            let save_r = RectF::new(mr.x + mw - pad - 66.0, by, 66.0, 28.0);
            let cancel_r = RectF::new(save_r.x - 6.0 - 64.0, by, 64.0, 28.0);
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
                UiAction::CategoryModalSave,
            );
        }
        ActiveOverlay::UpdateAvailable => {
            let Some(info) = st.available_update.clone() else {
                return;
            };
            let mw = clamp_modal(bounds.w, 24.0, 260.0, 480.0);
            let mh = clamp_modal(bounds.h, 16.0, 196.0, 440.0);
            let mr = RectF::new(
                bounds.x + (bounds.w - mw) * 0.5,
                bounds.y + (bounds.h - mh) * 0.5,
                mw,
                mh,
            );
            let compact_h = mh < 248.0;
            let pad = if compact_h || mw < 280.0 { 12.0 } else { 16.0 };
            // Opaque surface backdrop matches all other modals so underlying cards never bleed through
            c.fill_rounded(mr, 12.0, th.spec.surface.with_alpha(252));
            c.stroke_rounded(mr.inset(0.5), 11.5, 1.0, th.border);
            st.push_hit(mr, UiAction::FocusField(FocusedField::None), false);

            // Header: title + close button
            let hdr_y = mr.y + if compact_h { 8.0 } else { 12.0 };
            let close_r = RectF::new(mr.x + mw - pad - 24.0, hdr_y, 24.0, 24.0);
            draw_icon_btn(
                c,
                st,
                th,
                close_r,
                IconKind::Close,
                false,
                false,
                hover_pt.map(|(x, y)| close_r.contains(x, y)).unwrap_or(false),
                UiAction::OverlayCancel,
            );

            let title_text = format!("{} · v{}", tr(&lang, "UpdateModalTitle"), info.version);
            c.draw_text(
                &title_text,
                RectF::new(mr.x + pad, hdr_y, (close_r.x - mr.x - pad - 6.0).max(80.0), 22.0),
                FontRole::Title13Semi,
                th.text_primary,
                TextAlign::Left,
                true,
            );

            // Sub-meta row: version transition pill + published date
            let ver_line = tr_fmt2(
                &lang,
                "UpdateModalVersionFmt",
                copybox_core::APP_DISPLAY_VERSION,
                &info.version,
            );
            let mut sub_y = hdr_y + if compact_h { 24.0 } else { 26.0 };
            let pill_w = (c.gfx.measure_text_width(&ver_line, FontRole::Mono10) + 16.0)
                .min((mw - pad * 2.0).max(90.0));
            let pill_r = RectF::new(mr.x + pad, sub_y, pill_w, 20.0);
            c.fill_rounded(pill_r, 6.0, th.accent_soft);
            c.stroke_rounded(pill_r.inset(0.5), 6.0, 1.0, th.accent.with_alpha_override(115));
            c.draw_text(
                &ver_line,
                pill_r,
                FontRole::Mono10,
                th.accent,
                TextAlign::Center,
                true,
            );
            if !info.published_date.is_empty() && pill_r.x + pill_r.w + 78.0 < mr.x + mw - pad {
                let date_str = tr_fmt1(&lang, "UpdateModalPublishedFmt", &info.published_date);
                c.draw_text(
                    &date_str,
                    RectF::new(
                        pill_r.x + pill_r.w + 8.0,
                        sub_y,
                        (mr.x + mw - pad - pill_r.x - pill_r.w - 8.0).max(40.0),
                        20.0,
                    ),
                    FontRole::Ui10,
                    th.text_secondary,
                    TextAlign::Left,
                    true,
                );
            }
            sub_y += if compact_h { 24.0 } else { 26.0 };

            if !compact_h
                && !info.title.is_empty()
                && !info.title.eq_ignore_ascii_case(&format!("CopyBox v{}", info.version))
                && !info.title.eq_ignore_ascii_case(&info.tag_name)
            {
                c.draw_text(
                    &info.title,
                    RectF::new(mr.x + pad, sub_y, mw - pad * 2.0, 18.0),
                    FontRole::Ui115Med,
                    th.text_primary,
                    TextAlign::Left,
                    true,
                );
                sub_y += 22.0;
            }

            if !compact_h {
                c.draw_text(
                    tr(&lang, "UpdateModalSummaryTitle"),
                    RectF::new(mr.x + pad, sub_y, mw - pad * 2.0, 16.0),
                    FontRole::Ui10,
                    th.text_secondary,
                    TextAlign::Left,
                    true,
                );
                sub_y += 19.0;
            }

            // Pre-compute bottom status/progress bar & button layout so `body_r` ALWAYS stops cleanly
            // above them and buttons NEVER overlap on 960x220 top-dock or 240x380 narrow windows.
            let has_direct_dl = info.download_url.is_some();
            let upd_state = st.self_update_state.clone();
            let is_busy_dl = matches!(upd_state, SelfUpdateUiState::Downloading { .. });
            let is_busy_final = matches!(
                upd_state,
                SelfUpdateUiState::Verifying | SelfUpdateUiState::Installing
            );
            let is_err_state = matches!(upd_state, SelfUpdateUiState::Error(_));
            let btn_avail = (mw - pad * 2.0).max(120.0);
            let btn_gap = 6.0;

            let raw_install_w = (c
                .gfx
                .measure_text_width(tr(&lang, "UpdateBtnInstallNow"), FontRole::Ui115Med)
                + 20.0)
                .clamp(68.0, 112.0);
            let raw_gh_lbl = if has_direct_dl {
                tr(&lang, "UpdateBtnGithubDownload")
            } else {
                tr(&lang, "UpdateBtnDownload")
            };
            let raw_dl_w = (c.gfx.measure_text_width(raw_gh_lbl, FontRole::Ui115) + 18.0)
                .clamp(66.0, 118.0);
            let raw_later_w = (c
                .gfx
                .measure_text_width(tr(&lang, "UpdateBtnLater"), FontRole::Ui115)
                + 14.0)
                .clamp(52.0, 92.0);
            let raw_skip_w = (c
                .gfx
                .measure_text_width(tr(&lang, "UpdateBtnSkip"), FontRole::Ui115)
                + 14.0)
                .clamp(52.0, 94.0);

            let use_four_btns = has_direct_dl && !is_busy_dl && !is_busy_final;
            let stack_two_rows = if use_four_btns {
                btn_avail < 328.0
            } else if is_busy_dl || is_busy_final {
                false
            } else {
                btn_avail < 210.0
            };
            let btn_area_h = if stack_two_rows { 68.0 } else { 38.0 };

            let progress_area_h = match &upd_state {
                SelfUpdateUiState::Downloading { .. }
                | SelfUpdateUiState::Verifying
                | SelfUpdateUiState::Installing => 34.0,
                SelfUpdateUiState::Error(msg) => {
                    let max_err_h = (mr.y + mh - sub_y - btn_area_h - 42.0).max(24.0);
                    let eh = c
                        .gfx
                        .measure_text_height(msg, FontRole::Ui10, (btn_avail - 14.0).max(80.0))
                        .ceil()
                        .max(15.0);
                    (eh + 14.0).min(max_err_h)
                }
                SelfUpdateUiState::Idle => 0.0,
            };

            let want_asset = info.asset_hint.is_some() && !is_busy_dl && !is_busy_final && !is_err_state;
            let show_asset =
                want_asset && (mr.y + mh - btn_area_h - progress_area_h - 22.0 - sub_y) >= 48.0;
            let asset_h = if show_asset { 22.0 } else { 0.0 };
            let footer_h = btn_area_h + progress_area_h + asset_h + 6.0;
            let body_h = (mr.y + mh - footer_h - sub_y).max(32.0);
            let body_r = RectF::new(mr.x + pad, sub_y, mw - pad * 2.0, body_h);
            st.update_modal_body_h = body_r.h;
            c.fill_rounded(body_r, 8.0, th.input_bg);
            c.stroke_rounded(body_r.inset(0.5), 8.0, 1.0, th.border.with_alpha_override(120));

            let inner_pad = if compact_h { 8.0 } else { 10.0 };
            let sb_w = 10.0;
            let text_w = (body_r.w - inner_pad * 2.0 - sb_w).max(80.0);

            // Single-pass cached DirectWrite height measurement (zero per-frame re-measurement!)
            let cache_key = (
                info.tag_name.clone(),
                text_w.round() as u32,
                c.gfx.font_scale.to_bits(),
            );
            if st.update_modal_cache_key != cache_key
                || st.update_modal_line_heights.len() != info.summary_lines.len()
            {
                st.update_modal_line_heights.clear();
                st.update_modal_line_heights.reserve(info.summary_lines.len());
                for line in &info.summary_lines {
                    let h = match line.kind {
                        UpdateLineKind::Heading => c
                            .gfx
                            .measure_text_height(&line.text, FontRole::Ui115Med, text_w)
                            .max(18.0),
                        UpdateLineKind::Bullet => {
                            let bw = (text_w - 12.0).max(60.0);
                            c.gfx
                                .measure_text_height(&line.text, FontRole::Ui115, bw)
                                .max(17.0)
                        }
                        UpdateLineKind::Text => c
                            .gfx
                            .measure_text_height(&line.text, FontRole::Ui115, text_w)
                            .max(17.0),
                    };
                    st.update_modal_line_heights.push(h);
                }
                st.update_modal_cache_key = cache_key;
            }

            let mut total_h = inner_pad;
            if info.summary_lines.is_empty() {
                let h = c
                    .gfx
                    .measure_text_height(tr(&lang, "UpdateModalNoSummary"), FontRole::Ui115, text_w)
                    .max(18.0);
                total_h += h + 6.0;
            } else {
                for (idx, line) in info.summary_lines.iter().enumerate() {
                    let h = st.update_modal_line_heights[idx];
                    match line.kind {
                        UpdateLineKind::Heading => {
                            total_h += if total_h > inner_pad + 1.0 { 6.0 } else { 0.0 } + h + 4.0;
                        }
                        UpdateLineKind::Bullet | UpdateLineKind::Text => {
                            total_h += h + 4.0;
                        }
                    }
                }
            }
            total_h += inner_pad;

            st.update_modal_max_scroll = (total_h - body_r.h).max(0.0);
            st.update_modal_scroll_y = st
                .update_modal_scroll_y
                .clamp(0.0, st.update_modal_max_scroll);

            c.push_clip(body_r.inset(1.0));
            let mut cy = body_r.y + inner_pad - st.update_modal_scroll_y;
            if info.summary_lines.is_empty() {
                let msg = tr(&lang, "UpdateModalNoSummary");
                let h = c.gfx.measure_text_height(msg, FontRole::Ui115, text_w).max(18.0);
                c.draw_text_wrapped(
                    msg,
                    RectF::new(body_r.x + inner_pad, cy, text_w, h + 4.0),
                    FontRole::Ui115,
                    th.text_secondary,
                    TextAlign::Left,
                    false,
                );
            } else {
                for (idx, line) in info.summary_lines.iter().enumerate() {
                    let h = st.update_modal_line_heights[idx];
                    match line.kind {
                        UpdateLineKind::Heading => {
                            if idx > 0 {
                                cy += 6.0;
                            }
                            if cy + h >= body_r.y - 4.0 && cy <= body_r.y + body_r.h + 4.0 {
                                c.draw_text_wrapped(
                                    &line.text,
                                    RectF::new(body_r.x + inner_pad, cy, text_w, h + 2.0),
                                    FontRole::Ui115Med,
                                    th.accent,
                                    TextAlign::Left,
                                    false,
                                );
                            }
                            cy += h + 4.0;
                        }
                        UpdateLineKind::Bullet => {
                            let bw = (text_w - 12.0).max(60.0);
                            if cy + h >= body_r.y - 4.0 && cy <= body_r.y + body_r.h + 4.0 {
                                c.fill_circle(body_r.x + inner_pad + 3.5, cy + 8.5, 2.2, th.accent);
                                c.draw_text_wrapped(
                                    &line.text,
                                    RectF::new(body_r.x + inner_pad + 12.0, cy, bw, h + 2.0),
                                    FontRole::Ui115,
                                    th.text_primary,
                                    TextAlign::Left,
                                    false,
                                );
                            }
                            cy += h + 4.0;
                        }
                        UpdateLineKind::Text => {
                            if cy + h >= body_r.y - 4.0 && cy <= body_r.y + body_r.h + 4.0 {
                                c.draw_text_wrapped(
                                    &line.text,
                                    RectF::new(body_r.x + inner_pad, cy, text_w, h + 2.0),
                                    FontRole::Ui115,
                                    th.text_secondary,
                                    TextAlign::Left,
                                    false,
                                );
                            }
                            cy += h + 4.0;
                        }
                    }
                }
            }
            c.pop_clip();

            let up_scroll = st.update_modal_scroll_y;
            let up_max = st.update_modal_max_scroll;
            let sb_track_r = RectF::new(
                body_r.x,
                body_r.y + 4.0,
                body_r.w,
                (body_r.h - 8.0).max(20.0),
            );
            draw_scrollbar(
                c,
                st,
                th,
                ScrollbarTarget::UpdateModal,
                sb_track_r,
                up_scroll,
                up_max,
                hover_pt,
                false,
            );

            if show_asset {
                if let Some(ref asset) = info.asset_hint {
                    let asset_y = body_r.y + body_r.h + 5.0;
                    c.draw_text(
                        &tr_fmt1(&lang, "UpdateModalAssetFmt", asset),
                        RectF::new(mr.x + pad, asset_y, mw - pad * 2.0, 17.0),
                        FontRole::Mono10,
                        th.text_secondary,
                        TextAlign::Left,
                        true,
                    );
                }
            }

            // Optional progress / verification / error strip directly above buttons
            if progress_area_h > 0.0 {
                let py = body_r.y + body_r.h + asset_h + 5.0;
                match &upd_state {
                    SelfUpdateUiState::Downloading { downloaded, total } => {
                        let ratio = if *total > 0 {
                            (*downloaded as f32 / *total as f32).clamp(0.0, 1.0)
                        } else {
                            0.25
                        };
                        let txt = if *total > 0 {
                            let pct = (ratio * 100.0).round() as u32;
                            tr_fmt3(
                                &lang,
                                "UpdateStatusDownloadingPctFmt",
                                pct,
                                format_file_size(*downloaded),
                                format_file_size(*total),
                            )
                        } else {
                            tr_fmt1(
                                &lang,
                                "UpdateStatusDownloadingFmt",
                                format_file_size(*downloaded),
                            )
                        };
                        c.draw_text(
                            &txt,
                            RectF::new(mr.x + pad, py, btn_avail, 15.0),
                            FontRole::Ui10,
                            th.accent,
                            TextAlign::Left,
                            true,
                        );
                        let bar_bg = RectF::new(mr.x + pad, py + 17.0, btn_avail, 8.0);
                        c.fill_rounded(bar_bg, 4.0, th.border.with_alpha_override(95));
                        let fill_w = (bar_bg.w * ratio).max(if *downloaded > 0 { 8.0 } else { 0.0 });
                        if fill_w > 0.5 {
                            c.fill_rounded(
                                RectF::new(bar_bg.x, bar_bg.y, fill_w.min(bar_bg.w), bar_bg.h),
                                4.0,
                                th.accent,
                            );
                        }
                    }
                    SelfUpdateUiState::Verifying | SelfUpdateUiState::Installing => {
                        let key = if matches!(upd_state, SelfUpdateUiState::Verifying) {
                            "UpdateStatusVerifying"
                        } else {
                            "UpdateStatusInstalling"
                        };
                        c.draw_text(
                            tr(&lang, key),
                            RectF::new(mr.x + pad, py, btn_avail, 15.0),
                            FontRole::Ui10,
                            th.accent,
                            TextAlign::Left,
                            true,
                        );
                        let bar_bg = RectF::new(mr.x + pad, py + 17.0, btn_avail, 8.0);
                        c.fill_rounded(bar_bg, 4.0, th.accent.with_alpha_override(195));
                    }
                    SelfUpdateUiState::Error(msg) => {
                        let eh = (progress_area_h - 4.0).max(20.0);
                        let er = RectF::new(mr.x + pad, py, btn_avail, eh);
                        c.fill_rounded(er, 6.0, Rgba::new(239, 68, 68, 28));
                        c.push_clip(er.inset(1.0));
                        c.draw_text_wrapped(
                            msg,
                            RectF::new(er.x + 7.0, er.y + 4.0, (er.w - 14.0).max(60.0), (eh - 6.0).max(12.0)),
                            FontRole::Ui10,
                            if th.spec.is_light {
                                Rgba::new(185, 28, 28, 255)
                            } else {
                                Rgba::new(252, 165, 165, 255)
                            },
                            TextAlign::Left,
                            false,
                        );
                        c.pop_clip();
                    }
                    SelfUpdateUiState::Idle => {}
                }
            }

            // Bottom action buttons:
            // - Idle/Error with direct asset URL: 4 buttons ([Skip] [Later] [GitHub Download] [Update Now])
            // - Idle/Error without direct asset URL: legacy 3 buttons ([Skip] [Later] [Download])
            // - Downloading: [Cancel] + [GitHub Download]
            // - Verifying / Installing: non-interactive wait hint
            if is_busy_dl {
                let by = mr.y + mh - 34.0;
                let half_w = ((btn_avail - btn_gap) * 0.5).max(52.0);
                let cancel_r = RectF::new(mr.x + pad, by, half_w, 26.0);
                let gh_r = RectF::new(cancel_r.x + half_w + btn_gap, by, half_w, 26.0);
                draw_pill_btn(
                    c,
                    st,
                    th,
                    cancel_r,
                    tr(&lang, "UpdateBtnCancelDownload"),
                    false,
                    false,
                    true,
                    hover_pt.map(|(x, y)| cancel_r.contains(x, y)).unwrap_or(false),
                    UiAction::CancelSelfUpdate,
                );
                draw_pill_btn(
                    c,
                    st,
                    th,
                    gh_r,
                    tr(&lang, "UpdateBtnGithubDownload"),
                    false,
                    false,
                    false,
                    hover_pt.map(|(x, y)| gh_r.contains(x, y)).unwrap_or(false),
                    UiAction::OpenUpdateDownloadUrl,
                );
            } else if is_busy_final {
                let key = if matches!(upd_state, SelfUpdateUiState::Verifying) {
                    "UpdateStatusVerifying"
                } else {
                    "UpdateStatusInstalling"
                };
                c.draw_text(
                    tr(&lang, key),
                    RectF::new(mr.x + pad, mr.y + mh - 34.0, btn_avail, 26.0),
                    FontRole::Ui105,
                    th.text_secondary,
                    TextAlign::Center,
                    true,
                );
            } else if use_four_btns {
                let (skip_r, later_r, gh_r, inst_r) = if stack_two_rows {
                    let row1_y = mr.y + mh - 64.0;
                    let row2_y = mr.y + mh - 34.0;
                    let half_w = ((btn_avail - btn_gap) * 0.5).max(52.0);
                    (
                        RectF::new(mr.x + pad, row2_y, half_w, 26.0),
                        RectF::new(mr.x + pad + half_w + btn_gap, row2_y, half_w, 26.0),
                        RectF::new(mr.x + pad, row1_y, half_w, 26.0),
                        RectF::new(mr.x + pad + half_w + btn_gap, row1_y, half_w, 26.0),
                    )
                } else {
                    let by = mr.y + mh - 34.0;
                    let sum_w = raw_skip_w + raw_later_w + raw_dl_w + raw_install_w + btn_gap * 3.0;
                    let (skip_w, later_w, gh_w, inst_w) = if sum_w <= btn_avail {
                        (raw_skip_w, raw_later_w, raw_dl_w, raw_install_w)
                    } else {
                        let target_sum = (btn_avail - btn_gap * 3.0).max(180.0);
                        let raw_sum = (raw_skip_w + raw_later_w + raw_dl_w + raw_install_w).max(1.0);
                        let scale = target_sum / raw_sum;
                        let inst = (raw_install_w * scale).floor().max(48.0);
                        let gh = (raw_dl_w * scale).floor().max(48.0);
                        let later = (raw_later_w * scale).floor().max(42.0);
                        let skip = (target_sum - inst - gh - later).floor().max(42.0);
                        (skip, later, gh, inst)
                    };
                    let inst_r = RectF::new(mr.x + mw - pad - inst_w, by, inst_w, 26.0);
                    let gh_r = RectF::new(inst_r.x - btn_gap - gh_w, by, gh_w, 26.0);
                    let skip_r = RectF::new(mr.x + pad, by, skip_w, 26.0);
                    let later_r = RectF::new(skip_r.x + skip_w + btn_gap, by, later_w, 26.0);
                    (skip_r, later_r, gh_r, inst_r)
                };
                draw_pill_btn(
                    c,
                    st,
                    th,
                    skip_r,
                    tr(&lang, "UpdateBtnSkip"),
                    false,
                    false,
                    false,
                    hover_pt.map(|(x, y)| skip_r.contains(x, y)).unwrap_or(false),
                    UiAction::SkipAvailableUpdate,
                );
                draw_pill_btn(
                    c,
                    st,
                    th,
                    later_r,
                    tr(&lang, "UpdateBtnLater"),
                    false,
                    false,
                    false,
                    hover_pt.map(|(x, y)| later_r.contains(x, y)).unwrap_or(false),
                    UiAction::OverlayCancel,
                );
                draw_pill_btn(
                    c,
                    st,
                    th,
                    gh_r,
                    tr(&lang, "UpdateBtnGithubDownload"),
                    false,
                    false,
                    false,
                    hover_pt.map(|(x, y)| gh_r.contains(x, y)).unwrap_or(false),
                    UiAction::OpenUpdateDownloadUrl,
                );
                draw_pill_btn(
                    c,
                    st,
                    th,
                    inst_r,
                    tr(&lang, "UpdateBtnInstallNow"),
                    false,
                    true,
                    false,
                    hover_pt.map(|(x, y)| inst_r.contains(x, y)).unwrap_or(false),
                    UiAction::StartSelfUpdate,
                );
            } else {
                let (skip_r, later_r, dl_r) = if stack_two_rows {
                    let row1_y = mr.y + mh - 64.0;
                    let row2_y = mr.y + mh - 34.0;
                    let half_w = ((btn_avail - btn_gap) * 0.5).max(52.0);
                    (
                        RectF::new(mr.x + pad, row2_y, half_w, 26.0),
                        RectF::new(mr.x + pad + half_w + btn_gap, row2_y, half_w, 26.0),
                        RectF::new(mr.x + pad, row1_y, btn_avail, 26.0),
                    )
                } else {
                    let by = mr.y + mh - 34.0;
                    let sum_w = raw_skip_w + raw_later_w + raw_dl_w + btn_gap * 2.0;
                    let (skip_w, later_w, dl_w) = if sum_w <= btn_avail {
                        (raw_skip_w, raw_later_w, raw_dl_w)
                    } else {
                        let target_sum = (btn_avail - btn_gap * 2.0).max(150.0);
                        let raw_sum = (raw_skip_w + raw_later_w + raw_dl_w).max(1.0);
                        let scale = target_sum / raw_sum;
                        let dl = (raw_dl_w * scale).floor().max(54.0);
                        let later = (raw_later_w * scale).floor().max(48.0);
                        let skip = (target_sum - dl - later).floor().max(48.0);
                        (skip, later, dl)
                    };
                    let dl_r = RectF::new(mr.x + mw - pad - dl_w, by, dl_w, 26.0);
                    let later_r = RectF::new(dl_r.x - btn_gap - later_w, by, later_w, 26.0);
                    let skip_r = RectF::new(mr.x + pad, by, skip_w, 26.0);
                    (skip_r, later_r, dl_r)
                };

                draw_pill_btn(
                    c,
                    st,
                    th,
                    skip_r,
                    tr(&lang, "UpdateBtnSkip"),
                    false,
                    false,
                    false,
                    hover_pt.map(|(x, y)| skip_r.contains(x, y)).unwrap_or(false),
                    UiAction::SkipAvailableUpdate,
                );
                draw_pill_btn(
                    c,
                    st,
                    th,
                    later_r,
                    tr(&lang, "UpdateBtnLater"),
                    false,
                    false,
                    false,
                    hover_pt.map(|(x, y)| later_r.contains(x, y)).unwrap_or(false),
                    UiAction::OverlayCancel,
                );
                draw_pill_btn(
                    c,
                    st,
                    th,
                    dl_r,
                    tr(&lang, "UpdateBtnDownload"),
                    false,
                    true,
                    false,
                    hover_pt.map(|(x, y)| dl_r.contains(x, y)).unwrap_or(false),
                    UiAction::OpenUpdateDownloadUrl,
                );
            }
        }
        ActiveOverlay::WebDavSync => {
            let mw = clamp_modal(bounds.w, 24.0, 260.0, 444.0);
            let mh = 588.0_f32.min((bounds.h - 18.0).max(260.0));
            let mr = RectF::new(
                bounds.x + (bounds.w - mw) * 0.5,
                bounds.y + (bounds.h - mh) * 0.5,
                mw,
                mh,
            );
            c.fill_rounded(mr, 12.0, th.spec.surface.with_alpha(252));
            c.stroke_rounded(mr.inset(0.5), 12.0, 1.0, th.border);
            st.push_hit(mr, UiAction::FocusField(FocusedField::None), false);

            let pad = 16.0;
            let iw = (mw - pad * 2.0).max(160.0);
            let close_r = RectF::new(mr.x + mw - pad - 24.0, mr.y + 10.0, 24.0, 24.0);
            let sub_txt = tr(&lang, "WebDavModalSubtitle");
            let sub_h = c
                .gfx
                .measure_text_height(sub_txt, FontRole::Ui10, iw)
                .ceil()
                .max(15.0);
            let head_h = 12.0 + 22.0 + 4.0 + sub_h + 8.0;

            c.draw_text(
                tr(&lang, "WebDavModalTitle"),
                RectF::new(mr.x + pad, mr.y + 12.0, (iw - 30.0).max(80.0), 22.0),
                FontRole::Title13Semi,
                th.text_primary,
                TextAlign::Left,
                true,
            );
            let close_hov = hover_pt.map(|(x, y)| close_r.contains(x, y)).unwrap_or(false);
            if close_hov {
                c.fill_rounded(close_r, 6.0, th.card_hover);
            }
            draw_icon(
                c,
                IconKind::Close,
                close_r.inset(6.0),
                if close_hov {
                    th.text_primary
                } else {
                    th.text_secondary
                },
            );
            st.push_hit(close_r, UiAction::OverlayCancel, true);
            c.draw_text_wrapped(
                sub_txt,
                RectF::new(mr.x + pad, mr.y + 38.0, iw, sub_h + 2.0),
                FontRole::Ui10,
                th.text_secondary,
                TextAlign::Left,
                false,
            );
            c.draw_line(
                mr.x + 1.0,
                mr.y + head_h,
                mr.x + mw - 1.0,
                mr.y + head_h,
                1.0,
                th.border.with_alpha_override(140),
            );

            // Compute footer height dynamically (status banner + responsive action buttons)
            let status_txt = if st.webdav_busy {
                tr(&lang, "WebDavStatusBusy").to_string()
            } else {
                st.webdav_status_msg.clone()
            };
            let status_is_err = !st.webdav_busy && st.webdav_status_is_err;
            let status_box_h = if status_txt.is_empty() {
                0.0
            } else {
                let th_s = c
                    .gfx
                    .measure_text_height(&status_txt, FontRole::Ui10, (iw - 14.0).max(80.0))
                    .ceil()
                    .max(15.0);
                th_s + 12.0 + 6.0
            };
            let stack_footer = mw < 332.0;
            let foot_btn_area_h = if stack_footer { 74.0 } else { 44.0 };
            let foot_h = foot_btn_area_h + status_box_h;

            let scroll_area = RectF::new(
                mr.x + 2.0,
                mr.y + head_h + 1.0,
                mw - 4.0,
                (mh - head_h - foot_h - 2.0).max(48.0),
            );
            let hover_in = hover_pt.filter(|&(hx, hy)| scroll_area.contains(hx, hy));
            let content_x = mr.x + pad;
            let content_w = (iw - 8.0).max(160.0);

            // Snapshot fields before entering clipped render block
            let url_s = st.webdav_url_input.clone();
            let user_s = st.webdav_user_input.clone();
            let mut pass_masked = st.webdav_pass_input.clone();
            if !pass_masked.text.is_empty() {
                pass_masked.text = "•".repeat(pass_masked.text.chars().count());
            }
            let mut e2e_masked = st.webdav_e2e_input.clone();
            if !e2e_masked.text.is_empty() {
                e2e_masked.text = "•".repeat(e2e_masked.text.chars().count());
            }
            let tag_filter_s = st.webdav_tag_filter_input.clone();
            let has_saved_pass = st.webdav_has_saved_pass;
            let has_saved_e2e = st.webdav_has_saved_e2e;
            let s_wd_snip = st.settings_mgr.settings.webdav_sync_snippets;
            let s_wd_tags = st.settings_mgr.settings.webdav_sync_tags;
            let s_wd_set = st.settings_mgr.settings.webdav_sync_settings;
            let s_wd_pin = st.settings_mgr.settings.webdav_sync_pinned_items;
            let s_wd_hist = st.settings_mgr.settings.webdav_sync_all_history;
            let s_wd_img = st.settings_mgr.settings.webdav_sync_images;
            let s_wd_auto = st.settings_mgr.settings.webdav_auto_sync_on_startup;
            let show_http_warn = parse_webdav_url(&url_s.text)
                .map(|p| p.is_insecure_remote_http())
                .unwrap_or(false);

            let start_y = scroll_area.y + 8.0 - st.webdav_modal_scroll_y;
            let mut cy = start_y;

            c.push_clip(scroll_area);
            st.push_hit_clip(scroll_area);

            let draw_lbl = |c: &Canvas<'_>, cy: &mut f32, text: &str| {
                c.draw_text(
                    text,
                    RectF::new(content_x + 1.0, *cy, content_w, 16.0),
                    FontRole::Ui10,
                    th.text_secondary,
                    TextAlign::Left,
                    true,
                );
                *cy += 18.0;
            };

            draw_lbl(c, &mut cy, tr(&lang, "WebDavLblUrl"));
            draw_text_input(
                c,
                st,
                th,
                RectF::new(content_x, cy, content_w, 28.0),
                FocusedField::WebDavUrl,
                &url_s,
                tr(&lang, "WebDavPhUrl"),
                None,
                false,
            );
            cy += 34.0;

            if show_http_warn {
                let warn_txt = tr(&lang, "WebDavHttpWarning");
                let wh = c
                    .gfx
                    .measure_text_height(warn_txt, FontRole::Ui10, (content_w - 14.0).max(80.0))
                    .ceil()
                    .max(15.0);
                let wr = RectF::new(content_x, cy, content_w, wh + 10.0);
                c.fill_rounded(wr, 6.0, Rgba::new(245, 158, 11, 30));
                c.stroke_rounded(wr.inset(0.5), 6.0, 1.0, Rgba::new(245, 158, 11, 130));
                c.draw_text_wrapped(
                    warn_txt,
                    RectF::new(wr.x + 7.0, wr.y + 5.0, (content_w - 14.0).max(80.0), wh + 2.0),
                    FontRole::Ui10,
                    if th.spec.is_light {
                        Rgba::new(180, 83, 9, 255)
                    } else {
                        Rgba::new(252, 211, 77, 255)
                    },
                    TextAlign::Left,
                    false,
                );
                cy += wh + 16.0;
            }

            draw_lbl(c, &mut cy, tr(&lang, "WebDavLblUser"));
            draw_text_input(
                c,
                st,
                th,
                RectF::new(content_x, cy, content_w, 28.0),
                FocusedField::WebDavUser,
                &user_s,
                tr(&lang, "WebDavPhUser"),
                None,
                false,
            );
            cy += 34.0;

            draw_lbl(c, &mut cy, tr(&lang, "WebDavLblPass"));
            draw_text_input(
                c,
                st,
                th,
                RectF::new(content_x, cy, content_w, 28.0),
                FocusedField::WebDavPass,
                &pass_masked,
                tr(
                    &lang,
                    if has_saved_pass {
                        "WebDavPhPassSaved"
                    } else {
                        "WebDavPhPassNew"
                    },
                ),
                None,
                false,
            );
            cy += 34.0;

            draw_lbl(c, &mut cy, tr(&lang, "WebDavLblE2e"));
            draw_text_input(
                c,
                st,
                th,
                RectF::new(content_x, cy, content_w, 28.0),
                FocusedField::WebDavE2ePass,
                &e2e_masked,
                tr(
                    &lang,
                    if has_saved_e2e {
                        "WebDavPhE2eSaved"
                    } else {
                        "WebDavPhE2eNew"
                    },
                ),
                None,
                false,
            );
            cy += 38.0;

            // Sync scope checkboxes (2x3 on standard width, 1-column on very narrow width) + quick Select All / Clear All
            let all_selected =
                s_wd_snip && s_wd_tags && s_wd_set && s_wd_pin && s_wd_hist && s_wd_img;
            let quick_lbl = tr(
                &lang,
                if all_selected {
                    "WebDavScopeClearAll"
                } else {
                    "WebDavScopeSelectAll"
                },
            );
            let quick_w = (c.gfx.measure_text_width(quick_lbl, FontRole::Ui10) + 12.0).clamp(44.0, 76.0);
            let scope_title = tr(&lang, "WebDavScopeTitle");
            let scope_lbl_w = (content_w - quick_w - 6.0).max(80.0);
            let scope_th = c
                .gfx
                .measure_text_height(scope_title, FontRole::Ui10, scope_lbl_w)
                .ceil()
                .max(15.0);
            c.draw_text_wrapped(
                scope_title,
                RectF::new(content_x + 1.0, cy, scope_lbl_w, scope_th + 2.0),
                FontRole::Ui10,
                th.text_secondary,
                TextAlign::Left,
                false,
            );
            let quick_r = RectF::new(content_x + content_w - quick_w, cy - 1.0, quick_w, 18.0);
            let q_hov = hover_in.map(|(x, y)| quick_r.contains(x, y)).unwrap_or(false);
            if q_hov {
                c.fill_rounded(quick_r, 4.0, th.card_hover);
            }
            c.draw_text(
                quick_lbl,
                quick_r,
                FontRole::Ui10,
                th.accent,
                TextAlign::Center,
                true,
            );
            st.push_hit(
                quick_r,
                if all_selected {
                    UiAction::WebDavScopeClearAll
                } else {
                    UiAction::WebDavScopeSelectAll
                },
                true,
            );
            cy += scope_th + 5.0;

            let scope_items = [
                (
                    tr(&lang, "WebDavScopeSnippets"),
                    s_wd_snip,
                    UiAction::ToggleWebDavSyncSnippets,
                ),
                (
                    tr(&lang, "WebDavScopeTags"),
                    s_wd_tags,
                    UiAction::ToggleWebDavSyncTags,
                ),
                (
                    tr(&lang, "WebDavScopeSettings"),
                    s_wd_set,
                    UiAction::ToggleWebDavSyncSettings,
                ),
                (
                    tr(&lang, "WebDavScopePinned"),
                    s_wd_pin,
                    UiAction::ToggleWebDavSyncPinned,
                ),
                (
                    tr(&lang, "WebDavScopeAllHistory"),
                    s_wd_hist,
                    UiAction::ToggleWebDavSyncAllHistory,
                ),
                (
                    tr(&lang, "WebDavScopeImages"),
                    s_wd_img,
                    UiAction::ToggleWebDavSyncImages,
                ),
            ];
            let draw_check_item =
                |st: &mut AppState, r: RectF, label: &str, checked: bool, action: UiAction| {
                    let hov = hover_in.map(|(x, y)| r.contains(x, y)).unwrap_or(false);
                    if hov {
                        c.fill_rounded(r, 6.0, th.card_hover);
                    }
                    let box_r = RectF::new(r.x + 6.0, r.y + (r.h - 14.0) * 0.5, 14.0, 14.0);
                    if checked {
                        c.fill_rounded(box_r, 4.0, th.accent);
                        c.draw_line(
                            box_r.x + 3.2,
                            box_r.y + 7.2,
                            box_r.x + 5.8,
                            box_r.y + 9.8,
                            1.6,
                            Rgba::new(255, 255, 255, 255),
                        );
                        c.draw_line(
                            box_r.x + 5.8,
                            box_r.y + 9.8,
                            box_r.x + 10.6,
                            box_r.y + 4.4,
                            1.6,
                            Rgba::new(255, 255, 255, 255),
                        );
                    } else {
                        c.stroke_rounded(box_r.inset(0.5), 4.0, 1.2, th.border);
                    }
                    c.draw_text(
                        label,
                        RectF::new(box_r.x + 20.0, r.y, (r.w - 28.0).max(24.0), r.h),
                        FontRole::Ui105,
                        th.text_primary,
                        TextAlign::Left,
                        true,
                    );
                    st.push_hit(r, action, true);
                };

            if content_w < 328.0 {
                for (lbl, chk, act) in scope_items {
                    draw_check_item(st, RectF::new(content_x, cy, content_w, 25.0), lbl, chk, act);
                    cy += 26.0;
                }
            } else {
                let col_gap = 6.0;
                let col_w = ((content_w - col_gap) * 0.5).max(80.0);
                for row in 0..3 {
                    let (l0, c0, a0) = scope_items[row * 2].clone();
                    let (l1, c1, a1) = scope_items[row * 2 + 1].clone();
                    draw_check_item(st, RectF::new(content_x, cy, col_w, 25.0), l0, c0, a0);
                    draw_check_item(
                        st,
                        RectF::new(content_x + col_w + col_gap, cy, col_w, 25.0),
                        l1,
                        c1,
                        a1,
                    );
                    cy += 27.0;
                }
            }
            cy += 6.0;

            draw_lbl(c, &mut cy, tr(&lang, "WebDavLblTagFilter"));
            draw_text_input(
                c,
                st,
                th,
                RectF::new(content_x, cy, content_w, 28.0),
                FocusedField::WebDavTagFilter,
                &tag_filter_s,
                tr(&lang, "WebDavPhTagFilter"),
                None,
                false,
            );
            cy += 34.0;

            draw_toggle_row(
                c,
                st,
                th,
                RectF::new(content_x, cy, content_w, 28.0),
                tr(&lang, "WebDavAutoStartup"),
                s_wd_auto,
                hover_in,
                UiAction::ToggleWebDavAutoSyncStartup,
            );
            cy += 36.0;

            // Secondary tool actions: [Test] [Push Only] [Pull Only]
            let tool_gap = 6.0;
            if content_w < 252.0 {
                let test_r = RectF::new(content_x, cy, content_w, 26.0);
                draw_pill_btn(
                    c,
                    st,
                    th,
                    test_r,
                    tr(&lang, "WebDavBtnTest"),
                    false,
                    false,
                    false,
                    hover_in.map(|(x, y)| test_r.contains(x, y)).unwrap_or(false),
                    UiAction::WebDavTestConnection,
                );
                cy += 32.0;
                let half_t = ((content_w - tool_gap) * 0.5).max(48.0);
                let push_r = RectF::new(content_x, cy, half_t, 26.0);
                let pull_r = RectF::new(push_r.x + half_t + tool_gap, cy, half_t, 26.0);
                draw_pill_btn(
                    c,
                    st,
                    th,
                    push_r,
                    tr(&lang, "WebDavBtnPush"),
                    false,
                    false,
                    false,
                    hover_in.map(|(x, y)| push_r.contains(x, y)).unwrap_or(false),
                    UiAction::WebDavPush,
                );
                draw_pill_btn(
                    c,
                    st,
                    th,
                    pull_r,
                    tr(&lang, "WebDavBtnPull"),
                    false,
                    false,
                    false,
                    hover_in.map(|(x, y)| pull_r.contains(x, y)).unwrap_or(false),
                    UiAction::WebDavPull,
                );
                cy += 34.0;
            } else {
                let third_w = ((content_w - tool_gap * 2.0) / 3.0).max(52.0);
                let test_r = RectF::new(content_x, cy, third_w, 26.0);
                let push_r = RectF::new(test_r.x + third_w + tool_gap, cy, third_w, 26.0);
                let pull_r = RectF::new(push_r.x + third_w + tool_gap, cy, content_w - (third_w + tool_gap) * 2.0, 26.0);
                draw_pill_btn(
                    c,
                    st,
                    th,
                    test_r,
                    tr(&lang, "WebDavBtnTest"),
                    false,
                    false,
                    false,
                    hover_in.map(|(x, y)| test_r.contains(x, y)).unwrap_or(false),
                    UiAction::WebDavTestConnection,
                );
                draw_pill_btn(
                    c,
                    st,
                    th,
                    push_r,
                    tr(&lang, "WebDavBtnPush"),
                    false,
                    false,
                    false,
                    hover_in.map(|(x, y)| push_r.contains(x, y)).unwrap_or(false),
                    UiAction::WebDavPush,
                );
                draw_pill_btn(
                    c,
                    st,
                    th,
                    pull_r,
                    tr(&lang, "WebDavBtnPull"),
                    false,
                    false,
                    false,
                    hover_in.map(|(x, y)| pull_r.contains(x, y)).unwrap_or(false),
                    UiAction::WebDavPull,
                );
                cy += 34.0;
            }

            st.pop_hit_clip();
            c.pop_clip();

            let total_h = (cy - start_y + 8.0).max(0.0);
            st.webdav_modal_max_scroll = (total_h - scroll_area.h).max(0.0);
            st.webdav_modal_scroll_y = st
                .webdav_modal_scroll_y
                .clamp(0.0, st.webdav_modal_max_scroll);
            let wd_scroll = st.webdav_modal_scroll_y;
            let wd_max = st.webdav_modal_max_scroll;
            draw_scrollbar(
                c,
                st,
                th,
                ScrollbarTarget::WebDavModal,
                scroll_area,
                wd_scroll,
                wd_max,
                hover_pt,
                false,
            );

            // Fixed footer divider + optional inline status message + primary buttons
            let foot_top = mr.y + mh - foot_h;
            c.draw_line(
                mr.x + 1.0,
                foot_top,
                mr.x + mw - 1.0,
                foot_top,
                1.0,
                th.border.with_alpha_override(140),
            );
            let mut btn_area_top = foot_top;
            if !status_txt.is_empty() {
                let s_h = c
                    .gfx
                    .measure_text_height(&status_txt, FontRole::Ui10, (iw - 14.0).max(80.0))
                    .ceil()
                    .max(15.0);
                let sr = RectF::new(mr.x + pad, foot_top + 6.0, iw, s_h + 10.0);
                let (s_bg, s_fg) = if status_is_err {
                    (
                        Rgba::new(239, 68, 68, 28),
                        if th.spec.is_light {
                            Rgba::new(185, 28, 28, 255)
                        } else {
                            Rgba::new(252, 165, 165, 255)
                        },
                    )
                } else {
                    (th.accent_soft, th.accent)
                };
                c.fill_rounded(sr, 6.0, s_bg);
                c.draw_text_wrapped(
                    &status_txt,
                    RectF::new(sr.x + 7.0, sr.y + 5.0, (iw - 14.0).max(80.0), s_h + 2.0),
                    FontRole::Ui10,
                    s_fg,
                    TextAlign::Left,
                    false,
                );
                btn_area_top = sr.y + sr.h;
            }

            let gap = 6.0;
            let bh = 28.0;
            if stack_footer {
                let row1_y = btn_area_top + 8.0;
                let sync_r = RectF::new(mr.x + pad, row1_y, iw, bh);
                let row2_y = row1_y + bh + 6.0;
                let half_f = ((iw - gap) * 0.5).max(48.0);
                let clear_r = RectF::new(mr.x + pad, row2_y, half_f, bh);
                let save_r = RectF::new(clear_r.x + half_f + gap, row2_y, half_f, bh);
                draw_pill_btn(
                    c,
                    st,
                    th,
                    sync_r,
                    if st.webdav_busy {
                        tr(&lang, "WebDavBtnSyncing")
                    } else {
                        tr(&lang, "WebDavBtnSaveAndSync")
                    },
                    st.webdav_busy,
                    !st.webdav_busy,
                    false,
                    hover_pt.map(|(x, y)| sync_r.contains(x, y)).unwrap_or(false),
                    UiAction::WebDavSyncNow,
                );
                draw_pill_btn(
                    c,
                    st,
                    th,
                    clear_r,
                    tr(&lang, "WebDavBtnClear"),
                    false,
                    false,
                    true,
                    hover_pt.map(|(x, y)| clear_r.contains(x, y)).unwrap_or(false),
                    UiAction::WebDavClearConfig,
                );
                draw_pill_btn(
                    c,
                    st,
                    th,
                    save_r,
                    tr(&lang, "WebDavBtnSave"),
                    false,
                    false,
                    false,
                    hover_pt.map(|(x, y)| save_r.contains(x, y)).unwrap_or(false),
                    UiAction::WebDavSaveConfig,
                );
            } else {
                let by = btn_area_top + 8.0;
                let clr_lbl = tr(&lang, "WebDavBtnClear");
                let sav_lbl = tr(&lang, "WebDavBtnSave");
                let syn_lbl = if st.webdav_busy {
                    tr(&lang, "WebDavBtnSyncing")
                } else {
                    tr(&lang, "WebDavBtnSaveAndSync")
                };
                let mut clr_w =
                    (c.gfx.measure_text_width(clr_lbl, FontRole::Ui115) + 18.0).clamp(56.0, 96.0);
                let mut sav_w =
                    (c.gfx.measure_text_width(sav_lbl, FontRole::Ui115) + 18.0).clamp(56.0, 96.0);
                let mut syn_w =
                    (c.gfx.measure_text_width(syn_lbl, FontRole::Ui115Med) + 22.0).clamp(76.0, 146.0);
                let avail = (iw - gap * 2.0).max(160.0);
                if clr_w + sav_w + syn_w > avail {
                    let scale = avail / (clr_w + sav_w + syn_w);
                    clr_w = (clr_w * scale).floor().max(44.0);
                    sav_w = (sav_w * scale).floor().max(44.0);
                    syn_w = (avail - clr_w - sav_w).max(52.0);
                }
                let clear_r = RectF::new(mr.x + pad, by, clr_w, bh);
                let sync_r = RectF::new(mr.x + mw - pad - syn_w, by, syn_w, bh);
                let save_r = RectF::new(sync_r.x - gap - sav_w, by, sav_w, bh);
                draw_pill_btn(
                    c,
                    st,
                    th,
                    clear_r,
                    clr_lbl,
                    false,
                    false,
                    true,
                    hover_pt.map(|(x, y)| clear_r.contains(x, y)).unwrap_or(false),
                    UiAction::WebDavClearConfig,
                );
                draw_pill_btn(
                    c,
                    st,
                    th,
                    save_r,
                    sav_lbl,
                    false,
                    false,
                    false,
                    hover_pt.map(|(x, y)| save_r.contains(x, y)).unwrap_or(false),
                    UiAction::WebDavSaveConfig,
                );
                draw_pill_btn(
                    c,
                    st,
                    th,
                    sync_r,
                    syn_lbl,
                    st.webdav_busy,
                    !st.webdav_busy,
                    false,
                    hover_pt.map(|(x, y)| sync_r.contains(x, y)).unwrap_or(false),
                    UiAction::WebDavSyncNow,
                );
            }
        }
        ActiveOverlay::None
        | ActiveOverlay::CenteredSettings
        | ActiveOverlay::CenteredHotkeys => {}
    }
}
