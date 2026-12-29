//! Cross-protocol in-canvas themed popup menus and dynamic macro `{{input:}}` modal
//! rendered cleanly atop `tiny-skia` surfaces on both X11 and Wayland.

use std::collections::HashMap;

use copybox_core::card_meta::analyze_card_meta;
use copybox_core::i18n::tr;
use copybox_core::macros::TemplateInputPrompt;
use copybox_core::models::{
    ClipboardItem, CustomTagItem, SnippetItem, ALL_CUSTOMIZABLE_CATEGORIES,
};
use copybox_core::sensitive::inspect_if_sensitive;
use copybox_core::text_transform::{
    convert_timestamp, looks_like_markdown_or_excel_table, text_contains_http_url,
    TextTransformKind,
};
use copybox_core::theme::Rgba;

use crate::gfx::{Canvas, FontRole, RectF, TextAlign};
use crate::icons::{draw_icon, IconKind};
use crate::state::AppState;
use crate::text_input::TextFieldState;
use crate::widgets::{RgbaAlphaExt, ThemeRuntime};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinuxMenuAction {
    CardCopy(i64),
    CardPastePlain(i64),
    CardEdit(i64),
    CardRename(i64),
    CardOpenUrl(i64),
    CardOpenFile(i64),
    CardRevealFile(i64),
    CardCopyFilePath(i64),
    CardFormatJson(i64),
    CardTransform(i64, TextTransformKind),
    CardPinScreen(i64),
    CardExtractOcr(i64),
    CardToggleMask(i64),
    CardToggleQueue(i64),
    CardTogglePin(i64),
    CardSaveToSnippets(i64),
    CardShowQrCode(i64),
    CardOpenAssignTag(i64),
    CardAssignTag(i64, String),
    CardClearTag(i64),
    OpenNewTag,
    CardDelete(i64),

    SnippetPaste(i64),
    SnippetCopy(i64),
    SnippetEdit(i64),
    SnippetPinScreen(i64),
    SnippetTogglePin(i64),
    SnippetMove(i64, isize),
    SnippetEnqueue(i64),
    SnippetShowQrCode(i64),
    SnippetDelete(i64),

    SelectCategory(String),
    ToggleDensity,
    ToggleMultiSelect,
    ToggleExternalBatch,
    ToggleScratchpad,
    TogglePause,
    ToggleManualDnd,
    OpenLanSync,
    OpenManageCategories,
    OpenManageToolbar,
    ExitMinimalMode,
    OpenSettings,
}

#[derive(Debug, Clone)]
pub enum LinuxMenuEntry {
    Item {
        label: String,
        icon: IconKind,
        action: LinuxMenuAction,
        checked: bool,
        danger: bool,
    },
    Separator,
}

pub enum MenuClick {
    Triggered(LinuxMenuAction),
    InsideMenu,
    Outside,
}

pub enum MenuKeyOutcome {
    Consumed,
    Confirmed(LinuxMenuAction),
    Dismissed,
}

#[derive(Debug, Clone)]
pub struct LinuxPopupMenu {
    pub title: String,
    pub anchor_dip: (f32, f32),
    pub entries: Vec<LinuxMenuEntry>,
    pub selected_idx: Option<usize>,
    pub panel_rect: RectF,
    item_rects: Vec<(usize, RectF)>,
    scroll_y: f32,
    max_scroll: f32,
    scroll_to_selected: bool,
}

impl LinuxPopupMenu {
    pub fn new(title: impl Into<String>, anchor_dip: (f32, f32), entries: Vec<LinuxMenuEntry>) -> Self {
        Self {
            title: title.into(),
            anchor_dip,
            entries,
            selected_idx: None,
            panel_rect: RectF::default(),
            item_rects: Vec::new(),
            scroll_y: 0.0,
            max_scroll: 0.0,
            scroll_to_selected: false,
        }
    }

    pub fn on_mouse_move(&mut self, dip_x: f32, dip_y: f32) -> bool {
        let next = self
            .item_rects
            .iter()
            .find(|(_, r)| r.contains(dip_x, dip_y))
            .map(|(idx, _)| *idx);
        if next != self.selected_idx {
            self.selected_idx = next;
            return true;
        }
        false
    }

    pub fn on_mouse_wheel(&mut self, delta_lines: f32) {
        if self.max_scroll > 0.5 {
            self.scroll_y = (self.scroll_y - delta_lines * 36.0).clamp(0.0, self.max_scroll);
        }
    }

