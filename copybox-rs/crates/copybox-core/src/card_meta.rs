use std::sync::OnceLock;

use regex::Regex;

use crate::theme::Rgba;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardSmartMeta {
    pub color_swatch: Option<Rgba>,
    pub extracted_url: Option<String>,
    pub is_json: bool,
}

fn re_hex_color() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^#([0-9A-Fa-f]{3}|[0-9A-Fa-f]{6}|[0-9A-Fa-f]{8})$").expect("hex regex")
    })
}

fn re_rgb_color() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)^rgba?\(\s*(\d{1,3})\s*,\s*(\d{1,3})\s*,\s*(\d{1,3})(?:\s*,\s*([01]?(?:\.\d+)?))?\s*\)$")
            .expect("rgb regex")
    })
}

fn re_trailing_spaces() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"[ \t]+\n").expect("trailing spaces regex"))
}

fn re_multi_newlines() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\n{3,}").expect("multi newlines regex"))
}

pub fn parse_color_swatch(raw: &str) -> Option<Rgba> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 36 {
        return None;
    }

    if let Some(caps) = re_hex_color().captures(trimmed) {
        let hex_part = &caps[1];
        return match hex_part.len() {
            3 => {
                let r = u8::from_str_radix(&hex_part[0..1], 16).ok()? * 17;
                let g = u8::from_str_radix(&hex_part[1..2], 16).ok()? * 17;
                let b = u8::from_str_radix(&hex_part[2..3], 16).ok()? * 17;
                Some(Rgba::new(r, g, b, 255))
            }
            6 => {
                let r = u8::from_str_radix(&hex_part[0..2], 16).ok()?;
                let g = u8::from_str_radix(&hex_part[2..4], 16).ok()?;
                let b = u8::from_str_radix(&hex_part[4..6], 16).ok()?;
                Some(Rgba::new(r, g, b, 255))
            }
            8 => {
                // Match WPF ColorConverter (#AARRGGBB)
                let a = u8::from_str_radix(&hex_part[0..2], 16).ok()?;
                let r = u8::from_str_radix(&hex_part[2..4], 16).ok()?;
                let g = u8::from_str_radix(&hex_part[4..6], 16).ok()?;
                let b = u8::from_str_radix(&hex_part[6..8], 16).ok()?;
                Some(Rgba::new(r, g, b, a))
            }
            _ => None,
        };
    }

    if let Some(caps) = re_rgb_color().captures(trimmed) {
        let r: u16 = caps[1].parse().ok()?;
        let g: u16 = caps[2].parse().ok()?;
        let b: u16 = caps[3].parse().ok()?;
        if r <= 255 && g <= 255 && b <= 255 {
            let a = if let Some(am) = caps.get(4) {
                let alpha: f64 = am.as_str().parse().ok()?;
                (alpha * 255.0).round().clamp(0.0, 255.0) as u8
            } else {
                255
            };
            return Some(Rgba::new(r as u8, g as u8, b as u8, a));
        }
    }

    None
}

pub fn extract_single_line_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 1024
        || trimmed.contains('\n')
        || trimmed.contains('\r')
        || trimmed.contains(' ')
    {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if (lower.starts_with("http://") || lower.starts_with("https://"))
        && trimmed.len() > 10
        && trimmed.contains('.')
    {
        Some(trimmed.to_string())
    } else {
        None
    }
}

pub fn is_valid_json_container(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.len() > 200_000 {
        return false;
    }
    let looks_json = (trimmed.starts_with('{') && trimmed.ends_with('}'))
        || (trimmed.starts_with('[') && trimmed.ends_with(']'));
    looks_json && serde_json::from_str::<serde_json::Value>(trimmed).is_ok()
}

pub fn try_format_json(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let val: serde_json::Value = serde_json::from_str(trimmed).ok()?;
    serde_json::to_string_pretty(&val).ok()
}

pub fn analyze_card_meta(content: &str, is_image: bool, is_file: bool) -> CardSmartMeta {
    if is_image || is_file || content.trim().is_empty() {
        return CardSmartMeta {
            color_swatch: None,
            extracted_url: None,
            is_json: false,
        };
    }
    CardSmartMeta {
        color_swatch: parse_color_swatch(content),
        extracted_url: extract_single_line_url(content),
        is_json: is_valid_json_container(content),
    }
}

