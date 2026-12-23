use std::collections::BTreeMap;

use chrono::{DateTime, Local, NaiveDateTime, TimeZone};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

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

    pub window_mode: String,
    pub cursor_panel_style: String,
    pub cursor_anchor: String,
    pub cursor_custom_x: Option<i32>,
    pub cursor_custom_y: Option<i32>,
    pub prefer_text_caret: bool,
    pub auto_focus_search_on_open: bool,
    pub enable_window_animations: bool,
    pub sidebar_width_dip: i32,
    pub centered_width_dip: i32,
    pub centered_height_dip: i32,
    pub cursor_compact_width_dip: i32,
    pub cursor_compact_height_dip: i32,
    pub cursor_wide_width_dip: i32,
    pub cursor_wide_height_dip: i32,
    pub close_action: String,
    pub show_tray_icon: bool,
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
    pub sidebar_height_percent: i32,
    pub sidebar_vertical_align: String,
    pub monitor_strategy: String,
    pub auto_mask_sensitive_data: bool,
    pub enable_hover_preview: bool,
    pub minimal_ui_mode: bool,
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
    pub scratchpad_content: String,
    pub lan_fixed_token: String,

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
            window_mode: "Sidebar".to_string(),
            cursor_panel_style: "Compact".to_string(),
            cursor_anchor: "NearCursor".to_string(),
            cursor_custom_x: None,
            cursor_custom_y: None,
            prefer_text_caret: true,
            auto_focus_search_on_open: false,
            enable_window_animations: true,
            sidebar_width_dip: 360,
            centered_width_dip: 860,
            centered_height_dip: 580,
            cursor_compact_width_dip: 360,
            cursor_compact_height_dip: 560,
            cursor_wide_width_dip: 780,
            cursor_wide_height_dip: 500,
            close_action: "MinimizeToTray".to_string(),
            show_tray_icon: true,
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
            sidebar_height_percent: 100,
            sidebar_vertical_align: "Center".to_string(),
            monitor_strategy: "FollowCursor".to_string(),
            auto_mask_sensitive_data: true,
            enable_hover_preview: true,
            minimal_ui_mode: false,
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
            scratchpad_content: String::new(),
            lan_fixed_token: String::new(),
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

    pub fn uses_minimal_layout(&self) -> bool {
        self.minimal_ui_mode
    }

    pub fn uses_compact_layout(&self) -> bool {
        self.minimal_ui_mode
            || self.is_sidebar_mode()
            || (self.is_cursor_mode() && !self.cursor_uses_wide())
    }

    pub fn uses_wide_layout(&self) -> bool {
        !self.uses_compact_layout()
    }

    pub fn effective_sidebar_edge_delay_ms(&self) -> u32 {
        self.sidebar_edge_delay_ms.clamp(0, 2000) as u32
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

    pub fn reset_window_sizes(&mut self) {
        self.sidebar_width_dip = 360;
        self.centered_width_dip = 860;
        self.centered_height_dip = 580;
        self.cursor_compact_width_dip = 360;
        self.cursor_compact_height_dip = 560;
        self.cursor_wide_width_dip = 780;
        self.cursor_wide_height_dip = 500;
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
        self.font_size_percent = self.font_size_percent.clamp(85, 140);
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
        self.sidebar_width_dip = self.sidebar_width_dip.clamp(300, 560);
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
        self.lan_fixed_token = crate::lan_sync::validate_lan_fixed_token(&self.lan_fixed_token)
            .ok()
            .flatten()
            .unwrap_or_default();
        let norm_density = self.effective_card_density();
        self.card_density = norm_density.to_string();
        self.compact_list_mode = norm_density == "SingleLine";
        let pref = self.text_expander_prefix.trim();
        if pref.is_empty() || pref.len() > 8 || !pref.is_ascii() {
            self.text_expander_prefix = ";;".to_string();
        } else if pref != self.text_expander_prefix {
            self.text_expander_prefix = pref.to_string();
        }
        for rule in &mut self.custom_auto_rules {
            rule.action_burn_mins = rule.action_burn_mins.clamp(0, 1440);
            if rule.id.trim().is_empty() {
                rule.id = Uuid::new_v4().simple().to_string();
            }
        }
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
        } else if crate::card_meta::detect_is_code(&self.content) {
            "Code"
        } else {
            "Text"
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
}