    pub fn render(
        &mut self,
        c: &Canvas<'_>,
        th: &ThemeRuntime,
        win_w: f32,
        win_h: f32,
        hover: Option<(f32, f32)>,
    ) {
        let row_h = 28.0f32;
        let sep_h = 9.0f32;
        let header_h = if self.title.trim().is_empty() { 0.0 } else { 24.0 };
        let pad_v = 6.0f32;

        let mut max_lbl_w = c.gfx.measure_text_width(&self.title, FontRole::Ui10) + 28.0;
        let mut content_h = 0.0f32;
        let mut selected_offset_y: Option<(f32, f32)> = None;
        for (idx, entry) in self.entries.iter().enumerate() {
            match entry {
                LinuxMenuEntry::Item { label, .. } => {
                    let lw = c.gfx.measure_text_width(label, FontRole::Ui115) + 56.0;
                    if lw > max_lbl_w {
                        max_lbl_w = lw;
                    }
                    if self.selected_idx == Some(idx) {
                        selected_offset_y = Some((content_h, content_h + row_h));
                    }
                    content_h += row_h;
                }
                LinuxMenuEntry::Separator => content_h += sep_h,
            }
        }
        let total_h = pad_v * 2.0 + header_h + content_h;
        let max_allowed_h = (win_h - 16.0).max(160.0);
        let panel_w = max_lbl_w.clamp(192.0, (win_w - 16.0).clamp(192.0, 290.0));
        let panel_h = total_h.min(max_allowed_h);
        let vis_h = (panel_h - pad_v * 2.0 - header_h).max(row_h);
        self.max_scroll = (content_h - vis_h).max(0.0);
        if self.scroll_to_selected {
            self.scroll_to_selected = false;
            if let Some((sy0, sy1)) = selected_offset_y {
                if sy0 < self.scroll_y {
                    self.scroll_y = sy0;
                } else if sy1 > self.scroll_y + vis_h {
                    self.scroll_y = sy1 - vis_h;
                }
            }
        }
        self.scroll_y = self.scroll_y.clamp(0.0, self.max_scroll);

        let px = if self.anchor_dip.0 + panel_w > win_w - 6.0 {
            (self.anchor_dip.0 - panel_w).max(6.0)
        } else {
            self.anchor_dip.0.max(6.0)
        };
        let py = if self.anchor_dip.1 + panel_h > win_h - 6.0 {
            (win_h - 6.0 - panel_h).max(6.0)
        } else {
            self.anchor_dip.1.max(6.0)
        };
        self.panel_rect = RectF::new(px, py, panel_w, panel_h);

        // Soft backdrop scrim (subtle) + shadow + opaque rounded panel
        let sh = self.panel_rect.inset(-3.0);
        c.fill_rounded(RectF::new(sh.x, sh.y + 2.0, sh.w, sh.h), 12.0, Rgba::new(0, 0, 0, 72));
        let bg = if th.spec.is_light {
            Rgba::new(252, 253, 255, 252)
        } else {
            Rgba::new(28, 31, 38, 252)
        };
        c.fill_rounded(self.panel_rect, 10.0, bg);
        c.stroke_rounded(self.panel_rect.inset(0.5), 10.0, 1.0, th.border.with_alpha_override(190));

        if header_h > 0.0 {
            let hy = py + pad_v;
            c.draw_text(
                &self.title,
                RectF::new(px + 12.0, hy, panel_w - 24.0, header_h - 2.0),
                FontRole::Ui10,
                th.text_secondary,
                TextAlign::Left,
                true,
            );
            c.draw_line(
                px + 8.0,
                hy + header_h - 1.0,
                px + panel_w - 8.0,
                hy + header_h - 1.0,
                1.0,
                th.border.with_alpha_override(95),
            );
        }

        let list_y0 = py + pad_v + header_h;
        let list_clip = RectF::new(px + 2.0, list_y0, (panel_w - 4.0).max(10.0), vis_h);
        c.push_clip(list_clip);

        let right_pad = if self.max_scroll > 0.5 { 8.0 } else { 0.0 };
        let mut cy = list_y0 - self.scroll_y;
        self.item_rects.clear();
        for (idx, entry) in self.entries.iter().enumerate() {
            match entry {
                LinuxMenuEntry::Separator => {
                    let sy = cy + sep_h * 0.5;
                    if sy >= list_y0 - 2.0 && sy <= list_y0 + vis_h + 2.0 {
                        c.draw_line(
                            px + 10.0,
                            sy,
                            px + panel_w - 10.0 - right_pad,
                            sy,
                            1.0,
                            th.border.with_alpha_override(95),
                        );
                    }
                    cy += sep_h;
                }
                LinuxMenuEntry::Item {
                    label,
                    icon,
                    checked,
                    danger,
                    ..
                } => {
                    let r = RectF::new(
                        px + 5.0,
                        cy + 1.0,
                        (panel_w - 10.0 - right_pad).max(40.0),
                        row_h - 2.0,
                    );
                    if r.y + r.h >= list_y0 && r.y <= list_y0 + vis_h {
                        let vy0 = r.y.max(list_y0);
                        let vy1 = (r.y + r.h).min(list_y0 + vis_h);
                        let hit_r = RectF::new(r.x, vy0, r.w, (vy1 - vy0).max(0.0));
                        let hovered = hover.is_some_and(|(hx, hy)| hit_r.contains(hx, hy));
                        let selected = self.selected_idx == Some(idx);
                        if hovered || selected {
                            let hbg = if *danger {
                                th.danger.with_alpha_override(40)
                            } else {
                                th.accent_soft.with_alpha_override(if th.spec.is_light { 165 } else { 190 })
                            };
                            c.fill_rounded(r, 6.0, hbg);
                        }
                        let fg = if *danger {
                            th.danger
                        } else if hovered || selected {
                            th.text_primary
                        } else {
                            th.text_primary.with_alpha_override(235)
                        };
                        let icon_col = if *danger {
                            th.danger
                        } else if *checked {
                            th.accent
                        } else {
                            th.text_secondary
                        };
                        draw_icon(
                            c,
                            *icon,
                            RectF::new(r.x + 8.0, r.y + (r.h - 14.0) * 0.5, 14.0, 14.0),
                            icon_col,
                        );
                        let text_r = RectF::new(
                            r.x + 28.0,
                            r.y,
                            (r.w - if *checked { 50.0 } else { 36.0 }).max(40.0),
                            r.h,
                        );
                        c.draw_text(label, text_r, FontRole::Ui115, fg, TextAlign::Left, true);
                        if *checked {
                            draw_icon(
                                c,
                                IconKind::Check,
                                RectF::new(r.x + r.w - 20.0, r.y + (r.h - 13.0) * 0.5, 13.0, 13.0),
                                th.accent,
                            );
                        }
                        if hit_r.h > 2.0 {
                            self.item_rects.push((idx, hit_r));
                        }
                    }
                    cy += row_h;
                }
            }
        }
        c.pop_clip();

        if self.max_scroll > 0.5 {
            let thumb_h = ((vis_h / content_h) * vis_h).clamp(18.0, vis_h);
            let travel = (vis_h - thumb_h).max(1.0);
            let thumb_y = list_y0 + (self.scroll_y / self.max_scroll) * travel;
            c.fill_rounded(
                RectF::new(px + panel_w - 6.0, thumb_y, 3.0, thumb_h),
                1.5,
                th.text_secondary.with_alpha_override(115),
            );
        }
    }

