use std::collections::HashSet;
use std::fs;
use std::io::Read;
use std::path::Path;

use aes_gcm::aead::Aead;
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::auto_rules::AutoRuleItem;
use crate::database::DatabaseService;
use crate::models::{
    now_iso_string, AppSettings, ClipboardItem, CustomActionItem, CustomCategoryDef, CustomTagItem,
    SnippetItem, UiScaleMode,
};
use crate::rich_compress::decompress_rich_bytes;
use crate::settings::SettingsManager;
use crate::webdav::{
    base64_decode, base64_encode, extract_safe_webdav_image_filename,
    is_history_item_eligible_for_webdav_sync, is_item_eligible_for_webdav_sync_ex,
    WebDavMergeStats, WebDavSyncScope, MAX_WEBDAV_HISTORY_ITEMS, MAX_WEBDAV_IMAGES,
    MAX_WEBDAV_ITEM_BYTES, MAX_WEBDAV_PINNED_ITEMS,
};
use crate::APP_VERSION;

const ENCRYPTED_FORMAT_TAG: &str = "CopyBoxEncryptedBackupV1";
const ENCRYPTED_FORMAT_PREFIX: &str = "CopyBoxEncryptedBackup";
const KDF_ROUNDS: u32 = 100_000;
const MAX_ACCEPTED_KDF_ROUNDS: u32 = 2_000_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct EncryptedBackupEnvelope {
    format: String,
    kdf_rounds: u32,
    salt_hex: String,
    nonce_hex: String,
    ciphertext_hex: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "PascalCase")]
pub struct SyncedRichFormat {
    pub format_name: String,
    /// LZ4 (`compress_rich_bytes`) + RFC 4648 Base64 compact payload (~93% smaller than JSON Vec<u8>!).
    pub data_b64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
pub struct ProfileBackupPackage {
    pub version: String,
    pub exported_at: String,
    pub custom_tags: Vec<CustomTagItem>,
    pub pinned_and_tagged_snippets: Vec<ClipboardItem>,
    pub reusable_snippets: Vec<SnippetItem>,
    pub custom_actions: Vec<CustomActionItem>,
    pub custom_auto_rules: Vec<AutoRuleItem>,
    pub deduplicate_on_copy: Option<bool>,
    pub max_history_count: Option<i32>,
    pub custom_privacy_blacklist: Option<String>,
    pub theme_mode: Option<String>,
    pub backdrop_material: Option<String>,
    pub enable_sound_effects: Option<bool>,
    pub copy_capture_sound: Option<bool>,
    pub auto_check_updates: Option<bool>,
    pub ignored_update_version: Option<String>,
    pub dock_edge: Option<String>,
    pub sidebar_top_height_dip: Option<i32>,
    pub auto_mask_sensitive_data: Option<bool>,
    pub show_actions_module: Option<bool>,
    pub enable_legacy_system_actions: Option<bool>,
    pub hide_pinned_in_clipboard_list: Option<bool>,
    pub enable_text_expander: Option<bool>,
    pub text_expander_prefix: Option<String>,
    pub auto_clean_url_tracking: Option<bool>,
    pub auto_merge_pdf_lines: Option<bool>,
    pub auto_tag_by_source_app: Option<bool>,
    pub sensitive_burn_after_mins: Option<i32>,
    pub default_file_output_mode: Option<String>,
    pub detect_text_file_paths: Option<bool>,
    pub show_tray_icon: Option<bool>,
    pub tray_icon_mode: Option<String>,
    pub centered_show_in_taskbar: Option<bool>,
    pub cursor_anchor: Option<String>,
    pub cursor_custom_x: Option<i32>,
    pub cursor_custom_y: Option<i32>,
    pub lan_fixed_token: Option<String>,
    pub card_density: Option<String>,
    pub minimal_ui_mode: Option<bool>,
    pub minimal_show_source_icon: Option<bool>,
    pub card_source_display_mode: Option<String>,
    pub font_size_percent: Option<i32>,
    pub ui_scale_with_font: Option<bool>,
    pub ui_scale_mode: Option<String>,
    pub resize_scales_ui: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_font_family: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback_font_family: Option<String>,
    pub double_tap_wake_mode: Option<String>,
    pub double_tap_interval_ms: Option<i32>,
    pub vv_auto_erase_char: Option<bool>,
    pub mouse_wake_mode: Option<String>,
    pub mouse_wake_hold_ms: Option<i32>,
    pub reset_view_on_show: Option<bool>,
    pub preserve_rich_text: Option<bool>,
    pub default_rich_output_mode: Option<String>,
    pub rich_text_max_item_mb: Option<i32>,
    pub rich_text_max_items: Option<i32>,
    pub move_to_top_after_paste: Option<bool>,
    pub search_toolbar_buttons: Option<Vec<String>>,
    pub visible_categories: Option<Vec<String>>,
    pub minimal_rail_categories: Option<Vec<String>>,
    pub category_custom_labels: Option<std::collections::BTreeMap<String, String>>,
    pub custom_categories: Option<Vec<CustomCategoryDef>>,
    pub link_clipboard_and_snippets_search: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_opacity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidebar_edge_delay_ms: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidebar_hide_delay_ms: Option<i32>,
    /// Issue #46: Full clipboard history synced via WebDAV (Text/Code/Link/File/optional Image metadata).
    pub clipboard_history: Vec<ClipboardItem>,
    /// Optional LZ4+Base64 compact rich formats keyed by item SHA-256.
    pub rich_formats_by_sha256: std::collections::BTreeMap<String, Vec<SyncedRichFormat>>,
}

const BINARY_BLOB_MAGIC: &[u8; 8] = b"CBIMG1\0\0";

/// Encrypts binary image bytes for E2E-protected WebDAV storage using AES-256-GCM.
pub fn encrypt_webdav_binary(raw: &[u8], password: &str) -> Result<Vec<u8>, std::io::Error> {
    let mut salt = [0u8; 16];
    let mut nonce_bytes = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut salt);
    rand::thread_rng().fill_bytes(&mut nonce_bytes);
    let key = derive_backup_key(password, &salt, KDF_ROUNDS);
    let cipher = Aes256Gcm::new_from_slice(&key)
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidData, "AES key init failed"))?;
    let ct = cipher
        .encrypt(Nonce::from_slice(&nonce_bytes), raw)
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::Other, "AES-GCM encrypt failed"))?;
    let mut out = Vec::with_capacity(8 + 4 + 16 + 12 + ct.len());
    out.extend_from_slice(BINARY_BLOB_MAGIC);
    out.extend_from_slice(&KDF_ROUNDS.to_le_bytes());
    out.extend_from_slice(&salt);
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ct);
    Ok(out)
}

