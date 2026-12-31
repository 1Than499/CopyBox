use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::Once;
use std::time::{Duration, Instant};

use copybox_core::card_meta::{
    analyze_card_meta, inspect_local_image_text_path, tokenize_code_with_limit, CodeTokenKind,
};
use copybox_core::i18n::tr;
use copybox_core::models::{ClipboardItem, SnippetItem, UiScaleMode};
use copybox_core::sensitive::{inspect_if_sensitive, mask_entire_text};
use copybox_core::theme::{get_spec, PaletteSpec, Rgba};
use copybox_win::clipboard::{set_clipboard_image_file, set_clipboard_text, ClipboardSuppressor};
use copybox_win::window_fx::{get_window_long_ptr, set_window_long_ptr};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap, ID2D1RenderTarget, ID2D1SolidColorBrush, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_REGULAR, DWRITE_LINE_SPACING_METHOD_UNIFORM,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_METRICS,
    DWRITE_TEXT_RANGE, DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_NONE,
    DWRITE_WORD_WRAPPING_EMERGENCY_BREAK,
};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, ScreenToClient, PAINTSTRUCT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TME_NONCLIENT,
    TRACKMOUSEEVENT, VK_ADD, VK_CONTROL, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_NEXT,
    VK_NUMPAD0, VK_OEM_MINUS, VK_OEM_PLUS, VK_PRIOR, VK_SHIFT, VK_SUBTRACT, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetCursorPos,
    GetForegroundWindow, GetWindowRect, IsWindow, KillTimer, LoadCursorW,
    RegisterClassW, SendMessageW, SetCursor, SetTimer, SetWindowPos, ShowWindow,
    CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW, GWLP_USERDATA, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT,
    HTCAPTION, HTCLIENT, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT, HWND_TOPMOST, IDC_ARROW,
    IDC_HAND, IDC_SIZEALL, MINMAXINFO, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    SW_SHOW, WM_CAPTURECHANGED, WM_DESTROY, WM_DPICHANGED, WM_ENTERSIZEMOVE, WM_ERASEBKGND,
    WM_EXITSIZEMOVE, WM_GETMINMAXINFO, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_NCHITTEST, WM_NCLBUTTONDOWN, WM_NCMOUSEMOVE, WM_PAINT, WM_RBUTTONUP,
    WM_SETCURSOR, WM_SIZE, WM_SIZING, WM_TIMER, WMSZ_BOTTOM, WMSZ_BOTTOMLEFT, WMSZ_BOTTOMRIGHT,
    WMSZ_LEFT, WMSZ_RIGHT, WMSZ_TOP, WMSZ_TOPLEFT, WMSZ_TOPRIGHT, WNDCLASSW, WS_EX_LAYERED,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::gfx::{
    d2d_color, load_d2d_bitmap_scaled, Canvas, FontRole, GfxContext, LayeredSurface, RectF,
    TextAlign, ThumbCache,
};
use crate::icons::{draw_icon, IconKind};
use crate::popup_menu::{
    self, show_themed_popup_menu_with_theme_zoom, PopupMenuEntry, PopupMenuItem, PopupPlacement,
};
use crate::widgets::{RgbaAlphaExt, ThemeRuntime};
use crate::window_host::{
    eval_topmost_reassert_needed, is_external_window_covering, is_same_process_hwnd,
    is_taskbar_window, TopmostGuardAction,
};

static REGISTER_PIN_CLASS: Once = Once::new();
const PIN_CLASS_NAME: PCWSTR = w!("CopyBoxPinImageWindow");
const WM_NCMOUSELEAVE: u32 = 0x02A2;

const TIMER_COPIED_FLASH: usize = 9101;
const TIMER_TOPMOST_GUARD: usize = 9102;
/// Outer transparent drop-shadow margin (guarantees true anti-aliased per-pixel alpha R-corners).
const SHADOW_PAD: f32 = 4.0;
const CARD_RADIUS_TEXT: f32 = 12.0;
const CARD_RADIUS_IMAGE: f32 = 10.0;
const RESIZE_EDGE_DIP: f32 = 7.0;
const RESIZE_CORNER_DIP: f32 = 16.0;
const HEADER_H_DIP: f32 = 30.0;
const MAX_DISPLAY_CHARS: usize = 24_000;

#[derive(Clone, Copy)]
struct ActivePinEntry {
    hwnd: HWND,
    source_card_id: Option<i64>,
}

thread_local! {
    static ACTIVE_PINS: RefCell<Vec<ActivePinEntry>> = const { RefCell::new(Vec::new()) };
}

/// Returns `true` if a clipboard card can be pinned to the screen.
/// All card types EXCEPT File cards are supported (Image, Text, Code, Link, Color).
pub fn can_pin_card_to_screen(item: &ClipboardItem) -> bool {
    !item.is_file()
}

/// Returns `true` if a snippet can be pinned to the screen (all types except File).
pub fn can_pin_snippet_to_screen(snip: &SnippetItem) -> bool {
    !snip.is_file()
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
    pub font_size_percent: i32,
    pub scale_mode: UiScaleMode,
    pub clip_suppressor: Option<ClipboardSuppressor>,
}

impl PinCardSpec {
    pub fn with_clip_suppressor(mut self, suppressor: ClipboardSuppressor) -> Self {
        self.clip_suppressor = Some(suppressor);
        self
    }

    pub fn with_scale_mode(mut self, mode: UiScaleMode) -> Self {
        self.scale_mode = mode;
        self
    }

    pub fn with_ui_scale(mut self, enabled: bool) -> Self {
        self.scale_mode = if enabled {
            UiScaleMode::UiAndText
        } else {
            UiScaleMode::TextOnly
        };
        self
    }

    pub fn effective_ui_zoom(&self) -> f32 {
        self.scale_mode.ui_zoom(self.font_size_percent)
    }

    pub fn effective_gfx_font_scales(&self) -> (f32, f32) {
        self.scale_mode.gfx_font_scales(self.font_size_percent)
    }

    pub fn effective_gfx_font_percent(&self) -> i32 {
        match self.scale_mode {
            UiScaleMode::UiAndText => 100,
            UiScaleMode::TextOnly => self.font_size_percent.clamp(85, 140),
            UiScaleMode::UiOnly => {
                (10_000.0 / (self.font_size_percent.clamp(85, 140) as f32)).round() as i32
            }
        }
    }
}

fn truncate_display_text(raw: &str) -> String {
    if raw.chars().nth(MAX_DISPLAY_CHARS).is_none() {
        raw.to_string()
    } else {
        let mut s: String = raw.chars().take(MAX_DISPLAY_CHARS).collect();
        s.push_str("\n...");
        s
    }
}

fn scan_sensitive_prefix(raw: &str) -> Option<String> {
    let end = if raw.len() <= 4096 {
        raw.len()
    } else {
        let mut i = 4096;
        while i > 0 && !raw.is_char_boundary(i) {
            i -= 1;
        }
        i
    };
    inspect_if_sensitive(&raw[..end]).map(|m| m.masked_text)
}

/// Builds a `PinCardSpec` from any non-file `ClipboardItem`.
/// Returns `None` for File cards (excluded by design).
pub fn build_pin_spec_from_card(
    item: &ClipboardItem,
    is_masked: bool,
    spec: PaletteSpec,
    lang: &str,
    font_size_percent: i32,
) -> Option<PinCardSpec> {
    if !can_pin_card_to_screen(item) {
        return None;
    }

    let title = item
        .custom_title()
        .map(|s| s.to_string())
        .unwrap_or_else(|| item.source_app.trim().to_string());

    if item.is_image() {
        let path = PathBuf::from(&item.full_image_path);
        if !path.exists() {
            return None;
        }
        return Some(PinCardSpec {
            source_card_id: Some(item.id),
            title,
            badge_label: tr(lang, "SidebarFilterImage").to_string(),
            content: PinContent::Image {
                path,
                orig_w: 0,
                orig_h: 0,
            },
            masked_text: None,
            is_masked: false,
            spec,
            lang: lang.to_string(),
            font_size_percent,
            scale_mode: UiScaleMode::TextOnly,
            clip_suppressor: None,
        });
    }

    // If a text card holds a direct path to an existing local image, pin the actual image
    if let Some(fm) = inspect_local_image_text_path(&item.content) {
        if let Some(entry) = fm.first_image_entry() {
            let p = PathBuf::from(&entry.path);
            if p.exists() {
                return Some(PinCardSpec {
                    source_card_id: Some(item.id),
                    title: if title.is_empty() {
                        entry.name.clone()
                    } else {
                        title
                    },
                    badge_label: tr(lang, "SidebarFilterImage").to_string(),
                    content: PinContent::Image {
                        path: p,
                        orig_w: 0,
                        orig_h: 0,
                    },
                    masked_text: None,
                    is_masked: false,
                    spec,
                    lang: lang.to_string(),
                    font_size_percent,
                    scale_mode: UiScaleMode::TextOnly,
                    clip_suppressor: None,
                });
            }
        }
    }

    let meta = analyze_card_meta(&item.content, false, false);
    let masked_text = scan_sensitive_prefix(&item.content);
    let effective_masked = is_masked && masked_text.is_some();

    let (badge_label, content) = if let Some(swatch) = meta.color_swatch {
        (
            tr(lang, "PinBadgeColor").to_string(),
            PinContent::Color {
                raw_text: item.content.trim().to_string(),
                swatch,
            },
        )
    } else if item.is_code() || meta.is_json {
        (
            tr(lang, "SidebarFilterCode").to_string(),
            PinContent::Code {
                text: item.content.clone(),
            },
        )
    } else if meta.extracted_url.is_some() {
        (
            tr(lang, "PinBadgeLink").to_string(),
            PinContent::Text {
                text: item.content.clone(),
                is_url: true,
            },
        )
    } else {
        (
            tr(lang, "SidebarFilterText").to_string(),
            PinContent::Text {
                text: item.content.clone(),
                is_url: false,
            },
        )
    };

    Some(PinCardSpec {
        source_card_id: Some(item.id),
        title,
        badge_label,
        content,
        masked_text,
        is_masked: effective_masked,
        spec,
        lang: lang.to_string(),
        font_size_percent,
        scale_mode: UiScaleMode::TextOnly,
        clip_suppressor: None,
    })
}

/// Builds a `PinCardSpec` from any non-file `SnippetItem`.
pub fn build_pin_spec_from_snippet(
    snip: &SnippetItem,
    expanded_text: Option<String>,
    is_masked: bool,
    spec: PaletteSpec,
    lang: &str,
    font_size_percent: i32,
) -> Option<PinCardSpec> {
    if !can_pin_snippet_to_screen(snip) {
        return None;
    }

    let title = snip.display_title();
    if snip.is_image() {
        let img_str = if !snip.full_image_path.trim().is_empty() {
            snip.full_image_path.trim()
        } else {
            snip.content.trim()
        };
        let path = PathBuf::from(img_str);
        if !path.exists() {
            return None;
        }
        return Some(PinCardSpec {
            source_card_id: None,
            title,
            badge_label: tr(lang, "SidebarFilterImage").to_string(),
            content: PinContent::Image {
                path,
                orig_w: 0,
                orig_h: 0,
            },
            masked_text: None,
            is_masked: false,
            spec,
            lang: lang.to_string(),
            font_size_percent,
            scale_mode: UiScaleMode::TextOnly,
            clip_suppressor: None,
        });
    }

    let text = expanded_text.unwrap_or_else(|| {
        if snip.is_queue_group() {
            snip.queue_steps().join("\n")
        } else {
            snip.content.clone()
        }
    });
    let meta = analyze_card_meta(&text, false, false);
    let masked_text = if snip.is_sensitive {
        Some(mask_entire_text(&text))
    } else {
        scan_sensitive_prefix(&text)
    };
    let effective_masked = is_masked && masked_text.is_some();
    let content = if let Some(swatch) = meta.color_swatch {
        PinContent::Color {
            raw_text: text.trim().to_string(),
            swatch,
        }
    } else if meta.is_json {
        PinContent::Code { text }
    } else {
        PinContent::Text {
            text,
            is_url: meta.extracted_url.is_some(),
        }
    };

    Some(PinCardSpec {
        source_card_id: None,
        title: if effective_masked && snip.title.trim().is_empty() {
            format!("{} · ••••••", tr(lang, "MaskTagHidden"))
        } else {
            title
        },
        badge_label: tr(lang, "SidebarSnippets").to_string(),
        content,
        masked_text,
        is_masked: effective_masked,
        spec,
        lang: lang.to_string(),
        font_size_percent,
        scale_mode: UiScaleMode::TextOnly,
        clip_suppressor: None,
    })
}

