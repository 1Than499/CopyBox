use std::cell::RefCell;
use std::collections::HashMap;
use std::mem::{size_of, ManuallyDrop};
use std::path::Path;
use std::ptr;
use std::time::{Duration, Instant};

use copybox_core::theme::Rgba;
use windows::core::{w, Interface, PCWSTR};
use windows::Win32::Foundation::{BOOL, COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
    D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap, ID2D1DCRenderTarget, ID2D1Factory, ID2D1Geometry,
    ID2D1HwndRenderTarget, ID2D1RenderTarget, ID2D1SolidColorBrush,
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_BRUSH_PROPERTIES,
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BRUSH_PROPERTIES, D2D1_DRAW_TEXT_OPTIONS,
    D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_ELLIPSE,
    D2D1_EXTEND_MODE_CLAMP, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_HWND_RENDER_TARGET_PROPERTIES,
    D2D1_LAYER_OPTIONS_NONE, D2D1_LAYER_PARAMETERS, D2D1_PRESENT_OPTIONS_NONE,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_DEFAULT,
    D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_RENDER_TARGET_USAGE_GDI_COMPATIBLE, D2D1_ROUNDED_RECT,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};

/// Clip text cleanly to its bounding box while enabling native Windows color Emoji (COLR/CPAL).
const TEXT_DRAW_OPTS: D2D1_DRAW_TEXT_OPTIONS = D2D1_DRAW_TEXT_OPTIONS(
    D2D1_DRAW_TEXT_OPTIONS_CLIP.0 | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT.0,
);
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, AC_SRC_ALPHA,
    AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP,
    HDC, HGDIOBJ,
};
use windows::Win32::UI::WindowsAndMessaging::{UpdateLayeredWindow, ULW_ALPHA};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteFactory2, IDWriteFontFallback,
    IDWriteFontFallbackBuilder, IDWriteTextFormat, IDWriteTextFormat1, IDWriteTextLayout,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_REGULAR, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_HIT_TEST_METRICS, DWRITE_LINE_SPACING_METHOD_UNIFORM, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_TRIMMING_GRANULARITY_NONE,
    DWRITE_UNICODE_RANGE, DWRITE_WORD_WRAPPING_EMERGENCY_BREAK, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWRITE_WORD_WRAPPING_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppPBGRA,
    IWICImagingFactory, WICBitmapCacheOnDemand, WICBitmapDitherTypeNone, WICBitmapEncoderNoCache,
    WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnLoad,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};

