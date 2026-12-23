use std::collections::HashSet;

use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, TimeZone};

use crate::card_meta::parse_color_swatch;
use crate::theme::Rgba;

/// Maximum UTF-8 payload size accepted by general in-memory text transforms (1 MiB).
pub const MAX_TEXT_TRANSFORM_BYTES: usize = 1024 * 1024;
/// Maximum UTF-8 payload size for Markdown <-> Excel TSV table conversion (512 KiB),
/// since Markdown formatting expands column padding and allocates per-cell buffers.
pub const MAX_TABLE_TRANSFORM_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextTransformKind {
    CleanUrlTracking,
    MergePdfLines,
    DedupLines,
    SortLines,
    ConvertTimestamp,
    UrlEncodeDecode,
    Base64EncodeDecode,
    MarkdownExcelTable,
    ColorToHex,
    ColorToRgb,
    ColorToHsl,
}

/// Known analytics / social-share / tracking query parameter keys stripped by `CleanUrlTracking`.
/// Functional / auth / signature keys like `v`, `p`, `q`, `id`, `page`, `list`, `t`, `wd`, `keyword`,
/// `ts` (signed CDN/API timestamps), `xsec_token`/`xsec_source` (Xiaohongshu required auth tokens),
/// and `chksm` (WeChat article checksum) are strictly preserved.
const TRACKING_PARAM_EXACT: &[&str] = &[
    "spm",
    "spm_id_from",
    "from_spmid",
    "vd_source",
    "buvid",
    "share_source",
    "share_medium",
    "share_plat",
    "share_session_id",
    "share_tag",
    "share_from",
    "share_id",
    "share_token",
    "shareurl",
    "unique_k",
    "up_id",
    "is_story_h5",
    "bbid",
    "fbclid",
    "gclid",
    "gbraid",
    "wbraid",
    "dclid",
    "yclid",
    "msclkid",
    "mc_cid",
    "mc_eid",
    "igshid",
    "si",
    "scm",
    "app_platform",
    "xhsshare",
    "bxsign",
    "ut_sk",
    "sp_tk",
    "suid",
    "sourcetype",
    "isappinstalled",
    "nsukey",
    "poc_token",
    "ref_src",
    "ref_url",
    "sender_device",
    "is_from_webapp",
    "tt_from",
    "enter_from",
    "feature",
    "_hsenc",
    "_hsmi",
    "mkt_tok",
    "oly_anon_id",
    "oly_enc_id",
];

fn is_tracking_param(key_lower: &str) -> bool {
    if key_lower.starts_with("utm_") || key_lower.starts_with("ga_") || key_lower.starts_with("hsa_") {
        return true;
    }
    TRACKING_PARAM_EXACT.contains(&key_lower)
}

fn clean_single_url(url: &str) -> String {
    let (without_frag, frag) = match url.find('#') {
        Some(idx) => (&url[..idx], Some(&url[idx..])),
        None => (url, None),
    };
    let Some(q_pos) = without_frag.find('?') else {
        return url.to_string();
    };
    let base = &without_frag[..q_pos];
    let query = &without_frag[q_pos + 1..];
    let mut removed_any = false;
    let kept: Vec<&str> = query
        .split('&')
        .filter(|pair| {
            if pair.is_empty() {
                return false;
            }
            let key = pair.split('=').next().unwrap_or("").trim().to_ascii_lowercase();
            if is_tracking_param(&key) {
                removed_any = true;
                false
            } else {
                true
            }
        })
        .collect();
    if !removed_any {
        return url.to_string();
    }

    let mut out = String::with_capacity(url.len());
    out.push_str(base);
    if !kept.is_empty() {
        out.push('?');
        out.push_str(&kept.join("&"));
    }
    if let Some(f) = frag {
        out.push_str(f);
    }
    out
}

