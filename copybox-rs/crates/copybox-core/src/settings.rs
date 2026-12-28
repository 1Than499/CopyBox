use std::fs;
use std::path::{Path, PathBuf};

use crate::models::AppSettings;

pub fn get_app_root_directory() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if dir.exists() {
                return dir.to_path_buf();
            }
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn get_local_app_data_dir() -> PathBuf {
    #[cfg(windows)]
    {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(get_app_root_directory)
    }
    #[cfg(not(windows))]
    {
        resolve_xdg_data_dir(
            std::env::var_os("XDG_DATA_HOME").as_deref(),
            std::env::var_os("HOME").as_deref(),
        )
        .unwrap_or_else(get_app_root_directory)
    }
}

#[cfg(any(not(windows), test))]
fn resolve_xdg_data_dir(
    xdg_data_home: Option<&std::ffi::OsStr>,
    home: Option<&std::ffi::OsStr>,
) -> Option<PathBuf> {
    if let Some(v) = xdg_data_home.filter(|s| !s.is_empty()) {
        return Some(PathBuf::from(v));
    }
    home.filter(|s| !s.is_empty())
        .map(|h| PathBuf::from(h).join(".local").join("share"))
}

#[cfg(any(not(windows), test))]
fn resolve_xdg_config_dir(
    xdg_config_home: Option<&std::ffi::OsStr>,
    home: Option<&std::ffi::OsStr>,
) -> Option<PathBuf> {
    if let Some(v) = xdg_config_home.filter(|s| !s.is_empty()) {
        return Some(PathBuf::from(v).join("copybox"));
    }
    home.filter(|s| !s.is_empty())
        .map(|h| PathBuf::from(h).join(".config").join("copybox"))
}

pub fn get_user_config_dir() -> PathBuf {
    #[cfg(windows)]
    {
        get_local_app_data_dir().join("CopyBox")
    }
    #[cfg(not(windows))]
    {
        resolve_xdg_config_dir(
            std::env::var_os("XDG_CONFIG_HOME").as_deref(),
            std::env::var_os("HOME").as_deref(),
        )
        .unwrap_or_else(get_app_root_directory)
    }
}

/// Resolves the startup root directory for Linux: portable next to executable ONLY when
/// `portable.flag` exists, otherwise following XDG config directory (`~/.config/copybox`).
pub fn resolve_linux_app_root_for_startup(exe_dir: &Path) -> PathBuf {
    if exe_dir.join("portable.flag").exists() {
        return exe_dir.to_path_buf();
    }
    get_user_config_dir()
}

pub fn get_default_storage_path_for(app_root: &Path) -> PathBuf {
    let test_file = app_root.join(format!(".write_test_{}.tmp", std::process::id()));
    if fs::write(&test_file, b"ok").is_ok() {
        let _ = fs::remove_file(&test_file);
        return app_root.to_path_buf();
    }
    #[cfg(windows)]
    {
        get_local_app_data_dir().join("CopyBox").join("Data")
    }
    #[cfg(not(windows))]
    {
        get_local_app_data_dir().join("copybox")
    }
}

fn normalize_path_str(p: &str) -> String {
    #[cfg(windows)]
    {
        p.trim_end_matches(['\\', '/']).to_ascii_lowercase()
    }
    #[cfg(not(windows))]
    {
        p.trim_end_matches('/').to_string()
    }
}

pub struct SettingsManager {
    app_root: PathBuf,
    pub settings: AppSettings,
}

impl SettingsManager {
    pub fn load_default() -> Self {
        Self::load_with_root(get_app_root_directory())
    }

    pub fn load_with_root(app_root: PathBuf) -> Self {
        let settings = load_settings_from_root(&app_root);
        let mut mgr = Self { app_root, settings };
        mgr.ensure_storage_directory_ready();
        mgr
    }

    pub fn portable_config_path(&self) -> PathBuf {
        self.app_root.join("settings.json")
    }

    pub fn storage_dir(&self) -> PathBuf {
        PathBuf::from(&self.settings.storage_directory)
    }

