//! Pure-Rust Skia render models & geometry helpers for independent Linux floating windows:
//! Pin-to-Screen cards, Hover Preview popup, and Bottom Sequential Queue HUD.

use std::path::{Path, PathBuf};
use std::time::Instant;

use copybox_core::card_meta::{
    analyze_card_meta, format_file_size, inspect_file_paths, inspect_local_image_text_path,
    tokenize_code_with_limit, CodeTokenKind,
};
use copybox_core::models::{AppSettings, ClipboardItem, SnippetItem};
use copybox_core::sensitive::inspect_if_sensitive;
use copybox_core::theme::{get_spec_with_system, PaletteSpec, Rgba};
use copybox_platform::types::ScreenRect;

use crate::gfx::{FontRole, GfxContext, RectF, SkiaSurface, TextAlign, ThumbCache};
use crate::icons::{draw_icon, IconKind};
use crate::state::probe_image_dims_fast;
use crate::widgets::{format_relative_time, RgbaAlphaExt, ThemeRuntime};

pub const SHADOW_PAD: f32 = 4.0;
const PIN_HEADER_H: f32 = 28.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HudTone {
    Collect,
    Paste,
    Done,
    Warn,
    Neutral,
}

#[derive(Debug, Clone)]
pub enum SubWindowCommand {
    PinCard(PinCardSpec),
    ShowHoverPreview {
        item: ClipboardItem,
        storage_dir: PathBuf,
        card_rect_px: ScreenRect,
        theme_mode: String,
        lang: String,
        auto_mask: bool,
        revealed: bool,
    },
    HideHoverPreview,
    ShowHud {
        tone: HudTone,
        title: String,
        subtitle: String,
        theme_mode: String,
        persistent: bool,
    },
    HideHud,
}

#[derive(Debug, Clone)]
pub enum PinContent {
    Image {
        path: PathBuf,
        orig_w: u32,
        orig_h: u32,
    },
    Color {
        raw_text: String,
        swatch: Rgba,
    },
    Code {
        text: String,
    },
    Text {
        text: String,
        is_url: bool,
    },
}

impl PinContent {
    pub fn is_image(&self) -> bool {
        matches!(self, PinContent::Image { .. })
    }
}

#[derive(Debug, Clone)]
pub struct PinCardSpec {
    pub source_card_id: Option<i64>,
    pub title: String,
    pub badge_label: String,
    pub content: PinContent,
    pub masked_text: Option<String>,
    pub is_masked: bool,
    pub spec: PaletteSpec,
    pub lang: String,
}

impl PinCardSpec {
    pub fn from_item(
        item: &ClipboardItem,
        storage_dir: &Path,
        settings: &AppSettings,
        revealed_mask: bool,
    ) -> Option<Self> {
        Self::from_item_with_system(item, storage_dir, settings, revealed_mask, false)
    }

