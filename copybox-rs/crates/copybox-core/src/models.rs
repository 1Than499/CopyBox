use std::collections::BTreeMap;

use chrono::{DateTime, Local, NaiveDateTime, TimeZone};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const RICH_FMT_HTML: u32 = 1 << 0;
pub const RICH_FMT_RTF: u32 = 1 << 1;
pub const RICH_FORMAT_NAME_HTML: &str = "HTML Format";
pub const RICH_FORMAT_NAME_RTF: &str = "Rich Text Format";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RichOutputMode {
    /// Paste with original rich formats (CF_UNICODETEXT + HTML Format + Rich Text Format).
    Rich,
    /// Strip formatting and paste pure CF_UNICODETEXT only.
    Plain,
}

impl RichOutputMode {
    pub fn from_str_lossy(raw: &str) -> Self {
        let t = raw.trim();
        if t.eq_ignore_ascii_case("Plain") || t.eq_ignore_ascii_case("Text") {
            Self::Plain
        } else {
            Self::Rich
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Rich => "Rich",
            Self::Plain => "Plain",
        }
    }
}

/// Raw clipboard bytes for a single captured rich format (`HTML Format` or `Rich Text Format`).
/// Only kept transiently during capture or on-demand paste — NEVER stored in UI list memory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RichFormatPayload {
    pub format_name: String,
    pub raw_bytes: Vec<u8>,
}

impl RichFormatPayload {
    pub fn mask_bit(&self) -> u32 {
        if self.format_name.eq_ignore_ascii_case(RICH_FORMAT_NAME_HTML) {
            RICH_FMT_HTML
        } else if self.format_name.eq_ignore_ascii_case(RICH_FORMAT_NAME_RTF) {
            RICH_FMT_RTF
        } else {
            0
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileOutputMode {
    File,
    Path,
    Both,
    Sequential,
}

impl FileOutputMode {
    pub fn from_str_lossy(raw: &str) -> Self {
        let t = raw.trim();
        if t.eq_ignore_ascii_case("Path") {
            Self::Path
        } else if t.eq_ignore_ascii_case("Both") {
            Self::Both
        } else if t.eq_ignore_ascii_case("Sequential")
            || t.eq_ignore_ascii_case("Seq")
            || t.eq_ignore_ascii_case("DoublePaste")
        {
            Self::Sequential
        } else {
            Self::File
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::File => "File",
            Self::Path => "Path",
            Self::Both => "Both",
            Self::Sequential => "Sequential",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UiScaleMode {
    /// Both UI/layout chrome and text scale together inside the stationary outer window.
    UiAndText,
    /// Only UI/layout chrome scales; physical text size stays fixed at 100% via reciprocal font scaling.
    UiOnly,
    /// Only text size changes; UI controls and layout stay fixed at 100%.
    TextOnly,
}

impl UiScaleMode {
    pub fn from_str_lossy(raw: &str) -> Option<Self> {
        let t = raw.trim();
        if t.eq_ignore_ascii_case("UiOnly")
            || t.eq_ignore_ascii_case("LayoutOnly")
            || t.eq_ignore_ascii_case("UiLayoutOnly")
        {
            Some(Self::UiOnly)
        } else if t.eq_ignore_ascii_case("TextOnly") {
            Some(Self::TextOnly)
        } else if t.eq_ignore_ascii_case("UiAndText") || t.eq_ignore_ascii_case("Linked") {
            Some(Self::UiAndText)
        } else {
            None
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::UiAndText => "UiAndText",
            Self::UiOnly => "UiOnly",
            Self::TextOnly => "TextOnly",
        }
    }

    pub const fn scales_ui(self) -> bool {
        matches!(self, Self::UiAndText | Self::UiOnly)
    }

    pub fn ui_zoom(self, font_size_percent: i32) -> f32 {
        match self {
            Self::UiAndText | Self::UiOnly => (font_size_percent.clamp(85, 140) as f32) / 100.0,
            Self::TextOnly => 1.0,
        }
    }

    /// Returns `(content_scale, ui_text_scale)` for DirectWrite text formats so that:
    /// - `UiAndText`: `(1.0, 1.0)` (D2D DPI handles full scaling cleanly without double-scaling)
    /// - `UiOnly`: `(1.0 / zoom, 1.0 / zoom)` (exact reciprocal keeps physical text size at 100%)
    /// - `TextOnly`: `(zoom, damped_harmonic)` (scales text while keeping UI chrome at 100%)
    pub fn gfx_font_scales(self, font_size_percent: i32) -> (f32, f32) {
        let clamped = font_size_percent.clamp(85, 140) as f32;
        match self {
            Self::UiAndText => (1.0, 1.0),
            Self::UiOnly => {
                let inv = 100.0 / clamped;
                (inv, inv)
            }
            Self::TextOnly => {
                let content_scale = clamped / 100.0;
                let ui_scale = (1.0 + (content_scale - 1.0) * 0.60).clamp(0.88, 1.24);
                (content_scale, ui_scale)
            }
        }
    }
}

/// Optional double-tap global quick-wake trigger (Scheme B: VV mode + zero-char modifier double-taps).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DoubleTapWakeMode {
    Off,
    /// ZSClip-style VV quick-paste wake: double-tap `V` rapidly in any input to pop CopyBox;
    /// 2nd `V` is swallowed at hook level and 1st `V` is optionally erased on paste (never on Esc).
    DoubleV,
    /// Zero-character, IME-independent double-tap `Ctrl` toggle.
    DoubleCtrl,
    /// Zero-character, IME-independent double-tap `Alt` toggle (with 0xE8 menu-bar mask).
    DoubleAlt,
}

impl DoubleTapWakeMode {
    pub fn from_str_lossy(raw: &str) -> Self {
        let t = raw.trim();
        if t.eq_ignore_ascii_case("DoubleV") || t.eq_ignore_ascii_case("VV") {
            Self::DoubleV
        } else if t.eq_ignore_ascii_case("DoubleCtrl") || t.eq_ignore_ascii_case("Ctrl") {
            Self::DoubleCtrl
        } else if t.eq_ignore_ascii_case("DoubleAlt") || t.eq_ignore_ascii_case("Alt") {
            Self::DoubleAlt
        } else {
            Self::Off
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::DoubleV => "DoubleV",
            Self::DoubleCtrl => "DoubleCtrl",
            Self::DoubleAlt => "DoubleAlt",
        }
    }

    pub const fn as_u8(self) -> u8 {
        match self {
            Self::Off => 0,
            Self::DoubleV => 1,
            Self::DoubleCtrl => 2,
            Self::DoubleAlt => 3,
        }
    }

    pub const fn from_u8(code: u8) -> Self {
        match code {
            1 => Self::DoubleV,
            2 => Self::DoubleCtrl,
            3 => Self::DoubleAlt,
            _ => Self::Off,
        }
    }

    pub const fn display_badge(self) -> Option<&'static str> {
        match self {
            Self::Off => None,
            Self::DoubleV => Some("V+V"),
            Self::DoubleCtrl => Some("Ctrl×2"),
            Self::DoubleAlt => Some("Alt×2"),
        }
    }

    pub const fn is_enabled(self) -> bool {
        !matches!(self, Self::Off)
    }
}

/// Optional one-handed mouse quick-wake trigger (lightweight & precision-tuned).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MouseWakeMode {
    Off,
    /// Hold middle mouse button stationary (>= hold_ms, <= deadzone px); short clicks & drags replay cleanly.
    MiddleHold,
    /// Double-click middle mouse button rapidly (zero latency on single click).
    MiddleDouble,
    /// Hold mouse side button 1 (Back / XBUTTON1) stationary.
    XButton1Hold,
    /// Hold mouse side button 2 (Forward / XBUTTON2) stationary.
    XButton2Hold,
}

impl MouseWakeMode {
    pub fn from_str_lossy(raw: &str) -> Self {
        let t = raw.trim();
        if t.eq_ignore_ascii_case("MiddleHold") || t.eq_ignore_ascii_case("HoldMiddle") {
            Self::MiddleHold
        } else if t.eq_ignore_ascii_case("MiddleDouble") || t.eq_ignore_ascii_case("DoubleMiddle") {
            Self::MiddleDouble
        } else if t.eq_ignore_ascii_case("XButton1Hold") || t.eq_ignore_ascii_case("X1Hold") {
            Self::XButton1Hold
        } else if t.eq_ignore_ascii_case("XButton2Hold") || t.eq_ignore_ascii_case("X2Hold") {
            Self::XButton2Hold
        } else {
            Self::Off
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::MiddleHold => "MiddleHold",
            Self::MiddleDouble => "MiddleDouble",
            Self::XButton1Hold => "XButton1Hold",
            Self::XButton2Hold => "XButton2Hold",
        }
    }

    pub const fn as_u8(self) -> u8 {
        match self {
            Self::Off => 0,
            Self::MiddleHold => 1,
            Self::MiddleDouble => 2,
            Self::XButton1Hold => 3,
            Self::XButton2Hold => 4,
        }
    }

    pub const fn from_u8(code: u8) -> Self {
        match code {
            1 => Self::MiddleHold,
            2 => Self::MiddleDouble,
            3 => Self::XButton1Hold,
            4 => Self::XButton2Hold,
            _ => Self::Off,
        }
    }

    pub const fn is_enabled(self) -> bool {
        !matches!(self, Self::Off)
    }

    pub const fn is_hold_mode(self) -> bool {
        matches!(self, Self::MiddleHold | Self::XButton1Hold | Self::XButton2Hold)
    }
}

pub const DEFAULT_SEARCH_TOOLBAR_BUTTONS: &[&str] =
    &["density", "multi_select", "external_batch", "scratchpad"];

pub const ALL_SEARCH_TOOLBAR_BUTTONS: &[&str] = &[
    "density",
    "multi_select",
    "external_batch",
    "scratchpad",
    "pause_monitor",
    "rich_mode",
    "auto_mask",
    "source_display",
    "window_mode",
    "hover_preview",
    "dnd_mode",
    "link_search",
    "sound_effects",
    "clear_clipboard",
];

pub const ALL_CUSTOMIZABLE_CATEGORIES: &[&str] =
    &["text", "link", "image", "file", "code", "pinned"];

pub const ALL_RENAMABLE_BUILTIN_CATEGORIES: &[&str] =
    &["all", "text", "link", "image", "file", "code", "pinned"];

pub const CUSTOM_CATEGORY_PREFIX: &str = "custom:";

pub fn default_search_toolbar_buttons() -> Vec<String> {
    DEFAULT_SEARCH_TOOLBAR_BUTTONS
        .iter()
        .map(|s| (*s).to_string())
        .collect()
}

pub const DEFAULT_MINIMAL_RAIL_CATEGORIES: &[&str] = &["image", "file"];

pub fn default_visible_categories() -> Vec<String> {
    ALL_CUSTOMIZABLE_CATEGORIES
        .iter()
        .map(|s| (*s).to_string())
        .collect()
}

pub fn default_minimal_rail_categories() -> Vec<String> {
    DEFAULT_MINIMAL_RAIL_CATEGORIES
        .iter()
        .map(|s| (*s).to_string())
        .collect()
}

/// User-created custom category filter button shown alongside built-in categories
/// (and synced into Minimal Mode's left rail & quick filter menu).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "PascalCase", default)]
pub struct CustomCategoryDef {
    pub id: String,
    pub name: String,
    /// Optional base type constraint: `"all"`, `"text"`, `"link"`, `"image"`, `"file"`, `"code"`, `"pinned"`.
    pub base_type: String,
    /// Optional comma/semicolon-separated keywords (matches if ANY hits content/summary/OCR/source_app).
    pub match_keywords: String,
    /// Optional comma/semicolon-separated source app or process names (matches if ANY hits).
    pub match_apps: String,
    /// Optional exact custom tag name to match.
    pub match_tag: String,
}

impl Default for CustomCategoryDef {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            base_type: "all".to_string(),
            match_keywords: String::new(),
            match_apps: String::new(),
            match_tag: String::new(),
        }
    }
}

fn split_rule_terms(raw: &str) -> Vec<String> {
    raw.split([',', '，', ';', '；', '|'])
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_lowercase())
        .collect()
}

