use copybox_core::card_meta::try_format_json;
use windows::Win32::Foundation::BOOL;
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_HIT_TEST_METRICS, DWRITE_TEXT_METRICS,
};

use crate::gfx::{FontRole, GfxContext, RectF};

const MAX_UNDO_HISTORY: usize = 64;

/// Pure-Rust + DirectWrite multiline text editor state for in-place clipboard card editing.
/// Supports UTF-8 / CJK / Emoji, mouse click/drag/double-click selection, Shift+Nav,
/// Ctrl+A/C/X/V, 64-level Ctrl+Z/Ctrl+Y undo/redo, vertical scrolling, and quick text transforms.
#[derive(Debug, Clone)]
pub struct MultilineTextField {
    pub text: String,
    pub cursor: usize,
    pub anchor: usize,
    pub scroll_y: f32,
    pub max_scroll_y: f32,
    pub last_viewport: RectF,
    pub last_text_rect: RectF,
    pub dragging_selection: bool,
    undo_stack: Vec<(String, usize, usize)>,
    redo_stack: Vec<(String, usize, usize)>,
}

impl Default for MultilineTextField {
    fn default() -> Self {
        Self::new("")
    }
}

fn normalize_newlines(s: &str) -> String {
    if s.contains('\r') {
        s.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        s.to_string()
    }
}

pub fn char_to_byte(text: &str, char_idx: usize) -> usize {
    if char_idx == 0 {
        return 0;
    }
    text.char_indices()
        .nth(char_idx)
        .map(|(b, _)| b)
        .unwrap_or(text.len())
}

pub fn char_to_utf16(text: &str, char_idx: usize) -> u32 {
    text.chars()
        .take(char_idx)
        .map(|c| c.len_utf16() as u32)
        .sum()
}