#[derive(Debug, Clone, Copy, Default)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl RectF {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }

    pub fn to_d2d(self) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.x,
            top: self.y,
            right: self.x + self.w,
            bottom: self.y + self.h,
        }
    }

    pub fn inset(self, pad: f32) -> Self {
        Self::new(
            self.x + pad,
            self.y + pad,
            (self.w - pad * 2.0).max(0.0),
            (self.h - pad * 2.0).max(0.0),
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[inline]
fn hash_text_fnv1a64(text: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in text.as_bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h ^ ((text.len() as u64).rotate_left(32))
}

#[inline]
fn with_utf16_stack<R>(text: &str, f: impl FnOnce(&[u16]) -> R) -> R {
    if text.len() <= 128 {
        let mut buf = [0u16; 128];
        let mut n = 0usize;
        for u in text.encode_utf16() {
            if n < buf.len() {
                buf[n] = u;
                n += 1;
            } else {
                let wide: Vec<u16> = text.encode_utf16().collect();
                return f(&wide);
            }
        }
        f(&buf[..n])
    } else {
        let wide: Vec<u16> = text.encode_utf16().collect();
        f(&wide)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontRole {
    Title13Semi,
    Ui12,
    Ui115,
    Ui115Med,
    Ui105,
    Ui10,
    Mono11,
    Mono10,
}

pub struct GfxContext {
    pub d2d: ID2D1Factory,
    pub dwrite: IDWriteFactory,
    pub wic: IWICImagingFactory,
    pub font_scale: f32,
    pub ui_font_scale: f32,
    pub custom_font_family: String,
    pub fallback_font_family: String,
    pub fmt_title_13: IDWriteTextFormat,
    pub fmt_ui_12: IDWriteTextFormat,
    pub fmt_ui_115: IDWriteTextFormat,
    pub fmt_ui_115_med: IDWriteTextFormat,
    pub fmt_ui_105: IDWriteTextFormat,
    pub fmt_ui_10: IDWriteTextFormat,
    pub fmt_mono_11: IDWriteTextFormat,
    pub fmt_mono_10: IDWriteTextFormat,
    text_width_cache: RefCell<HashMap<(u8, u64), f32>>,
    text_height_cache: RefCell<HashMap<(u8, u64, u32), f32>>,
}

struct FontFormats {
    title_13: IDWriteTextFormat,
    ui_12: IDWriteTextFormat,
    ui_115: IDWriteTextFormat,
    ui_115_med: IDWriteTextFormat,
    ui_105: IDWriteTextFormat,
    ui_10: IDWriteTextFormat,
    mono_11: IDWriteTextFormat,
    mono_10: IDWriteTextFormat,
}

fn compute_font_scales(percent: i32) -> (f32, f32) {
    let content_scale = (percent.clamp(85, 140) as f32) / 100.0;
    // Damped harmonic chrome curve keeps headers, badges & pills legible without clipping
    let ui_scale = (1.0 + (content_scale - 1.0) * 0.60).clamp(0.88, 1.24);
    (content_scale, ui_scale)
}

fn to_wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn build_custom_fallback(
    dwrite: &IDWriteFactory,
    primary_family: &str,
    fallback_family: &str,
    always_cjk_backup: bool,
) -> Option<IDWriteFontFallback> {
    let primary = primary_family.trim();
    let fb = fallback_family.trim();
    if primary.is_empty() && fb.is_empty() {
        return None;
    }
    let factory2: IDWriteFactory2 = dwrite.cast().ok()?;
    let builder: IDWriteFontFallbackBuilder = factory2.CreateFontFallbackBuilder().ok()?;

    // Keep owned UTF-16 buffers alive for the entire AddMapping call (zero dangling pointers).
    let mut owned_names: Vec<Vec<u16>> = Vec::with_capacity(2);
    if !fb.is_empty() {
        owned_names.push(to_wide_z(fb));
    }
    let need_yahei = (always_cjk_backup
        || (!primary.is_empty() && !primary.eq_ignore_ascii_case("Microsoft YaHei UI")))
        && !fb.eq_ignore_ascii_case("Microsoft YaHei UI");
    if need_yahei {
        owned_names.push(to_wide_z("Microsoft YaHei UI"));
    }
    if !owned_names.is_empty() {
        let ptrs: Vec<*const u16> = owned_names.iter().map(|v| v.as_ptr()).collect();
        let range = DWRITE_UNICODE_RANGE {
            first: 0x0000,
            last: 0x10FFFF,
        };
        let _ = builder.AddMapping(&[range], &ptrs, None, w!("zh-CN"), PCWSTR::null(), 1.0);
    }
    if let Ok(sys_fb) = factory2.GetSystemFontFallback() {
        let _ = builder.AddMappings(&sys_fb);
    }
    builder.CreateFontFallback().ok()
}

unsafe fn build_font_formats(
    dwrite: &IDWriteFactory,
    content_scale: f32,
    ui_scale: f32,
    custom_font: &str,
    fallback_font: &str,
) -> windows::core::Result<FontFormats> {
    let ui_fb = build_custom_fallback(dwrite, custom_font, fallback_font, false);
    let mono_fb = if !fallback_font.trim().is_empty() {
        build_custom_fallback(dwrite, "Cascadia Mono", fallback_font, true)
    } else {
        None
    };

    let mk = |family: PCWSTR,
              weight,
              size: f32,
              wrap: bool,
              line_ratio: Option<f32>,
              fallback: Option<&IDWriteFontFallback>|
     -> windows::core::Result<IDWriteTextFormat> {
        let f = dwrite.CreateTextFormat(
            family,
            None,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            w!("zh-CN"),
        )?;
        let _ = f.SetWordWrapping(if wrap {
            // Emergency break wraps unbroken long URLs/tokens cleanly inside cards & previews
            DWRITE_WORD_WRAPPING_EMERGENCY_BREAK
        } else {
            DWRITE_WORD_WRAPPING_NO_WRAP
        });
        if let Some(ratio) = line_ratio {
            let line_h = (size * ratio).max(size + 3.0);
            let baseline = line_h * 0.78;
            let _ = f.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, line_h, baseline);
        }
        let trim = DWRITE_TRIMMING {
            granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
            delimiter: 0,
            delimiterCount: 0,
        };
        if let Ok(ellipsis) = dwrite.CreateEllipsisTrimmingSign(&f) {
            let _ = f.SetTrimming(&trim, &ellipsis);
        }
        if let Some(fb) = fallback {
            if let Ok(fmt1) = f.cast::<IDWriteTextFormat1>() {
                let _ = fmt1.SetFontFallback(fb);
            }
        }
        Ok(f)
    };

    let ui_wide = if custom_font.trim().is_empty() {
        None
    } else {
        Some(to_wide_z(custom_font.trim()))
    };
    let ui = ui_wide
        .as_ref()
        .map(|v| PCWSTR(v.as_ptr()))
        .unwrap_or_else(|| w!("Microsoft YaHei UI"));
    let mono = w!("Cascadia Mono");

    Ok(FontFormats {
        title_13: mk(ui, DWRITE_FONT_WEIGHT_SEMI_BOLD, 13.0 * ui_scale, false, None, ui_fb.as_ref())?,
        ui_12: mk(ui, DWRITE_FONT_WEIGHT_REGULAR, 12.0 * content_scale, true, Some(1.42), ui_fb.as_ref())?,
        ui_115: mk(ui, DWRITE_FONT_WEIGHT_REGULAR, 11.5 * ui_scale, false, None, ui_fb.as_ref())?,
        ui_115_med: mk(ui, DWRITE_FONT_WEIGHT_MEDIUM, 11.5 * ui_scale, false, None, ui_fb.as_ref())?,
        ui_105: mk(ui, DWRITE_FONT_WEIGHT_REGULAR, 10.5 * ui_scale, false, None, ui_fb.as_ref())?,
        ui_10: mk(ui, DWRITE_FONT_WEIGHT_REGULAR, 10.0 * ui_scale, false, None, ui_fb.as_ref())?,
        mono_11: mk(mono, DWRITE_FONT_WEIGHT_REGULAR, 11.0 * content_scale, true, Some(1.38), mono_fb.as_ref())?,
        mono_10: mk(mono, DWRITE_FONT_WEIGHT_REGULAR, 10.0 * ui_scale, false, None, mono_fb.as_ref())?,
    })
}

impl GfxContext {
    pub fn new() -> windows::core::Result<Self> {
        unsafe {
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let wic: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_ALL)?;
            let (content_scale, ui_scale) = compute_font_scales(100);
            let f = build_font_formats(&dwrite, content_scale, ui_scale, "", "")?;

            Ok(Self {
                font_scale: content_scale,
                ui_font_scale: ui_scale,
                custom_font_family: String::new(),
                fallback_font_family: String::new(),
                fmt_title_13: f.title_13,
                fmt_ui_12: f.ui_12,
                fmt_ui_115: f.ui_115,
                fmt_ui_115_med: f.ui_115_med,
                fmt_ui_105: f.ui_105,
                fmt_ui_10: f.ui_10,
                fmt_mono_11: f.mono_11,
                fmt_mono_10: f.mono_10,
                text_width_cache: RefCell::new(HashMap::with_capacity(128)),
                text_height_cache: RefCell::new(HashMap::with_capacity(64)),
                d2d,
                dwrite,
                wic,
            })
        }
    }

    /// Updates custom primary and fallback font families with zero cost when unchanged.
    pub fn set_font_families(&mut self, primary: &str, fallback: &str) {
        let p = primary.trim();
        let fb = fallback.trim();
        if self.custom_font_family == p && self.fallback_font_family == fb {
            return;
        }
        unsafe {
            if let Ok(f) = build_font_formats(&self.dwrite, self.font_scale, self.ui_font_scale, p, fb)
            {
                self.custom_font_family = p.to_string();
                self.fallback_font_family = fb.to_string();
                self.fmt_title_13 = f.title_13;
                self.fmt_ui_12 = f.ui_12;
                self.fmt_ui_115 = f.ui_115;
                self.fmt_ui_115_med = f.ui_115_med;
                self.fmt_ui_105 = f.ui_105;
                self.fmt_ui_10 = f.ui_10;
                self.fmt_mono_11 = f.mono_11;
                self.fmt_mono_10 = f.mono_10;
                self.text_width_cache.borrow_mut().clear();
                self.text_height_cache.borrow_mut().clear();
            }
        }
    }

    /// Updates all DirectWrite font formats to explicit `(content_scale, ui_scale)` multipliers.
    /// Used directly by `UiOnly` mode (exact reciprocal `1.0 / ui_zoom` so physical text size stays 100%)
    /// as well as `TextOnly` and `UiAndText`.
    pub fn set_font_scales(&mut self, content_scale: f32, ui_scale: f32) {
        let c_sc = content_scale.clamp(0.65, 1.50);
        let u_sc = ui_scale.clamp(0.65, 1.50);
        if (self.font_scale - c_sc).abs() < 0.002 && (self.ui_font_scale - u_sc).abs() < 0.002 {
            return;
        }
        unsafe {
            if let Ok(f) = build_font_formats(
                &self.dwrite,
                c_sc,
                u_sc,
                &self.custom_font_family,
                &self.fallback_font_family,
            ) {
                self.font_scale = c_sc;
                self.ui_font_scale = u_sc;
                self.fmt_title_13 = f.title_13;
                self.fmt_ui_12 = f.ui_12;
                self.fmt_ui_115 = f.ui_115;
                self.fmt_ui_115_med = f.ui_115_med;
                self.fmt_ui_105 = f.ui_105;
                self.fmt_ui_10 = f.ui_10;
                self.fmt_mono_11 = f.mono_11;
                self.fmt_mono_10 = f.mono_10;
                self.text_width_cache.borrow_mut().clear();
                self.text_height_cache.borrow_mut().clear();
            }
        }
    }

    /// Applies the DirectWrite font scaling curve for a given `(font_size_percent, UiScaleMode)`.
    pub fn apply_scale_mode(&mut self, percent: i32, mode: copybox_core::models::UiScaleMode) {
        let (c_sc, u_sc) = mode.gfx_font_scales(percent);
        self.set_font_scales(c_sc, u_sc);
    }

    /// Updates all DirectWrite font formats when `font_size_percent` changes (zero cost if unchanged).
    pub fn set_font_size_percent(&mut self, percent: i32) {
        let (c_sc, u_sc) = compute_font_scales(percent);
        self.set_font_scales(c_sc, u_sc);
    }

    pub fn format(&self, role: FontRole) -> &IDWriteTextFormat {
        match role {
            FontRole::Title13Semi => &self.fmt_title_13,
            FontRole::Ui12 => &self.fmt_ui_12,
            FontRole::Ui115 => &self.fmt_ui_115,
            FontRole::Ui115Med => &self.fmt_ui_115_med,
            FontRole::Ui105 => &self.fmt_ui_105,
            FontRole::Ui10 => &self.fmt_ui_10,
            FontRole::Mono11 => &self.fmt_mono_11,
            FontRole::Mono10 => &self.fmt_mono_10,
        }
    }

    pub fn create_hwnd_target(
        &self,
        hwnd: HWND,
        width_px: u32,
        height_px: u32,
        dpi: f32,
    ) -> windows::core::Result<ID2D1HwndRenderTarget> {
        unsafe {
            let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: dpi,
                dpiY: dpi,
                ..Default::default()
            };
            let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd,
                pixelSize: D2D_SIZE_U {
                    width: width_px.max(1),
                    height: height_px.max(1),
                },
                presentOptions: D2D1_PRESENT_OPTIONS_NONE,
            };
            let rt = self.d2d.CreateHwndRenderTarget(&rt_props, &hwnd_props)?;
            rt.SetDpi(dpi, dpi);
            rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            Ok(rt)
        }
    }

    pub fn measure_text_width(&self, text: &str, role: FontRole) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let cache_key = (role as u8, hash_text_fnv1a64(text));
        if let Some(&w) = self.text_width_cache.borrow().get(&cache_key) {
            return w;
        }
        let measured = with_utf16_stack(text, |wide| unsafe {
            if let Ok(layout) = self
                .dwrite
                .CreateTextLayout(wide, self.format(role), 100_000.0, 40.0)
            {
                let _ = layout.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                let no_trim = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_NONE,
                    delimiter: 0,
                    delimiterCount: 0,
                };
                let _ = layout.SetTrimming(&no_trim, None);
                let mut metrics = Default::default();
                if layout.GetMetrics(&mut metrics).is_ok() {
                    return metrics.widthIncludingTrailingWhitespace;
                }
            }
            text.chars().count() as f32 * 8.0
        });
        let mut cache = self.text_width_cache.borrow_mut();
        if cache.len() >= 1024 {
            cache.clear();
        }
        cache.insert(cache_key, measured);
        measured
    }

    /// Creates a DirectWrite text layout matching `draw_text_input(..., multiline=true)` so
    /// soft-wrapped text rendering, range selection highlights, caret positioning, and mouse
    /// `HitTestPoint` stay 100% pixel-aligned across CJK, ASCII, and surrogate-pair Emoji.
    pub fn create_text_input_multiline_layout(
        &self,
        text: &str,
        role: FontRole,
        max_w: f32,
    ) -> Option<IDWriteTextLayout> {
        let fmt = self.format(role);
        unsafe {
            let wide: Vec<u16> = text.encode_utf16().collect();
            let layout = self
                .dwrite
                .CreateTextLayout(&wide, fmt, max_w.max(24.0), 100_000.0)
                .ok()?;
            let _ = layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
            let _ = layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR);
            let _ = layout.SetWordWrapping(DWRITE_WORD_WRAPPING_EMERGENCY_BREAK);
            let no_trim = DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_NONE,
                delimiter: 0,
                delimiterCount: 0,
            };
            let _ = layout.SetTrimming(&no_trim, None);
            Some(layout)
        }
    }

    /// Returns `(x, y, height)` relative to the layout origin for `char_idx` using DirectWrite
    /// `HitTestTextPosition`, accurately tracking soft-wrapped lines and UTF-16 surrogate pairs.
    pub fn caret_pos_in_layout(
        layout: &IDWriteTextLayout,
        text: &str,
        char_idx: usize,
    ) -> Option<(f32, f32, f32)> {
        let u16_pos: u32 = text
            .chars()
            .take(char_idx)
            .map(|c| c.len_utf16() as u32)
            .sum();
        let mut cx = 0.0f32;
        let mut cy = 0.0f32;
        let mut hm = DWRITE_HIT_TEST_METRICS::default();
        unsafe {
            layout
                .HitTestTextPosition(u16_pos, false, &mut cx, &mut cy, &mut hm)
                .ok()?;
        }
        Some((cx, cy, hm.height))
    }

    /// Maps a local DIP coordinate inside a `draw_text_input` box to the exact UTF-8 char index
    /// using DirectWrite `HitTestPoint` (accurate across ASCII, CJK, and surrogate-pair Emoji).
    pub fn hit_test_text_input(
        &self,
        text: &str,
        role: FontRole,
        local_x: f32,
        local_y: f32,
        max_w: f32,
        multiline: bool,
    ) -> usize {
        if text.is_empty() {
            return 0;
        }
        if !multiline && local_x <= 0.0 {
            return 0;
        }
        unsafe {
            let layout = if multiline {
                let Some(l) = self.create_text_input_multiline_layout(text, role, max_w) else {
                    return text.chars().count();
                };
                l
            } else {
                let wide: Vec<u16> = text.encode_utf16().collect();
                let Ok(l) = self
                    .dwrite
                    .CreateTextLayout(&wide, self.format(role), 100_000.0, 40.0)
                else {
                    return text.chars().count();
                };
                let _ = l.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                let no_trim = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_NONE,
                    delimiter: 0,
                    delimiterCount: 0,
                };
                let _ = l.SetTrimming(&no_trim, None);
                l
            };
            let mut trailing = BOOL(0);
            let mut inside = BOOL(0);
            let mut hm = DWRITE_HIT_TEST_METRICS::default();
            let px = local_x.max(0.0);
            let py = if multiline { local_y.max(0.0) } else { 8.0 };
            if layout
                .HitTestPoint(px, py, &mut trailing, &mut inside, &mut hm)
                .is_ok()
            {
                let hit_u16 = hm.textPosition + if trailing.as_bool() { hm.length } else { 0 };
                let mut u16_acc = 0u32;
                for (ci, ch) in text.chars().enumerate() {
                    if u16_acc >= hit_u16 {
                        return ci;
                    }
                    u16_acc += ch.len_utf16() as u32;
                }
                return text.chars().count();
            }
            text.chars().count()
        }
    }

    pub fn measure_text_height(&self, text: &str, role: FontRole, max_width: f32) -> f32 {
        if text.is_empty() {
            return 18.0;
        }
        let w_key = max_width.max(40.0).round() as u32;
        let cache_key = (role as u8, hash_text_fnv1a64(text), w_key);
        if let Some(&h) = self.text_height_cache.borrow().get(&cache_key) {
            return h;
        }
        let measured = with_utf16_stack(text, |wide| unsafe {
            if let Ok(layout) = self
                .dwrite
                .CreateTextLayout(wide, self.format(role), max_width.max(40.0), 4000.0)
            {
                let _ = layout.SetWordWrapping(DWRITE_WORD_WRAPPING_EMERGENCY_BREAK);
                let mut metrics = Default::default();
                if layout.GetMetrics(&mut metrics).is_ok() {
                    return metrics.height.max(18.0);
                }
            }
            20.0
        });
        let mut cache = self.text_height_cache.borrow_mut();
        if cache.len() >= 512 {
            cache.clear();
        }
        cache.insert(cache_key, measured);
        measured
    }

    /// Creates a full-height wrapping DirectWrite text layout for the multiline inline editor.
    pub fn create_multiline_layout(
        &self,
        text: &str,
        role: FontRole,
        max_w: f32,
    ) -> Option<IDWriteTextLayout> {
        let fmt = self.format(role);
        unsafe {
            let wide: Vec<u16> = text.encode_utf16().collect();
            let layout = self
                .dwrite
                .CreateTextLayout(&wide, fmt, max_w.max(20.0), 100_000.0)
                .ok()?;
            let _ = layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
            let _ = layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR);
            let _ = layout.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP);
            let no_trim = DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_NONE,
                delimiter: 0,
                delimiterCount: 0,
            };
            let _ = layout.SetTrimming(&no_trim, None);
            Some(layout)
        }
    }

    pub fn render_offscreen_png<F>(
        &self,
        dip_w: u32,
        dip_h: u32,
        scale: f32,
        out_png: &Path,
        draw_fn: F,
    ) -> windows::core::Result<()>
    where
        F: FnOnce(&mut Canvas<'_>),
    {
        unsafe {
            let px_w = ((dip_w as f32) * scale).round() as u32;
            let px_h = ((dip_h as f32) * scale).round() as u32;
            let bmp = self.wic.CreateBitmap(
                px_w,
                px_h,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapCacheOnDemand,
            )?;
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0 * scale,
                dpiY: 96.0 * scale,
                ..Default::default()
            };
            let rt = self.d2d.CreateWicBitmapRenderTarget(&bmp, &props)?;
            rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let mut thumbs = ThumbCache::new();
            rt.BeginDraw();
            {
                let mut canvas = Canvas::new(self, &rt, &mut thumbs);
                draw_fn(&mut canvas);
            }
            rt.EndDraw(None, None)?;

            if let Some(parent) = out_png.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let stream = self.wic.CreateStream()?;
            let wide: Vec<u16> = out_png
                .to_string_lossy()
                .encode_utf16()
                .chain(Some(0))
                .collect();
            stream.InitializeFromFilename(PCWSTR(wide.as_ptr()), 0x4000_0000)?;
            let enc = self.wic.CreateEncoder(&GUID_ContainerFormatPng, ptr::null())?;
            enc.Initialize(&stream, WICBitmapEncoderNoCache)?;
            let mut frame = None;
            let mut pbag = None;
            enc.CreateNewFrame(&mut frame, &mut pbag)?;
            let frame = frame.unwrap();
            frame.Initialize(None)?;
            frame.SetSize(px_w, px_h)?;
            let mut pf = GUID_WICPixelFormat32bppPBGRA;
            frame.SetPixelFormat(&mut pf)?;
            frame.WriteSource(&bmp, ptr::null())?;
            frame.Commit()?;
            enc.Commit()?;
            Ok(())
        }
    }

    /// Renders offscreen at 1.0x scale and returns the alpha bytes of the 4 outer corners
    /// `(top_left, top_right, bottom_left, bottom_right, center)` for R-corner transparency verification.
    pub fn sample_offscreen_corner_alphas<F>(
        &self,
        dip_w: u32,
        dip_h: u32,
        draw_fn: F,
    ) -> windows::core::Result<[u8; 5]>
    where
        F: FnOnce(&mut Canvas<'_>),
    {
        unsafe {
            let bmp = self.wic.CreateBitmap(
                dip_w,
                dip_h,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapCacheOnDemand,
            )?;
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let rt = self.d2d.CreateWicBitmapRenderTarget(&bmp, &props)?;
            rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let mut thumbs = ThumbCache::new();
            rt.BeginDraw();
            {
                let mut canvas = Canvas::new(self, &rt, &mut thumbs);
                draw_fn(&mut canvas);
            }
            rt.EndDraw(None, None)?;

            let stride = dip_w * 4;
            let mut buf = vec![0u8; (stride * dip_h) as usize];
            bmp.CopyPixels(ptr::null(), stride, &mut buf)?;
            let alpha_at = |x: u32, y: u32| -> u8 {
                let idx = (y * stride + x * 4 + 3) as usize;
                buf[idx]
            };
            Ok([
                alpha_at(0, 0),
                alpha_at(dip_w - 1, 0),
                alpha_at(0, dip_h - 1),
                alpha_at(dip_w - 1, dip_h - 1),
                alpha_at(dip_w / 2, dip_h / 2),
            ])
        }
    }

    /// Renders offscreen at 1.0x scale and inspects pixel alphas inside `region`,
    /// returning `(min_alpha, max_alpha, opaque_pixel_count)` to verify background translucency
    /// paired with 100% opaque (alpha == 255) foreground text/icons.
    pub fn sample_offscreen_region_alpha_stats<F>(
        &self,
        dip_w: u32,
        dip_h: u32,
        region: RectF,
        draw_fn: F,
    ) -> windows::core::Result<(u8, u8, usize)>
    where
        F: FnOnce(&mut Canvas<'_>),
    {
        unsafe {
            let bmp = self.wic.CreateBitmap(
                dip_w,
                dip_h,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapCacheOnDemand,
            )?;
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let rt = self.d2d.CreateWicBitmapRenderTarget(&bmp, &props)?;
            rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let mut thumbs = ThumbCache::new();
            rt.BeginDraw();
            {
                let mut canvas = Canvas::new(self, &rt, &mut thumbs);
                draw_fn(&mut canvas);
            }
            rt.EndDraw(None, None)?;

            let stride = dip_w * 4;
            let mut buf = vec![0u8; (stride * dip_h) as usize];
            bmp.CopyPixels(ptr::null(), stride, &mut buf)?;

            let x0 = (region.x.max(0.0).floor() as u32).min(dip_w);
            let y0 = (region.y.max(0.0).floor() as u32).min(dip_h);
            let x1 = ((region.x + region.w).ceil().max(0.0) as u32).min(dip_w);
            let y1 = ((region.y + region.h).ceil().max(0.0) as u32).min(dip_h);

            let mut min_a = 255u8;
            let mut max_a = 0u8;
            let mut opaque_count = 0usize;
            for y in y0..y1 {
                let row_off = (y * stride) as usize;
                for x in x0..x1 {
                    let a = buf[row_off + (x * 4 + 3) as usize];
                    if a < min_a {
                        min_a = a;
                    }
                    if a > max_a {
                        max_a = a;
                    }
                    if a == 255 {
                        opaque_count += 1;
                    }
                }
            }
            Ok((min_a, max_a, opaque_count))
        }
    }
}

pub struct ThumbCache {
    /// Two-level bucketed map (`max_w -> path -> entry`) so hot-path cache hits perform
    /// zero `format!("{path}@{max_w}")` heap allocations per frame!
    map: HashMap<u32, HashMap<String, (ID2D1Bitmap, u32, u32, usize, u64)>>,
    icon_map: HashMap<String, (ID2D1Bitmap, u32, u32, u64)>,
    failed_thumbs: HashMap<u32, HashMap<String, Instant>>,
    failed_icons: HashMap<String, Instant>,
    total_bytes: usize,
    total_entries: usize,
    max_entries: usize,
    max_bytes: usize,
    tick: u64,
}

impl Default for ThumbCache {
    fn default() -> Self {
        Self::new()
    }
}

impl ThumbCache {
    const DEFAULT_MAX_ENTRIES: usize = 28;
    const DEFAULT_MAX_BYTES: usize = 16 * 1024 * 1024;
    const MAX_ICONS: usize = 96;
    const FAILED_TTL: Duration = Duration::from_secs(30);

    pub fn new() -> Self {
        Self::with_budget(Self::DEFAULT_MAX_ENTRIES, Self::DEFAULT_MAX_BYTES)
    }

    pub fn with_budget(max_entries: usize, max_bytes: usize) -> Self {
        Self {
            map: HashMap::new(),
            icon_map: HashMap::new(),
            failed_thumbs: HashMap::new(),
            failed_icons: HashMap::new(),
            total_bytes: 0,
            total_entries: 0,
            max_entries: max_entries.max(1),
            max_bytes: max_bytes.max(256 * 1024),
            tick: 0,
        }
    }

    pub fn clear(&mut self) {
        self.map.clear();
        self.icon_map.clear();
        self.failed_thumbs.clear();
        self.failed_icons.clear();
        self.total_bytes = 0;
        self.total_entries = 0;
    }

    pub fn clear_and_shrink(&mut self) {
        self.clear();
        self.map.shrink_to_fit();
        self.icon_map.shrink_to_fit();
        self.failed_thumbs.shrink_to_fit();
        self.failed_icons.shrink_to_fit();
    }

    pub fn cached_bytes(&self) -> usize {
        self.total_bytes
    }

    pub fn cached_entries(&self) -> usize {
        self.total_entries
    }

    /// Dedicated small-icon bitmap pool (up to 96 cached 32x32 icons, <384 KB total) so
    /// Minimal Mode source-app icons NEVER evict heavy screenshot thumbnails or custom wallpapers!
    pub fn get_or_load_icon(
        &mut self,
        gfx: &GfxContext,
        rt: &ID2D1RenderTarget,
        path: &str,
    ) -> Option<(ID2D1Bitmap, u32, u32)> {
        if path.is_empty() {
            return None;
        }
        self.tick = self.tick.wrapping_add(1);
        let now_tick = self.tick;
        if let Some((bmp, w, h, last_used)) = self.icon_map.get_mut(path) {
            *last_used = now_tick;
            return Some((bmp.clone(), *w, *h));
        }
        if let Some(&failed_at) = self.failed_icons.get(path) {
            if failed_at.elapsed() < Self::FAILED_TTL {
                return None;
            }
            self.failed_icons.remove(path);
        }
        let p = Path::new(path);
        let Some((bmp, w, h)) = load_d2d_bitmap_scaled(&gfx.wic, rt, p, 64) else {
            if self.failed_icons.len() > 128 {
                self.failed_icons.clear();
            }
            self.failed_icons.insert(path.to_string(), Instant::now());
            return None;
        };
        if self.icon_map.len() >= Self::MAX_ICONS {
            let mut order: Vec<(String, u64)> = self
                .icon_map
                .iter()
                .map(|(k, (_, _, _, t))| (k.clone(), *t))
                .collect();
            order.sort_unstable_by_key(|(_, t)| *t);
            for (old_k, _) in order.into_iter().take(Self::MAX_ICONS / 4) {
                self.icon_map.remove(&old_k);
            }
        }
        self.icon_map
            .insert(path.to_string(), (bmp.clone(), w, h, now_tick));
        Some((bmp, w, h))
    }

    pub fn get_or_load(
        &mut self,
        gfx: &GfxContext,
        rt: &ID2D1RenderTarget,
        path: &str,
        max_w: u32,
    ) -> Option<(ID2D1Bitmap, u32, u32)> {
        if path.is_empty() {
            return None;
        }
        self.tick = self.tick.wrapping_add(1);
        let now_tick = self.tick;
        if let Some((bmp, w, h, _, last_used)) = self
            .map
            .get_mut(&max_w)
            .and_then(|bucket| bucket.get_mut(path))
        {
            *last_used = now_tick;
            return Some((bmp.clone(), *w, *h));
        }
        // Negative cache: avoid hammering disk I/O every frame for missing/corrupt image files!
        if let Some(bucket) = self.failed_thumbs.get_mut(&max_w) {
            if let Some(&failed_at) = bucket.get(path) {
                if failed_at.elapsed() < Self::FAILED_TTL {
                    return None;
                }
                bucket.remove(path);
            }
        }
        let record_fail = |failed: &mut HashMap<u32, HashMap<String, Instant>>| {
            let total_failed: usize = failed.values().map(HashMap::len).sum();
            if total_failed > 128 {
                failed.clear();
            }
            failed
                .entry(max_w)
                .or_default()
                .insert(path.to_string(), Instant::now());
        };
        let p = Path::new(path);
        if !p.exists() {
            record_fail(&mut self.failed_thumbs);
            return None;
        }
        let Some((bmp, w, h)) = load_d2d_bitmap_scaled(&gfx.wic, rt, p, max_w) else {
            record_fail(&mut self.failed_thumbs);
            return None;
        };
        let entry_bytes = (w as usize).saturating_mul(h as usize).saturating_mul(4);
        // Dual byte-budget + entry-count true-LRU eviction so browsing dense screenshot histories
        // or high-res wallpapers stays silky smooth while strictly capping decoded bitmap RAM!
        if self.total_entries >= self.max_entries
            || (self.total_bytes.saturating_add(entry_bytes) > self.max_bytes
                && self.total_entries > 0)
        {
            let mut order: Vec<(u32, String, u64)> = Vec::with_capacity(self.total_entries);
            for (&mw, bucket) in &self.map {
                for (k, (_, _, _, _, t)) in bucket {
                    order.push((mw, k.clone(), *t));
                }
            }
            order.sort_unstable_by_key(|(_, _, t)| *t);
            let target_entries = self.max_entries.saturating_sub((self.max_entries / 4).max(1));
            let target_bytes = self.max_bytes.saturating_sub(entry_bytes);
            for (old_mw, old_k, _) in order {
                if self.total_entries <= target_entries && self.total_bytes <= target_bytes {
                    break;
                }
                if let Some(bucket) = self.map.get_mut(&old_mw) {
                    if let Some((_, _, _, old_bytes, _)) = bucket.remove(&old_k) {
                        self.total_bytes = self.total_bytes.saturating_sub(old_bytes);
                        self.total_entries = self.total_entries.saturating_sub(1);
                    }
                    if bucket.is_empty() {
                        self.map.remove(&old_mw);
                    }
                }
            }
        }
        self.total_bytes = self.total_bytes.saturating_add(entry_bytes);
        self.total_entries = self.total_entries.saturating_add(1);
        self.map
            .entry(max_w)
            .or_default()
            .insert(path.to_string(), (bmp.clone(), w, h, entry_bytes, now_tick));
        Some((bmp, w, h))
    }
}

/// Probes image pixel dimensions without EVER holding an exclusive or non-delete-shared OS file
/// handle: uses our pure-Rust 4KB header parser first, falling back to an in-memory `IWICStream`
/// (read with `FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE`, closed immediately) for
/// uncommon WIC formats (ICO/TIFF/HEIF/AVIF).
pub fn probe_wic_image_dimensions(wic: &IWICImagingFactory, path: &Path) -> Option<(u32, u32)> {
    if let Some(s) = path.to_str() {
        if let Some(dims) = crate::state::probe_image_dims_fast(s) {
            return Some(dims);
        }
    }
    let bytes = copybox_win::clipboard::read_file_bytes_delete_safe(path, 64 * 1024 * 1024)?;
    unsafe {
        let wic_stream = wic.CreateStream().ok()?;
        wic_stream.InitializeFromMemory(&bytes).ok()?;
        let decoder = wic
            .CreateDecoderFromStream(&wic_stream, ptr::null(), WICDecodeMetadataCacheOnLoad)
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let (mut w, mut h) = (0u32, 0u32);
        frame.GetSize(&mut w, &mut h).ok()?;
        drop(frame);
        drop(decoder);
        drop(wic_stream);
        if w > 0 && h > 0 {
            Some((w, h))
        } else {
            None
        }
    }
}

pub fn load_d2d_bitmap_scaled(
    wic: &IWICImagingFactory,
    rt: &ID2D1RenderTarget,
    path: &Path,
    max_width: u32,
) -> Option<(ID2D1Bitmap, u32, u32)> {
    // NEVER call `CreateDecoderFromFilename` (it opens with FILE_SHARE_READ only — omitting
    // FILE_SHARE_DELETE — and codecs/D2D can hold file locks that block deleting user files!).
    // Read bytes into RAM with full FILE_SHARE_DELETE and close the OS file handle BEFORE WIC runs.
    let bytes = copybox_win::clipboard::read_file_bytes_delete_safe(path, 64 * 1024 * 1024)?;
    unsafe {
        let wic_stream = wic.CreateStream().ok()?;
        wic_stream.InitializeFromMemory(&bytes).ok()?;
        let decoder = wic
            .CreateDecoderFromStream(&wic_stream, ptr::null(), WICDecodeMetadataCacheOnLoad)
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let (mut w, mut h) = (0u32, 0u32);
        frame.GetSize(&mut w, &mut h).ok()?;
        if w == 0 || h == 0 {
            return None;
        }

        let conv = wic.CreateFormatConverter().ok()?;
        let max_side = w.max(h);
        if max_width > 0 && max_side > max_width {
            let scale = max_width as f64 / max_side as f64;
            let new_w = ((w as f64) * scale).round().max(1.0) as u32;
            let new_h = ((h as f64) * scale).round().max(1.0) as u32;
            let scaler = wic.CreateBitmapScaler().ok()?;
            scaler
                .Initialize(&frame, new_w, new_h, WICBitmapInterpolationModeFant)
                .ok()?;
            conv.Initialize(
                &scaler,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .ok()?;
            w = new_w;
            h = new_h;
        } else {
            conv.Initialize(
                &frame,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .ok()?;
        }

        let bmp = rt.CreateBitmapFromWicBitmap(&conv, None).ok()?;
        drop(conv);
        drop(frame);
        drop(decoder);
        drop(wic_stream);
        Some((bmp, w, h))
    }
}

#[inline]
pub fn d2d_color(c: Rgba) -> D2D1_COLOR_F {
    let (r, g, b, a) = c.to_f32_tuple();
    D2D1_COLOR_F { r, g, b, a }
}

/// Finds all case-insensitive occurrences of `query` terms inside `text`, returning
/// `(utf16_start, utf16_length)` ranges safe for DirectWrite `IDWriteTextLayout::HitTestTextRange`.
pub fn find_case_insensitive_utf16_ranges(text: &str, query: &str) -> Vec<(u32, u32)> {
    let terms: Vec<Vec<char>> = query
        .split_whitespace()
        .filter(|t| !t.is_empty())
        .map(|t| t.chars().flat_map(|c| c.to_lowercase()).collect::<Vec<_>>())
        .filter(|v| !v.is_empty())
        .collect();
    if terms.is_empty() || text.is_empty() {
        return Vec::new();
    }

    // Build per-char lowered stream aligned to exact UTF-16 code unit offsets in `text`
    let mut lowered_chars: Vec<char> = Vec::with_capacity(text.len());
    let mut u16_starts: Vec<u32> = Vec::with_capacity(text.len() + 1);
    let mut acc_u16 = 0u32;
    for ch in text.chars() {
        let ch_u16 = ch.len_utf16() as u32;
        for lc in ch.to_lowercase() {
            lowered_chars.push(lc);
            u16_starts.push(acc_u16);
        }
        acc_u16 += ch_u16;
    }
    u16_starts.push(acc_u16);

    let mut out = Vec::new();
    let n = lowered_chars.len();
    for term in &terms {
        let m = term.len();
        if m == 0 || m > n {
            continue;
        }
        let mut i = 0;
        while i + m <= n {
            if lowered_chars[i..i + m] == term[..] {
                let s16 = u16_starts[i];
                let e16 = u16_starts[i + m];
                if e16 > s16 {
                    out.push((s16, e16 - s16));
                }
                i += m;
                if out.len() >= 24 {
                    break;
                }
            } else {
                i += 1;
            }
        }
    }
    out
}

pub struct Canvas<'a> {
    pub gfx: &'a GfxContext,
    pub rt: &'a ID2D1RenderTarget,
    pub thumbs: &'a mut ThumbCache,
    brush_cache: Option<ID2D1SolidColorBrush>,
}

impl<'a> Canvas<'a> {
    pub fn new(
        gfx: &'a GfxContext,
        rt: &'a ID2D1RenderTarget,
        thumbs: &'a mut ThumbCache,
    ) -> Self {
        let brush = unsafe {
            rt.CreateSolidColorBrush(&d2d_color(Rgba::new(255, 255, 255, 255)), None)
                .ok()
        };
        Self {
            gfx,
            rt,
            thumbs,
            brush_cache: brush,
        }
    }

    pub fn new_with_brush(
        gfx: &'a GfxContext,
        rt: &'a ID2D1RenderTarget,
        thumbs: &'a mut ThumbCache,
        brush_cache: Option<ID2D1SolidColorBrush>,
    ) -> Self {
        let brush = brush_cache.or_else(|| unsafe {
            rt.CreateSolidColorBrush(&d2d_color(Rgba::new(255, 255, 255, 255)), None)
                .ok()
        });
        Self {
            gfx,
            rt,
            thumbs,
            brush_cache: brush,
        }
    }

    fn brush(&self, color: Rgba) -> Option<&ID2D1SolidColorBrush> {
        if let Some(ref b) = self.brush_cache {
            unsafe {
                b.SetColor(&d2d_color(color));
            }
            Some(b)
        } else {
            None
        }
    }

    pub fn clear(&self, color: Rgba) {
        unsafe {
            self.rt.Clear(Some(&d2d_color(color)));
        }
    }

    pub fn push_clip(&self, rect: RectF) {
        unsafe {
            self.rt
                .PushAxisAlignedClip(&rect.to_d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        }
    }

    pub fn pop_clip(&self) {
        unsafe {
            self.rt.PopAxisAlignedClip();
        }
    }

    /// Pushes a true anti-aliased rounded-rectangle geometric clip mask via Direct2D Layer.
    /// Returns true if the layer was pushed (caller MUST pair with `pop_rounded_clip`).
    pub fn push_rounded_clip(&self, rect: RectF, radius: f32) -> bool {
        if radius <= 0.5 {
            return false;
        }
        unsafe {
            let rr = D2D1_ROUNDED_RECT {
                rect: rect.to_d2d(),
                radiusX: radius,
                radiusY: radius,
            };
            let Ok(geom) = self.gfx.d2d.CreateRoundedRectangleGeometry(&rr) else {
                return false;
            };
            let Ok(layer) = self.rt.CreateLayer(None) else {
                return false;
            };
            let mask: ID2D1Geometry = geom.into();
            let params = D2D1_LAYER_PARAMETERS {
                contentBounds: rect.to_d2d(),
                geometricMask: ManuallyDrop::new(Some(mask)),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: windows::Foundation::Numerics::Matrix3x2 {
                    M11: 1.0,
                    M12: 0.0,
                    M21: 0.0,
                    M22: 1.0,
                    M31: 0.0,
                    M32: 0.0,
                },
                opacity: 1.0,
                opacityBrush: ManuallyDrop::new(None),
                layerOptions: D2D1_LAYER_OPTIONS_NONE,
            };
            self.rt.PushLayer(&params, &layer);
            // Explicitly drop the COM reference held inside ManuallyDrop after PushLayer AddRef'd it
            let mut m = params.geometricMask;
            ManuallyDrop::drop(&mut m);
            true
        }
    }

    pub fn pop_rounded_clip(&self) {
        unsafe {
            self.rt.PopLayer();
        }
    }

    pub fn fill_rect(&self, rect: RectF, color: Rgba) {
        if let Some(b) = self.brush(color) {
            unsafe {
                self.rt.FillRectangle(&rect.to_d2d(), b);
            }
        }
    }

    pub fn fill_rounded(&self, rect: RectF, radius: f32, color: Rgba) {
        if let Some(b) = self.brush(color) {
            let rr = D2D1_ROUNDED_RECT {
                rect: rect.to_d2d(),
                radiusX: radius,
                radiusY: radius,
            };
            unsafe {
                self.rt.FillRoundedRectangle(&rr, b);
            }
        }
    }

    /// Zero-layer anti-aliased top-only rounded fill (used for rounded window headers without PushLayer).
    pub fn fill_top_rounded(&self, rect: RectF, radius: f32, color: Rgba) {
        if radius <= 0.5 {
            self.fill_rect(rect, color);
            return;
        }
        self.push_clip(rect);
        self.fill_rounded(
            RectF::new(rect.x, rect.y, rect.w, rect.h + radius),
            radius,
            color,
        );
        self.pop_clip();
    }

    /// Zero-layer anti-aliased bottom-only rounded fill (used for rounded window footers without PushLayer).
    pub fn fill_bottom_rounded(&self, rect: RectF, radius: f32, color: Rgba) {
        if radius <= 0.5 {
            self.fill_rect(rect, color);
            return;
        }
        self.push_clip(rect);
        self.fill_rounded(
            RectF::new(rect.x, rect.y - radius, rect.w, rect.h + radius),
            radius,
            color,
        );
        self.pop_clip();
    }

    pub fn stroke_rounded(&self, rect: RectF, radius: f32, width: f32, color: Rgba) {
        if let Some(b) = self.brush(color) {
            let rr = D2D1_ROUNDED_RECT {
                rect: rect.to_d2d(),
                radiusX: radius,
                radiusY: radius,
            };
            unsafe {
                self.rt.DrawRoundedRectangle(&rr, b, width, None);
            }
        }
    }

    /// Zero-layer anti-aliased bottom-only rounded border (top edge sits flush against screen top).
    pub fn stroke_bottom_rounded(&self, rect: RectF, radius: f32, width: f32, color: Rgba) {
        if radius <= 0.5 {
            self.stroke_rounded(rect, 0.0, width, color);
            return;
        }
        self.push_clip(RectF::new(
            rect.x - width,
            rect.y - width,
            rect.w + width * 2.0,
            rect.h + width * 2.0,
        ));
        self.stroke_rounded(
            RectF::new(rect.x, rect.y - radius, rect.w, rect.h + radius),
            radius,
            width,
            color,
        );
        self.pop_clip();
    }

    pub fn fill_circle(&self, cx: f32, cy: f32, r: f32, color: Rgba) {
        if let Some(b) = self.brush(color) {
            let el = D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: cx, y: cy },
                radiusX: r,
                radiusY: r,
            };
            unsafe {
                self.rt.FillEllipse(&el, b);
            }
        }
    }

    pub fn stroke_circle(&self, cx: f32, cy: f32, r: f32, stroke: f32, color: Rgba) {
        if let Some(b) = self.brush(color) {
            let el = D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: cx, y: cy },
                radiusX: r,
                radiusY: r,
            };
            unsafe {
                self.rt.DrawEllipse(&el, b, stroke, None);
            }
        }
    }

    pub fn draw_line(&self, x1: f32, y1: f32, x2: f32, y2: f32, stroke: f32, color: Rgba) {
        if let Some(b) = self.brush(color) {
            unsafe {
                self.rt.DrawLine(
                    D2D_POINT_2F { x: x1, y: y1 },
                    D2D_POINT_2F { x: x2, y: y2 },
                    b,
                    stroke,
                    None,
                );
            }
        }
    }

    pub fn draw_text(
        &self,
        text: &str,
        rect: RectF,
        role: FontRole,
        color: Rgba,
        align: TextAlign,
        v_center: bool,
    ) {
        self.draw_text_ex(text, rect, role, color, align, v_center, false);
    }

    pub fn draw_text_wrapped(
        &self,
        text: &str,
        rect: RectF,
        role: FontRole,
        color: Rgba,
        align: TextAlign,
        v_center: bool,
    ) {
        self.draw_text_ex(text, rect, role, color, align, v_center, true);
    }

    /// Draws single-line unwrapped text with ellipsis trimming disabled, used by focused
    /// horizontally-scrolling inputs so arbitrarily long strings never truncate prematurely.
    pub fn draw_text_untrimmed(
        &self,
        text: &str,
        rect: RectF,
        role: FontRole,
        color: Rgba,
        align: TextAlign,
        v_center: bool,
    ) {
        if text.is_empty() || rect.w <= 1.0 || rect.h <= 1.0 {
            return;
        }
        let Some(b) = self.brush(color) else { return };
        let fmt = self.gfx.format(role);
        with_utf16_stack(text, |wide| unsafe {
            if let Ok(layout) = self
                .gfx
                .dwrite
                .CreateTextLayout(wide, fmt, rect.w.max(100_000.0), rect.h)
            {
                let _ = layout.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                let no_trim = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_NONE,
                    delimiter: 0,
                    delimiterCount: 0,
                };
                let _ = layout.SetTrimming(&no_trim, None);
                let ta = match align {
                    TextAlign::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                    TextAlign::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                    TextAlign::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
                };
                let _ = layout.SetTextAlignment(ta);
                let _ = layout.SetParagraphAlignment(if v_center {
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER
                } else {
                    DWRITE_PARAGRAPH_ALIGNMENT_NEAR
                });
                self.rt.DrawTextLayout(
                    D2D_POINT_2F {
                        x: rect.x,
                        y: rect.y,
                    },
                    &layout,
                    b,
                    TEXT_DRAW_OPTS,
                );
            }
        });
    }

    fn draw_text_ex(
        &self,
        text: &str,
        rect: RectF,
        role: FontRole,
        color: Rgba,
        align: TextAlign,
        v_center: bool,
        force_wrap: bool,
    ) {
        if text.is_empty() || rect.w <= 1.0 || rect.h <= 1.0 {
            return;
        }
        let Some(b) = self.brush(color) else { return };
        let fmt = self.gfx.format(role);
        with_utf16_stack(text, |wide| unsafe {
            if let Ok(layout) = self
                .gfx
                .dwrite
                .CreateTextLayout(wide, fmt, rect.w, rect.h)
            {
                if force_wrap {
                    let _ = layout.SetWordWrapping(DWRITE_WORD_WRAPPING_EMERGENCY_BREAK);
                }
                let ta = match align {
                    TextAlign::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                    TextAlign::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                    TextAlign::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
                };
                let _ = layout.SetTextAlignment(ta);
                let _ = layout.SetParagraphAlignment(if v_center {
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER
                } else {
                    DWRITE_PARAGRAPH_ALIGNMENT_NEAR
                });
                self.rt.DrawTextLayout(
                    D2D_POINT_2F {
                        x: rect.x,
                        y: rect.y,
                    },
                    &layout,
                    b,
                    TEXT_DRAW_OPTS,
                );
            } else {
                self.rt.DrawText(
                    wide,
                    fmt,
                    &rect.to_d2d(),
                    b,
                    TEXT_DRAW_OPTS,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }
        });
    }

    pub fn draw_text_layout(&self, layout: &IDWriteTextLayout, x: f32, y: f32, color: Rgba) {
        if let Some(b) = self.brush(color) {
            unsafe {
                self.rt.DrawTextLayout(
                    D2D_POINT_2F { x, y },
                    layout,
                    b,
                    TEXT_DRAW_OPTS,
                );
            }
        }
    }

    pub fn draw_layout_range_highlights(
        &self,
        layout: &IDWriteTextLayout,
        origin_x: f32,
        origin_y: f32,
        clip: RectF,
        ranges: &[(u32, u32)],
        color: Rgba,
    ) {
        if ranges.is_empty() {
            return;
        }
        unsafe {
            let mut stack_buf = [DWRITE_HIT_TEST_METRICS::default(); 8];
            let mut heap_buf: Vec<DWRITE_HIT_TEST_METRICS> = Vec::new();
            for &(start, len) in ranges {
                if len == 0 {
                    continue;
                }
                let mut actual = 0u32;
                let hr = layout.HitTestTextRange(
                    start,
                    len,
                    origin_x,
                    origin_y,
                    Some(&mut stack_buf),
                    &mut actual,
                );
                let metrics: &[DWRITE_HIT_TEST_METRICS] =
                    if hr.is_err() && actual as usize > stack_buf.len() {
                        heap_buf.resize(actual as usize, DWRITE_HIT_TEST_METRICS::default());
                        let _ = layout.HitTestTextRange(
                            start,
                            len,
                            origin_x,
                            origin_y,
                            Some(&mut heap_buf),
                            &mut actual,
                        );
                        &heap_buf[..(actual as usize).min(heap_buf.len())]
                    } else {
                        &stack_buf[..(actual as usize).min(stack_buf.len())]
                    };
                for m in metrics {
                    if m.width <= 0.5 || m.height <= 0.5 {
                        continue;
                    }
                    let x0 = (m.left - 1.0).max(clip.x);
                    let y0 = m.top.max(clip.y);
                    let x1 = (m.left + m.width + 1.0).min(clip.x + clip.w);
                    let y1 = (m.top + m.height).min(clip.y + clip.h);
                    if x1 > x0 + 0.5 && y1 > y0 + 0.5 {
                        self.fill_rounded(RectF::new(x0, y0, x1 - x0, y1 - y0), 3.0, color);
                    }
                }
            }
        }
    }

    pub fn draw_text_highlighted(
        &self,
        text: &str,
        query: &str,
        rect: RectF,
        role: FontRole,
        color: Rgba,
        highlight_bg: Rgba,
        align: TextAlign,
        v_center: bool,
    ) {
        let q = query.trim();
        if q.is_empty() {
            self.draw_text(text, rect, role, color, align, v_center);
            return;
        }
        let ranges = find_case_insensitive_utf16_ranges(text, q);
        if ranges.is_empty() {
            self.draw_text(text, rect, role, color, align, v_center);
            return;
        }
        if text.is_empty() || rect.w <= 1.0 || rect.h <= 1.0 {
            return;
        }
        let fmt = self.gfx.format(role);
        with_utf16_stack(text, |wide| unsafe {
            if let Ok(layout) = self.gfx.dwrite.CreateTextLayout(wide, fmt, rect.w, rect.h) {
                let ta = match align {
                    TextAlign::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                    TextAlign::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                    TextAlign::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
                };
                let _ = layout.SetTextAlignment(ta);
                let _ = layout.SetParagraphAlignment(if v_center {
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER
                } else {
                    DWRITE_PARAGRAPH_ALIGNMENT_NEAR
                });
                self.draw_layout_range_highlights(
                    &layout,
                    rect.x,
                    rect.y,
                    rect,
                    &ranges,
                    highlight_bg,
                );
                // Re-bind cached brush color AFTER draw_layout_range_highlights (which mutates brush_cache)
                if let Some(b) = self.brush(color) {
                    self.rt.DrawTextLayout(
                        D2D_POINT_2F {
                            x: rect.x,
                            y: rect.y,
                        },
                        &layout,
                        b,
                        TEXT_DRAW_OPTS,
                    );
                }
            }
        });
    }

    pub fn draw_colored_runs(&self, runs: &[(&str, Rgba)], rect: RectF, role: FontRole) {
        self.draw_colored_runs_highlighted(runs, "", rect, role, Rgba::new(0, 0, 0, 0));
    }

    pub fn draw_colored_runs_highlighted(
        &self,
        runs: &[(&str, Rgba)],
        query: &str,
        rect: RectF,
        role: FontRole,
        highlight_bg: Rgba,
    ) {
        if runs.is_empty() || rect.w <= 1.0 || rect.h <= 1.0 {
            return;
        }
        let mut full_text = String::new();
        let mut ranges: Vec<(u32, u32, Rgba)> = Vec::with_capacity(runs.len());
        let mut utf16_pos = 0u32;
        for &(seg, col) in runs {
            let len16 = seg.encode_utf16().count() as u32;
            if len16 > 0 {
                full_text.push_str(seg);
                ranges.push((utf16_pos, len16, col));
                utf16_pos += len16;
            }
        }
        if full_text.is_empty() {
            return;
        }
        let hl_ranges = if !query.trim().is_empty() && highlight_bg.a > 0 {
            find_case_insensitive_utf16_ranges(&full_text, query)
        } else {
            Vec::new()
        };
        let fmt = self.gfx.format(role);
        unsafe {
            let wide: Vec<u16> = full_text.encode_utf16().collect();
            let Ok(layout): windows::core::Result<IDWriteTextLayout> =
                self.gfx.dwrite.CreateTextLayout(&wide, fmt, rect.w, rect.h)
            else {
                return;
            };
            let _ = layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
            let _ = layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR);

            if !hl_ranges.is_empty() {
                self.draw_layout_range_highlights(
                    &layout,
                    rect.x,
                    rect.y,
                    rect,
                    &hl_ranges,
                    highlight_bg,
                );
            }

            // Create distinct brush per unique color (at most ~5 syntax colors per card)
            let mut color_brushes: Vec<(Rgba, ID2D1SolidColorBrush)> = Vec::new();
            for &(start, len, col) in &ranges {
                let brush_idx = if let Some(idx) = color_brushes.iter().position(|(c, _)| *c == col)
                {
                    idx
                } else if let Ok(nb) = self.rt.CreateSolidColorBrush(&d2d_color(col), None) {
                    color_brushes.push((col, nb));
                    color_brushes.len() - 1
                } else {
                    continue;
                };
                let tr = windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_RANGE {
                    startPosition: start,
                    length: len,
                };
                let _ = layout.SetDrawingEffect(&color_brushes[brush_idx].1, tr);
            }

            if let Some(default_b) = self.brush(ranges[0].2) {
                self.rt.DrawTextLayout(
                    D2D_POINT_2F {
                        x: rect.x,
                        y: rect.y,
                    },
                    &layout,
                    default_b,
                    TEXT_DRAW_OPTS,
                );
            }
        }
    }

    pub fn draw_image_fit(&mut self, path: &str, dest: RectF, max_decode_w: u32) -> bool {
        let Some((bmp, bw, bh)) = self.thumbs.get_or_load(self.gfx, self.rt, path, max_decode_w)
        else {
            return false;
        };
        if bw == 0 || bh == 0 {
            return false;
        }
        let scale = (dest.w / bw as f32).min(dest.h / bh as f32).min(1.0);
        let dw = bw as f32 * scale;
        let dh = bh as f32 * scale;
        let dx = dest.x + (dest.w - dw) * 0.5;
        let dy = dest.y + (dest.h - dh) * 0.5;
        let draw_rect = RectF::new(dx, dy, dw, dh).to_d2d();
        unsafe {
            self.rt.DrawBitmap(
                &bmp,
                Some(&draw_rect),
                1.0,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            );
        }
        true
    }

    /// Left-aligned aspect-preserving image fit (used in Minimal Stream Mode so portrait
    /// screenshots sit crisply on the left with natural breathing room on the right).
    /// Returns the exact rendered `RectF` on success.
    pub fn draw_image_left_fit(
        &mut self,
        path: &str,
        dest: RectF,
        max_decode_w: u32,
    ) -> Option<RectF> {
        let (bmp, bw, bh) = self.thumbs.get_or_load(self.gfx, self.rt, path, max_decode_w)?;
        if bw == 0 || bh == 0 {
            return None;
        }
        let scale = (dest.w / bw as f32).min(dest.h / bh as f32).min(1.0);
        let dw = (bw as f32 * scale).max(1.0);
        let dh = (bh as f32 * scale).max(1.0);
        let dy = dest.y + (dest.h - dh) * 0.5;
        let fitted = RectF::new(dest.x, dy, dw, dh);
        let draw_rect = fitted.to_d2d();
        unsafe {
            self.rt.DrawBitmap(
                &bmp,
                Some(&draw_rect),
                1.0,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            );
        }
        Some(fitted)
    }

    /// Draws a small crisp icon bitmap (such as a 32x32 cached Win32 source-app PNG) fitted cleanly
    /// inside `dest` (allows upscaling/downscaling smoothly for HiDPI 16x16 icons).
    pub fn draw_icon_bitmap(&mut self, path: &str, dest: RectF) -> bool {
        let Some((bmp, bw, bh)) = self.thumbs.get_or_load_icon(self.gfx, self.rt, path) else {
            return false;
        };
        if bw == 0 || bh == 0 {
            return false;
        }
        let scale = (dest.w / bw as f32).min(dest.h / bh as f32);
        let dw = bw as f32 * scale;
        let dh = bh as f32 * scale;
        let dx = dest.x + (dest.w - dw) * 0.5;
        let dy = dest.y + (dest.h - dh) * 0.5;
        let draw_rect = RectF::new(dx, dy, dw, dh).to_d2d();
        unsafe {
            self.rt.DrawBitmap(
                &bmp,
                Some(&draw_rect),
                1.0,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            );
        }
        true
    }

    pub fn draw_image_cover(&mut self, path: &str, dest: RectF, max_decode_w: u32) -> bool {
        self.draw_image_cover_alpha(path, dest, max_decode_w, 1.0)
    }

    pub fn draw_image_cover_alpha(
        &mut self,
        path: &str,
        dest: RectF,
        max_decode_w: u32,
        opacity: f32,
    ) -> bool {
        self.draw_image_cover_rounded_alpha(path, dest, 0.0, max_decode_w, opacity)
    }

    /// Draws an aspect-cover bitmap directly into a rounded rectangle via `ID2D1BitmapBrush`,
    /// avoiding full-window `ID2D1Layer` / `PushLayer` offscreen allocations completely!
    pub fn draw_image_cover_rounded_alpha(
        &mut self,
        path: &str,
        dest: RectF,
        radius: f32,
        max_decode_w: u32,
        opacity: f32,
    ) -> bool {
        let Some((bmp, bw, bh)) = self.thumbs.get_or_load(self.gfx, self.rt, path, max_decode_w)
        else {
            return false;
        };
        if bw == 0 || bh == 0 {
            return false;
        }
        let scale = (dest.w / bw as f32).max(dest.h / bh as f32);
        let dw = bw as f32 * scale;
        let dh = bh as f32 * scale;
        let dx = dest.x + (dest.w - dw) * 0.5;
        let dy = dest.y + (dest.h - dh) * 0.5;
        if radius <= 0.5 {
            let draw_rect = RectF::new(dx, dy, dw, dh).to_d2d();
            unsafe {
                self.rt.DrawBitmap(
                    &bmp,
                    Some(&draw_rect),
                    opacity.clamp(0.0, 1.0),
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    None,
                );
            }
            return true;
        }
        let bmp_props = D2D1_BITMAP_BRUSH_PROPERTIES {
            extendModeX: D2D1_EXTEND_MODE_CLAMP,
            extendModeY: D2D1_EXTEND_MODE_CLAMP,
            interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
        };
        let brush_props = D2D1_BRUSH_PROPERTIES {
            opacity: opacity.clamp(0.0, 1.0),
            transform: windows::Foundation::Numerics::Matrix3x2 {
                M11: scale,
                M12: 0.0,
                M21: 0.0,
                M22: scale,
                M31: dx,
                M32: dy,
            },
        };
        unsafe {
            if let Ok(brush) = self
                .rt
                .CreateBitmapBrush(&bmp, Some(&bmp_props), Some(&brush_props))
            {
                let rr = D2D1_ROUNDED_RECT {
                    rect: dest.to_d2d(),
                    radiusX: radius,
                    radiusY: radius,
                };
                self.rt.FillRoundedRectangle(&rr, &brush);
                return true;
            }
        }
        false
    }
}