pub fn normalize_plain_text(raw: &str) -> String {
    if raw.is_empty() {
        return String::new();
    }
    let s = raw.replace("\r\n", "\n").replace('\r', "\n");
    let s = re_trailing_spaces().replace_all(&s, "\n");
    let s = re_multi_newlines().replace_all(&s, "\n\n");
    s.trim().to_string()
}

pub fn detect_is_code(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    if (trimmed.starts_with('{') && trimmed.ends_with('}'))
        || (trimmed.starts_with('[') && trimmed.ends_with(']'))
        || (trimmed.starts_with('<') && trimmed.ends_with('>'))
    {
        return true;
    }
    let lower = text.to_ascii_lowercase();
    const CODE_KEYWORDS: &[&str] = &[
        "function",
        "class ",
        "public ",
        "private ",
        "protected ",
        "return ",
        "const ",
        "let ",
        "var ",
        "import ",
        "export ",
        "from ",
        "def ",
        "if (",
        "for (",
        "while (",
        "select ",
        "insert into",
        "update ",
        "namespace ",
        "using system",
        "console.log",
        "printf",
        "std::",
        "fn ",
        "pub fn ",
        "impl ",
    ];
    CODE_KEYWORDS.iter().any(|kw| lower.contains(kw))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeTokenKind {
    Key,
    Colon,
    StringLit,
    Brace,
    NumberOrKeyword,
    Plain,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeToken {
    pub text: String,
    pub kind: CodeTokenKind,
}

fn re_code_token() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r#"(?P<Key>"[^"\r\n]+"\s*:)|(?P<String>"[^"\r\n]*")|(?P<Brace>[{}\[\],:])|(?P<Number>\b\d+(?:\.\d+)?\b)|(?P<Keyword>\b(?:true|false|null|const|let|var|function|return|if|else|import|export|pub|fn|struct|impl|use|match)\b)|(?P<Other>[^"{}\[\],:\d\s]+|\s+)"#,
        )
        .expect("code token regex")
    })
}

pub fn tokenize_code_preview(raw: &str) -> Vec<CodeToken> {
    tokenize_code_with_limit(raw, 420)
}

pub fn tokenize_code_with_limit(raw: &str, max_chars: usize) -> Vec<CodeToken> {
    if raw.is_empty() {
        return Vec::new();
    }
    let preview: String = if raw.chars().count() > max_chars {
        let mut s: String = raw.chars().take(max_chars).collect();
        s.push_str("...");
        s
    } else {
        raw.to_string()
    };

    let mut out = Vec::new();
    for caps in re_code_token().captures_iter(&preview) {
        if let Some(m) = caps.name("Key") {
            let v = m.as_str();
            if let Some(colon) = v.rfind(':') {
                if colon > 0 {
                    out.push(CodeToken {
                        text: v[..colon].to_string(),
                        kind: CodeTokenKind::Key,
                    });
                    out.push(CodeToken {
                        text: ":".to_string(),
                        kind: CodeTokenKind::Colon,
                    });
                    continue;
                }
            }
            out.push(CodeToken {
                text: v.to_string(),
                kind: CodeTokenKind::Key,
            });
        } else if let Some(m) = caps.name("String") {
            out.push(CodeToken {
                text: m.as_str().to_string(),
                kind: CodeTokenKind::StringLit,
            });
        } else if let Some(m) = caps.name("Brace") {
            out.push(CodeToken {
                text: m.as_str().to_string(),
                kind: CodeTokenKind::Brace,
            });
        } else if let Some(m) = caps.name("Number").or_else(|| caps.name("Keyword")) {
            out.push(CodeToken {
                text: m.as_str().to_string(),
                kind: CodeTokenKind::NumberOrKeyword,
            });
        } else if let Some(m) = caps.name("Other") {
            out.push(CodeToken {
                text: m.as_str().to_string(),
                kind: CodeTokenKind::Plain,
            });
        }
    }
    out
}