    pub fn ensure_storage_directory_ready(&mut self) {
        if self.settings.follow_app_directory || self.settings.storage_directory.trim().is_empty() {
            let def = get_default_storage_path_for(&self.app_root);
            self.settings.storage_directory = def.to_string_lossy().into_owned();
        }
        let dir = PathBuf::from(&self.settings.storage_directory);
        let _ = fs::create_dir_all(&dir);
        let _ = fs::create_dir_all(dir.join("images"));
    }

    pub fn save(&self) -> std::io::Result<()> {
        self.settings_sanitize_write(&self.portable_config_path())
    }

    fn settings_sanitize_write(&self, target: &Path) -> std::io::Result<()> {
        let mut copy = self.settings.clone();
        copy.sanitize();
        let json = serde_json::to_string_pretty(&copy)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;

        if write_text_file_atomic(target, &json).is_ok() {
            return Ok(());
        }
        // Only fall back to %LOCALAPPDATA% when the target directory itself is not writable;
        // if target already exists and was merely transiently locked, surface the error instead of
        // silently writing to a shadow location that next startup would ignore.
        if target.exists() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "settings.json locked by another process",
            ));
        }
        let fallback = get_user_config_dir().join("settings.json");
        write_text_file_atomic(&fallback, &json)
    }

    pub fn set_follow_app_directory(&mut self, follow: bool, migrate: bool) -> bool {
        self.settings.follow_app_directory = follow;
        if follow {
            let app_storage = get_default_storage_path_for(&self.app_root);
            let app_storage_str = app_storage.to_string_lossy().into_owned();
            if normalize_path_str(&app_storage_str) != normalize_path_str(&self.settings.storage_directory) {
                return self.update_storage_directory(&app_storage_str, migrate);
            }
        }
        let _ = self.save();
        false
    }

    pub fn update_storage_directory(&mut self, new_path: &str, migrate: bool) -> bool {
        let trimmed = new_path.trim().trim_end_matches(['\\', '/']);
        if trimmed.is_empty() {
            return false;
        }
        let old_dir = self.settings.storage_directory.trim().trim_end_matches(['\\', '/']).to_string();
        if normalize_path_str(trimmed) == normalize_path_str(&old_dir) {
            return false;
        }

        let new_pb = PathBuf::from(trimmed);
        if fs::create_dir_all(&new_pb).is_err() {
            return false;
        }
        let _ = fs::create_dir_all(new_pb.join("images"));

        if migrate && !old_dir.is_empty() {
            try_migrate_directory_contents(Path::new(&old_dir), &new_pb);
        }

        self.settings.storage_directory = trimmed.to_string();
        let _ = self.save();
        true
    }
}

pub fn strip_json_nulls_recursive(val: &mut serde_json::Value) {
    match val {
        serde_json::Value::Object(map) => {
            map.retain(|_, v| !v.is_null());
            for v in map.values_mut() {
                strip_json_nulls_recursive(v);
            }
        }
        serde_json::Value::Array(arr) => {
            for v in arr.iter_mut() {
                strip_json_nulls_recursive(v);
            }
        }
        _ => {}
    }
}

