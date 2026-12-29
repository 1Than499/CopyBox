use std::path::Path;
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
    if raw.len() > 256 {
        return None;
    }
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
    if raw.len() > 4_096 {
        return None;
    }
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 1024
        || trimmed.chars().any(char::is_whitespace)
    {
        return None;
    }
    let rest = if let Some(s) = trimmed.get(..7).filter(|p| p.eq_ignore_ascii_case("http://")) {
        &trimmed[s.len()..]
    } else if let Some(s) = trimmed.get(..8).filter(|p| p.eq_ignore_ascii_case("https://")) {
        &trimmed[s.len()..]
    } else {
        return None;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() {
        return None;
    }
    // Strip optional userinfo@
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = if let Some(bracketed) = host_port.strip_prefix('[') {
        bracketed.split(']').next().unwrap_or("")
    } else {
        host_port.split(':').next().unwrap_or("")
    };
    if host.is_empty() {
        return None;
    }
    let is_localhost = host.eq_ignore_ascii_case("localhost") || host == "::1";
    let is_dotted_host = host.contains('.')
        && !host.starts_with('.')
        && !host.ends_with('.')
        && !host.contains("..");
    if is_localhost || is_dotted_host {
        Some(trimmed.to_string())
    } else {
        None
    }
}

/// Canonical single-source text item classifier (`Link` -> `Code` -> `Text`).
pub fn classify_text_item_type(text: &str) -> &'static str {
    if extract_single_line_url(text).is_some() {
        "Link"
    } else if detect_is_code(text) {
        "Code"
    } else {
        "Text"
    }
}