    pub fn hit_test(&self, dip_x: f32, dip_y: f32) -> MenuClick {
        if !self.panel_rect.contains(dip_x, dip_y) {
            return MenuClick::Outside;
        }
        for &(idx, r) in &self.item_rects {
            if r.contains(dip_x, dip_y) {
                if let Some(LinuxMenuEntry::Item { action, .. }) = self.entries.get(idx) {
                    return MenuClick::Triggered(action.clone());
                }
            }
        }
        MenuClick::InsideMenu
    }

    pub fn on_key_down(&mut self, vk: u32) -> MenuKeyOutcome {
        let valid_indices: Vec<usize> = self
            .entries
            .iter()
            .enumerate()
            .filter_map(|(i, e)| matches!(e, LinuxMenuEntry::Item { .. }).then_some(i))
            .collect();
        match vk {
            0x1B => MenuKeyOutcome::Dismissed,
            0x26 => {
                if let Some(pos) = self
                    .selected_idx
                    .and_then(|s| valid_indices.iter().position(|&i| i == s))
                {
                    let prev = if pos == 0 {
                        valid_indices.len().saturating_sub(1)
                    } else {
                        pos - 1
                    };
                    self.selected_idx = valid_indices.get(prev).copied();
                } else {
                    self.selected_idx = valid_indices.last().copied();
                }
                self.scroll_to_selected = true;
                MenuKeyOutcome::Consumed
            }
            0x28 => {
                if let Some(pos) = self
                    .selected_idx
                    .and_then(|s| valid_indices.iter().position(|&i| i == s))
                {
                    let next = (pos + 1) % valid_indices.len().max(1);
                    self.selected_idx = valid_indices.get(next).copied();
                } else {
                    self.selected_idx = valid_indices.first().copied();
                }
                self.scroll_to_selected = true;
                MenuKeyOutcome::Consumed
            }
            0x0D => {
                if let Some(idx) = self.selected_idx {
                    if let Some(LinuxMenuEntry::Item { action, .. }) = self.entries.get(idx) {
                        return MenuKeyOutcome::Confirmed(action.clone());
                    }
                }
                MenuKeyOutcome::Dismissed
            }
            _ => MenuKeyOutcome::Consumed,
        }
    }
}

fn push_item(
    out: &mut Vec<LinuxMenuEntry>,
    label: impl Into<String>,
    icon: IconKind,
    action: LinuxMenuAction,
    checked: bool,
    danger: bool,
) {
    out.push(LinuxMenuEntry::Item {
        label: label.into(),
        icon,
        action,
        checked,
        danger,
    });
}