pub fn utf16_to_char(text: &str, target_u16: u32) -> usize {
    let mut u16_acc = 0u32;
    for (ci, ch) in text.chars().enumerate() {
        if u16_acc >= target_u16 {
            return ci;
        }
        u16_acc += ch.len_utf16() as u32;
    }
    text.chars().count()
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl MultilineTextField {
    pub fn new(initial: impl Into<String>) -> Self {
        let text = normalize_newlines(&initial.into());
        let len = text.chars().count();
        Self {
            text,
            cursor: len,
            anchor: len,
            scroll_y: 0.0,
            max_scroll_y: 0.0,
            last_viewport: RectF::default(),
            last_text_rect: RectF::default(),
            dragging_selection: false,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    pub fn set_text(&mut self, value: impl Into<String>) {
        self.text = normalize_newlines(&value.into());
        let len = self.text.chars().count();
        self.cursor = len;
        self.anchor = len;
        self.scroll_y = 0.0;
        self.max_scroll_y = 0.0;
        self.dragging_selection = false;
        self.undo_stack.clear();
        self.redo_stack.clear();
    }

    /// Clears text + up to 64 undo/redo full-text snapshots and returns their heap allocations
    /// to the allocator immediately when closing the Edit Card / Edit Snippet overlay.
    pub fn clear_and_shrink(&mut self) {
        self.text.clear();
        self.text.shrink_to_fit();
        self.cursor = 0;
        self.anchor = 0;
        self.scroll_y = 0.0;
        self.max_scroll_y = 0.0;
        self.dragging_selection = false;
        self.undo_stack.clear();
        self.undo_stack.shrink_to_fit();
        self.redo_stack.clear();
        self.redo_stack.shrink_to_fit();
    }

    pub fn char_count(&self) -> usize {
        self.text.chars().count()
    }

    pub fn line_count(&self) -> usize {
        self.text.matches('\n').count() + 1
    }

    pub fn selection_range(&self) -> Option<(usize, usize)> {
        if self.anchor == self.cursor {
            None
        } else if self.anchor < self.cursor {
            Some((self.anchor, self.cursor))
        } else {
            Some((self.cursor, self.anchor))
        }
    }

    pub fn selected_text(&self) -> String {
        let Some((lo, hi)) = self.selection_range() else {
            return String::new();
        };
        let b0 = char_to_byte(&self.text, lo);
        let b1 = char_to_byte(&self.text, hi);
        self.text[b0..b1].to_string()
    }

    fn push_undo(&mut self) {
        if self.undo_stack.len() >= MAX_UNDO_HISTORY {
            self.undo_stack.remove(0);
        }
        self.undo_stack
            .push((self.text.clone(), self.cursor, self.anchor));
        self.redo_stack.clear();
    }

    fn delete_selection_raw(&mut self) -> bool {
        let Some((lo, hi)) = self.selection_range() else {
            return false;
        };
        let b0 = char_to_byte(&self.text, lo);
        let b1 = char_to_byte(&self.text, hi);
        self.text.replace_range(b0..b1, "");
        self.cursor = lo;
        self.anchor = lo;
        true
    }

    pub fn insert_char(&mut self, ch: char) -> bool {
        if ch.is_control() && ch != '\n' && ch != '\t' {
            return false;
        }
        self.push_undo();
        self.delete_selection_raw();
        let b = char_to_byte(&self.text, self.cursor);
        if ch == '\t' {
            self.text.insert_str(b, "  ");
            self.cursor += 2;
        } else {
            self.text.insert(b, ch);
            self.cursor += 1;
        }
        self.anchor = self.cursor;
        true
    }

    pub fn insert_str(&mut self, s: &str) -> bool {
        let norm = normalize_newlines(s);
        let clean: String = norm
            .chars()
            .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
            .collect();
        if clean.is_empty() && self.selection_range().is_none() {
            return false;
        }
        self.push_undo();
        self.delete_selection_raw();
        let b = char_to_byte(&self.text, self.cursor);
        let added = clean.chars().count();
        self.text.insert_str(b, &clean);
        self.cursor += added;
        self.anchor = self.cursor;
        true
    }

    pub fn newline(&mut self) -> bool {
        self.insert_char('\n')
    }

    pub fn backspace(&mut self) -> bool {
        if self.selection_range().is_some() {
            self.push_undo();
            return self.delete_selection_raw();
        }
        if self.cursor == 0 {
            return false;
        }
        self.push_undo();
        let b0 = char_to_byte(&self.text, self.cursor - 1);
        let b1 = char_to_byte(&self.text, self.cursor);
        self.text.replace_range(b0..b1, "");
        self.cursor -= 1;
        self.anchor = self.cursor;
        true
    }

    pub fn delete(&mut self) -> bool {
        if self.selection_range().is_some() {
            self.push_undo();
            return self.delete_selection_raw();
        }
        let len = self.char_count();
        if self.cursor >= len {
            return false;
        }
        self.push_undo();
        let b0 = char_to_byte(&self.text, self.cursor);
        let b1 = char_to_byte(&self.text, self.cursor + 1);
        self.text.replace_range(b0..b1, "");
        self.anchor = self.cursor;
        true
    }

    pub fn cut_selected(&mut self) -> Option<String> {
        let sel = self.selected_text();
        if sel.is_empty() {
            return None;
        }
        self.push_undo();
        self.delete_selection_raw();
        Some(sel)
    }

    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.cursor = self.char_count();
    }

    pub fn select_word_at(&mut self, char_idx: usize) {
        let chars: Vec<char> = self.text.chars().collect();
        if chars.is_empty() {
            self.anchor = 0;
            self.cursor = 0;
            return;
        }
        let idx = char_idx.min(chars.len().saturating_sub(1));
        if is_word_char(chars[idx]) {
            let mut lo = idx;
            while lo > 0 && is_word_char(chars[lo - 1]) {
                lo -= 1;
            }
            let mut hi = idx + 1;
            while hi < chars.len() && is_word_char(chars[hi]) {
                hi += 1;
            }
            self.anchor = lo;
            self.cursor = hi;
        } else {
            self.anchor = idx;
            self.cursor = (idx + 1).min(chars.len());
        }
    }

    pub fn set_cursor(&mut self, char_idx: usize, extend: bool) {
        let clamped = char_idx.min(self.char_count());
        self.cursor = clamped;
        if !extend {
            self.anchor = clamped;
        }
    }

    pub fn move_left(&mut self, extend: bool) {
        if !extend {
            if let Some((lo, _)) = self.selection_range() {
                self.cursor = lo;
                self.anchor = lo;
                return;
            }
        }
        self.cursor = self.cursor.saturating_sub(1);
        if !extend {
            self.anchor = self.cursor;
        }
    }

    pub fn move_right(&mut self, extend: bool) {
        if !extend {
            if let Some((_, hi)) = self.selection_range() {
                self.cursor = hi;
                self.anchor = hi;
                return;
            }
        }
        self.cursor = (self.cursor + 1).min(self.char_count());
        if !extend {
            self.anchor = self.cursor;
        }
    }

    pub fn move_line_home(&mut self, extend: bool, doc_home: bool) {
        if doc_home {
            self.set_cursor(0, extend);
            return;
        }
        let b = char_to_byte(&self.text, self.cursor);
        let start_b = self.text[..b].rfind('\n').map(|p| p + 1).unwrap_or(0);
        let start_ci = self.text[..start_b].chars().count();
        self.set_cursor(start_ci, extend);
    }

    pub fn move_line_end(&mut self, extend: bool, doc_end: bool) {
        if doc_end {
            self.set_cursor(self.char_count(), extend);
            return;
        }
        let b = char_to_byte(&self.text, self.cursor);
        let end_b = self.text[b..]
            .find('\n')
            .map(|p| b + p)
            .unwrap_or(self.text.len());
        let end_ci = self.text[..end_b].chars().count();
        self.set_cursor(end_ci, extend);
    }

    pub fn move_vertical_logical(&mut self, delta: i32, extend: bool) {
        let b = char_to_byte(&self.text, self.cursor);
        let cur_line_start_b = self.text[..b].rfind('\n').map(|p| p + 1).unwrap_or(0);
        let col = self.text[cur_line_start_b..b].chars().count();

        let mut line_starts: Vec<usize> = vec![0];
        for (idx, ch) in self.text.char_indices() {
            if ch == '\n' {
                line_starts.push(idx + 1);
            }
        }
        let cur_line = line_starts
            .iter()
            .position(|&s| s == cur_line_start_b)
            .unwrap_or(0);
        let target_line = (cur_line as i32 + delta).clamp(0, (line_starts.len() - 1) as i32) as usize;
        let ls = line_starts[target_line];
        let le = if target_line + 1 < line_starts.len() {
            line_starts[target_line + 1] - 1
        } else {
            self.text.len()
        };
        let line_str = &self.text[ls..le];
        let target_col = col.min(line_str.chars().count());
        let base_ci = self.text[..ls].chars().count();
        self.set_cursor(base_ci + target_col, extend);
    }

    pub fn move_vertical_visual(
        &mut self,
        gfx: &GfxContext,
        role: FontRole,
        delta_lines: i32,
        extend: bool,
    ) {
        let max_w = self.last_text_rect.w;
        if max_w <= 20.0 {
            self.move_vertical_logical(delta_lines, extend);
            return;
        }
        let Some(layout) = gfx.create_multiline_layout(&self.text, role, max_w) else {
            self.move_vertical_logical(delta_lines, extend);
            return;
        };
        let u16_pos = char_to_utf16(&self.text, self.cursor);
        let mut px = 0.0f32;
        let mut py = 0.0f32;
        let mut hm = DWRITE_HIT_TEST_METRICS::default();
        unsafe {
            if layout
                .HitTestTextPosition(u16_pos, false, &mut px, &mut py, &mut hm)
                .is_err()
            {
                self.move_vertical_logical(delta_lines, extend);
                return;
            }
            let line_h = hm.height.max(16.0);
            let target_y = (py + line_h * (delta_lines as f32 + 0.5)).max(0.0);
            let mut trailing = BOOL(0);
            let mut inside = BOOL(0);
            let mut out_hm = DWRITE_HIT_TEST_METRICS::default();
            if layout
                .HitTestPoint(px, target_y, &mut trailing, &mut inside, &mut out_hm)
                .is_ok()
            {
                let hit_u16 = out_hm.textPosition + if trailing.as_bool() { out_hm.length } else { 0 };
                let ci = utf16_to_char(&self.text, hit_u16);
                self.set_cursor(ci, extend);
                return;
            }
        }
        self.move_vertical_logical(delta_lines, extend);
    }

    pub fn hit_test_dip(&self, gfx: &GfxContext, role: FontRole, dip_x: f32, dip_y: f32) -> usize {
        let tr = self.last_text_rect;
        if tr.w <= 10.0 {
            return self.char_count();
        }
        let Some(layout) = gfx.create_multiline_layout(&self.text, role, tr.w) else {
            return self.char_count();
        };
        let lx = (dip_x - tr.x).max(0.0);
        let ly = (dip_y - tr.y + self.scroll_y).max(0.0);
        let mut trailing = BOOL(0);
        let mut inside = BOOL(0);
        let mut hm = DWRITE_HIT_TEST_METRICS::default();
        unsafe {
            if layout
                .HitTestPoint(lx, ly, &mut trailing, &mut inside, &mut hm)
                .is_ok()
            {
                let hit_u16 = hm.textPosition + if trailing.as_bool() { hm.length } else { 0 };
                return utf16_to_char(&self.text, hit_u16);
            }
        }
        self.char_count()
    }

    pub fn ensure_caret_visible(&mut self, gfx: &GfxContext, role: FontRole) {
        let tr = self.last_text_rect;
        if tr.w <= 10.0 || tr.h <= 10.0 {
            return;
        }
        let Some(layout) = gfx.create_multiline_layout(&self.text, role, tr.w) else {
            return;
        };
        unsafe {
            let mut metrics = DWRITE_TEXT_METRICS::default();
            if layout.GetMetrics(&mut metrics).is_ok() {
                self.max_scroll_y = (metrics.height + 8.0 - tr.h).max(0.0);
            }
            let u16_pos = char_to_utf16(&self.text, self.cursor);
            let mut cx = 0.0f32;
            let mut cy = 0.0f32;
            let mut hm = DWRITE_HIT_TEST_METRICS::default();
            if layout
                .HitTestTextPosition(u16_pos, false, &mut cx, &mut cy, &mut hm)
                .is_ok()
            {
                let ch = hm.height.max(16.0);
                if cy < self.scroll_y {
                    self.scroll_y = cy;
                } else if cy + ch > self.scroll_y + tr.h {
                    self.scroll_y = cy + ch - tr.h + 4.0;
                }
                self.scroll_y = self.scroll_y.clamp(0.0, self.max_scroll_y);
            }
        }
    }

    pub fn undo(&mut self) -> bool {
        let Some((prev_text, prev_cur, prev_anc)) = self.undo_stack.pop() else {
            return false;
        };
        if self.redo_stack.len() >= MAX_UNDO_HISTORY {
            self.redo_stack.remove(0);
        }
        self.redo_stack
            .push((self.text.clone(), self.cursor, self.anchor));
        self.text = prev_text;
        self.cursor = prev_cur.min(self.char_count());
        self.anchor = prev_anc.min(self.char_count());
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some((next_text, next_cur, next_anc)) = self.redo_stack.pop() else {
            return false;
        };
        if self.undo_stack.len() >= MAX_UNDO_HISTORY {
            self.undo_stack.remove(0);
        }
        self.undo_stack
            .push((self.text.clone(), self.cursor, self.anchor));
        self.text = next_text;
        self.cursor = next_cur.min(self.char_count());
        self.anchor = next_anc.min(self.char_count());
        true
    }

    pub fn apply_format_json(&mut self) -> bool {
        let Some(pretty) = try_format_json(&self.text) else {
            return false;
        };
        let norm = normalize_newlines(&pretty);
        if norm != self.text {
            self.push_undo();
            self.text = norm;
            let len = self.char_count();
            self.cursor = len;
            self.anchor = len;
        }
        true
    }

    pub fn apply_strip_blank_lines(&mut self) -> bool {
        let next = self
            .text
            .split('\n')
            .filter(|l| !l.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        if next == self.text {
            return false;
        }
        self.push_undo();
        self.text = next;
        let len = self.char_count();
        self.cursor = len;
        self.anchor = len;
        true
    }

    pub fn apply_trim_lines(&mut self) -> bool {
        let next = self
            .text
            .split('\n')
            .map(str::trim)
            .collect::<Vec<_>>()
            .join("\n");
        if next == self.text {
            return false;
        }
        self.push_undo();
        self.text = next;
        let len = self.char_count();
        self.cursor = len;
        self.anchor = len;
        true
    }

    pub fn restore_text(&mut self, orig: &str) -> bool {
        let norm = normalize_newlines(orig);
        if norm == self.text {
            return false;
        }
        self.push_undo();
        self.text = norm;
        let len = self.char_count();
        self.cursor = len;
        self.anchor = len;
        self.scroll_y = 0.0;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_multiline_edit_select_undo_redo_and_transforms() {
        let mut ed = MultilineTextField::new("第一行\r\n第二行");
        assert_eq!(ed.text, "第一行\n第二行");
        assert_eq!(ed.line_count(), 2);
        assert_eq!(ed.char_count(), 7);

        // Selection + replace
        ed.move_line_home(true, false);
        assert_eq!(ed.selected_text(), "第二行");
        assert!(ed.insert_str("更新内容🚀"));
        assert_eq!(ed.text, "第一行\n更新内容🚀");

        // UTF-16 <-> char mapping with surrogate pair emoji 🚀
        let u16_end = char_to_utf16(&ed.text, ed.char_count());
        assert_eq!(utf16_to_char(&ed.text, u16_end), ed.char_count());

        // Undo & Redo
        assert!(ed.undo());
        assert_eq!(ed.text, "第一行\n第二行");
        assert!(ed.redo());
        assert_eq!(ed.text, "第一行\n更新内容🚀");

        // Strip blank lines + Trim lines
        ed.set_text("  hello  \n\n   \n  world \n");
        assert!(ed.apply_strip_blank_lines());
        assert_eq!(ed.text, "  hello  \n  world ");
        assert!(ed.apply_trim_lines());
        assert_eq!(ed.text, "hello\nworld");

        // Format JSON
        ed.set_text("{\"a\":1,\"b\":[2,3]}");
        assert!(ed.apply_format_json());
        assert!(ed.text.contains('\n'));
        assert!(ed.text.contains("\"a\": 1"));
    }
}