    pub fn from_item_with_system(
        item: &ClipboardItem,
        storage_dir: &Path,
        settings: &AppSettings,
        revealed_mask: bool,
        system_is_light: bool,
    ) -> Option<Self> {
        if item.is_file() {
            return None;
        }
        let spec = get_spec_with_system(&settings.theme_mode, system_is_light);
        let lang = settings.language.clone();
        let meta = analyze_card_meta(&item.content, item.is_image(), item.is_file());
        let is_text = !item.is_image();

        let (masked_text, is_masked) = if is_text && settings.auto_mask_sensitive_data {
            if let Some(sens) = inspect_if_sensitive(&item.content) {
                (Some(sens.masked_text), !revealed_mask)
            } else {
                (None, false)
            }
        } else {
            (None, false)
        };

        let content = if item.is_image() {
            let img_path = if PathBuf::from(&item.content).is_absolute() {
                PathBuf::from(&item.content)
            } else {
                storage_dir.join("images").join(&item.content)
            };
            let (w, h) = probe_image_dims_fast(&img_path.to_string_lossy()).unwrap_or((360, 240));
            PinContent::Image {
                path: img_path,
                orig_w: w.max(1),
                orig_h: h.max(1),
            }
        } else if let Some(local_meta) = inspect_local_image_text_path(&item.content) {
            let p_buf = PathBuf::from(&local_meta.first.path);
            let (w, h) = probe_image_dims_fast(&local_meta.first.path).unwrap_or((360, 240));
            PinContent::Image {
                path: p_buf,
                orig_w: w.max(1),
                orig_h: h.max(1),
            }
        } else if let Some(swatch) = meta.color_swatch {
            PinContent::Color {
                raw_text: item.content.clone(),
                swatch,
            }
        } else if item.is_code() || meta.is_json {
            PinContent::Code {
                text: item.content.clone(),
            }
        } else {
            PinContent::Text {
                text: item.content.clone(),
                is_url: item.is_link(),
            }
        };

        let badge = match content {
            PinContent::Image { .. } => "IMG",
            PinContent::Color { .. } => "HEX",
            PinContent::Code { .. } => "CODE",
            PinContent::Text { is_url: true, .. } => "URL",
            PinContent::Text { .. } => "TEXT",
        }
        .to_string();

        let title = item
            .custom_title()
            .map(|s| s.to_string())
            .unwrap_or_else(|| {
                if !item.source_app.trim().is_empty() {
                    item.source_app.clone()
                } else {
                    "CopyBox Pin".to_string()
                }
            });

        Some(Self {
            source_card_id: Some(item.id),
            title,
            badge_label: badge,
            content,
            masked_text,
            is_masked,
            spec,
            lang,
        })
    }

    pub fn from_snippet(snip: &SnippetItem, settings: &AppSettings) -> Option<Self> {
        Self::from_snippet_with_system(snip, settings, false)
    }

    pub fn from_snippet_with_system(
        snip: &SnippetItem,
        settings: &AppSettings,
        system_is_light: bool,
    ) -> Option<Self> {
        if snip.is_file() {
            return None;
        }
        let spec = get_spec_with_system(&settings.theme_mode, system_is_light);
        let content = PinContent::Text {
            text: snip.content.clone(),
            is_url: false,
        };
        Some(Self {
            source_card_id: None,
            title: if snip.title.trim().is_empty() {
                "Snippet".to_string()
            } else {
                snip.title.clone()
            },
            badge_label: "PIN".to_string(),
            content,
            masked_text: None,
            is_masked: false,
            spec,
            lang: settings.language.clone(),
        })
    }

    pub fn initial_dip_size(&self) -> (f32, f32) {
        match &self.content {
            PinContent::Image { orig_w, orig_h, .. } => {
                let ow = *orig_w as f32;
                let oh = *orig_h as f32;
                let max_dim = 420.0f32;
                let min_dim = 160.0f32;
                let scale = if ow > max_dim || oh > max_dim {
                    (max_dim / ow).min(max_dim / oh)
                } else if ow < min_dim && oh < min_dim {
                    (min_dim / ow.max(1.0)).max(min_dim / oh.max(1.0))
                } else {
                    1.0
                };
                let w = (ow * scale).clamp(140.0, 560.0) + SHADOW_PAD * 2.0;
                let h = (oh * scale).clamp(100.0, 480.0) + SHADOW_PAD * 2.0;
                (w, h)
            }
            PinContent::Color { .. } => (260.0 + SHADOW_PAD * 2.0, 128.0 + SHADOW_PAD * 2.0),
            PinContent::Code { text } => {
                let lines = text.lines().count().clamp(3, 18);
                (380.0 + SHADOW_PAD * 2.0, (70.0 + lines as f32 * 16.0).clamp(140.0, 380.0) + SHADOW_PAD * 2.0)
            }
            PinContent::Text { text, .. } => {
                let lines = text.lines().count().clamp(2, 12);
                let w = if text.chars().count() < 40 { 260.0 } else { 340.0 };
                (w + SHADOW_PAD * 2.0, (72.0 + lines as f32 * 19.0).clamp(120.0, 320.0) + SHADOW_PAD * 2.0)
            }
        }
    }
}

pub struct PinWindowState {
    pub card: PinCardSpec,
    pub opacity: f32,
    pub zoom: f32,
    pub hovered: bool,
    pub is_masked: bool,
    pub scroll_y: f32,
    pub copied_flash_until: Option<Instant>,
    pub copy_btn_rect: RectF,
    pub close_btn_rect: RectF,
    pub mask_btn_rect: RectF,
}

