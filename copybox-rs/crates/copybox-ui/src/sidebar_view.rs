use copybox_core::card_meta::{format_file_size, FileCardMeta};
use copybox_core::hotkeys::{
    count_bound_hotkeys, effective_binding, format_toggle_hotkey_display, HotkeyAction,
};
use copybox_core::i18n::{tr, tr_fmt1, tr_fmt2, tr_fmt3};
use copybox_core::models::{ClipboardItem, FileOutputMode};
use copybox_core::theme::Rgba;

use crate::gfx::{Canvas, FontRole, RectF, TextAlign};
use crate::icons::{draw_icon, IconKind};
use crate::state::{ActiveOverlay, AppState, FocusedField, ScrollbarTarget, SidebarView, UiAction};
use crate::widgets::{
    compact_row_height, custom_card_title, draw_app_logo_mark, draw_card, draw_card_drag_ghost,
    draw_compact_row, draw_drop_hover_overlay, draw_external_batch_bar, draw_hover_tooltip,
    draw_icon_btn, draw_multi_select_bar, draw_multiline_editor, draw_paste_queue_bar,
    draw_pill_btn, draw_resize_badge, draw_scrollbar, draw_segmented, draw_slider_row,
    draw_text_input, draw_toast, draw_toggle_row, draw_toolbar_icon_btn, draw_window_chrome,
    external_batch_bar_height, multi_select_bar_height, paste_queue_bar_height, tag_chip_colors,
    RgbaAlphaExt, ThemeRuntime,
};

pub fn card_height_sidebar(
    item: &ClipboardItem,
    file_meta: Option<&FileCardMeta>,
    font_scale: f32,
) -> f32 {
    let fs = font_scale.clamp(0.85, 1.40);
    let grow = (fs - 1.0).max(0.0);
    let shrink = (1.0 - fs).max(0.0);
    let title_bonus = if custom_card_title(item).is_some() { 18.0 } else { 0.0 };

    if item.is_image() {
        if item.has_ocr_text() {
            (136.0 + grow * 16.0 + title_bonus).round()
        } else {
            (118.0 + grow * 8.0 + title_bonus).round()
        }
    } else if file_meta.is_some_and(|fm| fm.is_single_local_image()) {
        let mode_bar = if item.is_file() { 24.0 } else { 0.0 };
        (134.0 + grow * 14.0 + title_bonus + mode_bar).round()
    } else if file_meta.is_some_and(|fm| fm.total_count > 1 && fm.first_image_entry().is_some()) {
        let mode_bar = if item.is_file() { 24.0 } else { 0.0 };
        (94.0 + grow * 16.0 + title_bonus + mode_bar).round()
    } else if item.is_file() {
        (104.0 + grow * 22.0 + title_bonus).round()
    } else if copybox_core::card_meta::parse_color_swatch(&item.content).is_some() {
        (80.0 + grow * 22.0 + title_bonus).round()
    } else if item.is_code() {
        (98.0 * (1.0 + grow * 0.78 - shrink * 0.35) + title_bonus).round()
    } else {
        // Strictly O(1) bounded inspection — NEVER scan 100KB+ strings end-to-end!
        let lines = item.content.lines().take(3).count();
        let chars = if item.char_count > 0 {
            item.char_count as usize
        } else {
            item.content.chars().take(87).count()
        };
        let base = if lines >= 3 || chars > 86 {
            92.0 * (1.0 + grow * 0.82 - shrink * 0.40)
        } else if lines == 2 || chars > 38 {
            76.0 * (1.0 + grow * 0.68 - shrink * 0.35)
        } else {
            66.0 * (1.0 + grow * 0.50 - shrink * 0.28)
        };
        (base + title_bonus).round()
    }
}