pub fn is_valid_json_container(raw: &str) -> bool {
    if raw.len() > 262_144 {
        return false;
    }
    let trimmed = raw.trim();
    if trimmed.len() > 200_000 {
        return false;
    }
    let looks_json = (trimmed.starts_with('{') && trimmed.ends_with('}'))
        || (trimmed.starts_with('[') && trimmed.ends_with(']'));
    looks_json && serde_json::from_str::<serde::de::IgnoredAny>(trimmed).is_ok()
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
    if let Some(swatch) = parse_color_swatch(content) {
        return CardSmartMeta {
            color_swatch: Some(swatch),
            extracted_url: None,
            is_json: false,
        };
    }
    if let Some(url) = extract_single_line_url(content) {
        return CardSmartMeta {
            color_swatch: None,
            extracted_url: Some(url),
            is_json: false,
        };
    }
    CardSmartMeta {
        color_swatch: None,
        extracted_url: None,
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
    // Pure single-line HTTP/HTTPS URLs (even containing `/Function` or `/fprintf` in path)
    // must NEVER be misclassified as Code!
    if extract_single_line_url(text).is_some() {
        return false;
    }
    // Cap scan window BEFORE touching huge multi-megabyte tails so `trim()`/`ends_with()` stay O(1).
    let sample_slice = if text.len() > 262_144 {
        let mut end = 8192;
        while end > 0 && !text.is_char_boundary(end) {
            end -= 1;
        }
        text[..end].trim_start()
    } else {
        let trimmed = text.trim();
        if (trimmed.starts_with('{') && trimmed.ends_with('}'))
            || (trimmed.starts_with('[') && trimmed.ends_with(']'))
            || (trimmed.starts_with('<') && trimmed.ends_with('>'))
        {
            return true;
        }
        trimmed
    };
    if sample_slice.is_empty() {
        return false;
    }
    // Cap scan window to 8KB so 1MB+ clipboard text never triggers multi-megabyte lowercasing.
    let sample = if sample_slice.len() > 8192 {
        let mut end = 8192;
        while end > 0 && !sample_slice.is_char_boundary(end) {
            end -= 1;
        }
        &sample_slice[..end]
    } else {
        sample_slice
    };
    let lower = sample.to_ascii_lowercase();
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
            r#"(?P<Key>"[^"\r\n]+"\s*:)|(?P<String>"[^"\r\n]*")|(?P<Brace>[{}\[\],:])|(?P<Number>\b\d+(?:\.\d+)?\b)|(?P<Keyword>\b(?:true|false|null|const|let|var|function|return|if|else|import|export|pub|fn|struct|impl|use|match)\b)|(?P<Other>[A-Za-z_][A-Za-z0-9_]*|[^"{}\[\],:\d\s]+|\s+|\d+|")"#,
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
    let preview: String = if raw.chars().nth(max_chars).is_some() {
        let mut s: String = raw.chars().take(max_chars).collect();
        s.push_str("...");
        s
    } else {
        raw.to_string()
    };

    let mut out = Vec::new();
    let mut cursor = 0usize;
    for caps in re_code_token().captures_iter(&preview) {
        let Some(full) = caps.get(0) else {
            continue;
        };
        if full.start() > cursor {
            out.push(CodeToken {
                text: preview[cursor..full.start()].to_string(),
                kind: CodeTokenKind::Plain,
            });
        }
        cursor = full.end();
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
    if cursor < preview.len() {
        out.push(CodeToken {
            text: preview[cursor..].to_string(),
            kind: CodeTokenKind::Plain,
        });
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEntryInfo {
    pub path: String,
    pub name: String,
    pub parent_dir: String,
    pub ext_upper: String,
    pub is_dir: bool,
    pub exists: bool,
    pub size_bytes: Option<u64>,
}

/// Returns true when the uppercase extension is a WIC-decodable raster image format.
pub fn is_previewable_image_ext(ext_upper: &str) -> bool {
    matches!(
        ext_upper,
        "PNG" | "JPG" | "JPEG" | "BMP" | "GIF" | "WEBP" | "ICO" | "TIF" | "TIFF" | "JFIF"
    )
}

impl FileEntryInfo {
    pub fn is_previewable_image(&self) -> bool {
        self.exists && !self.is_dir && is_previewable_image_ext(&self.ext_upper)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileCardMeta {
    pub total_count: usize,
    pub existing_count: usize,
    pub all_dirs: bool,
    pub total_size_bytes: Option<u64>,
    pub first: FileEntryInfo,
    pub entries: Vec<FileEntryInfo>,
}

impl FileCardMeta {
    pub fn first_image_entry(&self) -> Option<&FileEntryInfo> {
        self.entries.iter().find(|e| e.is_previewable_image())
    }

    pub fn image_entries(&self, max_n: usize) -> Vec<&FileEntryInfo> {
        self.entries
            .iter()
            .filter(|e| e.is_previewable_image())
            .take(max_n)
            .collect()
    }

    pub fn is_single_local_image(&self) -> bool {
        self.total_count == 1 && self.first.is_previewable_image()
    }
}

pub fn format_file_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if b < MB {
        let v = b / KB;
        if v >= 100.0 {
            format!("{v:.0} KB")
        } else {
            format!("{v:.1} KB")
        }
    } else if b < GB {
        let v = b / MB;
        if v >= 100.0 {
            format!("{v:.0} MB")
        } else {
            format!("{v:.1} MB")
        }
    } else {
        format!("{:.2} GB", b / GB)
    }
}

pub fn shorten_dir_path(dir: &str, max_chars: usize) -> String {
    let trimmed = dir.trim();
    let count = trimmed.chars().count();
    if count <= max_chars || max_chars < 10 {
        return trimmed.to_string();
    }
    let keep_tail = max_chars.saturating_sub(6);
    let prefix: String = trimmed.chars().take(3).collect();
    let tail: String = trimmed
        .chars()
        .rev()
        .take(keep_tail)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("{prefix}...{tail}")
}

/// Inspects newline-separated file/folder paths stored in a `File` clipboard item.
/// Skips slow network UNC stat calls (`\\server\...`) and caps `fs::metadata` probes to `max_stat`.
pub fn inspect_file_paths(content: &str, max_stat: usize) -> Option<FileCardMeta> {
    let paths: Vec<&str> = content
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if paths.is_empty() {
        return None;
    }

    let mut entries = Vec::with_capacity(paths.len().min(max_stat.max(1)));
    let mut existing_count = 0usize;
    let mut all_dirs = true;
    let mut size_sum = 0u64;
    let mut any_file_size = false;

    for (idx, raw) in paths.iter().enumerate() {
        let p = Path::new(raw);
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(raw)
            .to_string();
        let parent_dir = p
            .parent()
            .and_then(|d| d.to_str())
            .unwrap_or("")
            .to_string();
        let ext_upper = p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.trim().to_ascii_uppercase())
            .filter(|e| !e.is_empty() && e.len() <= 8)
            .unwrap_or_default();

        let is_unc = raw.starts_with(r"\\");
        let (exists, is_dir, size_bytes) = if !is_unc && idx < max_stat {
            match std::fs::metadata(p) {
                Ok(md) => {
                    let dir = md.is_dir();
                    let sz = if dir { None } else { Some(md.len()) };
                    (true, dir, sz)
                }
                Err(_) => (false, ext_upper.is_empty(), None),
            }
        } else {
            (true, ext_upper.is_empty(), None)
        };

        if exists {
            existing_count += 1;
        }
        if !is_dir {
            all_dirs = false;
        }
        if let Some(sz) = size_bytes {
            size_sum = size_sum.saturating_add(sz);
            any_file_size = true;
        }
        if idx < max_stat.max(1) {
            entries.push(FileEntryInfo {
                path: (*raw).to_string(),
                name,
                parent_dir,
                ext_upper,
                is_dir,
                exists,
                size_bytes,
            });
        }
    }

    let first = entries.first()?.clone();
    Some(FileCardMeta {
        total_count: paths.len(),
        existing_count,
        all_dirs,
        total_size_bytes: if any_file_size { Some(size_sum) } else { None },
        first,
        entries,
    })
}

/// Detects a single-line local raster image path copied as plain text (e.g. Explorer "Copy as path"
/// `"C:\Users\...\photo.png"` or `D:\pics\banner.jpg`), returning `FileCardMeta` only when the
/// local file actually exists on disk. Never probes slow network UNC paths.
pub fn inspect_local_image_text_path(content: &str) -> Option<FileCardMeta> {
    let trimmed = content.trim();
    if trimmed.is_empty() || trimmed.len() > 520 || trimmed.contains('\n') || trimmed.contains('\r') {
        return None;
    }
    let unquoted = trimmed
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(trimmed)
        .trim();
    if unquoted.len() < 5 || unquoted.len() > 512 || unquoted.starts_with(r"\\") {
        return None;
    }
    let bytes = unquoted.as_bytes();
    let looks_drive = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/');
    #[cfg(not(windows))]
    let looks_posix = bytes.len() >= 2 && bytes[0] == b'/' && bytes[1] != b'/';
    #[cfg(windows)]
    let looks_posix = false;
    if !looks_drive && !looks_posix {
        return None;
    }
    let ext = Path::new(unquoted)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.trim().to_ascii_uppercase())?;
    if !is_previewable_image_ext(&ext) {
        return None;
    }
    let fm = inspect_file_paths(unquoted, 1)?;
    if fm.is_single_local_image() {
        Some(fm)
    } else {
        None
    }
}

fn decode_file_uri_percent(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    let hex = |b: u8| -> Option<u8> {
        match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        }
    };
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| raw.to_string())
}

/// Parses one or more newline-separated local Windows drive paths from plain text
/// (supporting Explorer `Ctrl+Shift+C` double quotes, single quotes, forward slashes,
/// and `file:///C:/...` URIs), strictly rejecting URLs, UNC network paths, relative paths,
/// and non-path sentences.
pub fn parse_local_file_path_candidates(raw: &str) -> Option<Vec<String>> {
    if raw.len() > 65_536 {
        return None;
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lines: Vec<&str> = trimmed
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .take(65)
        .collect();
    if lines.is_empty() || lines.len() > 64 {
        return None;
    }

    let mut out = Vec::with_capacity(lines.len());
    for line in lines {
        if line.len() > 520 {
            return None;
        }
        let unquoted = line
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .or_else(|| line.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')))
            .unwrap_or(line)
            .trim();
        if unquoted.is_empty() || unquoted.len() > 520 {
            return None;
        }

        let decoded_buf: String;
        let is_file_uri = unquoted.len() >= 10
            && unquoted
                .get(..8)
                .is_some_and(|p| p.eq_ignore_ascii_case("file:///"));
        let candidate = if is_file_uri {
            decoded_buf = decode_file_uri_percent(unquoted.get(8..).unwrap_or(""));
            decoded_buf.trim()
        } else {
            unquoted
        };

        let bytes = candidate.as_bytes();
        // Require strict local Windows drive prefix (`C:\...` or `C:/...`), skipping slow UNC `\\server\...`
        let is_win_drive = bytes.len() >= 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && (bytes[2] == b'\\' || bytes[2] == b'/');

        if is_win_drive {
            let Some(tail) = candidate.get(3..) else {
                return None;
            };
            if tail
                .chars()
                .any(|c| matches!(c, '<' | '>' | '"' | '|' | '?' | '*' | '\0' | '\t'))
            {
                return None;
            }

            let mut normalized = candidate.replace('/', "\\");
            while normalized.len() > 3 && normalized.ends_with('\\') {
                normalized.pop();
            }
            out.push(normalized);
        } else {
            #[cfg(not(windows))]
            {
                let posix_path = if is_file_uri {
                    if candidate.starts_with('/') {
                        let stripped = candidate.trim_start_matches('/');
                        if !stripped.contains('/') {
                            return None;
                        }
                        format!("/{stripped}")
                    } else if candidate.contains('/') {
                        format!("/{candidate}")
                    } else {
                        return None;
                    }
                } else if bytes.len() >= 2 && bytes[0] == b'/' && bytes[1] != b'/' {
                    candidate.to_string()
                } else {
                    return None;
                };

                let Some(tail) = posix_path.get(1..) else {
                    return None;
                };
                if tail.is_empty()
                    || tail
                        .chars()
                        .any(|c| matches!(c, '<' | '>' | '"' | '|' | '?' | '*' | '\0' | '\t'))
                {
                    return None;
                }

                let mut normalized = posix_path;
                while normalized.len() > 1 && normalized.ends_with('/') {
                    normalized.pop();
                }
                out.push(normalized);
            }
            #[cfg(windows)]
            {
                return None;
            }
        }
    }

    Some(out)
}

/// Returns normalized local file/folder paths ONLY when EVERY non-empty line in `raw`
/// is a valid local Windows path AND actually exists on local disk (`fs::metadata`).
pub fn extract_existing_local_file_paths(raw: &str) -> Option<Vec<String>> {
    let candidates = parse_local_file_path_candidates(raw)?;
    for p in &candidates {
        if std::fs::metadata(Path::new(p)).is_err() {
            return None;
        }
    }
    Some(candidates)
}