fn contains_case_insensitive_fast(haystack: &str, needle_lower: &str, needle_is_ascii: bool) -> bool {
    if needle_lower.is_empty() {
        return true;
    }
    if haystack.is_empty() {
        return false;
    }
    if needle_is_ascii {
        let hb = haystack.as_bytes();
        let nb = needle_lower.as_bytes();
        if nb.len() > hb.len() {
            return false;
        }
        return hb
            .windows(nb.len())
            .any(|w| w.iter().zip(nb.iter()).all(|(a, b)| a.to_ascii_lowercase() == *b));
    }
    if haystack.contains(needle_lower) {
        return true;
    }
    haystack.to_lowercase().contains(needle_lower)
}

/// Pre-compiled custom category filter so filtering up to 4,000 candidate cards does O(1)
/// rule parsing and zero-allocation short-circuiting for ASCII/CJK needles!
pub struct CompiledCustomCategory {
    base_type: &'static str,
    tag_lower: String,
    kw_terms: Vec<(String, bool)>,
    app_terms: Vec<(String, bool)>,
    smart_name: Option<(String, bool)>,
}

impl CompiledCustomCategory {
    pub fn matches_item(&self, item: &ClipboardItem) -> bool {
        let base_ok = match self.base_type {
            "all" => true,
            "pinned" => item.is_pinned,
            "image" => item.is_image(),
            "file" => item.is_file(),
            "code" => item.is_code(),
            "link" => item.is_link(),
            "text" => item.item_type.eq_ignore_ascii_case("Text") && !item.is_link(),
            _ => true,
        };
        if !base_ok {
            return false;
        }

        if let Some((ref needle, is_ascii)) = self.smart_name {
            if item.custom_tag.trim().to_lowercase() == *needle {
                return true;
            }
            return contains_case_insensitive_fast(&item.source_app, needle, is_ascii)
                || contains_case_insensitive_fast(&item.source_process, needle, is_ascii)
                || contains_case_insensitive_fast(&item.summary, needle, is_ascii)
                || contains_case_insensitive_fast(&item.content, needle, is_ascii)
                || contains_case_insensitive_fast(&item.ocr_text, needle, is_ascii);
        }

        if !self.tag_lower.is_empty() && item.custom_tag.trim().to_lowercase() != self.tag_lower {
            return false;
        }

        if !self.app_terms.is_empty()
            && !self.app_terms.iter().any(|(t, is_ascii)| {
                contains_case_insensitive_fast(&item.source_app, t, *is_ascii)
                    || contains_case_insensitive_fast(&item.source_process, t, *is_ascii)
            })
        {
            return false;
        }

        if !self.kw_terms.is_empty()
            && !self.kw_terms.iter().any(|(t, is_ascii)| {
                contains_case_insensitive_fast(&item.source_app, t, *is_ascii)
                    || contains_case_insensitive_fast(&item.summary, t, *is_ascii)
                    || contains_case_insensitive_fast(&item.content, t, *is_ascii)
                    || contains_case_insensitive_fast(&item.ocr_text, t, *is_ascii)
            })
        {
            return false;
        }

        true
    }
}

impl CustomCategoryDef {
    pub fn category_key(&self) -> String {
        format!("{CUSTOM_CATEGORY_PREFIX}{}", self.id)
    }

