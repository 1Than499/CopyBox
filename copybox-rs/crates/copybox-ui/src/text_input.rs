use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::UI::Input::Ime::{
    ImmGetContext, ImmReleaseContext, ImmSetCompositionWindow, CFS_POINT, COMPOSITIONFORM,
};

#[derive(Debug, Clone, Default)]
pub struct TextFieldState {
    pub text: String,
    pub cursor: usize, // char index (not byte index)
}

impl TextFieldState {
    pub fn new(initial: impl Into<String>) -> Self {
        let text = initial.into();
        let cursor = text.chars().count();
        Self { text, cursor }
    }

    pub fn set_text(&mut self, value: impl Into<String>) {
        self.text = value.into();
        self.cursor = self.text.chars().count();
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
    }

    fn byte_idx(&self, char_idx: usize) -> usize {
        self.text
            .char_indices()
            .nth(char_idx)
            .map(|(b, _)| b)
            .unwrap_or(self.text.len())
    }

    pub fn insert_char(&mut self, ch: char) -> bool {
        if ch.is_control() && ch != '\n' {
            return false;
        }
        let bi = self.byte_idx(self.cursor);
        self.text.insert(bi, ch);
        self.cursor += 1;
        true
    }

    pub fn insert_str(&mut self, s: &str) {
        let bi = self.byte_idx(self.cursor);
        self.text.insert_str(bi, s);
        self.cursor += s.chars().count();
    }

    pub fn backspace(&mut self) -> bool {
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
        let len = self.text.chars().count();
        if self.cursor >= len {
            return false;
        }
        let start = self.byte_idx(self.cursor);
        let end = self.byte_idx(self.cursor + 1);
        self.text.replace_range(start..end, "");
        true
    }

    pub fn move_left(&mut self) {
        if self.cursor > 0 {
            self.cursor -= 1;
        }
    }

    pub fn move_right(&mut self) {
        let len = self.text.chars().count();
        if self.cursor < len {
            self.cursor += 1;
        }
    }

    pub fn move_home(&mut self) {
        self.cursor = 0;
    }

    pub fn move_end(&mut self) {
        self.cursor = self.text.chars().count();
    }

    pub fn prefix_up_to_cursor(&self) -> &str {
        let bi = self.byte_idx(self.cursor);
        &self.text[..bi]
    }
}

/// Positions the native Windows Chinese IME candidate window right under the focused text box caret.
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