pub fn build_card_context_menu(
    item: &ClipboardItem,
    anchor: (f32, f32),
    in_queue: bool,
    auto_mask: bool,
    revealed: bool,
    lang: &str,
) -> LinuxPopupMenu {
    let is_en = lang.to_ascii_lowercase().starts_with("en");
    let id = item.id;
    let is_text_like = !item.is_image() && !item.is_file();
    let meta = analyze_card_meta(&item.content, item.is_image(), item.is_file());
    let mut e = Vec::with_capacity(20);

    push_item(&mut e, tr(lang, "MenuCopy"), IconKind::Copy, LinuxMenuAction::CardCopy(id), false, false);
    if is_text_like {
        push_item(
            &mut e,
            if is_en { "Paste Plain Text" } else { "纯文本粘贴" },
            IconKind::Clipboard,
            LinuxMenuAction::CardPastePlain(id),
            false,
            false,
        );
        push_item(
            &mut e,
            if is_en { "Edit Content" } else { "编辑内容" },
            IconKind::Edit,
            LinuxMenuAction::CardEdit(id),
            false,
            false,
        );
    }
    push_item(
        &mut e,
        if is_en { "Rename / Note" } else { "重命名 / 备注" },
        IconKind::Note,
        LinuxMenuAction::CardRename(id),
        false,
        false,
    );

    if item.is_link() || (is_text_like && text_contains_http_url(&item.content)) {
        push_item(
            &mut e,
            tr(lang, "MenuOpenUrl"),
            IconKind::Link,
            LinuxMenuAction::CardOpenUrl(id),
            false,
            false,
        );
    }
    if item.is_file() {
        e.push(LinuxMenuEntry::Separator);
        push_item(
            &mut e,
            tr(lang, "MenuOpenFile"),
            IconKind::FileDoc,
            LinuxMenuAction::CardOpenFile(id),
            false,
            false,
        );
        push_item(
            &mut e,
            if is_en { "Reveal in File Manager" } else { "在文件管理器中显示" },
            IconKind::FolderOpen,
            LinuxMenuAction::CardRevealFile(id),
            false,
            false,
        );
        push_item(
            &mut e,
            tr(lang, "MenuCopyFilePath"),
            IconKind::Copy,
            LinuxMenuAction::CardCopyFilePath(id),
            false,
            false,
        );
    }

    // Dynamic smart text transform entries (matching Windows context_menu.rs)
    if is_text_like {
        let mut transforms: Vec<(String, TextTransformKind)> = Vec::new();
        if text_contains_http_url(&item.content) {
            transforms.push((
                if is_en { "Clean URL Tracking" } else { "清洗链接追踪参数" }.to_string(),
                TextTransformKind::CleanUrlTracking,
            ));
        }
        if item.content.contains('\n') {
            transforms.push((
                if is_en { "Merge PDF Lines" } else { "合并 PDF 断行" }.to_string(),
                TextTransformKind::MergePdfLines,
            ));
            transforms.push((
                if is_en { "Deduplicate Lines" } else { "按行去重" }.to_string(),
                TextTransformKind::DedupLines,
            ));
            transforms.push((
                if is_en { "Sort Lines" } else { "按行排序" }.to_string(),
                TextTransformKind::SortLines,
            ));
        }
        if convert_timestamp(&item.content).is_some() {
            transforms.push((
                if is_en { "Convert Timestamp" } else { "时间戳 / 日期互转" }.to_string(),
                TextTransformKind::ConvertTimestamp,
            ));
        }
        if looks_like_markdown_or_excel_table(&item.content) {
            transforms.push((
                if is_en { "MD <-> Excel Table" } else { "Markdown ↔ Excel 表格" }.to_string(),
                TextTransformKind::MarkdownExcelTable,
            ));
        }
        if meta.color_swatch.is_some() {
            transforms.push(("HEX".to_string(), TextTransformKind::ColorToHex));
            transforms.push(("RGB".to_string(), TextTransformKind::ColorToRgb));
            transforms.push(("HSL".to_string(), TextTransformKind::ColorToHsl));
        }
        if item.content.len() <= 8192 {
            transforms.push((
                if is_en { "URL Encode / Decode" } else { "URL 编解码" }.to_string(),
                TextTransformKind::UrlEncodeDecode,
            ));
            transforms.push((
                if is_en { "Base64 Encode / Decode" } else { "Base64 编解码" }.to_string(),
                TextTransformKind::Base64EncodeDecode,
            ));
        }

        if meta.is_json || item.is_code() || !transforms.is_empty() {
            e.push(LinuxMenuEntry::Separator);
            if meta.is_json || item.is_code() {
                push_item(
                    &mut e,
                    tr(lang, "MenuFormatJson"),
                    IconKind::Code,
                    LinuxMenuAction::CardFormatJson(id),
                    false,
                    false,
                );
            }
            for (lbl, kind) in transforms.into_iter().take(5) {
                push_item(
                    &mut e,
                    lbl,
                    IconKind::Sparkles,
                    LinuxMenuAction::CardTransform(id, kind),
                    false,
                    false,
                );
            }
        }
    }

    e.push(LinuxMenuEntry::Separator);
    if !item.is_file() {
        push_item(
            &mut e,
            tr(lang, "MenuPinScreen"),
            IconKind::PinScreen,
            LinuxMenuAction::CardPinScreen(id),
            false,
            false,
        );
    }
    if item.is_image() {
        push_item(
            &mut e,
            if is_en { "Extract Text (OCR)" } else { "离线识别文字 (OCR)" },
            IconKind::Ocr,
            LinuxMenuAction::CardExtractOcr(id),
            false,
            false,
        );
    }
    if auto_mask && is_text_like && inspect_if_sensitive(&item.content).is_some() {
        push_item(
            &mut e,
            if revealed {
                if is_en { "Hide Sensitive Text" } else { "重新遮罩敏感信息" }
            } else if is_en {
                "Reveal Sensitive Text"
            } else {
                "显示敏感内容"
            },
            IconKind::Eye,
            LinuxMenuAction::CardToggleMask(id),
            revealed,
            false,
        );
    }
    push_item(
        &mut e,
        if in_queue {
            if is_en { "Remove from Queue" } else { "移出粘贴队列" }
        } else if is_en {
            "Add to Paste Queue"
        } else {
            "加入粘贴队列"
        },
        IconKind::LayersPlus,
        LinuxMenuAction::CardToggleQueue(id),
        in_queue,
        false,
    );
    push_item(
        &mut e,
        if item.is_pinned {
            tr(lang, "MenuUnpin")
        } else {
            tr(lang, "MenuPin")
        },
        IconKind::Pin,
        LinuxMenuAction::CardTogglePin(id),
        item.is_pinned,
        false,
    );
    if is_text_like {
        push_item(
            &mut e,
            if is_en { "Save to Snippets" } else { "存为常用短语" },
            IconKind::Star,
            LinuxMenuAction::CardSaveToSnippets(id),
            false,
            false,
        );
        push_item(
            &mut e,
            if is_en { "Show QR Code" } else { "生成二维码" },
            IconKind::QrCode,
            LinuxMenuAction::CardShowQrCode(id),
            false,
            false,
        );
    }
    push_item(
        &mut e,
        if is_en { "Assign Tag…" } else { "指派标签…" },
        IconKind::Tag,
        LinuxMenuAction::CardOpenAssignTag(id),
        !item.custom_tag.trim().is_empty(),
        false,
    );

    e.push(LinuxMenuEntry::Separator);
    push_item(
        &mut e,
        tr(lang, "MenuDelete"),
        IconKind::Trash,
        LinuxMenuAction::CardDelete(id),
        false,
        true,
    );

    let title = if item.is_image() {
        if is_en { "Image Card" } else { "图片卡片" }
    } else if item.is_file() {
        if is_en { "File Card" } else { "文件卡片" }
    } else if item.is_code() {
        if is_en { "Code Card" } else { "代码卡片" }
    } else if item.is_link() {
        if is_en { "Link Card" } else { "链接卡片" }
    } else if is_en {
        "Clipboard Card"
    } else {
        "剪贴板操作"
    };
    LinuxPopupMenu::new(title, anchor, e)
}