    pub fn normalized_base_type(&self) -> &'static str {
        let t = self.base_type.trim();
        if t.eq_ignore_ascii_case("text") {
            "text"
        } else if t.eq_ignore_ascii_case("link") {
            "link"
        } else if t.eq_ignore_ascii_case("image") {
            "image"
        } else if t.eq_ignore_ascii_case("file") {
            "file"
        } else if t.eq_ignore_ascii_case("code") {
            "code"
        } else if t.eq_ignore_ascii_case("pinned") {
            "pinned"
        } else {
            "all"
        }
    }

    /// Concise 1-grapheme / 2-ASCII-char badge glyph used on Minimal Mode's slim 40px left icon rail.
    /// Keeps emoji variation selectors (`\u{FE0F}`) and ZWJ sequences intact!
    pub fn rail_glyph(&self) -> String {
        let trimmed = self.name.trim();
        let mut chars = trimmed.chars().peekable();
        let Some(first) = chars.next() else {
            return "#".to_string();
        };
        if first.is_ascii_alphanumeric() {
            let mut out = first.to_ascii_uppercase().to_string();
            if let Some(&second) = chars.peek() {
                if second.is_ascii_alphanumeric() {
                    out.push(second.to_ascii_lowercase());
                }
            }
            out
        } else {
            let mut out = first.to_string();
            while let Some(&next) = chars.peek() {
                if next == '\u{FE0F}' || next == '\u{FE0E}' || ('\u{1F3FB}'..='\u{1F3FF}').contains(&next) {
                    out.push(next);
                    chars.next();
                } else if next == '\u{200D}' {
                    out.push(next);
                    chars.next();
                    if let Some(joined) = chars.next() {
                        out.push(joined);
                    }
                } else {
                    break;
                }
            }
            out
        }
    }

    /// Compiles this custom category definition once for fast O(1)-alloc filtering over large lists.
    pub fn compile(&self) -> CompiledCustomCategory {
        let base_type = self.normalized_base_type();
        let tag_lower = self.match_tag.trim().to_lowercase();
        let kw_terms: Vec<(String, bool)> = split_rule_terms(&self.match_keywords)
            .into_iter()
            .map(|t| {
                let is_ascii = t.is_ascii();
                (t, is_ascii)
            })
            .collect();
        let app_terms: Vec<(String, bool)> = split_rule_terms(&self.match_apps)
            .into_iter()
            .map(|t| {
                let is_ascii = t.is_ascii();
                (t, is_ascii)
            })
            .collect();
        let smart_name = if base_type == "all"
            && tag_lower.is_empty()
            && kw_terms.is_empty()
            && app_terms.is_empty()
        {
            let needle = self.name.trim().to_lowercase();
            if needle.is_empty() {
                None
            } else {
                let is_ascii = needle.is_ascii();
                Some((needle, is_ascii))
            }
        } else {
            None
        };
        CompiledCustomCategory {
            base_type,
            tag_lower,
            kw_terms,
            app_terms,
            smart_name,
        }
    }

    /// Evaluates whether a clipboard item satisfies this custom category button's filter criteria.
    pub fn matches_item(&self, item: &ClipboardItem) -> bool {
        self.compile().matches_item(item)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct AppSettings {
    pub follow_app_directory: bool,
    pub storage_directory: String,

    pub hotkey_modifiers: String,
    pub hotkey_key: String,
    pub hotkey_bindings: BTreeMap<String, String>,
    pub takeover_win_v: bool,
    pub double_tap_wake_mode: String,
    pub double_tap_interval_ms: i32,
    pub vv_auto_erase_char: bool,
    pub mouse_wake_mode: String,
    pub mouse_wake_hold_ms: i32,

    pub window_mode: String,
    pub centered_show_in_taskbar: bool,
    pub cursor_panel_style: String,
    pub cursor_anchor: String,
    pub cursor_custom_x: Option<i32>,
    pub cursor_custom_y: Option<i32>,
    pub prefer_text_caret: bool,
    pub auto_focus_search_on_open: bool,
    pub reset_view_on_show: bool,
    pub enable_window_animations: bool,
    pub sidebar_width_dip: i32,
    pub sidebar_top_height_dip: i32,
    pub centered_width_dip: i32,
    pub centered_height_dip: i32,
    pub cursor_compact_width_dip: i32,
    pub cursor_compact_height_dip: i32,
    pub cursor_wide_width_dip: i32,
    pub cursor_wide_height_dip: i32,
    pub close_action: String,
    pub show_tray_icon: bool,
    pub tray_icon_mode: String,
    pub single_click_paste: bool,
    pub double_click_action: String,
    pub hide_on_deactivate: bool,

    pub theme_mode: String,
    pub custom_background_image_path: String,
    pub background_overlay_opacity: f64,
    pub window_opacity: f64,
    pub font_size_percent: i32,
    pub ui_scale_with_font: bool,
    pub ui_scale_mode: String,
    pub resize_scales_ui: bool,
    pub custom_font_family: String,
    pub fallback_font_family: String,

    pub language: String,

    pub ignore_password_managers: bool,
    pub custom_privacy_blacklist: String,
    pub deduplicate_on_copy: bool,
    pub auto_convert_image_to_web_p: bool,
    pub max_history_count: i32,
    pub start_with_windows: bool,
    pub portable_mode: bool,

    pub enable_fullscreen_dnd: bool,
    pub is_manual_dnd_mode: bool,
    pub dock_edge: String,
    pub sidebar_edge_delay_ms: i32,
    pub sidebar_hide_delay_ms: i32,
    pub sidebar_height_percent: i32,
    pub sidebar_vertical_align: String,
    pub monitor_strategy: String,
    pub auto_mask_sensitive_data: bool,
    pub enable_hover_preview: bool,
    pub minimal_ui_mode: bool,
    pub minimal_show_source_icon: bool,
    pub card_source_display_mode: String,
    pub compact_list_mode: bool,
    pub card_density: String,
    pub show_actions_module: bool,
    pub enable_legacy_system_actions: bool,
    pub hide_pinned_in_clipboard_list: bool,
    pub enable_text_expander: bool,
    pub text_expander_prefix: String,
    pub auto_clean_url_tracking: bool,
    pub auto_merge_pdf_lines: bool,
    pub auto_tag_by_source_app: bool,
    pub sensitive_burn_after_mins: i32,
    pub custom_auto_rules: Vec<crate::auto_rules::AutoRuleItem>,
    pub default_file_output_mode: String,
    pub detect_text_file_paths: bool,
    pub preserve_rich_text: bool,
    pub default_rich_output_mode: String,
    pub rich_text_max_item_mb: i32,
    pub rich_text_max_items: i32,
    pub multi_copy_separator: String,
    pub external_batch_mode: String,
    pub queue_paste_reverse: bool,
    pub queue_loop_mode: bool,
    pub queue_trim_trailing_newline: bool,
    pub queue_batch_paste_separator: String,
    pub queue_batch_speed: String,
    pub queue_single_auto_advance: String,
    pub queue_plain_text_only: bool,
    pub enable_queue_hud: bool,
    pub queue_hud_persistent: bool,
    pub queue_persist_in_loop: bool,
    pub persisted_queue_ids: Vec<i64>,

    pub backdrop_material: String,
    pub enable_sound_effects: bool,
    pub copy_capture_sound: bool,
    pub auto_check_updates: bool,
    pub ignored_update_version: String,
    pub scratchpad_content: String,
    pub lan_fixed_token: String,

    pub search_toolbar_buttons: Vec<String>,
    pub visible_categories: Vec<String>,
    pub minimal_rail_categories: Vec<String>,
    pub category_custom_labels: BTreeMap<String, String>,
    pub custom_categories: Vec<CustomCategoryDef>,
    pub link_clipboard_and_snippets_search: bool,
    pub move_to_top_after_paste: bool,
    pub webdav_enabled: bool,
    pub webdav_url: String,
    pub webdav_username: String,
    pub webdav_password_protected: String,
    pub webdav_e2e_password_protected: String,
    pub webdav_sync_snippets: bool,
    pub webdav_sync_tags: bool,
    pub webdav_sync_settings: bool,
    pub webdav_sync_pinned_items: bool,
    pub webdav_sync_all_history: bool,
    pub webdav_sync_images: bool,
    pub webdav_sync_tag_filter: String,
    pub webdav_auto_sync_on_startup: bool,
    pub webdav_last_sync_at: String,

    pub custom_actions: Vec<CustomActionItem>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            follow_app_directory: true,
            storage_directory: String::new(),
            hotkey_modifiers: "Alt".to_string(),
            hotkey_key: "V".to_string(),
            hotkey_bindings: BTreeMap::new(),
            takeover_win_v: false,
            double_tap_wake_mode: "Off".to_string(),
            double_tap_interval_ms: 300,
            vv_auto_erase_char: true,
            mouse_wake_mode: "Off".to_string(),
            mouse_wake_hold_ms: 350,
            window_mode: "Sidebar".to_string(),
            centered_show_in_taskbar: true,
            cursor_panel_style: "Compact".to_string(),
            cursor_anchor: "NearCursor".to_string(),
            cursor_custom_x: None,
            cursor_custom_y: None,
            prefer_text_caret: true,
            auto_focus_search_on_open: false,
            reset_view_on_show: false,
            enable_window_animations: true,
            sidebar_width_dip: 360,
            sidebar_top_height_dip: 320,
            centered_width_dip: 860,
            centered_height_dip: 580,
            cursor_compact_width_dip: 360,
            cursor_compact_height_dip: 560,
            cursor_wide_width_dip: 780,
            cursor_wide_height_dip: 500,
            close_action: "MinimizeToTray".to_string(),
            show_tray_icon: true,
            tray_icon_mode: String::new(),
            single_click_paste: true,
            double_click_action: "CopyOnly".to_string(),
            hide_on_deactivate: false,
            theme_mode: "Dark".to_string(),
            custom_background_image_path: String::new(),
            background_overlay_opacity: 0.75,
            window_opacity: 0.92,
            font_size_percent: 100,
            ui_scale_with_font: true,
            ui_scale_mode: String::new(),
            resize_scales_ui: false,
            custom_font_family: String::new(),
            fallback_font_family: String::new(),
            language: "zh-CN".to_string(),
            ignore_password_managers: true,
            custom_privacy_blacklist: String::new(),
            deduplicate_on_copy: true,
            auto_convert_image_to_web_p: false,
            max_history_count: 1000,
            start_with_windows: false,
            portable_mode: true,
            enable_fullscreen_dnd: true,
            is_manual_dnd_mode: false,
            dock_edge: "Right".to_string(),
            sidebar_edge_delay_ms: 100,
            sidebar_hide_delay_ms: 150,
            sidebar_height_percent: 100,
            sidebar_vertical_align: "Center".to_string(),
            monitor_strategy: "FollowCursor".to_string(),
            auto_mask_sensitive_data: true,
            enable_hover_preview: true,
            minimal_ui_mode: false,
            minimal_show_source_icon: true,
            card_source_display_mode: "Text".to_string(),
            compact_list_mode: false,
            card_density: "Comfortable".to_string(),
            show_actions_module: false,
            enable_legacy_system_actions: false,
            hide_pinned_in_clipboard_list: false,
            enable_text_expander: false,
            text_expander_prefix: ";;".to_string(),
            auto_clean_url_tracking: false,
            auto_merge_pdf_lines: false,
            auto_tag_by_source_app: false,
            sensitive_burn_after_mins: 0,
            custom_auto_rules: Vec::new(),
            default_file_output_mode: "File".to_string(),
            detect_text_file_paths: true,
            preserve_rich_text: true,
            default_rich_output_mode: "Rich".to_string(),
            rich_text_max_item_mb: 4,
            rich_text_max_items: 500,
            multi_copy_separator: "\n".to_string(),
            external_batch_mode: "Queue".to_string(),
            queue_paste_reverse: false,
            queue_loop_mode: false,
            queue_trim_trailing_newline: true,
            queue_batch_paste_separator: "Tab".to_string(),
            queue_batch_speed: "Balanced".to_string(),
            queue_single_auto_advance: "None".to_string(),
            queue_plain_text_only: false,
            enable_queue_hud: true,
            queue_hud_persistent: false,
            queue_persist_in_loop: false,
            persisted_queue_ids: Vec::new(),
            backdrop_material: "Default".to_string(),
            enable_sound_effects: false,
            copy_capture_sound: true,
            auto_check_updates: true,
            ignored_update_version: String::new(),
            scratchpad_content: String::new(),
            lan_fixed_token: String::new(),
            search_toolbar_buttons: default_search_toolbar_buttons(),
            visible_categories: default_visible_categories(),
            minimal_rail_categories: default_minimal_rail_categories(),
            category_custom_labels: BTreeMap::new(),
            custom_categories: Vec::new(),
            link_clipboard_and_snippets_search: true,
            move_to_top_after_paste: false,
            webdav_enabled: false,
            webdav_url: String::new(),
            webdav_username: String::new(),
            webdav_password_protected: String::new(),
            webdav_e2e_password_protected: String::new(),
            webdav_sync_snippets: true,
            webdav_sync_tags: true,
            webdav_sync_settings: true,
            webdav_sync_pinned_items: true,
            webdav_sync_all_history: true,
            webdav_sync_images: true,
            webdav_sync_tag_filter: String::new(),
            webdav_auto_sync_on_startup: false,
            webdav_last_sync_at: String::new(),
            custom_actions: vec![
                CustomActionItem {
                    id: "screenclip".to_string(),
                    name: "屏幕截图".to_string(),
                    icon: "✂️".to_string(),
                    command_or_path: "ms-screenclip:".to_string(),
                    activate_existing_instance: true,
                    hotkey: String::new(),
                },
                CustomActionItem {
                    id: "calc".to_string(),
                    name: "计算器".to_string(),
                    icon: String::new(),
                    command_or_path: "calc".to_string(),
                    activate_existing_instance: true,
                    hotkey: String::new(),
                },
                CustomActionItem {
                    id: "taskmgr".to_string(),
                    name: "任务管理".to_string(),
                    icon: String::new(),
                    command_or_path: "taskmgr".to_string(),
                    activate_existing_instance: true,
                    hotkey: String::new(),
                },
            ],
        }
    }
}

impl AppSettings {
    pub fn effective_default_file_output_mode(&self) -> FileOutputMode {
        FileOutputMode::from_str_lossy(&self.default_file_output_mode)
    }

    pub fn effective_default_rich_output_mode(&self) -> RichOutputMode {
        RichOutputMode::from_str_lossy(&self.default_rich_output_mode)
    }

    pub fn effective_rich_text_max_bytes(&self) -> usize {
        (self.rich_text_max_item_mb.clamp(1, 16) as usize) * 1024 * 1024
    }

    pub fn effective_rich_text_max_items(&self) -> i32 {
        if self.rich_text_max_items <= 0 {
            0
        } else {
            self.rich_text_max_items.clamp(50, 10_000)
        }
    }

    pub fn external_batch_auto_queue(&self) -> bool {
        !self.external_batch_mode.eq_ignore_ascii_case("Merge")
    }

    pub fn queue_batch_uses_enter(&self) -> bool {
        self.queue_batch_paste_separator.eq_ignore_ascii_case("Enter")
    }

    pub fn queue_batch_step_delay_ms(&self) -> u64 {
        if self.queue_batch_speed.eq_ignore_ascii_case("Fast") {
            80
        } else if self.queue_batch_speed.eq_ignore_ascii_case("Compat") {
            350
        } else {
            180
        }
    }