/// True per-pixel 32-bit premultiplied alpha backing surface for UpdateLayeredWindow(ULW_ALPHA).
/// Gives razor-sharp anti-aliased 4-corner R-corners & background-only transparency on BOTH Win10 & Win11!
/// Reuses a pooled backing DIBSection (256px buckets during live drag-resize), cached BindDC,
/// solid brush, and ID2D1Layer so border resizing never causes D2D/WARP memory churn.
struct GdiDibOwner {
    hdc: HDC,
    hbmp: HBITMAP,
    old_obj: HGDIOBJ,
}

impl Drop for GdiDibOwner {
    fn drop(&mut self) {
        unsafe {
            let _ = SelectObject(self.hdc, self.old_obj);
            let _ = DeleteObject(self.hbmp);
            let _ = DeleteDC(self.hdc);
        }
    }
}

pub struct LayeredSurface {
    pub width: u32,
    pub height: u32,
    pub cap_w: u32,
    pub cap_h: u32,
    dc_bound: bool,
    pub had_resize_grow: bool,
    // Declare Direct2D resources BEFORE `gdi` so Rust drops `brush_cache` and `dc_rt`
    // strictly BEFORE `DeleteObject(hbmp)` / `DeleteDC(hdc)`!
    brush_cache: Option<ID2D1SolidColorBrush>,
    pub dc_rt: ID2D1DCRenderTarget,
    gdi: GdiDibOwner,
}