impl PinWindowState {
    pub fn new(card: PinCardSpec) -> Self {
        let is_masked = card.is_masked;
        Self {
            card,
            opacity: 0.96,
            zoom: 1.0,
            hovered: false,
            is_masked,
            scroll_y: 0.0,
            copied_flash_until: None,
            copy_btn_rect: RectF::default(),
            close_btn_rect: RectF::default(),
            mask_btn_rect: RectF::default(),
        }
    }

    pub fn adjust_opacity(&mut self, delta: f32) {
        self.opacity = (self.opacity + delta).clamp(0.30, 1.0);
    }

    pub fn adjust_zoom(&mut self, delta: f32) -> (f32, f32) {
        self.zoom = (self.zoom + delta).clamp(0.60, 2.40);
        let (bw, bh) = self.card.initial_dip_size();
        (
            (bw * self.zoom).clamp(150.0, 960.0),
            (bh * self.zoom).clamp(96.0, 760.0),
        )
    }

    pub fn copy_payload_text(&self) -> Option<String> {
        match &self.card.content {
            PinContent::Image { .. } => None,
            PinContent::Color { raw_text, .. } => Some(raw_text.clone()),
            PinContent::Code { text } => Some(text.clone()),
            PinContent::Text { text, .. } => Some(text.clone()),
        }
    }

    pub fn image_path(&self) -> Option<&Path> {
        match &self.card.content {
            PinContent::Image { path, .. } => Some(path.as_path()),
            _ => None,
        }
    }
}