fn ensure_sidebar_layout(st: &mut AppState, font_sc: f32, gap: f32, compact_mode: bool) {
    let fs_bits = font_sc.to_bits();
    let count = st.cards.len();
    if st.sidebar_layout_ver == st.cards_version
        && st.sidebar_layout_fs_bits == fs_bits
        && st.sidebar_layout_compact == compact_mode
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
    let compact_h = compact_row_height(font_sc);
    for it in &st.cards {
        let ch = if compact_mode {
            compact_h
        } else {
            card_height_sidebar(it, st.file_meta_cache.get(&it.id), font_sc)
        };
        st.sidebar_card_offsets.push(y);
        st.sidebar_card_heights.push(ch);
        y += ch + gap;
    }
    st.sidebar_total_h = y + 10.0;
    st.sidebar_layout_ver = st.cards_version;
    st.sidebar_layout_fs_bits = fs_bits;
    st.sidebar_layout_compact = compact_mode;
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
    st.card_rects.clear();
    st.list_viewport = RectF::default();
    st.pills_rect = RectF::default();
    st.tags_rect = RectF::default();
    st.hovered_card_idx = None;
    st.hovered_card_rect = None;
    let th = ThemeRuntime::from_state(st);
    let bounds = RectF::new(0.0, 0.0, dip_w, dip_h);
    let is_cursor = st.settings_mgr.settings.is_cursor_mode();
    let corner_r = if is_cursor { 12.0 } else { 0.0 };

    if is_cursor {
        c.clear(Rgba::new(0, 0, 0, 0));
    }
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
            let vw = (c.gfx.measure_text_width(&ver_badge, FontRole::Mono10) + 14.0).clamp(48.0, 68.0);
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
        }
    } else {
        let show_actions = st.settings_mgr.settings.show_actions_module;
        let bs = if is_cursor && dip_w < 380.0 && show_actions {
            22.0
        } else {
            24.0
        };
        let gap = if is_cursor && dip_w < 380.0 && show_actions {
            2.0
        } else {
            3.0
        };
        let btn_cnt = if is_cursor { 5.0 } else { 4.0 };
        let right_tools_w = btn_cnt * bs + (btn_cnt - 1.0) * gap + 12.0;

        if show_actions {
            // Tactile segmented button capsule for [Clipboard | Actions] with full half-zone hitboxes
            let seg_r = RectF::new(10.0, 7.0, (dip_w - right_tools_w - 12.0).max(116.0), 32.0);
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
                let show_icon = tr_rect.w >= tw + 24.0;
                if show_icon {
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
                } else {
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
                }
                st.push_hit(tr_rect, UiAction::SwitchTab(view), true);
            }
        } else {
            // Minimalist clipboard-only header: crisp Concept-A logo + title, leaving generous
            // drag handle breathing room on the header bar (matching Centered / Wide chrome!).
            draw_app_logo_mark(c, 12.0, 13.0);
            let title_max_w = (dip_w - right_tools_w - 44.0).max(52.0);
            c.draw_text(
                tr(&lang, "AppTitle"),
                RectF::new(38.0, 0.0, title_max_w, header_h),
                FontRole::Title13Semi,
                th.text_primary,
                TextAlign::Left,
                true,
            );
        }

        // Right chrome buttons: [LayoutSwitch (Cursor only)], LAN Phone, Quick Theme, Pin, Settings
        let btn_y = (header_h - bs) * 0.5;
        let set_r = RectF::new(dip_w - 8.0 - bs, btn_y, bs, bs);
        let pin_r = RectF::new(set_r.x - gap - bs, btn_y, bs, bs);
        let thm_r = RectF::new(pin_r.x - gap - bs, btn_y, bs, bs);
        let lan_r = RectF::new(thm_r.x - gap - bs, btn_y, bs, bs);

        if is_cursor {
            let lay_r = RectF::new(lan_r.x - gap - bs, btn_y, bs, bs);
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
        SidebarView::Actions if st.settings_mgr.settings.show_actions_module => {
            draw_sidebar_actions(c, st, &th, content_r, hover_pt)
        }
        SidebarView::Actions => draw_sidebar_clipboard(c, st, &th, content_r, hover_pt),
        SidebarView::Settings => draw_settings_content(c, st, &th, content_r, hover_pt),
        SidebarView::Hotkeys => draw_hotkeys_content(c, st, &th, content_r, hover_pt),
    }

    // Footer bar (zero-layer bottom-rounded fill)
    c.fill_bottom_rounded(footer_r, corner_r, th.header_bg);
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

    let main_hk_tip = format_toggle_hotkey_display(&st.settings_mgr.settings);
    let hk_display = if main_hk_tip.is_empty() {
        tr(&lang, "HotkeysUnbound").to_string()
    } else {
        main_hk_tip
    };
    let hk_w = (c.gfx.measure_text_width(&hk_display, FontRole::Mono10) + 6.0).clamp(56.0, 148.0);
    c.draw_text(
        &hk_display,
        RectF::new(dip_w - 12.0 - hk_w, footer_r.y, hk_w, footer_h),
        FontRole::Mono10,
        th.text_secondary,
        TextAlign::Right,
        true,
    );

    // Modals / Overlays
    draw_active_overlay(c, st, &th, bounds, hover_pt);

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
    let pad = 12.0;
    let mut y = area.y + 10.0;

    // Search row + [Compact List] + [In-app Multi-Select] + [External Batch Collect] + [Scratchpad]
    let search_h = 32.0;
    let btn_w = 26.0;
    let btn_gap = 3.5;
    let tools_w = btn_w * 4.0 + btn_gap * 3.0;
    let search_r = RectF::new(area.x + pad, y, (area.w - pad * 2.0 - tools_w - 6.0).max(96.0), search_h);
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

    let compact_r = RectF::new(search_r.x + search_r.w + 6.0, y, btn_w, search_h);
    let multi_r = RectF::new(compact_r.x + btn_w + btn_gap, y, btn_w, search_h);
    let ext_r = RectF::new(multi_r.x + btn_w + btn_gap, y, btn_w, search_h);
    let note_r = RectF::new(ext_r.x + btn_w + btn_gap, y, btn_w, search_h);

    let compact_active = st.settings_mgr.settings.compact_list_mode;
    draw_toolbar_icon_btn(
        c,
        st,
        th,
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

    // Row 1: Built-in type category filters (分类)
    let pills_r = RectF::new(area.x + pad, y, area.w - pad * 2.0, 24.0);
    draw_category_pills(c, st, th, pills_r, hover_pt);
    y += 29.0;

    // Row 2: Dedicated custom tag groups bar (标签分组)
    let tags_r = RectF::new(area.x + pad, y, area.w - pad * 2.0, 22.0);
    draw_tag_group_bar(c, st, th, tags_r, hover_pt);
    y += 29.0;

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

    // Virtualized Card List: O(1) cached prefix-sum layout + O(log N) binary-search viewport slice!
    let list_r = RectF::new(area.x, y, area.w, (area.y + area.h - y).max(40.0));
    st.list_viewport = list_r;
    let font_sc = c.gfx.font_scale;
    let is_compact_list = st.settings_mgr.settings.compact_list_mode;
    let gap = if is_compact_list { 4.0 } else { 7.0 };
    ensure_sidebar_layout(st, font_sc, gap, is_compact_list);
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
    for idx in lo..count {
        // Lazily populate file/local-image metadata ONLY for visible cards (0 syscalls if cached)
        let prev_ver = st.cards_version;
        st.ensure_file_meta_for_card(idx);
        if st.cards_version != prev_ver {
            ensure_sidebar_layout(st, font_sc, gap, is_compact_list);
            st.list_max_scroll = (st.sidebar_total_h - list_r.h).max(0.0);
            st.list_scroll_y = st.list_scroll_y.clamp(0.0, st.list_max_scroll);
        }
        let top = st.sidebar_card_offsets[idx];
        let ch = st.sidebar_card_heights[idx];
        if top > vis_bot {
            break;
        }
        let cur_y = list_r.y + 2.0 + top - st.list_scroll_y;
        let cr = RectF::new(list_r.x + pad, cur_y, card_w, ch);
        if is_compact_list {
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
}

/// Row 1: Built-in system type filters (`全部 / 文本 / 图片 / 文件 / 代码 / 已置顶`),
/// visually separated from user-created Tag Groups (`draw_tag_group_bar`).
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

    let clip_x = div_x + 6.0;
    let clip_area = RectF::new(clip_x, area.y, (area.x + area.w - clip_x).max(40.0), area.h);
    let total_w: f32 = built_ins
        .iter()
        .map(|(_, label)| (c.gfx.measure_text_width(label, FontRole::Ui115) + 16.0).max(38.0) + 5.0)
        .sum::<f32>()
        .saturating_sub_f32(5.0);
    st.pills_max_scroll = (total_w - clip_area.w).max(0.0);
    st.pills_scroll_x = st.pills_scroll_x.clamp(0.0, st.pills_max_scroll);

    c.push_clip(clip_area);
    st.push_hit_clip(clip_area);
    let mut x = clip_area.x - st.pills_scroll_x;
    for (cat_id, label) in built_ins {
        let pw = (c.gfx.measure_text_width(&label, FontRole::Ui115) + 16.0).max(38.0);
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
    st.pop_hit_clip();
    c.pop_clip();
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
    let total_w: f32 = tags
        .iter()
        .map(|(name, ic)| {
            let disp = format!("{ic} {name}");
            (c.gfx.measure_text_width(&disp, FontRole::Ui115Med) + 18.0).clamp(48.0, 136.0) + 5.0
        })
        .sum::<f32>()
        .saturating_sub_f32(5.0);
    st.tags_max_scroll = (total_w - clip_area.w).max(0.0);
    st.tags_scroll_x = st.tags_scroll_x.clamp(0.0, st.tags_max_scroll);

    c.push_clip(clip_area);
    st.push_hit_clip(clip_area);
    let mut x = clip_area.x - st.tags_scroll_x;
    for (tag_name, tag_icon) in tags {
        let cat_key = format!("tag:{tag_name}");
        let disp = format!("{tag_icon} {tag_name}");
        let pw = (c.gfx.measure_text_width(&disp, FontRole::Ui115Med) + 18.0).clamp(48.0, 136.0);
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

/// Matches a multi-word settings search query against localized labels & bilingual aliases.
pub fn settings_match(query: &str, terms: &[&str]) -> bool {
    let q = query.trim();
    if q.is_empty() {
        return true;
    }
    let haystack = terms.join(" ").to_lowercase();
    q.split_whitespace()
        .all(|tok| haystack.contains(&tok.to_lowercase()))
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

    // Pinned top Settings Search Bar (always accessible without scrolling!)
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
    c.draw_line(
        area.x,
        area.y + search_bar_h - 0.5,
        area.x + area.w,
        area.y + search_bar_h - 0.5,
        1.0,
        th.border.with_alpha_override(120),
    );

    let scroll_area = RectF::new(
        area.x,
        area.y + search_bar_h,
        area.w,
        (area.h - search_bar_h).max(40.0),
    );
    let q = sq_state.text.trim().to_string();
    let searching = !q.is_empty();

    c.push_clip(scroll_area);
    st.push_hit_clip(scroll_area);
    let hover_in = hover_pt.filter(|&(hx, hy)| scroll_area.contains(hx, hy));
    let start_y = scroll_area.y + 10.0 - st.settings_scroll_y;
    let mut y = start_y;
    let half = (w - 8.0) * 0.5;

    let section_title = |c: &Canvas<'_>, y: &mut f32, title: &str| {
        c.draw_text(
            title,
            RectF::new(scroll_area.x + pad + 2.0, *y, w, 18.0),
            FontRole::Ui105,
            th.text_secondary,
            TextAlign::Left,
            true,
        );
        *y += 22.0;
    };

    // Pre-compute match flags per setting control so section headers appear cleanly only when needed
    let m_mode = settings_match(
        &q,
        &[
            tr(&lang, "WindowModeTitle"),
            tr(&lang, "WindowModeSidebar"),
            tr(&lang, "WindowModeCentered"),
            tr(&lang, "WindowModeCursor"),
            "窗口模式 侧边栏 居中 跟随鼠标 beta window mode sidebar centered cursor",
        ],
    );
    let m_cursor_style = (s.is_cursor_mode() || searching)
        && settings_match(
            &q,
            &[
                tr(&lang, "CursorStyleTitle"),
                tr(&lang, "CursorStyleCompact"),
                tr(&lang, "CursorStyleWide"),
                "随鼠 样式 精简 列表 宽屏 网格 cursor style compact wide",
            ],
        );
    let m_cursor_anchor = (s.is_cursor_mode() || searching)
        && settings_match(
            &q,
            &[
                tr(&lang, "CursorAnchorTitle"),
                tr(&lang, "CursorAnchorNear"),
                tr(&lang, "CursorAnchorRightCenter"),
                tr(&lang, "CursorAnchorCenter"),
                "唤出 位置 对齐 光标旁 居中靠右 右侧居中 居中对准 cursor anchor near right center",
            ],
        );
    let m_caret = (s.is_cursor_mode() || searching)
        && settings_match(
            &q,
            &[
                tr(&lang, "PreferTextCaretCheck"),
                "输入光标 文字 光标 caret cursor follow",
            ],
        );
    let m_hotkeys = settings_match(
        &q,
        &[
            tr(&lang, "HotkeysSectionTitle"),
            tr(&lang, "HotkeysManageBtn"),
            tr(&lang, "TakeoverWinVCheck"),
            "快捷键 热键 win+v win v 接管 系统 剪贴板 alt+v ctrl+shift+v alt+q hotkey shortcut takeover",
        ],
    );
    let m_lang = settings_match(
        &q,
        &[
            tr(&lang, "LangSectionTitle"),
            tr(&lang, "LangZh"),
            tr(&lang, "LangEn"),
            "语言 中文 英文 language english chinese",
        ],
    );
    let m_dock = (s.is_sidebar_mode() || searching)
        && settings_match(
            &q,
            &[
                tr(&lang, "DockEdgeLabel"),
                tr(&lang, "DockEdgeLeft"),
                tr(&lang, "DockEdgeRight"),
                tr(&lang, "DockEdgeAuto"),
                "贴边 方向 左侧 右侧 边缘 dock edge left right auto",
            ],
        );
    let m_sb_edge_delay = (s.is_sidebar_mode() || searching)
        && settings_match(
            &q,
            &[
                tr(&lang, "SidebarEdgeDelayLabel"),
                "贴边 悬停 时长 延迟 停留 防误触 边缘 唤出 触发 毫秒 edge hover delay dwell duration ms sidebar",
            ],
        );
    let m_monitor = (!s.is_cursor_mode() || searching)
        && settings_match(
            &q,
            &[
                tr(&lang, "MonitorStrategyLabel"),
                tr(&lang, "MonitorFollowCursor"),
                tr(&lang, "MonitorPrimaryOnly"),
                "显示器 屏幕 多屏 主屏 monitor display screen",
            ],
        );
    let m_sb_height = (s.is_sidebar_mode() || searching)
        && settings_match(
            &q,
            &[
                tr(&lang, "SidebarHeightLabel"),
                tr(&lang, "SidebarAlignTop"),
                tr(&lang, "SidebarAlignCenter"),
                tr(&lang, "SidebarAlignBottom"),
                "侧边栏 高度 长度 对齐 顶部 底部 sidebar height align",
            ],
        );
    let m_hover_preview = settings_match(
        &q,
        &[
            tr(&lang, "ChkHoverPreview"),
            "悬停 预览 浮窗 卡片 hover preview popup",
        ],
    );
    let m_compact_list = settings_match(
        &q,
        &[
            tr(&lang, "CompactListModeCheck"),
            tr(&lang, "CompactListModeHint"),
            "紧凑 单行 列表 横条 高密度 视图 卡片 ditto compact list row strip density view",
        ],
    );
    let m_show_actions = settings_match(
        &q,
        &[
            tr(&lang, "ShowActionsModuleCheck"),
            tr(&lang, "ShowActionsModuleHint"),
            tr(&lang, "SidebarActions"),
            "快捷 看板 模块 页签 隐藏 显示 亮度 音量 媒体 quick actions module tab hide show",
        ],
    );
    let m_auto_focus = settings_match(
        &q,
        &[
            tr(&lang, "AutoFocusSearchCheck"),
            "焦点 聚焦 搜索框 抢焦点 自动聚焦 盲打 focus search open noactivate",
        ],
    );
    let m_startup = settings_match(
        &q,
        &[
            tr(&lang, "StartWithWindows"),
            "开机 自启 启动 startup boot launch windows",
        ],
    );
    let m_reset_size = settings_match(
        &q,
        &[
            tr(&lang, "BtnResetWindowSizes"),
            "重置 窗口 尺寸 大小 宽度 高度 缩放 reset window size resize",
        ],
    );

    let m_theme = settings_match(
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
    let m_font = settings_match(
        &q,
        &[
            tr(&lang, "FontSizeLabel"),
            tr(&lang, "FontSizeSmall"),
            tr(&lang, "FontSizeNormal"),
            tr(&lang, "FontSizeLarge"),
            tr(&lang, "FontSizeXLarge"),
            "字体 字号 大小 缩放 font size zoom",
        ],
    );
    let m_opacity = settings_match(
        &q,
        &[
            tr(&lang, "OpacityLabel"),
            "透明 透明度 不透明度 opacity transparent alpha",
        ],
    );
    let m_backdrop = settings_match(
        &q,
        &[
            tr(&lang, "BackdropLabel"),
            tr(&lang, "BackdropDefault"),
            tr(&lang, "BackdropMica"),
            tr(&lang, "BackdropAcrylic"),
            "材质 云母 亚克力 毛玻璃 backdrop mica acrylic",
        ],
    );
    let m_sound = settings_match(
        &q,
        &[
            tr(&lang, "ChkSoundEffects"),
            "音效 声音 提示音 sound audio cue",
        ],
    );
    let m_anim = settings_match(
        &q,
        &[
            tr(&lang, "WindowAnimationsCheck"),
            "动画 微动效 弹出 收起 过渡 animation fade slide",
        ],
    );

    let m_fs_dnd = settings_match(
        &q,
        &[
            tr(&lang, "ChkFullscreenDnd"),
            "全屏 游戏 免打扰 fullscreen game dnd",
        ],
    );
    let m_manual_dnd = settings_match(
        &q,
        &[
            tr(&lang, "ChkManualDnd"),
            "禁用 边缘 滑出 误触 免打扰 manual dnd edge wake",
        ],
    );
    let m_auto_mask = settings_match(
        &q,
        &[
            tr(&lang, "ChkAutoMaskSensitive"),
            "隐私 敏感 信息 打码 遮罩 脱敏 密钥 密码 mask sensitive privacy",
        ],
    );
    let m_ignore_pwd = settings_match(
        &q,
        &[
            tr(&lang, "ChkIgnorePasswordManagers"),
            "密码管理器 忽略 屏蔽 隐私 password manager ignore",
        ],
    );
    let m_blacklist = settings_match(
        &q,
        &[
            tr(&lang, "PrivacyBlacklistLabel"),
            "黑名单 排除 应用 进程 blacklist exclude app keepass 1password",
        ],
    );

    let m_dedup = settings_match(
        &q,
        &[
            tr(&lang, "ChkDeduplicateOnCopy"),
            "去重 重复 合并 deduplicate duplicate",
        ],
    );
    let m_max_hist = settings_match(
        &q,
        &[
            tr(&lang, "MaxHistoryLabel"),
            tr(&lang, "MaxHistoryItemsTitle"),
            tr(&lang, "MaxHistoryUnlimited"),
            "历史 上限 条数 保留 无限 200 500 1000 history limit count max items",
        ],
    );
    let m_single_click = settings_match(
        &q,
        &[
            tr(&lang, "SingleClickPasteCheck"),
            tr(&lang, "SingleClickPasteHint"),
            "单击 点击 卡片 直接 贴入 粘贴 焦点 光标 click card paste cursor focus",
        ],
    );
    let m_file_mode = settings_match(
        &q,
        &[
            tr(&lang, "DefaultFileModeTitle"),
            tr(&lang, "DefaultFileModeHint"),
            tr(&lang, "DetectTextFilePathsCheck"),
            tr(&lang, "DetectTextFilePathsHint"),
            tr(&lang, "FileModeFile"),
            tr(&lang, "FileModePath"),
            tr(&lang, "FileModeBoth"),
            tr(&lang, "FileModeSequential"),
            "文件 路径 地址 识别 文件地址 文本路径 转文件 两者 共存 连贴 两次 双贴 双格式 输出 粘贴 默认 file path text detect both dual seq sequential output mode",
        ],
    );
    let m_dblclick = settings_match(
        &q,
        &[
            tr(&lang, "DoubleClickTitle"),
            tr(&lang, "DoubleClickCopy"),
            tr(&lang, "DoubleClickPaste"),
            "双击 卡片 复制 贴入 double click paste copy",
        ],
    );
    let m_close_act = settings_match(
        &q,
        &[
            tr(&lang, "CloseActionTitle"),
            tr(&lang, "CloseActionTray"),
            tr(&lang, "CloseActionExit"),
            "关闭 托盘 退出 close action tray exit",
        ],
    );
    let m_show_tray = settings_match(
        &q,
        &[
            tr(&lang, "ShowTrayIconCheck"),
            tr(&lang, "ShowTrayIconHint"),
            "系统托盘 托盘图标 隐藏托盘 通知区 show hide tray icon taskbar notification",
        ],
    );
    let m_deactivate = settings_match(
        &q,
        &[
            tr(&lang, "DeactivateTitle"),
            "点击 外部 隐藏 失焦 blur deactivate hide",
        ],
    );
    let m_storage = settings_match(
        &q,
        &[
            tr(&lang, "StoragePathTitle"),
            tr(&lang, "FollowAppDirCheck"),
            tr(&lang, "BrowseButton"),
            tr(&lang, "StorageUsageTitle"),
            tr(&lang, "BtnCleanOldImages"),
            "存储 目录 路径 便携 随程序 空间 占用 磁盘 缓存 清理 大图 storage directory path folder portable disk space usage cache clean",
        ],
    );
    let m_ocr = settings_match(
        &q,
        &[
            tr(&lang, "BtnBackfillOcr"),
            "ocr 识图 图片 文字 索引 image text index",
        ],
    );
    let m_backup = settings_match(
        &q,
        &[
            tr(&lang, "BtnExportBackup"),
            tr(&lang, "BtnImportBackup"),
            "导出 导入 备份 迁移 恢复 backup export import",
        ],
    );
    let m_admin = settings_match(
        &q,
        &[
            tr(&lang, "BtnRestartAsAdmin"),
            tr(&lang, "BadgeRunningAsAdmin"),
            "管理员 权限 提权 重启 拖放 uipi admin elevate restart",
        ],
    );
    let m_queue = settings_match(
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
    let m_about = settings_match(
        &q,
        &[
            tr(&lang, "AboutSectionTitle"),
            tr(&lang, "OfflineBadge"),
            tr(&lang, "AboutOfflineHint"),
            tr(&lang, "BtnGithubReleases"),
            tr(&lang, "BtnGithubRepo"),
            "github 更新 下载 版本 发布 反馈 开源 离线 官网 update download release about version issue repo",
        ],
    );
    let m_clear_exit = settings_match(
        &q,
        &[
            tr(&lang, "TrayClear"),
            tr(&lang, "BtnExitApp"),
            "清空 历史 退出 程序 clear history exit quit",
        ],
    );

    let any_general = m_mode
        || m_cursor_style
        || m_cursor_anchor
        || m_caret
        || m_hotkeys
        || m_lang
        || m_dock
        || m_sb_edge_delay
        || m_monitor
        || m_sb_height
        || m_hover_preview
        || m_compact_list
        || m_show_actions
        || m_auto_focus
        || m_startup
        || m_reset_size;
    let any_appearance = m_theme || m_font || m_opacity || m_backdrop || m_sound || m_anim;
    let any_privacy = m_fs_dnd || m_manual_dnd || m_auto_mask || m_ignore_pwd || m_blacklist;
    let any_storage = m_dedup
        || m_max_hist
        || m_single_click
        || m_file_mode
        || m_queue
        || m_dblclick
        || m_close_act
        || m_show_tray
        || m_deactivate
        || m_storage
        || m_ocr
        || m_backup
        || m_admin
        || m_clear_exit;

    // 1. General
    if any_general {
        section_title(c, &mut y, tr(&lang, "WindowModeTitle"));
    }
    if m_mode {
        let mode_seg_r = RectF::new(scroll_area.x + pad, y, w, 28.0);
        draw_segmented(
            c,
            st,
            th,
            mode_seg_r,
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
        y += 34.0;
    }

    if m_cursor_style {
        c.draw_text(
            tr(&lang, "CursorStyleTitle"),
            RectF::new(scroll_area.x + pad + 2.0, y, w, 16.0),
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
            RectF::new(scroll_area.x + pad, y, w, 26.0),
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
        y += 32.0;
    }

    if m_cursor_anchor {
        c.draw_text(
            tr(&lang, "CursorAnchorTitle"),
            RectF::new(scroll_area.x + pad + 2.0, y, w, 16.0),
            FontRole::Ui10,
            th.text_secondary,
            TextAlign::Left,
            true,
        );
        y += 18.0;
        let is_center_anchor = s.cursor_anchor.eq_ignore_ascii_case("CenterOnCursor");
        let is_right_center = s.cursor_anchor.eq_ignore_ascii_case("RightCenterOfCursor")
            || s.cursor_anchor.eq_ignore_ascii_case("RightCenter");
        draw_segmented(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 26.0),
            &[
                (
                    tr(&lang, "CursorAnchorNear"),
                    !is_center_anchor && !is_right_center,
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
            ],
            hover_in,
        );
        y += 30.0;
    }

    if m_caret {
        draw_toggle_row(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 28.0),
            tr(&lang, "PreferTextCaretCheck"),
            s.prefer_text_caret,
            hover_in,
            UiAction::TogglePreferTextCaret,
        );
        y += 32.0;
    }

    if m_hotkeys {
        // Main Hotkey quick presets + All-Features Shortcut Customizer entry button
        let cur_hk = effective_binding(&s, HotkeyAction::ToggleWindow);
        draw_segmented(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 26.0),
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
        let hk_btn_r = RectF::new(scroll_area.x + pad, y, w, 28.0);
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

        draw_toggle_row(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 28.0),
            tr(&lang, "TakeoverWinVCheck"),
            s.takeover_win_v,
            hover_in,
            UiAction::ToggleTakeoverWinV,
        );
        y += 28.0;
        c.draw_text(
            tr(&lang, "TakeoverWinVHint"),
            RectF::new(scroll_area.x + pad + 4.0, y, (w - 8.0).max(40.0), 16.0),
            FontRole::Ui10,
            th.text_secondary,
            TextAlign::Left,
            true,
        );
        y += 22.0;
    }

    if m_lang {
        draw_segmented(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 28.0),
            &[
                (tr(&lang, "LangZh"), s.language != "en-US", UiAction::SetLanguage("zh-CN")),
                (tr(&lang, "LangEn"), s.language == "en-US", UiAction::SetLanguage("en-US")),
            ],
            hover_in,
        );
        y += 29.0;
        c.draw_text(
            tr(&lang, "MaxHistoryItemsHint"),
            RectF::new(scroll_area.x + pad, y, w, 16.0),
            FontRole::Ui10,
            th.text_secondary,
            TextAlign::Left,
            true,
        );
        y += 22.0;
    }

    if m_dock {
        c.draw_text(
            tr(&lang, "DockEdgeLabel"),
            RectF::new(scroll_area.x + pad + 2.0, y, w, 16.0),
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
            RectF::new(scroll_area.x + pad, y, w, 26.0),
            &[
                (tr(&lang, "DockEdgeLeft"), is_left, UiAction::SetDockEdge("Left")),
                (tr(&lang, "DockEdgeRight"), is_right, UiAction::SetDockEdge("Right")),
                (tr(&lang, "DockEdgeAuto"), is_auto, UiAction::SetDockEdge("Auto")),
            ],
            hover_in,
        );
        y += 32.0;
    }

    if m_sb_edge_delay {
        let delay_ms = s.effective_sidebar_edge_delay_ms() as i32;
        let delay_txt = if delay_ms == 0 {
            tr(&lang, "SidebarEdgeDelayInstant").to_string()
        } else {
            format!("{delay_ms} ms")
        };
        let _ = draw_slider_row(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 38.0),
            None,
            tr(&lang, "SidebarEdgeDelayLabel"),
            &delay_txt,
            (delay_ms as f32 / 2000.0).clamp(0.0, 1.0),
            UiAction::SliderSidebarEdgeDelay,
        );
        y += 40.0;
        draw_segmented(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 24.0),
            &[
                ("100ms", delay_ms == 100, UiAction::SetSidebarEdgeDelay(100)),
                ("300ms", delay_ms == 300, UiAction::SetSidebarEdgeDelay(300)),
                ("500ms", delay_ms == 500, UiAction::SetSidebarEdgeDelay(500)),
                ("1000ms", delay_ms == 1000, UiAction::SetSidebarEdgeDelay(1000)),
            ],
            hover_in,
        );
        y += 30.0;
    }

    if m_monitor {
        c.draw_text(
            tr(&lang, "MonitorStrategyLabel"),
            RectF::new(scroll_area.x + pad + 2.0, y, w, 16.0),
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
            RectF::new(scroll_area.x + pad, y, w, 26.0),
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
    }

    if m_sb_height {
        let sb_h_pct = s.sidebar_height_percent.clamp(45, 100);
        let _ = draw_slider_row(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 38.0),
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
            RectF::new(scroll_area.x + pad, y, w, 24.0),
            &[
                ("60%", sb_h_pct == 60, UiAction::SetSidebarHeight(60)),
                ("75%", sb_h_pct == 75, UiAction::SetSidebarHeight(75)),
                ("90%", sb_h_pct == 90, UiAction::SetSidebarHeight(90)),
                ("100%", sb_h_pct == 100, UiAction::SetSidebarHeight(100)),
            ],
            hover_in,
        );
        y += 30.0;

        let is_align_top = s.sidebar_vertical_align.eq_ignore_ascii_case("Top");
        let is_align_bottom = s.sidebar_vertical_align.eq_ignore_ascii_case("Bottom");
        let is_align_center = !is_align_top && !is_align_bottom;
        draw_segmented(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 26.0),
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
    }

    if m_hover_preview {
        draw_toggle_row(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 28.0),
            tr(&lang, "ChkHoverPreview"),
            s.enable_hover_preview,
            hover_in,
            UiAction::ToggleHoverPreview,
        );
        y += 30.0;
    }

    if m_compact_list {
        draw_toggle_row(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 28.0),
            tr(&lang, "CompactListModeCheck"),
            s.compact_list_mode,
            hover_in,
            UiAction::ToggleCompactListMode,
        );
        y += 28.0;
        c.draw_text(
            tr(&lang, "CompactListModeHint"),
            RectF::new(scroll_area.x + pad, y, w, 16.0),
            FontRole::Ui10,
            th.text_secondary,
            TextAlign::Left,
            true,
        );
        y += 22.0;
    }

    if m_show_actions {
        draw_toggle_row(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 28.0),
            tr(&lang, "ShowActionsModuleCheck"),
            s.show_actions_module,
            hover_in,
            UiAction::ToggleShowActionsModule,
        );
        y += 28.0;
        c.draw_text(
            tr(&lang, "ShowActionsModuleHint"),
            RectF::new(scroll_area.x + pad, y, w, 16.0),
            FontRole::Ui10,
            th.text_secondary,
            TextAlign::Left,
            true,
        );
        y += 22.0;
    }

    if m_auto_focus {
        draw_toggle_row(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 28.0),
            tr(&lang, "AutoFocusSearchCheck"),
            s.auto_focus_search_on_open,
            hover_in,
            UiAction::ToggleAutoFocusSearch,
        );
        y += 30.0;
    }

    if m_startup {
        draw_toggle_row(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 28.0),
            tr(&lang, "StartWithWindows"),
            s.start_with_windows,
            hover_in,
            UiAction::ToggleStartWithWindows,
        );
        y += 32.0;
    }

    if m_reset_size {
        let reset_sz_r = RectF::new(scroll_area.x + pad, y, w, 26.0);
        draw_pill_btn(
            c,
            st,
            th,
            reset_sz_r,
            tr(&lang, "BtnResetWindowSizes"),
            false,
            false,
            false,
            hover_in.map(|(x, y)| reset_sz_r.contains(x, y)).unwrap_or(false),
            UiAction::ResetWindowSizes,
        );
        y += 34.0;
    }

    // 2. Appearance
    if any_appearance {
        if any_general {
            y += 4.0;
        }
        section_title(c, &mut y, tr(&lang, "AppearanceTitle"));
    }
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
        let t_gap = 6.0;
        let w1 = (w - t_gap * 2.0) / 3.0;
        for (i, (id, lbl)) in row1.into_iter().enumerate() {
            let r = RectF::new(scroll_area.x + pad + i as f32 * (w1 + t_gap), y, w1, 26.0);
            let active = s.theme_mode.eq_ignore_ascii_case(id);
            let hov = hover_in.map(|(x, y)| r.contains(x, y)).unwrap_or(false);
            draw_pill_btn(c, st, th, r, lbl, active, false, false, hov, UiAction::SetTheme(id));
        }
        let w2 = (w - t_gap * 3.0) / 4.0;
        for (i, (id, lbl)) in row2.into_iter().enumerate() {
            let r = RectF::new(
                scroll_area.x + pad + i as f32 * (w2 + t_gap),
                y + 32.0,
                w2,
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
    }

    if m_font {
        let font_pct = s.font_size_percent.clamp(85, 140);
        let _ = draw_slider_row(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 38.0),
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
            RectF::new(scroll_area.x + pad, y, w, 24.0),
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
    }

    if m_opacity {
        let op_norm = copybox_core::theme::normalize_window_opacity(s.window_opacity);
        let transp_pct = ((1.0 - op_norm) * 100.0).round().clamp(0.0, 85.0) as i32;
        let _ = draw_slider_row(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 38.0),
            None,
            tr(&lang, "OpacityLabel"),
            &format!("{transp_pct}%"),
            (transp_pct as f32 / 85.0).clamp(0.0, 1.0),
            UiAction::SliderOpacity,
        );
        y += 44.0;
    }

    if m_backdrop {
        draw_segmented(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 26.0),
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
    }

    if m_sound {
        draw_toggle_row(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 28.0),
            tr(&lang, "ChkSoundEffects"),
            s.enable_sound_effects,
            hover_in,
            UiAction::ToggleSoundEffects,
        );
        y += 30.0;
    }

    if m_anim {
        draw_toggle_row(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 28.0),
            tr(&lang, "WindowAnimationsCheck"),
            s.enable_window_animations,
            hover_in,
            UiAction::ToggleWindowAnimations,
        );
        y += 36.0;
    }

    // 3. Privacy & DND
    if any_privacy {
        section_title(c, &mut y, tr(&lang, "SmartGuardTitle"));
    }
    if m_fs_dnd {
        draw_toggle_row(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 28.0),
            tr(&lang, "ChkFullscreenDnd"),
            s.enable_fullscreen_dnd,
            hover_in,
            UiAction::ToggleFullscreenDnd,
        );
        y += 30.0;
    }
    if m_manual_dnd {
        draw_toggle_row(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 28.0),
            tr(&lang, "ChkManualDnd"),
            s.is_manual_dnd_mode,
            hover_in,
            UiAction::ToggleManualDnd,
        );
        y += 30.0;
    }
    if m_auto_mask {
        draw_toggle_row(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 28.0),
            tr(&lang, "ChkAutoMaskSensitive"),
            s.auto_mask_sensitive_data,
            hover_in,
            UiAction::ToggleAutoMask,
        );
        y += 30.0;
    }
    if m_ignore_pwd {
        draw_toggle_row(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 28.0),
            tr(&lang, "ChkIgnorePasswordManagers"),
            s.ignore_password_managers,
            hover_in,
            UiAction::ToggleIgnorePwdManagers,
        );
        y += 32.0;
    }
    if m_blacklist {
        let bl_state = st.blacklist_input.clone();
        draw_text_input(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 28.0),
            FocusedField::Blacklist,
            &bl_state,
            &format!("{} (e.g. keepass, 1password)", tr(&lang, "PrivacyBlacklistLabel")),
            None,
            false,
        );
        y += 38.0;
    }

    // 4. Storage & Behavior
    if any_storage {
        section_title(c, &mut y, tr(&lang, "StoragePathTitle"));
    }
    if m_dedup {
        draw_toggle_row(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 28.0),
            tr(&lang, "ChkDeduplicateOnCopy"),
            s.deduplicate_on_copy,
            hover_in,
            UiAction::ToggleDeduplicate,
        );
        y += 32.0;
    }

    if m_max_hist {
        c.draw_text(
            tr(&lang, "MaxHistoryItemsTitle"),
            RectF::new(scroll_area.x + pad, y, w, 18.0),
            FontRole::Ui105,
            th.text_secondary,
            TextAlign::Left,
            true,
        );
        y += 20.0;
        let lbl_200 = tr_fmt1(&lang, "MaxHistoryCountFmt", 200);
        let lbl_500 = tr_fmt1(&lang, "MaxHistoryCountFmt", 500);
        let lbl_1000 = tr_fmt1(&lang, "MaxHistoryCountFmt", 1000);
        draw_segmented(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 26.0),
            &[
                (&lbl_200, s.max_history_count == 200, UiAction::SetMaxHistory(200)),
                (&lbl_500, s.max_history_count == 500, UiAction::SetMaxHistory(500)),
                (&lbl_1000, s.max_history_count == 1000, UiAction::SetMaxHistory(1000)),
                (
                    tr(&lang, "MaxHistoryUnlimited"),
                    s.max_history_count <= 0,
                    UiAction::SetMaxHistory(0),
                ),
            ],
            hover_in,
        );
        y += 29.0;
        c.draw_text(
            tr(&lang, "MaxHistoryItemsHint"),
            RectF::new(scroll_area.x + pad, y, w, 16.0),
            FontRole::Ui10,
            th.text_secondary,
            TextAlign::Left,
            true,
        );
        y += 22.0;
    }

    if m_single_click {
        draw_toggle_row(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 28.0),
            tr(&lang, "SingleClickPasteCheck"),
            s.single_click_paste,
            hover_in,
            UiAction::ToggleSingleClickPaste,
        );
        y += 28.0;
        c.draw_text(
            tr(&lang, "SingleClickPasteHint"),
            RectF::new(scroll_area.x + pad, y, w, 16.0),
            FontRole::Ui10,
            th.text_secondary,
            TextAlign::Left,
            true,
        );
        y += 22.0;
    }

    if m_file_mode {
        c.draw_text(
            tr(&lang, "DefaultFileModeTitle"),
            RectF::new(scroll_area.x + pad + 2.0, y, w, 16.0),
            FontRole::Ui10,
            th.text_secondary,
            TextAlign::Left,
            true,
        );
        y += 18.0;
        let cur_fm = s.effective_default_file_output_mode();
        draw_segmented(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 26.0),
            &[
                (
                    tr(&lang, "FileModeFile"),
                    cur_fm == FileOutputMode::File,
                    UiAction::SetDefaultFileOutputMode("File"),
                ),
                (
                    tr(&lang, "FileModePath"),
                    cur_fm == FileOutputMode::Path,
                    UiAction::SetDefaultFileOutputMode("Path"),
                ),
                (
                    tr(&lang, "FileModeBoth"),
                    cur_fm == FileOutputMode::Both,
                    UiAction::SetDefaultFileOutputMode("Both"),
                ),
                (
                    tr(&lang, "FileModeSequential"),
                    cur_fm == FileOutputMode::Sequential,
                    UiAction::SetDefaultFileOutputMode("Sequential"),
                ),
            ],
            hover_in,
        );
        y += 29.0;
        c.draw_text(
            tr(&lang, "DefaultFileModeHint"),
            RectF::new(scroll_area.x + pad, y, w, 16.0),
            FontRole::Ui10,
            th.text_secondary,
            TextAlign::Left,
            true,
        );
        y += 22.0;

        draw_toggle_row(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 28.0),
            tr(&lang, "DetectTextFilePathsCheck"),
            s.detect_text_file_paths,
            hover_in,
            UiAction::ToggleDetectTextFilePaths,
        );
        y += 28.0;
        c.draw_text(
            tr(&lang, "DetectTextFilePathsHint"),
            RectF::new(scroll_area.x + pad, y, w, 16.0),
            FontRole::Ui10,
            th.text_secondary,
            TextAlign::Left,
            true,
        );
        y += 22.0;
    }

    if m_queue {
        c.fill_rect(RectF::new(scroll_area.x + pad, y, w, 1.0), th.border);
        y += 10.0;
        c.draw_text(
            tr(&lang, "QueueSectionTitle"),
            RectF::new(scroll_area.x + pad + 2.0, y, w, 18.0),
            FontRole::Ui115Med,
            th.accent,
            TextAlign::Left,
            true,
        );
        y += 20.0;

        c.draw_text(
            tr(&lang, "ExtBatchModeLabel"),
            RectF::new(scroll_area.x + pad + 2.0, y, w, 16.0),
            FontRole::Ui10,
            th.text_secondary,
            TextAlign::Left,
            true,
        );
        y += 18.0;
        let auto_q = s.external_batch_auto_queue();
        draw_segmented(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 26.0),
            &[
                (
                    tr(&lang, "ExtBatchModeQueue"),
                    auto_q,
                    UiAction::SetExternalBatchMode("Queue"),
                ),
                (
                    tr(&lang, "ExtBatchModeMerge"),
                    !auto_q,
                    UiAction::SetExternalBatchMode("Merge"),
                ),
            ],
            hover_in,
        );
        y += 30.0;

        c.draw_text(
            tr(&lang, "QueueDefaultOrderLabel"),
            RectF::new(scroll_area.x + pad + 2.0, y, w, 16.0),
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
            RectF::new(scroll_area.x + pad, y, w, 26.0),
            &[
                (
                    tr(&lang, "QueueOrderFifoFull"),
                    !s.queue_paste_reverse,
                    UiAction::SetQueueOrder(false),
                ),
                (
                    tr(&lang, "QueueOrderLifoFull"),
                    s.queue_paste_reverse,
                    UiAction::SetQueueOrder(true),
                ),
            ],
            hover_in,
        );
        y += 30.0;

        c.draw_text(
            tr(&lang, "QueueBatchSepLabel"),
            RectF::new(scroll_area.x + pad + 2.0, y, w, 16.0),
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
            RectF::new(scroll_area.x + pad, y, w, 26.0),
            &[
                (
                    tr(&lang, "QueueBatchSepTab"),
                    !s.queue_batch_uses_enter(),
                    UiAction::SetQueueBatchSep("Tab"),
                ),
                (
                    tr(&lang, "QueueBatchSepEnter"),
                    s.queue_batch_uses_enter(),
                    UiAction::SetQueueBatchSep("Enter"),
                ),
            ],
            hover_in,
        );
        y += 30.0;

        c.draw_text(
            tr(&lang, "QueueSpeedLabel"),
            RectF::new(scroll_area.x + pad + 2.0, y, w, 16.0),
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
            RectF::new(scroll_area.x + pad, y, w, 26.0),
            &[
                (
                    tr(&lang, "QueueSpeedFast"),
                    s.queue_batch_speed.eq_ignore_ascii_case("Fast"),
                    UiAction::SetQueueBatchSpeed("Fast"),
                ),
                (
                    tr(&lang, "QueueSpeedBalanced"),
                    !s.queue_batch_speed.eq_ignore_ascii_case("Fast")
                        && !s.queue_batch_speed.eq_ignore_ascii_case("Compat"),
                    UiAction::SetQueueBatchSpeed("Balanced"),
                ),
                (
                    tr(&lang, "QueueSpeedCompat"),
                    s.queue_batch_speed.eq_ignore_ascii_case("Compat"),
                    UiAction::SetQueueBatchSpeed("Compat"),
                ),
            ],
            hover_in,
        );
        y += 30.0;

        c.draw_text(
            tr(&lang, "QueueAutoAdvanceLabel"),
            RectF::new(scroll_area.x + pad + 2.0, y, w, 16.0),
            FontRole::Ui10,
            th.text_secondary,
            TextAlign::Left,
            true,
        );
        y += 18.0;
        let adv = s.queue_single_auto_advance_mode();
        draw_segmented(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 26.0),
            &[
                (
                    tr(&lang, "QueueAutoAdvNone"),
                    adv == "None",
                    UiAction::SetQueueAutoAdvance("None"),
                ),
                (
                    tr(&lang, "QueueAutoAdvTab"),
                    adv == "Tab",
                    UiAction::SetQueueAutoAdvance("Tab"),
                ),
                (
                    tr(&lang, "QueueAutoAdvEnter"),
                    adv == "Enter",
                    UiAction::SetQueueAutoAdvance("Enter"),
                ),
            ],
            hover_in,
        );
        y += 30.0;

        draw_toggle_row(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 28.0),
            tr(&lang, "ChkQueuePlainText"),
            s.queue_plain_text_only,
            hover_in,
            UiAction::ToggleQueuePlainText,
        );
        y += 28.0;

        draw_toggle_row(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 28.0),
            tr(&lang, "ChkQueueLoopMode"),
            s.queue_loop_mode,
            hover_in,
            UiAction::ToggleQueueLoop,
        );
        y += 28.0;

        draw_toggle_row(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 28.0),
            tr(&lang, "ChkQueuePersistLoop"),
            s.queue_persist_in_loop,
            hover_in,
            UiAction::ToggleQueuePersistLoop,
        );
        y += 28.0;

        draw_toggle_row(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 28.0),
            tr(&lang, "ChkQueueTrimNewline"),
            s.queue_trim_trailing_newline,
            hover_in,
            UiAction::ToggleQueueTrimNewline,
        );
        y += 28.0;

        draw_toggle_row(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 28.0),
            tr(&lang, "ChkQueueHud"),
            s.enable_queue_hud,
            hover_in,
            UiAction::ToggleQueueHud,
        );
        y += 28.0;

        draw_toggle_row(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 28.0),
            tr(&lang, "ChkQueueHudPersistent"),
            s.queue_hud_persistent,
            hover_in,
            UiAction::ToggleQueueHudPersistent,
        );
        y += 30.0;
    }

    if m_dblclick {
        draw_segmented(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 26.0),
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
    }

    if m_close_act {
        let is_exit_close = s.close_action.eq_ignore_ascii_case("Exit")
            || s.close_action.eq_ignore_ascii_case("ExitApp");
        draw_segmented(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 26.0),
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
    }

    if m_show_tray {
        draw_toggle_row(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 28.0),
            tr(&lang, "ShowTrayIconCheck"),
            s.show_tray_icon,
            hover_in,
            UiAction::ToggleShowTrayIcon,
        );
        y += 28.0;
        c.draw_text(
            tr(&lang, "ShowTrayIconHint"),
            RectF::new(scroll_area.x + pad + 2.0, y, w - 4.0, 16.0),
            FontRole::Ui10,
            th.text_secondary,
            TextAlign::Left,
            true,
        );
        y += 20.0;
    }

    if m_deactivate {
        draw_toggle_row(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 28.0),
            tr(&lang, "DeactivateTitle"),
            s.hide_on_deactivate,
            hover_in,
            UiAction::ToggleHideOnDeactivate,
        );
        y += 30.0;
    }

    if m_storage {
        draw_toggle_row(
            c,
            st,
            th,
            RectF::new(scroll_area.x + pad, y, w, 28.0),
            tr(&lang, "FollowAppDirCheck"),
            s.follow_app_directory,
            hover_in,
            UiAction::ToggleFollowAppDir,
        );
        y += 30.0;

        let path_r = RectF::new(scroll_area.x + pad, y, w - 66.0, 26.0);
        c.fill_rounded(path_r, 6.0, th.input_bg);
        c.draw_text(
            &s.storage_directory,
            RectF::new(path_r.x + 8.0, path_r.y, path_r.w - 16.0, path_r.h),
            FontRole::Mono10,
            th.text_secondary,
            TextAlign::Left,
            true,
        );
        let br_r = RectF::new(scroll_area.x + pad + w - 60.0, y, 60.0, 26.0);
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
        y += 34.0;

        // Local Disk Usage breakdown card + 1-click expired image cache cleaner
        let usage = st.storage_usage;
        let card_r = RectF::new(scroll_area.x + pad, y, w, 74.0);
        c.fill_rounded(card_r, 8.0, th.card_bg);
        c.stroke_rounded(card_r.inset(0.5), 7.5, 1.0, th.border);

        let tot_str = format_file_size(usage.total_bytes());
        let tot_w = (c.gfx.measure_text_width(&tot_str, FontRole::Mono10) + 12.0).clamp(44.0, 82.0);
        let tot_r = RectF::new(card_r.x + card_r.w - 10.0 - tot_w, card_r.y + 7.0, tot_w, 17.0);
        c.fill_rounded(tot_r, 4.5, th.accent_soft);
        c.draw_text(&tot_str, tot_r, FontRole::Mono10, th.accent, TextAlign::Center, true);

        c.draw_text(
            tr(&lang, "StorageUsageTitle"),
            RectF::new(card_r.x + 10.0, card_r.y + 7.0, (tot_r.x - card_r.x - 16.0).max(60.0), 17.0),
            FontRole::Ui105,
            th.text_primary,
            TextAlign::Left,
            true,
        );
        let detail = tr_fmt3(
            &lang,
            "StorageUsageFmt",
            format_file_size(usage.db_bytes),
            usage.image_file_count,
            format_file_size(usage.images_bytes),
        );
        c.draw_text(
            &detail,
            RectF::new(card_r.x + 10.0, card_r.y + 26.0, card_r.w - 20.0, 15.0),
            FontRole::Ui10,
            th.text_secondary,
            TextAlign::Left,
            true,
        );
        let cln_r = RectF::new(card_r.x + 10.0, card_r.y + 44.0, card_r.w - 20.0, 22.0);
        draw_pill_btn(
            c,
            st,
            th,
            cln_r,
            tr(&lang, "BtnCleanOldImages"),
            false,
            false,
            false,
            hover_in.map(|(x, y)| cln_r.contains(x, y)).unwrap_or(false),
            UiAction::CleanOldImages,
        );
        y += 82.0;
    }

    // 5. Tools: OCR Backfill, Backup Export/Import, Stats, Clear & Exit
    if m_ocr {
        let ocr_lbl = if let Some((done, total)) = st.ocr_backfill_progress {
            tr_fmt2(&lang, "BtnBackfillOcrWorking", done, total)
        } else {
            tr(&lang, "BtnBackfillOcr").to_string()
        };
        let ocr_r = RectF::new(scroll_area.x + pad, y, w, 28.0);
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
    }

    if m_backup {
        let exp_r = RectF::new(scroll_area.x + pad, y, half, 28.0);
        let imp_r = RectF::new(scroll_area.x + pad + half + 8.0, y, half, 28.0);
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
    }

    if !searching {
        let stats_str = tr_fmt3(
            &lang,
            "StatusInfoFormat",
            st.stats.total_count,
            st.stats.pinned_count,
            st.stats.image_count,
        );
        c.draw_text(
            &stats_str,
            RectF::new(scroll_area.x + pad, y, w, 18.0),
            FontRole::Ui105,
            th.text_secondary,
            TextAlign::Center,
            true,
        );
        y += 24.0;
    }

    if m_about {
        section_title(c, &mut y, tr(&lang, "AboutSectionTitle"));
        let card_r = RectF::new(scroll_area.x + pad, y, w, 84.0);
        c.fill_rounded(card_r, 8.0, th.card_bg);
        c.stroke_rounded(card_r.inset(0.5), 8.0, 1.0, th.border);

        let offline_lbl = tr(&lang, "OfflineBadge");
        let badge_w = (c.gfx.measure_text_width(offline_lbl, FontRole::Ui10) + 14.0).clamp(62.0, 96.0);
        let badge_r = RectF::new(card_r.x + card_r.w - 10.0 - badge_w, card_r.y + 8.0, badge_w, 18.0);
        c.fill_rounded(badge_r, 9.0, th.accent_soft);
        c.stroke_rounded(badge_r.inset(0.5), 9.0, 1.0, th.accent.with_alpha_override(110));
        c.draw_text(
            offline_lbl,
            badge_r,
            FontRole::Ui10,
            th.accent,
            TextAlign::Center,
            true,
        );

        let ver_title = format!("CopyBox v{}", copybox_core::APP_VERSION);
        c.draw_text(
            &ver_title,
            RectF::new(card_r.x + 10.0, card_r.y + 7.0, (badge_r.x - card_r.x - 16.0).max(80.0), 20.0),
            FontRole::Ui115Med,
            th.text_primary,
            TextAlign::Left,
            true,
        );

        c.draw_text(
            tr(&lang, "AboutOfflineHint"),
            RectF::new(card_r.x + 10.0, card_r.y + 28.0, card_r.w - 20.0, 16.0),
            FontRole::Ui10,
            th.text_secondary,
            TextAlign::Left,
            true,
        );

        let btn_inner_w = ((card_r.w - 20.0 - 6.0) * 0.5).max(60.0);
        let dl_r = RectF::new(card_r.x + 10.0, card_r.y + 49.0, btn_inner_w, 26.0);
        let repo_r = RectF::new(dl_r.x + btn_inner_w + 6.0, card_r.y + 49.0, btn_inner_w, 26.0);
        draw_pill_btn(
            c,
            st,
            th,
            dl_r,
            tr(&lang, "BtnGithubReleases"),
            false,
            true,
            false,
            hover_in.map(|(x, y)| dl_r.contains(x, y)).unwrap_or(false),
            UiAction::OpenGithubReleases,
        );
        draw_pill_btn(
            c,
            st,
            th,
            repo_r,
            tr(&lang, "BtnGithubRepo"),
            false,
            false,
            false,
            hover_in.map(|(x, y)| repo_r.contains(x, y)).unwrap_or(false),
            UiAction::OpenGithubRepo,
        );
        y += 92.0;
    }

    if m_admin {
        let admin_r = RectF::new(scroll_area.x + pad, y, w, 28.0);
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
    }

    if m_clear_exit {
        let clr_r = RectF::new(scroll_area.x + pad, y, half, 28.0);
        let exit_r = RectF::new(scroll_area.x + pad + half + 8.0, y, half, 28.0);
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
    }

    if searching && !any_general && !any_appearance && !any_privacy && !any_storage && !m_about {
        c.draw_text(
            tr(&lang, "SettingsSearchEmpty"),
            RectF::new(scroll_area.x + pad, scroll_area.y + 42.0, w, 26.0),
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

    // Dedicated Win + V dual-track takeover card right at top of Hotkeys settings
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

    // Dim backdrop (catches clicks outside modal; respects 12px rounded corners on Centered/Cursor)
    if st.settings_mgr.settings.is_sidebar_mode() {
        c.fill_rect(bounds, Rgba::new(0, 0, 0, 140));
    } else {
        c.fill_rounded(bounds, 12.0, Rgba::new(0, 0, 0, 140));
    }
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
        ActiveOverlay::RenameCard => {
            let mw = (bounds.w - 36.0).clamp(260.0, 364.0);
            let mh = 166.0;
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
            let clear_w = (c.gfx.measure_text_width(clear_lbl, FontRole::Ui115Med) + 20.0).clamp(58.0, 88.0);
            let cancel_w = (c.gfx.measure_text_width(cancel_lbl, FontRole::Ui115Med) + 20.0).clamp(54.0, 78.0);
            let save_w = (c.gfx.measure_text_width(save_lbl, FontRole::Ui115Med) + 24.0).clamp(58.0, 86.0);

            let clear_r = RectF::new(mr.x + pad, by, clear_w, bh);
            let save_r = RectF::new(mr.x + mw - pad - save_w, by, save_w, bh);
            let cancel_r = RectF::new(save_r.x - 6.0 - cancel_w, by, cancel_w, bh);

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
            let mw = (bounds.w - 24.0).clamp(292.0, 620.0);
            let mh = (bounds.h - 28.0).clamp(320.0, 480.0);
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
        ActiveOverlay::None
        | ActiveOverlay::CenteredSettings
        | ActiveOverlay::CenteredHotkeys => {}
    }
}
