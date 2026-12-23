use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::models::{AppSettings, ClipboardItem};
use crate::sensitive::contains_sensitive_data;
use crate::text_transform::{apply_text_transform, text_contains_http_url, TextTransformKind};

/// User-defined clipboard automation rule ("If source process / keyword matches -> tag / clean / pin / burn").
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "PascalCase", default)]
pub struct AutoRuleItem {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub match_process: String,
    pub match_keyword: String,
    pub is_regex: bool,
    pub action_tag: String,
    pub action_clean_url: bool,
    pub action_pin: bool,
    pub action_burn_mins: i32,
}

impl Default for AutoRuleItem {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4().simple().to_string(),
            name: String::new(),
            enabled: true,
            match_process: String::new(),
            match_keyword: String::new(),
            is_regex: false,
            action_tag: String::new(),
            action_clean_url: false,
            action_pin: false,
            action_burn_mins: 0,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AutoRuleOutcome {
    pub cleaned_content: Option<String>,
    pub auto_tag: Option<String>,
    pub should_pin: bool,
    pub burn_after_mins: i32,
    pub matched_rule_names: Vec<String>,
}

/// Process stems (lowercased, WITHOUT `.exe`) matching `get_foreground_window_info()` output.
const PDF_READER_STEMS: &[&str] = &[
    "acrobat",
    "acrord32",
    "foxitpdfreader",
    "foxitreader",
    "foxitphantompdf",
    "sumatrapdf",
    "cajviewer",
    "pdfelement",
    "pdfxedit",
    "wpspdf",
    "kdocs",
    "zotero",
    "mendeley",
    "calibre",
    "ebook-viewer",
];

const IDE_PROCESS_STEMS: &[&str] = &[
    "code",
    "code - insiders",
    "cursor",
    "windsurf",
    "antigravity",
    "idea64",
    "idea",
    "pycharm64",
    "pycharm",
    "clion64",
    "clion",
    "webstorm64",
    "webstorm",
    "goland64",
    "goland",
    "rider64",
    "rider",
    "rustrover64",
    "rustrover",
    "devenv",
    "sublime_text",
    "notepad++",
    "zed",
    "fleet",
    "trae",
];

const TERMINAL_PROCESS_STEMS: &[&str] = &[
    "windowsterminal",
    "wt",
    "powershell",
    "pwsh",
    "cmd",
    "mintty",
    "wezterm-gui",
    "wezterm",
    "alacritty",
    "tabby",
    "xshell",
    "finalshell",
    "mobaxterm",
    "warp",
    "hyper",
];

const BROWSER_PROCESS_STEMS: &[&str] = &[
    "chrome",
    "msedge",
    "firefox",
    "brave",
    "arc",
    "opera",
    "vivaldi",
    "360chrome",
    "360se",
    "qqbrowser",
    "quark",
    "zen",
    "floorp",
];

fn normalize_process_stem(raw: &str) -> String {
    let trimmed = raw.trim().to_lowercase();
    let base = trimmed
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(trimmed.as_str());
    base.strip_suffix(".exe").unwrap_or(base).to_string()
}

/// Exact or prefix-family process stem match (never falls back to matching arbitrary webpage titles!).
fn matches_process_stem(proc_stem: &str, stems: &[&str]) -> bool {
    if proc_stem.is_empty() {
        return false;
    }
    stems.iter().any(|&s| proc_stem == s)
}

fn contains_ascii_word(haystack_lower: &str, word: &str) -> bool {
    let mut start = 0usize;
    while let Some(rel) = haystack_lower[start..].find(word) {
        let pos = start + rel;
        let end = pos + word.len();
        let prev_ok = haystack_lower[..pos]
            .chars()
            .next_back()
            .map(|c| !c.is_ascii_alphanumeric())
            .unwrap_or(true);
        let next_ok = haystack_lower[end..]
            .chars()
            .next()
            .map(|c| !c.is_ascii_alphanumeric())
            .unwrap_or(true);
        if prev_ok && next_ok {
            return true;
        }
        start = end;
    }
    false
}

fn looks_like_otp_verification_code(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 220 {
        return false;
    }
    let lower = trimmed.to_lowercase();
    let has_otp_hint = lower.contains("验证码")
        || lower.contains("校验码")
        || lower.contains("动态码")
        || lower.contains("verification code")
        || contains_ascii_word(&lower, "otp")
        || contains_ascii_word(&lower, "passcode");
    if !has_otp_hint {
        return false;
    }
    // Check if there is a standalone 4-8 digit run
    let mut digits = 0usize;
    for ch in trimmed.chars() {
        if ch.is_ascii_digit() {
            digits += 1;
        } else {
            if (4..=8).contains(&digits) {
                return true;
            }
            digits = 0;
        }
    }
    (4..=8).contains(&digits)
}

fn rule_regex_cache() -> &'static Mutex<HashMap<String, Option<Regex>>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Option<Regex>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Validates a custom auto-rule regex pattern before saving so invalid syntax is reported to the user.
pub fn validate_rule_regex(pattern: &str) -> Result<(), String> {
    RegexBuilder::new(pattern)
        .case_insensitive(true)
        .size_limit(256 * 1024)
        .build()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn cached_regex_is_match(pattern: &str, text: &str) -> bool {
    let re_opt = if let Ok(mut guard) = rule_regex_cache().lock() {
        if let Some(cached) = guard.get(pattern) {
            cached.clone()
        } else {
            if guard.len() >= 64 {
                guard.clear();
            }
            let compiled = RegexBuilder::new(pattern)
                .case_insensitive(true)
                .size_limit(256 * 1024)
                .build()
                .ok();
            guard.insert(pattern.to_string(), compiled.clone());
            compiled
        }
    } else {
        RegexBuilder::new(pattern)
            .case_insensitive(true)
            .size_limit(256 * 1024)
            .build()
            .ok()
    };
    re_opt.as_ref().is_some_and(|re| re.is_match(text))
}

/// Maximum text size eligible for automatic background rewrite rules (URL clean / PDF line merge).
const AUTO_RULE_TRANSFORM_MAX_BYTES: usize = 256 * 1024;
/// Maximum prefix bytes scanned by keyword/regex/sensitive/URL auto-rule matchers.
const AUTO_RULE_MATCH_SCAN_BYTES: usize = 32 * 1024;

fn utf8_prefix_bounded(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

/// Evaluates all built-in + custom automation rules for a newly captured clipboard item.
pub fn evaluate_auto_rules(settings: &AppSettings, item: &ClipboardItem) -> AutoRuleOutcome {
    let mut out = AutoRuleOutcome::default();
    if item.is_image() || item.is_file() {
        return out;
    }

    let has_enabled_custom = settings.custom_auto_rules.iter().any(|r| r.enabled);
    if !settings.auto_clean_url_tracking
        && !settings.auto_merge_pdf_lines
        && !settings.auto_tag_by_source_app
        && settings.sensitive_burn_after_mins <= 0
        && !has_enabled_custom
    {
        return out;
    }

    let proc_stem = normalize_process_stem(&item.source_process);
    let app_lower = item.source_app.trim().to_lowercase();
    let mut current_text: std::borrow::Cow<'_, str> = std::borrow::Cow::Borrowed(&item.content);
    let is_code_item = item.is_code();

    // 1. Built-in: auto-strip URL tracking params (skip code blocks & huge payloads!)
    if settings.auto_clean_url_tracking
        && !is_code_item
        && current_text.len() <= AUTO_RULE_TRANSFORM_MAX_BYTES
        && text_contains_http_url(&current_text)
    {
        if let Some(cleaned) =
            apply_text_transform(&current_text, TextTransformKind::CleanUrlTracking)
        {
            if cleaned != current_text.as_ref() {
                out.cleaned_content = Some(cleaned.clone());
                current_text = std::borrow::Cow::Owned(cleaned);
                out.matched_rule_names.push("AutoCleanUrl".to_string());
            }
        }
    }

    // 2. Built-in: auto-merge broken PDF lines when copying from PDF readers (strictly process stem!)
    if settings.auto_merge_pdf_lines
        && current_text.len() <= AUTO_RULE_TRANSFORM_MAX_BYTES
        && current_text.contains('\n')
        && matches_process_stem(&proc_stem, PDF_READER_STEMS)
    {
        if let Some(merged) = apply_text_transform(&current_text, TextTransformKind::MergePdfLines)
        {
            if merged != current_text.as_ref() {
                out.cleaned_content = Some(merged.clone());
                current_text = std::borrow::Cow::Owned(merged);
                out.matched_rule_names.push("AutoMergePdf".to_string());
            }
        }
    }

    // 3. Built-in: auto-tag by source app (IDE / Terminal / Browser URL — strictly process stem!)
    if settings.auto_tag_by_source_app {
        let is_en = settings.language.eq_ignore_ascii_case("en-US");
        if matches_process_stem(&proc_stem, IDE_PROCESS_STEMS) {
            out.auto_tag = Some(if is_en { "Code" } else { "代码" }.to_string());
            out.matched_rule_names.push("AutoTagApp".to_string());
        } else if matches_process_stem(&proc_stem, TERMINAL_PROCESS_STEMS) {
            out.auto_tag = Some(if is_en { "Terminal" } else { "终端" }.to_string());
            out.matched_rule_names.push("AutoTagApp".to_string());
        } else if matches_process_stem(&proc_stem, BROWSER_PROCESS_STEMS)
            && text_contains_http_url(utf8_prefix_bounded(&current_text, AUTO_RULE_MATCH_SCAN_BYTES))
        {
            out.auto_tag = Some(if is_en { "Web" } else { "网页" }.to_string());
            out.matched_rule_names.push("AutoTagApp".to_string());
        }
    }

    // 4. User-defined custom rules (evaluated before built-in burn so `action_pin` cleanly takes precedence)
    let mut text_lower_cache: Option<String> = None;
    for rule in &settings.custom_auto_rules {
        if !rule.enabled {
            continue;
        }
        let want_proc = rule.match_process.trim();
        let want_kw = rule.match_keyword.trim();
        if want_proc.is_empty() && want_kw.is_empty() {
            continue;
        }
        if !want_proc.is_empty() {
            let p_match = want_proc
                .split([',', ';', '|'])
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .any(|tok| {
                    let t_stem = normalize_process_stem(tok);
                    let t_low = tok.to_lowercase();
                    (!proc_stem.is_empty() && !t_stem.is_empty() && proc_stem.contains(&t_stem))
                        || (!app_lower.is_empty() && !t_low.is_empty() && app_lower.contains(&t_low))
                });
            if !p_match {
                continue;
            }
        }
        if !want_kw.is_empty() {
            let scan_window = utf8_prefix_bounded(&current_text, AUTO_RULE_MATCH_SCAN_BYTES);
            let k_match = if rule.is_regex {
                cached_regex_is_match(want_kw, scan_window)
            } else {
                let low = text_lower_cache.get_or_insert_with(|| scan_window.to_lowercase());
                low.contains(&want_kw.to_lowercase())
            };
            if !k_match {
                continue;
            }
        }

        if rule.action_clean_url
            && current_text.len() <= AUTO_RULE_TRANSFORM_MAX_BYTES
            && text_contains_http_url(&current_text)
        {
            if let Some(cleaned) =
                apply_text_transform(&current_text, TextTransformKind::CleanUrlTracking)
            {
                if cleaned != current_text.as_ref() {
                    text_lower_cache = None;
                    out.cleaned_content = Some(cleaned.clone());
                    current_text = std::borrow::Cow::Owned(cleaned);
                }
            }
        }
        if !rule.action_tag.trim().is_empty() {
            out.auto_tag = Some(rule.action_tag.trim().to_string());
        }
        if rule.action_pin {
            out.should_pin = true;
        }
        if rule.action_burn_mins > 0 && !out.should_pin {
            let mins = rule.action_burn_mins.clamp(1, 1440);
            if out.burn_after_mins == 0 || mins < out.burn_after_mins {
                out.burn_after_mins = mins;
            }
        }
        if !rule.name.trim().is_empty() {
            out.matched_rule_names.push(rule.name.trim().to_string());
        }
    }

    // 5. Built-in: sensitive burn-after-reading (never burns items explicitly marked to pin!)
    if settings.sensitive_burn_after_mins > 0 && !out.should_pin {
        let sens_scan = utf8_prefix_bounded(&current_text, AUTO_RULE_MATCH_SCAN_BYTES);
        let sens =
            contains_sensitive_data(sens_scan) || looks_like_otp_verification_code(sens_scan);
        if sens {
            let mins = settings.sensitive_burn_after_mins.clamp(1, 1440);
            if out.burn_after_mins == 0 || mins < out.burn_after_mins {
                out.burn_after_mins = mins;
            }
            out.matched_rule_names.push("SensitiveBurn".to_string());
        }
    }

    if out.should_pin {
        out.burn_after_mins = 0;
    }

    out
}