unsafe fn create_dc_render_target(gfx: &GfxContext) -> windows::core::Result<ID2D1DCRenderTarget> {
    // Use pure SOFTWARE Direct2D for GDI HDC / UpdateLayeredWindow backing surfaces:
    // D2D1_RENDER_TARGET_TYPE_DEFAULT allocates WDDM GPU/DXGI GDI-interop staging surfaces on every
    // BindDC size change (+10-15 MB leaked per unique size in GPU driver pool!), whereas SOFTWARE
    // rasterizes directly into our system-RAM DIBSection with <4 MB delta across 80+ resize steps
    // and ZERO GPU-to-CPU readback stall!
    let props = D2D1_RENDER_TARGET_PROPERTIES {
        r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        usage: D2D1_RENDER_TARGET_USAGE_GDI_COMPATIBLE,
        ..Default::default()
    };
    let dc_rt = gfx.d2d.CreateDCRenderTarget(&props)?;
    dc_rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
    dc_rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
    Ok(dc_rt)
}

impl LayeredSurface {
    pub fn new(gfx: &GfxContext, width: u32, height: u32) -> windows::core::Result<Self> {
        let w = width.max(1);
        let h = height.max(1);
        unsafe {
            let dc_rt = create_dc_render_target(gfx)?;
            let brush_cache = dc_rt
                .CreateSolidColorBrush(&d2d_color(Rgba::new(255, 255, 255, 255)), None)
                .ok();

            let hdc = CreateCompatibleDC(HDC::default());
            let (hbmp, old_obj) = match create_dib_32(hdc, w, h) {
                Ok(v) => v,
                Err(e) => {
                    let _ = DeleteDC(hdc);
                    return Err(e);
                }
            };
            Ok(Self {
                width: w,
                height: h,
                cap_w: w,
                cap_h: h,
                dc_bound: false,
                had_resize_grow: false,
                brush_cache,
                dc_rt,
                gdi: GdiDibOwner { hdc, hbmp, old_obj },
            })
        }
    }