pub fn render_pin_window(
    surface: &mut SkiaSurface,
    gfx: &GfxContext,
    thumbs: &mut ThumbCache,
    pin: &mut PinWindowState,
    px_w: u32,
    px_h: u32,
    scale: f32,
) {
    let _ = surface.ensure_size(px_w, px_h);
    let dip_w = (px_w as f32 / scale).max(120.0);
    let dip_h = (px_h as f32 / scale).max(80.0);
    let is_en = pin.card.lang.to_ascii_lowercase().starts_with("en");
    let flash_active = pin
        .copied_flash_until
        .is_some_and(|t| Instant::now() < t);

    surface.render(gfx, thumbs, scale, |c| {
        let th = ThemeRuntime::from_spec(pin.card.spec, "None", pin.opacity as f64);
        let body = RectF::new(
            SHADOW_PAD,
            SHADOW_PAD,
            (dip_w - SHADOW_PAD * 2.0).max(40.0),
            (dip_h - SHADOW_PAD * 2.0).max(40.0),
        );
        let radius = if pin.card.content.is_image() { 10.0 } else { 12.0 };

        // Subtle outer drop shadow (leaves 4px corners alpha == 0)
        c.fill_rounded(
            RectF::new(body.x - 1.5, body.y + 1.5, body.w + 3.0, body.h + 2.0),
            radius + 1.0,
            Rgba::new(0, 0, 0, (55.0 * pin.opacity).round() as u8),
        );
        c.fill_rounded(body, radius, th.canvas_bg);

        let content_top = if pin.card.content.is_image() {
            body.y
        } else {
            body.y + PIN_HEADER_H
        };
        let content_r = RectF::new(
            body.x,
            content_top,
            body.w,
            (body.y + body.h - content_top).max(24.0),
        );

        c.push_clip(body);
        match &pin.card.content {
            PinContent::Image { path, .. } => {
                let p_str = path.to_string_lossy();
                c.draw_image_fit(&p_str, body, 1024);
            }
            PinContent::Color { raw_text, swatch } => {
                let sw_s = (content_r.h - 24.0).clamp(36.0, 72.0);
                let sw_r = RectF::new(
                    content_r.x + 12.0,
                    content_r.y + (content_r.h - sw_s) * 0.5,
                    sw_s,
                    sw_s,
                );
                c.fill_rounded(sw_r, 8.0, *swatch);
                c.stroke_rounded(sw_r.inset(0.5), 8.0, 1.0, th.border);
                c.draw_text(
                    raw_text,
                    RectF::new(
                        sw_r.x + sw_r.w + 12.0,
                        sw_r.y + sw_s * 0.5 - 16.0,
                        (content_r.w - sw_s - 36.0).max(40.0),
                        20.0,
                    ),
                    FontRole::Mono11,
                    th.text_primary,
                    TextAlign::Left,
                    true,
                );
                let rgb_txt = format!("RGB({}, {}, {})", swatch.r, swatch.g, swatch.b);
                c.draw_text(
                    &rgb_txt,
                    RectF::new(
                        sw_r.x + sw_r.w + 12.0,
                        sw_r.y + sw_s * 0.5 + 4.0,
                        (content_r.w - sw_s - 36.0).max(40.0),
                        16.0,
                    ),
                    FontRole::Ui10,
                    th.text_secondary,
                    TextAlign::Left,
                    true,
                );
            }
            PinContent::Code { text } => {
                let pad_r = content_r.inset(10.0);
                c.fill_rounded(pad_r, 6.0, th.code_bg);
                let inner = RectF::new(
                    pad_r.x + 8.0,
                    pad_r.y + 6.0 - pin.scroll_y,
                    (pad_r.w - 16.0).max(40.0),
                    (pad_r.h - 12.0 + pin.scroll_y).max(24.0),
                );
                let display = if pin.is_masked {
                    pin.card.masked_text.as_deref().unwrap_or("••••••")
                } else {
                    text.as_str()
                };
                if pin.is_masked {
                    c.draw_text_wrapped(display, inner, FontRole::Mono11, th.text_secondary, TextAlign::Left, false);
                } else {
                    let tokens = tokenize_code_with_limit(display, 2200);
                    let runs: Vec<(&str, Rgba)> = tokens
                        .iter()
                        .map(|tk| {
                            let col = match tk.kind {
                                CodeTokenKind::Key => th.spec.code_key.with_alpha(255),
                                CodeTokenKind::Colon | CodeTokenKind::Brace => {
                                    th.spec.code_brace.with_alpha(255)
                                }
                                CodeTokenKind::StringLit => th.spec.code_str.with_alpha(255),
                                CodeTokenKind::NumberOrKeyword => th.spec.code_num.with_alpha(255),
                                CodeTokenKind::Plain => th.spec.code_text.with_alpha(255),
                            };
                            (tk.text.as_str(), col)
                        })
                        .collect();
                    c.draw_colored_runs(&runs, inner, FontRole::Mono11);
                }
            }
            PinContent::Text { text, is_url } => {
                let inner = RectF::new(
                    content_r.x + 12.0,
                    content_r.y + 8.0 - pin.scroll_y,
                    (content_r.w - 24.0).max(40.0),
                    (content_r.h - 16.0 + pin.scroll_y).max(24.0),
                );
                let display = if pin.is_masked {
                    pin.card.masked_text.as_deref().unwrap_or("••••••")
                } else {
                    text.as_str()
                };
                let col = if *is_url && !pin.is_masked {
                    th.accent
                } else {
                    th.text_primary
                };
                c.draw_text_wrapped(display, inner, FontRole::Ui12, col, TextAlign::Left, false);
            }
        }

        // Top header bar (always shown for text/code/color, shown on hover for images)
        let show_bar = !pin.card.content.is_image() || pin.hovered || flash_active;
        pin.copy_btn_rect = RectF::default();
        pin.close_btn_rect = RectF::default();
        pin.mask_btn_rect = RectF::default();
        if show_bar {
            let hdr = RectF::new(body.x, body.y, body.w, PIN_HEADER_H);
            let hbg = if pin.card.content.is_image() {
                Rgba::new(16, 18, 24, 210)
            } else {
                th.header_bg.with_alpha_override(235)
            };
            c.fill_rect(hdr, hbg);
            c.draw_line(
                hdr.x,
                hdr.y + hdr.h - 0.5,
                hdr.x + hdr.w,
                hdr.y + hdr.h - 0.5,
                1.0,
                th.border.with_alpha_override(95),
            );
            let badge_r = RectF::new(hdr.x + 8.0, hdr.y + 6.0, 38.0, 16.0);
            c.fill_rounded(badge_r, 4.0, th.accent.with_alpha_override(42));
            c.stroke_rounded(badge_r.inset(0.5), 4.0, 1.0, th.accent.with_alpha_override(115));
            c.draw_text(&pin.card.badge_label, badge_r, FontRole::Ui10, th.accent, TextAlign::Center, true);

            let close_r = RectF::new(hdr.x + hdr.w - 26.0, hdr.y + 4.0, 20.0, 20.0);
            let copy_r = RectF::new(close_r.x - 24.0, hdr.y + 4.0, 20.0, 20.0);
            pin.close_btn_rect = close_r;
            pin.copy_btn_rect = copy_r;
            let mut right_edge = copy_r.x - 6.0;

            if pin.card.masked_text.is_some() {
                let mask_r = RectF::new(copy_r.x - 24.0, hdr.y + 4.0, 20.0, 20.0);
                pin.mask_btn_rect = mask_r;
                right_edge = mask_r.x - 6.0;
                draw_icon(
                    c,
                    IconKind::Eye,
                    mask_r.inset(3.0),
                    if pin.is_masked { th.text_secondary } else { th.accent },
                );
            }

            let op_txt = format!("{}%", (pin.opacity * 100.0).round() as i32);
            let op_w = 34.0;
            let title_right = (right_edge - op_w - 4.0).max(badge_r.x + badge_r.w + 10.0);
            c.draw_text(
                &pin.card.title,
                RectF::new(
                    badge_r.x + badge_r.w + 6.0,
                    hdr.y,
                    (title_right - (badge_r.x + badge_r.w + 6.0)).max(24.0),
                    hdr.h,
                ),
                FontRole::Ui105,
                if pin.card.content.is_image() {
                    Rgba::new(240, 244, 250, 255)
                } else {
                    th.text_primary
                },
                TextAlign::Left,
                true,
            );
            c.draw_text(
                &op_txt,
                RectF::new(right_edge - op_w, hdr.y, op_w, hdr.h),
                FontRole::Ui10,
                th.text_secondary,
                TextAlign::Right,
                true,
            );
            draw_icon(
                c,
                if flash_active { IconKind::Check } else { IconKind::Copy },
                copy_r.inset(3.0),
                if flash_active {
                    Rgba::new(0x10, 0xB9, 0x81, 255)
                } else {
                    th.text_secondary
                },
            );
            draw_icon(c, IconKind::Close, close_r.inset(3.0), th.text_secondary);
        }

        if flash_active {
            let pill_w = if is_en { 72.0 } else { 62.0 };
            let pill = RectF::new(
                body.x + (body.w - pill_w) * 0.5,
                body.y + body.h - 32.0,
                pill_w,
                22.0,
            );
            c.fill_rounded(pill, 11.0, Rgba::new(0x10, 0xB9, 0x81, 235));
            c.draw_text(
                if is_en { "Copied" } else { "已复制" },
                pill,
                FontRole::Ui10,
                Rgba::new(255, 255, 255, 255),
                TextAlign::Center,
                true,
            );
        }
        c.pop_clip();
        c.stroke_rounded(body.inset(0.5), radius, 1.0, th.border.with_alpha_override(185));
    });
}