/// Computes the 8-direction resize hit-test result in client DIP coordinates.
/// Returns `HTCLIENT` for interior points or interactive controls.
pub fn compute_nchittest_zone(px: f32, py: f32, dip_w: f32, dip_h: f32) -> isize {
    let edge = RESIZE_EDGE_DIP.min(dip_w * 0.22).min(dip_h * 0.22).max(5.0);
    let corner = RESIZE_CORNER_DIP
        .min(dip_w * 0.30)
        .min(dip_h * 0.30)
        .max(edge);

    let on_left = px <= edge;
    let on_right = px >= dip_w - edge;
    let on_top = py <= edge;
    let on_bottom = py >= dip_h - edge;

    let near_left = px <= corner;
    let near_right = px >= dip_w - corner;
    let near_top = py <= corner;
    let near_bottom = py >= dip_h - corner;

    if (on_top && near_left) || (on_left && near_top) {
        HTTOPLEFT as isize
    } else if (on_top && near_right) || (on_right && near_top) {
        HTTOPRIGHT as isize
    } else if (on_bottom && near_left) || (on_left && near_bottom) {
        HTBOTTOMLEFT as isize
    } else if (on_bottom && near_right) || (on_right && near_bottom) {
        HTBOTTOMRIGHT as isize
    } else if on_left {
        HTLEFT as isize
    } else if on_right {
        HTRIGHT as isize
    } else if on_top {
        HTTOP as isize
    } else if on_bottom {
        HTBOTTOM as isize
    } else {
        HTCLIENT as isize
    }
}

/// Adjusts a Win32 `WM_SIZING` rectangle for all 8 drag handles.
/// When `aspect_lock` is `Some(aspect)` (default for Images), preserves aspect ratio smoothly
/// without distortion; otherwise performs free-form clamped resizing (Text/Code/Color, or `Shift`+drag).
pub fn adjust_sizing_rect(
    edge: u32,
    rect: &mut RECT,
    aspect_lock: Option<f32>,
    min_w: i32,
    min_h: i32,
    max_w: i32,
    max_h: i32,
) {
    let min_w = min_w.max(40);
    let min_h = min_h.max(40);
    let max_w = max_w.max(min_w);
    let max_h = max_h.max(min_h);

    let cur_w = (rect.right - rect.left).max(1);
    let cur_h = (rect.bottom - rect.top).max(1);

    let Some(aspect) = aspect_lock.filter(|a| a.is_finite() && *a > 0.05 && *a < 20.0) else {
        let nw = cur_w.clamp(min_w, max_w);
        let nh = cur_h.clamp(min_h, max_h);
        match edge {
            WMSZ_LEFT | WMSZ_TOPLEFT | WMSZ_BOTTOMLEFT => rect.left = rect.right - nw,
            WMSZ_RIGHT | WMSZ_TOPRIGHT | WMSZ_BOTTOMRIGHT => rect.right = rect.left + nw,
            _ => {}
        }
        match edge {
            WMSZ_TOP | WMSZ_TOPLEFT | WMSZ_TOPRIGHT => rect.top = rect.bottom - nh,
            WMSZ_BOTTOM | WMSZ_BOTTOMLEFT | WMSZ_BOTTOMRIGHT => rect.bottom = rect.top + nh,
            _ => {}
        }
        return;
    };

    let clamp_pair_from_w = |w_in: i32| -> (i32, i32) {
        let mut w = w_in.clamp(min_w, max_w);
        let mut h = (w as f32 / aspect).round() as i32;
        if h < min_h {
            h = min_h;
            w = ((h as f32 * aspect).round() as i32).clamp(min_w, max_w);
        } else if h > max_h {
            h = max_h;
            w = ((h as f32 * aspect).round() as i32).clamp(min_w, max_w);
        }
        (w, h)
    };

    let clamp_pair_from_h = |h_in: i32| -> (i32, i32) {
        let mut h = h_in.clamp(min_h, max_h);
        let mut w = (h as f32 * aspect).round() as i32;
        if w < min_w {
            w = min_w;
            h = ((w as f32 / aspect).round() as i32).clamp(min_h, max_h);
        } else if w > max_w {
            w = max_w;
            h = ((w as f32 / aspect).round() as i32).clamp(min_h, max_h);
        }
        (w, h)
    };

    match edge {
        WMSZ_LEFT => {
            let (nw, nh) = clamp_pair_from_w(cur_w);
            let cy = (rect.top + rect.bottom) / 2;
            rect.left = rect.right - nw;
            rect.top = cy - nh / 2;
            rect.bottom = rect.top + nh;
        }
        WMSZ_RIGHT => {
            let (nw, nh) = clamp_pair_from_w(cur_w);
            let cy = (rect.top + rect.bottom) / 2;
            rect.right = rect.left + nw;
            rect.top = cy - nh / 2;
            rect.bottom = rect.top + nh;
        }
        WMSZ_TOP => {
            let (nw, nh) = clamp_pair_from_h(cur_h);
            let cx = (rect.left + rect.right) / 2;
            rect.top = rect.bottom - nh;
            rect.left = cx - nw / 2;
            rect.right = rect.left + nw;
        }
        WMSZ_BOTTOM => {
            let (nw, nh) = clamp_pair_from_h(cur_h);
            let cx = (rect.left + rect.right) / 2;
            rect.bottom = rect.top + nh;
            rect.left = cx - nw / 2;
            rect.right = rect.left + nw;
        }
        WMSZ_TOPLEFT | WMSZ_TOPRIGHT | WMSZ_BOTTOMLEFT | WMSZ_BOTTOMRIGHT => {
            let (nw, nh) = if (cur_w as f32 / aspect) >= cur_h as f32 {
                clamp_pair_from_w(cur_w)
            } else {
                clamp_pair_from_h(cur_h)
            };
            match edge {
                WMSZ_TOPLEFT => {
                    rect.left = rect.right - nw;
                    rect.top = rect.bottom - nh;
                }
                WMSZ_TOPRIGHT => {
                    rect.right = rect.left + nw;
                    rect.top = rect.bottom - nh;
                }
                WMSZ_BOTTOMLEFT => {
                    rect.left = rect.right - nw;
                    rect.bottom = rect.top + nh;
                }
                WMSZ_BOTTOMRIGHT => {
                    rect.right = rect.left + nw;
                    rect.bottom = rect.top + nh;
                }
                _ => {}
            }
        }
        _ => {}
    }
}

/// Computes sensible initial DIP size `(width, height)` (including outer `SHADOW_PAD`) for a pinned card.
pub fn compute_initial_pin_dip_size(gfx: &GfxContext, spec: &PinCardSpec) -> (f32, f32) {
    let fs = spec.effective_gfx_font_scales().0;
    let grow = 1.0 + (fs - 1.0).max(0.0) * 0.20;
    let pad2 = SHADOW_PAD * 2.0;
    match &spec.content {
        PinContent::Image { orig_w, orig_h, .. } => (
            (*orig_w).max(160) as f32 + pad2,
            (*orig_h).max(110) as f32 + pad2,
        ),
        PinContent::Color { .. } => (
            (292.0 * grow + pad2).round(),
            (166.0 + (fs - 1.0).max(0.0) * 32.0 + pad2).round(),
        ),
        PinContent::Code { text } => {
            if spec.is_masked {
                return ((340.0 * grow + pad2).round(), 132.0 + pad2);
            }
            let disp = truncate_display_text(text);
            let card_w = (420.0 * grow).clamp(320.0, 480.0).round();
            let measured = gfx.measure_text_height(&disp, FontRole::Mono11, card_w - 40.0);
            let card_h = (HEADER_H_DIP + 36.0 + measured).clamp(148.0, 440.0).round();
            (card_w + pad2, card_h + pad2)
        }
        PinContent::Text { text, .. } => {
            if spec.is_masked {
                return ((340.0 * grow + pad2).round(), 132.0 + pad2);
            }
            let disp = truncate_display_text(text);
            let char_cnt = disp.chars().count();
            let line_cnt = disp.lines().count().max(1);
            let base_w = if char_cnt <= 36 && line_cnt == 1 {
                (gfx.measure_text_width(&disp, FontRole::Ui12) + 46.0).clamp(240.0, 360.0)
            } else if char_cnt <= 110 && line_cnt <= 3 {
                336.0
            } else {
                404.0
            };
            let card_w = (base_w * grow).clamp(240.0, 468.0).round();
            let measured = gfx.measure_text_height(&disp, FontRole::Ui12, card_w - 28.0);
            let card_h = (HEADER_H_DIP + 28.0 + measured).clamp(112.0, 420.0).round();
            (card_w + pad2, card_h + pad2)
        }
    }
}

fn min_dip_size_for(content: &PinContent) -> (f32, f32) {
    let pad2 = SHADOW_PAD * 2.0;
    match content {
        PinContent::Image { .. } => (100.0 + pad2, 72.0 + pad2),
        PinContent::Color { .. } => (180.0 + pad2, 112.0 + pad2),
        PinContent::Code { .. } | PinContent::Text { .. } => (188.0 + pad2, 102.0 + pad2),
    }
}

fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (u16, u8, u8) {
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

#[derive(Default, Clone, Copy)]
struct PinHitRects {
    close: RectF,
    copy: RectF,
    mask: Option<RectF>,
    scrollbar_track: Option<RectF>,
    scrollbar_thumb: Option<RectF>,
    body: RectF,
}

impl PinHitRects {
    fn is_interactive_control(&self, px: f32, py: f32) -> bool {
        if self.close.w > 0.0 && self.close.contains(px, py) {
            return true;
        }
        if self.copy.w > 0.0 && self.copy.contains(px, py) {
            return true;
        }
        if let Some(m) = self.mask {
            if m.contains(px, py) {
                return true;
            }
        }
        if let Some(t) = self.scrollbar_track {
            if t.contains(px, py) {
                return true;
            }
        }
        false
    }
}

struct PinWindowData {
    gfx: GfxContext,
    surface: Option<LayeredSurface>,
    thumbs: ThumbCache,
    bitmap: Option<ID2D1Bitmap>,
    spec: PinCardSpec,
    display_text: String,
    code_tokens: Vec<(u32, u32, CodeTokenKind)>,
    cached_layout: Option<crate::gfx::TextLayout>,
    cached_layout_w: f32,
    cached_layout_scale: f32,
    cached_layout_masked: bool,
    cached_layout_light: bool,
    layout_needs_sb: bool,
    context_menu_open: bool,
    content_height: f32,
    scroll_y: f32,
    max_scroll: f32,
    dragging_scrollbar: bool,
    drag_thumb_offset: f32,
    init_px_w: i32,
    init_px_h: i32,
    zoom: f32,
    text_zoom: f32,
    opacity: f32,
    hovered: bool,
    is_resizing: bool,
    is_moving_or_sizing: bool,
    copied_flash: bool,
    hover_pt: Option<(f32, f32)>,
    tracking_client: bool,
    tracking_nc: bool,
    hits: PinHitRects,
    monitor_dpi_scale: f32,
    dpi_scale: f32,
    last_zorder_fg: isize,
    last_zorder_fg_reasserts: u8,
    last_zorder_reassert_at: Instant,
}

impl PinWindowData {
    fn invalidate_layout(&mut self) {
        self.cached_layout = None;
    }

    fn raw_copy_text(&self) -> Option<&str> {
        match &self.spec.content {
            PinContent::Image { .. } => None,
            PinContent::Color { raw_text, .. } => Some(raw_text.as_str()),
            PinContent::Code { text } => Some(text.as_str()),
            PinContent::Text { text, .. } => Some(text.as_str()),
        }
    }

    fn effective_body_text(&self) -> &str {
        if self.spec.is_masked {
            if let Some(ref m) = self.spec.masked_text {
                return m.as_str();
            }
        }
        self.display_text.as_str()
    }

    fn is_code_mode(&self) -> bool {
        matches!(self.spec.content, PinContent::Code { .. }) && !self.spec.is_masked
    }

    fn master_alpha(&self) -> u8 {
        (self.opacity * 255.0).round().clamp(51.0, 255.0) as u8
    }

    fn ensure_text_layout(&mut self, rt: &ID2D1RenderTarget, max_w: f32) {
        let w = max_w.max(40.0);
        let scale = self.spec.effective_gfx_font_scales().0 * self.text_zoom;
        let need_rebuild = self.cached_layout.is_none()
            || (self.cached_layout_w - w).abs() > 0.75
            || (self.cached_layout_scale - scale).abs() > 0.005
            || self.cached_layout_masked != self.spec.is_masked
            || self.cached_layout_light != self.spec.spec.is_light;
        if !need_rebuild {
            return;
        }

        let is_mono = self.is_code_mode() || self.spec.is_masked;
        let base_pt = if is_mono { 11.5 } else { 12.5 };
        let font_px = (base_pt * scale).clamp(7.5, 30.0);
        let line_h = (font_px * if is_mono { 1.40 } else { 1.46 }).max(font_px + 3.0);
        let text = self.effective_body_text();

        unsafe {
            let family = if is_mono {
                w!("Cascadia Mono")
            } else {
                w!("Microsoft YaHei UI")
            };
            let Ok(fmt) = self.gfx.dwrite.CreateTextFormat(
                family,
                None,
                DWRITE_FONT_WEIGHT_REGULAR,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                font_px,
                w!("zh-CN"),
            ) else {
                return;
            };
            let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_EMERGENCY_BREAK);
            let _ = fmt.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, line_h, line_h * 0.78);
            let no_trim = DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_NONE,
                delimiter: 0,
                delimiterCount: 0,
            };
            let _ = fmt.SetTrimming(&no_trim, None);

            let wide: Vec<u16> = text.encode_utf16().collect();
            let Ok(layout) = self.gfx.dwrite.CreateTextLayout(&wide, &fmt, w, 100_000.0) else {
                return;
            };
            let _ = layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
            let _ = layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR);

            if self.is_code_mode() && !self.code_tokens.is_empty() {
                let ps = self.spec.spec;
                let mut brushes: Vec<(CodeTokenKind, ID2D1SolidColorBrush)> = Vec::new();
                for &(start, len, kind) in &self.code_tokens {
                    if len == 0 {
                        continue;
                    }
                    let col = match kind {
                        CodeTokenKind::Key => ps.code_key.with_alpha(255),
                        CodeTokenKind::Colon | CodeTokenKind::Brace => ps.code_brace.with_alpha(255),
                        CodeTokenKind::StringLit => ps.code_str.with_alpha(255),
                        CodeTokenKind::NumberOrKeyword => ps.code_num.with_alpha(255),
                        CodeTokenKind::Plain => ps.code_text.with_alpha(255),
                    };
                    let idx = if let Some(pos) = brushes.iter().position(|(k, _)| *k == kind) {
                        pos
                    } else if let Ok(nb) = rt.CreateSolidColorBrush(&d2d_color(col), None) {
                        brushes.push((kind, nb));
                        brushes.len() - 1
                    } else {
                        continue;
                    };
                    let range = DWRITE_TEXT_RANGE {
                        startPosition: start,
                        length: len,
                    };
                    let _ = layout.SetDrawingEffect(&brushes[idx].1, range);
                }
            }

            let mut metrics = DWRITE_TEXT_METRICS::default();
            if layout.GetMetrics(&mut metrics).is_ok() {
                self.content_height = metrics.height.max(line_h);
            } else {
                self.content_height = line_h;
            }
            self.cached_layout = Some(crate::gfx::TextLayout::from_raw(layout));
            self.cached_layout_w = w;
            self.cached_layout_scale = scale;
            self.cached_layout_masked = self.spec.is_masked;
            self.cached_layout_light = self.spec.spec.is_light;
        }
    }
}

