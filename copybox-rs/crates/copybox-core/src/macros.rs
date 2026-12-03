use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use chrono::{Datelike, Local, Weekday};
use regex::{Captures, Regex};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateInputPrompt {
    pub key: String,
    pub label: String,
    pub default_value: String,
}

fn macro_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)\{\{\s*(?:(date|time|datetime|year|weekday|guid|uuid|clipboard)|input:([^}]+?))\s*\}\}")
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
        if eq_idx > 0 {
            let label = spec[..eq_idx].trim().to_string();
            let def_val = spec[eq_idx + 1..].trim().to_string();
            return (label.clone(), label, def_val);
        }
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

/// Single-pass safe macro expansion (immune to recursive self-injection)
pub fn expand_macros(
    text: &str,
    prior_clipboard_text: Option<&str>,
    input_values: Option<&HashMap<String, String>>,
    lang: &str,
) -> String {
    if text.is_empty() || !contains_macro(text) {
        return text.to_string();
    }

    let now = Local::now();
    let ci_inputs: Option<HashMap<String, &str>> = input_values.map(|m| {
        m.iter()
            .map(|(k, v)| (k.to_lowercase(), v.as_str()))
            .collect()
    });

    macro_regex()
        .replace_all(text, |caps: &Captures| {
            if let Some(raw_spec) = caps.get(2) {
                let (key, _, def_val) = parse_input_spec(raw_spec.as_str());
                if let Some(ref map) = ci_inputs {
                    if let Some(supplied) = map.get(&key.to_lowercase()) {
                        return (*supplied).to_string();
                    }
                }
                return def_val;
            }

            let macro_key = caps
                .get(1)
                .map(|m| m.as_str().trim().to_ascii_lowercase())
                .unwrap_or_default();

            match macro_key.as_str() {
                "date" => now.format("%Y-%m-%d").to_string(),
                "time" => now.format("%H:%M:%S").to_string(),
                "datetime" => now.format("%Y-%m-%d %H:%M:%S").to_string(),
                "year" => now.year().to_string(),
                "weekday" => format_weekday(now.weekday(), lang).to_string(),
                "guid" | "uuid" => Uuid::new_v4().to_string(),
                "clipboard" => {
                    let clip = prior_clipboard_text.unwrap_or("");
                    if clip == text {
                        String::new()
                    } else {
                        clip.to_string()
                    }
                }
                _ => caps.get(0).map(|m| m.as_str()).unwrap_or("").to_string(),
            }
        })
        .into_owned()
}
