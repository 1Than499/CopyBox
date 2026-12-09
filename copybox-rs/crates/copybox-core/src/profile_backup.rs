use std::collections::HashSet;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::database::DatabaseService;
use crate::models::{now_iso_string, ClipboardItem, CustomActionItem, CustomTagItem};
use crate::settings::SettingsManager;
use crate::APP_VERSION;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ProfileBackupPackage {
    pub version: String,
    pub exported_at: String,
    pub custom_tags: Vec<CustomTagItem>,
    pub pinned_and_tagged_snippets: Vec<ClipboardItem>,
    pub custom_actions: Vec<CustomActionItem>,
    pub deduplicate_on_copy: bool,
    pub max_history_count: i32,
    pub custom_privacy_blacklist: String,
    pub theme_mode: String,
    pub backdrop_material: String,
    pub enable_sound_effects: bool,
    pub auto_mask_sensitive_data: bool,
    pub show_actions_module: bool,
    pub default_file_output_mode: String,
}

impl Default for ProfileBackupPackage {
    fn default() -> Self {
        Self {
            version: APP_VERSION.to_string(),
            exported_at: now_iso_string(),
            custom_tags: Vec::new(),
            pinned_and_tagged_snippets: Vec::new(),
            custom_actions: Vec::new(),
            deduplicate_on_copy: true,
            max_history_count: 1000,
            custom_privacy_blacklist: String::new(),
            theme_mode: "Dark".to_string(),
            backdrop_material: "Default".to_string(),
            enable_sound_effects: false,
            auto_mask_sensitive_data: true,
            show_actions_module: true,
            default_file_output_mode: "File".to_string(),
        }
    }
}

pub fn export_package(
    file_path: &Path,
    settings_mgr: &SettingsManager,
    db: &DatabaseService,
) -> Result<(usize, usize, usize), Box<dyn std::error::Error>> {
    let s = &settings_mgr.settings;
    let tags = db.get_custom_tags()?;
    let snippets = db.get_pinned_and_tagged_text_items()?;

    let pkg = ProfileBackupPackage {
        version: APP_VERSION.to_string(),
        exported_at: now_iso_string(),
        custom_tags: tags,
        pinned_and_tagged_snippets: snippets,
        custom_actions: s.custom_actions.clone(),
        deduplicate_on_copy: s.deduplicate_on_copy,
        max_history_count: s.max_history_count,
        custom_privacy_blacklist: s.custom_privacy_blacklist.clone(),
        theme_mode: s.theme_mode.clone(),
        backdrop_material: s.backdrop_material.clone(),
        enable_sound_effects: s.enable_sound_effects,
        auto_mask_sensitive_data: s.auto_mask_sensitive_data,
        show_actions_module: s.show_actions_module,
        default_file_output_mode: s.default_file_output_mode.clone(),
    };

    let counts = (
        pkg.custom_tags.len(),
        pkg.pinned_and_tagged_snippets.len(),
        pkg.custom_actions.len(),
    );
    let json = serde_json::to_string_pretty(&pkg)?;
    fs::write(file_path, json)?;
    Ok(counts)
}

pub fn import_package(
    file_path: &Path,
    settings_mgr: &mut SettingsManager,
    db: &DatabaseService,
) -> Result<(usize, usize, usize), Box<dyn std::error::Error>> {
    let raw = fs::read_to_string(file_path)?;
    let pkg: ProfileBackupPackage = serde_json::from_str(raw.trim_start_matches('\u{feff}'))?;

    let added_snippets =
        db.merge_backup_tags_and_items(&pkg.custom_tags, &pkg.pinned_and_tagged_snippets)?;

    let mut existing_keys: HashSet<String> = settings_mgr
        .settings
        .custom_actions
        .iter()
        .map(|a| format!("{}|{}", a.name.to_lowercase(), a.command_or_path.to_lowercase()))
        .collect();

    let mut merged_actions = 0usize;
    for act in pkg.custom_actions {
        if act.name.trim().is_empty() || act.command_or_path.trim().is_empty() {
            continue;
        }
        let key = format!("{}|{}", act.name.to_lowercase(), act.command_or_path.to_lowercase());
        if existing_keys.insert(key) {
            settings_mgr.settings.custom_actions.push(act);
            merged_actions += 1;
        }
    }

    settings_mgr.settings.deduplicate_on_copy = pkg.deduplicate_on_copy;
    settings_mgr.settings.max_history_count = pkg.max_history_count;
    if !pkg.custom_privacy_blacklist.trim().is_empty() {
        settings_mgr.settings.custom_privacy_blacklist = pkg.custom_privacy_blacklist;
    }
    if !pkg.theme_mode.trim().is_empty() {
        settings_mgr.settings.theme_mode = pkg.theme_mode;
    }
    if !pkg.backdrop_material.trim().is_empty() {
        settings_mgr.settings.backdrop_material = pkg.backdrop_material;
    }
    settings_mgr.settings.enable_sound_effects = pkg.enable_sound_effects;
    settings_mgr.settings.auto_mask_sensitive_data = pkg.auto_mask_sensitive_data;
    settings_mgr.settings.show_actions_module = pkg.show_actions_module;
    if !pkg.default_file_output_mode.trim().is_empty() {
        settings_mgr.settings.default_file_output_mode = pkg.default_file_output_mode;
    }
    let _ = settings_mgr.save();

    Ok((pkg.custom_tags.len(), added_snippets, merged_actions))
}
