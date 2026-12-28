#[cfg(windows)]
use windows::Win32::Foundation::{HWND, POINT, RECT};
#[cfg(windows)]
use windows::Win32::UI::Input::Ime::{
    ImmGetContext, ImmReleaseContext, ImmSetCompositionWindow, CFS_POINT, COMPOSITIONFORM,
};

#[derive(Debug, Clone, Default)]
pub struct TextFieldState {
    pub text: String,
    pub cursor: usize,          // char index (not byte index)
    pub anchor: Option<usize>,  // selection anchor char index (None = no selection)
}

impl TextFieldState {
    pub fn new(initial: impl Into<String>) -> Self {
        let text = initial.into();
        let cursor = text.chars().count();
        Self {
            text,
            cursor,
            anchor: None,
        }
    }

    pub fn set_text(&mut self, value: impl Into<String>) {
        self.text = value.into();
        self.cursor = self.text.chars().count();
        self.anchor = None;
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
        self.anchor = None;
    }

    fn char_len(&self) -> usize {
        self.text.chars().count()
    }

    fn byte_idx(&self, char_idx: usize) -> usize {
        self.text
            .char_indices()
            .nth(char_idx)
            .map(|(b, _)| b)
            .unwrap_or(self.text.len())
    }

    /// Returns ordered `(start_char, end_char)` when a non-empty selection exists.
    pub fn selection_range(&self) -> Option<(usize, usize)> {
        let len = self.char_len();
        let cur = self.cursor.min(len);
        let anc = self.anchor?.min(len);
        if anc == cur {
            None
        } else if anc < cur {
            Some((anc, cur))
        } else {
            Some((cur, anc))
        }
    }

    pub fn has_selection(&self) -> bool {
        self.selection_range().is_some()
    }

    pub fn selected_text(&self) -> Option<&str> {
        let (lo, hi) = self.selection_range()?;
        let b0 = self.byte_idx(lo);
        let b1 = self.byte_idx(hi);
        self.text.get(b0..b1)
    }

    pub fn select_all(&mut self) {
        let len = self.char_len();
        if len == 0 {
            self.anchor = None;
            self.cursor = 0;
        } else {
            self.anchor = Some(0);
            self.cursor = len;
        }
    }

    pub fn clear_selection(&mut self) {
        self.anchor = None;
    }

    /// Moves the caret to `char_idx` (clamped to text length). When `extend` is `true`
    /// (mouse drag selection or `Shift + Click`), preserves or initializes `anchor`.
    pub fn set_cursor(&mut self, char_idx: usize, extend: bool) {
        let len = self.char_len();
        let next = char_idx.min(len);
        if extend {
            if self.anchor.is_none() {
                self.anchor = Some(self.cursor.min(len));
            }
            self.cursor = next;
            if self.anchor == Some(self.cursor) {
                self.anchor = None;
            }
        } else {
            self.cursor = next;
            self.anchor = None;
        }
    }

    pub fn delete_selection(&mut self) -> bool {
        let Some((lo, hi)) = self.selection_range() else {
            self.anchor = None;
            return false;
        };
        let b0 = self.byte_idx(lo);
        let b1 = self.byte_idx(hi);
        self.text.replace_range(b0..b1, "");
        self.cursor = lo;
        self.anchor = None;
        true
    }

    pub fn insert_char(&mut self, ch: char) -> bool {
        if ch.is_control() && ch != '\n' {
            return false;
        }
        if self.has_selection() {
            let _ = self.delete_selection();
        }
        let len = self.char_len();
        self.cursor = self.cursor.min(len);
        let bi = self.byte_idx(self.cursor);
        self.text.insert(bi, ch);
        self.cursor += 1;
        self.anchor = None;
        true
    }

    pub fn insert_str(&mut self, s: &str) {
        if self.has_selection() {
            let _ = self.delete_selection();
        }
        let len = self.char_len();
        self.cursor = self.cursor.min(len);
        let bi = self.byte_idx(self.cursor);
        self.text.insert_str(bi, s);
        self.cursor += s.chars().count();
        self.anchor = None;
    }

    pub fn backspace(&mut self) -> bool {
        if self.delete_selection() {
            return true;
        }
        if self.cursor == 0 {
            return false;
        }
        let len = self.char_len();
        self.cursor = self.cursor.min(len);
        if self.cursor == 0 {
            return false;
        }
        let start = self.byte_idx(self.cursor - 1);
        let end = self.byte_idx(self.cursor);
        self.text.replace_range(start..end, "");
        self.cursor -= 1;
        true
    }

    pub fn delete(&mut self) -> bool {
        if self.delete_selection() {
            return true;
        }
        let len = self.char_len();
        if self.cursor >= len {
            return false;
        }
        let start = self.byte_idx(self.cursor);
        let end = self.byte_idx(self.cursor + 1);
        self.text.replace_range(start..end, "");
        true
    }