/// Decrypts binary image bytes produced by `encrypt_webdav_binary`.
pub fn decrypt_webdav_binary(blob: &[u8], password: &str) -> Result<Vec<u8>, std::io::Error> {
    if blob.len() < 8 + 4 + 16 + 12 || &blob[..8] != BINARY_BLOB_MAGIC {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Invalid encrypted image envelope",
        ));
    }
    let rounds = u32::from_le_bytes([blob[8], blob[9], blob[10], blob[11]]);
    if rounds == 0 || rounds > MAX_ACCEPTED_KDF_ROUNDS {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Unsupported KDF rounds",
        ));
    }
    let salt = &blob[12..28];
    let nonce_bytes = &blob[28..40];
    let ct = &blob[40..];
    let key = derive_backup_key(password, salt, rounds);
    let cipher = Aes256Gcm::new_from_slice(&key)
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidData, "AES key init failed"))?;
    cipher
        .decrypt(Nonce::from_slice(nonce_bytes), ct)
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::PermissionDenied, "Wrong E2E password"))
}

fn derive_backup_key(password: &str, salt: &[u8], rounds: u32) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(salt);
    h.update(password.as_bytes());
    let mut key: [u8; 32] = h.finalize().into();
    for i in 1..rounds.max(1) {
        let mut step = Sha256::new();
        step.update(key);
        step.update(salt);
        step.update(i.to_le_bytes());
        key = step.finalize().into();
    }
    key
}

fn encrypt_json_payload(plaintext: &str, password: &str) -> Result<String, Box<dyn std::error::Error>> {
    let mut salt = [0u8; 16];
    let mut nonce_bytes = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut salt);
    rand::thread_rng().fill_bytes(&mut nonce_bytes);

    let key = derive_backup_key(password, &salt, KDF_ROUNDS);
    let cipher = Aes256Gcm::new_from_slice(&key)
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidData, "AES key init failed"))?;
    let nonce = Nonce::from_slice(&nonce_bytes);
    let ct = cipher
        .encrypt(nonce, plaintext.as_bytes())
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::Other, "AES-GCM encryption failed"))?;

    let env = EncryptedBackupEnvelope {
        format: ENCRYPTED_FORMAT_TAG.to_string(),
        kdf_rounds: KDF_ROUNDS,
        salt_hex: hex::encode(salt),
        nonce_hex: hex::encode(nonce_bytes),
        ciphertext_hex: hex::encode(ct),
    };
    Ok(serde_json::to_string_pretty(&env)?)
}

fn try_parse_encrypted_envelope(raw: &str) -> Option<EncryptedBackupEnvelope> {
    let env: EncryptedBackupEnvelope = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    if env.format == ENCRYPTED_FORMAT_TAG {
        Some(env)
    } else {
        None
    }
}

fn open_read_delete_safe(file_path: &Path) -> std::io::Result<fs::File> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_ALL: u32 = 0x0000_0001 | 0x0000_0002 | 0x0000_0004;
        fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_ALL)
            .open(file_path)
    }
    #[cfg(not(windows))]
    {
        fs::File::open(file_path)
    }
}

/// Fast header sniff (reads at most 512 bytes) to detect CopyBox AES-256-GCM encrypted backups
/// without loading multi-megabyte archives on the UI thread or blocking file deletion.
pub fn is_encrypted_backup_file(file_path: &Path) -> bool {
    let Ok(mut f) = open_read_delete_safe(file_path) else {
        return false;
    };
    let mut buf = [0u8; 512];
    let Ok(n) = f.read(&mut buf) else {
        return false;
    };
    let head = String::from_utf8_lossy(&buf[..n]);
    head.contains("\"Format\"") && head.contains(ENCRYPTED_FORMAT_PREFIX)
}

fn write_file_atomic(file_path: &Path, content: &str) -> std::io::Result<()> {
    if let Some(parent) = file_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = file_path.with_extension(format!(
        "{}.{}.cbak.tmp",
        std::process::id(),
        Uuid::new_v4().simple()
    ));
    if let Err(e) = fs::write(&tmp, content) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    match fs::rename(&tmp, file_path) {
        Ok(()) => Ok(()),
        Err(_) => {
            // Fallback for cross-volume / locked rename edge cases
            let res = fs::write(file_path, content);
            let _ = fs::remove_file(&tmp);
            res
        }
    }
}

/// Encodes a `ProfileBackupPackage` to plaintext or AES-256-GCM encrypted JSON string.
pub fn encode_backup_package_to_string(
    pkg: &ProfileBackupPackage,
    password: Option<&str>,
) -> Result<String, std::io::Error> {
    let json = serde_json::to_string_pretty(pkg)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))?;
    match password.map(str::trim).filter(|p| !p.is_empty()) {
        Some(pwd) => encrypt_json_payload(&json, pwd)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string())),
        None => Ok(json),
    }
}

/// Pure JSON payload builder + optional AES-256-GCM encryption + atomic disk write.
/// Safe to execute on a background worker thread without holding `SettingsManager` or DB locks!
pub fn write_backup_package_to_file(
    file_path: &Path,
    pkg: &ProfileBackupPackage,
    password: Option<&str>,
) -> Result<(usize, usize, usize), Box<dyn std::error::Error + Send + Sync>> {
    let counts = (
        pkg.custom_tags.len(),
        pkg.pinned_and_tagged_snippets.len() + pkg.reusable_snippets.len(),
        pkg.custom_actions.len() + pkg.custom_auto_rules.len(),
    );
    let output = encode_backup_package_to_string(pkg, password)?;
    write_file_atomic(file_path, &output)?;
    Ok(counts)
}

fn normalize_portable_image_content(raw_content: &str) -> Option<String> {
    let fname = extract_safe_webdav_image_filename(raw_content)?;
    Some(format!("images/{fname}"))
}

