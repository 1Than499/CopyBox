use chrono::{DateTime, Duration, Local};
use regex::{Regex, RegexBuilder};

use crate::models::ClipboardItem;

/// Compact 20.5 KB O(1) lookup table mapping every CJK Unified Ideograph (`U+4E00..=U+9FFF`)
/// to its lowercase ASCII Pinyin initial (`b'a'..=b'z'`, or `0` if unmapped).
/// Covers GB2312 Level-1/Level-2, Traditional Chinese, and BMP CJK characters with zero external crates.
const PINYIN_INITIALS: &[u8; 20992] = include_bytes!("pinyin_initials.bin");

#[inline]
fn polyphone_alt_initial(ch: char) -> Option<u8> {
    Some(match ch {
        '重' | '长' | '藏' | '朝' | '传' | '曾' => {
            if primary_initial_raw(ch) == Some(b'z') {
                b'c'
            } else {
                b'z'
            }
        }
        '行' => b'h',
        '查' => b'z',
        '调' | '弹' => b't',
        '单' | '参' | '乘' | '伺' => b's',
        '会' => b'k',
        '乐' => b'y',
        '校' => b'j',
        '厦' | '省' => {
            if primary_initial_raw(ch) == Some(b'x') {
                b's'
            } else {
                b'x'
            }
        }
        '率' => b's',
        '秘' | '辟' | '泊' => {
            if primary_initial_raw(ch) == Some(b'b') {
                b'p'
            } else {
                b'b'
            }
        }
        '便' => b'p',
        '卡' => b'q',
        '区' => b'o',
        '说' => b'y',
        '盛' | '匙' => b'c',
        '折' => b's',
        '解' => b'x',
        '给' => b'j',
        '咳' => b'h',
        '畜' => b'c',
        '轧' => b'y',
        '吁' => b'x',
        '槛' => b'k',
        '咯' => b'g',
        '蛤' => b'h',
        '脯' => b'p',
        '都' => b'd',
        _ => return None,
    })
}

#[inline]
fn primary_initial_raw(ch: char) -> Option<u8> {
    let cp = ch as u32;
    if (0x4E00..=0x9FFF).contains(&cp) {
        let b = PINYIN_INITIALS[(cp - 0x4E00) as usize];
        if (b'a'..=b'z').contains(&b) {
            return Some(b);
        }
    }
    None
}

/// Returns `(primary, alternate)` lowercase ASCII Pinyin initials for a Chinese character.
#[inline]
pub fn pinyin_initials_for_char(ch: char) -> (Option<u8>, Option<u8>) {
    let p = primary_initial_raw(ch);
    let a = if p.is_some() {
        polyphone_alt_initial(ch).filter(|&alt| Some(alt) != p)
    } else {
        None
    };
    (p, a)
}

/// Converts a string into its primary Pinyin initial stream (keeping lowercase ASCII alphanumerics).
pub fn to_pinyin_initials(text: &str) -> String {
    let mut out = String::with_capacity(text.len().min(256));
    for ch in text.chars() {
        if let Some(p) = primary_initial_raw(ch) {
            out.push(p as char);
        } else if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        }
    }
    out
}

/// Fast contiguous substring match against the Pinyin initial + ASCII alphanumeric stream of `text`,
/// honoring common Chinese polyphones (e.g. `cq` & `zq` both match `"重庆"`, `yh` & `yx` both match `"银行"`).
/// Bounded to the first 4096 chars of `text` so even huge clipboard entries stay < 0.05 ms.
pub fn matches_pinyin_initials(text: &str, query_lower_ascii: &str) -> bool {
    let qb = query_lower_ascii.as_bytes();
    if qb.is_empty() || !qb.iter().all(|b| b.is_ascii_alphanumeric()) {
        return false;
    }

    // Collect compact stream of (primary, alt) tokens (stack-friendly Vec, bounded at 4096 chars)
    let mut stream: Vec<(u8, u8)> = Vec::with_capacity(text.len().min(256));
    let mut has_cjk = false;
    for ch in text.chars().take(4096) {
        if let Some(p) = primary_initial_raw(ch) {
            has_cjk = true;
            let alt = polyphone_alt_initial(ch).unwrap_or(0);
            stream.push((p, alt));
        } else if ch.is_ascii_alphanumeric() {
            stream.push((ch.to_ascii_lowercase() as u8, 0));
        }
    }
    if !has_cjk || stream.len() < qb.len() {
        return false;
    }

    let max_start = stream.len() - qb.len();
    'outer: for start in 0..=max_start {
        for (k, &want) in qb.iter().enumerate() {
            let (p, a) = stream[start + k];
            if p != want && a != want {
                continue 'outer;
            }
        }
        return true;
    }
    false
}