#[derive(Debug, Clone)]
pub struct QueueHudSpec {
    pub tone: HudTone,
    pub title: String,
    pub subtitle: String,
}

pub fn compute_hud_rect(mon_work: ScreenRect, hud_w: i32, hud_h: i32) -> ScreenRect {
    let w = hud_w.min(mon_work.width().max(260));
    let h = hud_h.max(48);
    let left = mon_work.left + (mon_work.width() - w) / 2;
    let top = (mon_work.bottom - h - 28).max(mon_work.top + 8);
    ScreenRect {
        left,
        top,
        right: left + w,
        bottom: top + h,
    }
}

pub fn render_queue_hud(
    surface: &mut SkiaSurface,
    gfx: &GfxContext,
    thumbs: &mut ThumbCache,
    hud: &QueueHudSpec,
    spec: PaletteSpec,
    px_w: u32,
    px_h: u32,
    scale: f32,
) {
    let _ = surface.ensure_size(px_w, px_h);
    let dip_w = (px_w as f32 / scale).max(200.0);
    let dip_h = (px_h as f32 / scale).max(48.0);

    surface.render(gfx, thumbs, scale, |c| {
        let th = ThemeRuntime::from_spec(spec, "None", 0.94);
        let body = RectF::new(
            SHADOW_PAD,
            SHADOW_PAD,
            (dip_w - SHADOW_PAD * 2.0).max(80.0),
            (dip_h - SHADOW_PAD * 2.0).max(36.0),
        );
        let accent = match hud.tone {
            HudTone::Collect => Rgba::new(0x10, 0xB9, 0x81, 255),
            HudTone::Paste => th.accent,
            HudTone::Done => Rgba::new(0x22, 0xC5, 0x5E, 255),
            HudTone::Warn => Rgba::new(0xF5, 0x9E, 0x0B, 255),
            HudTone::Neutral => th.text_secondary,
        };

        c.fill_rounded(
            RectF::new(body.x - 1.0, body.y + 1.5, body.w + 2.0, body.h + 1.0),
            15.0,
            Rgba::new(0, 0, 0, 68),
        );
        let bg = if spec.is_light {
            Rgba::new(250, 252, 255, 245)
        } else {
            Rgba::new(24, 27, 34, 245)
        };
        c.fill_rounded(body, 14.0, bg);
        c.stroke_rounded(body.inset(0.5), 14.0, 1.0, accent.with_alpha_override(165));

        let dot_r = RectF::new(body.x + 12.0, body.y + (body.h - 26.0) * 0.5, 26.0, 26.0);
        c.fill_rounded(dot_r, 8.0, accent.with_alpha_override(40));
        draw_icon(
            c,
            match hud.tone {
                HudTone::Collect => IconKind::LayersPlus,
                HudTone::Paste => IconKind::Clipboard,
                HudTone::Done => IconKind::Check,
                HudTone::Warn => IconKind::BellOff,
                HudTone::Neutral => IconKind::Sparkles,
            },
            dot_r.inset(5.0),
            accent,
        );

        let tx = dot_r.x + dot_r.w + 10.0;
        let tw = (body.w - (tx - body.x) - 14.0).max(60.0);
        c.draw_text(
            &hud.title,
            RectF::new(tx, body.y + 7.0, tw, 18.0),
            FontRole::Ui115Med,
            accent,
            TextAlign::Left,
            true,
        );
        c.draw_text(
            &hud.subtitle,
            RectF::new(tx, body.y + 26.0, tw, 17.0),
            FontRole::Ui105,
            th.text_primary,
            TextAlign::Left,
            true,
        );
    });
}