/// Builds a `ProfileBackupPackage` scoped to the user's WebDAV sync selections (Issue #46),
/// supporting full clipboard history, rich formats, snippets (including images), tags, settings,
/// and image metadata while always excluding burn-after-reading entries and machine-local secrets.
pub fn build_scoped_sync_package(
    settings: &AppSettings,
    db: &DatabaseService,
    scope: &WebDavSyncScope,
) -> Result<ProfileBackupPackage, Box<dyn std::error::Error>> {
    let custom_tags = if scope.sync_tags {
        db.get_custom_tags()?
    } else {
        Vec::new()
    };
    let reusable_snippets = if scope.sync_snippets {
        db.get_all_snippets()?
            .into_iter()
            .filter_map(|mut sn| {
                if sn.is_image() {
                    if !scope.sync_images {
                        return None;
                    }
                    sn.content = normalize_portable_image_content(&sn.content)?;
                }
                Some(sn)
            })
            .collect()
    } else {
        Vec::new()
    };
    let pinned_and_tagged_snippets = if scope.sync_pinned_items {
        db.get_pinned_and_tagged_items_ex(scope.sync_images)?
            .into_iter()
            .filter(|it| is_item_eligible_for_webdav_sync_ex(it, &scope.tag_filter, scope.sync_images))
            .take(MAX_WEBDAV_PINNED_ITEMS)
            .filter_map(|mut it| {
                if it.is_image() {
                    let norm = normalize_portable_image_content(&it.content)?;
                    it.content = norm;
                    it.full_image_path.clear();
                }
                Some(it)
            })
            .collect()
    } else {
        Vec::new()
    };
    let clipboard_history = if scope.sync_all_history {
        db.get_all_items_for_webdav_sync(scope.sync_images, MAX_WEBDAV_HISTORY_ITEMS)?
            .into_iter()
            .filter(|it| is_history_item_eligible_for_webdav_sync(it, scope.sync_images))
            .filter_map(|mut it| {
                if it.is_image() {
                    let norm = normalize_portable_image_content(&it.content)?;
                    it.content = norm;
                    it.full_image_path.clear();
                }
                Some(it)
            })
            .collect()
    } else if scope.sync_images && !scope.sync_pinned_items && !scope.sync_snippets {
        // Ensure images-only scope still packs image clipboard metadata so remote peers discover them.
        db.get_image_items_for_webdav_sync(MAX_WEBDAV_IMAGES)?
            .into_iter()
            .filter_map(|mut it| {
                let norm = normalize_portable_image_content(&it.content)?;
                it.content = norm;
                it.full_image_path.clear();
                Some(it)
            })
            .collect()
    } else {
        Vec::new()
    };

    // Collect compact LZ4+Base64 rich formats in a single batch query without decompress/recompress
    let mut rich_formats_by_sha256: std::collections::BTreeMap<String, Vec<SyncedRichFormat>> =
        std::collections::BTreeMap::new();
    let mut seen_rich_shas = std::collections::HashSet::new();
    let mut rich_candidates: Vec<(i64, String)> = Vec::new();
    for it in pinned_and_tagged_snippets.iter().chain(clipboard_history.iter()) {
        if !it.has_rich_formats() || it.sha256.trim().is_empty() || it.id <= 0 {
            continue;
        }
        if seen_rich_shas.insert(it.sha256.clone()) {
            rich_candidates.push((it.id, it.sha256.clone()));
        }
    }
    if !rich_candidates.is_empty() {
        let rich_ids: Vec<i64> = rich_candidates.iter().map(|(id, _)| *id).collect();
        if let Ok(batch_map) =
            db.get_compressed_rich_formats_batch(&rich_ids, MAX_WEBDAV_ITEM_BYTES)
        {
            let mut total_rich_bytes = 0usize;
            const MAX_TOTAL_RICH_SYNC_BYTES: usize = 4 * 1024 * 1024;
            for (id, sha) in rich_candidates {
                let Some(fmts) = batch_map.get(&id) else {
                    continue;
                };
                let mut packed = Vec::with_capacity(fmts.len());
                let mut enc_sz = 0usize;
                for (fmt_name, comp) in fmts {
                    if comp.is_empty() || comp.len() > MAX_WEBDAV_ITEM_BYTES {
                        continue;
                    }
                    let b64 = base64_encode(comp);
                    enc_sz = enc_sz.saturating_add(b64.len());
                    packed.push(SyncedRichFormat {
                        format_name: fmt_name.clone(),
                        data_b64: b64,
                    });
                }
                if !packed.is_empty()
                    && enc_sz <= MAX_WEBDAV_ITEM_BYTES
                    && total_rich_bytes.saturating_add(enc_sz) <= MAX_TOTAL_RICH_SYNC_BYTES
                {
                    total_rich_bytes += enc_sz;
                    rich_formats_by_sha256.insert(sha, packed);
                }
            }
        }
    }

    let mut pkg = if scope.sync_settings {
        build_package_from_parts(
            settings,
            custom_tags,
            pinned_and_tagged_snippets,
            reusable_snippets,
        )
    } else {
        ProfileBackupPackage {
            version: APP_VERSION.to_string(),
            exported_at: now_iso_string(),
            custom_tags,
            pinned_and_tagged_snippets,
            reusable_snippets,
            ..Default::default()
        }
    };
    pkg.clipboard_history = clipboard_history;
    pkg.rich_formats_by_sha256 = rich_formats_by_sha256;
    Ok(pkg)
}

/// Collects unique safe image filenames referenced by a WebDAV package (clipboard items + snippets).
pub fn collect_package_image_filenames(pkg: &ProfileBackupPackage) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for it in pkg
        .pinned_and_tagged_snippets
        .iter()
        .chain(pkg.clipboard_history.iter())
    {
        if it.is_image() {
            if let Some(fname) = extract_safe_webdav_image_filename(&it.content) {
                if seen.insert(fname.clone()) {
                    out.push(fname);
                }
            }
        }
    }
    for sn in &pkg.reusable_snippets {
        if sn.is_image() {
            if let Some(fname) = extract_safe_webdav_image_filename(&sn.content) {
                if seen.insert(fname.clone()) {
                    out.push(fname);
                }
            }
        }
    }
    out
}

fn build_package_from_parts(
    s: &AppSettings,
    custom_tags: Vec<CustomTagItem>,
    pinned_and_tagged_snippets: Vec<ClipboardItem>,
    reusable_snippets: Vec<SnippetItem>,
) -> ProfileBackupPackage {
    ProfileBackupPackage {
        version: APP_VERSION.to_string(),
        exported_at: now_iso_string(),
        custom_tags,
        pinned_and_tagged_snippets,
        reusable_snippets,
        custom_actions: s.custom_actions.clone(),
        custom_auto_rules: s.custom_auto_rules.clone(),
        deduplicate_on_copy: Some(s.deduplicate_on_copy),
        max_history_count: Some(s.max_history_count),
        custom_privacy_blacklist: Some(s.custom_privacy_blacklist.clone()),
        theme_mode: Some(s.theme_mode.clone()),
        backdrop_material: Some(s.backdrop_material.clone()),
        enable_sound_effects: Some(s.enable_sound_effects),
        copy_capture_sound: Some(s.copy_capture_sound),
        auto_check_updates: Some(s.auto_check_updates),
        ignored_update_version: Some(s.ignored_update_version.clone()),
        dock_edge: Some(s.dock_edge.clone()),
        sidebar_top_height_dip: Some(s.sidebar_top_height_dip.clamp(220, 640)),
        auto_mask_sensitive_data: Some(s.auto_mask_sensitive_data),
        show_actions_module: Some(s.show_actions_module),
        enable_legacy_system_actions: Some(s.enable_legacy_system_actions),
        hide_pinned_in_clipboard_list: Some(s.hide_pinned_in_clipboard_list),
        enable_text_expander: Some(s.enable_text_expander),
        text_expander_prefix: Some(s.text_expander_prefix.clone()),
        auto_clean_url_tracking: Some(s.auto_clean_url_tracking),
        auto_merge_pdf_lines: Some(s.auto_merge_pdf_lines),
        auto_tag_by_source_app: Some(s.auto_tag_by_source_app),
        sensitive_burn_after_mins: Some(s.sensitive_burn_after_mins),
        default_file_output_mode: Some(s.default_file_output_mode.clone()),
        detect_text_file_paths: Some(s.detect_text_file_paths),
        show_tray_icon: Some(s.show_tray_icon),
        tray_icon_mode: Some(s.effective_tray_icon_mode().to_string()),
        centered_show_in_taskbar: Some(s.centered_show_in_taskbar),
        cursor_anchor: Some(s.cursor_anchor.clone()),
        cursor_custom_x: s.cursor_custom_x,
        cursor_custom_y: s.cursor_custom_y,
        lan_fixed_token: Some(s.lan_fixed_token.clone()),
        card_density: Some(s.effective_card_density().to_string()),
        minimal_ui_mode: Some(s.minimal_ui_mode),
        minimal_show_source_icon: Some(s.minimal_show_source_icon),
        card_source_display_mode: Some(s.effective_card_source_display_mode().to_string()),
        font_size_percent: Some(s.font_size_percent.clamp(85, 140)),
        ui_scale_with_font: Some(s.ui_scale_with_font),
        ui_scale_mode: Some(s.effective_scale_mode().as_str().to_string()),
        resize_scales_ui: Some(s.resize_scales_ui),
        custom_font_family: Some(s.custom_font_family.clone()),
        fallback_font_family: Some(s.fallback_font_family.clone()),
        double_tap_wake_mode: Some(s.effective_double_tap_wake_mode().as_str().to_string()),
        double_tap_interval_ms: Some(s.double_tap_interval_ms.clamp(150, 550)),
        vv_auto_erase_char: Some(s.vv_auto_erase_char),
        mouse_wake_mode: Some(s.effective_mouse_wake_mode().as_str().to_string()),
        mouse_wake_hold_ms: Some(s.mouse_wake_hold_ms.clamp(200, 700)),
        reset_view_on_show: Some(s.reset_view_on_show),
        preserve_rich_text: Some(s.preserve_rich_text),
        default_rich_output_mode: Some(s.effective_default_rich_output_mode().as_str().to_string()),
        rich_text_max_item_mb: Some(s.rich_text_max_item_mb.clamp(1, 16)),
        rich_text_max_items: Some(s.effective_rich_text_max_items()),
        move_to_top_after_paste: Some(s.move_to_top_after_paste),
        search_toolbar_buttons: Some(s.search_toolbar_buttons.clone()),
        visible_categories: Some(s.visible_categories.clone()),
        minimal_rail_categories: Some(s.minimal_rail_categories.clone()),
        category_custom_labels: Some(s.category_custom_labels.clone()),
        custom_categories: Some(s.custom_categories.clone()),
        link_clipboard_and_snippets_search: Some(s.link_clipboard_and_snippets_search),
        window_opacity: Some(crate::theme::normalize_window_opacity(s.window_opacity)),
        sidebar_edge_delay_ms: Some(s.sidebar_edge_delay_ms.clamp(0, 2000)),
        sidebar_hide_delay_ms: Some(s.sidebar_hide_delay_ms.clamp(0, 2000)),
        clipboard_history: Vec::new(),
        rich_formats_by_sha256: std::collections::BTreeMap::new(),
    }
}