/// Zero-allocation case-insensitive ASCII substring search (avoids cloning 1MB+ clipboard bodies).
fn contains_ascii_case_insensitive(haystack: &str, needle_lower: &str) -> bool {
    let hb = haystack.as_bytes();
    let nb = needle_lower.as_bytes();
    if nb.is_empty() {
        return true;
    }
    if nb.len() > hb.len() {
        return false;
    }
    let first = nb[0];
    let first_upper = first.to_ascii_uppercase();
    let last_start = hb.len() - nb.len();
    let mut i = 0;
    while i <= last_start {
        let b = hb[i];
        if (b == first || b == first_upper) && hb[i..i + nb.len()].eq_ignore_ascii_case(nb) {
            return true;
        }
        i += 1;
    }
    false
}

const MAX_SEARCH_FIELD_SCAN_BYTES: usize = 64 * 1024;

fn bounded_search_slice(s: &str) -> &str {
    if s.len() <= MAX_SEARCH_FIELD_SCAN_BYTES {
        return s;
    }
    let mut end = MAX_SEARCH_FIELD_SCAN_BYTES;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

/// Matches `field` against `needle_lower` via direct case-insensitive substring FIRST,
/// then falling back to Pinyin initials when `needle_lower` is pure ASCII alphanumeric.
pub fn field_matches_term(field: &str, needle_lower: &str, allow_pinyin: bool) -> bool {
    if field.is_empty() || needle_lower.is_empty() {
        return false;
    }
    let field = bounded_search_slice(field);
    let direct_hit = if needle_lower.is_ascii() {
        contains_ascii_case_insensitive(field, needle_lower)
    } else {
        field.to_lowercase().contains(needle_lower)
    };
    if direct_hit {
        return true;
    }
    if allow_pinyin {
        return matches_pinyin_initials(field, needle_lower);
    }
    false
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateFilter {
    Today,
    Yesterday,
    LastDays(i64),
}

impl DateFilter {
    pub fn matches(self, item_dt: DateTime<Local>, now: DateTime<Local>) -> bool {
        let today = now.date_naive();
        let d = item_dt.date_naive();
        match self {
            Self::Today => d == today,
            Self::Yesterday => d == today - Duration::days(1),
            Self::LastDays(n) => {
                let cutoff = now - Duration::days(n.max(1));
                item_dt >= cutoff
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct ParsedSearchQuery {
    pub raw: String,
    pub app_filters: Vec<String>,
    pub tag_filters: Vec<String>,
    pub regex_filters: Vec<Regex>,
    pub date_filter: Option<DateFilter>,
    pub text_terms: Vec<String>,
}

impl ParsedSearchQuery {
    pub fn parse(raw: &str) -> Self {
        let trimmed = raw.trim();
        let mut q = Self {
            raw: trimmed.to_string(),
            app_filters: Vec::new(),
            tag_filters: Vec::new(),
            regex_filters: Vec::new(),
            date_filter: None,
            text_terms: Vec::new(),
        };
        if trimmed.is_empty() {
            return q;
        }

        for tok in split_search_tokens(trimmed) {
            if tok.is_empty() {
                continue;
            }
            let lower = tok.to_lowercase();

            // 1. Date / time range shortcuts: date:today, t:7d, @今天, @7天, @today, @7d, etc.
            if let Some(df) = parse_date_token(&lower) {
                q.date_filter = Some(df);
                continue;
            }

            // 2. Source app filter: @wechat / @code / @微信 / @wx
            if let Some(rest) = tok.strip_prefix('@') {
                let app = rest.trim().to_lowercase();
                if !app.is_empty() {
                    q.app_filters.push(app);
                    continue;
                }
            }

            // 3. Tag group filter: #工作 / #gz
            if let Some(rest) = tok.strip_prefix('#') {
                let tag = rest.trim().to_lowercase();
                if !tag.is_empty() {
                    q.tag_filters.push(tag);
                    continue;
                }
            }

            // 4. Regex filter: /pattern/ (min length 3 so standalone "/" stays literal)
            if tok.len() >= 3 && tok.starts_with('/') && tok.ends_with('/') {
                let pat = &tok[1..tok.len() - 1];
                if !pat.is_empty() {
                    if let Ok(re) = RegexBuilder::new(pat)
                        .case_insensitive(true)
                        .size_limit(256 * 1024)
                        .build()
                    {
                        q.regex_filters.push(re);
                        continue;
                    }
                }
            }

            q.text_terms.push(lower);
        }

        q
    }

    pub fn is_empty(&self) -> bool {
        self.app_filters.is_empty()
            && self.tag_filters.is_empty()
            && self.regex_filters.is_empty()
            && self.date_filter.is_none()
            && self.text_terms.is_empty()
    }

    pub fn has_structured_filters(&self) -> bool {
        !self.app_filters.is_empty()
            || !self.tag_filters.is_empty()
            || !self.regex_filters.is_empty()
            || self.date_filter.is_some()
    }

    /// Returns the clean free-text keyword to highlight on matched cards
    /// (excluding `@app`, `#tag`, `date:...`, `/regex/` prefixes).
    pub fn highlight_term(&self) -> String {
        self.text_terms.join(" ")
    }

    /// Evaluates whether `item` satisfies all parsed filters (AND semantics across tokens).
    /// Returns `(matched, ocr_matched)`.
    pub fn matches_item(&self, item: &ClipboardItem, now: DateTime<Local>) -> (bool, bool) {
        if self.is_empty() {
            return (true, false);
        }

        if let Some(df) = self.date_filter {
            if !df.matches(item.parsed_created_at(), now) {
                return (false, false);
            }
        }

        for app in &self.app_filters {
            let allow_py = app.is_ascii() && app.bytes().all(|b| b.is_ascii_alphanumeric());
            let hit = field_matches_term(&item.source_app, app, allow_py)
                || field_matches_term(&item.source_process, app, allow_py);
            if !hit {
                return (false, false);
            }
        }

        for tag in &self.tag_filters {
            let allow_py = tag.is_ascii() && tag.bytes().all(|b| b.is_ascii_alphanumeric());
            if !field_matches_term(&item.custom_tag, tag, allow_py) {
                return (false, false);
            }
        }

        let mut ocr_hit = false;

        for re in &self.regex_filters {
            let hit_ocr = !item.ocr_text.trim().is_empty()
                && re.is_match(bounded_search_slice(&item.ocr_text));
            let hit_main = re.is_match(bounded_search_slice(&item.content))
                || re.is_match(&item.summary)
                || re.is_match(&item.source_app)
                || re.is_match(&item.custom_tag);
            if !hit_main && !hit_ocr {
                return (false, false);
            }
            if hit_ocr {
                ocr_hit = true;
            }
        }

        for term in &self.text_terms {
            let allow_py =
                term.len() >= 2 && term.is_ascii() && term.bytes().all(|b| b.is_ascii_alphanumeric());
            // Check cheap metadata fields BEFORE scanning potentially huge `content` / `ocr_text`.
            let hit_main = field_matches_term(&item.summary, term, allow_py)
                || field_matches_term(&item.custom_tag, term, allow_py)
                || field_matches_term(&item.source_app, term, allow_py)
                || field_matches_term(&item.source_process, term, allow_py)
                || field_matches_term(&item.content, term, allow_py);
            let hit_ocr = !item.ocr_text.trim().is_empty()
                && field_matches_term(&item.ocr_text, term, allow_py);
            if !hit_main && !hit_ocr {
                return (false, false);
            }
            if hit_ocr {
                ocr_hit = true;
            }
        }

        (true, ocr_hit)
    }
}

fn parse_date_token(lower: &str) -> Option<DateFilter> {
    let arg = lower
        .strip_prefix("date:")
        .or_else(|| lower.strip_prefix("t:"))
        .or_else(|| lower.strip_prefix("time:"))
        .or_else(|| lower.strip_prefix('@'))?;
    match arg {
        "today" | "jt" | "今天" | "今日" => Some(DateFilter::Today),
        "yesterday" | "zt" | "昨天" | "昨日" => Some(DateFilter::Yesterday),
        "7d" | "week" | "7天" | "近7天" | "本周" | "一周" => Some(DateFilter::LastDays(7)),
        "30d" | "month" | "30天" | "近30天" | "本月" | "一月" => Some(DateFilter::LastDays(30)),
        _ => {
            if let Some(num_s) = arg.strip_suffix('d').or_else(|| arg.strip_suffix('天')) {
                if let Ok(days) = num_s.parse::<i64>() {
                    if (1..=3650).contains(&days) {
                        return Some(DateFilter::LastDays(days));
                    }
                }
            }
            None
        }
    }
}

/// Splits a search string on whitespace while keeping `/regex with spaces/` intact.
fn split_search_tokens(raw: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let bytes = raw.as_bytes();
    let mut i = 0usize;
    let n = bytes.len();
    while i < n {
        while i < n && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= n {
            break;
        }
        let start = i;
        if bytes[i] == b'/' {
            i += 1;
            let mut escaped = false;
            while i < n {
                if escaped {
                    escaped = false;
                } else if bytes[i] == b'\\' {
                    escaped = true;
                } else if bytes[i] == b'/' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            out.push(&raw[start..i]);
        } else {
            while i < n && !bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            out.push(&raw[start..i]);
        }
    }
    out
}

/// Extracts the clean display highlight keyword from a raw search box query
/// WITHOUT compiling any `/regex/` patterns (safe to call in 60 FPS card rendering).
pub fn extract_highlight_keyword(raw_query: &str) -> String {
    let trimmed = raw_query.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let mut terms: Vec<String> = Vec::new();
    for tok in split_search_tokens(trimmed) {
        if tok.is_empty() {
            continue;
        }
        let lower = tok.to_lowercase();
        if parse_date_token(&lower).is_some() {
            continue;
        }
        if tok.strip_prefix('@').is_some_and(|r| !r.trim().is_empty()) {
            continue;
        }
        if tok.strip_prefix('#').is_some_and(|r| !r.trim().is_empty()) {
            continue;
        }
        if tok.len() >= 3 && tok.starts_with('/') && tok.ends_with('/') {
            let pat = &tok[1..tok.len() - 1];
            if !pat.is_empty() {
                continue;
            }
        }
        terms.push(lower);
    }
    terms.join(" ")
}