fn load_settings_from_root(app_root: &Path) -> AppSettings {
    let local_config = app_root.join("settings.json");
    let legacy_copybox_cfg = get_user_config_dir().join("settings.json");
    let legacy_clipvault_cfg = get_local_app_data_dir().join("ClipVault").join("settings.json");
    let legacy_data_1 = get_local_app_data_dir().join("CopyBox").join("Data");
    let legacy_data_2 = get_local_app_data_dir().join("ClipVault").join("Data");

    let (target_file, loaded_from_legacy) = if local_config.exists() {
        (local_config.clone(), false)
    } else if legacy_copybox_cfg.exists() {
        (legacy_copybox_cfg, true)
    } else if legacy_clipvault_cfg.exists() {
        (legacy_clipvault_cfg, true)
    } else {
        (local_config.clone(), false)
    };

    if target_file.exists() {
        if let Ok(raw_json) = fs::read_to_string(&target_file) {
            // Strip optional UTF-8 BOM from C# files
            let json = raw_json.trim_start_matches('\u{feff}');
            // Tolerate legacy / hand-edited explicit `null` top-level fields by stripping nulls before deserializing
            let parsed_val = serde_json::from_str::<serde_json::Value>(json).ok();
            let has_follow_prop = parsed_val
                .as_ref()
                .and_then(|v| v.as_object().map(|o| o.contains_key("FollowAppDirectory")))
                .unwrap_or(false);
            let parsed_settings = if let Some(mut val) = parsed_val {
                strip_json_nulls_recursive(&mut val);
                serde_json::from_value::<AppSettings>(val).ok()
            } else {
                serde_json::from_str::<AppSettings>(json).ok()
            };
            if let Some(mut settings) = parsed_settings {
                settings.sanitize();
                settings.portable_mode = true;

                let default_root = get_default_storage_path_for(app_root);
                let default_root_str = default_root.to_string_lossy().into_owned();
                let original_dir = settings.storage_directory.clone();

                let norm_orig = normalize_path_str(&original_dir);
                let is_legacy_default = !original_dir.trim().is_empty()
                    && (norm_orig == normalize_path_str(&legacy_data_1.to_string_lossy())
                        || norm_orig == normalize_path_str(&legacy_data_2.to_string_lossy()));

                if !has_follow_prop {
                    let is_same_root = original_dir.trim().is_empty()
                        || norm_orig == normalize_path_str(&default_root_str);
                    let orig_has_db = Path::new(&original_dir).join("clipboard.db").exists()
                        || Path::new(&original_dir).join("clipvault.db").exists();
                    let root_has_db = app_root.join("clipboard.db").exists()
                        || app_root.join("clipvault.db").exists();
                    let moved_portable = !original_dir.trim().is_empty()
                        && !is_legacy_default
                        && !orig_has_db
                        && root_has_db;
                    settings.follow_app_directory = is_same_root || is_legacy_default || moved_portable;
                }

                if settings.follow_app_directory {
                    if loaded_from_legacy && is_legacy_default {
                        try_migrate_directory_contents(Path::new(&original_dir), &default_root);
                    }
                    settings.storage_directory = default_root_str.clone();

                    if !settings.custom_background_image_path.trim().is_empty()
                        && !Path::new(&settings.custom_background_image_path).exists()
                    {
                        if let Some(fname) = Path::new(&settings.custom_background_image_path).file_name() {
                            let candidate = default_root.join("Wallpapers").join(fname);
                            if candidate.exists() {
                                settings.custom_background_image_path =
                                    candidate.to_string_lossy().into_owned();
                            }
                        }
                    }
                } else if settings.storage_directory.trim().is_empty() {
                    settings.follow_app_directory = true;
                    settings.storage_directory = default_root_str;
                }

                let path_updated = normalize_path_str(&original_dir)
                    != normalize_path_str(&settings.storage_directory);
                if loaded_from_legacy || !has_follow_prop || path_updated {
                    if let Ok(out) = serde_json::to_string_pretty(&settings) {
                        let _ = write_text_file_atomic(&local_config, &out);
                    }
                }
                return settings;
            } else {
                // Never silently destroy a corrupted settings.json — preserve a .corrupt.bak copy first!
                let bak = target_file.with_extension("json.corrupt.bak");
                let _ = fs::copy(&target_file, &bak);
            }
        }
    }

    let mut default_settings = AppSettings::default();
    let default_root = get_default_storage_path_for(app_root);
    default_settings.storage_directory = default_root.to_string_lossy().into_owned();
    if legacy_data_1.exists() {
        try_migrate_directory_contents(&legacy_data_1, &default_root);
    }
    if let Ok(out) = serde_json::to_string_pretty(&default_settings) {
        let _ = write_text_file_atomic(&local_config, &out);
    }
    default_settings
}

fn write_text_file_atomic(path: &Path, content: &str) -> std::io::Result<()> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};
    static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let stem = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("settings.json");
    let tmp = path.with_file_name(format!("{stem}.{pid}.{seq}.tmp"));

    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(content.as_bytes())?;
        let _ = f.sync_all();
    }

    let mut last_err = None;
    for attempt in 0..4 {
        match fs::rename(&tmp, path) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = Some(e);
                if attempt < 3 {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
            }
        }
    }
    let _ = fs::remove_file(&tmp);
    Err(last_err.unwrap_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::Other, "atomic rename failed")
    }))
}