/// Captures a snapshot `ProfileBackupPackage` from current settings + DB (instant on UI thread).
pub fn build_backup_package(
    settings_mgr: &SettingsManager,
    db: &DatabaseService,
) -> Result<ProfileBackupPackage, Box<dyn std::error::Error>> {
    let s = &settings_mgr.settings;
    let tags = db.get_custom_tags()?;
    let snippets = db.get_pinned_and_tagged_text_items()?;
    // Exclude local-disk-only Image snippets (whose relative paths cannot transfer cross-machine)
    let reusable: Vec<SnippetItem> = db
        .get_all_snippets()?
        .into_iter()
        .filter(|sn| !sn.is_image())
        .collect();

    Ok(build_package_from_parts(s, tags, snippets, reusable))
}

pub fn export_package(
    file_path: &Path,
    settings_mgr: &SettingsManager,
    db: &DatabaseService,
) -> Result<(usize, usize, usize), Box<dyn std::error::Error>> {
    export_package_with_password(file_path, settings_mgr, db, None)
}

pub fn export_package_with_password(
    file_path: &Path,
    settings_mgr: &SettingsManager,
    db: &DatabaseService,
    password: Option<&str>,
) -> Result<(usize, usize, usize), Box<dyn std::error::Error>> {
    let pkg = build_backup_package(settings_mgr, db)?;
    write_backup_package_to_file(file_path, &pkg, password).map_err(|e| e as Box<dyn std::error::Error>)
}

/// Decodes and (if AES-256-GCM encrypted) decrypts a `ProfileBackupPackage` from raw JSON text.
pub fn decode_backup_package_from_str(
    raw: &str,
    password: Option<&str>,
) -> Result<ProfileBackupPackage, std::io::Error> {
    let trimmed = raw.trim_start_matches('\u{feff}');

    // Pre-check JSON envelope format so unknown future `CopyBoxEncryptedBackupV2` or arbitrary JSON
    // files (like `package.json`) NEVER silently deserialize into all-default settings!
    let top_val: serde_json::Value = serde_json::from_str(trimmed)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))?;
    let Some(top_obj) = top_val.as_object() else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Backup file must be a JSON object",
        ));
    };

    if let Some(fmt) = top_obj.get("Format").and_then(|v| v.as_str()) {
        if fmt != ENCRYPTED_FORMAT_TAG {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("Unsupported encrypted backup format: {fmt}"),
            ));
        }
        let env = try_parse_encrypted_envelope(trimmed).ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "Malformed encrypted backup envelope",
            )
        })?;
        let pwd = password
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .ok_or_else(|| {
                std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "Backup file is password-encrypted",
                )
            })?;
        if env.kdf_rounds == 0 || env.kdf_rounds > MAX_ACCEPTED_KDF_ROUNDS {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "Unsupported KDF round count",
            ));
        }
        let salt = hex::decode(&env.salt_hex)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))?;
        let nonce_bytes = hex::decode(&env.nonce_hex)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))?;
        let ct = hex::decode(&env.ciphertext_hex)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))?;
        if salt.len() < 16 || nonce_bytes.len() != 12 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "Invalid AES-GCM salt or nonce length",
            ));
        }
        let key = derive_backup_key(pwd, &salt, env.kdf_rounds);
        let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| {
            std::io::Error::new(std::io::ErrorKind::InvalidData, "AES key init failed")
        })?;
        let decrypted = cipher
            .decrypt(Nonce::from_slice(&nonce_bytes), ct.as_slice())
            .map_err(|_| {
                std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "Wrong backup password or corrupted archive",
                )
            })?;
        let plain_json = String::from_utf8(decrypted)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))?;
        return serde_json::from_str::<ProfileBackupPackage>(
            plain_json.trim_start_matches('\u{feff}'),
        )
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()));
    }

    // Verify this plaintext JSON is genuinely a CopyBox profile backup, then decode directly
    // from the already-parsed `top_val` (zero duplicate full-file JSON parse!).
    const KNOWN_KEYS: &[&str] = &[
        "Version",
        "ExportedAt",
        "CustomTags",
        "PinnedAndTaggedSnippets",
        "ReusableSnippets",
        "CustomActions",
        "CustomAutoRules",
    ];
    if !KNOWN_KEYS.iter().any(|k| top_obj.contains_key(*k)) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Not a valid CopyBox backup file",
        ));
    }
    serde_json::from_value::<ProfileBackupPackage>(top_val)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))
}

