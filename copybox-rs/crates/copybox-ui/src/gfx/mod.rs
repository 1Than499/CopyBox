use copybox_core::theme::Rgba;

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

/// Finds all case-insensitive occurrences of `query` terms inside `text`, returning
/// `(utf16_start, utf16_length)` ranges safe for both DirectWrite and cross-platform text layouts.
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

#[allow(dead_code)]
#[inline]
pub(crate) fn _keep_rgba_used(_: Rgba) {}

#[cfg(windows)]
mod win_d2d;
#[cfg(windows)]
pub use win_d2d::*;

#[cfg(target_os = "linux")]
mod linux_skia;
#[cfg(target_os = "linux")]
pub use linux_skia::*;