    pub fn queue_single_auto_advance_mode(&self) -> &'static str {
        if self.queue_single_auto_advance.eq_ignore_ascii_case("Tab") {
            "Tab"
        } else if self.queue_single_auto_advance.eq_ignore_ascii_case("Enter") {
            "Enter"
        } else {
            "None"
        }
    }

    pub fn is_sidebar_mode(&self) -> bool {
        self.window_mode.eq_ignore_ascii_case("Sidebar")
    }

    pub fn is_sidebar_top_dock(&self) -> bool {
        self.is_sidebar_mode() && self.dock_edge.eq_ignore_ascii_case("Top")
    }

    pub fn is_centered_mode(&self) -> bool {
        self.window_mode.eq_ignore_ascii_case("Centered")
    }

    pub fn is_cursor_mode(&self) -> bool {
        self.window_mode.eq_ignore_ascii_case("Cursor")
    }

    pub fn is_cursor_custom_anchor(&self) -> bool {
        self.cursor_anchor.eq_ignore_ascii_case("CustomPosition")
            || self.cursor_anchor.eq_ignore_ascii_case("Custom")
    }

    pub fn cursor_custom_pos(&self) -> Option<(i32, i32)> {
        match (self.cursor_custom_x, self.cursor_custom_y) {
            (Some(x), Some(y)) => Some((x, y)),
            _ => None,
        }
    }

    pub fn cursor_uses_wide(&self) -> bool {
        self.cursor_panel_style.eq_ignore_ascii_case("Wide")
    }

    pub fn effective_double_tap_wake_mode(&self) -> DoubleTapWakeMode {
        DoubleTapWakeMode::from_str_lossy(&self.double_tap_wake_mode)
    }

    pub fn effective_double_tap_interval_ms(&self) -> u32 {
        self.double_tap_interval_ms.clamp(150, 550) as u32
    }

    pub fn effective_mouse_wake_mode(&self) -> MouseWakeMode {
        MouseWakeMode::from_str_lossy(&self.mouse_wake_mode)
    }

    pub fn effective_mouse_wake_hold_ms(&self) -> u32 {
        self.mouse_wake_hold_ms.clamp(200, 700) as u32
    }

    pub fn effective_scale_mode(&self) -> UiScaleMode {
        UiScaleMode::from_str_lossy(&self.ui_scale_mode).unwrap_or(if self.ui_scale_with_font {
            UiScaleMode::UiAndText
        } else {
            UiScaleMode::TextOnly
        })
    }

    pub fn set_scale_mode(&mut self, mode: UiScaleMode) {
        self.ui_scale_mode = mode.as_str().to_string();
        self.ui_scale_with_font = mode.scales_ui();
    }

    pub fn effective_ui_zoom(&self) -> f32 {
        self.effective_scale_mode().ui_zoom(self.font_size_percent)
    }

    pub fn effective_gfx_font_scales(&self) -> (f32, f32) {
        self.effective_scale_mode()
            .gfx_font_scales(self.font_size_percent)
    }

    pub fn effective_gfx_font_percent(&self) -> i32 {
        match self.effective_scale_mode() {
            UiScaleMode::UiAndText => 100,
            UiScaleMode::TextOnly => self.font_size_percent.clamp(85, 140),
            UiScaleMode::UiOnly => {
                (10_000.0 / (self.font_size_percent.clamp(85, 140) as f32)).round() as i32
            }
        }
    }

    /// Returns the trimmed custom primary UI font family when explicitly configured.
    pub fn effective_custom_font_family(&self) -> Option<&str> {
        let trimmed = self.custom_font_family.trim();
        (!trimmed.is_empty()).then_some(trimmed)
    }

    /// Returns the trimmed custom fallback UI font family when explicitly configured.
    pub fn effective_fallback_font_family(&self) -> Option<&str> {
        let trimmed = self.fallback_font_family.trim();
        (!trimmed.is_empty()).then_some(trimmed)
    }

    pub fn sanitize_font_family(raw: &str) -> String {
        let cleaned: String = raw.chars().filter(|c| !c.is_control()).collect();
        let trimmed = cleaned.trim();
        if trimmed.chars().count() <= 120 {
            trimmed.to_string()
        } else {
            trimmed.chars().take(120).collect::<String>().trim().to_string()
        }
    }

    pub fn uses_minimal_layout(&self) -> bool {
        self.minimal_ui_mode
    }

    pub fn uses_compact_layout(&self) -> bool {
        self.minimal_ui_mode
            || (self.is_sidebar_mode() && !self.is_sidebar_top_dock())
            || (self.is_cursor_mode() && !self.cursor_uses_wide())
    }

    pub fn uses_wide_layout(&self) -> bool {
        !self.uses_compact_layout()
    }

    pub fn effective_sidebar_edge_delay_ms(&self) -> u32 {
        self.sidebar_edge_delay_ms.clamp(0, 2000) as u32
    }

    pub fn effective_sidebar_hide_delay_ms(&self) -> u32 {
        self.sidebar_hide_delay_ms.clamp(0, 2000) as u32
    }

    /// Returns the normalized 3-tier card display density: `"Comfortable"`, `"Compact"`, or `"SingleLine"`.
    /// Preserves 100% compatibility with legacy `compact_list_mode: true` configs and tests.
    pub fn effective_card_density(&self) -> &'static str {
        if self.compact_list_mode || self.card_density.eq_ignore_ascii_case("SingleLine") {
            "SingleLine"
        } else if self.card_density.eq_ignore_ascii_case("Compact") {
            "Compact"
        } else {
            "Comfortable"
        }
    }

    pub fn card_density_code(&self) -> u8 {
        match self.effective_card_density() {
            "Compact" => 1,
            "SingleLine" => 2,
            _ => 0,
        }
    }

    pub fn is_single_line_mode(&self) -> bool {
        self.effective_card_density() == "SingleLine"
    }

    pub fn is_compact_card_density(&self) -> bool {
        self.effective_card_density() == "Compact"
    }

    pub fn set_card_density(&mut self, density: &str) {
        let norm = if density.eq_ignore_ascii_case("SingleLine") {
            "SingleLine"
        } else if density.eq_ignore_ascii_case("Compact") {
            "Compact"
        } else {
            "Comfortable"
        };
        self.card_density = norm.to_string();
        self.compact_list_mode = norm == "SingleLine";
    }

    /// Cycles through the 3 card density tiers: Comfortable -> Compact -> SingleLine -> Comfortable.
    pub fn next_card_density(&self) -> &'static str {
        match self.effective_card_density() {
            "Comfortable" => "Compact",
            "Compact" => "SingleLine",
            _ => "Comfortable",
        }
    }

    /// Returns the normalized source-app display mode for regular (Sidebar / Centered / Cursor)
    /// cards: `"Text"` (bottom metadata text, default) or `"Icon"` (right-side app icon).
    pub fn effective_card_source_display_mode(&self) -> &'static str {
        if self.card_source_display_mode.trim().eq_ignore_ascii_case("Icon") {
            "Icon"
        } else {
            "Text"
        }
    }

    pub fn is_card_source_icon_mode(&self) -> bool {
        self.effective_card_source_display_mode() == "Icon"
    }

    pub fn set_card_source_display_mode(&mut self, mode: &str) {
        self.card_source_display_mode = if mode.trim().eq_ignore_ascii_case("Icon") {
            "Icon".to_string()
        } else {
            "Text".to_string()
        };
    }

    /// Returns the normalized system tray icon policy (#25 + #38):
    /// - `"Always"`: always keep the tray icon visible (default)
    /// - `"HideWhenForeground"`: hide tray icon while CopyBox is in active foreground/topmost use,
    ///   and automatically show it when hidden, minimized, unfocused, or occluded
    /// - `"Hide"`: always hide the tray icon (with automatic anti-lockout fallback)
    pub fn effective_tray_icon_mode(&self) -> &'static str {
        let trimmed = self.tray_icon_mode.trim();
        if trimmed.eq_ignore_ascii_case("HideWhenForeground")
            || trimmed.eq_ignore_ascii_case("BackgroundOnly")
            || trimmed.eq_ignore_ascii_case("Auto")
        {
            if self.show_tray_icon {
                return "HideWhenForeground";
            }
            return "Hide";
        }
        if trimmed.eq_ignore_ascii_case("Hide") || trimmed.eq_ignore_ascii_case("Never") {
            return "Hide";
        }
        if trimmed.eq_ignore_ascii_case("Always") {
            return if self.show_tray_icon { "Always" } else { "Hide" };
        }
        if self.show_tray_icon {
            "Always"
        } else {
            "Hide"
        }
    }

    pub fn set_tray_icon_mode(&mut self, mode: &str) {
        let trimmed = mode.trim();
        let norm = if trimmed.eq_ignore_ascii_case("HideWhenForeground")
            || trimmed.eq_ignore_ascii_case("BackgroundOnly")
            || trimmed.eq_ignore_ascii_case("Auto")
        {
            "HideWhenForeground"
        } else if trimmed.eq_ignore_ascii_case("Hide") || trimmed.eq_ignore_ascii_case("Never") {
            "Hide"
        } else {
            "Always"
        };
        self.tray_icon_mode = norm.to_string();
        self.show_tray_icon = norm != "Hide";
    }

    pub fn reset_window_sizes(&mut self) {
        self.sidebar_width_dip = 360;
        self.sidebar_top_height_dip = 320;
        self.centered_width_dip = 860;
        self.centered_height_dip = 580;
        self.cursor_compact_width_dip = 360;
        self.cursor_compact_height_dip = 560;
        self.cursor_wide_width_dip = 780;
        self.cursor_wide_height_dip = 500;
    }

    pub fn has_search_toolbar_button(&self, id: &str) -> bool {
        self.search_toolbar_buttons.iter().any(|s| s == id)
    }

    pub fn toggle_search_toolbar_button(&mut self, id: &str) {
        if !ALL_SEARCH_TOOLBAR_BUTTONS.contains(&id) {
            return;
        }
        if let Some(pos) = self.search_toolbar_buttons.iter().position(|s| s == id) {
            self.search_toolbar_buttons.remove(pos);
        } else {
            self.search_toolbar_buttons.push(id.to_string());
        }
    }

    pub fn move_search_toolbar_button(&mut self, id: &str, delta: isize) -> bool {
        let Some(pos) = self.search_toolbar_buttons.iter().position(|s| s == id) else {
            return false;
        };
        let target = pos as isize + delta;
        if target < 0 || target as usize >= self.search_toolbar_buttons.len() {
            return false;
        }
        self.search_toolbar_buttons.swap(pos, target as usize);
        true
    }

    pub fn reset_search_toolbar_buttons(&mut self) {
        self.search_toolbar_buttons = default_search_toolbar_buttons();
    }

    pub fn is_category_visible(&self, id: &str) -> bool {
        id == "all" || self.visible_categories.iter().any(|s| s == id)
    }

    pub fn is_valid_category_id(&self, id: &str) -> bool {
        if ALL_CUSTOMIZABLE_CATEGORIES.contains(&id) {
            return true;
        }
        if let Some(cid) = id.strip_prefix(CUSTOM_CATEGORY_PREFIX) {
            return self.custom_categories.iter().any(|c| c.id == cid);
        }
        false
    }

    pub fn toggle_visible_category(&mut self, id: &str) {
        if !self.is_valid_category_id(id) {
            return;
        }
        if let Some(pos) = self.visible_categories.iter().position(|s| s == id) {
            self.visible_categories.remove(pos);
        } else {
            self.visible_categories.push(id.to_string());
        }
    }

    pub fn move_visible_category(&mut self, id: &str, delta: isize) -> bool {
        let Some(pos) = self.visible_categories.iter().position(|s| s == id) else {
            return false;
        };
        let target = pos as isize + delta;
        if target < 0 || target as usize >= self.visible_categories.len() {
            return false;
        }
        self.visible_categories.swap(pos, target as usize);
        true
    }

    pub fn reset_visible_categories(&mut self) {
        self.visible_categories = default_visible_categories();
        self.minimal_rail_categories = default_minimal_rail_categories();
        self.category_custom_labels.clear();
        for cc in &self.custom_categories {
            let key = cc.category_key();
            if !self.visible_categories.contains(&key) {
                self.visible_categories.push(key);
            }
        }
    }

    pub fn is_minimal_rail_category(&self, id: &str) -> bool {
        self.minimal_rail_categories.iter().any(|s| s == id)
    }

    pub fn toggle_minimal_rail_category(&mut self, id: &str) {
        if !self.is_valid_category_id(id) {
            return;
        }
        if let Some(pos) = self.minimal_rail_categories.iter().position(|s| s == id) {
            self.minimal_rail_categories.remove(pos);
        } else {
            self.minimal_rail_categories.push(id.to_string());
        }
    }

    /// Returns valid categories pinned to Minimal Mode's left icon rail, following the user's
    /// `visible_categories` order first so reordering categories naturally reorders the rail too.
    pub fn effective_minimal_rail_categories(&self) -> Vec<String> {
        let mut out = Vec::with_capacity(self.minimal_rail_categories.len());
        for cat in &self.visible_categories {
            if self.minimal_rail_categories.iter().any(|m| m == cat)
                && self.is_valid_category_id(cat)
                && !out.iter().any(|x: &String| x == cat)
            {
                out.push(cat.clone());
            }
        }
        for cat in &self.minimal_rail_categories {
            if self.is_valid_category_id(cat) && !out.iter().any(|x: &String| x == cat) {
                out.push(cat.clone());
            }
        }
        out
    }

    pub fn set_builtin_category_label(&mut self, id: &str, custom_name: &str) {
        if !ALL_RENAMABLE_BUILTIN_CATEGORIES.contains(&id) {
            return;
        }
        let cleaned: String = custom_name.trim().chars().take(24).collect();
        if cleaned.is_empty() {
            self.category_custom_labels.remove(id);
        } else {
            self.category_custom_labels.insert(id.to_string(), cleaned);
        }
    }

    pub fn find_custom_category(&self, cat_key: &str) -> Option<&CustomCategoryDef> {
        let cid = cat_key.strip_prefix(CUSTOM_CATEGORY_PREFIX)?;
        self.custom_categories.iter().find(|c| c.id == cid)
    }

    pub fn upsert_custom_category(&mut self, mut def: CustomCategoryDef) -> Option<String> {
        let name: String = def.name.trim().chars().take(24).collect();
        if name.is_empty() {
            return None;
        }
        def.name = name;
        def.base_type = def.normalized_base_type().to_string();
        def.match_keywords = def.match_keywords.trim().to_string();
        def.match_apps = def.match_apps.trim().to_string();
        def.match_tag = def.match_tag.trim().to_string();

        def.id = def.id.trim().to_string();
        if def.id.is_empty() {
            let short = &Uuid::new_v4().simple().to_string()[..8];
            def.id = format!("c_{short}");
        }
        let key = def.category_key();
        if let Some(existing) = self.custom_categories.iter_mut().find(|c| c.id == def.id) {
            *existing = def;
        } else {
            self.custom_categories.push(def);
            if !self.visible_categories.contains(&key) {
                self.visible_categories.push(key.clone());
            }
        }
        Some(key)
    }

    pub fn delete_custom_category(&mut self, id: &str) -> bool {
        let cid = id.strip_prefix(CUSTOM_CATEGORY_PREFIX).unwrap_or(id);
        let before = self.custom_categories.len();
        self.custom_categories.retain(|c| c.id != cid);
        let key = format!("{CUSTOM_CATEGORY_PREFIX}{cid}");
        self.visible_categories.retain(|v| v != &key);
        self.minimal_rail_categories.retain(|v| v != &key);
        self.custom_categories.len() != before
    }

    /// Resolves the localized display label for any category ID (built-in with optional user rename,
    /// or a user-created `"custom:<id>"` category button).
    pub fn resolve_category_label(&self, lang: &str, id: &str) -> Option<String> {
        if let Some(cc) = self.find_custom_category(id) {
            return Some(cc.name.clone());
        }
        if let Some(custom) = self.category_custom_labels.get(id) {
            let trimmed = custom.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
        let key = match id {
            "all" => "SidebarFilterAll",
            "text" => "SidebarFilterText",
            "link" => "SidebarFilterLink",
            "image" => "SidebarFilterImage",
            "file" => "SidebarFilterFile",
            "code" => "SidebarFilterCode",
            "pinned" => "SidebarFilterPinned",
            _ => return None,
        };
        Some(crate::i18n::tr(lang, key).to_string())
    }

    /// Clamps numeric/enum/string settings into safe, valid bounds after load or backup import.
    pub fn sanitize(&mut self) {
        self.window_opacity = crate::theme::normalize_window_opacity(self.window_opacity);
        if !self.background_overlay_opacity.is_finite() {
            self.background_overlay_opacity = 0.65;
        }
        self.background_overlay_opacity = self.background_overlay_opacity.clamp(0.0, 1.0);
        self.double_tap_wake_mode = self.effective_double_tap_wake_mode().as_str().to_string();
        self.double_tap_interval_ms = self.double_tap_interval_ms.clamp(150, 550);
        self.mouse_wake_mode = self.effective_mouse_wake_mode().as_str().to_string();
        self.mouse_wake_hold_ms = self.mouse_wake_hold_ms.clamp(200, 700);
        self.font_size_percent = self.font_size_percent.clamp(85, 140);
        self.custom_font_family = Self::sanitize_font_family(&self.custom_font_family);
        self.fallback_font_family = Self::sanitize_font_family(&self.fallback_font_family);
        if !self.ui_scale_mode.trim().is_empty() {
            if let Some(m) = UiScaleMode::from_str_lossy(&self.ui_scale_mode) {
                self.ui_scale_mode = m.as_str().to_string();
                self.ui_scale_with_font = m.scales_ui();
            } else {
                self.ui_scale_mode.clear();
            }
        }
        if self.max_history_count <= 0 {
            self.max_history_count = 0;
        } else {
            self.max_history_count = self.max_history_count.clamp(50, 50_000);
        }
        self.sidebar_height_percent = self.sidebar_height_percent.clamp(45, 100);
        self.sidebar_edge_delay_ms = self.sidebar_edge_delay_ms.clamp(0, 2000);
        self.sidebar_hide_delay_ms = self.sidebar_hide_delay_ms.clamp(0, 2000);
        self.sidebar_width_dip = self.sidebar_width_dip.clamp(300, 560);
        self.sidebar_top_height_dip = self.sidebar_top_height_dip.clamp(220, 640);
        self.centered_width_dip = self.centered_width_dip.clamp(420, 1400);
        self.centered_height_dip = self.centered_height_dip.clamp(380, 1050);
        self.cursor_compact_width_dip = self.cursor_compact_width_dip.clamp(300, 560);
        self.cursor_compact_height_dip = self.cursor_compact_height_dip.clamp(360, 980);
        self.cursor_wide_width_dip = self.cursor_wide_width_dip.clamp(420, 1400);
        self.cursor_wide_height_dip = self.cursor_wide_height_dip.clamp(360, 1050);
        match (self.cursor_custom_x, self.cursor_custom_y) {
            (Some(cx), Some(cy)) => {
                self.cursor_custom_x = Some(cx.clamp(-32768, 32768));
                self.cursor_custom_y = Some(cy.clamp(-32768, 32768));
            }
            _ => {
                self.cursor_custom_x = None;
                self.cursor_custom_y = None;
            }
        }
        self.sensitive_burn_after_mins = self.sensitive_burn_after_mins.clamp(0, 1440);
        self.default_rich_output_mode = self.effective_default_rich_output_mode().as_str().to_string();
        self.rich_text_max_item_mb = self.rich_text_max_item_mb.clamp(1, 16);
        self.rich_text_max_items = self.effective_rich_text_max_items();
        self.lan_fixed_token = crate::lan_sync::validate_lan_fixed_token(&self.lan_fixed_token)
            .ok()
            .flatten()
            .unwrap_or_default();
        let norm_density = self.effective_card_density();
        self.card_density = norm_density.to_string();
        self.compact_list_mode = norm_density == "SingleLine";
        self.card_source_display_mode = self.effective_card_source_display_mode().to_string();
        let norm_tray = self.effective_tray_icon_mode();
        self.tray_icon_mode = norm_tray.to_string();
        self.show_tray_icon = norm_tray != "Hide";
        self.text_expander_prefix = crate::expander::normalize_expander_prefix(&self.text_expander_prefix)
            .unwrap_or_else(|| ";;".to_string());
        self.ignored_update_version = self.ignored_update_version.trim().chars().take(32).collect();
        self.webdav_url = self
            .webdav_url
            .chars()
            .filter(|c| !matches!(c, '\r' | '\n' | '\0'))
            .collect::<String>()
            .trim()
            .chars()
            .take(512)
            .collect();
        self.webdav_username = self
            .webdav_username
            .chars()
            .filter(|c| !matches!(c, '\r' | '\n' | '\0'))
            .collect::<String>()
            .trim()
            .chars()
            .take(128)
            .collect();
        self.webdav_sync_tag_filter = self
            .webdav_sync_tag_filter
            .chars()
            .filter(|c| !matches!(c, '\r' | '\n' | '\0'))
            .collect::<String>()
            .trim()
            .chars()
            .take(64)
            .collect();
        self.webdav_last_sync_at = self.webdav_last_sync_at.trim().chars().take(48).collect();
        for rule in &mut self.custom_auto_rules {
            rule.action_burn_mins = rule.action_burn_mins.clamp(0, 1440);
            if rule.id.trim().is_empty() {
                rule.id = Uuid::new_v4().simple().to_string();
            }
        }
        // Sanitize custom categories & custom built-in labels
        let mut clean_custom_cats: Vec<CustomCategoryDef> =
            Vec::with_capacity(self.custom_categories.len());
        for mut cc in std::mem::take(&mut self.custom_categories) {
            cc.name = cc.name.trim().chars().take(24).collect();
            if cc.name.is_empty() {
                continue;
            }
            cc.id = cc.id.trim().to_string();
            if cc.id.is_empty() {
                let short = &Uuid::new_v4().simple().to_string()[..8];
                cc.id = format!("c_{short}");
            }
            cc.base_type = cc.normalized_base_type().to_string();
            cc.match_keywords = cc.match_keywords.trim().to_string();
            cc.match_apps = cc.match_apps.trim().to_string();
            cc.match_tag = cc.match_tag.trim().to_string();
            if !clean_custom_cats.iter().any(|x| x.id == cc.id) {
                clean_custom_cats.push(cc);
            }
        }
        self.custom_categories = clean_custom_cats;

        let mut clean_labels = BTreeMap::new();
        for (k, v) in std::mem::take(&mut self.category_custom_labels) {
            let kn = k.trim().to_ascii_lowercase();
            if ALL_RENAMABLE_BUILTIN_CATEGORIES.contains(&kn.as_str()) {
                let trimmed: String = v.trim().chars().take(24).collect();
                if !trimmed.is_empty() {
                    clean_labels.insert(kn, trimmed);
                }
            }
        }
        self.category_custom_labels = clean_labels;

        // Sanitize custom search-bar buttons & category pills (filter invalid IDs & dedup preserving order)
        let mut clean_btns = Vec::with_capacity(self.search_toolbar_buttons.len());
        for raw in &self.search_toolbar_buttons {
            let norm = raw.trim().to_ascii_lowercase();
            if let Some(&canon) = ALL_SEARCH_TOOLBAR_BUTTONS.iter().find(|&&c| c == norm) {
                if !clean_btns.iter().any(|x: &String| x == canon) {
                    clean_btns.push(canon.to_string());
                }
            }
        }
        self.search_toolbar_buttons = clean_btns;

        let mut clean_cats = Vec::with_capacity(self.visible_categories.len());
        for raw in &self.visible_categories {
            let trimmed = raw.trim();
            if let Some(cid) = trimmed.strip_prefix(CUSTOM_CATEGORY_PREFIX) {
                if self.custom_categories.iter().any(|c| c.id == cid) {
                    let key = format!("{CUSTOM_CATEGORY_PREFIX}{cid}");
                    if !clean_cats.iter().any(|x: &String| x == &key) {
                        clean_cats.push(key);
                    }
                }
            } else {
                let norm = trimmed.to_ascii_lowercase();
                if let Some(&canon) = ALL_CUSTOMIZABLE_CATEGORIES.iter().find(|&&c| c == norm) {
                    if !clean_cats.iter().any(|x: &String| x == canon) {
                        clean_cats.push(canon.to_string());
                    }
                }
            }
        }
        self.visible_categories = clean_cats;

        let mut clean_min_cats = Vec::with_capacity(self.minimal_rail_categories.len());
        for raw in &self.minimal_rail_categories {
            let trimmed = raw.trim();
            if let Some(cid) = trimmed.strip_prefix(CUSTOM_CATEGORY_PREFIX) {
                if self.custom_categories.iter().any(|c| c.id == cid) {
                    let key = format!("{CUSTOM_CATEGORY_PREFIX}{cid}");
                    if !clean_min_cats.iter().any(|x: &String| x == &key) {
                        clean_min_cats.push(key);
                    }
                }
            } else {
                let norm = trimmed.to_ascii_lowercase();
                if let Some(&canon) = ALL_CUSTOMIZABLE_CATEGORIES.iter().find(|&&c| c == norm) {
                    if !clean_min_cats.iter().any(|x: &String| x == canon) {
                        clean_min_cats.push(canon.to_string());
                    }
                }
            }
        }
        self.minimal_rail_categories = clean_min_cats;
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct CustomActionItem {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub command_or_path: String,
    pub activate_existing_instance: bool,
    pub hotkey: String,
}

impl Default for CustomActionItem {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4().simple().to_string(),
            name: String::new(),
            icon: String::new(),
            command_or_path: String::new(),
            activate_existing_instance: true,
            hotkey: String::new(),
        }
    }
}