pub fn build_assign_tag_menu(
    item_id: i64,
    current_tag: &str,
    custom_tags: &[CustomTagItem],
    anchor: (f32, f32),
    lang: &str,
) -> LinuxPopupMenu {
    let is_en = lang.to_ascii_lowercase().starts_with("en");
    let mut e = Vec::new();
    for tag in custom_tags {
        let lbl = if tag.tag_icon.trim().is_empty() {
            tag.tag_name.clone()
        } else {
            format!("{} {}", tag.tag_icon.trim(), tag.tag_name)
        };
        let checked = current_tag.eq_ignore_ascii_case(&tag.tag_name);
        push_item(
            &mut e,
            lbl,
            IconKind::Tag,
            LinuxMenuAction::CardAssignTag(item_id, tag.tag_name.clone()),
            checked,
            false,
        );
    }
    if !custom_tags.is_empty() {
        e.push(LinuxMenuEntry::Separator);
    }
    if !current_tag.trim().is_empty() {
        push_item(
            &mut e,
            if is_en { "Clear Tag" } else { "清除标签" },
            IconKind::Broom,
            LinuxMenuAction::CardClearTag(item_id),
            false,
            false,
        );
    }
    push_item(
        &mut e,
        if is_en { "New Tag…" } else { "新建标签…" },
        IconKind::Plus,
        LinuxMenuAction::OpenNewTag,
        false,
        false,
    );
    LinuxPopupMenu::new(if is_en { "Assign Tag" } else { "指派标签" }, anchor, e)
}

pub fn build_snippet_context_menu(
    snip: &SnippetItem,
    anchor: (f32, f32),
    lang: &str,
) -> LinuxPopupMenu {
    let is_en = lang.to_ascii_lowercase().starts_with("en");
    let id = snip.id;
    let mut e = Vec::new();
    push_item(&mut e, if is_en { "Paste" } else { "粘贴" }, IconKind::Clipboard, LinuxMenuAction::SnippetPaste(id), false, false);
    push_item(&mut e, tr(lang, "MenuCopy"), IconKind::Copy, LinuxMenuAction::SnippetCopy(id), false, false);
    push_item(&mut e, if is_en { "Edit" } else { "编辑" }, IconKind::Edit, LinuxMenuAction::SnippetEdit(id), false, false);
    if !snip.is_file() {
        push_item(&mut e, tr(lang, "MenuPinScreen"), IconKind::PinScreen, LinuxMenuAction::SnippetPinScreen(id), false, false);
    }
    push_item(
        &mut e,
        if snip.is_pinned { tr(lang, "MenuUnpin") } else { tr(lang, "MenuPin") },
        IconKind::Pin,
        LinuxMenuAction::SnippetTogglePin(id),
        snip.is_pinned,
        false,
    );
    e.push(LinuxMenuEntry::Separator);
    push_item(&mut e, if is_en { "Move Up" } else { "上移" }, IconKind::ArrowUp, LinuxMenuAction::SnippetMove(id, -1), false, false);
    push_item(&mut e, if is_en { "Move Down" } else { "下移" }, IconKind::ArrowDown, LinuxMenuAction::SnippetMove(id, 1), false, false);
    push_item(&mut e, if is_en { "Add to Queue" } else { "加入粘贴队列" }, IconKind::LayersPlus, LinuxMenuAction::SnippetEnqueue(id), false, false);
    push_item(&mut e, if is_en { "Show QR Code" } else { "生成二维码" }, IconKind::QrCode, LinuxMenuAction::SnippetShowQrCode(id), false, false);
    e.push(LinuxMenuEntry::Separator);
    push_item(&mut e, tr(lang, "MenuDelete"), IconKind::Trash, LinuxMenuAction::SnippetDelete(id), false, true);
    LinuxPopupMenu::new(if is_en { "Snippet" } else { "常用短语" }, anchor, e)
}