pub fn compute_hover_preview_rect(
    main_rect: ScreenRect,
    card_rect_px: ScreenRect,
    preview_w: i32,
    preview_h: i32,
    mon_work: ScreenRect,
) -> ScreenRect {
    let pw = preview_w.clamp(220, mon_work.width().max(260));
    let ph = preview_h.clamp(120, mon_work.height().max(180));
    let gap = 10;

    // Prefer left side if main window hugs right edge, else right side; fallback clamp.
    let space_left = main_rect.left - mon_work.left - gap;
    let space_right = mon_work.right - main_rect.right - gap;
    let left = if space_left >= pw {
        main_rect.left - gap - pw
    } else if space_right >= pw {
        main_rect.right + gap
    } else if space_left >= space_right {
        (main_rect.left - gap - pw).max(mon_work.left)
    } else {
        (main_rect.right + gap).min((mon_work.right - pw).max(mon_work.left))
    };

    let ideal_top = main_rect.top + card_rect_px.top;
    let top = ideal_top.clamp(mon_work.top + 4, (mon_work.bottom - ph - 4).max(mon_work.top + 4));
    ScreenRect {
        left,
        top,
        right: left + pw,
        bottom: top + ph,
    }
}

pub fn render_hover_preview(
    surface: &mut SkiaSurface,
    gfx: &GfxContext,
    thumbs: &mut ThumbCache,
    item: &ClipboardItem,
    storage_dir: &Path,
    spec: PaletteSpec,
    lang: &str,
    auto_mask: bool,
    revealed: bool,
    px_w: u32,
    px_h: u32,
    scale: f32,
) {
    let _ = surface.ensure_size(px_w, px_h);
    let dip_w = (px_w as f32 / scale).max(200.0);
    let dip_h = (px_h as f32 / scale).max(120.0);
    let meta = analyze_card_meta(&item.content, item.is_image(), item.is_file());

    surface.render(gfx, thumbs, scale, |c| {
        let th = ThemeRuntime::from_spec(spec, "None", 0.98);
        let body = RectF::new(
            SHADOW_PAD,
            SHADOW_PAD,
            (dip_w - SHADOW_PAD * 2.0).max(80.0),
            (dip_h - SHADOW_PAD * 2.0).max(60.0),
        );
        c.fill_rounded(
            RectF::new(body.x - 1.0, body.y + 2.0, body.w + 2.0, body.h + 1.0),
            13.0,
            Rgba::new(0, 0, 0, 72),
        );
        let bg = if spec.is_light {
            Rgba::new(252, 253, 255, 252)
        } else {
            Rgba::new(26, 29, 36, 252)
        };
        c.fill_rounded(body, 12.0, bg);
        c.stroke_rounded(body.inset(0.5), 12.0, 1.0, th.border.with_alpha_override(200));

        let footer_h = 26.0;
        let content_r = RectF::new(
            body.x + 12.0,
            body.y + 10.0,
            (body.w - 24.0).max(40.0),
            (body.h - 14.0 - footer_h).max(32.0),
        );

        if item.is_image() {
            let p = if PathBuf::from(&item.content).is_absolute() {
                PathBuf::from(&item.content)
            } else {
                storage_dir.join("images").join(&item.content)
            };
            let ocr_h = if item.ocr_text.trim().is_empty() { 0.0 } else { 36.0 };
            let img_r = RectF::new(
                content_r.x,
                content_r.y,
                content_r.w,
                (content_r.h - ocr_h - if ocr_h > 0.0 { 6.0 } else { 0.0 }).max(48.0),
            );
            c.draw_image_fit(&p.to_string_lossy(), img_r, 1024);
            if ocr_h > 0.0 {
                c.draw_text_wrapped(
                    item.ocr_text.trim(),
                    RectF::new(content_r.x, img_r.y + img_r.h + 6.0, content_r.w, ocr_h),
                    FontRole::Ui10,
                    th.text_secondary,
                    TextAlign::Left,
                    false,
                );
            }
        } else if item.is_file() {
            if let Some(fmeta) = inspect_file_paths(&item.content, 8) {
                let mut fy = content_r.y;
                for entry in fmeta.entries.iter().take(6) {
                    let sz = entry.size_bytes.map(format_file_size).unwrap_or_default();
                    let line = if sz.is_empty() {
                        entry.name.clone()
                    } else {
                        format!("{} ({sz})", entry.name)
                    };
                    c.draw_text(&line, RectF::new(content_r.x, fy, content_r.w, 18.0), FontRole::Ui115, th.text_primary, TextAlign::Left, true);
                    fy += 20.0;
                }
            }
        } else if let Some(swatch) = meta.color_swatch {
            let sw = RectF::new(content_r.x, content_r.y + 8.0, 56.0, 56.0);
            c.fill_rounded(sw, 10.0, swatch);
            c.stroke_rounded(sw.inset(0.5), 10.0, 1.0, th.border);
            c.draw_text(
                &item.content,
                RectF::new(sw.x + 68.0, sw.y + 8.0, (content_r.w - 68.0).max(40.0), 20.0),
                FontRole::Mono11,
                th.text_primary,
                TextAlign::Left,
                true,
            );
            c.draw_text(
                &format!("RGB({}, {}, {})", swatch.r, swatch.g, swatch.b),
                RectF::new(sw.x + 68.0, sw.y + 30.0, (content_r.w - 68.0).max(40.0), 18.0),
                FontRole::Ui105,
                th.text_secondary,
                TextAlign::Left,
                true,
            );
        } else {
            let sens = if auto_mask && !revealed {
                inspect_if_sensitive(&item.content)
            } else {
                None
            };
            let display = sens
                .as_ref()
                .map(|s| s.masked_text.as_str())
                .unwrap_or(item.content.as_str());
            if (item.is_code() || meta.is_json) && sens.is_none() {
                c.fill_rounded(content_r, 6.0, th.code_bg);
                let tokens = tokenize_code_with_limit(display, 1800);
                let runs: Vec<(&str, Rgba)> = tokens
                    .iter()
                    .map(|tk| {
                        let col = match tk.kind {
                            CodeTokenKind::Key => th.spec.code_key.with_alpha(255),
                            CodeTokenKind::Colon | CodeTokenKind::Brace => {
                                th.spec.code_brace.with_alpha(255)
                            }
                            CodeTokenKind::StringLit => th.spec.code_str.with_alpha(255),
                            CodeTokenKind::NumberOrKeyword => th.spec.code_num.with_alpha(255),
                            CodeTokenKind::Plain => th.spec.code_text.with_alpha(255),
                        };
                        (tk.text.as_str(), col)
                    })
                    .collect();
                c.draw_colored_runs(&runs, content_r.inset(6.0), FontRole::Mono11);
            } else {
                c.draw_text_wrapped(display, content_r, FontRole::Ui115, th.text_primary, TextAlign::Left, false);
            }
        }

        // Footer bar
        let fy = body.y + body.h - footer_h;
        c.draw_line(body.x + 8.0, fy, body.x + body.w - 8.0, fy, 1.0, th.border.with_alpha_override(90));
        let src = if item.source_app.trim().is_empty() {
            "CopyBox".to_string()
        } else {
            item.source_app.clone()
        };
        let meta_right = format!(
            "{} · {}",
            format_relative_time(lang, item),
            if item.is_image() {
                "IMG".to_string()
            } else {
                format!("{} 字", item.content.chars().count())
            }
        );
        c.draw_text(&src, RectF::new(body.x + 12.0, fy, body.w * 0.5, footer_h), FontRole::Ui10, th.text_secondary, TextAlign::Left, true);
        c.draw_text(&meta_right, RectF::new(body.x + body.w * 0.5, fy, body.w * 0.5 - 12.0, footer_h), FontRole::Ui10, th.text_secondary, TextAlign::Right, true);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_eligibility_and_opacity_zoom_clamps() {
        let s = AppSettings::default();
        let mut f = ClipboardItem::default();
        f.item_type = "File".to_string();
        f.content = "/tmp/a.txt".to_string();
        assert!(PinCardSpec::from_item(&f, Path::new("/tmp"), &s, false).is_none());

        let mut t = ClipboardItem::default();
        t.id = 7;
        t.item_type = "Text".to_string();
        t.content = "hello pin".to_string();
        let spec = PinCardSpec::from_item(&t, Path::new("/tmp"), &s, false).unwrap();
        let mut state = PinWindowState::new(spec);
        state.adjust_opacity(-5.0);
        assert!((state.opacity - 0.30).abs() < 0.001);
        state.adjust_opacity(5.0);
        assert!((state.opacity - 1.0).abs() < 0.001);
        let (zw, zh) = state.adjust_zoom(10.0);
        assert!(zw <= 960.0 && zh <= 760.0);
    }

    #[test]
    fn hover_preview_and_hud_geometry_stay_inside_work_area() {
        let work = ScreenRect { left: 0, top: 0, right: 1920, bottom: 1040 };
        let main_right = ScreenRect { left: 1560, top: 100, right: 1920, bottom: 800 };
        let card = ScreenRect { left: 12, top: 100, right: 348, bottom: 200 };
        let pr = compute_hover_preview_rect(main_right, card, 380, 260, work);
        assert!(pr.right <= main_right.left);
        assert_eq!(pr.top, 200);
        assert!(pr.left >= work.left && pr.bottom <= work.bottom);

        let hud = compute_hud_rect(work, 380, 64);
        assert_eq!(hud.bottom, work.bottom - 28);
        assert!((hud.left + hud.width() / 2 - 960).abs() <= 1);
    }
}