    fn reallocate_dib(&mut self, cap_w: u32, cap_h: u32) -> windows::core::Result<()> {
        unsafe {
            let prev_hbmp = self.gdi.hbmp;
            let _ = SelectObject(self.gdi.hdc, self.gdi.old_obj);
            match create_dib_32(self.gdi.hdc, cap_w, cap_h) {
                Ok((hbmp, old_obj)) => {
                    let _ = DeleteObject(prev_hbmp);
                    self.gdi.hbmp = hbmp;
                    self.gdi.old_obj = old_obj;
                    self.cap_w = cap_w;
                    self.cap_h = cap_h;
                    self.dc_bound = false;
                }
                Err(e) => {
                    // Roll back cleanly so Drop never double-deletes a freed HBITMAP!
                    let _ = SelectObject(self.gdi.hdc, prev_hbmp);
                    return Err(e);
                }
            }
        }
        Ok(())
    }

    pub fn ensure_size(&mut self, width: u32, height: u32) -> windows::core::Result<()> {
        let w = width.max(1);
        let h = height.max(1);
        if self.width == w && self.height == h && self.cap_w == w && self.cap_h == h {
            return Ok(());
        }
        self.width = w;
        self.height = h;
        self.had_resize_grow = false;
        self.reallocate_dib(w, h)
    }

