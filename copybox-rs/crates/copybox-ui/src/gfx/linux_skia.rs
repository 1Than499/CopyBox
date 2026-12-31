use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use copybox_core::theme::Rgba;
use cosmic_text::{
    Attrs, Buffer, Color as CtColor, Fallback, Family, FontSystem, Metrics, PlatformFallback,
    Shaping, SwashCache, SwashContent, Weight, Wrap,
};
use unicode_script::Script;
use image::imageops::FilterType;
use tiny_skia::{
    FillRule, FilterQuality, Mask, MaskType, Paint, Path as SkiaPath, PathBuilder, Pattern,
    Pixmap, PixmapPaint, SpreadMode, Stroke, Transform,
};

use super::{find_case_insensitive_utf16_ranges, FontRole, RectF, TextAlign};

#[inline]
fn hash_text_fnv1a64(text: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in text.as_bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h ^ ((text.len() as u64).rotate_left(32))
}

fn compute_font_scales(percent: i32) -> (f32, f32) {
    let content_scale = (percent.clamp(85, 140) as f32) / 100.0;
    let ui_scale = (1.0 + (content_scale - 1.0) * 0.60).clamp(0.88, 1.24);
    (content_scale, ui_scale)
}

#[derive(Clone, Copy)]
struct RoleSpec {
    font_size: f32,
    line_height: f32,
    weight: Weight,
    mono: bool,
    wrap: bool,
}

fn role_spec(role: FontRole, content_scale: f32, ui_scale: f32) -> RoleSpec {
    match role {
        FontRole::Title13Semi => {
            let fs = 13.0 * ui_scale;
            RoleSpec {
                font_size: fs,
                line_height: (fs * 1.32).max(fs + 3.0),
                weight: Weight::SEMIBOLD,
                mono: false,
                wrap: false,
            }
        }
        FontRole::Ui12 => {
            let fs = 12.0 * content_scale;
            RoleSpec {
                font_size: fs,
                line_height: (fs * 1.42).max(fs + 3.0),
                weight: Weight::NORMAL,
                mono: false,
                wrap: true,
            }
        }
        FontRole::Ui115 => {
            let fs = 11.5 * ui_scale;
            RoleSpec {
                font_size: fs,
                line_height: (fs * 1.34).max(fs + 3.0),
                weight: Weight::NORMAL,
                mono: false,
                wrap: false,
            }
        }
        FontRole::Ui115Med => {
            let fs = 11.5 * ui_scale;
            RoleSpec {
                font_size: fs,
                line_height: (fs * 1.34).max(fs + 3.0),
                weight: Weight::MEDIUM,
                mono: false,
                wrap: false,
            }
        }
        FontRole::Ui105 => {
            let fs = 10.5 * ui_scale;
            RoleSpec {
                font_size: fs,
                line_height: (fs * 1.32).max(fs + 2.5),
                weight: Weight::NORMAL,
                mono: false,
                wrap: false,
            }
        }
        FontRole::Ui10 => {
            let fs = 10.0 * ui_scale;
            RoleSpec {
                font_size: fs,
                line_height: (fs * 1.32).max(fs + 2.5),
                weight: Weight::NORMAL,
                mono: false,
                wrap: false,
            }
        }
        FontRole::Mono11 => {
            let fs = 10.0 * content_scale;
            RoleSpec {
                font_size: fs,
                line_height: (fs * 1.20).max(fs + 1.8),
                weight: Weight::NORMAL,
                mono: true,
                wrap: true,
            }
        }
        FontRole::Mono10 => {
            let fs = 10.0 * ui_scale;
            RoleSpec {
                font_size: fs,
                line_height: (fs * 1.32).max(fs + 2.5),
                weight: Weight::NORMAL,
                mono: true,
                wrap: false,
            }
        }
    }
}

fn resolve_installed_family(
    db: &cosmic_text::fontdb::Database,
    query: &str,
) -> Option<String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return None;
    }
    for face in db.faces() {
        for (fam, _) in &face.families {
            if fam.eq_ignore_ascii_case(trimmed) {
                return Some(fam.clone());
            }
        }
    }
    None
}

fn intern_font_family(name: &str) -> Option<&'static str> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return None;
    }
    static INTERNED: std::sync::OnceLock<std::sync::Mutex<HashMap<String, &'static str>>> =
        std::sync::OnceLock::new();
    let map = INTERNED.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
    let mut guard = map.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(&s) = guard.get(trimmed) {
        return Some(s);
    }
    if guard.len() >= 64 {
        return None;
    }
    let leaked: &'static str = Box::leak(trimmed.to_string().into_boxed_str());
    guard.insert(trimmed.to_string(), leaked);
    Some(leaked)
}

struct CustomLinuxFallback {
    common: Vec<&'static str>,
    overrides: Vec<(Script, Vec<&'static str>)>,
    inner: PlatformFallback,
}

impl CustomLinuxFallback {
    fn new(fallback_family: &'static str, locale: &str) -> Self {
        let inner = PlatformFallback;
        let mut common = Vec::with_capacity(inner.common_fallback().len() + 1);
        common.push(fallback_family);
        common.extend_from_slice(inner.common_fallback());

        let key_scripts = [
            Script::Han,
            Script::Hiragana,
            Script::Katakana,
            Script::Hangul,
            Script::Latin,
            Script::Common,
            Script::Inherited,
        ];
        let mut overrides = Vec::with_capacity(key_scripts.len());
        for sc in key_scripts {
            let base = inner.script_fallback(sc, locale);
            let mut list = Vec::with_capacity(base.len() + 1);
            list.push(fallback_family);
            list.extend_from_slice(base);
            overrides.push((sc, list));
        }
        Self {
            common,
            overrides,
            inner,
        }
    }
}

impl Fallback for CustomLinuxFallback {
    fn common_fallback(&self) -> &[&'static str] {
        &self.common
    }

    fn forbidden_fallback(&self) -> &[&'static str] {
        self.inner.forbidden_fallback()
    }