    pub fn move_left_ext(&mut self, extend: bool) {
        if extend {
            if self.anchor.is_none() {
                self.anchor = Some(self.cursor);
            }
            if self.cursor > 0 {
                self.cursor -= 1;
            }
            if self.anchor == Some(self.cursor) {
                self.anchor = None;
            }
        } else if let Some((lo, _)) = self.selection_range() {
            self.cursor = lo;
            self.anchor = None;
        } else {
            self.anchor = None;
            if self.cursor > 0 {
                self.cursor -= 1;
            }
        }
    }

    pub fn move_right_ext(&mut self, extend: bool) {
        let len = self.char_len();
        if extend {
            if self.anchor.is_none() {
                self.anchor = Some(self.cursor);
            }
            if self.cursor < len {
                self.cursor += 1;
            }
            if self.anchor == Some(self.cursor) {
                self.anchor = None;
            }
        } else if let Some((_, hi)) = self.selection_range() {
            self.cursor = hi;
            self.anchor = None;
        } else {
            self.anchor = None;
            if self.cursor < len {
                self.cursor += 1;
            }
        }
    }

    pub fn move_home_ext(&mut self, extend: bool) {
        if extend {
            if self.anchor.is_none() {
                self.anchor = Some(self.cursor);
            }
            self.cursor = 0;
            if self.anchor == Some(self.cursor) {
                self.anchor = None;
            }
        } else {
            self.cursor = 0;
            self.anchor = None;
        }
    }

    pub fn move_end_ext(&mut self, extend: bool) {
        let len = self.char_len();
        if extend {
            if self.anchor.is_none() {
                self.anchor = Some(self.cursor);
            }
            self.cursor = len;
            if self.anchor == Some(self.cursor) {
                self.anchor = None;
            }
        } else {
            self.cursor = len;
            self.anchor = None;
        }
    }

    pub fn move_left(&mut self) {
        self.move_left_ext(false);
    }

    pub fn move_right(&mut self) {
        self.move_right_ext(false);
    }

    pub fn move_home(&mut self) {
        self.move_home_ext(false);
    }

    pub fn move_end(&mut self) {
        self.move_end_ext(false);
    }

    pub fn prefix_up_to_char(&self, char_idx: usize) -> &str {
        let bi = self.byte_idx(char_idx);
        self.text.get(..bi).unwrap_or("")
    }

    pub fn prefix_up_to_cursor(&self) -> &str {
        self.prefix_up_to_char(self.cursor)
    }
}

/// Positions the native Windows Chinese IME candidate window right under the focused text box caret.
#[cfg(windows)]
pub fn position_ime_window(hwnd: HWND, dip_x: f32, dip_y: f32, dpi_scale: f32) {
    unsafe {
        let himc = ImmGetContext(hwnd);
        if !himc.is_invalid() {
            let cf = COMPOSITIONFORM {
                dwStyle: CFS_POINT,
                ptCurrentPos: POINT {
                    x: (dip_x * dpi_scale).round() as i32,
                    y: (dip_y * dpi_scale).round() as i32,
                },
                rcArea: RECT::default(),
            };
            let _ = ImmSetCompositionWindow(himc, &cf);
            let _ = ImmReleaseContext(hwnd, himc);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::TextFieldState;

    #[test]
    fn text_field_select_all_copy_cut_replace_and_shift_selection_utf8() {
        let mut f = TextFieldState::new("你好CopyBox世界");
        assert_eq!(f.selected_text(), None);

        // Ctrl+A select all
        f.select_all();
        assert_eq!(f.selection_range(), Some((0, 11)));
        assert_eq!(f.selected_text(), Some("你好CopyBox世界"));

        // Left arrow collapses selection to start
        f.move_left();
        assert_eq!(f.cursor, 0);
        assert_eq!(f.selected_text(), None);

        // Shift+Right selects Chinese chars safely
        f.move_right_ext(true);
        f.move_right_ext(true);
        assert_eq!(f.selected_text(), Some("你好"));

        // Typing replaces selection
        assert!(f.insert_char('嗨'));
        assert_eq!(f.text, "嗨CopyBox世界");
        assert_eq!(f.selected_text(), None);

        // Ctrl+A + Paste replaces entire text
        f.select_all();
        f.insert_str("新查询");
        assert_eq!(f.text, "新查询");
        assert_eq!(f.cursor, 3);

        // Shift+Home + Backspace clears cleanly
        f.move_home_ext(true);
        assert_eq!(f.selected_text(), Some("新查询"));
        assert!(f.backspace());
        assert_eq!(f.text, "");
        assert_eq!(f.cursor, 0);

        // Mouse click + drag selection (both left-to-right and right-to-left) & Shift+Click
        f.set_text("你好CopyBox世界");
        f.set_cursor(2, false);
        assert_eq!(f.cursor, 2);
        assert_eq!(f.selected_text(), None);
        f.set_cursor(9, true);
        assert_eq!(f.selected_text(), Some("CopyBox"));
        // Dragging backward past anchor flips selection cleanly
        f.set_cursor(0, true);
        assert_eq!(f.selected_text(), Some("你好"));
        // Dragging back onto anchor collapses selection
        f.set_cursor(2, true);
        assert_eq!(f.selected_text(), None);
    }
}