pub fn build_minimal_tag_menu(st: &AppState, anchor: (f32, f32)) -> LinuxPopupMenu {
    let lang = st.lang();
    let is_en = lang.to_ascii_lowercase().starts_with("en");
    let mut e = Vec::new();
    let s = &st.settings_mgr.settings;
    push_item(
        &mut e,
        s.resolve_category_label(lang, "all")
            .unwrap_or_else(|| if is_en { "All".to_string() } else { "全部".to_string() }),
        IconKind::Grid,
        LinuxMenuAction::SelectCategory("all".to_string()),
        st.active_category == "all",
        false,
    );
    for &cid in ALL_CUSTOMIZABLE_CATEGORIES {
        let lbl = s
            .resolve_category_label(lang, cid)
            .unwrap_or_else(|| cid.to_string());
        push_item(
            &mut e,
            lbl,
            IconKind::Clipboard,
            LinuxMenuAction::SelectCategory(cid.to_string()),
            st.active_category == cid,
            false,
        );
    }
    for cc in &s.custom_categories {
        let key = cc.category_key();
        push_item(
            &mut e,
            cc.name.clone(),
            IconKind::Sparkles,
            LinuxMenuAction::SelectCategory(key.clone()),
            st.active_category == key,
            false,
        );
    }
    if !st.custom_tags.is_empty() {
        e.push(LinuxMenuEntry::Separator);
        for t in &st.custom_tags {
            let key = format!("tag:{}", t.tag_name);
            push_item(
                &mut e,
                t.tag_name.clone(),
                IconKind::Tag,
                LinuxMenuAction::SelectCategory(key.clone()),
                st.active_category == key,
                false,
            );
        }
    }
    LinuxPopupMenu::new(if is_en { "Filter" } else { "分类与标签" }, anchor, e)
}

pub fn build_minimal_tools_menu(st: &AppState, anchor: (f32, f32)) -> LinuxPopupMenu {
    let lang = st.lang();
    let is_en = lang.to_ascii_lowercase().starts_with("en");
    let mut e = Vec::new();
    push_item(&mut e, if is_en { "Cycle Density" } else { "切换卡片密度" }, IconKind::DensityCompact, LinuxMenuAction::ToggleDensity, false, false);
    push_item(&mut e, if is_en { "Multi-Select" } else { "多选模式" }, IconKind::CheckSquare, LinuxMenuAction::ToggleMultiSelect, st.multi_select_mode, false);
    push_item(&mut e, if is_en { "External Batch" } else { "连续采集" }, IconKind::LayersPlus, LinuxMenuAction::ToggleExternalBatch, st.external_batch_active, false);
    push_item(&mut e, if is_en { "Scratchpad" } else { "草稿本" }, IconKind::Note, LinuxMenuAction::ToggleScratchpad, st.scratchpad_expanded, false);
    e.push(LinuxMenuEntry::Separator);
    let paused = st.clip_guard.is_paused.load(std::sync::atomic::Ordering::Relaxed);
    push_item(&mut e, if is_en { "Pause Monitor" } else { "暂停监听" }, IconKind::Pause, LinuxMenuAction::TogglePause, paused, false);
    push_item(&mut e, if is_en { "Manual DND" } else { "手动免打扰" }, IconKind::BellOff, LinuxMenuAction::ToggleManualDnd, st.settings_mgr.settings.is_manual_dnd_mode, false);
    push_item(&mut e, if is_en { "LAN Sync" } else { "局域网互传" }, IconKind::Phone, LinuxMenuAction::OpenLanSync, false, false);
    e.push(LinuxMenuEntry::Separator);
    push_item(&mut e, if is_en { "Manage Categories" } else { "自定义分类" }, IconKind::Tag, LinuxMenuAction::OpenManageCategories, false, false);
    push_item(&mut e, if is_en { "Manage Toolbar" } else { "自定义工具栏" }, IconKind::Grid, LinuxMenuAction::OpenManageToolbar, false, false);
    push_item(&mut e, if is_en { "Exit Minimal Mode" } else { "返回常规模式" }, IconKind::ExpandView, LinuxMenuAction::ExitMinimalMode, false, false);
    push_item(&mut e, if is_en { "Settings" } else { "打开设置" }, IconKind::Settings, LinuxMenuAction::OpenSettings, false, false);
    LinuxPopupMenu::new(if is_en { "Quick Tools" } else { "快捷工具" }, anchor, e)
}

#[derive(Debug)]
pub struct TemplateInputModal {
    pub snippet_id: i64,
    pub paste_after: bool,
    pub raw_template: String,
    pub prompts: Vec<TemplateInputPrompt>,
    pub fields: Vec<TextFieldState>,
    pub focused_idx: usize,
    scroll_offset: usize,
    field_rects: Vec<(usize, RectF)>,
    ok_rect: RectF,
    cancel_rect: RectF,
}

pub enum ModalEventOutcome {
    Consumed,
    Confirmed(HashMap<String, String>),
    Cancelled,
}