/// Maximum number of characters loaded into `ClipboardItem.content` for UI list queries.
/// 4,096 chars cleanly covers card previews (260 chars), hover popups (2,000 chars), code syntax
/// highlighting, sensitive masking, and file path lists while keeping 1,000-card list RAM tiny;
/// full content remains intact in SQLite and is resolved on-demand via `get_item_by_id`.
pub const LIST_PREVIEW_CONTENT_MAX_CHARS: usize = 4_096;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ClipboardItem {
    pub id: i64,
    pub item_type: String,
    pub content: String,
    pub summary: String,
    pub source_app: String,
    pub source_process: String,
    pub created_at: String,
    pub is_pinned: bool,
    pub char_count: i64,
    pub sha256: String,
    pub custom_tag: String,
    pub ocr_text: String,
    #[serde(default)]
    pub expires_at: String,
    #[serde(default)]
    pub rich_format_mask: u32,
    #[serde(default)]
    pub rich_total_bytes: i64,
    #[serde(skip)]
    pub pending_rich_formats: Vec<RichFormatPayload>,
    #[serde(skip)]
    pub full_image_path: String,
    #[serde(skip)]
    pub is_ocr_keyword_matched: bool,
    #[serde(skip)]
    pub content_truncated: bool,
}

impl Default for ClipboardItem {
    fn default() -> Self {
        Self {
            id: 0,
            item_type: "Text".to_string(),
            content: String::new(),
            summary: String::new(),
            source_app: String::new(),
            source_process: String::new(),
            created_at: now_iso_string(),
            is_pinned: false,
            char_count: 0,
            sha256: String::new(),
            custom_tag: String::new(),
            ocr_text: String::new(),
            expires_at: String::new(),
            rich_format_mask: 0,
            rich_total_bytes: 0,
            pending_rich_formats: Vec::new(),
            full_image_path: String::new(),
            is_ocr_keyword_matched: false,
            content_truncated: false,
        }
    }
}