pub fn try_migrate_directory_contents(old_path: &Path, new_path: &Path) {
    if !old_path.exists() {
        return;
    }
    if normalize_path_str(&old_path.to_string_lossy())
        == normalize_path_str(&new_path.to_string_lossy())
    {
        return;
    }
    let _ = fs::create_dir_all(new_path);

    let copy_db_with_wal = |src: &Path, dst: &Path| {
        if fs::copy(src, dst).is_ok() {
            let mut src_wal = src.as_os_str().to_os_string();
            src_wal.push("-wal");
            let src_wal_p = PathBuf::from(src_wal);
            if src_wal_p.exists() {
                let mut dst_wal = dst.as_os_str().to_os_string();
                dst_wal.push("-wal");
                let _ = fs::copy(&src_wal_p, PathBuf::from(dst_wal));
            }
        }
    };

    let old_db = old_path.join("clipboard.db");
    let new_db = new_path.join("clipboard.db");
    let new_alias = new_path.join("clipvault.db");
    if old_db.exists() && !new_db.exists() && !new_alias.exists() {
        copy_db_with_wal(&old_db, &new_db);
    }

    let old_alias = old_path.join("clipvault.db");
    if old_alias.exists() && !new_db.exists() && !new_alias.exists() {
        copy_db_with_wal(&old_alias, &new_alias);
    }

    let old_images = old_path.join("images");
    let new_images = new_path.join("images");
    if old_images.is_dir() {
        let _ = fs::create_dir_all(&new_images);
        if let Ok(entries) = fs::read_dir(&old_images) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() {
                    if let Some(name) = p.file_name() {
                        let dest = new_images.join(name);
                        if !dest.exists() {
                            let _ = fs::copy(&p, &dest);
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    #[test]
    fn test_xdg_dirs_and_linux_startup_root_resolution() {
        assert_eq!(
            resolve_xdg_data_dir(Some(OsStr::new("/custom/data")), Some(OsStr::new("/home/u"))),
            Some(PathBuf::from("/custom/data"))
        );
        assert_eq!(
            resolve_xdg_data_dir(Some(OsStr::new("")), Some(OsStr::new("/home/u"))),
            Some(PathBuf::from("/home/u/.local/share"))
        );
        assert_eq!(
            resolve_xdg_config_dir(Some(OsStr::new("/custom/cfg")), Some(OsStr::new("/home/u"))),
            Some(PathBuf::from("/custom/cfg/copybox"))
        );
        assert_eq!(
            resolve_xdg_config_dir(None, Some(OsStr::new("/home/u"))),
            Some(PathBuf::from("/home/u/.config/copybox"))
        );
        assert_eq!(resolve_xdg_config_dir(None, None), None);

        let tmp = std::env::temp_dir().join(format!("copybox_linux_root_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        // Without portable.flag -> resolves to user config dir
        assert_eq!(resolve_linux_app_root_for_startup(&tmp), get_user_config_dir());

        // With portable.flag -> stays strictly in exe_dir
        fs::write(tmp.join("portable.flag"), b"").unwrap();
        assert_eq!(resolve_linux_app_root_for_startup(&tmp), tmp);

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_normalize_path_str_platform_case_semantics() {
        #[cfg(windows)]
        {
            assert_eq!(
                normalize_path_str(r"D:\Data\CopyBox\"),
                normalize_path_str(r"d:\data\copybox")
            );
            assert_eq!(normalize_path_str("D:/Data/CopyBox/"), "d:/data/copybox");
        }
        #[cfg(not(windows))]
        {
            assert_eq!(normalize_path_str("/home/User/CopyBox/"), "/home/User/CopyBox");
            assert_ne!(
                normalize_path_str("/home/User/CopyBox"),
                normalize_path_str("/home/user/copybox")
            );
        }
    }
}
