use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use chrono::{Datelike, Duration, Local, Weekday};
use regex::{Captures, Regex};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateInputPrompt {
    pub key: String,
    pub label: String,
    pub default_value: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MacroExpansion {
    pub text: String,
    /// Number of `VK_LEFT` keystrokes to send after pasting so the caret lands right at `{{cursor}}`.
    pub cursor_back_steps: usize,
    /// Byte offset inside `text` where `{{cursor}}` was placed (if present), allowing callers that
    /// normalize `text` (e.g. plain-text paste) to recompute exact post-normalization back steps.
    pub cursor_byte_pos: Option<usize>,
}

fn macro_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)\{\{\s*(?:(date(?:[+-]\d+d)?|time|datetime|year|weekday|guid|uuid|clip(?:board)?|cursor)|input:([^}]+?))\s*\}\}")
            .expect("valid macro regex")
    })
}

pub fn contains_macro(text: &str) -> bool {
    if text.is_empty() || !text.contains("{{") {
        return false;
    }
    macro_regex().is_match(text)
}

pub fn has_input_prompts(text: &str) -> bool {
    !extract_input_prompts(text).is_empty()
}

pub fn extract_input_prompts(text: &str) -> Vec<TemplateInputPrompt> {
    let mut result = Vec::new();
    if text.is_empty() || !text.contains("{{") {
        return result;
    }

    let mut seen = HashSet::new();
    for caps in macro_regex().captures_iter(text) {
        if let Some(raw_spec) = caps.get(2) {
            let (key, label, default_value) = parse_input_spec(raw_spec.as_str());
            if key.is_empty() {
                continue;
            }
            let lower = key.to_lowercase();
            if seen.insert(lower) {
                result.push(TemplateInputPrompt {
                    key,
                    label,
                    default_value,
                });
            }
        }
    }
    result
}

fn parse_input_spec(raw_spec: &str) -> (String, String, String) {
    let spec = raw_spec.trim();
    if let Some(eq_idx) = spec.find('=') {
        let label = spec[..eq_idx].trim().to_string();
        if label.is_empty() {
            return (String::new(), String::new(), String::new());
        }
        let def_val = spec[eq_idx + 1..].trim().to_string();
        return (label.clone(), label, def_val);
    }
    (spec.to_string(), spec.to_string(), String::new())
}

fn format_weekday(wd: Weekday, lang: &str) -> &'static str {
    if lang == "en-US" {
        match wd {
            Weekday::Mon => "Monday",
            Weekday::Tue => "Tuesday",
            Weekday::Wed => "Wednesday",
            Weekday::Thu => "Thursday",
            Weekday::Fri => "Friday",
            Weekday::Sat => "Saturday",
            Weekday::Sun => "Sunday",
        }
    } else {
        match wd {
            Weekday::Mon => "星期一",
            Weekday::Tue => "星期二",
            Weekday::Wed => "星期三",
            Weekday::Thu => "星期四",
            Weekday::Fri => "星期五",
            Weekday::Sat => "星期六",
            Weekday::Sun => "星期日",
        }
    }
}

/// Counts approximate visual grapheme clusters (matching Windows editor `VK_LEFT` steps):
/// normalizes `\r\n` / `\r` to `\n`, collapses variation selectors (`\u{FE0E}`/`\u{FE0F}`),
/// combining diacritical marks, Emoji skin-tone modifiers, and ZWJ (`\u{200D}`) sequences.
pub fn count_cursor_steps(s: &str) -> usize {
    let norm = s.replace("\r\n", "\n").replace('\r', "\n");
    let mut count = 0usize;
    let mut after_zwj = false;
    let mut prev_regional = false;
    for ch in norm.chars() {
        let cp = ch as u32;
        if cp == 0x200D {
            after_zwj = true;
            prev_regional = false;
            continue;
        }
        if after_zwj {
            // Character joined to previous emoji via ZWJ stays inside the same grapheme cluster
            after_zwj = false;
            prev_regional = false;
            continue;
        }
        // Variation selectors, combining marks, skin-tone modifiers, keycap combining mark
        let is_extending = matches!(
            cp,
            0xFE00..=0xFE0F
                | 0x0300..=0x036F
                | 0x1AB0..=0x1AFF
                | 0x1DC0..=0x1DFF
                | 0x20D0..=0x20FF
                | 0xFE20..=0xFE2F
                | 0x1F3FB..=0x1F3FF
                | 0xE0020..=0xE007F
        );
        if is_extending {
            continue;
        }
        // Regional indicator flag pairs (e.g. 🇨🇳 = 2 regional indicators -> 1 grapheme)
        if (0x1F1E6..=0x1F1FF).contains(&cp) {
            if prev_regional {
                prev_regional = false;
                continue;
            }
            prev_regional = true;
            count += 1;
            continue;
        }
        prev_regional = false;
        count += 1;
    }
    count
}