impl TemplateInputModal {
    pub fn new(
        snippet_id: i64,
        paste_after: bool,
        raw_template: String,
        prompts: Vec<TemplateInputPrompt>,
    ) -> Self {
        let fields = prompts
            .iter()
            .map(|p| TextFieldState::new(&p.default_value))
            .collect();
        Self {
            snippet_id,
            paste_after,
            raw_template,
            prompts,
            fields,
            focused_idx: 0,
            scroll_offset: 0,
            field_rects: Vec::new(),
            ok_rect: RectF::default(),
            cancel_rect: RectF::default(),
        }
    }

    fn ensure_focus_visible(&mut self) {
        const MAX_VISIBLE: usize = 6;
        if self.prompts.len() <= MAX_VISIBLE {
            self.scroll_offset = 0;
            return;
        }
        if self.focused_idx < self.scroll_offset {
            self.scroll_offset = self.focused_idx;
        } else if self.focused_idx >= self.scroll_offset + MAX_VISIBLE {
            self.scroll_offset = self.focused_idx + 1 - MAX_VISIBLE;
        }
        let max_off = self.prompts.len().saturating_sub(MAX_VISIBLE);
        self.scroll_offset = self.scroll_offset.min(max_off);
    }

    pub fn values_map(&self) -> HashMap<String, String> {
        let mut map = HashMap::with_capacity(self.prompts.len());
        for (p, f) in self.prompts.iter().zip(self.fields.iter()) {
            map.insert(p.key.clone(), f.text.clone());
        }
        map
    }

    pub fn render(
        &mut self,
        c: &Canvas<'_>,
        th: &ThemeRuntime,
        lang: &str,
        win_w: f32,
        win_h: f32,
        hover: Option<(f32, f32)>,
    ) {
        let is_en = lang.to_ascii_lowercase().starts_with("en");
        c.fill_rect(RectF::new(0.0, 0.0, win_w, win_h), Rgba::new(0, 0, 0, 128));

        let visible = self.prompts.len().min(6);
        let cw = (win_w - 32.0).clamp(260.0, 380.0);
        let ch = (96.0 + visible as f32 * 56.0).min((win_h - 24.0).max(160.0));
        let cx = (win_w - cw) * 0.5;
        let cy = (win_h - ch) * 0.5;
        let panel = RectF::new(cx, cy, cw, ch);

        let bg = if th.spec.is_light {
            Rgba::new(252, 253, 255, 255)
        } else {
            Rgba::new(28, 31, 38, 255)
        };
        c.fill_rounded(panel, 12.0, bg);
        c.stroke_rounded(panel.inset(0.5), 12.0, 1.0, th.border.with_alpha_override(200));

        let title = if self.prompts.len() > visible {
            if is_en {
                format!("Fill Template Parameters ({}/{})", self.focused_idx + 1, self.prompts.len())
            } else {
                format!("填写模板参数 ({}/{})", self.focused_idx + 1, self.prompts.len())
            }
        } else if is_en {
            "Fill Template Parameters".to_string()
        } else {
            "填写模板参数".to_string()
        };
        c.draw_text(
            &title,
            RectF::new(cx + 16.0, cy + 12.0, cw - 32.0, 22.0),
            FontRole::Title13Semi,
            th.text_primary,
            TextAlign::Left,
            true,
        );

        self.ensure_focus_visible();
        self.field_rects.clear();
        let mut fy = cy + 44.0;
        for (i, p) in self
            .prompts
            .iter()
            .enumerate()
            .skip(self.scroll_offset)
            .take(visible)
        {
            c.draw_text(
                &p.label,
                RectF::new(cx + 16.0, fy, cw - 32.0, 18.0),
                FontRole::Ui105,
                th.text_secondary,
                TextAlign::Left,
                true,
            );
            let fr = RectF::new(cx + 16.0, fy + 20.0, cw - 32.0, 28.0);
            let is_focused = i == self.focused_idx;
            let f_ref = &self.fields[i];
            c.fill_rounded(fr, 6.0, th.input_bg);
            c.stroke_rounded(
                fr.inset(0.5),
                6.0,
                if is_focused { 1.4 } else { 1.0 },
                if is_focused { th.accent } else { th.border },
            );
            let inner = RectF::new(fr.x + 8.0, fr.y, (fr.w - 16.0).max(20.0), fr.h);
            let txt = if f_ref.text.is_empty() {
                p.default_value.as_str()
            } else {
                f_ref.text.as_str()
            };
            let fg = if f_ref.text.is_empty() {
                th.text_secondary
            } else {
                th.text_primary
            };
            c.draw_text(txt, inner, FontRole::Ui115, fg, TextAlign::Left, true);
            if is_focused {
                let prefix_len = f_ref.text.chars().take(f_ref.cursor).map(char::len_utf8).sum::<usize>();
                let prefix = &f_ref.text[..prefix_len.min(f_ref.text.len())];
                let caret_dx = c.gfx.measure_text_width(prefix, FontRole::Ui115);
                let caret_x = (inner.x + caret_dx).clamp(inner.x, inner.x + inner.w - 1.0);
                c.draw_line(
                    caret_x,
                    fr.y + 6.0,
                    caret_x,
                    fr.y + fr.h - 6.0,
                    1.3,
                    th.accent,
                );
            }
            self.field_rects.push((i, fr));
            fy += 56.0;
        }

        let btn_y = cy + ch - 40.0;
        let ok_w = 88.0;
        let cancel_w = 72.0;
        self.ok_rect = RectF::new(cx + cw - 16.0 - ok_w, btn_y, ok_w, 28.0);
        self.cancel_rect = RectF::new(self.ok_rect.x - 8.0 - cancel_w, btn_y, cancel_w, 28.0);

        let draw_btn = |r: RectF, lbl: &str, primary: bool| {
            let hv = hover.is_some_and(|(hx, hy)| r.contains(hx, hy));
            let fill = if primary {
                th.accent.with_alpha_override(if hv { 255 } else { 230 })
            } else if hv {
                th.card_hover
            } else {
                th.input_bg
            };
            let fg = if primary {
                Rgba::new(255, 255, 255, 255)
            } else {
                th.text_primary
            };
            c.fill_rounded(r, 6.0, fill);
            if !primary {
                c.stroke_rounded(r.inset(0.5), 6.0, 1.0, th.border);
            }
            c.draw_text(lbl, r, FontRole::Ui115Med, fg, TextAlign::Center, true);
        };
        draw_btn(self.cancel_rect, if is_en { "Cancel" } else { "取消" }, false);
        draw_btn(self.ok_rect, if is_en { "Insert" } else { "确定插入" }, true);
    }