impl ClipboardItem {
    /// Returns a compact burn-after-reading countdown badge (e.g. `"5m"`, `"<1m"`) if this
    /// unpinned item has an active `expires_at` deadline.
    pub fn burn_countdown_badge(&self) -> Option<String> {
        if self.is_pinned || self.expires_at.trim().is_empty() {
            return None;
        }
        let exp = parse_iso_datetime(&self.expires_at)?;
        let rem_secs = (exp - Local::now()).num_seconds();
        if rem_secs <= 0 {
            Some("<1m".to_string())
        } else if rem_secs < 60 {
            Some(format!("{rem_secs}s"))
        } else if rem_secs < 3600 {
            Some(format!("{}m", (rem_secs + 59) / 60))
        } else {
            Some(format!("{}h", (rem_secs + 3599) / 3600))
        }
    }

    pub fn is_image(&self) -> bool {
        self.item_type.eq_ignore_ascii_case("Image")
    }

    pub fn is_code(&self) -> bool {
        self.item_type.eq_ignore_ascii_case("Code")
    }

    pub fn is_file(&self) -> bool {
        self.item_type.eq_ignore_ascii_case("File")
    }

    pub fn has_rich_formats(&self) -> bool {
        !self.is_image() && !self.is_file() && self.rich_format_mask != 0
    }

    pub fn has_rich_html(&self) -> bool {
        (self.rich_format_mask & RICH_FMT_HTML) != 0
    }

    pub fn has_rich_rtf(&self) -> bool {
        (self.rich_format_mask & RICH_FMT_RTF) != 0
    }

    pub fn rich_format_badge(&self) -> Option<&'static str> {
        if !self.has_rich_formats() {
            return None;
        }
        match (self.has_rich_html(), self.has_rich_rtf()) {
            (true, true) => Some("HTML+RTF"),
            (true, false) => Some("HTML"),
            (false, true) => Some("RTF"),
            (false, false) => None,
        }
    }

    /// True if this card is a single-line URL link (either stored with `ItemType = "Link"`
    /// or legacy `ItemType = "Text"` whose body matches `extract_single_line_url`).
    pub fn is_link(&self) -> bool {
        if self.item_type.eq_ignore_ascii_case("Link") {
            return true;
        }
        !self.is_image()
            && !self.is_file()
            && !self.is_code()
            && crate::card_meta::extract_single_line_url(&self.content).is_some()
    }

    pub fn has_custom_tag(&self) -> bool {
        !self.custom_tag.trim().is_empty()
    }

    pub fn has_ocr_text(&self) -> bool {
        self.is_image() && !self.ocr_text.trim().is_empty()
    }

    pub fn parsed_created_at(&self) -> DateTime<Local> {
        parse_iso_datetime(&self.created_at).unwrap_or_else(Local::now)
    }

    /// Returns `Some(title)` when ANY card type (Text, Code, Image, or File) carries a
    /// user-customized name/note distinct from CopyBox's auto-generated summary.
    pub fn custom_title(&self) -> Option<&str> {
        let sum = self.summary.trim();
        if sum.is_empty() {
            return None;
        }
        if self.is_image() {
            if sum.starts_with("[截图/图片]")
                || sum.starts_with("[图片]")
                || sum.starts_with("[Image]")
                || sum == self.content.trim()
            {
                return None;
            }
            return Some(sum);
        }
        if self.is_file() {
            if sum.starts_with("[文件]")
                || sum.starts_with("[文件夹]")
                || sum.starts_with("[文件列表]")
                || sum.starts_with("[File]")
                || sum.starts_with("[Folder]")
                || sum.starts_with("[Files]")
                || sum == self.content.trim()
            {
                return None;
            }
            return Some(sum);
        }
        let stripped = sum
            .strip_prefix("[代码] ")
            .or_else(|| sum.strip_prefix("[Code] "))
            .unwrap_or(sum)
            .trim();
        let core = stripped.trim_end_matches("...").trim();
        if core.is_empty() {
            return None;
        }
        let mut norm = String::with_capacity(core.len() + 32);
        for tok in self.content.split_whitespace() {
            if !norm.is_empty() {
                norm.push(' ');
            }
            norm.push_str(tok);
            if norm.len() >= core.len() {
                break;
            }
        }
        if norm.starts_with(core) {
            return None;
        }
        Some(sum)
    }

    /// Regenerates CopyBox's standard auto-summary for this card (used when clearing a custom name).
    pub fn default_auto_summary(&self) -> String {
        if self.is_image() {
            return "[截图/图片]".to_string();
        }
        if self.is_file() {
            let files: Vec<&str> = self
                .content
                .lines()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect();
            let Some(&first) = files.first() else {
                return "[文件]".to_string();
            };
            let first_path = std::path::Path::new(first);
            let first_name = first_path
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| first.to_string());
            return if files.len() == 1 {
                let is_unc = first.starts_with("\\\\") || first.starts_with("//");
                if !is_unc && first_path.is_dir() {
                    format!("[文件夹] {first_name}")
                } else {
                    format!("[文件] {first_name}")
                }
            } else {
                format!("[文件列表] {first_name} 等 {} 项", files.len())
            };
        }
        let mut s = String::with_capacity(96);
        let mut count = 0usize;
        let mut prev_ws = true;
        let mut truncated = false;
        for ch in self.content.chars() {
            if ch.is_whitespace() {
                if !prev_ws {
                    if count >= 80 {
                        truncated = true;
                        break;
                    }
                    s.push(' ');
                    count += 1;
                    prev_ws = true;
                }
            } else {
                if count >= 80 {
                    truncated = true;
                    break;
                }
                s.push(ch);
                count += 1;
                prev_ws = false;
            }
        }
        let s = s.trim_end();
        let mut s = s.to_string();
        if truncated {
            s.push_str("...");
        }
        if self.is_code() {
            format!("[代码] {s}")
        } else {
            s
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct CustomTagItem {
    pub id: i64,
    pub tag_name: String,
    pub tag_icon: String,
    pub sort_order: i32,
    pub created_at: String,
}

impl Default for CustomTagItem {
    fn default() -> Self {
        Self {
            id: 0,
            tag_name: String::new(),
            tag_icon: "🏷️".to_string(),
            sort_order: 0,
            created_at: now_iso_string(),
        }
    }
}

/// Persistent reusable text / dynamic-macro / image / file / queue-group snippet in the v5.0.0 Snippets library.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct SnippetItem {
    pub id: i64,
    pub snippet_type: String,
    pub title: String,
    pub content: String,
    pub folder: String,
    pub shortcut_alias: String,
    pub is_pinned: bool,
    #[serde(default)]
    pub is_sensitive: bool,
    pub use_count: i64,
    pub sort_order: i64,
    pub created_at: String,
    pub updated_at: String,
    #[serde(skip)]
    pub full_image_path: String,
}

impl Default for SnippetItem {
    fn default() -> Self {
        let now = now_iso_string();
        Self {
            id: 0,
            snippet_type: "Text".to_string(),
            title: String::new(),
            content: String::new(),
            folder: String::new(),
            shortcut_alias: String::new(),
            is_pinned: false,
            is_sensitive: false,
            use_count: 0,
            sort_order: 0,
            created_at: now.clone(),
            updated_at: now,
            full_image_path: String::new(),
        }
    }
}

impl SnippetItem {
    pub fn is_image(&self) -> bool {
        self.snippet_type.eq_ignore_ascii_case("Image")
    }

    pub fn is_file(&self) -> bool {
        self.snippet_type.eq_ignore_ascii_case("File")
    }

    pub fn is_queue_group(&self) -> bool {
        self.snippet_type.eq_ignore_ascii_case("QueueGroup")
    }

    pub fn has_macros(&self) -> bool {
        !self.is_image() && !self.is_file() && crate::macros::contains_macro(&self.content)
    }

    pub fn has_input_prompts(&self) -> bool {
        !self.is_image() && !self.is_file() && crate::macros::has_input_prompts(&self.content)
    }

    /// Decodes steps of a `"QueueGroup"` form-fill preset (JSON string array with clean line fallback).
    pub fn queue_steps(&self) -> Vec<String> {
        let trimmed = self.content.trim();
        if trimmed.starts_with('[') {
            if let Ok(vec) = serde_json::from_str::<Vec<String>>(trimmed) {
                let clean: Vec<String> = vec.into_iter().filter(|s| !s.is_empty()).collect();
                if !clean.is_empty() {
                    return clean;
                }
            }
        }
        self.content
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect()
    }

    pub fn encode_queue_steps(steps: &[String]) -> String {
        serde_json::to_string(steps).unwrap_or_else(|_| steps.join("\n"))
    }