/// Reads, decrypts (if AES-256-GCM encrypted), validates, and parses a `ProfileBackupPackage`.
/// Safe to run on a background worker thread so KDF (100k+ SHA-256 rounds) never blocks UI / hooks!
pub fn read_and_decrypt_backup_package(
    file_path: &Path,
    password: Option<&str>,
) -> Result<ProfileBackupPackage, std::io::Error> {
    const MAX_BACKUP_FILE_BYTES: u64 = 64 * 1024 * 1024;
    let f = open_read_delete_safe(file_path)?;
    if let Ok(meta) = f.metadata() {
        if meta.len() > MAX_BACKUP_FILE_BYTES {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "Backup file exceeds 64 MiB safety limit",
            ));
        }
    }
    let mut raw = String::new();
    use std::io::Read as _;
    let read_bytes = f.take(MAX_BACKUP_FILE_BYTES + 1).read_to_string(&mut raw)?;
    if read_bytes as u64 > MAX_BACKUP_FILE_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Backup file exceeds 64 MiB safety limit",
        ));
    }
    decode_backup_package_from_str(&raw, password)
}

fn auto_rule_dedup_key(r: &AutoRuleItem) -> String {
    format!(
        "{}|{}|{}|{}|{}|{}|{}",
        r.match_process.trim().to_lowercase(),
        r.match_keyword.trim().to_lowercase(),
        r.is_regex,
        r.action_tag.trim().to_lowercase(),
        r.action_clean_url,
        r.action_pin,
        r.action_burn_mins
    )
}

/// Applies portable settings & actions/rules from a backup/sync package into `target`,
/// strictly preserving machine-local paths, autostart, and DPAPI WebDAV credentials.
fn apply_package_settings(pkg: ProfileBackupPackage, target: &mut AppSettings) -> usize {
    let mut existing_keys: HashSet<String> = target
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
            target.custom_actions.push(act);
            merged_actions += 1;
        }
    }

    let mut existing_rules: HashSet<String> = target
        .custom_auto_rules
        .iter()
        .map(auto_rule_dedup_key)
        .collect();
    let mut existing_rule_ids: HashSet<String> = target
        .custom_auto_rules
        .iter()
        .map(|r| r.id.clone())
        .collect();
    for mut rule in pkg.custom_auto_rules {
        if rule.match_process.trim().is_empty() && rule.match_keyword.trim().is_empty() {
            continue;
        }
        let key = auto_rule_dedup_key(&rule);
        if existing_rules.insert(key) {
            if rule.id.trim().is_empty() || !existing_rule_ids.insert(rule.id.clone()) {
                rule.id = Uuid::new_v4().simple().to_string();
                existing_rule_ids.insert(rule.id.clone());
            }
            target.custom_auto_rules.push(rule);
            merged_actions += 1;
        }
    }

    if let Some(v) = pkg.deduplicate_on_copy {
        target.deduplicate_on_copy = v;
    }
    if let Some(v) = pkg.max_history_count {
        target.max_history_count = v;
    }
    if let Some(v) = pkg.custom_privacy_blacklist {
        if !v.trim().is_empty() {
            target.custom_privacy_blacklist = v;
        }
    }
    if let Some(v) = pkg.theme_mode {
        if !v.trim().is_empty() {
            target.theme_mode = v;
        }
    }
    if let Some(v) = pkg.backdrop_material {
        if !v.trim().is_empty() {
            target.backdrop_material = v;
        }
    }
    if let Some(v) = pkg.enable_sound_effects {
        target.enable_sound_effects = v;
    }
    if let Some(v) = pkg.copy_capture_sound {
        target.copy_capture_sound = v;
    }
    if let Some(v) = pkg.auto_check_updates {
        target.auto_check_updates = v;
    }
    if let Some(v) = pkg.ignored_update_version {
        target.ignored_update_version = v.trim().chars().take(32).collect();
    }
    if let Some(v) = pkg.dock_edge {
        if !v.trim().is_empty() {
            target.dock_edge = v;
        }
    }
    if let Some(v) = pkg.sidebar_top_height_dip {
        target.sidebar_top_height_dip = v.clamp(220, 640);
    }
    if let Some(v) = pkg.auto_mask_sensitive_data {
        target.auto_mask_sensitive_data = v;
    }
    if let Some(v) = pkg.centered_show_in_taskbar {
        target.centered_show_in_taskbar = v;
    }
    if let Some(v) = pkg.show_actions_module {
        target.show_actions_module = v;
    }
    if let Some(v) = pkg.enable_legacy_system_actions {
        target.enable_legacy_system_actions = v;
    }
    if let Some(v) = pkg.hide_pinned_in_clipboard_list {
        target.hide_pinned_in_clipboard_list = v;
    }
    if let Some(v) = pkg.enable_text_expander {
        target.enable_text_expander = v;
    }
    if let Some(v) = pkg.text_expander_prefix {
        if !v.trim().is_empty() {
            target.text_expander_prefix = v;
        }
    }
    if let Some(v) = pkg.auto_clean_url_tracking {
        target.auto_clean_url_tracking = v;
    }
    if let Some(v) = pkg.auto_merge_pdf_lines {
        target.auto_merge_pdf_lines = v;
    }
    if let Some(v) = pkg.auto_tag_by_source_app {
        target.auto_tag_by_source_app = v;
    }
    if let Some(v) = pkg.sensitive_burn_after_mins {
        target.sensitive_burn_after_mins = v;
    }
    if let Some(v) = pkg.default_file_output_mode {
        if !v.trim().is_empty() {
            target.default_file_output_mode = v;
        }
    }
    if let Some(v) = pkg.detect_text_file_paths {
        target.detect_text_file_paths = v;
    }
    if let Some(v) = pkg
        .tray_icon_mode
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        target.set_tray_icon_mode(v);
    } else if let Some(v) = pkg.show_tray_icon {
        target.set_tray_icon_mode(if v { "Always" } else { "Hide" });
    }
    if let Some(v) = pkg.cursor_anchor {
        if !v.trim().is_empty() {
            target.cursor_anchor = v;
        }
    }
    if let (Some(cx), Some(cy)) = (pkg.cursor_custom_x, pkg.cursor_custom_y) {
        target.cursor_custom_x = Some(cx);
        target.cursor_custom_y = Some(cy);
    }
    if let Some(v) = pkg.lan_fixed_token {
        target.lan_fixed_token = v;
    }
    if let Some(v) = pkg.card_density {
        if !v.trim().is_empty() {
            target.set_card_density(&v);
        }
    }
    if let Some(v) = pkg.minimal_ui_mode {
        target.minimal_ui_mode = v;
    }
    if let Some(v) = pkg.minimal_show_source_icon {
        target.minimal_show_source_icon = v;
    }
    if let Some(v) = pkg.card_source_display_mode {
        if !v.trim().is_empty() {
            target.set_card_source_display_mode(&v);
        }
    }
    if let Some(v) = pkg.font_size_percent {
        target.font_size_percent = v.clamp(85, 140);
    }
    let valid_imported_scale_mode = pkg
        .ui_scale_mode
        .as_deref()
        .and_then(UiScaleMode::from_str_lossy);
    if let Some(v) = pkg.ui_scale_with_font {
        target.ui_scale_with_font = v;
        if valid_imported_scale_mode.is_none() {
            target.ui_scale_mode.clear();
        }
    }
    if let Some(mode) = valid_imported_scale_mode {
        target.set_scale_mode(mode);
    }
    if let Some(v) = pkg.resize_scales_ui {
        target.resize_scales_ui = v;
    }
    if let Some(v) = pkg.custom_font_family {
        target.custom_font_family = crate::models::AppSettings::sanitize_font_family(&v);
    }
    if let Some(v) = pkg.fallback_font_family {
        target.fallback_font_family = crate::models::AppSettings::sanitize_font_family(&v);
    }
    if let Some(v) = pkg.double_tap_wake_mode {
        if !v.trim().is_empty() {
            target.double_tap_wake_mode = v;
        }
    }
    if let Some(v) = pkg.double_tap_interval_ms {
        target.double_tap_interval_ms = v.clamp(150, 550);
    }
    if let Some(v) = pkg.vv_auto_erase_char {
        target.vv_auto_erase_char = v;
    }
    if let Some(v) = pkg.mouse_wake_mode {
        if !v.trim().is_empty() {
            target.mouse_wake_mode = v;
        }
    }
    if let Some(v) = pkg.mouse_wake_hold_ms {
        target.mouse_wake_hold_ms = v.clamp(200, 700);
    }
    if let Some(v) = pkg.reset_view_on_show {
        target.reset_view_on_show = v;
    }
    if let Some(v) = pkg.preserve_rich_text {
        target.preserve_rich_text = v;
    }
    if let Some(v) = pkg.default_rich_output_mode {
        if !v.trim().is_empty() {
            target.default_rich_output_mode = v;
        }
    }
    if let Some(v) = pkg.rich_text_max_item_mb {
        target.rich_text_max_item_mb = v.clamp(1, 16);
    }
    if let Some(v) = pkg.rich_text_max_items {
        target.rich_text_max_items = v;
    }
    if let Some(v) = pkg.move_to_top_after_paste {
        target.move_to_top_after_paste = v;
    }
    if let Some(v) = pkg.search_toolbar_buttons {
        target.search_toolbar_buttons = v;
    }
    if let Some(incoming_cats) = pkg.custom_categories {
        for cc in incoming_cats {
            if let Some(existing) = target.custom_categories.iter_mut().find(|c| c.id == cc.id) {
                *existing = cc;
            } else {
                target.custom_categories.push(cc);
            }
        }
    }
    if let Some(v) = pkg.category_custom_labels {
        target.category_custom_labels = v;
    }
    if let Some(v) = pkg.visible_categories {
        target.visible_categories = v;
    }
    if let Some(v) = pkg.minimal_rail_categories {
        target.minimal_rail_categories = v;
    }
    if let Some(v) = pkg.link_clipboard_and_snippets_search {
        target.link_clipboard_and_snippets_search = v;
    }
    if let Some(v) = pkg.window_opacity {
        target.window_opacity = crate::theme::normalize_window_opacity(v);
    }
    if let Some(v) = pkg.sidebar_edge_delay_ms {
        target.sidebar_edge_delay_ms = v.clamp(0, 2000);
    }
    if let Some(v) = pkg.sidebar_hide_delay_ms {
        target.sidebar_hide_delay_ms = v.clamp(0, 2000);
    }
    target.sanitize();
    merged_actions
}