    pub fn on_mouse_down(&mut self, dip_x: f32, dip_y: f32) -> ModalEventOutcome {
        if self.ok_rect.contains(dip_x, dip_y) {
            return ModalEventOutcome::Confirmed(self.values_map());
        }
        if self.cancel_rect.contains(dip_x, dip_y) {
            return ModalEventOutcome::Cancelled;
        }
        for &(i, r) in &self.field_rects {
            if r.contains(dip_x, dip_y) {
                self.focused_idx = i;
                return ModalEventOutcome::Consumed;
            }
        }
        ModalEventOutcome::Consumed
    }

    pub fn on_key_down(
        &mut self,
        vk: u32,
        ctrl: bool,
        shift: bool,
        typed_char: Option<char>,
        clipboard_text: Option<String>,
    ) -> ModalEventOutcome {
        match vk {
            0x1B => return ModalEventOutcome::Cancelled,
            0x0D => return ModalEventOutcome::Confirmed(self.values_map()),
            0x09 => {
                if !self.fields.is_empty() {
                    if shift {
                        self.focused_idx = if self.focused_idx == 0 {
                            self.fields.len() - 1
                        } else {
                            self.focused_idx - 1
                        };
                    } else {
                        self.focused_idx = (self.focused_idx + 1) % self.fields.len();
                    }
                    self.ensure_focus_visible();
                }
                return ModalEventOutcome::Consumed;
            }
            _ => {}
        }
        if let Some(tf) = self.fields.get_mut(self.focused_idx) {
            if ctrl && vk == b'A' as u32 {
                tf.select_all();
            } else if ctrl && vk == b'V' as u32 {
                if let Some(txt) = clipboard_text {
                    tf.insert_str(&txt.replace(['\r', '\n'], " "));
                }
            } else {
                match vk {
                    0x08 => {
                        tf.backspace();
                    }
                    0x2E => {
                        tf.delete();
                    }
                    0x25 => tf.move_left_ext(shift),
                    0x27 => tf.move_right_ext(shift),
                    0x24 => tf.move_home_ext(shift),
                    0x23 => tf.move_end_ext(shift),
                    _ => {
                        if !ctrl {
                            if let Some(ch) = typed_char.filter(|c| !c.is_control()) {
                                tf.insert_char(ch);
                            }
                        }
                    }
                }
            }
        }
        ModalEventOutcome::Consumed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_context_menu_adapts_by_content_type() {
        let mut url_item = ClipboardItem::default();
        url_item.id = 1;
        url_item.item_type = "Link".to_string();
        url_item.content = "https://example.com?utm_source=test".to_string();
        let m = build_card_context_menu(&url_item, (10.0, 10.0), false, true, false, "zh-CN");
        assert!(m.entries.iter().any(|e| matches!(
            e,
            LinuxMenuEntry::Item { action: LinuxMenuAction::CardOpenUrl(1), .. }
        )));
        assert!(m.entries.iter().any(|e| matches!(
            e,
            LinuxMenuEntry::Item { action: LinuxMenuAction::CardTransform(1, TextTransformKind::CleanUrlTracking), .. }
        )));
        assert!(m.entries.iter().any(|e| matches!(
            e,
            LinuxMenuEntry::Item { action: LinuxMenuAction::CardPinScreen(1), .. }
        )));

        let mut file_item = ClipboardItem::default();
        file_item.id = 2;
        file_item.item_type = "File".to_string();
        file_item.content = "/tmp/demo.txt".to_string();
        let fm = build_card_context_menu(&file_item, (10.0, 10.0), false, true, false, "zh-CN");
        assert!(!fm.entries.iter().any(|e| matches!(
            e,
            LinuxMenuEntry::Item { action: LinuxMenuAction::CardPinScreen(2), .. }
        )));
        assert!(fm.entries.iter().any(|e| matches!(
            e,
            LinuxMenuEntry::Item { action: LinuxMenuAction::CardRevealFile(2), .. }
        )));
    }
}