/// Strips tracking query parameters from every `http://` / `https://` URL found inside `text`.
/// Returns `Some(cleaned)` if at least one URL was cleaned (changed).
pub fn clean_url_tracking_params(text: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut changed = false;

    while let Some(pos) = rest.find("http://").or_else(|| rest.find("https://")) {
        // Pick the earlier occurrence if both http:// and https:// exist
        let start = match (rest.find("http://"), rest.find("https://")) {
            (Some(a), Some(b)) => a.min(b),
            _ => pos,
        };
        out.push_str(&rest[..start]);
        let after = &rest[start..];
        let mut end = after.len();
        for (idx, ch) in after.char_indices() {
            if ch.is_whitespace()
                || matches!(
                    ch,
                    '"' | '\'' | '<' | '>' | '`' | '（' | '）' | '【' | '】' | '，' | '。' | '；'
                )
            {
                end = idx;
                break;
            }
        }
        // Trim trailing closing punctuation like `)` or `]` that wraps an inline URL
        let mut url_slice = &after[..end];
        while let Some(last) = url_slice.chars().last() {
            if matches!(last, ')' | ']' | ',' | ';') {
                end -= last.len_utf8();
                url_slice = &after[..end];
            } else {
                break;
            }
        }
        let cleaned = clean_single_url(url_slice);
        if cleaned != url_slice {
            changed = true;
        }
        out.push_str(&cleaned);
        rest = &after[end..];
    }
    out.push_str(rest);
    if changed {
        Some(out)
    } else {
        None
    }
}

pub fn text_contains_http_url(text: &str) -> bool {
    text.contains("http://") || text.contains("https://")
}

fn is_cjk_char(ch: char) -> bool {
    let cp = ch as u32;
    (0x4E00..=0x9FFF).contains(&cp)
        || (0x3400..=0x4DBF).contains(&cp)
        || (0x3000..=0x303F).contains(&cp)
        || (0xFF00..=0xFFEF).contains(&cp)
}

fn looks_like_list_or_heading(line: &str) -> bool {
    let t = line.trim_start();
    if t.starts_with('#')
        || t.starts_with("- ")
        || t.starts_with("* ")
        || t.starts_with("•")
        || t.starts_with("· ")
        || t.starts_with('>')
    {
        return true;
    }
    // Numbered list: "1. ", "2) ", "(1) ", "（一）"
    let bytes = t.as_bytes();
    let mut digits = 0usize;
    while digits < bytes.len() && bytes[digits].is_ascii_digit() {
        digits += 1;
    }
    if digits > 0 && digits <= 3 {
        if let Some(&sep) = bytes.get(digits) {
            if matches!(sep, b'.' | b')' | b':') {
                return true;
            }
        }
        if t[digits..].starts_with('、') {
            return true;
        }
    }
    false
}

/// Intelligently merges hard PDF / OCR / email line breaks while keeping blank-line paragraph
/// boundaries, headings, and bullet lists intact. Joins CJK without inserting spaces, joins
/// Latin words with a single space, and de-hyphenates split English words (`word-\nbreak`).
pub fn merge_pdf_broken_lines(text: &str) -> Option<String> {
    let norm = text.replace("\r\n", "\n").replace('\r', "\n");
    if !norm.contains('\n') {
        return None;
    }
    let lines: Vec<&str> = norm.split('\n').collect();
    let mut out = String::with_capacity(norm.len());
    let mut prev_blank = false;

    for raw_line in lines {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            if !out.is_empty() && !prev_blank {
                out.push_str("\n\n");
            }
            prev_blank = true;
            continue;
        }
        if out.is_empty() || prev_blank {
            out.push_str(trimmed);
            prev_blank = false;
            continue;
        }
        if looks_like_list_or_heading(trimmed) {
            out.push('\n');
            out.push_str(trimmed);
            continue;
        }
        // De-hyphenate Latin split word like `algo-\nrithm` -> `algorithm`
        let prev_last = out.chars().last();
        let next_first = trimmed.chars().next();
        if prev_last == Some('-')
            && next_first.is_some_and(|c| c.is_ascii_lowercase())
            && out
                .chars()
                .rev()
                .nth(1)
                .is_some_and(|c| c.is_ascii_alphabetic())
        {
            out.pop();
            out.push_str(trimmed);
        } else if prev_last.is_some_and(is_cjk_char) || next_first.is_some_and(is_cjk_char) {
            out.push_str(trimmed);
        } else {
            out.push(' ');
            out.push_str(trimmed);
        }
    }

    if out != norm && !out.is_empty() {
        Some(out)
    } else {
        None
    }
}