/// Applies only the dimensions enabled in `scope` from a synced WebDAV package (idempotent merge).
/// Safe to execute on a background worker thread against a cloned `AppSettings`.
pub fn apply_scoped_sync_package(
    pkg: ProfileBackupPackage,
    target_settings: &mut AppSettings,
    db: &DatabaseService,
    scope: &WebDavSyncScope,
) -> Result<WebDavMergeStats, Box<dyn std::error::Error>> {
    let tags = if scope.sync_tags {
        pkg.custom_tags.clone()
    } else {
        Vec::new()
    };
    let mut items: Vec<ClipboardItem> = Vec::new();
    let mut seen_sha = std::collections::HashSet::new();
    let mut seen_tc = std::collections::HashSet::new();
    let mut push_unique = |mut copy: ClipboardItem| {
        if copy.is_image() {
            let Some(norm) = normalize_portable_image_content(&copy.content) else {
                return;
            };
            copy.content = norm;
        }
        let sha_key = copy.sha256.trim().to_string();
        let itype = if copy.item_type.trim().is_empty() {
            "Text".to_string()
        } else {
            copy.item_type.clone()
        };
        if !sha_key.is_empty() && !seen_sha.insert(sha_key) {
            return;
        }
        if !seen_tc.insert((itype, copy.content.clone())) {
            return;
        }
        items.push(copy);
    };
    if scope.sync_pinned_items {
        for it in pkg
            .pinned_and_tagged_snippets
            .iter()
            .filter(|it| is_item_eligible_for_webdav_sync_ex(it, &scope.tag_filter, scope.sync_images))
            .take(MAX_WEBDAV_PINNED_ITEMS)
        {
            push_unique(it.clone());
        }
    }
    if scope.sync_all_history {
        for it in pkg
            .clipboard_history
            .iter()
            .filter(|it| is_history_item_eligible_for_webdav_sync(it, scope.sync_images))
            .take(MAX_WEBDAV_HISTORY_ITEMS)
        {
            push_unique(it.clone());
        }
    } else if scope.sync_images && !scope.sync_pinned_items {
        for it in pkg
            .clipboard_history
            .iter()
            .chain(pkg.pinned_and_tagged_snippets.iter())
            .filter(|it| it.is_image() && is_history_item_eligible_for_webdav_sync(it, true))
            .take(MAX_WEBDAV_IMAGES)
        {
            push_unique(it.clone());
        }
    }
    let snippets: Vec<SnippetItem> = if scope.sync_snippets {
        pkg.reusable_snippets
            .iter()
            .filter_map(|sn| {
                let mut copy = sn.clone();
                if copy.is_image() {
                    if !scope.sync_images {
                        return None;
                    }
                    copy.content = normalize_portable_image_content(&copy.content)?;
                }
                Some(copy)
            })
            .collect()
    } else {
        Vec::new()
    };
    let items_added = db.merge_backup_all_tx_ex(&tags, &items, &snippets, scope.sync_images)?;
    // Validate & decode synced LZ4+Base64 rich payloads OFF the DB mutex, then attach in a single tx
    if !pkg.rich_formats_by_sha256.is_empty() && (scope.sync_pinned_items || scope.sync_all_history) {
        let mut prepared: Vec<(String, Vec<(String, Vec<u8>, i64)>)> = Vec::new();
        for (sha, fmts) in &pkg.rich_formats_by_sha256 {
            if fmts.is_empty() || sha.trim().is_empty() {
                continue;
            }
            let mut valid_fmts = Vec::with_capacity(fmts.len());
            for sf in fmts {
                let Some(comp) = base64_decode(&sf.data_b64) else {
                    continue;
                };
                if comp.is_empty() {
                    continue;
                }
                let Some(raw_bytes) = decompress_rich_bytes(&comp, MAX_WEBDAV_ITEM_BYTES) else {
                    continue;
                };
                if !raw_bytes.is_empty() {
                    valid_fmts.push((sf.format_name.clone(), comp, raw_bytes.len() as i64));
                }
            }
            if !valid_fmts.is_empty() {
                prepared.push((sha.clone(), valid_fmts));
            }
        }
        if !prepared.is_empty() {
            let _ = db.attach_missing_compressed_rich_formats_tx(&prepared);
        }
    }
    let settings_applied = if scope.sync_settings {
        let has_scalar = pkg.theme_mode.is_some()
            || pkg.font_size_percent.is_some()
            || pkg.deduplicate_on_copy.is_some()
            || pkg.custom_categories.is_some()
            || pkg.search_toolbar_buttons.is_some()
            || pkg.visible_categories.is_some()
            || pkg.move_to_top_after_paste.is_some()
            || pkg.window_opacity.is_some()
            || pkg.sidebar_edge_delay_ms.is_some()
            || pkg.sidebar_hide_delay_ms.is_some()
            || pkg.custom_font_family.is_some()
            || pkg.fallback_font_family.is_some();
        let merged = apply_package_settings(pkg, target_settings);
        if merged > 0 || has_scalar {
            merged.max(1)
        } else {
            0
        }
    } else {
        0
    };
    Ok(WebDavMergeStats {
        tags_synced: tags.len(),
        items_added,
        settings_applied,
        images_uploaded: 0,
        images_downloaded: 0,
    })
}