/// Spawns a floating topmost resizable image pin window (legacy convenience wrapper).
pub fn spawn_pin_image_window(image_path: &Path) -> bool {
    if !image_path.exists() {
        return false;
    }
    spawn_pin_window(PinCardSpec {
        source_card_id: None,
        title: String::new(),
        badge_label: "图片".to_string(),
        content: PinContent::Image {
            path: image_path.to_path_buf(),
            orig_w: 0,
            orig_h: 0,
        },
        masked_text: None,
        is_masked: false,
        spec: get_spec("Dark"),
        lang: "zh-CN".to_string(),
        font_size_percent: 100,
        scale_mode: UiScaleMode::TextOnly,
        clip_suppressor: None,
    })
}

/// Spawns a floating topmost resizable pin window with true per-pixel alpha anti-aliased R-corners
/// for ANY non-file card (Image, Text, Code, Link, Color).
pub fn spawn_pin_window(mut spec: PinCardSpec) -> bool {
    let Ok(mut gfx) = GfxContext::new() else {
        return false;
    };
    gfx.apply_scale_mode(spec.font_size_percent, spec.scale_mode);

    unsafe {
        let Ok(hinst) = GetModuleHandleW(None) else {
            return false;
        };
        REGISTER_PIN_CLASS.call_once(|| {
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
                lpfnWndProc: Some(pin_wnd_proc),
                hInstance: hinst.into(),
                hCursor: LoadCursorW(None, IDC_SIZEALL).unwrap_or_default(),
                lpszClassName: PIN_CLASS_NAME,
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);
        });

        let mon = copybox_win::window_fx::get_target_monitor_bounds("FollowCursor");
        let monitor_dpi_scale = mon.dpi_scale_x.max(1.0) as f32;
        let dpi_scale = (monitor_dpi_scale * spec.effective_ui_zoom()).max(0.85);
        let work_w = (mon.work_rect.right - mon.work_rect.left).max(320);
        let work_h = (mon.work_rect.bottom - mon.work_rect.top).max(240);
        let max_w = (work_w as f32 * 0.72).max(240.0);
        let max_h = (work_h as f32 * 0.72).max(200.0);
        let shadow_px2 = (SHADOW_PAD * 2.0 * dpi_scale).round() as i32;

        let (win_w, win_h, init_zoom) = match &mut spec.content {
            PinContent::Image {
                path,
                orig_w,
                orig_h,
            } => {
                if !path.exists() {
                    return false;
                }
                let (iw, ih) = probe_image_size(&gfx, path).unwrap_or((420, 300));
                *orig_w = iw;
                *orig_h = ih;
                let fit_scale = ((max_w - shadow_px2 as f32) / iw as f32)
                    .min((max_h - shadow_px2 as f32) / ih as f32)
                    .min(1.0);
                let w = ((iw as f32 * fit_scale).round() as i32 + shadow_px2)
                    .max((108.0 * dpi_scale) as i32);
                let h = ((ih as f32 * fit_scale).round() as i32 + shadow_px2)
                    .max((80.0 * dpi_scale) as i32);
                (w, h, fit_scale)
            }
            _ => {
                let (dip_w, dip_h) = compute_initial_pin_dip_size(&gfx, &spec);
                let w = ((dip_w * dpi_scale).round() as i32).min(max_w as i32);
                let h = ((dip_h * dpi_scale).round() as i32).min(max_h as i32);
                (w, h, 1.0)
            }
        };

        // Gently stagger newly spawned pin windows so multiple pins never stack dead-center
        let open_count = ACTIVE_PINS.with(|list| list.borrow().len());
        let step_px = (26.0 * dpi_scale).round() as i32;
        let offset = ((open_count % 6) as i32) * step_px;
        let base_x = mon.work_rect.left + (work_w - win_w) / 2;
        let base_y = mon.work_rect.top + (work_h - win_h) / 2;
        let (cx, cy) =
            clamp_pin_rect_to_work_area(base_x + offset, base_y + offset, win_w, win_h, mon.work_rect, 8);

        let Ok(hwnd) = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            PIN_CLASS_NAME,
            w!("CopyBox Pin"),
            WS_POPUP,
            cx,
            cy,
            win_w,
            win_h,
            None,
            None,
            hinst,
            None,
        ) else {
            return false;
        };

        // Disable DWM rectangular chrome/rounding; our ULW_ALPHA LayeredSurface renders true
        // per-pixel anti-aliased R-corners + soft drop shadow identically on Win10 & Win11!
        copybox_win::window_fx::apply_window_backdrop(
            hwnd,
            "Default",
            !spec.spec.is_light,
            false,
        );

        let Ok(surface) = LayeredSurface::new(&gfx, win_w as u32, win_h as u32) else {
            let _ = DestroyWindow(hwnd);
            return false;
        };

        let bitmap = if let PinContent::Image { ref path, .. } = spec.content {
            let bmp = load_d2d_bitmap_scaled(&gfx.wic, surface.d2d_target(), path, 0)
                .map(|(b, _, _)| b);
            if bmp.is_none() {
                let _ = DestroyWindow(hwnd);
                return false;
            }
            bmp
        } else {
            None
        };

        let display_text = match &spec.content {
            PinContent::Code { text } | PinContent::Text { text, .. } => {
                truncate_display_text(text)
            }
            PinContent::Color { raw_text, .. } => raw_text.clone(),
            PinContent::Image { .. } => String::new(),
        };
        let code_tokens = if matches!(spec.content, PinContent::Code { .. }) {
            build_code_token_utf16_ranges(&display_text)
        } else {
            Vec::new()
        };
        let source_card_id = spec.source_card_id;

        let mut data = Box::new(PinWindowData {
            gfx,
            surface: Some(surface),
            thumbs: ThumbCache::new(),
            bitmap,
            spec,
            display_text,
            code_tokens,
            cached_layout: None,
            cached_layout_w: 0.0,
            cached_layout_scale: 0.0,
            cached_layout_masked: false,
            cached_layout_light: false,
            layout_needs_sb: false,
            context_menu_open: false,
            content_height: 0.0,
            scroll_y: 0.0,
            max_scroll: 0.0,
            dragging_scrollbar: false,
            drag_thumb_offset: 0.0,
            init_px_w: win_w,
            init_px_h: win_h,
            zoom: init_zoom,
            text_zoom: 1.0,
            opacity: 1.0,
            hovered: false,
            is_resizing: false,
            is_moving_or_sizing: false,
            copied_flash: false,
            hover_pt: None,
            tracking_client: false,
            tracking_nc: false,
            hits: PinHitRects::default(),
            monitor_dpi_scale,
            dpi_scale,
            last_zorder_fg: 0,
            last_zorder_fg_reasserts: 0,
            last_zorder_reassert_at: Instant::now() - Duration::from_secs(10),
        });

        // Paint & commit the initial ULW_ALPHA frame BEFORE ShowWindow so frame 0 has crisp R-corners
        render_and_present_pin(hwnd, &mut data, Some(POINT { x: cx, y: cy }), false);

        set_window_long_ptr(hwnd, GWLP_USERDATA, Box::into_raw(data) as isize);
        ACTIVE_PINS.with(|list| {
            list.borrow_mut().push(ActivePinEntry {
                hwnd,
                source_card_id,
            });
        });

        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetTimer(hwnd, TIMER_TOPMOST_GUARD, 250, None);
        true
    }
}

/// Closes any floating pin windows displaying a burned/deleted clipboard card.
pub fn close_pin_windows_for_card(card_id: i64) {
    let hwnds: Vec<HWND> = ACTIVE_PINS.with(|list| {
        list.borrow()
            .iter()
            .filter(|e| e.source_card_id == Some(card_id))
            .map(|e| e.hwnd)
            .collect()
    });
    unsafe {
        for h in hwnds {
            if IsWindow(h).as_bool() {
                let _ = DestroyWindow(h);
            }
        }
    }
}

/// Closes all open floating pin windows (called cleanly on application exit).
pub fn close_all_pin_windows() {
    let hwnds: Vec<HWND> = ACTIVE_PINS.with(|list| list.borrow().iter().map(|e| e.hwnd).collect());
    unsafe {
        for h in hwnds {
            if IsWindow(h).as_bool() {
                let _ = DestroyWindow(h);
            }
        }
    }
}

/// Synchronizes theme palette, font/UI scaling mode, and language across all currently open pin windows.
pub fn refresh_all_pin_window_themes(
    spec: PaletteSpec,
    font_size_percent: i32,
    scale_mode: UiScaleMode,
    lang: &str,
) {
    let hwnds: Vec<HWND> = ACTIVE_PINS.with(|list| list.borrow().iter().map(|e| e.hwnd).collect());
    unsafe {
        for h in hwnds {
            if !IsWindow(h).as_bool() {
                continue;
            }
            if let Some(d) = get_pin_data(h) {
                d.spec.spec = spec;
                d.spec.font_size_percent = font_size_percent;
                d.spec.scale_mode = scale_mode;
                d.spec.lang = lang.to_string();
                d.gfx.apply_scale_mode(d.spec.font_size_percent, d.spec.scale_mode);
                d.dpi_scale = (d.monitor_dpi_scale * d.spec.effective_ui_zoom()).max(0.85);
                d.invalidate_layout();
                copybox_win::window_fx::apply_window_backdrop(h, "Default", !spec.is_light, false);
                // Keep each pinned window's physical frame fixed on screen while reflowing internal UI & text
                render_and_present_pin(h, d, None, false);
            }
        }
    }
}

fn build_code_token_utf16_ranges(text: &str) -> Vec<(u32, u32, CodeTokenKind)> {
    let tokens = tokenize_code_with_limit(text, MAX_DISPLAY_CHARS);
    let mut out = Vec::with_capacity(tokens.len());
    let mut pos = 0u32;
    for tk in tokens {
        let len16 = tk.text.encode_utf16().count() as u32;
        if len16 > 0 {
            out.push((pos, len16, tk.kind));
            pos = pos.saturating_add(len16);
        }
    }
    out
}

fn probe_image_size(gfx: &GfxContext, path: &Path) -> Option<(u32, u32)> {
    crate::gfx::probe_wic_image_dimensions(&gfx.wic, path)
}

unsafe fn get_pin_data(hwnd: HWND) -> Option<&'static mut PinWindowData> {
    let ptr = get_window_long_ptr(hwnd, GWLP_USERDATA) as *mut PinWindowData;
    if ptr.is_null() {
        None
    } else {
        Some(&mut *ptr)
    }
}

unsafe fn cursor_inside_window(hwnd: HWND) -> bool {
    let mut pt = POINT::default();
    let mut wr = RECT::default();
    if GetCursorPos(&mut pt).is_ok() && GetWindowRect(hwnd, &mut wr).is_ok() {
        pt.x >= wr.left && pt.x < wr.right && pt.y >= wr.top && pt.y < wr.bottom
    } else {
        false
    }
}