/// Removes duplicate lines (preserving first-seen order).
pub fn dedup_lines(text: &str) -> Option<String> {
    let norm = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut seen: HashSet<String> = HashSet::new();
    let mut kept: Vec<&str> = Vec::new();
    let mut removed = false;
    for line in norm.split('\n') {
        let key = line.trim().to_string();
        if seen.insert(key) {
            kept.push(line);
        } else {
            removed = true;
        }
    }
    if removed {
        Some(kept.join("\n"))
    } else {
        None
    }
}

/// Sorts non-empty lines case-insensitively.
pub fn sort_lines(text: &str) -> Option<String> {
    let norm = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<&str> = norm.split('\n').filter(|l| !l.trim().is_empty()).collect();
    if lines.len() < 2 {
        return None;
    }
    let orig = lines.clone();
    lines.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b)));
    if lines == orig {
        // Already ascending -> reverse to descending so the action always gives tangible feedback!
        lines.reverse();
    }
    Some(lines.join("\n"))
}

/// Bidirectional Unix timestamp <-> local datetime string converter.
pub fn convert_timestamp(text: &str) -> Option<String> {
    let t = text.trim();
    if t.is_empty() || t.contains('\n') {
        return None;
    }

    // 1. Numeric Unix timestamp (10-digit seconds or 13-digit milliseconds)
    let digits = t.strip_prefix('-').unwrap_or(t);
    if (digits.len() == 10 || digits.len() == 13) && digits.bytes().all(|b| b.is_ascii_digit()) {
        if let Ok(val) = t.parse::<i64>() {
            let dt = if digits.len() == 13 {
                let secs = val.div_euclid(1000);
                let ms = val.rem_euclid(1000) as u32;
                Local.timestamp_opt(secs, ms * 1_000_000).single()?
            } else {
                Local.timestamp_opt(val, 0).single()?
            };
            if digits.len() == 13 && dt.timestamp_subsec_millis() > 0 {
                return Some(dt.format("%Y-%m-%d %H:%M:%S%.3f").to_string());
            }
            return Some(dt.format("%Y-%m-%d %H:%M:%S").to_string());
        }
    }

    // 2. Date / DateTime string -> Unix timestamp (seconds)
    if let Ok(dt) = DateTime::parse_from_rfc3339(t) {
        return Some(dt.timestamp().to_string());
    }
    let cleaned = t.replace('/', "-");
    for fmt in [
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%d %H:%M",
    ] {
        if let Ok(ndt) = NaiveDateTime::parse_from_str(&cleaned, fmt) {
            if let Some(local_dt) = Local.from_local_datetime(&ndt).earliest() {
                return Some(local_dt.timestamp().to_string());
            }
        }
    }
    if let Ok(nd) = NaiveDate::parse_from_str(&cleaned, "%Y-%m-%d") {
        let ndt = nd.and_hms_opt(0, 0, 0)?;
        if let Some(local_dt) = Local.from_local_datetime(&ndt).earliest() {
            return Some(local_dt.timestamp().to_string());
        }
    }
    None
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn try_url_decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    let mut decoded_any = false;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                decoded_any = true;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    if !decoded_any {
        return None;
    }
    String::from_utf8(out).ok()
}

fn url_encode(s: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(s.len() * 2);
    for &b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0F) as usize] as char);
        }
    }
    out
}

/// Smart toggle: decodes if valid `%XX` UTF-8 percent-encoding is present, otherwise URL-encodes.
pub fn toggle_url_encode_decode(text: &str) -> Option<String> {
    if text.is_empty() {
        return None;
    }
    if let Some(dec) = try_url_decode(text) {
        if dec != text {
            return Some(dec);
        }
    }
    let enc = url_encode(text);
    if enc != text {
        Some(enc)
    } else {
        None
    }
}