fn resolve_macro_capture(
    caps: &Captures<'_>,
    full_template: &str,
    now: chrono::DateTime<Local>,
    prior_clipboard_text: Option<&str>,
    ci_inputs: Option<&HashMap<String, &str>>,
    shared_defaults: &HashMap<String, String>,
    lang: &str,
) -> Option<String> {
    if let Some(raw_spec) = caps.get(2) {
        let (key, _, def_val) = parse_input_spec(raw_spec.as_str());
        if key.is_empty() {
            return Some(String::new());
        }
        let lower = key.to_lowercase();
        if let Some(map) = ci_inputs {
            if let Some(supplied) = map.get(&lower) {
                return Some((*supplied).to_string());
            }
        }
        if !def_val.is_empty() {
            return Some(def_val);
        }
        return Some(shared_defaults.get(&lower).cloned().unwrap_or_default());
    }

    let macro_key = caps
        .get(1)
        .map(|m| m.as_str().trim().to_ascii_lowercase())
        .unwrap_or_default();

    if macro_key == "cursor" {
        return None; // Handled directly without any sentinel char!
    }

    if let Some(rest) = macro_key.strip_prefix("date") {
        if rest.is_empty() {
            return Some(now.format("%Y-%m-%d").to_string());
        }
        if let Some(num_str) = rest.strip_suffix('d') {
            if let Ok(days) = num_str.parse::<i64>() {
                let target = now + Duration::days(days.clamp(-36500, 36500));
                return Some(target.format("%Y-%m-%d").to_string());
            }
        }
    }

    let val = match macro_key.as_str() {
        "time" => now.format("%H:%M:%S").to_string(),
        "datetime" => now.format("%Y-%m-%d %H:%M:%S").to_string(),
        "year" => now.year().to_string(),
        "weekday" => format_weekday(now.weekday(), lang).to_string(),
        "guid" | "uuid" => Uuid::new_v4().to_string(),
        "clipboard" | "clip" => {
            let clip = prior_clipboard_text.unwrap_or("");
            if clip == full_template {
                String::new()
            } else {
                clip.to_string()
            }
        }
        _ => caps.get(0).map(|m| m.as_str()).unwrap_or("").to_string(),
    };
    Some(val)
}

/// Single-pass, sentinel-free safe macro expansion returning both expanded text and
/// post-paste `{{cursor}}` grapheme left-step count.
pub fn expand_macros_with_cursor(
    text: &str,
    prior_clipboard_text: Option<&str>,
    input_values: Option<&HashMap<String, String>>,
    lang: &str,
) -> MacroExpansion {
    if text.is_empty() || !contains_macro(text) {
        return MacroExpansion {
            text: text.to_string(),
            cursor_back_steps: 0,
            cursor_byte_pos: None,
        };
    }

    let now = Local::now();
    let ci_inputs: Option<HashMap<String, &str>> = input_values.map(|m| {
        m.iter()
            .map(|(k, v)| (k.to_lowercase(), v.as_str()))
            .collect()
    });
    // Pre-collect first non-empty default for each input key so `{{input:Name=Alice}} ... {{input:Name}}`
    // shares the default cleanly even when no user override map is passed.
    let mut shared_defaults: HashMap<String, String> = HashMap::new();
    for p in extract_input_prompts(text) {
        if !p.default_value.is_empty() {
            shared_defaults
                .entry(p.key.to_lowercase())
                .or_insert(p.default_value);
        }
    }

    let mut out = String::with_capacity(text.len());
    let mut last_end = 0usize;
    let mut cursor_byte_pos: Option<usize> = None;

    for caps in macro_regex().captures_iter(text) {
        let Some(full) = caps.get(0) else {
            continue;
        };
        out.push_str(&text[last_end..full.start()]);
        match resolve_macro_capture(
            &caps,
            text,
            now,
            prior_clipboard_text,
            ci_inputs.as_ref(),
            &shared_defaults,
            lang,
        ) {
            None => {
                // First `{{cursor}}` marks target caret offset; any extra `{{cursor}}` is stripped cleanly.
                if cursor_byte_pos.is_none() {
                    cursor_byte_pos = Some(out.len());
                }
            }
            Some(rep) => out.push_str(&rep),
        }
        last_end = full.end();
    }
    out.push_str(&text[last_end..]);

    let cursor_back_steps = cursor_byte_pos
        .map(|pos| count_cursor_steps(&out[pos..]))
        .unwrap_or(0);

    MacroExpansion {
        text: out,
        cursor_back_steps,
        cursor_byte_pos,
    }
}

/// Single-pass safe macro expansion (immune to recursive self-injection)
pub fn expand_macros(
    text: &str,
    prior_clipboard_text: Option<&str>,
    input_values: Option<&HashMap<String, String>>,
    lang: &str,
) -> String {
    expand_macros_with_cursor(text, prior_clipboard_text, input_values, lang).text
}