    pub fn display_title(&self) -> String {
        let t = self.title.trim();
        if !t.is_empty() {
            return t.to_string();
        }
        if self.is_image() {
            return "[常用图片]".to_string();
        }
        if self.is_file() {
            let first = self.content.lines().map(str::trim).find(|s| !s.is_empty()).unwrap_or("");
            if let Some(name) = std::path::Path::new(first).file_name().map(|s| s.to_string_lossy().into_owned()) {
                if !name.is_empty() {
                    return name;
                }
            }
            return "[常用文件]".to_string();
        }
        if self.is_queue_group() {
            let steps = self.queue_steps();
            return format!("连贴组合 ({} 步)", steps.len());
        }
        let compact: String = self
            .content
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if compact.chars().count() > 42 {
            format!("{}...", compact.chars().take(42).collect::<String>())
        } else {
            compact
        }
    }

    /// Converts this snippet into a synthetic `ClipboardItem` so it reuses the exact
    /// focus-preserving paste, macro-expansion, UIPI guard, plain-text paste, and OLE drag pipeline.
    pub fn to_clipboard_item(&self) -> ClipboardItem {
        let item_type = if self.is_image() {
            "Image"
        } else if self.is_file() {
            "File"
        } else {
            crate::card_meta::classify_text_item_type(&self.content)
        };
        ClipboardItem {
            id: -self.id.abs().max(1),
            item_type: item_type.to_string(),
            content: self.content.clone(),
            summary: self.display_title(),
            source_app: if self.folder.trim().is_empty() {
                "Snippets".to_string()
            } else {
                self.folder.trim().to_string()
            },
            source_process: "CopyBox".to_string(),
            created_at: self.updated_at.clone(),
            is_pinned: self.is_pinned,
            char_count: self.content.chars().count() as i64,
            sha256: String::new(),
            custom_tag: self.folder.clone(),
            ocr_text: String::new(),
            expires_at: String::new(),
            rich_format_mask: 0,
            rich_total_bytes: 0,
            pending_rich_formats: Vec::new(),
            full_image_path: self.full_image_path.clone(),
            is_ocr_keyword_matched: false,
            content_truncated: false,
        }
    }