const B64_ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64_ALPHABET[((n >> 18) & 63) as usize] as char);
        out.push(B64_ALPHABET[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(B64_ALPHABET[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(B64_ALPHABET[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub fn base64_decode(raw: &str) -> Option<Vec<u8>> {
    let compact: Vec<u8> = raw
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if compact.len() < 4 || compact.len() % 4 != 0 {
        return None;
    }
    let val = |b: u8| -> Option<u32> {
        match b {
            b'A'..=b'Z' => Some((b - b'A') as u32),
            b'a'..=b'z' => Some((b - b'a' + 26) as u32),
            b'0'..=b'9' => Some((b - b'0' + 52) as u32),
            b'+' | b'-' => Some(62),
            b'/' | b'_' => Some(63),
            _ => None,
        }
    };
    let mut out = Vec::with_capacity((compact.len() / 4) * 3);
    for chunk in compact.chunks_exact(4) {
        let c0 = val(chunk[0])?;
        let c1 = val(chunk[1])?;
        let pad2 = chunk[2] == b'=';
        let pad3 = chunk[3] == b'=';
        if pad2 && !pad3 {
            return None;
        }
        let c2 = if pad2 { 0 } else { val(chunk[2])? };
        let c3 = if pad3 { 0 } else { val(chunk[3])? };
        let n = (c0 << 18) | (c1 << 12) | (c2 << 6) | c3;
        out.push(((n >> 16) & 0xFF) as u8);
        if !pad2 {
            out.push(((n >> 8) & 0xFF) as u8);
        }
        if !pad3 {
            out.push((n & 0xFF) as u8);
        }
    }
    Some(out)
}

/// Smart toggle: decodes if input is clean UTF-8 Base64 (without binary control garbage),
/// otherwise Base64-encodes the UTF-8 string.
pub fn toggle_base64_encode_decode(text: &str) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(bytes) = base64_decode(trimmed) {
        if let Ok(decoded) = String::from_utf8(bytes) {
            let printable = !decoded.is_empty()
                && decoded
                    .chars()
                    .all(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t'));
            // Avoid misinterpreting plain single English words like "Test" as Base64 unless
            // padded, >= 8 chars, or containing non-alpha Base64 characters (`+`, `/`, `=`, digits)
            let looks_like_b64 = trimmed.ends_with('=')
                || trimmed.len() >= 8
                || trimmed.bytes().any(|b| matches!(b, b'+' | b'/' | b'0'..=b'9'));
            if printable && looks_like_b64 && decoded != trimmed {
                return Some(decoded);
            }
        }
    }
    Some(base64_encode(text.as_bytes()))
}

fn is_md_separator_row(line: &str) -> bool {
    let t = line.trim();
    if !t.contains('-') {
        return false;
    }
    t.chars()
        .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

fn split_md_row(line: &str) -> Vec<String> {
    let mut t = line.trim();
    if let Some(s) = t.strip_prefix('|') {
        t = s;
    }
    if let Some(s) = t.strip_suffix('|') {
        t = s;
    }
    t.split('|').map(|cell| cell.trim().to_string()).collect()
}

/// Fast O(1)-bounded detector for context menus: inspects at most the first 8 non-empty lines
/// (within the first 8 KiB) with zero heap allocation, NEVER converting a huge Excel sheet just
/// to decide whether to show the "Markdown <-> Excel" menu entry!
pub fn looks_like_markdown_or_excel_table(text: &str) -> bool {
    let window = if text.len() > 8_192 {
        let mut end = 8_192;
        while end > 0 && !text.is_char_boundary(end) {
            end -= 1;
        }
        &text[..end]
    } else {
        text
    };
    let mut non_empty = 0usize;
    let mut pipe_lines = 0usize;
    let mut has_md_sep = false;
    let mut has_tsv_row = false;
    for raw_line in window.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        non_empty += 1;
        if raw_line.contains('|') {
            pipe_lines += 1;
        }
        if is_md_separator_row(trimmed) {
            has_md_sep = true;
        }
        if raw_line.contains('\t') && raw_line.split('\t').count() >= 2 {
            has_tsv_row = true;
        }
        if non_empty >= 8 {
            break;
        }
    }
    if non_empty < 2 {
        return false;
    }
    (pipe_lines >= 2 && has_md_sep) || has_tsv_row
}

/// Bidirectional Markdown table <-> Excel/WPS TSV table converter.
pub fn convert_markdown_excel_table(text: &str) -> Option<String> {
    if text.len() > MAX_TABLE_TRANSFORM_BYTES {
        return None;
    }
    let norm = text.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = norm.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.len() < 2 {
        return None;
    }

    // Case 1: Markdown table -> Excel TSV
    let pipe_lines = lines.iter().filter(|l| l.contains('|')).count();
    if pipe_lines >= 2 && lines.iter().any(|l| is_md_separator_row(l)) {
        let mut tsv_rows: Vec<String> = Vec::new();
        for l in &lines {
            if is_md_separator_row(l) {
                continue;
            }
            if l.contains('|') {
                tsv_rows.push(split_md_row(l).join("\t"));
            }
        }
        if !tsv_rows.is_empty() {
            return Some(tsv_rows.join("\n"));
        }
    }

    // Case 2: Excel TSV -> Markdown table
    if lines.iter().any(|l| l.contains('\t')) {
        let rows: Vec<Vec<&str>> = lines
            .iter()
            .map(|l| l.split('\t').map(str::trim).collect())
            .collect();
        let col_count = rows.iter().map(Vec::len).max().unwrap_or(0);
        if col_count >= 2 {
            let mut md: Vec<String> = Vec::with_capacity(rows.len() + 1);
            for (ri, r) in rows.iter().enumerate() {
                let mut padded: Vec<String> = Vec::with_capacity(col_count);
                for ci in 0..col_count {
                    padded.push(r.get(ci).copied().unwrap_or("").replace('|', "\\|"));
                }
                md.push(format!("| {} |", padded.join(" | ")));
                if ri == 0 {
                    let sep = vec!["---"; col_count].join(" | ");
                    md.push(format!("| {sep} |"));
                }
            }
            return Some(md.join("\n"));
        }
    }

    None
}

pub fn rgba_to_hex(c: Rgba) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r, c.g, c.b)
}

pub fn rgba_to_rgb_css(c: Rgba) -> String {
    format!("rgb({}, {}, {})", c.r, c.g, c.b)
}

pub fn rgba_to_hsl_css(c: Rgba) -> String {
    let r = c.r as f64 / 255.0;
    let g = c.g as f64 / 255.0;
    let b = c.b as f64 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let l = (max + min) * 0.5;
    let s = if delta == 0.0 {
        0.0
    } else {
        delta / (1.0 - (2.0 * l - 1.0).abs())
    };
    let h = if delta == 0.0 {
        0.0
    } else if max == r {
        60.0 * (((g - b) / delta).rem_euclid(6.0))
    } else if max == g {
        60.0 * (((b - r) / delta) + 2.0)
    } else {
        60.0 * (((r - g) / delta) + 4.0)
    };
    format!(
        "hsl({}, {}%, {}%)",
        h.round() as i32 % 360,
        (s * 100.0).round() as i32,
        (l * 100.0).round() as i32
    )
}

/// Applies the requested `TextTransformKind` to `text`.
pub fn apply_text_transform(text: &str, kind: TextTransformKind) -> Option<String> {
    let max_bytes = match kind {
        TextTransformKind::MarkdownExcelTable => MAX_TABLE_TRANSFORM_BYTES,
        _ => MAX_TEXT_TRANSFORM_BYTES,
    };
    if text.len() > max_bytes {
        return None;
    }
    match kind {
        TextTransformKind::CleanUrlTracking => clean_url_tracking_params(text),
        TextTransformKind::MergePdfLines => merge_pdf_broken_lines(text),
        TextTransformKind::DedupLines => dedup_lines(text),
        TextTransformKind::SortLines => sort_lines(text),
        TextTransformKind::ConvertTimestamp => convert_timestamp(text),
        TextTransformKind::UrlEncodeDecode => toggle_url_encode_decode(text),
        TextTransformKind::Base64EncodeDecode => toggle_base64_encode_decode(text),
        TextTransformKind::MarkdownExcelTable => convert_markdown_excel_table(text),
        TextTransformKind::ColorToHex => parse_color_swatch(text).map(rgba_to_hex),
        TextTransformKind::ColorToRgb => parse_color_swatch(text).map(rgba_to_rgb_css),
        TextTransformKind::ColorToHsl => parse_color_swatch(text).map(rgba_to_hsl_css),
    }
}