/// Applies a validated `ProfileBackupPackage` atomically into SQLite + `SettingsManager`.
pub fn apply_backup_package(
    pkg: ProfileBackupPackage,
    settings_mgr: &mut SettingsManager,
    db: &DatabaseService,
) -> Result<(usize, usize, usize), Box<dyn std::error::Error>> {
    let safe_reusable: Vec<SnippetItem> = pkg
        .reusable_snippets
        .iter()
        .filter(|sn| !sn.is_image())
        .cloned()
        .collect();
    let tag_count = pkg.custom_tags.len();
    let added_snippets = db.merge_backup_all_tx(
        &pkg.custom_tags,
        &pkg.pinned_and_tagged_snippets,
        &safe_reusable,
    )?;
    let merged_actions = apply_package_settings(pkg, &mut settings_mgr.settings);
    settings_mgr.save()?;

    Ok((tag_count, added_snippets, merged_actions))
}

pub fn import_package(
    file_path: &Path,
    settings_mgr: &mut SettingsManager,
    db: &DatabaseService,
) -> Result<(usize, usize, usize), Box<dyn std::error::Error>> {
    import_package_with_password(file_path, settings_mgr, db, None)
}

pub fn import_package_with_password(
    file_path: &Path,
    settings_mgr: &mut SettingsManager,
    db: &DatabaseService,
    password: Option<&str>,
) -> Result<(usize, usize, usize), Box<dyn std::error::Error>> {
    let pkg = read_and_decrypt_backup_package(file_path, password)?;
    apply_backup_package(pkg, settings_mgr, db)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_backup_roundtrip_includes_v5_tray_cursor_and_file_path_prefs() {
        let dir = std::env::temp_dir().join(format!(
            "copybox_backup_v5_prefs_{}",
            Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&dir).unwrap();
        let src_dir = dir.join("src");
        let dst_dir = dir.join("dst");
        fs::create_dir_all(&src_dir).unwrap();
        fs::create_dir_all(&dst_dir).unwrap();

        let mut src_mgr = SettingsManager::load_with_root(src_dir.clone());
        src_mgr.settings.show_tray_icon = false;
        src_mgr.settings.cursor_anchor = "CustomPosition".to_string();
        src_mgr.settings.cursor_custom_x = Some(1180);
        src_mgr.settings.cursor_custom_y = Some(260);
        src_mgr.settings.detect_text_file_paths = false;
        src_mgr.settings.lan_fixed_token = "Studio_Key-2026".to_string();
        src_mgr.settings.set_card_density("Compact");
        src_mgr.settings.minimal_ui_mode = true;
        src_mgr.settings.minimal_show_source_icon = false;
        src_mgr.settings.set_card_source_display_mode("Icon");
        src_mgr.settings.toggle_search_toolbar_button("pause_monitor");
        src_mgr.settings.toggle_search_toolbar_button("rich_mode");
        src_mgr.settings.set_builtin_category_label("text", "笔记");
        let custom_key = src_mgr
            .settings
            .upsert_custom_category(CustomCategoryDef {
                id: "c_wechat01".to_string(),
                name: "微信".to_string(),
                base_type: "all".to_string(),
                match_keywords: String::new(),
                match_apps: "WeChat".to_string(),
                match_tag: String::new(),
            })
            .unwrap();
        src_mgr.settings.font_size_percent = 125;
        src_mgr.settings.set_scale_mode(UiScaleMode::UiOnly);
        src_mgr.settings.resize_scales_ui = true;
        src_mgr.settings.double_tap_wake_mode = "DoubleV".to_string();
        src_mgr.settings.double_tap_interval_ms = 220;
        src_mgr.settings.vv_auto_erase_char = false;
        src_mgr.settings.mouse_wake_mode = "MiddleHold".to_string();
        src_mgr.settings.mouse_wake_hold_ms = 250;
        let src_db = DatabaseService::open(&src_dir).unwrap();

        let backup_file = dir.join("prefs.copybox.json");
        export_package(&backup_file, &src_mgr, &src_db).unwrap();

        let mut dst_mgr = SettingsManager::load_with_root(dst_dir.clone());
        assert!(dst_mgr.settings.show_tray_icon);
        assert!(dst_mgr.settings.detect_text_file_paths);
        assert!(dst_mgr.settings.lan_fixed_token.is_empty());
        let dst_db = DatabaseService::open(&dst_dir).unwrap();

        import_package(&backup_file, &mut dst_mgr, &dst_db).unwrap();
        assert!(!dst_mgr.settings.show_tray_icon);
        assert_eq!(dst_mgr.settings.cursor_anchor, "CustomPosition");
        assert_eq!(dst_mgr.settings.cursor_custom_pos(), Some((1180, 260)));
        assert!(!dst_mgr.settings.detect_text_file_paths);
        assert!(dst_mgr.settings.minimal_ui_mode);
        assert!(!dst_mgr.settings.minimal_show_source_icon);
        assert!(dst_mgr.settings.is_card_source_icon_mode());
        assert!(dst_mgr.settings.has_search_toolbar_button("pause_monitor"));
        assert!(dst_mgr.settings.has_search_toolbar_button("rich_mode"));
        assert_eq!(
            dst_mgr.settings.resolve_category_label("zh-CN", "text").as_deref(),
            Some("笔记")
        );
        assert!(dst_mgr.settings.is_category_visible(&custom_key));
        assert_eq!(
            dst_mgr.settings.resolve_category_label("zh-CN", &custom_key).as_deref(),
            Some("微信")
        );
        assert_eq!(dst_mgr.settings.font_size_percent, 125);
        assert_eq!(dst_mgr.settings.effective_scale_mode(), UiScaleMode::UiOnly);
        assert!(dst_mgr.settings.ui_scale_with_font);
        assert!(dst_mgr.settings.resize_scales_ui);
        assert_eq!(
            dst_mgr.settings.effective_double_tap_wake_mode(),
            crate::models::DoubleTapWakeMode::DoubleV
        );
        assert_eq!(dst_mgr.settings.double_tap_interval_ms, 220);
        assert!(!dst_mgr.settings.vv_auto_erase_char);
        assert_eq!(
            dst_mgr.settings.effective_mouse_wake_mode(),
            crate::models::MouseWakeMode::MiddleHold
        );
        assert_eq!(dst_mgr.settings.mouse_wake_hold_ms, 250);
        assert_eq!(dst_mgr.settings.lan_fixed_token, "Studio_Key-2026");
        assert_eq!(dst_mgr.settings.effective_card_density(), "Compact");

        // Legacy backup missing those fields must NOT clobber current user preferences
        let legacy_file = dir.join("legacy.json");
        fs::write(
            &legacy_file,
            r#"{"Version":"4.9.5","ExportedAt":"2026-01-01T00:00:00+08:00","CustomTags":[]}"#,
        )
        .unwrap();
        import_package(&legacy_file, &mut dst_mgr, &dst_db).unwrap();
        assert!(!dst_mgr.settings.show_tray_icon);
        assert_eq!(dst_mgr.settings.effective_tray_icon_mode(), "Hide");

        // Issue #38: HideWhenForeground roundtrips through profile backup cleanly
        src_mgr.settings.set_tray_icon_mode("HideWhenForeground");
        let bg_tray_file = dir.join("bg_tray.json");
        export_package(&bg_tray_file, &src_mgr, &src_db).unwrap();
        import_package(&bg_tray_file, &mut dst_mgr, &dst_db).unwrap();
        assert_eq!(
            dst_mgr.settings.effective_tray_icon_mode(),
            "HideWhenForeground"
        );
        assert!(dst_mgr.settings.show_tray_icon);
        // Restore legacy hidden state for remaining assertions below
        dst_mgr.settings.set_tray_icon_mode("Hide");
        assert!(!dst_mgr.settings.show_tray_icon);
        assert_eq!(dst_mgr.settings.cursor_anchor, "CustomPosition");
        assert_eq!(dst_mgr.settings.cursor_custom_pos(), Some((1180, 260)));
        assert!(!dst_mgr.settings.detect_text_file_paths);
        assert!(dst_mgr.settings.minimal_ui_mode);
        assert!(!dst_mgr.settings.minimal_show_source_icon);
        assert!(dst_mgr.settings.is_card_source_icon_mode());
        assert!(dst_mgr.settings.has_search_toolbar_button("pause_monitor"));
        assert!(dst_mgr.settings.has_search_toolbar_button("rich_mode"));
        assert_eq!(
            dst_mgr.settings.resolve_category_label("zh-CN", "text").as_deref(),
            Some("笔记")
        );
        assert!(dst_mgr.settings.is_category_visible(&custom_key));
        assert_eq!(
            dst_mgr.settings.resolve_category_label("zh-CN", &custom_key).as_deref(),
            Some("微信")
        );
        assert_eq!(dst_mgr.settings.font_size_percent, 125);
        assert_eq!(dst_mgr.settings.effective_scale_mode(), UiScaleMode::UiOnly);
        assert!(dst_mgr.settings.resize_scales_ui);
        assert_eq!(
            dst_mgr.settings.effective_double_tap_wake_mode(),
            crate::models::DoubleTapWakeMode::DoubleV
        );
        assert_eq!(dst_mgr.settings.double_tap_interval_ms, 220);
        assert!(!dst_mgr.settings.vv_auto_erase_char);
        assert_eq!(
            dst_mgr.settings.effective_mouse_wake_mode(),
            crate::models::MouseWakeMode::MiddleHold
        );
        assert_eq!(dst_mgr.settings.mouse_wake_hold_ms, 250);
        assert_eq!(dst_mgr.settings.lan_fixed_token, "Studio_Key-2026");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_profile_backup_minimal_rail_three_states_and_nested_null_recovery() {
        let dir = std::env::temp_dir().join(format!(
            "copybox_minrail_bak_{}",
            uuid::Uuid::new_v4().simple()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        // 1. Recursive null stripping survives nested null fields inside CustomCategories without corrupting settings
        let mut nested_val: serde_json::Value = serde_json::from_str(
            r#"{"MinimalRailCategories":null,"CustomCategories":[{"Id":"c1","Name":"工作","MatchApps":null}]}"#,
        )
        .unwrap();
        crate::settings::strip_json_nulls_recursive(&mut nested_val);
        let parsed: crate::models::AppSettings = serde_json::from_value(nested_val).unwrap();
        assert_eq!(parsed.minimal_rail_categories, vec!["image", "file"]);
        assert_eq!(parsed.custom_categories.len(), 1);
        assert_eq!(parsed.custom_categories[0].name, "工作");

        // 2. Explicit empty minimal_rail_categories round-trips as [] (not reset to defaults),
        //    and legacy backup missing minimal_rail_categories preserves local pinned custom categories
        let src_dir = dir.join("src");
        let dst_dir = dir.join("dst");
        fs::create_dir_all(&src_dir).unwrap();
        fs::create_dir_all(&dst_dir).unwrap();
        let mut src_mgr = SettingsManager::load_with_root(src_dir.clone());
        let src_db = DatabaseService::open(&src_dir).unwrap();
        src_mgr.settings.minimal_rail_categories.clear();
        let empty_bak = dir.join("empty_rail.json");
        export_package(&empty_bak, &src_mgr, &src_db).unwrap();

        let mut dst_mgr = SettingsManager::load_with_root(dst_dir.clone());
        let dst_db = DatabaseService::open(&dst_dir).unwrap();
        let local_cc_key = dst_mgr
            .settings
            .upsert_custom_category(crate::models::CustomCategoryDef {
                id: "c_keep".to_string(),
                name: "保留分类".to_string(),
                ..Default::default()
            })
            .unwrap();
        dst_mgr.settings.minimal_rail_categories = vec![local_cc_key.clone()];

        // Legacy backup with different custom_categories and no MinimalRailCategories must keep local_cc_key!
        let legacy_bak = dir.join("legacy_other_cc.json");
        fs::write(
            &legacy_bak,
            r#"{"Version":"5.2.0","ExportedAt":"2026-12-25T00:00:00+08:00","CustomTags":[],"CustomCategories":[{"Id":"c_other","Name":"其他"}]}"#,
        )
        .unwrap();
        import_package(&legacy_bak, &mut dst_mgr, &dst_db).unwrap();
        assert!(dst_mgr.settings.find_custom_category(&local_cc_key).is_some());
        assert!(dst_mgr.settings.is_minimal_rail_category(&local_cc_key));

        // Explicit empty backup clears minimal_rail_categories to []
        import_package(&empty_bak, &mut dst_mgr, &dst_db).unwrap();
        assert!(dst_mgr.settings.minimal_rail_categories.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }
}