unsafe fn trigger_copy_from_pin(hwnd: HWND, d: &mut PinWindowData) {
    if let Some(ref sup) = d.spec.clip_suppressor {
        sup.suppress_internal(1800);
    }
    let ok = match &d.spec.content {
        PinContent::Image { path, .. } => set_clipboard_image_file(path).is_some(),
        _ => d.raw_copy_text().map(set_clipboard_text).unwrap_or(false),
    };
    if ok {
        d.copied_flash = true;
        let _ = SetTimer(hwnd, TIMER_COPIED_FLASH, 1250, None);
        render_and_present_pin(hwnd, d, None, false);
    }
}

/// Clamps a pin window rectangle `(left, top, width, height)` inside the given monitor work area
/// with a small breathing margin, safely supporting multi-monitor negative coordinates.
pub fn clamp_pin_rect_to_work_area(
    left: i32,
    top: i32,
    w: i32,
    h: i32,
    work_rect: RECT,
    margin: i32,
) -> (i32, i32) {
    let min_x = work_rect.left + margin;
    let max_x = (work_rect.right - w - margin).max(min_x);
    let min_y = work_rect.top + margin;
    let max_y = (work_rect.bottom - h - margin).max(min_y);
    (left.clamp(min_x, max_x), top.clamp(min_y, max_y))
}

unsafe fn apply_image_zoom(hwnd: HWND, d: &mut PinWindowData, next_zoom: f32) {
    let PinContent::Image { orig_w, orig_h, .. } = d.spec.content else {
        return;
    };
    let mut wr = RECT::default();
    let has_wr = GetWindowRect(hwnd, &mut wr).is_ok();
    let center = if has_wr {
        POINT {
            x: (wr.left + wr.right) / 2,
            y: (wr.top + wr.bottom) / 2,
        }
    } else {
        copybox_win::window_fx::get_cursor_pos().unwrap_or(POINT { x: 400, y: 300 })
    };
    let mon = copybox_win::window_fx::get_monitor_bounds_at_point(center);
    let max_w = ((mon.work_rect.right - mon.work_rect.left) as f32 * 0.92).max(240.0) as i32;
    let max_h = ((mon.work_rect.bottom - mon.work_rect.top) as f32 * 0.92).max(200.0) as i32;
    let (min_dw, min_dh) = min_dip_size_for(&d.spec.content);
    let min_w = (min_dw * d.dpi_scale).round() as i32;
    let min_h = (min_dh * d.dpi_scale).round() as i32;
    let shadow_px2 = (SHADOW_PAD * 2.0 * d.dpi_scale).round() as i32;

    let z = next_zoom.clamp(0.20, 4.0);
    let aspect = orig_w as f32 / orig_h.max(1) as f32;
    let inner_min_w = (min_w - shadow_px2).max(60);
    let inner_min_h = (min_h - shadow_px2).max(48);
    let inner_max_w = (max_w - shadow_px2).max(inner_min_w);
    let inner_max_h = (max_h - shadow_px2).max(inner_min_h);

    let mut iw = ((orig_w as f32 * z).round() as i32).clamp(inner_min_w, inner_max_w);
    let mut ih = (iw as f32 / aspect).round() as i32;
    if ih > inner_max_h {
        ih = inner_max_h;
        iw = ((ih as f32 * aspect).round() as i32).clamp(inner_min_w, inner_max_w);
    } else if ih < inner_min_h {
        ih = inner_min_h;
        iw = ((ih as f32 * aspect).round() as i32).clamp(inner_min_w, inner_max_w);
    }
    d.zoom = iw as f32 / orig_w.max(1) as f32;
    let nw = iw + shadow_px2;
    let nh = ih + shadow_px2;

    if has_wr {
        let (nx, ny) = clamp_pin_rect_to_work_area(
            center.x - nw / 2,
            center.y - nh / 2,
            nw,
            nh,
            mon.work_rect,
            8,
        );
        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            nx,
            ny,
            nw,
            nh,
            SWP_NOACTIVATE | SWP_NOZORDER,
        );
        render_and_present_pin(hwnd, d, Some(POINT { x: nx, y: ny }), false);
    } else {
        render_and_present_pin(hwnd, d, None, false);
    }
}

unsafe fn reset_pin_size_and_zoom(hwnd: HWND, d: &mut PinWindowData) {
    d.text_zoom = 1.0;
    d.opacity = 1.0;
    d.scroll_y = 0.0;
    if let PinContent::Image { orig_w, .. } = d.spec.content {
        if orig_w > 0 {
            let shadow_px2 = (SHADOW_PAD * 2.0 * d.dpi_scale).round() as i32;
            let inner_w = (d.init_px_w - shadow_px2).max(1) as f32;
            d.zoom = (inner_w / orig_w as f32).clamp(0.10, 8.0);
        }
    }
    d.invalidate_layout();

    let mut wr = RECT::default();
    if GetWindowRect(hwnd, &mut wr).is_ok() {
        let center = POINT {
            x: (wr.left + wr.right) / 2,
            y: (wr.top + wr.bottom) / 2,
        };
        let mon = copybox_win::window_fx::get_monitor_bounds_at_point(center);
        let nw = d.init_px_w.max(108);
        let nh = d.init_px_h.max(80);
        let (nx, ny) = clamp_pin_rect_to_work_area(
            center.x - nw / 2,
            center.y - nh / 2,
            nw,
            nh,
            mon.work_rect,
            8,
        );
        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            nx,
            ny,
            nw,
            nh,
            SWP_NOACTIVATE | SWP_NOZORDER,
        );
        render_and_present_pin(hwnd, d, Some(POINT { x: nx, y: ny }), false);
    } else {
        render_and_present_pin(hwnd, d, None, false);
    }
}

const PIN_CMD_COPY: u32 = 1;
const PIN_CMD_TOGGLE_MASK: u32 = 2;
const PIN_CMD_OPACITY_100: u32 = 10;
const PIN_CMD_OPACITY_85: u32 = 11;
const PIN_CMD_OPACITY_65: u32 = 12;
const PIN_CMD_OPACITY_45: u32 = 13;
const PIN_CMD_RESET: u32 = 20;
const PIN_CMD_CLOSE: u32 = 99;

unsafe fn show_pin_context_menu(hwnd: HWND) {
    if popup_menu::is_active() {
        return;
    }
    let Some(d) = get_pin_data(hwnd) else {
        return;
    };
    let lang = d.spec.lang.clone();
    let has_mask = d.spec.masked_text.is_some();
    let is_masked = d.spec.is_masked;
    let cur_op = (d.opacity * 100.0).round() as i32;
    let th = ThemeRuntime::from_spec(d.spec.spec, "Default", 0.98);
    let font_pct = d.spec.font_size_percent;
    let scale_mode = d.spec.scale_mode;
    let ui_zoom = d.spec.effective_ui_zoom();
    d.context_menu_open = true;
    // End mutable reference to `PinWindowData` BEFORE creating modal popup so `WM_DESTROY`
    // (e.g. triggered by burn-after-reading timer during the modal loop) can NEVER cause UAF!
    let Ok(mut menu_gfx) = GfxContext::new() else {
        d.context_menu_open = false;
        return;
    };
    menu_gfx.apply_scale_mode(font_pct, scale_mode);

    let mut entries = vec![PopupMenuEntry::Item(
        PopupMenuItem::new(PIN_CMD_COPY, tr(&lang, "PinMenuCopy"))
            .icon(IconKind::Copy)
            .shortcut("Ctrl+C"),
    )];
    if has_mask {
        entries.push(PopupMenuEntry::Item(
            PopupMenuItem::new(
                PIN_CMD_TOGGLE_MASK,
                tr(&lang, if is_masked { "PinMenuReveal" } else { "PinMenuMask" }),
            )
            .icon(IconKind::Eye),
        ));
    }
    entries.push(PopupMenuEntry::Separator);
    let opacity_sub = vec![
        PopupMenuEntry::Item(
            PopupMenuItem::new(PIN_CMD_OPACITY_100, "100%").checked(cur_op >= 93),
        ),
        PopupMenuEntry::Item(
            PopupMenuItem::new(PIN_CMD_OPACITY_85, "85%").checked((75..93).contains(&cur_op)),
        ),
        PopupMenuEntry::Item(
            PopupMenuItem::new(PIN_CMD_OPACITY_65, "65%").checked((55..75).contains(&cur_op)),
        ),
        PopupMenuEntry::Item(
            PopupMenuItem::new(PIN_CMD_OPACITY_45, "45%").checked(cur_op < 55),
        ),
    ];
    entries.push(PopupMenuEntry::Item(
        PopupMenuItem::new(0, tr(&lang, "PinMenuOpacity"))
            .icon(IconKind::Sun)
            .submenu(opacity_sub),
    ));
    entries.push(PopupMenuEntry::Item(
        PopupMenuItem::new(PIN_CMD_RESET, tr(&lang, "PinMenuReset"))
            .icon(IconKind::LayoutSwitch)
            .shortcut("Ctrl+0"),
    ));
    entries.push(PopupMenuEntry::Separator);
    entries.push(PopupMenuEntry::Item(
        PopupMenuItem::new(PIN_CMD_CLOSE, tr(&lang, "PinMenuClose"))
            .icon(IconKind::Close)
            .danger(true)
            .shortcut("Esc"),
    ));

    // Pass stack-owned `menu_gfx` (independent of `PinWindowData`'s lifetime) and re-check `IsWindow`.
    let choice = show_themed_popup_menu_with_theme_zoom(
        &menu_gfx,
        th,
        ui_zoom,
        None,
        entries,
        PopupPlacement::CursorStandard,
    );
    if !IsWindow(hwnd).as_bool() {
        return;
    }
    let Some(d) = get_pin_data(hwnd) else {
        return;
    };
    d.context_menu_open = false;
    match choice {
        Some(PIN_CMD_COPY) => trigger_copy_from_pin(hwnd, d),
        Some(PIN_CMD_TOGGLE_MASK) => {
            if d.spec.masked_text.is_some() {
                d.spec.is_masked = !d.spec.is_masked;
                d.scroll_y = 0.0;
                d.invalidate_layout();
                render_and_present_pin(hwnd, d, None, false);
            }
        }
        Some(PIN_CMD_OPACITY_100) => {
            d.opacity = 1.0;
            render_and_present_pin(hwnd, d, None, false);
        }
        Some(PIN_CMD_OPACITY_85) => {
            d.opacity = 0.85;
            render_and_present_pin(hwnd, d, None, false);
        }
        Some(PIN_CMD_OPACITY_65) => {
            d.opacity = 0.65;
            render_and_present_pin(hwnd, d, None, false);
        }
        Some(PIN_CMD_OPACITY_45) => {
            d.opacity = 0.45;
            render_and_present_pin(hwnd, d, None, false);
        }
        Some(PIN_CMD_RESET) => reset_pin_size_and_zoom(hwnd, d),
        Some(PIN_CMD_CLOSE) => {
            let _ = DestroyWindow(hwnd);
        }
        _ => {}
    }
}