    /// Built-in 1-click starter templates users can optionally load from the empty Snippets screen.
    pub fn starter_templates(lang: &str) -> Vec<SnippetItem> {
        let now = now_iso_string();
        if lang == "en-US" {
            vec![
                SnippetItem {
                    title: "Daily Standup Log".to_string(),
                    content: "## Daily Update ({{date}} {{weekday}})\n- Done: \n- Next: \n- Blockers: None".to_string(),
                    folder: "Work".to_string(),
                    shortcut_alias: "daily".to_string(),
                    is_pinned: true,
                    created_at: now.clone(),
                    updated_at: now.clone(),
                    ..Default::default()
                },
                SnippetItem {
                    title: "AI Code Review Prompt".to_string(),
                    content: "Please review the following code for bugs, edge cases, and readability, and propose concise improvements:\n\n```\n{{clipboard}}\n```".to_string(),
                    folder: "Prompt".to_string(),
                    shortcut_alias: "review".to_string(),
                    is_pinned: false,
                    created_at: now.clone(),
                    updated_at: now.clone(),
                    ..Default::default()
                },
                SnippetItem {
                    title: "Quick Polite Reply".to_string(),
                    content: "Hi {{input:Name=there}},\nThanks for reaching out! I've received this on {{date}} and will follow up shortly.\nBest regards,".to_string(),
                    folder: "Reply".to_string(),
                    shortcut_alias: "reply".to_string(),
                    is_pinned: false,
                    created_at: now.clone(),
                    updated_at: now,
                    ..Default::default()
                },
            ]
        } else {
            vec![
                SnippetItem {
                    title: "每日工作日报".to_string(),
                    content: "## 工作日报（{{date}} {{weekday}}）\n- 今日完成：\n- 明日计划：\n- 风险阻塞：无".to_string(),
                    folder: "工作".to_string(),
                    shortcut_alias: "daily".to_string(),
                    is_pinned: true,
                    created_at: now.clone(),
                    updated_at: now.clone(),
                    ..Default::default()
                },
                SnippetItem {
                    title: "AI 代码审查 Prompt".to_string(),
                    content: "请帮我审查下面这段代码，重点指出潜在 Bug、边界条件与性能隐患，并给出精简优化建议：\n\n```\n{{clipboard}}\n```".to_string(),
                    folder: "Prompt".to_string(),
                    shortcut_alias: "review".to_string(),
                    is_pinned: false,
                    created_at: now.clone(),
                    updated_at: now.clone(),
                    ..Default::default()
                },
                SnippetItem {
                    title: "礼貌通用回复模板".to_string(),
                    content: "你好 {{input:称呼=老师}}，\n信息已于 {{date}} {{time}} 收到，我这边核对完成后第一时间同步给你，辛苦稍等！".to_string(),
                    folder: "常用话术".to_string(),
                    shortcut_alias: "reply".to_string(),
                    is_pinned: false,
                    created_at: now.clone(),
                    updated_at: now,
                    ..Default::default()
                },
            ]
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct DbStats {
    pub db_size_bytes: u64,
    pub total_count: i64,
    pub pinned_count: i64,
    pub image_count: i64,
    pub images_size_bytes: u64,
}

pub fn now_iso_string() -> String {
    Local::now().to_rfc3339_opts(chrono::SecondsFormat::AutoSi, false)
}

pub fn parse_iso_datetime(raw: &str) -> Option<DateTime<Local>> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        return Some(dt.with_timezone(&Local));
    }
    for fmt in &[
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%dT%H:%M:%S",
    ] {
        if let Ok(naive) = NaiveDateTime::parse_from_str(trimmed, fmt) {
            if let Some(dt) = Local.from_local_datetime(&naive).earliest() {
                return Some(dt);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_v511_settings_sanitize_minimal_width_custom_pos_and_font_bounds() {
        let mut s = AppSettings::default();
        s.font_size_percent = 50;
        s.sidebar_width_dip = 300;
        s.cursor_compact_width_dip = 300;
        s.cursor_custom_x = Some(420);
        s.cursor_custom_y = None;
        s.sanitize();
        assert_eq!(s.font_size_percent, 85);
        assert_eq!(s.sidebar_width_dip, 300);
        assert_eq!(
            s.cursor_compact_width_dip, 300,
            "minimal 300 DIP width must be preserved, not overwritten to 320"
        );
        assert_eq!(s.cursor_custom_x, None);
        assert_eq!(s.cursor_custom_y, None);

        s.font_size_percent = 250;
        s.cursor_compact_width_dip = 120;
        s.cursor_custom_x = Some(999_999);
        s.cursor_custom_y = Some(-999_999);
        s.max_history_count = -1;
        s.sanitize();
        assert_eq!(s.font_size_percent, 140);
        assert_eq!(s.cursor_compact_width_dip, 300);
        assert_eq!(s.cursor_custom_x, Some(32_768));
        assert_eq!(s.cursor_custom_y, Some(-32_768));
        assert_eq!(
            s.max_history_count, 0,
            "negative max_history_count must normalize to 0 (unlimited), never clamp to 50!"
        );
    }

    #[test]
    fn test_custom_categories_rename_matching_and_expanded_toolbar_buttons() {
        let mut s = AppSettings::default();
        // Default keeps original 4 buttons; all 14 options can be toggled & sanitized cleanly
        assert_eq!(s.search_toolbar_buttons.len(), 4);
        assert_eq!(ALL_SEARCH_TOOLBAR_BUTTONS.len(), 14);
        for extra in [
            "pause_monitor",
            "rich_mode",
            "auto_mask",
            "source_display",
            "clear_clipboard",
        ] {
            s.toggle_search_toolbar_button(extra);
            assert!(s.has_search_toolbar_button(extra));
        }

        // Built-in category rename & restore
        s.set_builtin_category_label("text", "笔记");
        s.set_builtin_category_label("all", "主页");
        assert_eq!(s.resolve_category_label("zh-CN", "text").as_deref(), Some("笔记"));
        assert_eq!(s.resolve_category_label("zh-CN", "all").as_deref(), Some("主页"));

        // Add custom category with app + keyword filter
        let wechat_key = s
            .upsert_custom_category(CustomCategoryDef {
                id: String::new(),
                name: "微信".to_string(),
                base_type: "all".to_string(),
                match_keywords: String::new(),
                match_apps: "WeChat,微信".to_string(),
                match_tag: String::new(),
            })
            .expect("custom category created");
        assert!(s.is_category_visible(&wechat_key));
        assert_eq!(s.resolve_category_label("zh-CN", &wechat_key).as_deref(), Some("微信"));

        // Zero-config smart-match custom category (only name set)
        let invoice_key = s
            .upsert_custom_category(CustomCategoryDef {
                id: String::new(),
                name: "发票".to_string(),
                ..Default::default()
            })
            .expect("smart custom category created");
        let wechat_def = s.find_custom_category(&wechat_key).unwrap().clone();
        let invoice_def = s.find_custom_category(&invoice_key).unwrap().clone();
        assert_eq!(wechat_def.rail_glyph(), "微");

        let it_wx = ClipboardItem {
            item_type: "Text".to_string(),
            content: "今晚 8 点开会".to_string(),
            source_app: "WeChat".to_string(),
            source_process: "WeChat.exe".to_string(),
            ..Default::default()
        };
        let it_inv = ClipboardItem {
            item_type: "Text".to_string(),
            content: "电子发票抬头：示例科技有限公司".to_string(),
            source_app: "Microsoft Edge".to_string(),
            source_process: "msedge.exe".to_string(),
            ..Default::default()
        };
        assert!(wechat_def.matches_item(&it_wx));
        assert!(!wechat_def.matches_item(&it_inv));
        assert!(invoice_def.matches_item(&it_inv));
        assert!(!invoice_def.matches_item(&it_wx));

        // Sanitize keeps valid custom category keys & strips dangling ones
        s.visible_categories.push("custom:dangling_id".to_string());
        s.minimal_rail_categories.push(wechat_key.clone());
        s.minimal_rail_categories.push("custom:dangling_id".to_string());
        s.sanitize();
        assert!(s.visible_categories.contains(&wechat_key));
        assert!(!s.visible_categories.iter().any(|k| k == "custom:dangling_id"));
        assert!(s.minimal_rail_categories.contains(&wechat_key));
        assert!(!s.minimal_rail_categories.iter().any(|k| k == "custom:dangling_id"));

        // Minimal rail defaults strictly to ["image", "file"] and toggles independently from visible_categories
        let mut def_s = AppSettings::default();
        assert_eq!(def_s.minimal_rail_categories, vec!["image", "file"]);
        def_s.toggle_minimal_rail_category("link");
        assert!(def_s.is_minimal_rail_category("link"));
        assert_eq!(
            def_s.effective_minimal_rail_categories(),
            vec!["link", "image", "file"],
            "effective minimal rail order should respect visible_categories order"
        );
        def_s.toggle_minimal_rail_category("image");
        assert!(!def_s.is_minimal_rail_category("image"));
        assert!(def_s.is_category_visible("image"));
        def_s.reset_visible_categories();
        assert_eq!(def_s.minimal_rail_categories, vec!["image", "file"]);

        // Delete removes definition, visible_categories entry AND minimal_rail_categories entry
        assert!(s.delete_custom_category(&wechat_key));
        assert!(s.find_custom_category(&wechat_key).is_none());
        assert!(!s.is_category_visible(&wechat_key));
        assert!(!s.is_minimal_rail_category(&wechat_key));
    }

    #[test]
    fn test_issue38_tray_icon_mode_normalization_and_legacy_compat() {
        // Default -> Always
        let mut s = AppSettings::default();
        assert_eq!(s.effective_tray_icon_mode(), "Always");
        assert!(s.show_tray_icon);

        // Legacy JSON with only ShowTrayIcon=false migrates seamlessly to "Hide"
        let mut legacy_hide: AppSettings =
            serde_json::from_str(r#"{"ShowTrayIcon":false}"#).unwrap();
        assert_eq!(legacy_hide.effective_tray_icon_mode(), "Hide");
        legacy_hide.sanitize();
        assert_eq!(legacy_hide.tray_icon_mode, "Hide");
        assert!(!legacy_hide.show_tray_icon);

        // Legacy JSON with ShowTrayIcon=true migrates to "Always"
        let mut legacy_show: AppSettings =
            serde_json::from_str(r#"{"ShowTrayIcon":true}"#).unwrap();
        legacy_show.sanitize();
        assert_eq!(legacy_show.tray_icon_mode, "Always");
        assert!(legacy_show.show_tray_icon);

        // New HideWhenForeground mode & aliases normalize cleanly and keep show_tray_icon=true
        s.set_tray_icon_mode("HideWhenForeground");
        assert_eq!(s.effective_tray_icon_mode(), "HideWhenForeground");
        assert!(s.show_tray_icon);
        s.sanitize();
        assert_eq!(s.tray_icon_mode, "HideWhenForeground");
        assert!(s.show_tray_icon);

        let mut alias_json: AppSettings =
            serde_json::from_str(r#"{"TrayIconMode":"backgroundonly"}"#).unwrap();
        alias_json.sanitize();
        assert_eq!(alias_json.tray_icon_mode, "HideWhenForeground");
        assert!(alias_json.show_tray_icon);

        // Setting mode to Hide synchronizes show_tray_icon=false
        s.set_tray_icon_mode("Hide");
        assert_eq!(s.effective_tray_icon_mode(), "Hide");
        assert!(!s.show_tray_icon);
    }

    #[test]
    fn test_top_dock_sidebar_and_copy_capture_sound_settings() {
        let mut s = AppSettings::default();
        // Copy capture chime defaults ON and survives legacy JSON lacking the key
        assert!(s.copy_capture_sound);
        let legacy: AppSettings = serde_json::from_str(r#"{"WindowMode":"Sidebar"}"#).unwrap();
        assert!(legacy.copy_capture_sound);
        assert_eq!(legacy.sidebar_top_height_dip, 320);

        // Left / Right Sidebar -> compact layout; Top Sidebar -> wide horizontal layout!
        s.window_mode = "Sidebar".to_string();
        s.dock_edge = "Right".to_string();
        assert!(!s.is_sidebar_top_dock());
        assert!(s.uses_compact_layout());
        assert!(!s.uses_wide_layout());

        s.dock_edge = "Top".to_string();
        assert!(s.is_sidebar_top_dock());
        assert!(!s.uses_compact_layout());
        assert!(s.uses_wide_layout());

        // Minimal mode still routes to minimal layout even when Top-docked
        s.minimal_ui_mode = true;
        assert!(s.is_sidebar_top_dock());
        assert!(s.uses_minimal_layout());
        assert!(s.uses_compact_layout());

        // Sanitize clamps sidebar_top_height_dip cleanly into [220, 640]
        s.sidebar_top_height_dip = 120;
        s.sanitize();
        assert_eq!(s.sidebar_top_height_dip, 220);
        s.sidebar_top_height_dip = 999;
        s.sanitize();
        assert_eq!(s.sidebar_top_height_dip, 640);
        s.reset_window_sizes();
        assert_eq!(s.sidebar_top_height_dip, 320);
    }

    #[test]
    fn test_mouse_wake_settings_parsing_clamping_and_compat() {
        // Legacy settings.json missing MouseWakeMode / MouseWakeHoldMs falls back cleanly
        let legacy: AppSettings = serde_json::from_str(r#"{"WindowMode":"Cursor"}"#).unwrap();
        assert_eq!(legacy.effective_mouse_wake_mode(), MouseWakeMode::Off);
        assert_eq!(legacy.effective_mouse_wake_hold_ms(), 350);

        // Round-trip all MouseWakeMode variants (str + u8 + hold classification)
        for m in [
            MouseWakeMode::Off,
            MouseWakeMode::MiddleHold,
            MouseWakeMode::MiddleDouble,
            MouseWakeMode::XButton1Hold,
            MouseWakeMode::XButton2Hold,
        ] {
            assert_eq!(MouseWakeMode::from_str_lossy(m.as_str()), m);
            assert_eq!(MouseWakeMode::from_u8(m.as_u8()), m);
        }
        assert!(MouseWakeMode::MiddleHold.is_hold_mode());
        assert!(MouseWakeMode::XButton1Hold.is_hold_mode());
        assert!(MouseWakeMode::XButton2Hold.is_hold_mode());
        assert!(!MouseWakeMode::MiddleDouble.is_hold_mode());
        assert!(MouseWakeMode::MiddleDouble.is_enabled());
        assert!(!MouseWakeMode::Off.is_enabled());

        // Sanitize normalizes aliases and clamps hold duration into [200, 700]
        let mut s = AppSettings::default();
        s.mouse_wake_mode = "holdmiddle".to_string();
        s.mouse_wake_hold_ms = 50;
        s.sanitize();
        assert_eq!(s.mouse_wake_mode, "MiddleHold");
        assert_eq!(s.mouse_wake_hold_ms, 200);

        s.mouse_wake_mode = "x2hold".to_string();
        s.mouse_wake_hold_ms = 1200;
        s.sanitize();
        assert_eq!(s.mouse_wake_mode, "XButton2Hold");
        assert_eq!(s.mouse_wake_hold_ms, 700);
    }

    #[test]
    fn test_centered_show_in_taskbar_default_compat_and_backup_roundtrip() {
        use crate::database::DatabaseService;
        use crate::profile_backup::{build_backup_package, import_package_with_password, write_backup_package_to_file};
        use crate::settings::SettingsManager;

        // Legacy settings.json missing CenteredShowInTaskbar defaults safely to true
        let legacy: AppSettings = serde_json::from_str(r#"{"WindowMode":"Centered"}"#).unwrap();
        assert!(legacy.centered_show_in_taskbar);

        // Explicit false deserializes & serializes cleanly
        let hidden: AppSettings =
            serde_json::from_str(r#"{"WindowMode":"Centered","CenteredShowInTaskbar":false}"#)
                .unwrap();
        assert!(!hidden.centered_show_in_taskbar);

        // Profile backup round-trip preserves CenteredShowInTaskbar = false
        let tmp = std::env::temp_dir().join(format!(
            "copybox_centered_tb_bak_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let db = DatabaseService::open(&tmp).unwrap();
        let mut mgr_out = SettingsManager::load_with_root(tmp.clone());
        mgr_out.settings.window_mode = "Centered".to_string();
        mgr_out.settings.centered_show_in_taskbar = false;
        let pkg = build_backup_package(&mgr_out, &db).unwrap();
        assert_eq!(pkg.centered_show_in_taskbar, Some(false));
        let bak_path = tmp.join("centered_tb.json");
        write_backup_package_to_file(&bak_path, &pkg, None).unwrap();

        let mut mgr_in = SettingsManager::load_with_root(tmp.clone());
        mgr_in.settings.centered_show_in_taskbar = true;
        import_package_with_password(&bak_path, &mut mgr_in, &db, None).unwrap();
        assert!(!mgr_in.settings.centered_show_in_taskbar);

        drop(db);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_custom_and_fallback_font_family_sanitize_compat_and_backup_roundtrip() {
        use crate::database::DatabaseService;
        use crate::full_data_backup::{
            export_full_data_archive, import_full_data_archive, merge_imported_full_data_settings,
        };
        use crate::profile_backup::{
            build_backup_package, import_package_with_password, write_backup_package_to_file,
        };
        use crate::settings::SettingsManager;

        // Legacy settings.json without font family fields defaults to empty strings
        let legacy: AppSettings = serde_json::from_str(r#"{"WindowMode":"Sidebar"}"#).unwrap();
        assert_eq!(legacy.custom_font_family, "");
        assert_eq!(legacy.fallback_font_family, "");
        assert_eq!(legacy.effective_custom_font_family(), None);
        assert_eq!(legacy.effective_fallback_font_family(), None);

        // Sanitize strips control chars, trims whitespace, and caps length at 120 chars
        let mut s = AppSettings {
            custom_font_family: "  Microsoft\tYaHei\nUI\x00  ".to_string(),
            fallback_font_family: format!("  {}  ", "A".repeat(150)),
            ..Default::default()
        };
        s.sanitize();
        assert_eq!(s.custom_font_family, "MicrosoftYaHeiUI");
        assert_eq!(s.fallback_font_family.chars().count(), 120);
        assert_eq!(s.effective_custom_font_family(), Some("MicrosoftYaHeiUI"));
        assert!(s.effective_fallback_font_family().is_some());

        // Profile backup + full data backup round-trip preserve both font fields
        let tmp = std::env::temp_dir().join(format!(
            "copybox_custom_font_bak_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let db = DatabaseService::open(&tmp).unwrap();
        let mut mgr_out = SettingsManager::load_with_root(tmp.clone());
        mgr_out.settings.custom_font_family = "DengXian".to_string();
        mgr_out.settings.fallback_font_family = "Segoe UI Symbol".to_string();

        let pkg = build_backup_package(&mgr_out, &db).unwrap();
        assert_eq!(pkg.custom_font_family.as_deref(), Some("DengXian"));
        assert_eq!(pkg.fallback_font_family.as_deref(), Some("Segoe UI Symbol"));
        let bak_path = tmp.join("fonts.json");
        write_backup_package_to_file(&bak_path, &pkg, None).unwrap();

        let mut mgr_in = SettingsManager::load_with_root(tmp.clone());
        import_package_with_password(&bak_path, &mut mgr_in, &db, None).unwrap();
        assert_eq!(mgr_in.settings.custom_font_family, "DengXian");
        assert_eq!(mgr_in.settings.fallback_font_family, "Segoe UI Symbol");

        let full_path = tmp.join("fonts_full.cbx");
        let settings_json = serde_json::to_string(&mgr_out.settings).unwrap();
        export_full_data_archive(&full_path, &db, &settings_json).unwrap();
        let mut mgr_full = SettingsManager::load_with_root(tmp.clone());
        let db_full = DatabaseService::open(&tmp.join("dst")).unwrap();
        let report = import_full_data_archive(&full_path, &db_full).unwrap();
        let imported = report.imported_settings.expect("imported settings present");
        merge_imported_full_data_settings(&mut mgr_full.settings, &imported);
        assert_eq!(mgr_full.settings.custom_font_family, "DengXian");
        assert_eq!(mgr_full.settings.fallback_font_family, "Segoe UI Symbol");

        drop(db_full);
        drop(db);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