    fn script_fallback(&self, script: Script, locale: &str) -> &[&'static str] {
        for (sc, list) in &self.overrides {
            if *sc == script {
                return list.as_slice();
            }
        }
        self.inner.script_fallback(script, locale)
    }
}

fn role_attrs_with_family(spec: RoleSpec, primary_family: Option<&'static str>) -> Attrs<'static> {
    let family = if spec.mono {
        Family::Monospace
    } else if let Some(name) = primary_family {
        Family::Name(name)
    } else {
        Family::SansSerif
    };
    Attrs::new().family(family).weight(spec.weight)
}

fn utf16_to_byte_offset(text: &str, u16_pos: u32) -> usize {
    let mut acc = 0u32;
    for (byte_idx, ch) in text.char_indices() {
        if acc >= u16_pos {
            return byte_idx;
        }
        acc += ch.len_utf16() as u32;
    }
    text.len()
}

fn byte_to_utf16_offset(text: &str, byte_pos: usize) -> u32 {
    let clamped = byte_pos.min(text.len());
    text.char_indices()
        .take_while(|(i, _)| *i < clamped)
        .map(|(_, ch)| ch.len_utf16() as u32)
        .sum()
}

/// Platform-neutral text layout handle wrapping `cosmic_text::Buffer` on Linux.
pub struct TextLayout {
    buffer: Buffer,
    text: String,
    line_height: f32,
}

impl TextLayout {
    pub fn height(&self) -> Option<f32> {
        let mut max_y = 0.0f32;
        let mut count = 0usize;
        for run in self.buffer.layout_runs() {
            max_y = max_y.max(run.line_top + run.line_height);
            count += 1;
        }
        if count == 0 {
            Some(self.line_height)
        } else {
            Some(max_y.max(self.line_height))
        }
    }

    /// Returns `(x, y, line_height)` relative to layout origin for a UTF-16 code-unit offset.
    pub fn hit_test_utf16_position(&self, u16_pos: u32) -> Option<(f32, f32, f32)> {
        let target_byte = utf16_to_byte_offset(&self.text, u16_pos);
        let line_starts: Vec<usize> = {
            let mut starts = vec![0usize];
            for (i, b) in self.text.bytes().enumerate() {
                if b == b'\n' {
                    starts.push(i + 1);
                }
            }
            starts
        };

        let mut last_run_end: Option<(f32, f32, f32)> = None;
        for run in self.buffer.layout_runs() {
            let line_base = line_starts.get(run.line_i).copied().unwrap_or(0);
            let run_y = run.line_top;
            let run_h = run.line_height.max(self.line_height);
            let mut run_end_x = 0.0f32;

            for g in run.glyphs.iter() {
                let g_start = line_base + g.start;
                let g_end = line_base + g.end;
                if target_byte <= g_start {
                    return Some((g.x, run_y, run_h));
                }
                if target_byte > g_start && target_byte < g_end {
                    return Some((g.x + g.w * 0.5, run_y, run_h));
                }
                run_end_x = g.x + g.w;
            }
            last_run_end = Some((run_end_x, run_y, run_h));
            if let Some(next_line_start) = line_starts.get(run.line_i + 1) {
                if target_byte < *next_line_start {
                    return Some((run_end_x, run_y, run_h));
                }
            }
        }
        last_run_end.or(Some((0.0, 0.0, self.line_height)))
    }

    /// Maps a layout-local `(x, y)` point to the nearest UTF-16 code-unit offset.
    pub fn hit_test_point(&self, x: f32, y: f32) -> Option<u32> {
        let mut cursor = self.buffer.hit(x.max(0.0), y.max(0.0))?;
        if cursor.line >= self.buffer.lines.len() {
            return Some(byte_to_utf16_offset(&self.text, self.text.len()));
        }
        let mut line_start_byte = 0usize;
        for (i, line) in self.text.split('\n').enumerate() {
            if i == cursor.line {
                break;
            }
            line_start_byte += line.len() + 1;
        }
        let byte_idx = (line_start_byte + cursor.index).min(self.text.len());
        let _ = &mut cursor;
        Some(byte_to_utf16_offset(&self.text, byte_idx))
    }
}

pub struct GfxContext {
    pub font_scale: f32,
    pub ui_font_scale: f32,
    pub custom_font_family: String,
    pub fallback_font_family: String,
    primary_family_static: Option<&'static str>,
    fallback_family_static: Option<&'static str>,
    font_system: RefCell<FontSystem>,
    swash_cache: RefCell<SwashCache>,
    text_width_cache: RefCell<HashMap<(u8, u64), f32>>,
    text_height_cache: RefCell<HashMap<(u8, u64, u32), f32>>,
}

impl GfxContext {
    pub fn new() -> Result<Self, String> {
        let mut font_system = FontSystem::new_with_locale_and_db(
            "zh-CN".to_string(),
            cosmic_text::fontdb::Database::new(),
        );
        font_system.db_mut().load_system_fonts();
        // Only scan common dirs manually if fontdb found nothing (avoids duplicate scanning).
        if font_system.db().is_empty() {
            for dir in ["/usr/share/fonts", "/usr/local/share/fonts"] {
                let p = Path::new(dir);
                if p.exists() {
                    font_system.db_mut().load_fonts_dir(p);
                }
            }
            if let Ok(home) = std::env::var("HOME") {
                let user_fonts = Path::new(&home).join(".local/share/fonts");
                if user_fonts.exists() {
                    font_system.db_mut().load_fonts_dir(user_fonts);
                }
            }
        }
        let (content_scale, ui_scale) = compute_font_scales(100);
        Ok(Self {
            font_scale: content_scale,
            ui_font_scale: ui_scale,
            custom_font_family: String::new(),
            fallback_font_family: String::new(),
            primary_family_static: None,
            fallback_family_static: None,
            font_system: RefCell::new(font_system),
            swash_cache: RefCell::new(SwashCache::new()),
            text_width_cache: RefCell::new(HashMap::with_capacity(128)),
            text_height_cache: RefCell::new(HashMap::with_capacity(64)),
        })
    }

    /// Updates custom primary and fallback font families with zero cost when unchanged.
    /// Resolves names against the already-loaded `fontdb::Database` first so uninstalled
    /// prefixes never exhaust the interning table or trigger pointless cache/FontSystem rebuilds.
    pub fn set_font_families(&mut self, primary: &str, fallback: &str) {
        let p = primary.trim();
        let f = fallback.trim();
        if self.custom_font_family == p && self.fallback_font_family == f {
            return;
        }
        let (resolved_p, resolved_f) = {
            let fs = self.font_system.borrow();
            let db = fs.db();
            (
                resolve_installed_family(db, p),
                resolve_installed_family(db, f),
            )
        };
        let new_primary_static = resolved_p.as_deref().and_then(intern_font_family);
        let new_fb_static = resolved_f.as_deref().and_then(intern_font_family);

        self.custom_font_family.clear();
        self.custom_font_family.push_str(p);
        self.fallback_font_family.clear();
        self.fallback_font_family.push_str(f);

        let fb_changed = new_fb_static != self.fallback_family_static;
        let primary_changed = new_primary_static != self.primary_family_static;

        if fb_changed {
            self.fallback_family_static = new_fb_static;
            let empty = FontSystem::new_with_locale_and_db(
                "zh-CN".to_string(),
                cosmic_text::fontdb::Database::new(),
            );
            let old_fs = self.font_system.replace(empty);
            let (locale, db) = old_fs.into_locale_and_db();
            let new_fs = if let Some(fb_name) = new_fb_static {
                let fb = CustomLinuxFallback::new(fb_name, &locale);
                FontSystem::new_with_locale_and_db_and_fallback(locale, db, fb)
            } else {
                FontSystem::new_with_locale_and_db(locale, db)
            };
            self.font_system.replace(new_fs);
        }

        if primary_changed || fb_changed {
            self.primary_family_static = new_primary_static;
            self.text_width_cache.borrow_mut().clear();
            self.text_height_cache.borrow_mut().clear();
            *self.swash_cache.borrow_mut() = SwashCache::new();
        }
    }

    pub fn set_font_scales(&mut self, content_scale: f32, ui_scale: f32) {
        let c_sc = content_scale.clamp(0.65, 1.50);
        let u_sc = ui_scale.clamp(0.65, 1.50);
        if (self.font_scale - c_sc).abs() < 0.002 && (self.ui_font_scale - u_sc).abs() < 0.002 {
            return;
        }
        self.font_scale = c_sc;
        self.ui_font_scale = u_sc;
        self.text_width_cache.borrow_mut().clear();
        self.text_height_cache.borrow_mut().clear();
    }

    /// Drops transient glyph and text-measurement caches when the host sits idle/hidden.
    pub fn trim_caches(&self) {
        let mut wc = self.text_width_cache.borrow_mut();
        wc.clear();
        wc.shrink_to_fit();
        drop(wc);
        let mut hc = self.text_height_cache.borrow_mut();
        hc.clear();
        hc.shrink_to_fit();
        drop(hc);
        *self.swash_cache.borrow_mut() = SwashCache::new();
    }

    pub fn apply_scale_mode(&mut self, percent: i32, mode: copybox_core::models::UiScaleMode) {
        let (c_sc, u_sc) = mode.gfx_font_scales(percent);
        self.set_font_scales(c_sc, u_sc);
    }

    pub fn set_font_size_percent(&mut self, percent: i32) {
        let (c_sc, u_sc) = compute_font_scales(percent);
        self.set_font_scales(c_sc, u_sc);
    }

    fn build_buffer(
        &self,
        text: &str,
        role: FontRole,
        max_w: Option<f32>,
        wrap_mode: Wrap,
    ) -> (Buffer, f32) {
        let spec = role_spec(role, self.font_scale, self.ui_font_scale);
        let metrics = Metrics::new(spec.font_size, spec.line_height);
        let mut fs = self.font_system.borrow_mut();
        let mut buf = Buffer::new(&mut fs, metrics);
        buf.set_wrap(wrap_mode);
        buf.set_size(max_w, None);
        buf.set_text(
            text,
            &role_attrs_with_family(spec, self.primary_family_static),
            Shaping::Advanced,
            None,
        );
        buf.shape_until_scroll(&mut fs, false);
        (buf, spec.line_height)
    }

    pub fn measure_text_width(&self, text: &str, role: FontRole) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let cache_key = (role as u8, hash_text_fnv1a64(text));
        if let Some(&w) = self.text_width_cache.borrow().get(&cache_key) {
            return w;
        }
        let (buf, _) = self.build_buffer(text, role, None, Wrap::None);
        let mut width = 0.0f32;
        for run in buf.layout_runs() {
            width = width.max(run.line_w);
        }
        let mut cache = self.text_width_cache.borrow_mut();
        if cache.len() >= 1024 {
            cache.clear();
        }
        cache.insert(cache_key, width);
        width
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
        let (buf, line_h) = self.build_buffer(text, role, Some(max_width.max(40.0)), Wrap::WordOrGlyph);
        let mut max_y = 0.0f32;
        for run in buf.layout_runs() {
            max_y = max_y.max(run.line_top + run.line_height);
        }
        let result = max_y.max(line_h).max(18.0);
        let mut cache = self.text_height_cache.borrow_mut();
        if cache.len() >= 512 {
            cache.clear();
        }
        cache.insert(cache_key, result);
        result
    }

    pub fn create_text_input_multiline_layout(
        &self,
        text: &str,
        role: FontRole,
        max_w: f32,
    ) -> Option<TextLayout> {
        let (buffer, line_height) =
            self.build_buffer(text, role, Some(max_w.max(24.0)), Wrap::WordOrGlyph);
        Some(TextLayout {
            buffer,
            text: text.to_string(),
            line_height,
        })
    }

    pub fn create_multiline_layout(
        &self,
        text: &str,
        role: FontRole,
        max_w: f32,
    ) -> Option<TextLayout> {
        let (buffer, line_height) =
            self.build_buffer(text, role, Some(max_w.max(20.0)), Wrap::WordOrGlyph);
        Some(TextLayout {
            buffer,
            text: text.to_string(),
            line_height,
        })
    }

    pub fn caret_pos_in_layout(
        layout: &TextLayout,
        text: &str,
        char_idx: usize,
    ) -> Option<(f32, f32, f32)> {
        let u16_pos: u32 = text
            .chars()
            .take(char_idx)
            .map(|c| c.len_utf16() as u32)
            .sum();
        layout.hit_test_utf16_position(u16_pos)
    }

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
        let layout = if multiline {
            let Some(l) = self.create_text_input_multiline_layout(text, role, max_w) else {
                return text.chars().count();
            };
            l
        } else {
            let (buffer, line_height) = self.build_buffer(text, role, None, Wrap::None);
            TextLayout {
                buffer,
                text: text.to_string(),
                line_height,
            }
        };
        let py = if multiline {
            local_y.max(0.0)
        } else {
            layout.line_height * 0.5
        };
        if let Some(hit_u16) = layout.hit_test_point(local_x.max(0.0), py) {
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

    pub fn render_offscreen_png<F>(
        &self,
        dip_w: u32,
        dip_h: u32,
        scale: f32,
        out_png: &Path,
        draw_fn: F,
    ) -> Result<(), String>
    where
        F: FnOnce(&mut Canvas<'_>),
    {
        let px_w = ((dip_w as f32) * scale).round().max(1.0) as u32;
        let px_h = ((dip_h as f32) * scale).round().max(1.0) as u32;
        let mut pixmap = Pixmap::new(px_w, px_h).ok_or_else(|| "Pixmap::new failed".to_string())?;
        let mut thumbs = ThumbCache::new();
        {
            let mut canvas = Canvas::new(self, &mut pixmap, &mut thumbs, scale);
            draw_fn(&mut canvas);
        }
        if let Some(parent) = out_png.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        pixmap.save_png(out_png).map_err(|e| e.to_string())
    }

    pub fn sample_offscreen_corner_alphas<F>(
        &self,
        dip_w: u32,
        dip_h: u32,
        draw_fn: F,
    ) -> Result<[u8; 5], String>
    where
        F: FnOnce(&mut Canvas<'_>),
    {
        let w = dip_w.max(1);
        let h = dip_h.max(1);
        let mut pixmap = Pixmap::new(w, h).ok_or_else(|| "Pixmap::new failed".to_string())?;
        let mut thumbs = ThumbCache::new();
        {
            let mut canvas = Canvas::new(self, &mut pixmap, &mut thumbs, 1.0);
            draw_fn(&mut canvas);
        }
        let data = pixmap.data();
        let alpha_at = |x: u32, y: u32| -> u8 { data[((y * w + x) * 4 + 3) as usize] };
        Ok([
            alpha_at(0, 0),
            alpha_at(w - 1, 0),
            alpha_at(0, h - 1),
            alpha_at(w - 1, h - 1),
            alpha_at(w / 2, h / 2),
        ])
    }

    pub fn sample_offscreen_region_alpha_stats<F>(
        &self,
        dip_w: u32,
        dip_h: u32,
        region: RectF,
        draw_fn: F,
    ) -> Result<(u8, u8, usize), String>
    where
        F: FnOnce(&mut Canvas<'_>),
    {
        let w = dip_w.max(1);
        let h = dip_h.max(1);
        let mut pixmap = Pixmap::new(w, h).ok_or_else(|| "Pixmap::new failed".to_string())?;
        let mut thumbs = ThumbCache::new();
        {
            let mut canvas = Canvas::new(self, &mut pixmap, &mut thumbs, 1.0);
            draw_fn(&mut canvas);
        }
        let data = pixmap.data();
        let x0 = (region.x.max(0.0).floor() as u32).min(w);
        let y0 = (region.y.max(0.0).floor() as u32).min(h);
        let x1 = ((region.x + region.w).ceil().max(0.0) as u32).min(w);
        let y1 = ((region.y + region.h).ceil().max(0.0) as u32).min(h);
        let mut min_a = 255u8;
        let mut max_a = 0u8;
        let mut opaque_count = 0usize;
        for y in y0..y1 {
            for x in x0..x1 {
                let a = data[((y * w + x) * 4 + 3) as usize];
                min_a = min_a.min(a);
                max_a = max_a.max(a);
                if a == 255 {
                    opaque_count += 1;
                }
            }
        }
        Ok((min_a, max_a, opaque_count))
    }
}

fn load_pixmap_scaled(path: &Path, max_width: u32) -> Option<(Arc<Pixmap>, u32, u32)> {
    const MAX_IMG_BYTES: u64 = 32 * 1024 * 1024;
    const MAX_IMG_PIXELS: u64 = 36_000_000;
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() == 0 || meta.len() > MAX_IMG_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let reader = image::ImageReader::new(std::io::Cursor::new(&bytes))
        .with_guessed_format()
        .ok()?;
    let (dw, dh) = reader.into_dimensions().ok()?;
    if dw == 0 || dh == 0 || (dw as u64).saturating_mul(dh as u64) > MAX_IMG_PIXELS {
        return None;
    }
    let mut img = image::load_from_memory(&bytes).ok()?;
    let (mut w, mut h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return None;
    }
    let max_side = w.max(h);
    if max_width > 0 && max_side > max_width {
        let scale = max_width as f64 / max_side as f64;
        let nw = ((w as f64) * scale).round().max(1.0) as u32;
        let nh = ((h as f64) * scale).round().max(1.0) as u32;
        img = img.resize_exact(nw, nh, FilterType::Triangle);
        w = nw;
        h = nh;
    }
    let rgba = img.into_rgba8();
    let mut pixmap = Pixmap::new(w, h)?;
    let dst = pixmap.data_mut();
    for (src_px, dst_px) in rgba.as_raw().chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
        let a = src_px[3] as u32;
        let r = (src_px[0] as u32 * a + 127) / 255;
        let g = (src_px[1] as u32 * a + 127) / 255;
        let b = (src_px[2] as u32 * a + 127) / 255;
        dst_px[0] = r as u8;
        dst_px[1] = g as u8;
        dst_px[2] = b as u8;
        dst_px[3] = src_px[3];
    }
    Some((Arc::new(pixmap), w, h))
}

pub struct ThumbCache {
    map: HashMap<u32, HashMap<String, (Arc<Pixmap>, u32, u32, usize, u64)>>,
    icon_map: HashMap<String, (Arc<Pixmap>, u32, u32, u64)>,
    wallpaper_slot: Option<(String, u32, Arc<Pixmap>, u32, u32)>,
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
    const MAX_WALLPAPER_BYTES: usize = 12 * 1024 * 1024;
    const MAX_ICONS: usize = 96;
    const FAILED_TTL: Duration = Duration::from_secs(30);

    pub fn new() -> Self {
        Self::with_budget(Self::DEFAULT_MAX_ENTRIES, Self::DEFAULT_MAX_BYTES)
    }

    pub fn with_budget(max_entries: usize, max_bytes: usize) -> Self {
        Self {
            map: HashMap::new(),
            icon_map: HashMap::new(),
            wallpaper_slot: None,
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
        self.wallpaper_slot = None;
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

    pub fn get_or_load_icon(&mut self, path: &str) -> Option<(Arc<Pixmap>, u32, u32)> {
        if path.is_empty() {
            return None;
        }
        self.tick = self.tick.wrapping_add(1);
        let now_tick = self.tick;
        if let Some((pm, w, h, last)) = self.icon_map.get_mut(path) {
            *last = now_tick;
            return Some((Arc::clone(pm), *w, *h));
        }
        if let Some(&failed_at) = self.failed_icons.get(path) {
            if failed_at.elapsed() < Self::FAILED_TTL {
                return None;
            }
            self.failed_icons.remove(path);
        }
        let Some((pm, w, h)) = load_pixmap_scaled(Path::new(path), 64) else {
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
            .insert(path.to_string(), (Arc::clone(&pm), w, h, now_tick));
        Some((pm, w, h))
    }

    pub fn get_or_load(&mut self, path: &str, max_w: u32) -> Option<(Arc<Pixmap>, u32, u32)> {
        if path.is_empty() {
            return None;
        }
        self.tick = self.tick.wrapping_add(1);
        let now_tick = self.tick;
        if let Some((pm, w, h, _, last)) = self
            .map
            .get_mut(&max_w)
            .and_then(|bucket| bucket.get_mut(path))
        {
            *last = now_tick;
            return Some((Arc::clone(pm), *w, *h));
        }
        if max_w >= 1000 {
            if let Some((ref wp_path, wp_max_w, ref pm, w, h)) = self.wallpaper_slot {
                if wp_max_w == max_w && wp_path == path {
                    return Some((Arc::clone(pm), w, h));
                }
            }
        }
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
        let Some((pm, w, h)) = load_pixmap_scaled(p, max_w) else {
            record_fail(&mut self.failed_thumbs);
            return None;
        };
        let entry_bytes = (w as usize).saturating_mul(h as usize).saturating_mul(4);
        // Never allow a single oversized bitmap to thrash/evict the normal thumbnail cache.
        if entry_bytes > self.max_bytes / 2 {
            if max_w >= 1000 && entry_bytes <= Self::MAX_WALLPAPER_BYTES {
                self.wallpaper_slot = Some((path.to_string(), max_w, Arc::clone(&pm), w, h));
            }
            return Some((pm, w, h));
        }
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
            .insert(path.to_string(), (Arc::clone(&pm), w, h, entry_bytes, now_tick));
        Some((pm, w, h))
    }
}

/// Software RGBA premultiplied framebuffer backing surface for X11 32-bit ARGB & Wayland `wl_shm`.
pub struct SkiaSurface {
    pub width: u32,
    pub height: u32,
    pixmap: Pixmap,
    scratch_mask: Option<Mask>,
}

impl SkiaSurface {
    pub fn new(width: u32, height: u32) -> Result<Self, String> {
        let w = width.max(1);
        let h = height.max(1);
        let pixmap = Pixmap::new(w, h).ok_or_else(|| "Pixmap::new failed".to_string())?;
        Ok(Self {
            width: w,
            height: h,
            pixmap,
            scratch_mask: None,
        })
    }

    pub fn ensure_size(&mut self, width: u32, height: u32) -> Result<(), String> {
        let w = width.max(1);
        let h = height.max(1);
        if self.width == w && self.height == h {
            return Ok(());
        }
        self.pixmap = Pixmap::new(w, h).ok_or_else(|| "Pixmap::new failed".to_string())?;
        self.scratch_mask = None;
        self.width = w;
        self.height = h;
        Ok(())
    }

    pub fn render<F>(
        &mut self,
        gfx: &GfxContext,
        thumbs: &mut ThumbCache,
        dpi_scale: f32,
        draw_fn: F,
    ) where
        F: FnOnce(&mut Canvas<'_>),
    {
        self.pixmap.fill(tiny_skia::Color::TRANSPARENT);
        let reused_scratch = self.scratch_mask.take();
        let mut canvas = Canvas::new_with_scratch(
            gfx,
            &mut self.pixmap,
            thumbs,
            dpi_scale,
            reused_scratch,
        );
        draw_fn(&mut canvas);
        self.scratch_mask = canvas.into_scratch_mask();
    }

    pub fn pixels_rgba(&self) -> &[u8] {
        self.pixmap.data()
    }

    /// Converts premultiplied RGBA pixels into premultiplied BGRA (X11/Wayland ARGB8888 LE).
    pub fn write_premultiplied_bgra(&self, out: &mut Vec<u8>) {
        let src = self.pixmap.data();
        out.resize(src.len(), 0);
        self.write_premultiplied_bgra_to_slice(out);
    }

    /// Zero-intermediate-copy premultiplied RGBA -> BGRA write directly into an `wl_shm` slice.
    pub fn write_premultiplied_bgra_to_slice(&self, dst: &mut [u8]) {
        let src = self.pixmap.data();
        let len = src.len().min(dst.len());
        for (s, d) in src[..len].chunks_exact(4).zip(dst[..len].chunks_exact_mut(4)) {
            let px = u32::from_ne_bytes([s[0], s[1], s[2], s[3]]);
            let swapped = (px & 0xFF00_FF00) | ((px & 0x00FF_0000) >> 16) | ((px & 0x0000_00FF) << 16);
            d.copy_from_slice(&swapped.to_ne_bytes());
        }
    }

    pub fn save_png(&self, path: &Path) -> Result<(), String> {
        self.pixmap
            .save_png(path)
            .map_err(|e| format!("save_png failed: {e}"))
    }
}

fn build_rounded_rect_path(rect: RectF, radius: f32) -> Option<SkiaPath> {
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return None;
    }
    let r = radius.max(0.0).min(rect.w * 0.5).min(rect.h * 0.5);
    if r <= 0.1 {
        let mut pb = PathBuilder::new();
        pb.push_rect(tiny_skia::Rect::from_xywh(rect.x, rect.y, rect.w, rect.h)?);
        return pb.finish();
    }
    // Standard cubic Bezier quarter-circle constant
    const K: f32 = 0.552_284_8;
    let c = r * K;
    let x0 = rect.x;
    let y0 = rect.y;
    let x1 = rect.x + rect.w;
    let y1 = rect.y + rect.h;

    let mut pb = PathBuilder::new();
    pb.move_to(x0 + r, y0);
    pb.line_to(x1 - r, y0);
    pb.cubic_to(x1 - r + c, y0, x1, y0 + r - c, x1, y0 + r);
    pb.line_to(x1, y1 - r);
    pb.cubic_to(x1, y1 - r + c, x1 - r + c, y1, x1 - r, y1);
    pb.line_to(x0 + r, y1);
    pb.cubic_to(x0 + r - c, y1, x0, y1 - r + c, x0, y1 - r);
    pb.line_to(x0, y0 + r);
    pb.cubic_to(x0, y0 + r - c, x0 + r - c, y0, x0 + r, y0);
    pb.close();
    pb.finish()
}

fn build_circle_path(cx: f32, cy: f32, r: f32) -> Option<SkiaPath> {
    if r <= 0.0 {
        return None;
    }
    PathBuilder::from_circle(cx, cy, r)
}

#[inline]
fn solid_paint(color: Rgba) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(color.r, color.g, color.b, color.a);
    p.anti_alias = true;
    p
}

#[derive(Clone, Copy)]
struct ClipEntry {
    rounded_mask_idx: Option<usize>,
    bounds: (i32, i32, i32, i32), // pixel space x0, y0, x1, y1 (exclusive)
    is_rounded: bool,
}

#[derive(Clone, Copy)]
enum ActiveMask {
    None,
    Rounded(usize),
    Scratch,
}

struct SkiaTarget<'a> {
    pixmap: &'a mut Pixmap,
    dpi_scale: f32,
    clip_stack: Vec<ClipEntry>,
    rounded_masks: Vec<(Mask, (i32, i32, i32, i32))>,
    scratch_mask: Option<Mask>,
    scratch_bounds: (i32, i32, i32, i32),
    scratch_rounded_idx: Option<usize>,
    scratch_valid: bool,
}

#[inline(always)]
fn fast_div255(v: u32) -> u32 {
    (v + 1 + (v >> 8)) >> 8
}

#[inline(always)]
fn blend_pixel_raw(
    data: &mut [u8],
    buf_w: i32,
    rounded_mask: Option<&[u8]>,
    x: i32,
    y: i32,
    sr: u32,
    sg: u32,
    sb: u32,
    sa: u32,
) {
    let mut eff_a = sa;
    let p_idx = (y * buf_w + x) as usize;
    if let Some(mask) = rounded_mask {
        let m = mask[p_idx] as u32;
        if m == 0 {
            return;
        }
        if m < 255 {
            eff_a = fast_div255(eff_a * m);
            if eff_a == 0 {
                return;
            }
        }
    }
    let (er, eg, eb) = if eff_a == sa {
        (sr, sg, sb)
    } else {
        (
            (sr * eff_a + sa / 2) / sa,
            (sg * eff_a + sa / 2) / sa,
            (sb * eff_a + sa / 2) / sa,
        )
    };
    let idx = p_idx * 4;
    let inv_a = 255 - eff_a;
    data[idx] = (er + fast_div255(data[idx] as u32 * inv_a)).min(255) as u8;
    data[idx + 1] = (eg + fast_div255(data[idx + 1] as u32 * inv_a)).min(255) as u8;
    data[idx + 2] = (eb + fast_div255(data[idx + 2] as u32 * inv_a)).min(255) as u8;
    data[idx + 3] = (eff_a + fast_div255(data[idx + 3] as u32 * inv_a)).min(255) as u8;
}

impl<'a> SkiaTarget<'a> {
    fn new_with_scratch(
        pixmap: &'a mut Pixmap,
        dpi_scale: f32,
        scratch_mask: Option<Mask>,
    ) -> Self {
        let valid_scratch = scratch_mask
            .filter(|m| m.width() == pixmap.width() && m.height() == pixmap.height());
        Self {
            pixmap,
            dpi_scale: dpi_scale.max(0.25),
            clip_stack: Vec::new(),
            rounded_masks: Vec::new(),
            scratch_mask: valid_scratch,
            scratch_bounds: (0, 0, 0, 0),
            scratch_rounded_idx: None,
            scratch_valid: false,
        }
    }

    #[inline]
    fn transform(&self) -> Transform {
        Transform::from_scale(self.dpi_scale, self.dpi_scale)
    }

    #[inline]
    fn full_bounds(&self) -> (i32, i32, i32, i32) {
        (0, 0, self.pixmap.width() as i32, self.pixmap.height() as i32)
    }

    #[inline]
    fn current_bounds(&self) -> (i32, i32, i32, i32) {
        if let Some(top) = self.clip_stack.last() {
            top.bounds
        } else {
            self.full_bounds()
        }
    }

    #[inline]
    fn current_rounded_idx(&self) -> Option<usize> {
        self.clip_stack.last().and_then(|e| e.rounded_mask_idx)
    }

    fn fill_mask_rect(data: &mut [u8], w: i32, h: i32, bounds: (i32, i32, i32, i32), val: u8) {
        let bx0 = bounds.0.clamp(0, w);
        let by0 = bounds.1.clamp(0, h);
        let bx1 = bounds.2.clamp(bx0, w);
        let by1 = bounds.3.clamp(by0, h);
        if bx0 >= bx1 || by0 >= by1 {
            return;
        }
        for y in by0..by1 {
            let row = (y * w) as usize;
            data[row + bx0 as usize..row + bx1 as usize].fill(val);
        }
    }

    fn prepare_active_mask(&mut self) -> ActiveMask {
        let cur_bounds = self.current_bounds();
        let rounded_idx = self.current_rounded_idx();
        let w = self.pixmap.width() as i32;
        let h = self.pixmap.height() as i32;

        if rounded_idx.is_none() && cur_bounds == (0, 0, w, h) {
            return ActiveMask::None;
        }
        if let Some(idx) = rounded_idx {
            if let Some((_, rb)) = self.rounded_masks.get(idx) {
                if *rb == cur_bounds {
                    return ActiveMask::Rounded(idx);
                }
            }
        }
        if self.scratch_valid
            && self.scratch_rounded_idx == rounded_idx
            && self.scratch_bounds == cur_bounds
        {
            return ActiveMask::Scratch;
        }
        if self.scratch_mask.is_none() {
            let Some(m) = Mask::new(self.pixmap.width(), self.pixmap.height()) else {
                return rounded_idx.map_or(ActiveMask::None, ActiveMask::Rounded);
            };
            self.scratch_mask = Some(m);
            self.scratch_valid = false;
        }

        let Some(ref mut scratch) = self.scratch_mask else {
            return ActiveMask::None;
        };
        if let Some(idx) = rounded_idx {
            if let Some((rm, _)) = self.rounded_masks.get(idx) {
                scratch.data_mut().copy_from_slice(rm.data());
                let data = scratch.data_mut();
                let (bx0, by0, bx1, by1) = cur_bounds;
                for y in 0..h {
                    let row = (y * w) as usize;
                    if y < by0 || y >= by1 {
                        data[row..row + w as usize].fill(0);
                    } else {
                        if bx0 > 0 {
                            data[row..row + bx0 as usize].fill(0);
                        }
                        if bx1 < w {
                            data[row + bx1 as usize..row + w as usize].fill(0);
                        }
                    }
                }
            }
        } else {
            let data = scratch.data_mut();
            if !self.scratch_valid || self.scratch_rounded_idx.is_some() {
                data.fill(0);
            } else {
                Self::fill_mask_rect(data, w, h, self.scratch_bounds, 0);
            }
            Self::fill_mask_rect(data, w, h, cur_bounds, 255);
        }
        self.scratch_bounds = cur_bounds;
        self.scratch_rounded_idx = rounded_idx;
        self.scratch_valid = true;
        ActiveMask::Scratch
    }

    fn rect_to_px_bounds(&self, rect: RectF) -> (i32, i32, i32, i32) {
        let s = self.dpi_scale;
        let w = self.pixmap.width() as i32;
        let h = self.pixmap.height() as i32;
        let x0 = (rect.x * s).floor() as i32;
        let y0 = (rect.y * s).floor() as i32;
        let x1 = ((rect.x + rect.w) * s).ceil() as i32;
        let y1 = ((rect.y + rect.h) * s).ceil() as i32;
        let (px0, py0, px1, py1) = self.current_bounds();
        let ix0 = x0.max(px0).clamp(0, w);
        let iy0 = y0.max(py0).clamp(0, h);
        let ix1 = x1.min(px1).clamp(ix0, w);
        let iy1 = y1.min(py1).clamp(iy0, h);
        (ix0, iy0, ix1, iy1)
    }

    #[inline]
    fn push_axis_clip(&mut self, rect: RectF) {
        let bounds = self.rect_to_px_bounds(rect);
        let rounded_mask_idx = self.current_rounded_idx();
        self.clip_stack.push(ClipEntry {
            rounded_mask_idx,
            bounds,
            is_rounded: false,
        });
    }

    fn push_rounded_clip(&mut self, rect: RectF, radius: f32) -> bool {
        if radius <= 0.5 {
            return false;
        }
        let Some(path) = build_rounded_rect_path(rect, radius) else {
            return false;
        };
        let Some(mut mask) = Mask::new(self.pixmap.width(), self.pixmap.height()) else {
            return false;
        };
        let prev_bounds = self.current_bounds();
        let prev_rounded = self.current_rounded_idx();
        mask.fill_path(&path, FillRule::Winding, true, self.transform());
        if let Some(prev_idx) = prev_rounded {
            if let Some((prev_mask, _)) = self.rounded_masks.get(prev_idx) {
                for (d, s) in mask.data_mut().iter_mut().zip(prev_mask.data().iter()) {
                    *d = ((*d as u32 * *s as u32 + 127) / 255) as u8;
                }
            }
        }
        let bounds = self.rect_to_px_bounds(rect);
        let w = self.pixmap.width() as i32;
        let h = self.pixmap.height() as i32;
        if prev_bounds != (0, 0, w, h) {
            let (bx0, by0, bx1, by1) = bounds;
            let data = mask.data_mut();
            for y in 0..h {
                let row = (y * w) as usize;
                if y < by0 || y >= by1 {
                    data[row..row + w as usize].fill(0);
                } else {
                    if bx0 > 0 {
                        data[row..row + bx0 as usize].fill(0);
                    }
                    if bx1 < w {
                        data[row + bx1 as usize..row + w as usize].fill(0);
                    }
                }
            }
        }
        let idx = self.rounded_masks.len();
        self.rounded_masks.push((mask, bounds));
        self.clip_stack.push(ClipEntry {
            rounded_mask_idx: Some(idx),
            bounds,
            is_rounded: true,
        });
        true
    }

    fn pop_clip(&mut self, expected_rounded: bool) {
        if let Some(top) = self.clip_stack.last() {
            debug_assert_eq!(top.is_rounded, expected_rounded);
            if top.is_rounded == expected_rounded {
                if let Some(e) = self.clip_stack.pop() {
                    if e.is_rounded {
                        if let Some(idx) = e.rounded_mask_idx {
                            if idx + 1 == self.rounded_masks.len() {
                                self.rounded_masks.pop();
                                if self.scratch_rounded_idx == Some(idx) {
                                    self.scratch_valid = false;
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    fn clear(&mut self, color: Rgba) {
        if color.a == 0 {
            self.pixmap.fill(tiny_skia::Color::TRANSPARENT);
            return;
        }
        let c = tiny_skia::Color::from_rgba8(color.r, color.g, color.b, color.a);
        self.pixmap.fill(c);
    }

    fn fill_rect(&mut self, rect: RectF, color: Rgba) {
        if color.a == 0 || rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let Some(sk_rect) = tiny_skia::Rect::from_xywh(rect.x, rect.y, rect.w, rect.h) else {
            return;
        };
        let paint = solid_paint(color);
        let ts = self.transform();
        let active = self.prepare_active_mask();
        let mask = match active {
            ActiveMask::None => None,
            ActiveMask::Rounded(i) => self.rounded_masks.get(i).map(|(m, _)| m),
            ActiveMask::Scratch => self.scratch_mask.as_ref(),
        };
        self.pixmap.fill_rect(sk_rect, &paint, ts, mask);
    }

    fn fill_rounded(&mut self, rect: RectF, radius: f32, color: Rgba) {
        if color.a == 0 || rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let Some(path) = build_rounded_rect_path(rect, radius) else {
            return;
        };
        let paint = solid_paint(color);
        let ts = self.transform();
        let active = self.prepare_active_mask();
        let mask = match active {
            ActiveMask::None => None,
            ActiveMask::Rounded(i) => self.rounded_masks.get(i).map(|(m, _)| m),
            ActiveMask::Scratch => self.scratch_mask.as_ref(),
        };
        self.pixmap
            .fill_path(&path, &paint, FillRule::Winding, ts, mask);
    }

    fn stroke_rounded(&mut self, rect: RectF, radius: f32, width: f32, color: Rgba) {
        if color.a == 0 || width <= 0.0 || rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let Some(path) = build_rounded_rect_path(rect, radius) else {
            return;
        };
        let paint = solid_paint(color);
        let stroke = Stroke {
            width,
            ..Default::default()
        };
        let ts = self.transform();
        let active = self.prepare_active_mask();
        let mask = match active {
            ActiveMask::None => None,
            ActiveMask::Rounded(i) => self.rounded_masks.get(i).map(|(m, _)| m),
            ActiveMask::Scratch => self.scratch_mask.as_ref(),
        };
        self.pixmap.stroke_path(&path, &paint, &stroke, ts, mask);
    }

    fn fill_circle(&mut self, cx: f32, cy: f32, r: f32, color: Rgba) {
        if color.a == 0 || r <= 0.0 {
            return;
        }
        let Some(path) = build_circle_path(cx, cy, r) else {
            return;
        };
        let paint = solid_paint(color);
        let ts = self.transform();
        let active = self.prepare_active_mask();
        let mask = match active {
            ActiveMask::None => None,
            ActiveMask::Rounded(i) => self.rounded_masks.get(i).map(|(m, _)| m),
            ActiveMask::Scratch => self.scratch_mask.as_ref(),
        };
        self.pixmap
            .fill_path(&path, &paint, FillRule::Winding, ts, mask);
    }

    fn stroke_circle(&mut self, cx: f32, cy: f32, r: f32, stroke_w: f32, color: Rgba) {
        if color.a == 0 || stroke_w <= 0.0 || r <= 0.0 {
            return;
        }
        let Some(path) = build_circle_path(cx, cy, r) else {
            return;
        };
        let paint = solid_paint(color);
        let stroke = Stroke {
            width: stroke_w,
            ..Default::default()
        };
        let ts = self.transform();
        let active = self.prepare_active_mask();
        let mask = match active {
            ActiveMask::None => None,
            ActiveMask::Rounded(i) => self.rounded_masks.get(i).map(|(m, _)| m),
            ActiveMask::Scratch => self.scratch_mask.as_ref(),
        };
        self.pixmap.stroke_path(&path, &paint, &stroke, ts, mask);
    }

    fn draw_line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, stroke_w: f32, color: Rgba) {
        if color.a == 0 || stroke_w <= 0.0 {
            return;
        }
        let mut pb = PathBuilder::new();
        pb.move_to(x1, y1);
        pb.line_to(x2, y2);
        let Some(path) = pb.finish() else { return };
        let paint = solid_paint(color);
        let stroke = Stroke {
            width: stroke_w,
            ..Default::default()
        };
        let ts = self.transform();
        let active = self.prepare_active_mask();
        let mask = match active {
            ActiveMask::None => None,
            ActiveMask::Rounded(i) => self.rounded_masks.get(i).map(|(m, _)| m),
            ActiveMask::Scratch => self.scratch_mask.as_ref(),
        };
        self.pixmap.stroke_path(&path, &paint, &stroke, ts, mask);
    }

    fn draw_buffer(
        &mut self,
        gfx: &GfxContext,
        buffer: &Buffer,
        origin_x: f32,
        origin_y: f32,
        default_color: Rgba,
        align: TextAlign,
        v_center: bool,
        box_rect: Option<RectF>,
    ) {
        let scale = self.dpi_scale;
        let mut total_h = 0.0f32;
        for run in buffer.layout_runs() {
            total_h = total_h.max(run.line_top + run.line_height);
        }
        let y_shift = if v_center {
            if let Some(r) = box_rect {
                ((r.h - total_h) * 0.5).max(0.0)
            } else {
                0.0
            }
        } else {
            0.0
        };

        let buf_w = self.pixmap.width() as i32;
        let buf_h = self.pixmap.height() as i32;
        let (cx0, cy0, cx1, cy1) = self.current_bounds();
        let bx0 = cx0.max(0);
        let by0 = cy0.max(0);
        let bx1 = cx1.min(buf_w);
        let by1 = cy1.min(buf_h);
        if bx0 >= bx1 || by0 >= by1 {
            return;
        }
        let rounded_idx = self.current_rounded_idx();
        let rounded_mask: Option<&[u8]> =
            rounded_idx.and_then(|i| self.rounded_masks.get(i)).map(|(m, _)| m.data());
        let data = self.pixmap.data_mut();

        let mut fs = gfx.font_system.borrow_mut();
        let mut sc = gfx.swash_cache.borrow_mut();

        for run in buffer.layout_runs() {
            let x_shift = if let Some(r) = box_rect {
                match align {
                    TextAlign::Left => 0.0,
                    TextAlign::Center => ((r.w - run.line_w) * 0.5).max(0.0),
                    TextAlign::Right => (r.w - run.line_w).max(0.0),
                }
            } else {
                0.0
            };

            for glyph in run.glyphs.iter() {
                let col = match glyph.color_opt {
                    Some(c) => Rgba::new(c.r(), c.g(), c.b(), c.a()),
                    None => default_color,
                };
                if col.a == 0 {
                    continue;
                }
                let phys = glyph.physical(
                    (
                        (origin_x + x_shift) * scale,
                        (origin_y + y_shift + run.line_y) * scale,
                    ),
                    scale,
                );
                let Some(img) = sc.get_image(&mut fs, phys.cache_key) else {
                    continue;
                };
                let gx = phys.x + img.placement.left;
                let gy = phys.y - img.placement.top;
                let gw = img.placement.width as i32;
                let gh = img.placement.height as i32;
                if gw <= 0 || gh <= 0 {
                    continue;
                }
                let py_start = (by0 - gy).max(0);
                let py_end = (by1 - gy).min(gh);
                let px_start = (bx0 - gx).max(0);
                let px_end = (bx1 - gx).min(gw);
                if py_start >= py_end || px_start >= px_end {
                    continue;
                }

                match img.content {
                    SwashContent::Mask => {
                        let ca = col.a as u32;
                        let cr = col.r as u32;
                        let cg = col.g as u32;
                        let cb = col.b as u32;
                        for py in py_start..py_end {
                            let row = (py * gw) as usize;
                            let dy = gy + py;
                            for px in px_start..px_end {
                                let cov = img.data[row + px as usize] as u32;
                                if cov == 0 {
                                    continue;
                                }
                                let eff_a = fast_div255(ca * cov);
                                if eff_a == 0 {
                                    continue;
                                }
                                let sr = fast_div255(cr * eff_a);
                                let sg = fast_div255(cg * eff_a);
                                let sb = fast_div255(cb * eff_a);
                                blend_pixel_raw(
                                    data,
                                    buf_w,
                                    rounded_mask,
                                    gx + px,
                                    dy,
                                    sr,
                                    sg,
                                    sb,
                                    eff_a,
                                );
                            }
                        }
                    }
                    SwashContent::SubpixelMask => {
                        let ca = col.a as u32;
                        let cr = col.r as u32;
                        let cg = col.g as u32;
                        let cb = col.b as u32;
                        for py in py_start..py_end {
                            let row = (py * gw * 3) as usize;
                            let dy = gy + py;
                            for px in px_start..px_end {
                                let off = row + (px * 3) as usize;
                                let cov = (img.data[off] as u32
                                    + img.data[off + 1] as u32
                                    + img.data[off + 2] as u32)
                                    / 3;
                                if cov == 0 {
                                    continue;
                                }
                                let eff_a = fast_div255(ca * cov);
                                if eff_a == 0 {
                                    continue;
                                }
                                let sr = fast_div255(cr * eff_a);
                                let sg = fast_div255(cg * eff_a);
                                let sb = fast_div255(cb * eff_a);
                                blend_pixel_raw(
                                    data,
                                    buf_w,
                                    rounded_mask,
                                    gx + px,
                                    dy,
                                    sr,
                                    sg,
                                    sb,
                                    eff_a,
                                );
                            }
                        }
                    }
                    SwashContent::Color => {
                        let ca = col.a as u32;
                        for py in py_start..py_end {
                            let row = (py * gw * 4) as usize;
                            let dy = gy + py;
                            for px in px_start..px_end {
                                let off = row + (px * 4) as usize;
                                let a = fast_div255(img.data[off + 3] as u32 * ca);
                                if a == 0 {
                                    continue;
                                }
                                let sr = fast_div255(img.data[off] as u32 * a);
                                let sg = fast_div255(img.data[off + 1] as u32 * a);
                                let sb = fast_div255(img.data[off + 2] as u32 * a);
                                blend_pixel_raw(
                                    data,
                                    buf_w,
                                    rounded_mask,
                                    gx + px,
                                    dy,
                                    sr,
                                    sg,
                                    sb,
                                    a,
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    fn draw_buffer_range_highlights(
        &mut self,
        buffer: &Buffer,
        full_text: &str,
        origin_x: f32,
        origin_y: f32,
        clip: RectF,
        ranges: &[(u32, u32)],
        color: Rgba,
        align: TextAlign,
        v_center: bool,
        box_rect: Option<RectF>,
    ) {
        if ranges.is_empty() || color.a == 0 {
            return;
        }
        let byte_ranges: Vec<(usize, usize)> = ranges
            .iter()
            .filter(|(_, l)| *l > 0)
            .map(|&(s, l)| {
                let bs = utf16_to_byte_offset(full_text, s);
                let be = utf16_to_byte_offset(full_text, s + l);
                (bs, be)
            })
            .filter(|(s, e)| e > s)
            .collect();
        if byte_ranges.is_empty() {
            return;
        }
        let mut total_h = 0.0f32;
        for run in buffer.layout_runs() {
            total_h = total_h.max(run.line_top + run.line_height);
        }
        let y_shift = if v_center {
            box_rect
                .map(|r| ((r.h - total_h) * 0.5).max(0.0))
                .unwrap_or(0.0)
        } else {
            0.0
        };
        let mut line_starts = vec![0usize];
        for (i, b) in full_text.bytes().enumerate() {
            if b == b'\n' {
                line_starts.push(i + 1);
            }
        }

        for run in buffer.layout_runs() {
            let x_shift = if let Some(r) = box_rect {
                match align {
                    TextAlign::Left => 0.0,
                    TextAlign::Center => ((r.w - run.line_w) * 0.5).max(0.0),
                    TextAlign::Right => (r.w - run.line_w).max(0.0),
                }
            } else {
                0.0
            };
            let line_base = line_starts.get(run.line_i).copied().unwrap_or(0);
            for &(bs, be) in &byte_ranges {
                let mut seg_x0: Option<f32> = None;
                let mut seg_x1: f32 = 0.0;
                for g in run.glyphs.iter() {
                    let gs = line_base + g.start;
                    let ge = line_base + g.end;
                    if ge > bs && gs < be {
                        if seg_x0.is_none() {
                            seg_x0 = Some(origin_x + x_shift + g.x);
                        }
                        seg_x1 = origin_x + x_shift + g.x + g.w;
                    }
                }
                if let Some(rx0) = seg_x0 {
                    let x0 = (rx0 - 1.0).max(clip.x);
                    let y0 = (origin_y + y_shift + run.line_top).max(clip.y);
                    let x1 = (seg_x1 + 1.0).min(clip.x + clip.w);
                    let y1 = (origin_y + y_shift + run.line_top + run.line_height)
                        .min(clip.y + clip.h);
                    if x1 > x0 + 0.5 && y1 > y0 + 0.5 {
                        self.fill_rounded(RectF::new(x0, y0, x1 - x0, y1 - y0), 3.0, color);
                    }
                }
            }
        }
    }

    fn draw_pixmap_rect(&mut self, pm: &Pixmap, dest: RectF, opacity: f32) {
        if dest.w <= 0.0 || dest.h <= 0.0 || pm.width() == 0 || pm.height() == 0 {
            return;
        }
        let sx = dest.w / pm.width() as f32;
        let sy = dest.h / pm.height() as f32;
        let ts = self
            .transform()
            .pre_translate(dest.x, dest.y)
            .pre_scale(sx, sy);
        let paint = PixmapPaint {
            opacity: opacity.clamp(0.0, 1.0),
            quality: FilterQuality::Bilinear,
            ..Default::default()
        };
        let active = self.prepare_active_mask();
        let mask = match active {
            ActiveMask::None => None,
            ActiveMask::Rounded(i) => self.rounded_masks.get(i).map(|(m, _)| m),
            ActiveMask::Scratch => self.scratch_mask.as_ref(),
        };
        self.pixmap.draw_pixmap(0, 0, pm.as_ref(), &paint, ts, mask);
    }

    fn draw_pixmap_cover_rounded(
        &mut self,
        pm: &Pixmap,
        dest: RectF,
        radius: f32,
        opacity: f32,
    ) {
        let bw = pm.width() as f32;
        let bh = pm.height() as f32;
        if bw <= 0.0 || bh <= 0.0 || dest.w <= 0.0 || dest.h <= 0.0 {
            return;
        }
        let scale = (dest.w / bw).max(dest.h / bh);
        let dw = bw * scale;
        let dh = bh * scale;
        let dx = dest.x + (dest.w - dw) * 0.5;
        let dy = dest.y + (dest.h - dh) * 0.5;
        if radius <= 0.5 {
            let pushed = self.clip_stack.len();
            self.push_axis_clip(dest);
            self.draw_pixmap_rect(pm, RectF::new(dx, dy, dw, dh), opacity);
            if self.clip_stack.len() > pushed {
                self.pop_clip(false);
            }
            return;
        }
        let Some(path) = build_rounded_rect_path(dest, radius) else {
            return;
        };
        let pattern_ts = Transform::from_translate(dx, dy).pre_scale(scale, scale);
        let mut paint = Paint::default();
        paint.anti_alias = true;
        paint.shader = Pattern::new(
            pm.as_ref(),
            SpreadMode::Pad,
            FilterQuality::Bilinear,
            opacity.clamp(0.0, 1.0),
            pattern_ts,
        );
        let ts = self.transform();
        let active = self.prepare_active_mask();
        let mask = match active {
            ActiveMask::None => None,
            ActiveMask::Rounded(i) => self.rounded_masks.get(i).map(|(m, _)| m),
            ActiveMask::Scratch => self.scratch_mask.as_ref(),
        };
        self.pixmap
            .fill_path(&path, &paint, FillRule::Winding, ts, mask);
    }
}

pub struct Canvas<'a> {
    pub gfx: &'a GfxContext,
    pub thumbs: &'a mut ThumbCache,
    target: RefCell<SkiaTarget<'a>>,
}

impl<'a> Canvas<'a> {
    pub fn new(
        gfx: &'a GfxContext,
        pixmap: &'a mut Pixmap,
        thumbs: &'a mut ThumbCache,
        dpi_scale: f32,
    ) -> Self {
        Self::new_with_scratch(gfx, pixmap, thumbs, dpi_scale, None)
    }

    pub(crate) fn new_with_scratch(
        gfx: &'a GfxContext,
        pixmap: &'a mut Pixmap,
        thumbs: &'a mut ThumbCache,
        dpi_scale: f32,
        scratch_mask: Option<Mask>,
    ) -> Self {
        Self {
            gfx,
            thumbs,
            target: RefCell::new(SkiaTarget::new_with_scratch(
                pixmap,
                dpi_scale,
                scratch_mask,
            )),
        }
    }

    pub(crate) fn into_scratch_mask(self) -> Option<Mask> {
        self.target.into_inner().scratch_mask
    }

    pub fn clear(&self, color: Rgba) {
        self.target.borrow_mut().clear(color);
    }

    pub fn push_clip(&self, rect: RectF) {
        self.target.borrow_mut().push_axis_clip(rect);
    }

    pub fn pop_clip(&self) {
        self.target.borrow_mut().pop_clip(false);
    }

    pub fn push_rounded_clip(&self, rect: RectF, radius: f32) -> bool {
        self.target.borrow_mut().push_rounded_clip(rect, radius)
    }

    pub fn pop_rounded_clip(&self) {
        self.target.borrow_mut().pop_clip(true);
    }

    pub fn fill_rect(&self, rect: RectF, color: Rgba) {
        self.target.borrow_mut().fill_rect(rect, color);
    }

    pub fn fill_rounded(&self, rect: RectF, radius: f32, color: Rgba) {
        self.target.borrow_mut().fill_rounded(rect, radius, color);
    }

    pub fn fill_top_rounded(&self, rect: RectF, radius: f32, color: Rgba) {
        if radius <= 0.5 {
            self.fill_rect(rect, color);
            return;
        }
        let mut t = self.target.borrow_mut();
        t.push_axis_clip(rect);
        t.fill_rounded(
            RectF::new(rect.x, rect.y, rect.w, rect.h + radius),
            radius,
            color,
        );
        t.pop_clip(false);
    }

    pub fn fill_bottom_rounded(&self, rect: RectF, radius: f32, color: Rgba) {
        if radius <= 0.5 {
            self.fill_rect(rect, color);
            return;
        }
        let mut t = self.target.borrow_mut();
        t.push_axis_clip(rect);
        t.fill_rounded(
            RectF::new(rect.x, rect.y - radius, rect.w, rect.h + radius),
            radius,
            color,
        );
        t.pop_clip(false);
    }

    pub fn stroke_rounded(&self, rect: RectF, radius: f32, width: f32, color: Rgba) {
        self.target
            .borrow_mut()
            .stroke_rounded(rect, radius, width, color);
    }

    pub fn stroke_bottom_rounded(&self, rect: RectF, radius: f32, width: f32, color: Rgba) {
        if radius <= 0.5 {
            self.stroke_rounded(rect, 0.0, width, color);
            return;
        }
        let mut t = self.target.borrow_mut();
        t.push_axis_clip(RectF::new(
            rect.x - width,
            rect.y,
            rect.w + width * 2.0,
            rect.h + width,
        ));
        t.stroke_rounded(
            RectF::new(rect.x, rect.y - radius, rect.w, rect.h + radius),
            radius,
            width,
            color,
        );
        t.pop_clip(false);
    }

    pub fn fill_circle(&self, cx: f32, cy: f32, r: f32, color: Rgba) {
        self.target.borrow_mut().fill_circle(cx, cy, r, color);
    }

    pub fn stroke_circle(&self, cx: f32, cy: f32, r: f32, stroke: f32, color: Rgba) {
        self.target
            .borrow_mut()
            .stroke_circle(cx, cy, r, stroke, color);
    }

    pub fn draw_line(&self, x1: f32, y1: f32, x2: f32, y2: f32, stroke: f32, color: Rgba) {
        self.target
            .borrow_mut()
            .draw_line(x1, y1, x2, y2, stroke, color);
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
        if text.is_empty() || rect.w <= 1.0 || rect.h <= 1.0 {
            return;
        }
        let spec = role_spec(role, self.gfx.font_scale, self.gfx.ui_font_scale);
        let wrap = if spec.wrap {
            Wrap::WordOrGlyph
        } else {
            Wrap::None
        };
        let (buf, _) = self.gfx.build_buffer(text, role, Some(rect.w), wrap);
        let mut t = self.target.borrow_mut();
        t.push_axis_clip(rect);
        t.draw_buffer(
            self.gfx,
            &buf,
            rect.x,
            rect.y,
            color,
            align,
            v_center,
            Some(rect),
        );
        t.pop_clip(false);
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
        if text.is_empty() || rect.w <= 1.0 || rect.h <= 1.0 {
            return;
        }
        let (buf, _) = self
            .gfx
            .build_buffer(text, role, Some(rect.w), Wrap::WordOrGlyph);
        let mut t = self.target.borrow_mut();
        t.push_axis_clip(rect);
        t.draw_buffer(
            self.gfx,
            &buf,
            rect.x,
            rect.y,
            color,
            align,
            v_center,
            Some(rect),
        );
        t.pop_clip(false);
    }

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
        let (buf, _) = self.gfx.build_buffer(text, role, None, Wrap::None);
        let mut t = self.target.borrow_mut();
        t.draw_buffer(
            self.gfx,
            &buf,
            rect.x,
            rect.y,
            color,
            align,
            v_center,
            Some(rect),
        );
    }

    pub fn draw_text_layout(&self, layout: &TextLayout, x: f32, y: f32, color: Rgba) {
        self.target.borrow_mut().draw_buffer(
            self.gfx,
            &layout.buffer,
            x,
            y,
            color,
            TextAlign::Left,
            false,
            None,
        );
    }

    pub fn draw_layout_range_highlights(
        &self,
        layout: &TextLayout,
        origin_x: f32,
        origin_y: f32,
        clip: RectF,
        ranges: &[(u32, u32)],
        color: Rgba,
    ) {
        self.target.borrow_mut().draw_buffer_range_highlights(
            &layout.buffer,
            &layout.text,
            origin_x,
            origin_y,
            clip,
            ranges,
            color,
            TextAlign::Left,
            false,
            None,
        );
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
        let spec = role_spec(role, self.gfx.font_scale, self.gfx.ui_font_scale);
        let wrap = if spec.wrap {
            Wrap::WordOrGlyph
        } else {
            Wrap::None
        };
        let (buf, _) = self.gfx.build_buffer(text, role, Some(rect.w), wrap);
        let mut t = self.target.borrow_mut();
        t.push_axis_clip(rect);
        t.draw_buffer_range_highlights(
            &buf,
            text,
            rect.x,
            rect.y,
            rect,
            &ranges,
            highlight_bg,
            align,
            v_center,
            Some(rect),
        );
        t.draw_buffer(
            self.gfx,
            &buf,
            rect.x,
            rect.y,
            color,
            align,
            v_center,
            Some(rect),
        );
        t.pop_clip(false);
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
        let spec = role_spec(role, self.gfx.font_scale, self.gfx.ui_font_scale);
        let base_attrs = role_attrs_with_family(spec, self.gfx.primary_family_static);
        let mut full_text = String::new();
        let mut spans: Vec<(&str, Attrs<'_>)> = Vec::with_capacity(runs.len());
        for &(seg, col) in runs {
            if !seg.is_empty() {
                full_text.push_str(seg);
                spans.push((seg, base_attrs.clone().color(CtColor::rgba(col.r, col.g, col.b, col.a))));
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

        let metrics = Metrics::new(spec.font_size, spec.line_height);
        let buf = {
            let mut fs = self.gfx.font_system.borrow_mut();
            let mut b = Buffer::new(&mut fs, metrics);
            b.set_wrap(Wrap::WordOrGlyph);
            b.set_size(Some(rect.w), None);
            b.set_rich_text(spans, &base_attrs, Shaping::Advanced, None);
            b.shape_until_scroll(&mut fs, false);
            b
        };
        let mut t = self.target.borrow_mut();
        t.push_axis_clip(rect);
        if !hl_ranges.is_empty() {
            t.draw_buffer_range_highlights(
                &buf,
                &full_text,
                rect.x,
                rect.y,
                rect,
                &hl_ranges,
                highlight_bg,
                TextAlign::Left,
                false,
                Some(rect),
            );
        }
        t.draw_buffer(
            self.gfx,
            &buf,
            rect.x,
            rect.y,
            runs[0].1,
            TextAlign::Left,
            false,
            Some(rect),
        );
        t.pop_clip(false);
    }

    pub fn draw_image_fit(&mut self, path: &str, dest: RectF, max_decode_w: u32) -> bool {
        let Some((pm, bw, bh)) = self.thumbs.get_or_load(path, max_decode_w) else {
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
        self.target
            .borrow_mut()
            .draw_pixmap_rect(&pm, RectF::new(dx, dy, dw, dh), 1.0);
        true
    }

    pub fn draw_image_left_fit(
        &mut self,
        path: &str,
        dest: RectF,
        max_decode_w: u32,
    ) -> Option<RectF> {
        let (pm, bw, bh) = self.thumbs.get_or_load(path, max_decode_w)?;
        if bw == 0 || bh == 0 {
            return None;
        }
        let scale = (dest.w / bw as f32).min(dest.h / bh as f32).min(1.0);
        let dw = (bw as f32 * scale).max(1.0);
        let dh = (bh as f32 * scale).max(1.0);
        let dy = dest.y + (dest.h - dh) * 0.5;
        let fitted = RectF::new(dest.x, dy, dw, dh);
        self.target.borrow_mut().draw_pixmap_rect(&pm, fitted, 1.0);
        Some(fitted)
    }

    pub fn draw_icon_bitmap(&mut self, path: &str, dest: RectF) -> bool {
        let Some((pm, bw, bh)) = self.thumbs.get_or_load_icon(path) else {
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
        self.target
            .borrow_mut()
            .draw_pixmap_rect(&pm, RectF::new(dx, dy, dw, dh), 1.0);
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

    pub fn draw_image_cover_rounded_alpha(
        &mut self,
        path: &str,
        dest: RectF,
        radius: f32,
        max_decode_w: u32,
        opacity: f32,
    ) -> bool {
        let Some((pm, _, _)) = self.thumbs.get_or_load(path, max_decode_w) else {
            return false;
        };
        self.target
            .borrow_mut()
            .draw_pixmap_cover_rounded(&pm, dest, radius, opacity);
        true
    }

    #[allow(dead_code)]
    fn _keep_mask_type(_: MaskType) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uninstalled_font_names_do_not_exhaust_intern_table() {
        let mut gfx = GfxContext::new().expect("init linux GfxContext");
        for i in 0..100 {
            let fake_p = format!("NoSuchCopyBoxFont_{i}");
            let fake_f = format!("NoSuchCopyBoxFallback_{i}");
            gfx.set_font_families(&fake_p, &fake_f);
            assert_eq!(gfx.primary_family_static, None);
            assert_eq!(gfx.fallback_family_static, None);
        }
        let real_family = {
            let fs = gfx.font_system.borrow();
            let found = fs
                .db()
                .faces()
                .flat_map(|face| face.families.iter().map(|(name, _)| name.clone()))
                .find(|name| !name.trim().is_empty());
            found
        };
        if let Some(fam) = real_family {
            gfx.set_font_families(&fam, "");
            assert!(gfx.primary_family_static.is_some());
            gfx.set_font_families("", "");
            assert_eq!(gfx.primary_family_static, None);
            assert_eq!(gfx.fallback_family_static, None);
        }
    }
}