unsafe extern "system" fn pin_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_GETMINMAXINFO => {
            if let Some(d) = get_pin_data(hwnd) {
                let mmi = &mut *(lparam.0 as *mut MINMAXINFO);
                let (min_dw, min_dh) = min_dip_size_for(&d.spec.content);
                let mon = copybox_win::window_fx::get_monitor_bounds_for_window(hwnd);
                let max_w =
                    ((mon.work_rect.right - mon.work_rect.left) as f32 * 0.94).max(320.0) as i32;
                let max_h =
                    ((mon.work_rect.bottom - mon.work_rect.top) as f32 * 0.94).max(240.0) as i32;
                mmi.ptMinTrackSize.x = ((min_dw * d.dpi_scale).round() as i32).min(max_w);
                mmi.ptMinTrackSize.y = ((min_dh * d.dpi_scale).round() as i32).min(max_h);
                mmi.ptMaxTrackSize.x = max_w;
                mmi.ptMaxTrackSize.y = max_h;
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_NCHITTEST => {
            if let Some(d) = get_pin_data(hwnd) {
                let mut pt = POINT {
                    x: (lparam.0 & 0xFFFF) as i16 as i32,
                    y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
                };
                if ScreenToClient(hwnd, &mut pt).as_bool() {
                    let mut rc = RECT::default();
                    if GetClientRect(hwnd, &mut rc).is_ok() {
                        let dip_w = (rc.right - rc.left).max(1) as f32 / d.dpi_scale;
                        let dip_h = (rc.bottom - rc.top).max(1) as f32 / d.dpi_scale;
                        let px = pt.x as f32 / d.dpi_scale;
                        let py = pt.y as f32 / d.dpi_scale;
                        if d.hits.is_interactive_control(px, py) {
                            return LRESULT(HTCLIENT as isize);
                        }
                        let zone = compute_nchittest_zone(px, py, dip_w, dip_h);
                        return LRESULT(zone);
                    }
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_SETCURSOR => {
            let hit = (lparam.0 & 0xFFFF) as u16 as u32;
            if hit == HTCLIENT {
                if let Some(d) = get_pin_data(hwnd) {
                    let mut pt = POINT::default();
                    let over_btn = GetCursorPos(&mut pt).is_ok()
                        && ScreenToClient(hwnd, &mut pt).as_bool()
                        && {
                            let px = pt.x as f32 / d.dpi_scale;
                            let py = pt.y as f32 / d.dpi_scale;
                            d.hits.close.contains(px, py)
                                || d.hits.copy.contains(px, py)
                                || d.hits.mask.map(|m| m.contains(px, py)).unwrap_or(false)
                        };
                    let over_sb = !over_btn
                        && d.hits
                            .scrollbar_track
                            .map(|t| {
                                let px = pt.x as f32 / d.dpi_scale;
                                let py = pt.y as f32 / d.dpi_scale;
                                t.contains(px, py)
                            })
                            .unwrap_or(false);
                    let cid = if over_btn {
                        IDC_HAND
                    } else if over_sb {
                        IDC_ARROW
                    } else {
                        IDC_SIZEALL
                    };
                    if let Ok(cur) = LoadCursorW(None, cid) {
                        SetCursor(cur);
                        return LRESULT(1);
                    }
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_ENTERSIZEMOVE => {
            if let Some(d) = get_pin_data(hwnd) {
                d.is_moving_or_sizing = true;
            }
            LRESULT(0)
        }
        WM_SIZING => {
            if let Some(d) = get_pin_data(hwnd) {
                d.is_resizing = true;
                d.is_moving_or_sizing = true;
                let edge = wparam.0 as u32;
                let rect = &mut *(lparam.0 as *mut RECT);
                let (min_dw, min_dh) = min_dip_size_for(&d.spec.content);
                let min_w = (min_dw * d.dpi_scale).round() as i32;
                let min_h = (min_dh * d.dpi_scale).round() as i32;
                let mon = copybox_win::window_fx::get_monitor_bounds_for_window(hwnd);
                let max_w =
                    ((mon.work_rect.right - mon.work_rect.left) as f32 * 0.94).max(320.0) as i32;
                let max_h =
                    ((mon.work_rect.bottom - mon.work_rect.top) as f32 * 0.94).max(240.0) as i32;
                let shift_down = (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
                let aspect_lock = match d.spec.content {
                    PinContent::Image { orig_w, orig_h, .. } if !shift_down && orig_h > 0 => {
                        Some(orig_w as f32 / orig_h as f32)
                    }
                    _ => None,
                };
                if aspect_lock.is_some() {
                    let sp = (SHADOW_PAD * d.dpi_scale).round() as i32;
                    let mut inner = RECT {
                        left: rect.left + sp,
                        top: rect.top + sp,
                        right: rect.right - sp,
                        bottom: rect.bottom - sp,
                    };
                    adjust_sizing_rect(
                        edge,
                        &mut inner,
                        aspect_lock,
                        (min_w - sp * 2).max(60),
                        (min_h - sp * 2).max(48),
                        (max_w - sp * 2).max(100),
                        (max_h - sp * 2).max(80),
                    );
                    rect.left = inner.left - sp;
                    rect.top = inner.top - sp;
                    rect.right = inner.right + sp;
                    rect.bottom = inner.bottom + sp;
                } else {
                    adjust_sizing_rect(edge, rect, None, min_w, min_h, max_w, max_h);
                }
                return LRESULT(1);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_EXITSIZEMOVE => {
            if let Some(d) = get_pin_data(hwnd) {
                d.is_moving_or_sizing = false;
                if d.is_resizing {
                    d.is_resizing = false;
                    // Compact backing DIB to exact settled dimensions to keep RAM minimal
                    render_and_present_pin(hwnd, d, None, false);
                }
            }
            LRESULT(0)
        }
        WM_SIZE => {
            if let Some(d) = get_pin_data(hwnd) {
                let mut rc = RECT::default();
                if GetClientRect(hwnd, &mut rc).is_ok() {
                    let w = (rc.right - rc.left).max(1) as u32;
                    let shadow_px2 = (SHADOW_PAD * 2.0 * d.dpi_scale).round() as u32;
                    if let PinContent::Image { orig_w, .. } = d.spec.content {
                        if orig_w > 0 {
                            let inner_w = w.saturating_sub(shadow_px2).max(1);
                            d.zoom = (inner_w as f32 / orig_w as f32).clamp(0.10, 8.0);
                        }
                    }
                    render_and_present_pin(hwnd, d, None, d.is_resizing);
                }
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            if let Some(d) = get_pin_data(hwnd) {
                let new_dpi = (wparam.0 & 0xFFFF) as u16 as f32;
                if new_dpi >= 96.0 {
                    let old_scale = d.dpi_scale.max(0.85);
                    let new_mon = (new_dpi / 96.0).max(1.0);
                    let new_scale = (new_mon * d.spec.effective_ui_zoom()).max(0.85);
                    let ratio = new_scale / old_scale;
                    d.init_px_w = ((d.init_px_w as f32) * ratio).round().max(108.0) as i32;
                    d.init_px_h = ((d.init_px_h as f32) * ratio).round().max(80.0) as i32;
                    d.monitor_dpi_scale = new_mon;
                    d.dpi_scale = new_scale;
                    d.invalidate_layout();
                }
            }
            let suggested = &*(lparam.0 as *const RECT);
            // SetWindowPos synchronously triggers WM_SIZE which re-renders cleanly at the new DPI once.
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                suggested.left,
                suggested.top,
                (suggested.right - suggested.left).max(108),
                (suggested.bottom - suggested.top).max(80),
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if let Some(d) = get_pin_data(hwnd) {
                let px = (lparam.0 & 0xFFFF) as i16 as f32 / d.dpi_scale;
                let py = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / d.dpi_scale;
                if d.dragging_scrollbar {
                    if let (Some(track), Some(thumb)) =
                        (d.hits.scrollbar_track, d.hits.scrollbar_thumb)
                    {
                        let travel = (track.h - thumb.h).max(1.0);
                        let rel = (py - track.y - d.drag_thumb_offset).clamp(0.0, travel);
                        d.scroll_y = (rel / travel) * d.max_scroll;
                        render_and_present_pin(hwnd, d, None, false);
                    }
                    return LRESULT(0);
                }
                if !d.tracking_client {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    let _ = TrackMouseEvent(&mut tme);
                    d.tracking_client = true;
                }
                let prev_hover = d.hovered;
                let prev_btn_hover = d.hover_pt.map(|(ox, oy)| {
                    (
                        d.hits.close.contains(ox, oy),
                        d.hits.copy.contains(ox, oy),
                        d.hits.mask.map(|m| m.contains(ox, oy)).unwrap_or(false),
                    )
                });
                let cur_btn_hover = Some((
                    d.hits.close.contains(px, py),
                    d.hits.copy.contains(px, py),
                    d.hits.mask.map(|m| m.contains(px, py)).unwrap_or(false),
                ));
                d.hovered = true;
                d.hover_pt = Some((px, py));
                if !prev_hover || prev_btn_hover != cur_btn_hover {
                    render_and_present_pin(hwnd, d, None, false);
                }
            }
            LRESULT(0)
        }
        WM_NCMOUSEMOVE => {
            if let Some(d) = get_pin_data(hwnd) {
                if !d.tracking_nc {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE | TME_NONCLIENT,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    let _ = TrackMouseEvent(&mut tme);
                    d.tracking_nc = true;
                }
                if !d.hovered || d.hover_pt.is_some() {
                    d.hovered = true;
                    d.hover_pt = None;
                    render_and_present_pin(hwnd, d, None, false);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_MOUSELEAVE => {
            if let Some(d) = get_pin_data(hwnd) {
                d.tracking_client = false;
                d.hover_pt = None;
                if !cursor_inside_window(hwnd) && !d.is_resizing && !d.dragging_scrollbar {
                    d.hovered = false;
                }
                render_and_present_pin(hwnd, d, None, false);
            }
            LRESULT(0)
        }
        WM_NCMOUSELEAVE => {
            if let Some(d) = get_pin_data(hwnd) {
                d.tracking_nc = false;
                if !cursor_inside_window(hwnd) && !d.is_resizing && !d.dragging_scrollbar {
                    d.hovered = false;
                    d.hover_pt = None;
                    render_and_present_pin(hwnd, d, None, false);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let mut should_destroy = false;
            if let Some(d) = get_pin_data(hwnd) {
                let px = (lparam.0 & 0xFFFF) as i16 as f32 / d.dpi_scale;
                let py = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / d.dpi_scale;
                if d.hits.close.w > 0.0 && d.hits.close.contains(px, py) {
                    should_destroy = true;
                } else if d.hits.copy.w > 0.0 && d.hits.copy.contains(px, py) {
                    trigger_copy_from_pin(hwnd, d);
                    return LRESULT(0);
                } else if let Some(mr) = d.hits.mask {
                    if mr.contains(px, py) {
                        d.spec.is_masked = !d.spec.is_masked;
                        d.scroll_y = 0.0;
                        d.invalidate_layout();
                        render_and_present_pin(hwnd, d, None, false);
                        return LRESULT(0);
                    }
                }
                if !should_destroy {
                    if let (Some(track), Some(thumb)) = (d.hits.scrollbar_track, d.hits.scrollbar_thumb)
                    {
                        if track.contains(px, py) && d.max_scroll > 0.5 {
                            d.dragging_scrollbar = true;
                            if thumb.contains(px, py) {
                                d.drag_thumb_offset = py - thumb.y;
                            } else {
                                d.drag_thumb_offset = thumb.h * 0.5;
                                let travel = (track.h - thumb.h).max(1.0);
                                let rel = (py - track.y - d.drag_thumb_offset).clamp(0.0, travel);
                                d.scroll_y = (rel / travel) * d.max_scroll;
                            }
                            let _ = SetCapture(hwnd);
                            render_and_present_pin(hwnd, d, None, false);
                            return LRESULT(0);
                        }
                    }
                }
            }
            if should_destroy {
                let _ = DestroyWindow(hwnd);
                return LRESULT(0);
            }
            let _ = ReleaseCapture();
            let _ = SendMessageW(hwnd, WM_NCLBUTTONDOWN, WPARAM(HTCAPTION as usize), LPARAM(0));
            LRESULT(0)
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED => {
            if let Some(d) = get_pin_data(hwnd) {
                if d.dragging_scrollbar {
                    d.dragging_scrollbar = false;
                    if msg == WM_LBUTTONUP {
                        let _ = ReleaseCapture();
                    }
                    render_and_present_pin(hwnd, d, None, false);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => {
            if let Some(d) = get_pin_data(hwnd) {
                let px = (lparam.0 & 0xFFFF) as i16 as f32 / d.dpi_scale;
                let py = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / d.dpi_scale;
                if d.hits.is_interactive_control(px, py) {
                    return LRESULT(0);
                }
            }
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            show_pin_context_menu(hwnd);
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            if vk == VK_ESCAPE.0 {
                let _ = DestroyWindow(hwnd);
                return LRESULT(0);
            }
            if let Some(d) = get_pin_data(hwnd) {
                let ctrl_down = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                if ctrl_down && vk == b'C' as u16 {
                    trigger_copy_from_pin(hwnd, d);
                    return LRESULT(0);
                }
                if ctrl_down && (vk == VK_OEM_PLUS.0 || vk == VK_ADD.0) {
                    if d.spec.content.is_image() {
                        apply_image_zoom(hwnd, d, d.zoom * 1.12);
                    } else {
                        d.text_zoom = (d.text_zoom + 0.10).clamp(0.75, 2.0);
                        d.invalidate_layout();
                        render_and_present_pin(hwnd, d, None, false);
                    }
                    return LRESULT(0);
                }
                if ctrl_down && (vk == VK_OEM_MINUS.0 || vk == VK_SUBTRACT.0) {
                    if d.spec.content.is_image() {
                        apply_image_zoom(hwnd, d, d.zoom * 0.89);
                    } else {
                        d.text_zoom = (d.text_zoom - 0.10).clamp(0.75, 2.0);
                        d.invalidate_layout();
                        render_and_present_pin(hwnd, d, None, false);
                    }
                    return LRESULT(0);
                }
                if ctrl_down && (vk == b'0' as u16 || vk == VK_NUMPAD0.0) {
                    reset_pin_size_and_zoom(hwnd, d);
                    return LRESULT(0);
                }
                if !d.spec.content.is_image() && d.max_scroll > 0.5 {
                    let page = (d.hits.body.h * 0.85).max(48.0);
                    let next = match vk {
                        x if x == VK_DOWN.0 => Some(d.scroll_y + 32.0),
                        x if x == VK_UP.0 => Some(d.scroll_y - 32.0),
                        x if x == VK_NEXT.0 => Some(d.scroll_y + page),
                        x if x == VK_PRIOR.0 => Some(d.scroll_y - page),
                        x if x == VK_HOME.0 => Some(0.0),
                        x if x == VK_END.0 => Some(d.max_scroll),
                        _ => None,
                    };
                    if let Some(sy) = next {
                        d.scroll_y = sy.clamp(0.0, d.max_scroll);
                        render_and_present_pin(hwnd, d, None, false);
                        return LRESULT(0);
                    }
                }
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            if let Some(d) = get_pin_data(hwnd) {
                let delta = ((wparam.0 >> 16) as i16) as f32 / 120.0;
                let ctrl_down = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                let shift_down = (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
                if ctrl_down {
                    d.opacity = (d.opacity + delta * 0.08).clamp(0.20, 1.0);
                    render_and_present_pin(hwnd, d, None, false);
                } else if d.spec.content.is_image() {
                    let next_zoom = d.zoom * if delta > 0.0 { 1.1 } else { 0.9 };
                    apply_image_zoom(hwnd, d, next_zoom);
                } else if shift_down {
                    d.text_zoom = (d.text_zoom + delta * 0.10).clamp(0.75, 2.0);
                    d.invalidate_layout();
                    render_and_present_pin(hwnd, d, None, false);
                } else if d.max_scroll > 0.5 {
                    d.scroll_y = (d.scroll_y - delta * 44.0).clamp(0.0, d.max_scroll);
                    render_and_present_pin(hwnd, d, None, false);
                }
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_COPIED_FLASH {
                let _ = KillTimer(hwnd, TIMER_COPIED_FLASH);
                if let Some(d) = get_pin_data(hwnd) {
                    d.copied_flash = false;
                    render_and_present_pin(hwnd, d, None, false);
                }
                return LRESULT(0);
            }
            if wparam.0 == TIMER_TOPMOST_GUARD {
                if let Some(d) = get_pin_data(hwnd) {
                    if !d.context_menu_open
                        && !d.is_resizing
                        && !d.is_moving_or_sizing
                        && !d.dragging_scrollbar
                        && !popup_menu::is_active()
                    {
                        let cur_fg = GetForegroundWindow();
                        let cur_fg_raw = cur_fg.0 as isize;
                        let self_raw = hwnd.0 as isize;
                        let self_pid = is_same_process_hwnd(cur_fg);
                        let is_tb = is_taskbar_window(cur_fg);
                        if cur_fg_raw == 0 || cur_fg_raw == self_raw || self_pid || is_tb {
                            if cur_fg_raw == self_raw || self_pid {
                                d.last_zorder_fg = cur_fg_raw;
                                d.last_zorder_fg_reasserts = 0;
                            }
                            return LRESULT(0);
                        }
                        let elapsed_ms = d.last_zorder_reassert_at.elapsed().as_millis();
                        if cur_fg_raw == d.last_zorder_fg
                            && (d.last_zorder_fg_reasserts >= 2
                                || (d.last_zorder_fg_reasserts == 1 && elapsed_ms < 150))
                        {
                            return LRESULT(0);
                        }
                        let covered = is_external_window_covering(hwnd, cur_fg).is_some();
                        if eval_topmost_reassert_needed(
                            cur_fg_raw,
                            self_raw,
                            false,
                            false,
                            covered,
                            &mut d.last_zorder_fg,
                            &mut d.last_zorder_fg_reasserts,
                            elapsed_ms,
                        ) == TopmostGuardAction::Reassert
                        {
                            d.last_zorder_reassert_at = Instant::now();
                            let _ = SetWindowPos(
                                hwnd,
                                HWND_TOPMOST,
                                0,
                                0,
                                0,
                                0,
                                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                            );
                        }
                    }
                }
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_DESTROY => {
            let _ = KillTimer(hwnd, TIMER_COPIED_FLASH);
            let _ = KillTimer(hwnd, TIMER_TOPMOST_GUARD);
            ACTIVE_PINS.with(|list| {
                list.borrow_mut().retain(|e| e.hwnd != hwnd);
            });
            let ptr = get_window_long_ptr(hwnd, GWLP_USERDATA) as *mut PinWindowData;
            if !ptr.is_null() {
                set_window_long_ptr(hwnd, GWLP_USERDATA, 0);
                // Drop D2D layout, bitmap, thumbs, and LayeredSurface cleanly to reclaim VRAM/RAM.
                // Also dismiss any active popup menu spawned by this pin window immediately.
                let mut boxed = Box::from_raw(ptr);
                if boxed.context_menu_open {
                    popup_menu::dismiss_active_popup_menu();
                }
                boxed.cached_layout = None;
                boxed.bitmap = None;
                boxed.thumbs.clear();
                boxed.surface = None;
                drop(boxed);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn draw_resize_grip(c: &Canvas<'_>, card_r: RectF, col: Rgba, shadow: Option<Rgba>) {
    // Crisp 3-bar diagonal grip inset cleanly inside the rounded bottom-right curve
    let pad = 6.0;
    let right = card_r.x + card_r.w - pad;
    let bottom = card_r.y + card_r.h - pad;
    let offsets = [3.5f32, 7.0, 10.5];
    for off in offsets {
        let x1 = right - off;
        let y1 = bottom;
        let x2 = right;
        let y2 = bottom - off;
        if let Some(sh) = shadow {
            c.draw_line(x1 + 0.7, y1 + 0.7, x2 + 0.7, y2 + 0.7, 1.3, sh);
        }
        c.draw_line(x1, y1, x2, y2, 1.2, col);
    }
}

fn draw_pin_action_btn(
    c: &Canvas<'_>,
    r: RectF,
    icon: IconKind,
    bg: Rgba,
    bg_hover: Rgba,
    fg: Rgba,
    fg_hover: Rgba,
    hovered: bool,
    circular: bool,
) {
    let rad = if circular { r.w * 0.5 } else { 5.0 };
    c.fill_rounded(r, rad, if hovered { bg_hover } else { bg });
    draw_icon(c, icon, r.inset(4.5), if hovered { fg_hover } else { fg });
}

fn compute_card_rect(dip_w: f32, dip_h: f32) -> RectF {
    RectF::new(
        SHADOW_PAD,
        SHADOW_PAD,
        (dip_w - SHADOW_PAD * 2.0).max(40.0),
        (dip_h - SHADOW_PAD * 2.0).max(40.0),
    )
}

fn compute_body_and_text_box(
    card_r: RectF,
    is_code: bool,
    is_masked: bool,
) -> (RectF, RectF) {
    let body_r = RectF::new(
        card_r.x + 10.0,
        card_r.y + HEADER_H_DIP + 8.0,
        (card_r.w - 20.0).max(30.0),
        (card_r.h - HEADER_H_DIP - 16.0).max(24.0),
    );
    let content_box = if is_code {
        body_r.inset(7.0)
    } else if is_masked {
        body_r.inset(8.0)
    } else {
        RectF::new(
            body_r.x + 2.0,
            body_r.y,
            (body_r.w - 4.0).max(20.0),
            body_r.h,
        )
    };
    (body_r, content_box)
}

unsafe fn render_and_present_pin(
    hwnd: HWND,
    d: &mut PinWindowData,
    pos: Option<POINT>,
    live_resize: bool,
) {
    let mut rc = RECT::default();
    if GetClientRect(hwnd, &mut rc).is_err() {
        return;
    }
    let px_w = (rc.right - rc.left).max(1) as u32;
    let px_h = (rc.bottom - rc.top).max(1) as u32;

    if d.surface.is_none() {
        d.surface = LayeredSurface::new(&d.gfx, px_w, px_h).ok();
        d.invalidate_layout();
        d.thumbs.clear();
        if let PinContent::Image { ref path, .. } = d.spec.content {
            if let Some(ref surf) = d.surface {
                d.bitmap = load_d2d_bitmap_scaled(&d.gfx.wic, surf.d2d_target(), path, 0)
                    .map(|(b, _, _)| b);
            }
        }
    }

    let Some(mut surf) = d.surface.take() else {
        return;
    };

    let resize_res = if live_resize {
        surf.ensure_size_for_resize(px_w, px_h)
    } else {
        surf.ensure_size(px_w, px_h)
    };
    if resize_res.is_err() {
        d.surface = Some(surf);
        return;
    }

    let dip_w = px_w as f32 / d.dpi_scale;
    let dip_h = px_h as f32 / d.dpi_scale;
    let card_r = compute_card_rect(dip_w, dip_h);

    // Pre-build DirectWrite layout before BeginDraw without ping-ponging between
    // full_text_w and (full_text_w - 9.0) on every scroll/hover repaint!
    if matches!(
        d.spec.content,
        PinContent::Code { .. } | PinContent::Text { .. }
    ) {
        let (_, content_box) =
            compute_body_and_text_box(card_r, d.is_code_mode(), d.spec.is_masked);
        let full_text_w = content_box.w.max(40.0);
        let with_sb_w = (full_text_w - 9.0).max(40.0);
        if d.layout_needs_sb {
            d.ensure_text_layout(surf.d2d_target(), with_sb_w);
            if d.content_height <= content_box.h + 1.0 {
                // Window grew tall/wide enough to drop the scrollbar: re-measure at full width
                d.ensure_text_layout(surf.d2d_target(), full_text_w);
                d.layout_needs_sb = d.content_height > content_box.h + 1.0;
                if d.layout_needs_sb {
                    d.ensure_text_layout(surf.d2d_target(), with_sb_w);
                }
            }
        } else {
            d.ensure_text_layout(surf.d2d_target(), full_text_w);
            if d.content_height > content_box.h + 1.0 {
                d.layout_needs_sb = true;
                d.ensure_text_layout(surf.d2d_target(), with_sb_w);
            }
        }
        d.max_scroll = (d.content_height - content_box.h).max(0.0);
        d.scroll_y = d.scroll_y.clamp(0.0, d.max_scroll);
    } else {
        d.layout_needs_sb = false;
        d.max_scroll = 0.0;
        d.scroll_y = 0.0;
    }

    let inner_px_w = (card_r.w * d.dpi_scale).round().max(1.0) as u32;
    let inner_px_h = (card_r.h * d.dpi_scale).round().max(1.0) as u32;
    let mut hits = PinHitRects::default();
    let mut thumbs = std::mem::replace(&mut d.thumbs, ThumbCache::new());
    let render_res = surf.render_only(&d.gfx, &mut thumbs, d.dpi_scale, |canvas| {
        paint_pin_surface(canvas, d, &mut hits, dip_w, dip_h, inner_px_w, inner_px_h);
    });
    d.thumbs = thumbs;
    d.hits = hits;

    if render_res.is_ok() {
        let _ = surf.present_at(hwnd, pos, d.master_alpha());
        d.surface = Some(surf);
    } else {
        // Recover cleanly on D2D surface loss
        d.cached_layout = None;
        d.bitmap = None;
        d.thumbs.clear();
        d.surface = None;
    }
}

fn draw_elevation_shadow(c: &Canvas<'_>, card_r: RectF, radius: f32, is_light: bool) {
    // 2-layer soft elevation shadow strictly inside SHADOW_PAD (keeps all 4 outer corners alpha=0!)
    let outer_a = if is_light { 22 } else { 44 };
    let inner_a = if is_light { 34 } else { 68 };
    c.fill_rounded(
        RectF::new(
            card_r.x - 1.5,
            card_r.y + 1.0,
            card_r.w + 3.0,
            card_r.h + 2.5,
        ),
        radius + 2.0,
        Rgba::new(0, 0, 0, outer_a),
    );
    c.fill_rounded(
        RectF::new(
            card_r.x - 0.5,
            card_r.y + 0.5,
            card_r.w + 1.0,
            card_r.h + 1.5,
        ),
        radius + 1.0,
        Rgba::new(0, 0, 0, inner_a),
    );
}

fn paint_pin_surface(
    c: &mut Canvas<'_>,
    d: &PinWindowData,
    hits: &mut PinHitRects,
    dip_w: f32,
    dip_h: f32,
    inner_px_w: u32,
    inner_px_h: u32,
) {
    // 100% transparent canvas -> true per-pixel alpha anti-aliased R-corners!
    c.clear(Rgba::new(0, 0, 0, 0));

    let ps = d.spec.spec;
    let lang = d.spec.lang.as_str();
    let is_light = ps.is_light;
    let accent = ps.accent.with_alpha(255);
    let accent_soft = ps.accent.with_alpha(if is_light { 34 } else { 44 });
    let text_primary = ps.text_primary.with_alpha(255);
    let text_secondary = ps.text_secondary.with_alpha(255);
    let border_col = ps.border.with_alpha(if is_light { 215 } else { 195 });
    let danger = Rgba::new(0xEF, 0x44, 0x44, 255);
    let success = Rgba::new(0x10, 0xB9, 0x81, 255);

    let card_r = compute_card_rect(dip_w, dip_h);
    let radius = if d.spec.content.is_image() {
        CARD_RADIUS_IMAGE
    } else {
        CARD_RADIUS_TEXT
    };

    *hits = PinHitRects::default();
    draw_elevation_shadow(c, card_r, radius, is_light);

    let rounded_clip = c.push_rounded_clip(card_r, radius);

    if let PinContent::Image { orig_w, orig_h, .. } = d.spec.content {
        let bg = if is_light {
            Rgba::new(0xF3, 0xF4, 0xF6, 255)
        } else {
            Rgba::new(0x14, 0x14, 0x18, 255)
        };
        c.fill_rect(card_r, bg);

        if let Some(ref bmp) = d.bitmap {
            let aspect = (orig_w.max(1) as f32) / (orig_h.max(1) as f32);
            let win_aspect = card_r.w / card_r.h.max(1.0);
            let (dx, dy, dw, dh) = if (aspect - win_aspect).abs() < 0.03 {
                (card_r.x, card_r.y, card_r.w, card_r.h)
            } else if win_aspect > aspect {
                let tw = card_r.h * aspect;
                (card_r.x + (card_r.w - tw) * 0.5, card_r.y, tw, card_r.h)
            } else {
                let th = card_r.w / aspect;
                (card_r.x, card_r.y + (card_r.h - th) * 0.5, card_r.w, th)
            };
            let dest = D2D_RECT_F {
                left: dx,
                top: dy,
                right: dx + dw,
                bottom: dy + dh,
            };
            unsafe {
                c.rt.DrawBitmap(
                    bmp,
                    Some(&dest),
                    1.0,
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    None,
                );
            }
        } else if let PinContent::Image { ref path, .. } = d.spec.content {
            let _ = c.draw_image_fit(&path.to_string_lossy(), card_r, 0);
        }

        if d.hovered || d.is_resizing || d.copied_flash {
            let btn_s = 22.0;
            let close_r = RectF::new(
                (card_r.x + card_r.w - 8.0 - btn_s).max(card_r.x + 6.0),
                card_r.y + 8.0,
                btn_s,
                btn_s,
            );
            let copy_r = RectF::new(
                (close_r.x - 5.0 - btn_s).max(card_r.x + 6.0),
                card_r.y + 8.0,
                btn_s,
                btn_s,
            );
            hits.close = close_r;
            hits.copy = copy_r;

            let close_hov = d.hover_pt.map(|(x, y)| close_r.contains(x, y)).unwrap_or(false);
            let copy_hov = d.hover_pt.map(|(x, y)| copy_r.contains(x, y)).unwrap_or(false);
            let dark_glass = Rgba::new(0x11, 0x11, 0x16, 205);

            if copy_r.x + copy_r.w < close_r.x {
                draw_pin_action_btn(
                    c,
                    copy_r,
                    if d.copied_flash {
                        IconKind::Check
                    } else {
                        IconKind::Copy
                    },
                    if d.copied_flash {
                        success.with_alpha_override(235)
                    } else {
                        dark_glass
                    },
                    if d.copied_flash {
                        success
                    } else {
                        accent.with_alpha_override(235)
                    },
                    Rgba::new(255, 255, 255, 245),
                    Rgba::new(255, 255, 255, 255),
                    copy_hov,
                    true,
                );
            }
            draw_pin_action_btn(
                c,
                close_r,
                IconKind::Close,
                dark_glass,
                danger.with_alpha_override(235),
                Rgba::new(255, 255, 255, 245),
                Rgba::new(255, 255, 255, 255),
                close_hov,
                true,
            );

            let hud = if d.copied_flash {
                format!("✓ {}", tr(lang, "ToastCopied"))
            } else {
                format!(
                    "{:.0}% · {}×{} · {:.0}%",
                    d.zoom * 100.0,
                    inner_px_w,
                    inner_px_h,
                    d.opacity * 100.0
                )
            };
            let ui_sc = c.gfx.ui_font_scale.clamp(0.88, 1.24);
            let hud_h = (18.0 * ui_sc).round().max(18.0);
            let hw = (c.gfx.measure_text_width(&hud, FontRole::Mono10) + 16.0)
                .min((card_r.w - 30.0).max(40.0));
            let hr = RectF::new(
                card_r.x + 8.0,
                (card_r.y + card_r.h - hud_h - 7.0).max(card_r.y + 8.0),
                hw,
                hud_h,
            );
            c.fill_rounded(
                hr,
                5.0,
                if d.copied_flash {
                    success.with_alpha_override(225)
                } else {
                    Rgba::new(0x11, 0x11, 0x16, 205)
                },
            );
            c.draw_text(
                &hud,
                hr,
                FontRole::Mono10,
                Rgba::new(248, 248, 250, 248),
                TextAlign::Center,
                true,
            );

            draw_resize_grip(
                c,
                card_r,
                Rgba::new(255, 255, 255, 225),
                Some(Rgba::new(0, 0, 0, 175)),
            );
        }

        if rounded_clip {
            c.pop_rounded_clip();
        }
        c.stroke_rounded(
            card_r.inset(0.5),
            (radius - 0.5).max(2.0),
            if d.hovered || d.is_resizing { 1.6 } else { 1.1 },
            if d.hovered || d.is_resizing {
                accent.with_alpha_override(230)
            } else {
                Rgba::new(0x45, 0x45, 0x52, 185)
            },
        );
        return;
    }

    // === Non-image cards: Text / Code / Link / Color (inside anti-aliased rounded clip!) ===
    c.fill_rect(card_r, ps.canvas.with_alpha(255));

    // 1. Sleek Top Header Bar
    let hdr_r = RectF::new(card_r.x, card_r.y, card_r.w, HEADER_H_DIP);
    c.fill_rect(hdr_r, ps.header.with_alpha(255));
    c.draw_line(
        card_r.x,
        card_r.y + HEADER_H_DIP - 0.5,
        card_r.x + card_r.w,
        card_r.y + HEADER_H_DIP - 0.5,
        1.0,
        border_col.with_alpha_override(140),
    );

    let btn_s = 20.0;
    let btn_y = card_r.y + (HEADER_H_DIP - btn_s) * 0.5;
    let mut bx = card_r.x + card_r.w - 8.0 - btn_s;
    let close_r = RectF::new(bx.max(card_r.x + 8.0), btn_y, btn_s, btn_s);
    hits.close = close_r;
    bx -= btn_s + 3.0;
    let copy_r = RectF::new(bx.max(card_r.x + 8.0), btn_y, btn_s, btn_s);
    hits.copy = copy_r;
    bx -= 3.0;

    let mut mask_r_opt: Option<RectF> = None;
    if d.spec.masked_text.is_some() && bx - btn_s > card_r.x + 60.0 {
        bx -= btn_s;
        let mr = RectF::new(bx, btn_y, btn_s, btn_s);
        hits.mask = Some(mr);
        mask_r_opt = Some(mr);
        bx -= 4.0;
    }

    let idle_btn_bg = Rgba::new(0, 0, 0, 0);
    let hover_btn_bg = ps.surface_hover.with_alpha(if is_light { 220 } else { 235 });
    let btn_fg = if d.hovered {
        text_primary
    } else {
        text_secondary
    };

    let close_hov = d.hover_pt.map(|(x, y)| close_r.contains(x, y)).unwrap_or(false);
    let copy_hov = d.hover_pt.map(|(x, y)| copy_r.contains(x, y)).unwrap_or(false);

    draw_pin_action_btn(
        c,
        close_r,
        IconKind::Close,
        idle_btn_bg,
        danger.with_alpha_override(220),
        btn_fg,
        Rgba::new(255, 255, 255, 255),
        close_hov,
        false,
    );
    draw_pin_action_btn(
        c,
        copy_r,
        if d.copied_flash {
            IconKind::Check
        } else {
            IconKind::Copy
        },
        if d.copied_flash {
            success.with_alpha_override(42)
        } else {
            idle_btn_bg
        },
        if d.copied_flash {
            success.with_alpha_override(64)
        } else {
            hover_btn_bg
        },
        if d.copied_flash { success } else { btn_fg },
        if d.copied_flash { success } else { accent },
        copy_hov,
        false,
    );
    if let Some(mr) = mask_r_opt {
        let mh = d.hover_pt.map(|(x, y)| mr.contains(x, y)).unwrap_or(false);
        draw_pin_action_btn(
            c,
            mr,
            IconKind::Eye,
            if !d.spec.is_masked {
                accent_soft
            } else {
                idle_btn_bg
            },
            hover_btn_bg,
            if !d.spec.is_masked { accent } else { btn_fg },
            accent,
            mh,
            false,
        );
    }

    let ui_sc = c.gfx.ui_font_scale.clamp(0.88, 1.24);
    let font_sc = c.gfx.font_scale.clamp(0.85, 1.40);
    let mut lx = card_r.x + 10.0;
    let badge = d.spec.badge_label.as_str();
    if !badge.is_empty() {
        let bw = (c.gfx.measure_text_width(badge, FontRole::Ui10) + 12.0)
            .clamp(32.0, (68.0 * ui_sc).round());
        let bh = (17.0 * ui_sc).clamp(17.0, HEADER_H_DIP - 6.0).round();
        if lx + bw + 4.0 < bx {
            let br = RectF::new(lx, card_r.y + (HEADER_H_DIP - bh) * 0.5, bw, bh);
            c.fill_rounded(br, 4.5, accent_soft);
            c.draw_text(badge, br, FontRole::Ui10, accent, TextAlign::Center, true);
            lx += bw + 6.0;
        }
    }
    let title_avail = (bx - lx - 4.0).max(0.0);
    if !d.spec.title.is_empty() && title_avail > 28.0 {
        c.draw_text(
            &d.spec.title,
            RectF::new(lx, card_r.y, title_avail, HEADER_H_DIP),
            FontRole::Ui115Med,
            text_primary,
            TextAlign::Left,
            true,
        );
    }

    // 2. Card Body Area
    let (body_r, content_box) =
        compute_body_and_text_box(card_r, d.is_code_mode(), d.spec.is_masked);
    hits.body = body_r;

    match &d.spec.content {
        PinContent::Color { raw_text, swatch } => {
            let swatch = *swatch;
            let (h, s, l) = rgb_to_hsl(swatch.r, swatch.g, swatch.b);
            let hex_str = format!("#{:02X}{:02X}{:02X}", swatch.r, swatch.g, swatch.b);
            let rgb_str = format!("RGB({}, {}, {})", swatch.r, swatch.g, swatch.b);
            let hsl_str = format!("HSL({}°, {}%, {}%)", h, s, l);

            if body_r.h >= body_r.w * 0.72 && body_r.h >= 120.0 {
                let title_h = (20.0 * font_sc).clamp(20.0, 28.0).round();
                let sub_h = (16.0 * font_sc).clamp(16.0, 23.0).round();
                let text_block = title_h + sub_h + 12.0;
                let sw_h = (body_r.h - text_block - 8.0).clamp(32.0, body_r.h * 0.65);
                let sw_r = RectF::new(body_r.x, body_r.y, body_r.w, sw_h);
                c.fill_rounded(sw_r, 8.0, swatch);
                c.stroke_rounded(sw_r.inset(0.5), 8.0, 1.0, border_col);
                let ty = sw_r.y + sw_r.h + 8.0;
                c.draw_text(
                    raw_text,
                    RectF::new(body_r.x, ty, body_r.w, title_h),
                    FontRole::Title13Semi,
                    text_primary,
                    TextAlign::Left,
                    true,
                );
                c.draw_text(
                    &format!("{}  ·  {}", rgb_str, hsl_str),
                    RectF::new(body_r.x, ty + title_h + 2.0, body_r.w, sub_h),
                    FontRole::Mono10,
                    text_secondary,
                    TextAlign::Left,
                    true,
                );
            } else {
                let title_h = (22.0 * font_sc).clamp(22.0, 30.0).round();
                let sub_h = (16.0 * font_sc).clamp(16.0, 23.0).round();
                let sw_s = (body_r.h.min(body_r.w * 0.42)).clamp(38.0, 160.0);
                let sw_r = RectF::new(
                    body_r.x,
                    body_r.y + (body_r.h - sw_s) * 0.5,
                    sw_s,
                    sw_s,
                );
                c.fill_rounded(sw_r, 9.0, swatch);
                c.stroke_rounded(sw_r.inset(0.5), 9.0, 1.0, border_col);

                let ix = sw_r.x + sw_r.w + 12.0;
                let iw = (body_r.x + body_r.w - ix).max(32.0);
                let show_third = body_r.h >= title_h + sub_h * 2.0 + 10.0;
                let total_info_h = if show_third {
                    title_h + sub_h * 2.0 + 6.0
                } else {
                    title_h + sub_h + 3.0
                };
                let iy = body_r.y + ((body_r.h - total_info_h) * 0.5).max(0.0);

                c.draw_text(
                    raw_text,
                    RectF::new(ix, iy, iw, title_h),
                    FontRole::Title13Semi,
                    text_primary,
                    TextAlign::Left,
                    true,
                );
                c.draw_text(
                    &rgb_str,
                    RectF::new(ix, iy + title_h + 2.0, iw, sub_h),
                    FontRole::Mono10,
                    text_secondary,
                    TextAlign::Left,
                    true,
                );
                if show_third {
                    let third = if raw_text.eq_ignore_ascii_case(&hex_str) {
                        hsl_str
                    } else {
                        format!("HEX {}  ·  {}", hex_str, hsl_str)
                    };
                    c.draw_text(
                        &third,
                        RectF::new(ix, iy + title_h + sub_h + 4.0, iw, sub_h),
                        FontRole::Mono10,
                        text_secondary,
                        TextAlign::Left,
                        true,
                    );
                }
            }
        }
        PinContent::Code { .. } | PinContent::Text { .. } => {
            let is_code = d.is_code_mode();
            let is_url = matches!(d.spec.content, PinContent::Text { is_url: true, .. })
                && !d.spec.is_masked;
            if is_code {
                c.fill_rounded(body_r, 7.0, ps.code_bg.with_alpha(255));
                c.stroke_rounded(
                    body_r.inset(0.5),
                    7.0,
                    1.0,
                    border_col.with_alpha_override(130),
                );
            } else if d.spec.is_masked {
                let amber = Rgba::new(0xF5, 0x9E, 0x0B, 255);
                c.fill_rounded(body_r, 7.0, amber.with_alpha_override(24));
                c.stroke_rounded(body_r.inset(0.5), 7.0, 1.0, amber.with_alpha_override(95));
            }

            let has_sb = d.max_scroll > 0.5;
            let text_clip = if has_sb {
                RectF::new(
                    content_box.x,
                    content_box.y,
                    (content_box.w - 9.0).max(20.0),
                    content_box.h,
                )
            } else {
                content_box
            };

            let fg_col = if is_code {
                ps.code_text.with_alpha(255)
            } else if is_url {
                accent
            } else {
                text_primary
            };

            c.push_clip(text_clip);
            if let Some(ref layout) = d.cached_layout {
                c.draw_text_layout(layout, text_clip.x, text_clip.y - d.scroll_y, fg_col);
            } else {
                c.draw_text_wrapped(
                    d.effective_body_text(),
                    text_clip,
                    if is_code {
                        FontRole::Mono11
                    } else {
                        FontRole::Ui12
                    },
                    fg_col,
                    TextAlign::Left,
                    false,
                );
            }
            c.pop_clip();

            // Thin interactive right scrollbar strictly inset from resize border
            if has_sb && content_box.h > 20.0 {
                let sb_w = 4.0;
                let sb_x = (content_box.x + content_box.w - sb_w)
                    .min(card_r.x + card_r.w - RESIZE_EDGE_DIP - 2.0);
                let track = RectF::new(sb_x - 3.0, content_box.y, sb_w + 5.0, content_box.h);
                let ratio = (content_box.h / (content_box.h + d.max_scroll)).clamp(0.12, 1.0);
                let thumb_h = (content_box.h * ratio).clamp(20.0, content_box.h);
                let travel = (content_box.h - thumb_h).max(1.0);
                let thumb_y = content_box.y + (d.scroll_y / d.max_scroll) * travel;
                let thumb_vis = RectF::new(sb_x, thumb_y, sb_w, thumb_h);

                hits.scrollbar_track = Some(track);
                hits.scrollbar_thumb = Some(RectF::new(track.x, thumb_y, track.w, thumb_h));

                let sb_col = if d.dragging_scrollbar {
                    accent.with_alpha_override(215)
                } else if d.hovered {
                    text_secondary.with_alpha_override(155)
                } else {
                    text_secondary.with_alpha_override(80)
                };
                c.fill_rounded(thumb_vis, 2.0, sb_col);
            }
        }
        PinContent::Image { .. } => {}
    }

    // 3. Subtle bottom-left status HUD pill on resize / zoom / opacity / copy flash
    if d.copied_flash
        || d.is_resizing
        || (d.hovered && (d.text_zoom - 1.0).abs() > 0.02)
        || (d.hovered && d.opacity < 0.99)
    {
        let hud = if d.copied_flash {
            format!("✓ {}", tr(lang, "ToastCopied"))
        } else if d.is_resizing {
            format!("{}×{}", card_r.w.round() as i32, card_r.h.round() as i32)
        } else {
            format!("{:.0}% · {:.0}%", d.text_zoom * 100.0, d.opacity * 100.0)
        };
        let hud_h = (17.0 * ui_sc).round().max(17.0);
        let hw = (c.gfx.measure_text_width(&hud, FontRole::Mono10) + 14.0)
            .min((card_r.w - 30.0).max(40.0));
        let hr = RectF::new(
            card_r.x + 8.0,
            (card_r.y + card_r.h - hud_h - 6.0).max(card_r.y + HEADER_H_DIP + 4.0),
            hw,
            hud_h,
        );
        let pill_bg = if d.copied_flash {
            success.with_alpha_override(230)
        } else if is_light {
            Rgba::new(0x18, 0x18, 0x1B, 195)
        } else {
            Rgba::new(0x0E, 0x0E, 0x12, 215)
        };
        c.fill_rounded(hr, 4.5, pill_bg);
        c.draw_text(
            &hud,
            hr,
            FontRole::Mono10,
            Rgba::new(248, 248, 250, 248),
            TextAlign::Center,
            true,
        );
    }

    let grip_col = if d.hovered || d.is_resizing {
        accent.with_alpha_override(205)
    } else {
        text_secondary.with_alpha_override(if is_light { 115 } else { 95 })
    };
    draw_resize_grip(c, card_r, grip_col, None);

    if rounded_clip {
        c.pop_rounded_clip();
    }

    // 4. Crisp outer anti-aliased rounded frame border
    c.stroke_rounded(
        card_r.inset(0.5),
        (radius - 0.5).max(2.0),
        if d.hovered || d.is_resizing { 1.5 } else { 1.0 },
        if d.hovered || d.is_resizing {
            accent.with_alpha_override(215)
        } else {
            border_col
        },
    );
}

/// Offscreen renderer used by automated UI verification tests to render any `PinCardSpec`
/// at arbitrary resized dimensions `(dip_w, dip_h)` with optional hover/scroll/zoom state.
pub fn render_pin_card_offscreen(
    c: &mut Canvas<'_>,
    spec: PinCardSpec,
    dip_w: f32,
    dip_h: f32,
    hovered: bool,
    scroll_y: f32,
    text_zoom: f32,
    copied_flash: bool,
) {
    let Ok(mut gfx) = GfxContext::new() else {
        return;
    };
    gfx.apply_scale_mode(spec.font_size_percent, spec.scale_mode);
    let display_text = match &spec.content {
        PinContent::Code { text } | PinContent::Text { text, .. } => truncate_display_text(text),
        PinContent::Color { raw_text, .. } => raw_text.clone(),
        PinContent::Image { .. } => String::new(),
    };
    let code_tokens = if matches!(spec.content, PinContent::Code { .. }) {
        build_code_token_utf16_ranges(&display_text)
    } else {
        Vec::new()
    };
    let mut data = PinWindowData {
        gfx,
        surface: None,
        thumbs: ThumbCache::new(),
        bitmap: None,
        spec,
        display_text,
        code_tokens,
        cached_layout: None,
        cached_layout_w: 0.0,
        cached_layout_scale: 0.0,
        cached_layout_masked: false,
        cached_layout_light: false,
        layout_needs_sb: false,
        context_menu_open: false,
        content_height: 0.0,
        scroll_y,
        max_scroll: 0.0,
        dragging_scrollbar: false,
        drag_thumb_offset: 0.0,
        init_px_w: dip_w.round() as i32,
        init_px_h: dip_h.round() as i32,
        zoom: 1.0,
        text_zoom,
        opacity: 1.0,
        hovered,
        is_resizing: false,
        is_moving_or_sizing: false,
        copied_flash,
        hover_pt: None,
        tracking_client: false,
        tracking_nc: false,
        hits: PinHitRects::default(),
        monitor_dpi_scale: 1.0,
        dpi_scale: 1.0,
        last_zorder_fg: 0,
        last_zorder_fg_reasserts: 0,
        last_zorder_reassert_at: Instant::now() - Duration::from_secs(10),
    };

    let card_r = compute_card_rect(dip_w, dip_h);
    if matches!(
        data.spec.content,
        PinContent::Code { .. } | PinContent::Text { .. }
    ) {
        let (_, content_box) =
            compute_body_and_text_box(card_r, data.is_code_mode(), data.spec.is_masked);
        let full_w = content_box.w.max(40.0);
        data.ensure_text_layout(c.rt, full_w);
        if data.content_height > content_box.h + 1.0 {
            data.ensure_text_layout(c.rt, (full_w - 9.0).max(40.0));
        }
        data.max_scroll = (data.content_height - content_box.h).max(0.0);
        data.scroll_y = data.scroll_y.clamp(0.0, data.max_scroll);
    }

    let mut hits = PinHitRects::default();
    paint_pin_surface(
        c,
        &data,
        &mut hits,
        dip_w,
        dip_h,
        card_r.w.round() as u32,
        card_r.h.round() as u32,
    );
    data.cached_layout = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pin_nchittest_all_8_edges_and_interior() {
        let (w, h) = (360.0, 240.0);
        assert_eq!(compute_nchittest_zone(2.0, 2.0, w, h), HTTOPLEFT as isize);
        assert_eq!(
            compute_nchittest_zone(w - 2.0, 2.0, w, h),
            HTTOPRIGHT as isize
        );
        assert_eq!(
            compute_nchittest_zone(2.0, h - 2.0, w, h),
            HTBOTTOMLEFT as isize
        );
        assert_eq!(
            compute_nchittest_zone(w - 2.0, h - 2.0, w, h),
            HTBOTTOMRIGHT as isize
        );
        assert_eq!(compute_nchittest_zone(2.0, h * 0.5, w, h), HTLEFT as isize);
        assert_eq!(
            compute_nchittest_zone(w - 2.0, h * 0.5, w, h),
            HTRIGHT as isize
        );
        assert_eq!(compute_nchittest_zone(w * 0.5, 2.0, w, h), HTTOP as isize);
        assert_eq!(
            compute_nchittest_zone(w * 0.5, h - 2.0, w, h),
            HTBOTTOM as isize
        );
        assert_eq!(
            compute_nchittest_zone(w * 0.5, h * 0.5, w, h),
            HTCLIENT as isize
        );
    }

    #[test]
    fn test_pin_sizing_aspect_locked_and_free_form() {
        let mut r = RECT {
            left: 100,
            top: 100,
            right: 500,
            bottom: 240,
        };
        adjust_sizing_rect(WMSZ_BOTTOMRIGHT, &mut r, Some(2.0), 100, 72, 1200, 800);
        assert_eq!(r.left, 100);
        assert_eq!(r.top, 100);
        assert_eq!(r.right - r.left, 400);
        assert_eq!(r.bottom - r.top, 200);

        let mut r2 = RECT {
            left: 200,
            top: 100,
            right: 500,
            bottom: 300,
        };
        adjust_sizing_rect(WMSZ_LEFT, &mut r2, Some(2.0), 100, 72, 1200, 800);
        assert_eq!(r2.right, 500);
        assert_eq!(r2.right - r2.left, 300);
        assert_eq!(r2.bottom - r2.top, 150);

        let mut r3 = RECT {
            left: 300,
            top: 200,
            right: 350,
            bottom: 240,
        };
        adjust_sizing_rect(WMSZ_TOPLEFT, &mut r3, None, 188, 102, 1200, 800);
        assert_eq!(r3.right, 350);
        assert_eq!(r3.bottom, 240);
        assert_eq!(r3.right - r3.left, 188);
        assert_eq!(r3.bottom - r3.top, 102);
    }

    #[test]
    fn test_pin_eligibility_excludes_files_and_accepts_all_others() {
        let make = |kind: &str, content: &str| ClipboardItem {
            id: 1,
            content: content.to_string(),
            item_type: kind.to_string(),
            ..Default::default()
        };
        assert!(!can_pin_card_to_screen(&make("File", r"C:\a.txt")));
        assert!(can_pin_card_to_screen(&make("Text", "Hello CopyBox")));
        assert!(can_pin_card_to_screen(&make("Code", "fn main() {}")));
        assert!(can_pin_card_to_screen(&make("Image", "")));

        let spec_file = build_pin_spec_from_card(
            &make("File", r"C:\a.txt"),
            false,
            get_spec("Dark"),
            "zh-CN",
            100,
        );
        assert!(spec_file.is_none());

        let spec_color = build_pin_spec_from_card(
            &make("Text", "#3B82F6"),
            false,
            get_spec("Dark"),
            "zh-CN",
            100,
        )
        .expect("color card must be pinnable");
        assert!(matches!(spec_color.content, PinContent::Color { .. }));

        let spec_code = build_pin_spec_from_card(
            &make("Code", "{\"k\": 1}"),
            false,
            get_spec("Dark"),
            "zh-CN",
            100,
        )
        .expect("code card must be pinnable");
        assert!(matches!(spec_code.content, PinContent::Code { .. }));

        let spec_url = build_pin_spec_from_card(
            &make("Text", "https://github.com/1Than499/CopyBox"),
            false,
            get_spec("Dark"),
            "zh-CN",
            100,
        )
        .expect("url card must be pinnable");
        assert!(matches!(
            spec_url.content,
            PinContent::Text { is_url: true, .. }
        ));
    }

    #[test]
    fn test_clamp_pin_rect_to_work_area_multi_monitor_negative_coords() {
        // Left secondary monitor spanning [-1920, 0] x [0, 1040]
        let left_mon = RECT {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1040,
        };
        // Window zoomed past left/top edge clamps cleanly inside left monitor
        assert_eq!(
            clamp_pin_rect_to_work_area(-2000, -40, 320, 220, left_mon, 8),
            (-1912, 8)
        );
        // Window zoomed past right/bottom edge clamps cleanly inside left monitor
        assert_eq!(
            clamp_pin_rect_to_work_area(-100, 950, 320, 220, left_mon, 8),
            (-328, 812)
        );
        // Window larger than monitor work area safely anchors to top-left margin without panic
        assert_eq!(
            clamp_pin_rect_to_work_area(-1500, 300, 2200, 1200, left_mon, 8),
            (-1912, 8)
        );
    }
}
