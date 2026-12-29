//! Optional subprocess-based offline OCR powered by `tesseract` (zero linked C libs).

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OcrOutcome {
    Text(String),
    Empty,
    NoToolAvailable,
    Failed(String),
}

fn is_cjk_char(ch: char) -> bool {
    matches!(
        ch as u32,
        0x3000..=0x303F
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xF900..=0xFAFF
            | 0xFF00..=0xFFEF
    )
}

pub fn clean_ocr_output(raw: &str) -> String {
    let mut lines = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let chars: Vec<char> = trimmed.chars().collect();
        let mut out = String::with_capacity(trimmed.len());
        for i in 0..chars.len() {
            let ch = chars[i];
            if ch == ' '
                && i > 0
                && i + 1 < chars.len()
                && is_cjk_char(chars[i - 1])
                && is_cjk_char(chars[i + 1])
            {
                continue;
            }
            if ch == '\u{000C}' {
                continue;
            }
            out.push(ch);
        }
        let t = out.trim();
        if !t.is_empty() {
            lines.push(t.to_string());
        }
    }
    lines.join("\n")
}

#[cfg(target_os = "linux")]
mod linux_ocr {
    use std::path::Path;
    use std::process::{Command, Stdio};
    use std::sync::OnceLock;

    use crate::optional_tools::{find_executable_in_path, parse_tesseract_langs};

    use super::{clean_ocr_output, OcrOutcome};

    fn detected_lang_arg() -> Option<&'static str> {
        static LANG: OnceLock<Option<&'static str>> = OnceLock::new();
        *LANG.get_or_init(|| {
            let out = Command::new("tesseract")
                .arg("--list-langs")
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
                .ok()?;
            let text = String::from_utf8_lossy(&out.stdout);
            let (has_chi, has_eng) = parse_tesseract_langs(&text);
            if has_chi && has_eng {
                Some("chi_sim+eng")
            } else if has_chi {
                Some("chi_sim")
            } else if has_eng {
                Some("eng")
            } else {
                None
            }
        })
    }

    pub fn is_tesseract_available() -> bool {
        find_executable_in_path("tesseract").is_some()
    }

    pub fn extract_image_text(image_path: &Path) -> OcrOutcome {
        if !image_path.exists() {
            return OcrOutcome::Failed("image file missing".to_string());
        }
        let Some(bin) = find_executable_in_path("tesseract") else {
            return OcrOutcome::NoToolAvailable;
        };
        let mut cmd = Command::new(bin);
        cmd.arg(image_path).arg("stdout");
        if let Some(lang) = detected_lang_arg() {
            cmd.args(["-l", lang]);
        }
        cmd.args(["--psm", "6"])
            .stdin(Stdio::null())
            .stderr(Stdio::null());

        let out = match cmd.output() {
            Ok(o) => o,
            Err(e) => return OcrOutcome::Failed(e.to_string()),
        };
        if !out.status.success() {
            return OcrOutcome::Failed(format!("tesseract exit {:?}", out.status.code()));
        }
        let cleaned = clean_ocr_output(&String::from_utf8_lossy(&out.stdout));
        if cleaned.is_empty() {
            OcrOutcome::Empty
        } else {
            OcrOutcome::Text(cleaned)
        }
    }
}

#[cfg(target_os = "linux")]
pub use linux_ocr::{extract_image_text, is_tesseract_available};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_ocr_output_collapses_cjk_spaces_and_preserves_english() {
        let raw = "  你 好 世 界 \n\n  Hello World 2026  \u{000C}\n";
        assert_eq!(clean_ocr_output(raw), "你好世界\nHello World 2026");
    }
}