    /// Bucketed backing-surface resize used while the user actively drags window borders:
    /// avoids reallocating the 32bpp DIBSection and re-binding Direct2D on every 1px drag delta,
    /// keeping `ThumbCache` warm and memory rock-solid flat during vigorous dragging.
    pub fn ensure_size_for_resize(&mut self, width: u32, height: u32) -> windows::core::Result<()> {
        let w = width.max(1);
        let h = height.max(1);
        self.width = w;
        self.height = h;
        if w <= self.cap_w && h <= self.cap_h {
            return Ok(());
        }
        let next_cw = ((w + 255) & !255).max(self.cap_w);
        let next_ch = ((h + 255) & !255).max(self.cap_h);
        self.had_resize_grow = true;
        self.reallocate_dib(next_cw, next_ch)
    }

    pub fn d2d_target(&self) -> &ID2D1RenderTarget {
        &self.dc_rt
    }

    pub fn render_only<F>(
        &mut self,
        gfx: &GfxContext,
        thumbs: &mut ThumbCache,
        dpi_scale: f32,
        draw_fn: F,
    ) -> windows::core::Result<()>
    where
        F: FnOnce(&mut Canvas<'_>),
    {
        unsafe {
            if !self.dc_bound {
                let rc = RECT {
                    left: 0,
                    top: 0,
                    right: self.cap_w as i32,
                    bottom: self.cap_h as i32,
                };
                self.dc_rt.BindDC(self.gdi.hdc, &rc)?;
                self.dc_bound = true;
            }
            self.dc_rt.SetDpi(96.0 * dpi_scale, 96.0 * dpi_scale);
            self.dc_rt.BeginDraw();
            let clipped = self.cap_w > self.width || self.cap_h > self.height;
            if clipped {
                let clip_rc = D2D_RECT_F {
                    left: 0.0,
                    top: 0.0,
                    right: self.width as f32 / dpi_scale,
                    bottom: self.height as f32 / dpi_scale,
                };
                self.dc_rt
                    .PushAxisAlignedClip(&clip_rc, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            }
            {
                let base: &ID2D1RenderTarget = &self.dc_rt;
                let mut canvas =
                    Canvas::new_with_brush(gfx, base, thumbs, self.brush_cache.clone());
                draw_fn(&mut canvas);
            }
            if clipped {
                self.dc_rt.PopAxisAlignedClip();
            }
            if let Err(e) = self.dc_rt.EndDraw(None, None) {
                self.dc_bound = false;
                return Err(e);
            }
        }
        Ok(())
    }

    pub fn present_at(
        &self,
        hwnd: HWND,
        pos: Option<POINT>,
        master_alpha: u8,
    ) -> windows::core::Result<()> {
        unsafe {
            let size = SIZE {
                cx: self.width as i32,
                cy: self.height as i32,
            };
            let pt_src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: master_alpha,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let dst_ptr = pos.as_ref().map(|p| p as *const POINT);
            UpdateLayeredWindow(
                hwnd,
                HDC::default(),
                dst_ptr,
                Some(&size),
                self.gdi.hdc,
                Some(&pt_src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )?;
        }
        Ok(())
    }

    pub fn render_and_present<F>(
        &mut self,
        hwnd: HWND,
        gfx: &GfxContext,
        thumbs: &mut ThumbCache,
        dpi_scale: f32,
        draw_fn: F,
    ) -> windows::core::Result<()>
    where
        F: FnOnce(&mut Canvas<'_>),
    {
        self.render_only(gfx, thumbs, dpi_scale, draw_fn)?;
        self.present_at(hwnd, None, 255)
    }
}

unsafe fn create_dib_32(hdc: HDC, w: u32, h: u32) -> windows::core::Result<(HBITMAP, HGDIOBJ)> {
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w as i32,
            biHeight: -(h as i32), // top-down 32bpp BGRA
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = ptr::null_mut();
    let hbmp = CreateDIBSection(hdc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)?;
    let old = SelectObject(hdc, hbmp);
    Ok((hbmp, old))
}
