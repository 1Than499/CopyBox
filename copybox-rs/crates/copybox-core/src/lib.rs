pub const APP_VERSION: &str = "5.2.5";
/// User-facing display version shown in UI badges, Settings, and Tray header.
pub const APP_DISPLAY_VERSION: &str = "5.2.5";
pub const GITHUB_REPO_URL: &str = "https://github.com/1Than499/CopyBox";
pub const GITHUB_RELEASES_URL: &str = "https://github.com/1Than499/CopyBox/releases";

pub mod auto_rules;
pub mod card_meta;
pub mod database;
pub mod ditto_import;
pub mod expander;
pub mod full_data_backup;
pub mod hotkeys;
pub mod i18n;
pub mod lan_crypto;
pub mod lan_sync;
pub mod macros;
pub mod models;
pub mod pinyin_search;
pub mod profile_backup;
pub mod qrcode;
pub mod queue;
pub mod quick_share;
pub mod rich_compress;
pub mod sensitive;
pub mod settings;
pub mod text_transform;
pub mod theme;
pub mod update_pkg;
pub mod updater;
pub mod webdav;

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::fs;
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::path::Path;
    use std::sync::Arc;

    use super::*;
    use crate::database::DatabaseService;
    use crate::models::ClipboardItem;
    use crate::settings::SettingsManager;

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "copybox_core_test_{tag}_{}",
            uuid::Uuid::new_v4().simple()
        ));
        let _ = fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn test_template_macros_and_inputs() {
        let tpl = "将 {{input:语言}} 重写为 {{input:风格=优雅}} 版本: {{clipboard}} ({{year}})";
        assert!(macros::contains_macro(tpl));
        let prompts = macros::extract_input_prompts(tpl);
        assert_eq!(prompts.len(), 2);
        assert_eq!(prompts[0].key, "语言");
        assert_eq!(prompts[1].key, "风格");
        assert_eq!(prompts[1].default_value, "优雅");

        let mut map = HashMap::new();
        map.insert("语言".to_string(), "Rust".to_string());
        let expanded = macros::expand_macros(tpl, Some("fn main() {}"), Some(&map), "zh-CN");
        assert!(expanded.starts_with("将 Rust 重写为 优雅 版本: fn main() {} (20"));

        // Self-reference guard
        let self_ref = "prefix {{clipboard}}";
        let out = macros::expand_macros(self_ref, Some(self_ref), None, "zh-CN");
        assert_eq!(out, "prefix ");
    }

    #[test]
    fn test_sensitive_data_all_6_categories() {
        let key_res = sensitive::inspect_and_mask("sk-proj1234567890abcdef");
        assert!(key_res.is_sensitive);
        assert_eq!(key_res.badge_key, "MaskTagApiKey");
        assert!(key_res.masked_text.contains("••••••••"));

        let pwd_res = sensitive::inspect_and_mask("password=MySecret1234");
        assert!(pwd_res.is_sensitive);
        assert_eq!(pwd_res.badge_key, "MaskTagPassword");

        let id_res = sensitive::inspect_and_mask("身份证 11010119900101123X");
        assert!(id_res.is_sensitive);
        assert_eq!(id_res.badge_key, "MaskTagIdCard");
        assert!(id_res.masked_text.contains("110101••••••••123X"));

        let bank_res = sensitive::inspect_and_mask("6222 0210 0112 3456 789");
        assert!(bank_res.is_sensitive);
        assert_eq!(bank_res.badge_key, "MaskTagBankCard");

        let phone_res = sensitive::inspect_and_mask("联系 13812345678 即可");
        assert!(phone_res.is_sensitive);
        assert_eq!(phone_res.badge_key, "MaskTagPhone");
        assert!(phone_res.masked_text.contains("138••••5678"));
    }

    #[test]
    fn test_card_meta_and_code_tokens() {
        assert_eq!(
            card_meta::parse_color_swatch("#3B82F6"),
            Some(theme::Rgba::new(0x3B, 0x82, 0xF6, 255))
        );
        assert_eq!(
            card_meta::parse_color_swatch("rgba(16, 185, 129, 0.5)"),
            Some(theme::Rgba::new(16, 185, 129, 128))
        );
        assert_eq!(
            card_meta::extract_single_line_url("https://github.com/1Than499/CopyBox"),
            Some("https://github.com/1Than499/CopyBox".to_string())
        );
        let raw_json = r#"{"app":"CopyBox","ver":"4.0.0"}"#;
        assert!(card_meta::is_valid_json_container(raw_json));
        assert!(card_meta::try_format_json(raw_json).unwrap().contains('\n'));
        assert_eq!(
            card_meta::normalize_plain_text("  hello  \r\n\r\n\r\n  world \t \r\n"),
            "hello\n\n  world"
        );
        let toks = card_meta::tokenize_code_preview(raw_json);
        assert!(toks.iter().any(|t| t.kind == card_meta::CodeTokenKind::Key));

        // File metadata, size formatting & missing detection
        assert_eq!(card_meta::format_file_size(512), "512 B");
        assert_eq!(card_meta::format_file_size(2048), "2.0 KB");
        assert_eq!(card_meta::format_file_size(3 * 1024 * 1024), "3.0 MB");
        let tmp = temp_dir("file_meta");
        let sample_f = tmp.join("report_2026.pdf");
        fs::write(&sample_f, vec![0u8; 4096]).unwrap();
        let missing_f = tmp.join("deleted_old.zip");
        let content = format!(
            "{}\r\n{}\r\n{}",
            sample_f.display(),
            tmp.display(),
            missing_f.display()
        );
        let fm = card_meta::inspect_file_paths(&content, 8).expect("file meta");
        assert_eq!(fm.total_count, 3);
        assert_eq!(fm.existing_count, 2);
        assert_eq!(fm.first.name, "report_2026.pdf");
        assert_eq!(fm.first.ext_upper, "PDF");
        assert!(!fm.first.is_dir);
        assert!(fm.entries[1].is_dir);
        assert!(!fm.entries[2].exists);
        assert_eq!(fm.total_size_bytes, Some(4096));
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_theme_opacity_normalization_and_alphas() {
        assert!((theme::normalize_window_opacity(0.0) - 0.0).abs() < 1e-9);
        assert!((theme::normalize_window_opacity(0.05) - 0.05).abs() < 1e-9);
        assert!((theme::normalize_window_opacity(1.0) - 1.0).abs() < 1e-9);
        assert!((theme::normalize_window_opacity(-0.5) - 1.0).abs() < 1e-9);
        assert!((theme::normalize_window_opacity(f64::NAN) - 1.0).abs() < 1e-9);
        let a = theme::compute_alphas("Default", 1.0);
        assert_eq!(a.canvas_alpha, 255);
        assert_eq!(a.header_alpha, 255);
        assert_eq!(a.card_alpha, 255);
        let a_mica = theme::compute_alphas("Mica", 1.0);
        assert_eq!(a_mica.canvas_alpha, 230);
        // At 75% transparency (op=0.25), background layers are genuinely translucent (>0 for hit-test, <100)
        let a_tr = theme::compute_alphas("Default", 0.25);
        assert!(a_tr.canvas_alpha >= 30 && a_tr.canvas_alpha <= 60);
        assert!(a_tr.card_alpha > a_tr.canvas_alpha && a_tr.card_alpha <= 95);
        // At 100% transparency (op=0.0), canvas keeps alpha=1 to prevent ULW click-through
        let a_zero = theme::compute_alphas("Default", 0.0);
        assert_eq!(a_zero.canvas_alpha, 1);
        assert_eq!(a_zero.header_alpha, 0);
        assert_eq!(a_zero.card_alpha, 0);
        // Strictly monotonic across 0.5 -> 0.25 -> 0.1 -> 0.0
        let a50 = theme::compute_alphas("Default", 0.5);
        let a10 = theme::compute_alphas("Default", 0.1);
        assert!(a50.canvas_alpha > a_tr.canvas_alpha && a_tr.canvas_alpha > a10.canvas_alpha && a10.canvas_alpha > a_zero.canvas_alpha);
        assert!(a50.card_alpha > a_tr.card_alpha && a_tr.card_alpha > a10.card_alpha && a10.card_alpha > a_zero.card_alpha);
    }

    #[test]
    fn test_database_dedup_prune_backup_and_v39_compat() {
        let dir = temp_dir("db");
        let db = DatabaseService::open(&dir).expect("open db");

        // Custom tag + protected item + ordinary items
        assert!(db.add_custom_tag("常用", "#").unwrap());
        let mut pinned = ClipboardItem {
            item_type: "Text".to_string(),
            content: "Pinned secret snippet".to_string(),
            summary: "Pinned".to_string(),
            is_pinned: true,
            sha256: lan_crypto::sha256_hex(b"Pinned secret snippet"),
            ..Default::default()
        };
        db.insert_item(&mut pinned).unwrap();

        let mut tagged = ClipboardItem {
            item_type: "Text".to_string(),
            content: "Hi {{input:Name}}!".to_string(),
            summary: "Template".to_string(),
            custom_tag: "常用".to_string(),
            sha256: lan_crypto::sha256_hex(b"Hi {{input:Name}}!"),
            ..Default::default()
        };
        db.insert_item(&mut tagged).unwrap();

        for i in 0..5 {
            let text = format!("ordinary item {i}");
            let mut it = ClipboardItem {
                item_type: "Text".to_string(),
                content: text.clone(),
                summary: text.clone(),
                sha256: lan_crypto::sha256_hex(text.as_bytes()),
                ..Default::default()
            };
            db.insert_item(&mut it).unwrap();
        }

        // Duplicate promotion keeps CustomTag
        let promoted = db
            .promote_duplicate_by_hash(&tagged.sha256, "VS Code", "Code.exe")
            .unwrap()
            .expect("promoted");
        assert_eq!(promoted.custom_tag, "常用");
        assert_eq!(promoted.source_app, "VS Code");

        // Prune keeping only 2 non-protected items; pinned & tagged MUST survive!
        let pruned = db.prune_old_items_and_orphan_images(2).unwrap();
        assert!(pruned >= 3);
        let remaining = db.get_recent_items("", "all", 100).unwrap();
        assert!(remaining.iter().any(|x| x.is_pinned));
        assert!(remaining.iter().any(|x| x.custom_tag == "常用"));

        // Backup export & merge import into fresh dir
        let mgr = SettingsManager::load_with_root(dir.clone());
        let pkg_path = dir.join("export.copybox.json");
        let (tc, sc, _) = profile_backup::export_package(&pkg_path, &mgr, &db).unwrap();
        assert_eq!(tc, 1);
        assert!(sc >= 2);

        let dir2 = temp_dir("db_import");
        let db2 = DatabaseService::open(&dir2).unwrap();
        let mut mgr2 = SettingsManager::load_with_root(dir2.clone());
        let (itc, isc, _) = profile_backup::import_package(&pkg_path, &mut mgr2, &db2).unwrap();
        assert_eq!(itc, 1);
        assert!(isc >= 2);

        // Real v3.9.0 settings.json & clipboard.db compatibility check (if present on machine)
        let real_settings = Path::new(r"D:\bank\publish\settings.json");
        if real_settings.exists() {
            let compat_dir = temp_dir("v39_compat");
            fs::copy(real_settings, compat_dir.join("settings.json")).unwrap();
            let real_db = Path::new(r"D:\bank\publish\clipboard.db");
            if real_db.exists() {
                fs::copy(real_db, compat_dir.join("clipboard.db")).unwrap();
            }
            let compat_mgr = SettingsManager::load_with_root(compat_dir.clone());
            assert!((0.0..=1.0).contains(&compat_mgr.settings.window_opacity));
            let compat_db = DatabaseService::open(&compat_dir).unwrap();
            let items = compat_db.get_recent_items("", "all", 50).unwrap();
            assert!(!items.is_empty());
            let _ = fs::remove_dir_all(&compat_dir);
        }

        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&dir2);
    }

    #[test]
    fn test_v49_settings_compat_and_in_place_card_update() {
        // Legacy settings.json missing all v4.9.0 fields must deserialize cleanly with sensible defaults
        let legacy_json = r#"{"WindowMode":"Sidebar","Language":"zh-CN","ThemeMode":"Dark"}"#;
        let mut s: models::AppSettings = serde_json::from_str(legacy_json).expect("legacy json");
        assert!(s.is_sidebar_mode());
        assert_eq!(s.cursor_panel_style, "Compact");
        assert_eq!(s.cursor_anchor, "NearCursor");
        assert!(s.prefer_text_caret);
        assert!(!s.auto_focus_search_on_open);
        assert!(s.enable_window_animations);
        assert_eq!(s.sidebar_width_dip, 360);
        assert_eq!(s.centered_width_dip, 860);
        assert_eq!(s.centered_height_dip, 580);
        assert_eq!(s.cursor_compact_width_dip, 360);
        assert_eq!(s.cursor_compact_height_dip, 560);
        assert_eq!(s.cursor_wide_width_dip, 780);
        assert_eq!(s.cursor_wide_height_dip, 500);

        s.window_mode = "Cursor".to_string();
        assert!(s.is_cursor_mode());
        assert!(s.uses_compact_layout());
        s.cursor_panel_style = "Wide".to_string();
        assert!(s.uses_wide_layout());
        s.sidebar_width_dip = 480;
        s.cursor_wide_width_dip = 1040;
        s.reset_window_sizes();
        assert_eq!(s.sidebar_width_dip, 360);
        assert_eq!(s.cursor_wide_width_dip, 780);

        // In-place card content & summary edit preserves IsPinned and CustomTag
        let dir = temp_dir("v49_edit");
        let db = DatabaseService::open(&dir).unwrap();
        let _ = db.add_custom_tag("开发", "#");
        let mut it = ClipboardItem {
            item_type: "Text".to_string(),
            content: "old draft".to_string(),
            summary: "old draft".to_string(),
            is_pinned: true,
            custom_tag: "开发".to_string(),
            sha256: lan_crypto::sha256_hex(b"old draft"),
            ..Default::default()
        };
        let id = db.insert_item(&mut it).unwrap();
        let new_content = "{\n  \"env\": \"prod\"\n}";
        let new_sha = lan_crypto::sha256_hex(new_content.as_bytes());
        assert!(db
            .update_item_content_and_summary(id, "Code", new_content, "生产环境配置", &new_sha)
            .unwrap());
        let fetched = db.get_item_by_id(id).unwrap().unwrap();
        assert_eq!(fetched.item_type, "Code");
        assert_eq!(fetched.content, new_content);
        assert_eq!(fetched.summary, "生产环境配置");
        assert_eq!(fetched.sha256, new_sha);
        assert!(fetched.is_pinned);
        assert_eq!(fetched.custom_tag, "开发");
        // Search matches custom summary title too
        let matched = db.get_recent_items("生产环境", "all", 10).unwrap();
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0].id, id);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_card_reorder_persistence_and_filtered_subset() {
        let dir = temp_dir("v49_reorder");
        let db = DatabaseService::open(&dir).unwrap();
        // Clear seeded items for clean ordering assertions
        let _ = db.clear_all();

        let make_item = |itype: &str, text: &str, pinned: bool| ClipboardItem {
            item_type: itype.to_string(),
            content: text.to_string(),
            summary: text.to_string(),
            is_pinned: pinned,
            sha256: lan_crypto::sha256_hex(text.as_bytes()),
            ..Default::default()
        };

        let mut p1 = make_item("Text", "pin-1", true);
        let mut p2 = make_item("Text", "pin-2", true);
        let mut t1 = make_item("Text", "text-1", false);
        let mut c1 = make_item("Code", "code-1", false);
        let mut t2 = make_item("Text", "text-2", false);
        let mut t3 = make_item("Text", "text-3", false);
        let p1_id = db.insert_item(&mut p1).unwrap();
        let p2_id = db.insert_item(&mut p2).unwrap();
        let t1_id = db.insert_item(&mut t1).unwrap();
        let c1_id = db.insert_item(&mut c1).unwrap();
        let t2_id = db.insert_item(&mut t2).unwrap();
        let t3_id = db.insert_item(&mut t3).unwrap();

        // Initial order: pinned newest-first [p2, p1], then unpinned newest-first [t3, t2, c1, t1]
        let initial: Vec<i64> = db
            .get_recent_items("", "all", 20)
            .unwrap()
            .into_iter()
            .map(|x| x.id)
            .collect();
        assert_eq!(initial, vec![p2_id, p1_id, t3_id, t2_id, c1_id, t1_id]);

        // 1. Reorder pinned cards: [p1, p2]
        assert!(db.reorder_items_order(&[p1_id, p2_id]).unwrap());
        // 2. Reorder only Text unpinned subset [t1, t3, t2] while Code card c1 is hidden!
        assert!(db.reorder_items_order(&[t1_id, t3_id, t2_id]).unwrap());

        // Verify filtered Text view order and full All view (c1 keeps its original slot!)
        let text_only: Vec<i64> = db
            .get_recent_items("", "Text", 20)
            .unwrap()
            .into_iter()
            .map(|x| x.id)
            .collect();
        assert_eq!(text_only, vec![p1_id, p2_id, t1_id, t3_id, t2_id]);

        let all_after: Vec<i64> = db
            .get_recent_items("", "all", 20)
            .unwrap()
            .into_iter()
            .map(|x| x.id)
            .collect();
        assert_eq!(all_after, vec![p1_id, p2_id, t1_id, t3_id, c1_id, t2_id]);

        // 3. Persistence across DB reopen + brand new copy still lands at top of unpinned
        drop(db);
        let db2 = DatabaseService::open(&dir).unwrap();
        let mut newest = make_item("Text", "fresh-new", false);
        let newest_id = db2.insert_item(&mut newest).unwrap();
        let after_reopen: Vec<i64> = db2
            .get_recent_items("", "all", 20)
            .unwrap()
            .into_iter()
            .map(|x| x.id)
            .collect();
        assert_eq!(
            after_reopen,
            vec![p1_id, p2_id, newest_id, t1_id, t3_id, c1_id, t2_id]
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_qrcode_and_lan_crypto_and_http_server() {
        let qr = qrcode::encode_to_matrix("http://192.168.1.10:28560/?t=abcd1234");
        assert!(qr.size >= 25);
        // Top-left finder pattern center (3,3) must be dark
        assert!(qr.get(3, 3));
        assert!(qr.get(0, 0));

        // AES-256-GCM wire format roundtrip
        let pkt = lan_crypto::encrypt_peer_packet("hello LAN 同步", "1234", "nodeA");
        assert_eq!(&pkt[0..4], b"CBV3");
        let (sender, plain) = lan_crypto::try_decrypt_peer_packet(&pkt, "1234").expect("decrypt");
        assert_eq!(sender, "nodeA");
        assert_eq!(plain, "hello LAN 同步");
        assert!(lan_crypto::try_decrypt_peer_packet(&pkt, "wrong").is_none());

        // Live HTTP server loopback test
        let dir = temp_dir("lan_http");
        let db = Arc::new(DatabaseService::open(&dir).unwrap());
        let cb = Arc::new(|_ev: lan_sync::LanEvent| {});
        let mut srv = lan_sync::LanSyncServer::start(
            db.clone(),
            "127.0.0.1".to_string(),
            28565,
            true,
            cb,
        )
        .expect("start lan server");

        // 1. Unauthorized -> 403
        let mut s1 = TcpStream::connect(("127.0.0.1", srv.active_port)).unwrap();
        s1.write_all(b"GET /api/items?t=bad HTTP/1.1\r\nHost: localhost\r\n\r\n")
            .unwrap();
        let mut resp1 = String::new();
        s1.read_to_string(&mut resp1).unwrap();
        assert!(resp1.contains("403 Forbidden"));

        // 2. Authorized POST /api/text -> 200 + DB inserted
        let body = "来自手机的测试文本";
        let req2 = format!(
            "POST /api/text?t={} HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\n\r\n{}",
            srv.session_token,
            body.len(),
            body
        );
        let mut s2 = TcpStream::connect(("127.0.0.1", srv.active_port)).unwrap();
        s2.write_all(req2.as_bytes()).unwrap();
        let mut resp2 = String::new();
        s2.read_to_string(&mut resp2).unwrap();
        assert!(resp2.contains("200 OK"));

        let items = db.get_recent_items("来自手机", "all", 10).unwrap();
        assert_eq!(items.len(), 1);

        srv.stop();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_orphan_image_cleanup_only_touches_copybox_hex_cache_files() {
        use database::is_copybox_managed_cache_image;

        // Must accept CopyBox's own 64-hex SHA-256 and 32-hex UUID cache filenames
        let sha64 = "a".repeat(64);
        let uuid32 = "0123456789abcdef0123456789abcdef";
        assert!(is_copybox_managed_cache_image(&format!("{sha64}.png")));
        assert!(is_copybox_managed_cache_image(&format!("{sha64}.webp")));
        assert!(is_copybox_managed_cache_image(&format!("{uuid32}.png")));

        // Must strictly reject personal / non-CopyBox filenames so placing CopyBox.exe on Desktop
        // next to a personal `images/` folder can NEVER delete user photos or documents!
        assert!(!is_copybox_managed_cache_image("avatar.png"));
        assert!(!is_copybox_managed_cache_image("vacation_2026.jpg"));
        assert!(!is_copybox_managed_cache_image("desktop.ini"));
        assert!(!is_copybox_managed_cache_image("shortcut.lnk"));
        assert!(!is_copybox_managed_cache_image(&format!("{sha64}.jpg")));
        assert!(!is_copybox_managed_cache_image(&format!("{sha64}.txt")));
    }

    #[test]
    fn test_dynamic_tray_tooltip_and_toggle_hotkey_display_v495() {
        use hotkeys::{
            format_already_running_msg, format_toggle_hotkey_display, format_tray_tooltip,
            set_binding, HotkeyAction,
        };
        use models::AppSettings;

        let mut s = AppSettings::default();
        assert_eq!(format_toggle_hotkey_display(&s), "Alt+V");
        assert_eq!(
            format_tray_tooltip("zh-CN", &s, false, 0, false),
            "CopyBox (Alt+V)"
        );

        // User changes main toggle shortcut to Ctrl+~ (VK_OEM_3 -> canonical "Ctrl+`")
        set_binding(&mut s, HotkeyAction::ToggleWindow, "Ctrl+~");
        assert_eq!(format_toggle_hotkey_display(&s), "Ctrl+`");
        let tip = format_tray_tooltip("zh-CN", &s, false, 0, false);
        assert_eq!(tip, "CopyBox (Ctrl+`)");
        assert!(!tip.contains("Alt+V"));

        let already_zh = format_already_running_msg("zh-CN", &s);
        assert!(already_zh.contains("Ctrl+`"));
        assert!(!already_zh.contains("Alt+V"));

        // Paused state includes live shortcut in both locales
        assert_eq!(
            format_tray_tooltip("zh-CN", &s, false, 0, true),
            "CopyBox (已暂停 · Ctrl+`)"
        );
        assert_eq!(
            format_tray_tooltip("en-US", &s, false, 0, true),
            "CopyBox (Paused · Ctrl+`)"
        );

        // Combined with Win+V takeover
        s.takeover_win_v = true;
        assert_eq!(
            format_tray_tooltip("zh-CN", &s, false, 0, false),
            "CopyBox (Win+V · Ctrl+`)"
        );

        // Unbound main hotkey without Win+V falls back cleanly (never stale Alt+V)
        s.takeover_win_v = false;
        set_binding(&mut s, HotkeyAction::ToggleWindow, "");
        assert_eq!(format_toggle_hotkey_display(&s), "");
        assert_eq!(format_tray_tooltip("zh-CN", &s, false, 0, false), "CopyBox");
        assert!(!format_already_running_msg("en-US", &s).contains("Alt+V"));

        // External batch active overrides tooltip with live batch count
        let batch_tip = format_tray_tooltip("zh-CN", &s, true, 3, false);
        assert!(batch_tip.contains('3'));
    }

    #[test]
    fn test_universal_card_rename_and_summary_search_v495() {
        let dir = temp_dir("rename_v495");
        let db = DatabaseService::open(&dir).unwrap();

        let mut text_it = ClipboardItem {
            item_type: "Text".to_string(),
            content: "税号 91110105MA00ABC123 招商银行北京分行".to_string(),
            summary: "税号 91110105MA00ABC123 招商银行北京分行".to_string(),
            sha256: "txt_sha_v495".to_string(),
            ..Default::default()
        };
        let mut img_it = ClipboardItem {
            item_type: "Image".to_string(),
            content: "images\\fake_qr.png".to_string(),
            summary: "[截图/图片] 640 × 640 px".to_string(),
            sha256: "img_sha_v495".to_string(),
            ..Default::default()
        };
        let mut file_it = ClipboardItem {
            item_type: "File".to_string(),
            content: "D:\\work\\final_v3_2026.pptx".to_string(),
            summary: "[文件] final_v3_2026.pptx".to_string(),
            sha256: "file_sha_v495".to_string(),
            ..Default::default()
        };
        db.insert_item(&mut text_it).unwrap();
        db.insert_item(&mut img_it).unwrap();
        db.insert_item(&mut file_it).unwrap();

        // Auto-generated summaries must NOT be misidentified as custom names
        assert_eq!(text_it.custom_title(), None);
        assert_eq!(img_it.custom_title(), None);
        assert_eq!(file_it.custom_title(), None);

        // Rename ALL three card types via update_item_summary
        assert!(db.update_item_summary(text_it.id, "公司发票抬头").unwrap());
        assert!(db.update_item_summary(img_it.id, "微信收款码").unwrap());
        assert!(db.update_item_summary(file_it.id, "年度述职终版PPT").unwrap());

        let t2 = db.get_item_by_id(text_it.id).unwrap().unwrap();
        let i2 = db.get_item_by_id(img_it.id).unwrap().unwrap();
        let f2 = db.get_item_by_id(file_it.id).unwrap().unwrap();

        assert_eq!(t2.custom_title(), Some("公司发票抬头"));
        assert_eq!(i2.custom_title(), Some("微信收款码"));
        assert_eq!(f2.custom_title(), Some("年度述职终版PPT"));
        // Content and ItemType must remain 100% intact
        assert_eq!(i2.item_type, "Image");
        assert_eq!(i2.content, "images\\fake_qr.png");
        assert_eq!(f2.item_type, "File");
        assert_eq!(f2.content, "D:\\work\\final_v3_2026.pptx");

        // Search directly hits custom names across Text, Image, AND File cards
        let hit_img = db.get_recent_items("收款码", "all", 20).unwrap();
        assert_eq!(hit_img.len(), 1);
        assert_eq!(hit_img[0].id, img_it.id);

        let hit_file = db.get_recent_items("述职终版", "all", 20).unwrap();
        assert_eq!(hit_file.len(), 1);
        assert_eq!(hit_file[0].id, file_it.id);

        let hit_text = db.get_recent_items("发票抬头", "all", 20).unwrap();
        assert_eq!(hit_text.len(), 1);
        assert_eq!(hit_text[0].id, text_it.id);

        // Queue preview also surfaces custom names on Image and File items
        assert_eq!(queue::format_queue_preview(&i2, true, 30), "[图] 微信收款码");
        assert_eq!(queue::format_queue_preview(&f2, true, 30), "年度述职终版PPT");

        // Restoring default auto-summary clears custom_title cleanly
        let reset_img = i2.default_auto_summary();
        let reset_file = f2.default_auto_summary();
        db.update_item_summary(i2.id, &reset_img).unwrap();
        db.update_item_summary(f2.id, &reset_file).unwrap();
        assert_eq!(db.get_item_by_id(i2.id).unwrap().unwrap().custom_title(), None);
        assert_eq!(db.get_item_by_id(f2.id).unwrap().unwrap().custom_title(), None);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_pinyin_initials_and_quick_search_syntax_route_a() {
        use chrono::{Duration, Local};
        use pinyin_search::{extract_highlight_keyword, matches_pinyin_initials};

        // Direct Pinyin initials (Simplified, Traditional, & polyphones!)
        assert!(matches_pinyin_initials("季度预算审批表", "jdys"));
        assert!(matches_pinyin_initials("微信收款码", "wxskm"));
        assert!(matches_pinyin_initials("瀏覽器截圖", "llqjt"));
        assert!(matches_pinyin_initials("重庆分公司", "cq"));
        assert!(matches_pinyin_initials("重庆分公司", "zq"));
        assert!(matches_pinyin_initials("招商银行北京分行", "zsyh"));
        assert!(matches_pinyin_initials("招商银行北京分行", "zsyx"));
        assert!(!matches_pinyin_initials("季度预算审批表", "zzzz"));

        let dir = temp_dir("pinyin_route_a");
        let db = DatabaseService::open(&dir).unwrap();

        let now = Local::now();
        let old_dt = (now - Duration::days(20))
            .format("%Y-%m-%dT%H:%M:%S")
            .to_string();

        let mut c1 = ClipboardItem {
            item_type: "Text".to_string(),
            content: "2026年第四季度预算审批表请查收 13800138000".to_string(),
            summary: "季度预算审批表".to_string(),
            source_app: "WeChat".to_string(),
            source_process: "WeChat".to_string(),
            custom_tag: "财务工作".to_string(),
            sha256: "py1".to_string(),
            ..Default::default()
        };
        let mut c2 = ClipboardItem {
            item_type: "Image".to_string(),
            content: "images\\a.png".to_string(),
            summary: "微信收款码".to_string(),
            source_app: "微信".to_string(),
            source_process: "WeChat".to_string(),
            custom_tag: "常用".to_string(),
            created_at: old_dt,
            sha256: "py2".to_string(),
            ..Default::default()
        };
        let mut c3 = ClipboardItem {
            item_type: "Code".to_string(),
            content: "fn main() { println!(\"hello\"); }".to_string(),
            summary: "[代码] fn main()".to_string(),
            source_app: "VS Code".to_string(),
            source_process: "Code".to_string(),
            custom_tag: "开发".to_string(),
            sha256: "py3".to_string(),
            ..Default::default()
        };
        db.insert_item(&mut c1).unwrap();
        db.insert_item(&mut c2).unwrap();
        db.insert_item(&mut c3).unwrap();

        // 1. Pinyin initials search hits Chinese content & renamed Image cards
        let r_jdys = db.get_recent_items("jdys", "all", 20).unwrap();
        assert_eq!(r_jdys.len(), 1);
        assert_eq!(r_jdys[0].id, c1.id);

        let r_skm = db.get_recent_items("wxskm", "all", 20).unwrap();
        assert_eq!(r_skm.len(), 1);
        assert_eq!(r_skm[0].id, c2.id);

        // 2. @app + Pinyin combo
        let r_app = db.get_recent_items("@wechat jdys", "all", 20).unwrap();
        assert_eq!(r_app.len(), 1);
        assert_eq!(r_app[0].id, c1.id);

        let r_app_py = db.get_recent_items("@wx", "all", 20).unwrap();
        assert_eq!(r_app_py.len(), 1);
        assert_eq!(r_app_py[0].id, c2.id);

        // 3. #tag (direct & Pinyin)
        let r_tag = db.get_recent_items("#cwgz", "all", 20).unwrap();
        assert_eq!(r_tag.len(), 1);
        assert_eq!(r_tag[0].id, c1.id);

        // 4. /regex/ search
        let r_re = db.get_recent_items("/138\\d{8}/", "all", 20).unwrap();
        assert_eq!(r_re.len(), 1);
        assert_eq!(r_re[0].id, c1.id);

        // 5. Date shortcuts (@today / date:7d) exclude 20-day-old item
        let r_today = db.get_recent_items("@today", "all", 20).unwrap();
        assert!(r_today.iter().any(|x| x.id == c1.id));
        assert!(!r_today.iter().any(|x| x.id == c2.id));

        assert_eq!(extract_highlight_keyword("@wechat #财务 预算"), "预算");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_text_transforms_all_route_a() {
        use text_transform::{apply_text_transform, TextTransformKind as K};

        // 1. URL tracking params stripped while preserving functional params
        let bili = "https://www.bilibili.com/video/BV1xx411c7mD?p=2&spm_id_from=333.1007&vd_source=abc123&buvid=xyz";
        assert_eq!(
            apply_text_transform(bili, K::CleanUrlTracking).as_deref(),
            Some("https://www.bilibili.com/video/BV1xx411c7mD?p=2")
        );
        let embedded = "看这个链接 https://example.com/item?id=99&utm_source=wechat&utm_medium=social 很不错";
        assert_eq!(
            apply_text_transform(embedded, K::CleanUrlTracking).as_deref(),
            Some("看这个链接 https://example.com/item?id=99 很不错")
        );

        // 2. PDF broken lines merged smartly (CJK no space, Latin space, de-hyphenate, keep paragraphs & lists)
        let pdf = "这是一段从PDF\n复制出来的中文\n\nThis is a broken\nalgo-\nrithm line.\n- item 1\n- item 2";
        assert_eq!(
            apply_text_transform(pdf, K::MergePdfLines).as_deref(),
            Some("这是一段从PDF复制出来的中文\n\nThis is a broken algorithm line.\n- item 1\n- item 2")
        );

        // 3. Dedup & Sort lines
        assert_eq!(
            apply_text_transform("b\na\nb\nc\na", K::DedupLines).as_deref(),
            Some("b\na\nc")
        );
        assert_eq!(
            apply_text_transform("banana\napple\ncherry", K::SortLines).as_deref(),
            Some("apple\nbanana\ncherry")
        );

        // 4. Timestamp <-> Date round-trip
        let date_str = apply_text_transform("1700000000", K::ConvertTimestamp).unwrap();
        assert_eq!(date_str.len(), 19);
        assert_eq!(
            apply_text_transform(&date_str, K::ConvertTimestamp).as_deref(),
            Some("1700000000")
        );

        // 5. URL & Base64 round-trips
        let url_enc = apply_text_transform("CopyBox 剪贴板", K::UrlEncodeDecode).unwrap();
        assert!(url_enc.contains("%20"));
        assert_eq!(
            apply_text_transform(&url_enc, K::UrlEncodeDecode).as_deref(),
            Some("CopyBox 剪贴板")
        );

        let b64_enc = apply_text_transform("hello CopyBox 4.9.5", K::Base64EncodeDecode).unwrap();
        assert_eq!(
            apply_text_transform(&b64_enc, K::Base64EncodeDecode).as_deref(),
            Some("hello CopyBox 4.9.5")
        );

        // 6. Excel TSV <-> Markdown Table round-trip
        let tsv = "姓名\t部门\t分数\n张三\t研发\t98\n李四\t设计\t95";
        let md = apply_text_transform(tsv, K::MarkdownExcelTable).unwrap();
        assert!(md.contains("| 姓名 | 部门 | 分数 |"));
        assert!(md.contains("| --- | --- | --- |"));
        assert_eq!(
            apply_text_transform(&md, K::MarkdownExcelTable).as_deref(),
            Some(tsv)
        );

        // 7. Color HEX / RGB / HSL conversions
        assert_eq!(
            apply_text_transform("#2563eb", K::ColorToHex).as_deref(),
            Some("#2563EB")
        );
        assert_eq!(
            apply_text_transform("#2563eb", K::ColorToRgb).as_deref(),
            Some("rgb(37, 99, 235)")
        );
        assert_eq!(
            apply_text_transform("#2563eb", K::ColorToHsl).as_deref(),
            Some("hsl(221, 83%, 53%)")
        );
    }

    #[test]
    fn test_delete_undo_backup_and_storage_usage_panel_route_a() {
        use chrono::{Duration, Local};

        let dir = temp_dir("undo_storage_route_a");
        let img_dir = dir.join("images");
        fs::create_dir_all(&img_dir).unwrap();

        let db = DatabaseService::open(&dir).unwrap();

        let sha_keep = "a".repeat(64);
        let sha_old = "b".repeat(64);
        let keep_png = img_dir.join(format!("{sha_keep}.png"));
        let old_png = img_dir.join(format!("{sha_old}.png"));
        let personal_jpg = img_dir.join("family_photo.jpg");
        fs::write(&keep_png, vec![0x89u8; 4096]).unwrap();
        fs::write(&old_png, vec![0x77u8; 8192]).unwrap();
        fs::write(&personal_jpg, vec![0x55u8; 2048]).unwrap();

        let mut pinned_img = ClipboardItem {
            item_type: "Image".to_string(),
            content: format!("images\\{sha_keep}.png"),
            summary: "置顶收款码".to_string(),
            is_pinned: true,
            created_at: (Local::now() - Duration::days(40))
                .format("%Y-%m-%dT%H:%M:%S")
                .to_string(),
            sha256: sha_keep.clone(),
            ..Default::default()
        };
        let mut old_img = ClipboardItem {
            item_type: "Image".to_string(),
            content: format!("images\\{sha_old}.png"),
            summary: "[截图/图片] 800 × 600 px".to_string(),
            is_pinned: false,
            created_at: (Local::now() - Duration::days(30))
                .format("%Y-%m-%dT%H:%M:%S")
                .to_string(),
            sha256: sha_old.clone(),
            ..Default::default()
        };
        db.insert_item(&mut pinned_img).unwrap();
        db.insert_item(&mut old_img).unwrap();

        // Storage usage counts ONLY CopyBox-managed cache images, ignoring personal files
        let usage = db.get_storage_usage();
        assert_eq!(usage.image_file_count, 2);
        assert_eq!(usage.images_bytes, 4096 + 8192);
        assert!(usage.db_bytes > 0);

        // Delete with backup -> verify gone (simulate >15s orphan GC removing PNG) -> Undo restore -> verify DB row AND PNG bytes restored!
        let backups = db.delete_items_with_backup(&[pinned_img.id]).unwrap();
        assert_eq!(backups.len(), 1);
        assert_eq!(backups[0].image_bytes.as_ref().map(Vec::len), Some(4096));
        assert!(db.get_item_by_id(pinned_img.id).unwrap().is_none());
        let _ = fs::remove_file(&keep_png);
        assert!(!keep_png.exists());

        let restored = db.restore_deleted_backups(&backups).unwrap();
        assert_eq!(restored, 1);
        let back = db.get_item_by_id(pinned_img.id).unwrap().unwrap();
        assert_eq!(back.summary, "置顶收款码");
        assert!(back.is_pinned);
        assert!(keep_png.exists());
        assert_eq!(fs::read(&keep_png).unwrap().len(), 4096);

        // Clean 14d+ unpinned images: removes old_img, strictly keeps pinned_img AND personal family_photo.jpg!
        let (removed, freed) = db.clean_old_unpinned_images(14).unwrap();
        assert_eq!(removed, 1);
        assert!(freed >= 8192);
        assert!(db.get_item_by_id(old_img.id).unwrap().is_none());
        assert!(!old_png.exists());
        assert!(db.get_item_by_id(pinned_img.id).unwrap().is_some());
        assert!(keep_png.exists());
        assert!(personal_jpg.exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_follow_system_theme_resolution_route_a() {
        use theme::{get_spec_with_system, is_light_theme_with_system};

        assert!(is_light_theme_with_system("System", true));
        assert!(get_spec_with_system("System", true).is_light);
        assert!(!is_light_theme_with_system("System", false));
        assert!(!get_spec_with_system("System", false).is_light);

        // Explicit themes ignore system light/dark flag
        assert!(!is_light_theme_with_system("Dark", true));
        assert!(is_light_theme_with_system("Light", false));
        assert!(!is_light_theme_with_system("Aurora", true));
    }

    #[test]
    fn test_extract_existing_local_file_paths_for_file_cards() {
        use card_meta::{extract_existing_local_file_paths, parse_local_file_path_candidates};

        let dir = temp_dir("text_file_paths");
        let sub = dir.join("sub folder");
        fs::create_dir_all(&sub).unwrap();
        let f1 = sub.join("report 2026.pdf");
        let f2 = dir.join("diagram.png");
        fs::write(&f1, b"%PDF-1.4").unwrap();
        fs::write(&f2, b"\x89PNG").unwrap();

        let p1 = f1.to_string_lossy().into_owned();
        let p2 = f2.to_string_lossy().into_owned();
        let sub_s = sub.to_string_lossy().into_owned();

        // 1. Explorer Ctrl+Shift+C double-quoted single file
        assert_eq!(
            extract_existing_local_file_paths(&format!("\"{p1}\"")),
            Some(vec![p1.clone()])
        );
        // 2. Multi-line quoted file list
        assert_eq!(
            extract_existing_local_file_paths(&format!("\"{p1}\"\r\n\"{p2}\"")),
            Some(vec![p1.clone(), p2.clone()])
        );
        // 3. Forward-slash path (VS Code / Git Bash / Python) normalized to backslashes
        let fwd = p2.replace('\\', "/");
        assert_eq!(
            extract_existing_local_file_paths(&fwd),
            Some(vec![p2.clone()])
        );
        // 4. file:/// URI with %20 space encoding
        let uri = format!("file:///{}", p1.replace('\\', "/").replace(' ', "%20"));
        assert_eq!(
            extract_existing_local_file_paths(&uri),
            Some(vec![p1.clone()])
        );
        // 5. Existing local folder (with trailing slash stripped)
        assert_eq!(
            extract_existing_local_file_paths(&format!("{sub_s}{}", std::path::MAIN_SEPARATOR)),
            Some(vec![sub_s.clone()])
        );

        // 6. Strict false-positive guards: nonexistent files, UNC shares, URLs, commands, mixed text
        let fake = dir.join("does_not_exist.txt");
        assert_eq!(
            extract_existing_local_file_paths(&fake.to_string_lossy()),
            None
        );
        assert_eq!(
            parse_local_file_path_candidates(r"\\192.168.1.10\share\secret.pdf"),
            None
        );
        assert_eq!(
            parse_local_file_path_candidates("https://example.com/a.pdf"),
            None
        );
        assert_eq!(
            parse_local_file_path_candidates(&format!("cd {sub_s}")),
            None
        );
        assert_eq!(
            extract_existing_local_file_paths(&format!("{p1}\nnot a file path")),
            None
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_snippets_crud_pinyin_search_order_macros_and_backup_v500() {
        let dir = temp_dir("v500_snippets");
        let db = DatabaseService::open(&dir).unwrap();

        // 1. Default compatibility switch MUST be OFF — even when upgrading from v4.9.5 settings.json
        // that had legacy `"ShowActionsModule": true`!
        let legacy_json = r#"{ "ShowActionsModule": true, "ThemeMode": "Dark" }"#;
        fs::write(dir.join("settings.json"), legacy_json).unwrap();
        let mut sm = SettingsManager::load_with_root(dir.clone());
        assert!(!sm.settings.enable_legacy_system_actions);

        // 2. Idempotent 1-click starter templates
        let added = db.insert_starter_snippets("zh-CN").unwrap();
        assert_eq!(added, 3);
        assert_eq!(db.insert_starter_snippets("zh-CN").unwrap(), 0);

        let all = db.get_all_snippets().unwrap();
        assert_eq!(all.len(), 3);
        assert!(all[0].is_pinned);
        assert!(all[0].has_macros());
        assert!(all.iter().any(|s| s.has_input_prompts()));

        // 3. Pinyin initials + alias + folder filtering
        let py_hits = db.get_snippets("gzrb", "all").unwrap();
        assert_eq!(py_hits.len(), 1);
        assert!(py_hits[0].title.contains("工作日报"));

        let alias_hits = db.get_snippets("/review", "all").unwrap();
        assert_eq!(alias_hits.len(), 1);
        assert_eq!(alias_hits[0].shortcut_alias, "review");

        let folder_hits = db.get_snippets("", "folder:Prompt").unwrap();
        assert_eq!(folder_hits.len(), 1);
        assert_eq!(folder_hits[0].folder, "Prompt");

        let folders = db.get_snippet_folders().unwrap();
        assert!(folders.iter().any(|f| f == "Prompt"));
        assert!(folders.iter().any(|f| f == "工作"));

        // 4. CRUD: insert, update, pin, use count, reorder within pin group, delete
        let mut custom = crate::models::SnippetItem {
            title: "收货地址".to_string(),
            content: "上海市浦东新区 {{date}}".to_string(),
            folder: "个人".to_string(),
            shortcut_alias: "addr".to_string(),
            ..Default::default()
        };
        let cid = db.insert_snippet(&mut custom).unwrap();
        assert!(cid > 0);
        assert!(db
            .update_snippet(cid, "公司收货地址", "北京市朝阳区 {{date}}", "个人", "addr", false)
            .unwrap());
        db.increment_snippet_use_count(cid).unwrap();
        let updated = db
            .get_snippets("shdz", "all")
            .unwrap()
            .into_iter()
            .find(|s| s.id == cid)
            .expect("Pinyin search 'shdz' must match '公司收货地址'");
        assert_eq!(updated.use_count, 1);
        assert!(updated.has_macros());

        // Move order among unpinned items
        let before_unpinned: Vec<i64> = db
            .get_all_snippets()
            .unwrap()
            .into_iter()
            .filter(|s| !s.is_pinned)
            .map(|s| s.id)
            .collect();
        assert!(before_unpinned.len() >= 2);
        assert!(db.move_snippet_order(before_unpinned[0], 1).unwrap());
        let after_unpinned: Vec<i64> = db
            .get_all_snippets()
            .unwrap()
            .into_iter()
            .filter(|s| !s.is_pinned)
            .map(|s| s.id)
            .collect();
        assert_eq!(after_unpinned[0], before_unpinned[1]);
        assert_eq!(after_unpinned[1], before_unpinned[0]);

        // Synthetic ClipboardItem bridge expands macros cleanly
        let synth = updated.to_clipboard_item();
        let expanded = macros::expand_macros(&synth.content, Some("prev"), None, "zh-CN");
        assert!(expanded.starts_with("北京市朝阳区 20"));

        // 5. Profile backup & restore round-trips reusable snippets and compat switch
        sm.settings.enable_legacy_system_actions = true;
        let bak_path = dir.join("v500_backup.json");
        let (_, exported_snips, _) =
            profile_backup::export_package(&bak_path, &sm, &db).unwrap();
        assert!(exported_snips >= 4);

        let dir2 = temp_dir("v500_snippets_restore");
        let db2 = DatabaseService::open(&dir2).unwrap();
        let mut sm2 = SettingsManager::load_with_root(dir2.clone());
        assert!(!sm2.settings.enable_legacy_system_actions);
        let (_, imported_snips, _) =
            profile_backup::import_package(&bak_path, &mut sm2, &db2).unwrap();
        assert!(imported_snips >= 4);
        assert!(sm2.settings.enable_legacy_system_actions);
        assert_eq!(db2.get_all_snippets().unwrap().len(), 4);

        // Delete snippet
        assert!(db.delete_snippet(cid).unwrap());
        assert_eq!(db.get_all_snippets().unwrap().len(), 3);

        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&dir2);
    }

    #[test]
    fn test_v500_cursor_macro_expander_auto_rules_burn_vacuum_and_aes_backup() {
        use crate::auto_rules::{evaluate_auto_rules, AutoRuleItem};
        use crate::expander::{vk_to_expander_char, TextExpanderBuffer};
        use crate::models::{AppSettings, SnippetItem};

        // 1. {{cursor}} caret repositioning + relative date macros
        let exp = macros::expand_macros_with_cursor(
            "[标题]({{cursor}}) - {{date+1d}}",
            None,
            None,
            "zh-CN",
        );
        assert!(exp.text.starts_with("[标题]() - 20"));
        assert!(!exp.text.contains("{{cursor}}"));
        // Suffix after {{cursor}} is ") - YYYY-MM-DD" => 1 + 3 + 10 = 14 chars
        assert_eq!(exp.cursor_back_steps, 14);

        // 2. Global Text Expander buffer: exact match, backspace fix, boundary guard, window switch
        let aliases = vec![(10_i64, "daily".to_string()), (20_i64, "email".to_string())];
        let mut buf = TextExpanderBuffer::new();
        buf.sync_foreground(100);
        for ch in ";;dax".chars() {
            assert!(buf.feed_char(ch, ";;", &aliases).is_none());
        }
        buf.push_backspace();
        for ch in "ily".chars() {
            assert!(buf.feed_char(ch, ";;", &aliases).is_none());
        }
        let trig = buf
            .feed_char(' ', ";;", &aliases)
            .expect(";;daily<space> must trigger");
        assert_eq!(trig.snippet_id, 10);
        assert_eq!(trig.backspace_count, 8);

        // Boundary guard: glued to alphanumeric word must NOT fire
        for ch in "foo;;daily".chars() {
            assert!(buf.feed_char(ch, ";;", &aliases).is_none());
        }
        assert!(buf.feed_char(' ', ";;", &aliases).is_none());

        // Window change resets buffer cleanly
        for ch in ";;ema".chars() {
            buf.feed_char(ch, ";;", &aliases);
        }
        buf.sync_foreground(200);
        for ch in "il ".chars() {
            assert!(buf.feed_char(ch, ";;", &aliases).is_none());
        }
        assert_eq!(vk_to_expander_char(0xBA, false), Some(';'));
        assert_eq!(vk_to_expander_char(0xBA, true), Some(':'));
        assert_eq!(vk_to_expander_char(0xBF, false), Some('/'));
        assert_eq!(vk_to_expander_char(0x20, false), Some(' '));

        // 3. Smart Auto-Rules (URL clean, PDF merge, App auto-tag, OTP burn, custom regex rule)
        let mut settings = AppSettings::default();
        settings.auto_clean_url_tracking = true;
        settings.auto_merge_pdf_lines = true;
        settings.auto_tag_by_source_app = true;
        settings.sensitive_burn_after_mins = 5;
        settings.custom_auto_rules.push(AutoRuleItem {
            name: "订单号置顶".to_string(),
            enabled: true,
            match_process: String::new(),
            match_keyword: r"^ORD-\d{6}$".to_string(),
            is_regex: true,
            action_tag: "订单".to_string(),
            action_clean_url: false,
            action_pin: true,
            action_burn_mins: 0,
            ..Default::default()
        });

        let url_item = ClipboardItem {
            content: "https://example.com/item?id=99&utm_source=wechat&spm=abc".to_string(),
            source_process: "msedge.exe".to_string(),
            ..Default::default()
        };
        let url_out = evaluate_auto_rules(&settings, &url_item);
        assert_eq!(
            url_out.cleaned_content.as_deref(),
            Some("https://example.com/item?id=99")
        );
        assert_eq!(url_out.auto_tag.as_deref(), Some("网页"));

        let pdf_item = ClipboardItem {
            content: "第一行被PDF强行\n截断的中文段落".to_string(),
            source_process: "Acrobat.exe".to_string(),
            ..Default::default()
        };
        let pdf_out = evaluate_auto_rules(&settings, &pdf_item);
        assert_eq!(
            pdf_out.cleaned_content.as_deref(),
            Some("第一行被PDF强行截断的中文段落")
        );

        let otp_item = ClipboardItem {
            content: "【CopyBox】您的登录验证码是 482910，5分钟内有效".to_string(),
            ..Default::default()
        };
        let otp_out = evaluate_auto_rules(&settings, &otp_item);
        assert_eq!(otp_out.burn_after_mins, 5);

        let ord_item = ClipboardItem {
            content: "ORD-202699".to_string(),
            ..Default::default()
        };
        let ord_out = evaluate_auto_rules(&settings, &ord_item);
        assert!(ord_out.should_pin);
        assert_eq!(ord_out.auto_tag.as_deref(), Some("订单"));

        // 4. Full-type snippets (QueueGroup + Image orphan protection) + Hide pinned + Burn + VACUUM
        let dir = temp_dir("v500_all_pillars");
        let db = DatabaseService::open(&dir).unwrap();

        let steps = vec!["张三".to_string(), "13800138000".to_string(), "hi@copybox.dev".to_string()];
        let mut qgrp = SnippetItem {
            snippet_type: "QueueGroup".to_string(),
            title: "填表三件套".to_string(),
            content: SnippetItem::encode_queue_steps(&steps),
            folder: "连贴组".to_string(),
            ..Default::default()
        };
        db.insert_snippet(&mut qgrp).unwrap();
        let fetched_q = db
            .get_all_snippets()
            .unwrap()
            .into_iter()
            .find(|s| s.id == qgrp.id)
            .unwrap();
        assert!(fetched_q.is_queue_group());
        assert_eq!(fetched_q.queue_steps(), steps);

        // Hide pinned in main Clipboard timeline vs pinned tab
        let mut pin_it = ClipboardItem {
            content: "pinned item".to_string(),
            summary: "pinned item".to_string(),
            is_pinned: true,
            ..Default::default()
        };
        let mut reg_it = ClipboardItem {
            content: "regular item".to_string(),
            summary: "regular item".to_string(),
            is_pinned: false,
            ..Default::default()
        };
        db.insert_item(&mut pin_it).unwrap();
        db.insert_item(&mut reg_it).unwrap();
        let hidden_list = db.get_recent_items_ex("", "all", 50, true).unwrap();
        assert!(!hidden_list.iter().any(|c| c.id == pin_it.id));
        assert!(hidden_list.iter().any(|c| c.id == reg_it.id));
        let pinned_only = db.get_recent_items_ex("", "pinned", 50, true).unwrap();
        assert!(pinned_only.iter().any(|c| c.id == pin_it.id));

        // Burn-after-reading purges expired secret & keeps non-expired rows
        let past_iso = (chrono::Local::now() - chrono::Duration::minutes(2))
            .to_rfc3339_opts(chrono::SecondsFormat::AutoSi, false);
        db.set_item_expires_at(reg_it.id, &past_iso).unwrap();
        let burned = db.purge_expired_items().unwrap();
        assert_eq!(burned, vec!["regular item".to_string()]);
        assert!(db.get_item_by_id(reg_it.id).unwrap().is_none());

        // VACUUM runs cleanly
        let (before_b, after_b) = db.vacuum_database().unwrap();
        assert!(before_b > 0 && after_b > 0);

        // 5. AES-256-GCM Encrypted Backup & Restore round-trip
        let mut sm = SettingsManager::load_with_root(dir.clone());
        sm.settings.enable_text_expander = true;
        sm.settings.text_expander_prefix = "//".to_string();
        sm.settings.sensitive_burn_after_mins = 5;
        sm.settings.custom_auto_rules = settings.custom_auto_rules.clone();

        let enc_path = dir.join("secret_backup.copybox.json");
        profile_backup::export_package_with_password(&enc_path, &sm, &db, Some("MyStrongPass!500"))
            .unwrap();
        assert!(profile_backup::is_encrypted_backup_file(&enc_path));
        let raw_disk = fs::read_to_string(&enc_path).unwrap();
        assert!(!raw_disk.contains("13800138000"));
        assert!(!raw_disk.contains("ORD-"));

        let dir2 = temp_dir("v500_aes_restore");
        let db2 = DatabaseService::open(&dir2).unwrap();
        let mut sm2 = SettingsManager::load_with_root(dir2.clone());
        // Missing or wrong password MUST fail!
        assert!(profile_backup::import_package_with_password(&enc_path, &mut sm2, &db2, None).is_err());
        assert!(
            profile_backup::import_package_with_password(&enc_path, &mut sm2, &db2, Some("wrong"))
                .is_err()
        );
        // Correct password restores everything cleanly!
        let (_, restored_snips, restored_rules) = profile_backup::import_package_with_password(
            &enc_path,
            &mut sm2,
            &db2,
            Some("MyStrongPass!500"),
        )
        .unwrap();
        assert!(restored_snips >= 1);
        assert!(restored_rules >= 1);
        assert!(sm2.settings.enable_text_expander);
        assert_eq!(sm2.settings.text_expander_prefix, "//");
        assert_eq!(sm2.settings.sensitive_burn_after_mins, 5);
        assert_eq!(sm2.settings.custom_auto_rules.len(), 1);
        assert!(db2
            .get_all_snippets()
            .unwrap()
            .iter()
            .any(|s| s.is_queue_group() && s.title == "填表三件套"));

        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&dir2);
    }

    #[test]
    fn test_local_file_path_parser_utf8_cjk_emoji_never_panics() {
        use crate::card_meta::{extract_existing_local_file_paths, parse_local_file_path_candidates};

        // Regression for v4.9.5 crash: `unquoted[..8]` panicked whenever copying any 4+ char Chinese
        // phrase (e.g. "这是一个测试" where byte 8 falls inside the 3rd CJK char bytes 6..9).
        let samples = [
            "这是一个测试",
            "用户反馈v4.9.5版本会造成突然的程序意外退出",
            "复制一段中文内容测试会不会崩溃",
            "123456你好世界",
            "1234567你好",
            "😀😀😀😀",
            "a😀😀b",
            "\"这是一个带引号的中文句子\"",
            "'这也是单引号中文内容'",
            "file:///中文路径测试",
            "你好\n世界\n第三行中文文本内容",
            "中文",
            "a",
            "",
        ];
        for s in samples {
            assert_eq!(parse_local_file_path_candidates(s), None, "unexpected hit for: {s}");
            assert_eq!(extract_existing_local_file_paths(s), None, "unexpected hit for: {s}");
        }
        // Valid file:/// URI with Chinese folder parses cleanly as a candidate and is rejected by disk check
        assert_eq!(
            parse_local_file_path_candidates("file:///C:/不存在的中文目录/测试.txt"),
            Some(vec![r"C:\不存在的中文目录\测试.txt".to_string()])
        );
        assert_eq!(
            extract_existing_local_file_paths("file:///C:/不存在的中文目录/测试.txt"),
            None
        );

        // Also verify real local files with Chinese filenames still upgrade cleanly!
        let dir = temp_dir("cjk_local_file_path");
        let cn_file = dir.join("测试文档_2026.txt");
        fs::write(&cn_file, b"ok").unwrap();
        let cn_str = cn_file.to_string_lossy().into_owned();
        assert_eq!(
            extract_existing_local_file_paths(&format!("\"{cn_str}\"")),
            Some(vec![cn_str.clone()])
        );

        // Also verify database category filter with non-ASCII prefix never panics
        let db = DatabaseService::open(&dir).unwrap();
        assert!(db.get_recent_items("", "中文分类", 20).is_ok());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_v500_audit_fixes_auto_rules_macros_expander_burn_images_and_backup() {
        use auto_rules::{evaluate_auto_rules, validate_rule_regex};
        use expander::{vk_to_expander_key, ExpanderKey, TextExpanderBuffer};
        use macros::expand_macros_with_cursor;
        use models::{AppSettings, ClipboardItem, SnippetItem};
        use settings::SettingsManager;
        use text_transform::clean_url_tracking_params;

        // 1. Auto-Rules: real runtime process stems WITHOUT `.exe` must match IDE/Terminal/Browser,
        //    and webpage window title "PowerShell" in Chrome must NEVER false-match Terminal or PDF!
        let mut s = AppSettings::default();
        s.auto_tag_by_source_app = true;
        s.auto_merge_pdf_lines = true;
        s.auto_clean_url_tracking = true;
        s.sensitive_burn_after_mins = 5;

        let ide_item = ClipboardItem {
            item_type: "Text".to_string(),
            content: "let x = 42;".to_string(),
            source_process: "Code".to_string(),
            source_app: "main.rs - Visual Studio Code".to_string(),
            ..Default::default()
        };
        assert_eq!(evaluate_auto_rules(&s, &ide_item).auto_tag.as_deref(), Some("代码"));

        let web_ps_item = ClipboardItem {
            item_type: "Text".to_string(),
            content: "Line one\nLine two".to_string(),
            source_process: "msedge".to_string(),
            source_app: "PowerShell Acrobat Zotero Docs - Edge".to_string(),
            ..Default::default()
        };
        let web_out = evaluate_auto_rules(&s, &web_ps_item);
        assert_eq!(web_out.auto_tag, None);
        assert_eq!(web_out.cleaned_content, None);

        // 2. URL cleaning preserves Xiaohongshu xsec_token & signed ts while stripping utm_source/spm,
        //    and auto-rules skips modifying Code cards!
        let xhs = "https://www.xiaohongshu.com/explore/abc?xsec_token=SECRET123&xsec_source=pc_feed&ts=1710000&utm_source=share";
        let cleaned = clean_url_tracking_params(xhs).expect("should clean utm_source");
        assert!(cleaned.contains("xsec_token=SECRET123"));
        assert!(cleaned.contains("xsec_source=pc_feed"));
        assert!(cleaned.contains("ts=1710000"));
        assert!(!cleaned.contains("utm_source"));
        let code_url = ClipboardItem {
            item_type: "Code".to_string(),
            content: "curl \"https://example.com/?utm_source=x\"".to_string(),
            ..Default::default()
        };
        assert!(evaluate_auto_rules(&s, &code_url).cleaned_content.is_none());

        // 3. OTP detection uses char count (>200 UTF-8 bytes Chinese SMS still detected!) & word boundary on `otp`
        let cn_sms = ClipboardItem {
            item_type: "Text".to_string(),
            content: "【招商银行】尊敬的客户，您正在登录网上银行办理转账业务，本次登录动态验证码为 839201，有效期5分钟，请勿向任何人泄露此验证码，感谢您的信任与支持！".to_string(),
            ..Default::default()
        };
        assert!(cn_sms.content.len() > 200);
        assert_eq!(evaluate_auto_rules(&s, &cn_sms).burn_after_mins, 5);
        let non_otp = ClipboardItem {
            item_type: "Text".to_string(),
            content: "rootpath=/var/data/2026".to_string(),
            ..Default::default()
        };
        assert_eq!(evaluate_auto_rules(&s, &non_otp).burn_after_mins, 0);
        assert!(validate_rule_regex(r"ORD-\d+").is_ok());
        assert!(validate_rule_regex(r"[unclosed").is_err());

        // 4. Macros: sentinel-free (preserves Nerd Font \u{E000}), supports {{clip}}, shared defaults, grapheme cursor
        let exp = expand_macros_with_cursor(
            "\u{E000} Hi {{input:Name=Alice}}, again {{input:Name}} [{{clip}}] {{cursor}}👨‍👩‍👧‍👦!",
            Some("CLIP"),
            None,
            "en-US",
        );
        assert!(exp.text.starts_with('\u{E000}'));
        assert!(exp.text.contains("Hi Alice, again Alice [CLIP]"));
        assert_eq!(exp.cursor_back_steps, 2); // 1 grapheme (family emoji) + 1 ('!')

        // 5. Text Expander: handles punctuation, prefix stripping on alias, and IME VK_PROCESSKEY reset
        let mut buf = TextExpanderBuffer::new();
        let aliases = vec![(7i64, ";;daily".to_string())];
        for ch in "hello,;;daily".chars() {
            assert!(buf.feed_char(ch, ";;", &aliases).is_none());
        }
        let trig = buf.feed_char(' ', ";;", &aliases).expect("punctuation boundary triggers");
        assert_eq!(trig.snippet_id, 7);
        assert_eq!(trig.backspace_count, 8);
        // Comma inside alias must NOT silently disappear and falsely trigger!
        for ch in ";;da,ily".chars() {
            assert!(buf.feed_char(ch, ";;", &aliases).is_none());
        }
        assert!(buf.feed_char(' ', ";;", &aliases).is_none());
        assert_eq!(vk_to_expander_key(0xE5, false), ExpanderKey::Reset); // VK_PROCESSKEY
        assert_eq!(vk_to_expander_key(0x25, false), ExpanderKey::Reset); // VK_LEFT

        // 5b. Issue #37: full-width Chinese punctuation prefix & alias normalization + custom prefix trigger
        use expander::{is_valid_expander_alias, normalize_alias, normalize_expander_prefix};
        assert_eq!(normalize_expander_prefix("；；").as_deref(), Some(";;"));
        assert_eq!(normalize_expander_prefix("：：").as_deref(), Some("::"));
        assert_eq!(normalize_expander_prefix("、、").as_deref(), Some(",,"));
        assert_eq!(normalize_expander_prefix("＠＠").as_deref(), Some("@@"));
        assert_eq!(normalize_expander_prefix("  /s  ").as_deref(), Some("/s"));
        assert_eq!(normalize_expander_prefix(""), None);
        assert_eq!(normalize_expander_prefix("a b"), None);
        assert_eq!(normalize_expander_prefix("1234567"), None);
        assert_eq!(normalize_alias("；；daily", ";;"), "daily");
        assert_eq!(normalize_alias(";;daily", ";;"), "daily");
        assert_eq!(normalize_alias("/fp", ";;"), "fp");
        assert!(is_valid_expander_alias("daily_1"));
        assert!(!is_valid_expander_alias("日报"));
        assert!(!is_valid_expander_alias("a b"));

        let custom_aliases = vec![(9i64, "；；fp".to_string())];
        for ch in ",,fp".chars() {
            assert!(buf.feed_char(ch, ",,", &custom_aliases).is_none());
        }
        let trig2 = buf.feed_char(' ', ",,", &custom_aliases).expect("custom ,, prefix must trigger");
        assert_eq!(trig2.snippet_id, 9);
        assert_eq!(trig2.backspace_count, 5);

        // 6. Database: old-image cleanup protects Snippets images; toggle_pin cancels burn; scoped snippet move
        let dir = temp_dir("v500_audit_db");
        let db = DatabaseService::open(&dir).unwrap();
        let img_dir = dir.join("images");
        fs::create_dir_all(&img_dir).unwrap();
        let managed_name = format!("{}.png", "b".repeat(64));
        let rel_path = format!("images/{managed_name}");
        let abs_path = img_dir.join(&managed_name);
        fs::write(&abs_path, b"PNGDATA").unwrap();
        let mut old_card = ClipboardItem {
            item_type: "Image".to_string(),
            content: rel_path.clone(),
            created_at: "2020-01-01T00:00:00+08:00".to_string(),
            sha256: "b".repeat(64),
            ..Default::default()
        };
        let _ = db.insert_item(&mut old_card).unwrap();
        let mut img_snip = SnippetItem {
            snippet_type: "Image".to_string(),
            title: "Protected Img".to_string(),
            content: rel_path.clone(),
            ..Default::default()
        };
        let _ = db.insert_snippet(&mut img_snip).unwrap();
        let (deleted_rows, _) = db.clean_old_unpinned_images(14).unwrap();
        assert_eq!(deleted_rows, 1);
        assert!(abs_path.exists(), "Snippets-referenced image MUST survive clean_old_unpinned_images!");

        // Pinning a burning card MUST clear ExpiresAt so purge never deletes pinned cards
        let mut burn_card = ClipboardItem {
            item_type: "Text".to_string(),
            content: "secret_pin_me".to_string(),
            sha256: "burn_pin".to_string(),
            ..Default::default()
        };
        let bid = db.insert_item(&mut burn_card).unwrap();
        db.set_item_expires_at(bid, "2020-01-01T00:00:00+08:00").unwrap();
        assert!(db.has_pending_burn_items());
        db.toggle_pin(bid).unwrap();
        assert!(!db.has_pending_burn_items());
        assert!(db.purge_expired_items_detailed().unwrap().is_empty());
        assert!(db.get_item_by_id(bid).unwrap().is_some());

        // 7. Backup & settings null safety: reject package.json; preserve v5 settings on v4 import; tolerate null JSON fields
        let bad_json = dir.join("package.json");
        fs::write(&bad_json, r#"{"name":"demo","version":"1.0.0"}"#).unwrap();
        let mut sm = SettingsManager::load_with_root(dir.clone());
        sm.settings.enable_text_expander = true;
        sm.settings.sensitive_burn_after_mins = 5;
        sm.save().unwrap();
        assert!(profile_backup::import_package(&bad_json, &mut sm, &db).is_err());
        assert!(sm.settings.enable_text_expander);

        let v4_bak = dir.join("v4_backup.json");
        fs::write(
            &v4_bak,
            r#"{"Version":"4.9.5","ExportedAt":"2026-01-01T00:00:00+08:00","CustomTags":[],"PinnedAndTaggedSnippets":[],"ThemeMode":"Dark"}"#,
        )
        .unwrap();
        profile_backup::import_package(&v4_bak, &mut sm, &db).unwrap();
        assert!(sm.settings.enable_text_expander, "v4 backup MUST NOT wipe v5 enable_text_expander");
        assert_eq!(sm.settings.sensitive_burn_after_mins, 5, "v4 backup MUST NOT wipe v5 burn timer");

        let null_dir = temp_dir("v500_null_settings");
        fs::write(
            null_dir.join("settings.json"),
            r#"{"ThemeMode":"Light","StorageDirectory":null,"EnableTextExpander":true}"#,
        )
        .unwrap();
        let sm_null = SettingsManager::load_with_root(null_dir.clone());
        assert_eq!(sm_null.settings.theme_mode, "Light");
        assert!(sm_null.settings.enable_text_expander);

        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&null_dir);
    }

    #[test]
    fn test_v500_wal_checkpoint_migration_and_user_images_path_preserved() {
        let old_dir = temp_dir("v500_wal_mig_old");
        let new_dir = temp_dir("v500_wal_mig_new");

        let db = DatabaseService::open(&old_dir).unwrap();
        let mut user_path_item = ClipboardItem {
            item_type: "Text".to_string(),
            content: "images/logo.png".to_string(),
            summary: "images/logo.png".to_string(),
            source_app: "VS Code".to_string(),
            sha256: "user_logo_path_hash".to_string(),
            ..Default::default()
        };
        db.insert_item(&mut user_path_item).unwrap();

        let mut latest_item = ClipboardItem {
            item_type: "Text".to_string(),
            content: "WAL fresh item must survive directory migration".to_string(),
            summary: "WAL fresh item".to_string(),
            source_app: "Notepad".to_string(),
            sha256: "wal_fresh_hash".to_string(),
            ..Default::default()
        };
        db.insert_item(&mut latest_item).unwrap();

        // Checkpoint WAL and migrate while DB is open -> new directory MUST contain all latest rows!
        db.checkpoint_wal();
        settings::try_migrate_directory_contents(&old_dir, &new_dir);

        let migrated_db = DatabaseService::open(&new_dir).unwrap();
        let items = migrated_db.get_recent_items("", "all", 50).unwrap();
        assert!(
            items.iter().any(|i| i.content == "WAL fresh item must survive directory migration"),
            "Fresh WAL-committed row must survive storage directory migration"
        );
        assert!(
            items.iter().any(|i| i.content == "images/logo.png"),
            "User-copied text path `images/logo.png` must NEVER be deleted on DB reopen"
        );

        drop(migrated_db);
        drop(db);
        let _ = fs::remove_dir_all(&old_dir);
        let _ = fs::remove_dir_all(&new_dir);
    }

    #[test]
    fn test_mega_excel_db_list_truncation_auto_rules_search_and_delete() {
        let dir = temp_dir("mega_excel_stress");
        let db = DatabaseService::open(&dir).expect("open db");

        // Build a ~10 MiB legacy Excel TSV payload (150,000+ rows with CJK, URLs, phones & tabs)
        let row = "财务预算表\t华东大区\t2026Q4\t13812345678\thttps://example.com/r?utm_source=x\t99887.65\r\n";
        let mega_excel = row.repeat(120_000);
        assert!(mega_excel.len() > 9 * 1024 * 1024);
        let mega_chars = mega_excel.chars().count() as i64;

        let mut mega_item = ClipboardItem {
            item_type: "Text".to_string(),
            content: mega_excel.clone(),
            summary: "财务预算表 华东大区 2026Q4...".to_string(),
            source_app: "Microsoft Excel".to_string(),
            source_process: "EXCEL".to_string(),
            char_count: mega_chars,
            sha256: lan_crypto::sha256_hex(mega_excel.as_bytes()),
            ..Default::default()
        };
        let mega_id = db.insert_item(&mut mega_item).expect("insert 10 MiB row");

        // 1. List query MUST project only LIST_PREVIEW_CONTENT_MAX_CHARS with content_truncated=true
        let t0 = std::time::Instant::now();
        let list = db.get_recent_items("", "all", 50).expect("list query");
        assert!(
            t0.elapsed().as_millis() < 2_000,
            "list query on 10 MiB row took too long: {:?}",
            t0.elapsed()
        );
        let listed = list.iter().find(|it| it.id == mega_id).expect("mega row listed");
        assert!(listed.content_truncated, "list row MUST be marked content_truncated");
        assert_eq!(
            listed.content.chars().count(),
            models::LIST_PREVIEW_CONTENT_MAX_CHARS
        );
        assert_eq!(listed.char_count, mega_chars);

        // 2. On-demand get_item_by_id MUST return 100% lossless full content
        let full = db
            .get_item_by_id(mega_id)
            .expect("get_item_by_id")
            .expect("mega row exists");
        assert!(!full.content_truncated);
        assert_eq!(full.content.len(), mega_excel.len());
        assert_eq!(full.content, mega_excel);

        // 3. Auto-rules on 10 MiB text must run in milliseconds, skip >256KB rewrite, still match prefix
        let mut settings = models::AppSettings::default();
        settings.auto_clean_url_tracking = true;
        settings.auto_merge_pdf_lines = true;
        settings.sensitive_burn_after_mins = 5;
        settings.custom_auto_rules.push(auto_rules::AutoRuleItem {
            id: "r_excel".to_string(),
            name: "Excel Rule".to_string(),
            enabled: true,
            match_process: "excel".to_string(),
            match_keyword: "财务预算".to_string(),
            is_regex: false,
            action_clean_url: true,
            action_tag: "报表".to_string(),
            action_pin: false,
            action_burn_mins: 0,
        });
        let t_rules = std::time::Instant::now();
        let out = auto_rules::evaluate_auto_rules(&settings, &mega_item);
        assert!(
            t_rules.elapsed().as_millis() < 500,
            "auto_rules stalled on 10 MiB payload: {:?}",
            t_rules.elapsed()
        );
        assert!(
            out.cleaned_content.is_none(),
            "oversized >256KB payload must NOT trigger auto-rewrite"
        );
        assert_eq!(out.auto_tag.as_deref(), Some("报表"));
        assert_eq!(out.burn_after_mins, 5);

        // 4. Table detector must be O(1) while full table conversion rejects >512KB payloads safely
        let t_tbl = std::time::Instant::now();
        assert!(text_transform::looks_like_markdown_or_excel_table(&mega_excel));
        assert!(
            t_tbl.elapsed().as_millis() < 50,
            "table detector must be O(1), took {:?}",
            t_tbl.elapsed()
        );
        assert!(text_transform::convert_markdown_excel_table(&mega_excel).is_none());

        // 5. Pinyin / regex / Chinese search against the 10 MiB DB stays bounded & fast
        let t_search = std::time::Instant::now();
        let hits_py = db.get_recent_items("cwys", "all", 20).expect("pinyin search");
        let hits_re = db.get_recent_items("/138\\d{8}/", "all", 20).expect("regex search");
        let hits_cn = db.get_recent_items("华东大区", "all", 20).expect("cn search");
        assert!(t_search.elapsed().as_millis() < 2_000);
        assert!(hits_py.iter().any(|it| it.id == mega_id));
        assert!(hits_re.iter().any(|it| it.id == mega_id));
        assert!(hits_cn.iter().any(|it| it.id == mega_id));

        // 6. Deleting an oversized legacy row removes it from SQLite WITHOUT buffering 10 MiB for undo
        let backups = db.delete_items_with_backup(&[mega_id]).expect("delete mega row");
        assert!(
            backups.is_empty(),
            "oversized >2M-char legacy row must skip in-memory undo snapshot"
        );
        assert!(db.get_item_by_id(mega_id).unwrap().is_none());

        drop(db);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_v519_link_category_legacy_compat_text_separation_and_backup_roundtrip() {
        let dir = std::env::temp_dir()
            .join(format!("copybox_v519_link_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let db = DatabaseService::open(&dir).expect("open db");
        db.clear_all().unwrap();

        let mut new_link = ClipboardItem {
            item_type: "Link".to_string(),
            content: "https://github.com/1Than499/CopyBox".to_string(),
            summary: "https://github.com/1Than499/CopyBox".to_string(),
            sha256: "v519_new_link".to_string(),
            ..Default::default()
        };
        let new_link_id = db.insert_item(&mut new_link).unwrap();

        let mut legacy_link = ClipboardItem {
            item_type: "Text".to_string(),
            content: "http://localhost:8080/dashboard".to_string(),
            summary: "http://localhost:8080/dashboard".to_string(),
            sha256: "v519_legacy_link".to_string(),
            is_pinned: true,
            ..Default::default()
        };
        let legacy_link_id = db.insert_item(&mut legacy_link).unwrap();

        let mut plain_text = ClipboardItem {
            item_type: "Text".to_string(),
            content: "普通工作备忘记录，不是网址".to_string(),
            summary: "普通工作备忘记录，不是网址".to_string(),
            sha256: "v519_plain_text".to_string(),
            ..Default::default()
        };
        let plain_id = db.insert_item(&mut plain_text).unwrap();

        let mut color_card = ClipboardItem {
            item_type: "Text".to_string(),
            content: "#0078D4".to_string(),
            summary: "#0078D4".to_string(),
            sha256: "v519_color_card".to_string(),
            ..Default::default()
        };
        let color_id = db.insert_item(&mut color_card).unwrap();

        // 1. Link category captures both new `ItemType=Link` and legacy `ItemType=Text` URLs
        let links = db.get_recent_items("", "link", 50).unwrap();
        let link_ids: Vec<i64> = links.iter().map(|i| i.id).collect();
        assert!(link_ids.contains(&new_link_id));
        assert!(link_ids.contains(&legacy_link_id));
        assert!(!link_ids.contains(&plain_id));
        assert!(!link_ids.contains(&color_id));

        // 2. Text category excludes URLs (both new and legacy) so links never clutter Text
        let texts = db.get_recent_items("", "text", 50).unwrap();
        let text_ids: Vec<i64> = texts.iter().map(|i| i.id).collect();
        assert!(text_ids.contains(&plain_id));
        assert!(text_ids.contains(&color_id));
        assert!(!text_ids.contains(&new_link_id));
        assert!(!text_ids.contains(&legacy_link_id));

        // 3. Pinned and Color categories coexist cleanly
        let pinned = db.get_recent_items("", "pinned", 50).unwrap();
        assert_eq!(pinned.len(), 1);
        assert_eq!(pinned[0].id, legacy_link_id);

        let colors = db.get_recent_items("", "color", 50).unwrap();
        assert_eq!(colors.len(), 1);
        assert_eq!(colors[0].id, color_id);

        // 4. `reset_view_on_show` survives settings save & profile backup roundtrip
        let mut sm = SettingsManager::load_with_root(dir.clone());
        sm.settings.reset_view_on_show = true;
        sm.save().unwrap();
        let bak_path = dir.join("v519_backup.json");
        profile_backup::export_package(&bak_path, &sm, &db).unwrap();

        let dir2 = std::env::temp_dir()
            .join(format!("copybox_v519_bak2_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir2).unwrap();
        let db2 = DatabaseService::open(&dir2).unwrap();
        let mut sm2 = SettingsManager::load_with_root(dir2.clone());
        assert!(!sm2.settings.reset_view_on_show);
        profile_backup::import_package(&bak_path, &mut sm2, &db2).unwrap();
        assert!(sm2.settings.reset_view_on_show);

        drop(db);
        drop(db2);
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&dir2);
    }

    #[test]
    fn test_v520_rich_text_persistence_prune_undo_edit_strip_and_wps_pict_safety() {
        use crate::card_meta::{classify_text_item_type, detect_is_code, extract_single_line_url};
        use crate::models::{
            RichFormatPayload, RichOutputMode, RICH_FORMAT_NAME_HTML, RICH_FORMAT_NAME_RTF,
            RICH_FMT_HTML, RICH_FMT_RTF,
        };
        use crate::sensitive::inspect_if_sensitive;

        // Audit regression assertions for v5.1.9 URL/Code classifier fixes
        let tech_url =
            "https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Function";
        assert!(!detect_is_code(tech_url));
        assert_eq!(classify_text_item_type(tech_url), "Link");
        assert!(extract_single_line_url("http://localhosting/test").is_none());
        assert!(extract_single_line_url("https://example.com\t表头说明").is_none());
        assert!(extract_single_line_url("http://localhost:8080/api").is_some());

        let dir = std::env::temp_dir()
            .join(format!("copybox_v520_rich_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();

        // Issue #33 comment guard: WPS RTF embeds image bytes as `\pict` hex digits that can contain
        // 16-19 digit bank-card-like substrings. Scanning ONLY plain text prevents false-positive stripping!
        let plain_body = "2026 Q4 产品发布汇总（含架构图）";
        let wps_rtf = format!(
            "{{\\rtf1\\ansi {{\\pict\\pngblip 89504e470d0a1a0a6222021234567890123{}}} {}}}",
            "00ff".repeat(400),
            plain_body
        );
        let html_payload =
            "Version:0.9\r\n<html><body><h2 style=\"color:#2563EB\">2026 Q4 产品发布汇总</h2><table><tr><td>指标</td><td>达标</td></tr></table></body></html>";
        assert!(
            inspect_if_sensitive(plain_body).is_none(),
            "plain text is non-sensitive and must preserve WPS RTF with \\pict hex"
        );

        let rich_id: i64;
        let pinned_rich_id: i64;
        let newer_rich_id: i64;
        {
            let db = DatabaseService::open(&dir).expect("open db");
            db.clear_all().unwrap();

            let mut item1 = ClipboardItem {
                item_type: "Text".to_string(),
                content: plain_body.to_string(),
                summary: plain_body.to_string(),
                sha256: "v520_rich_1".to_string(),
                pending_rich_formats: vec![
                    RichFormatPayload {
                        format_name: RICH_FORMAT_NAME_HTML.to_string(),
                        raw_bytes: html_payload.as_bytes().to_vec(),
                    },
                    RichFormatPayload {
                        format_name: RICH_FORMAT_NAME_RTF.to_string(),
                        raw_bytes: wps_rtf.as_bytes().to_vec(),
                    },
                ],
                ..Default::default()
            };
            rich_id = db.insert_item(&mut item1).unwrap();
            assert_eq!(item1.rich_format_mask, RICH_FMT_HTML | RICH_FMT_RTF);
            assert!(item1.pending_rich_formats.is_empty());

            let mut item_pin = ClipboardItem {
                item_type: "Text".to_string(),
                content: "置顶富文本表格".to_string(),
                summary: "置顶富文本表格".to_string(),
                sha256: "v520_rich_pin".to_string(),
                is_pinned: true,
                pending_rich_formats: vec![RichFormatPayload {
                    format_name: RICH_FORMAT_NAME_HTML.to_string(),
                    raw_bytes: b"<html><body><b>Pinned</b></body></html>".to_vec(),
                }],
                ..Default::default()
            };
            pinned_rich_id = db.insert_item(&mut item_pin).unwrap();

            let mut item_new = ClipboardItem {
                item_type: "Text".to_string(),
                content: "最新富文本条目".to_string(),
                summary: "最新富文本条目".to_string(),
                sha256: "v520_rich_new".to_string(),
                pending_rich_formats: vec![RichFormatPayload {
                    format_name: RICH_FORMAT_NAME_HTML.to_string(),
                    raw_bytes: b"<html><body><i>Newest</i></body></html>".to_vec(),
                }],
                ..Default::default()
            };
            newer_rich_id = db.insert_item(&mut item_new).unwrap();
        }

        // 1. Re-open database (simulates full app restart!) and verify lossless lazy retrieval + zero list bloat
        let db = DatabaseService::open(&dir).expect("reopen db");
        let list = db.get_recent_items("", "all", 20).unwrap();
        let listed1 = list.iter().find(|i| i.id == rich_id).expect("listed1");
        assert!(listed1.has_rich_formats());
        assert_eq!(listed1.rich_format_badge(), Some("HTML+RTF"));
        assert!(listed1.pending_rich_formats.is_empty(), "list rows must hold zero rich bytes in RAM");

        let loaded = db.get_item_rich_formats(rich_id).unwrap();
        assert_eq!(loaded.len(), 2);
        assert_eq!(
            loaded
                .iter()
                .find(|f| f.format_name == RICH_FORMAT_NAME_HTML)
                .unwrap()
                .raw_bytes,
            html_payload.as_bytes()
        );
        assert_eq!(
            loaded
                .iter()
                .find(|f| f.format_name == RICH_FORMAT_NAME_RTF)
                .unwrap()
                .raw_bytes,
            wps_rtf.as_bytes()
        );

        let usage = db.get_storage_usage();
        assert_eq!(usage.rich_item_count, 3);
        assert!(usage.rich_bytes > 0);

        // 2. Delete + 5-second Undo restores BOTH row AND compressed rich formats losslessly
        let backups = db.delete_items_with_backup(&[rich_id]).unwrap();
        assert_eq!(backups.len(), 1);
        assert_eq!(backups[0].rich_formats.len(), 2);
        assert!(db.get_item_rich_formats(rich_id).unwrap().is_empty());
        assert_eq!(db.restore_deleted_backups(&backups).unwrap(), 1);
        let after_undo = db.get_item_rich_formats(rich_id).unwrap();
        assert_eq!(after_undo.len(), 2);

        // 3. Retention pruning keeps newest `1` unpinned rich item + protects pinned item, keeping plain text!
        let pruned = db.prune_excess_rich_formats(1).unwrap();
        assert_eq!(pruned, 1);
        assert!(db.get_item_rich_formats(rich_id).unwrap().is_empty());
        assert!(db.get_item_by_id(rich_id).unwrap().is_some(), "plain text must survive rich prune");
        assert_eq!(db.get_item_rich_formats(newer_rich_id).unwrap().len(), 1);
        assert_eq!(db.get_item_rich_formats(pinned_rich_id).unwrap().len(), 1);

        // 4. Editing text content automatically clears stale rich formats
        assert!(db
            .update_item_content_and_summary(
                newer_rich_id,
                "Text",
                "手动编辑后的新正文",
                "手动编辑后的新正文",
                "v520_edited_sha",
            )
            .unwrap());
        let edited = db.get_item_by_id(newer_rich_id).unwrap().unwrap();
        assert!(!edited.has_rich_formats());
        assert!(db.get_item_rich_formats(newer_rich_id).unwrap().is_empty());

        // 5. One-click Clear Rich Cache removes remaining rich blobs while keeping all plain rows
        let (cleared_cnt, freed_bytes) = db.clear_all_rich_formats().unwrap();
        assert_eq!(cleared_cnt, 1);
        assert!(freed_bytes > 0);
        assert_eq!(db.get_storage_usage().rich_item_count, 0);
        assert!(db.get_item_by_id(pinned_rich_id).unwrap().is_some());

        // 6. Rich settings survive profile backup export/import roundtrip
        let mut sm = SettingsManager::load_with_root(dir.clone());
        assert!(sm.settings.preserve_rich_text);
        assert_eq!(sm.settings.effective_default_rich_output_mode(), RichOutputMode::Rich);
        assert_eq!(sm.settings.rich_text_max_item_mb, 4);
        assert_eq!(sm.settings.rich_text_max_items, 500);
        sm.settings.default_rich_output_mode = "Plain".to_string();
        sm.settings.rich_text_max_item_mb = 8;
        sm.settings.rich_text_max_items = 1000;
        let bak_path = dir.join("v520_bak.json");
        profile_backup::export_package(&bak_path, &sm, &db).unwrap();

        let dir2 = std::env::temp_dir()
            .join(format!("copybox_v520_bak2_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir2).unwrap();
        let db2 = DatabaseService::open(&dir2).unwrap();
        let mut sm2 = SettingsManager::load_with_root(dir2.clone());
        profile_backup::import_package(&bak_path, &mut sm2, &db2).unwrap();
        assert_eq!(sm2.settings.effective_default_rich_output_mode(), RichOutputMode::Plain);
        assert_eq!(sm2.settings.rich_text_max_item_mb, 8);
        assert_eq!(sm2.settings.rich_text_max_items, 1000);

        drop(db);
        drop(db2);
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&dir2);
    }

    #[test]
    fn test_issue42_snippet_sensitive_mask_db_migration_and_backup() {
        use crate::sensitive::{mask_entire_text, mask_snippet_preview};

        // 1. mask_entire_text hides all plaintext across multiple lines & caps preview to 3 lines
        let single = mask_entire_text("my-secret-pw");
        assert!(!single.contains("my") && !single.contains("pw"));
        assert!(single.chars().all(|c| c == '•'));
        let multi = mask_entire_text("line1\nline2\nline3\nline4");
        assert!(multi.ends_with('…'));
        assert_eq!(multi.lines().count(), 3);
        assert!(mask_entire_text("   \n  ").is_empty());

        // 2. mask_snippet_preview respects manual flag even when global auto_mask is OFF
        let manual = mask_snippet_preview("internal-pass-1234", true, false).unwrap();
        assert!(manual.is_sensitive);
        assert_eq!(manual.badge_key, "MaskTagHidden");
        assert!(!manual.masked_text.contains("internal"));
        assert!(!manual.masked_text.contains("1234"));

        // Manual flag preserves detected specific badge while STILL hiding entire text (no head/tail leak!)
        let api_manual =
            mask_snippet_preview("sk-proj-1234567890abcdef1234", true, false).unwrap();
        assert_eq!(api_manual.badge_key, "MaskTagApiKey");
        assert!(!api_manual.masked_text.contains("sk-"));
        assert!(!api_manual.masked_text.contains("1234"));

        // Auto detection works when auto_mask is ON and force_sensitive is OFF
        assert!(mask_snippet_preview("sk-proj-1234567890abcdef1234", false, true).is_some());
        assert!(mask_snippet_preview("hello world", false, true).is_none());
        assert!(mask_snippet_preview("sk-proj-1234567890abcdef1234", false, false).is_none());

        // 3. DB CRUD + toggle_snippet_sensitive + profile backup roundtrip
        let dir = temp_dir("issue42_snip_mask");
        let db = DatabaseService::open(&dir).unwrap();
        let mut sn = crate::models::SnippetItem {
            title: "数据库账号".to_string(),
            content: "admin / super_secret_pw".to_string(),
            folder: "运维".to_string(),
            shortcut_alias: "dbpwd".to_string(),
            is_sensitive: true,
            ..Default::default()
        };
        let sid = db.insert_snippet(&mut sn).unwrap();
        let loaded = db.get_snippet_by_id(sid).unwrap().unwrap();
        assert!(loaded.is_sensitive);

        assert!(!db.toggle_snippet_sensitive(sid).unwrap());
        assert!(!db.get_snippet_by_id(sid).unwrap().unwrap().is_sensitive);
        assert!(db.toggle_snippet_sensitive(sid).unwrap());
        assert!(db.get_snippet_by_id(sid).unwrap().unwrap().is_sensitive);

        let sm = SettingsManager::load_with_root(dir.clone());
        let bak_path = dir.join("issue42_bak.json");
        profile_backup::export_package(&bak_path, &sm, &db).unwrap();

        let dir2 = temp_dir("issue42_snip_mask2");
        let db2 = DatabaseService::open(&dir2).unwrap();
        let mut sm2 = SettingsManager::load_with_root(dir2.clone());
        profile_backup::import_package(&bak_path, &mut sm2, &db2).unwrap();
        let restored = db2.get_all_snippets().unwrap();
        assert_eq!(restored.len(), 1);
        assert!(restored[0].is_sensitive);

        // 4. Legacy DB missing `IsSensitive` column migrates cleanly on open
        let dir_legacy = temp_dir("issue42_legacy_db");
        let legacy_db_path = dir_legacy.join("clipboard.db");
        {
            let conn = rusqlite::Connection::open(&legacy_db_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE Snippets (
                    Id INTEGER PRIMARY KEY AUTOINCREMENT,
                    SnippetType TEXT NOT NULL DEFAULT 'Text',
                    Title TEXT NOT NULL DEFAULT '',
                    Content TEXT NOT NULL,
                    Folder TEXT NOT NULL DEFAULT '',
                    ShortcutAlias TEXT NOT NULL DEFAULT '',
                    IsPinned INTEGER NOT NULL DEFAULT 0,
                    UseCount INTEGER NOT NULL DEFAULT 0,
                    SortOrder INTEGER NOT NULL DEFAULT 0,
                    CreatedAt TEXT NOT NULL,
                    UpdatedAt TEXT NOT NULL
                );
                INSERT INTO Snippets (Title, Content, CreatedAt, UpdatedAt)
                VALUES ('旧片段', 'legacy content', '2026-01-01T00:00:00', '2026-01-01T00:00:00');",
            )
            .unwrap();
        }
        let legacy_db = DatabaseService::open(&dir_legacy).unwrap();
        let legacy_snips = legacy_db.get_all_snippets().unwrap();
        assert_eq!(legacy_snips.len(), 1);
        assert!(!legacy_snips[0].is_sensitive);
        assert!(legacy_db.toggle_snippet_sensitive(legacy_snips[0].id).unwrap());

        // 5. Legacy full-data snapshot lacking `IsSensitive` imports without error
        let dir_snap = temp_dir("issue42_legacy_snap");
        let snap_path = dir_snap.join("legacy_snap.db");
        {
            let conn = rusqlite::Connection::open(&snap_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE CustomTags (Id INTEGER PRIMARY KEY, TagName TEXT, TagIcon TEXT, SortOrder INTEGER, CreatedAt TEXT);
                 CREATE TABLE ClipboardItems (Id INTEGER PRIMARY KEY, ItemType TEXT, Content TEXT, Summary TEXT, SourceApp TEXT, SourceProcess TEXT, CreatedAt TEXT, IsPinned INTEGER, CharCount INTEGER, Sha256 TEXT, CustomTag TEXT, OcrText TEXT, SortOrder INTEGER, ExpiresAt TEXT, RichFormatMask INTEGER DEFAULT 0, RichTotalBytes INTEGER DEFAULT 0);
                 CREATE TABLE ClipboardRichFormats (ItemId INTEGER, FormatName TEXT, Payload BLOB, RawSize INTEGER);
                 CREATE TABLE Snippets (Id INTEGER PRIMARY KEY AUTOINCREMENT, SnippetType TEXT, Title TEXT, Content TEXT, Folder TEXT, ShortcutAlias TEXT, IsPinned INTEGER, UseCount INTEGER, SortOrder INTEGER, CreatedAt TEXT, UpdatedAt TEXT);
                 INSERT INTO Snippets (SnippetType, Title, Content, Folder, ShortcutAlias, IsPinned, UseCount, SortOrder, CreatedAt, UpdatedAt)
                 VALUES ('Text', '旧备份片段', 'from old backup', '', '', 0, 0, 1000, '2026-01-01T00:00:00', '2026-01-01T00:00:00');",
            )
            .unwrap();
        }
        let merge_counts = db2.merge_full_data_snapshot(&snap_path).unwrap();
        assert_eq!(merge_counts.snippets_added, 1);

        drop(db);
        drop(db2);
        drop(legacy_db);
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&dir2);
        let _ = fs::remove_dir_all(&dir_legacy);
        let _ = fs::remove_dir_all(&dir_snap);
    }

    #[test]
    fn test_v523_mask_entire_text_and_snippet_preview_large_text_bounds() {
        use crate::sensitive::{mask_entire_text, mask_snippet_preview};

        let mut big = String::with_capacity(64 * 1024);
        for i in 0..5000 {
            big.push_str(&format!("第{i}行 密码片段测试数据 中文字符边界校验\n"));
        }
        assert!(big.len() > 32 * 1024);

        let masked = mask_entire_text(&big);
        assert!(masked.ends_with('…'));
        assert_eq!(masked.lines().count(), 3);
        for line in masked.lines() {
            let clean = line.trim_end_matches('…');
            let dots = clean.chars().count();
            assert!((8..=16).contains(&dots), "unexpected dot count: {dots}");
            assert!(clean.chars().all(|c| c == '•'));
        }

        // UTF-8 prefix truncation must never panic on multi-byte CJK input
        let forced = mask_snippet_preview(&big, true, false).expect("forced mask");
        assert!(forced.is_sensitive);
        assert_eq!(forced.badge_key, "MaskTagHidden");
        assert!(forced.masked_text.ends_with('…'));

        assert!(mask_snippet_preview(&big, false, true).is_none());

        // Short secret within prefix still retains exact badge key
        let secret = "api_key = sk-1234567890abcdefghijklmnop\n".to_string() + &big;
        let detected = mask_snippet_preview(&secret, true, true).expect("secret detected");
        assert!(detected.is_sensitive);
        assert_ne!(detected.badge_key, "MaskTagHidden");
        assert!(!detected.masked_text.contains("sk-1234"));
    }

    #[test]
    fn test_sidebar_hide_delay_and_opacity_backup_roundtrip() {
        let mut s = models::AppSettings::default();
        assert_eq!(s.sidebar_hide_delay_ms, 150);
        assert_eq!(s.effective_sidebar_hide_delay_ms(), 150);

        s.sidebar_hide_delay_ms = -50;
        assert_eq!(s.effective_sidebar_hide_delay_ms(), 0);
        s.sidebar_hide_delay_ms = 5000;
        assert_eq!(s.effective_sidebar_hide_delay_ms(), 2000);
        s.sanitize();
        assert_eq!(s.sidebar_hide_delay_ms, 2000);

        let legacy: models::AppSettings =
            serde_json::from_str(r#"{"WindowMode":"Sidebar","SidebarEdgeDelayMs":250}"#)
                .expect("legacy deserialize");
        assert_eq!(legacy.sidebar_edge_delay_ms, 250);
        assert_eq!(legacy.sidebar_hide_delay_ms, 150);

        // Backup & restore roundtrip preserves 100% transparency (0.0) and sidebar wake/retract delays
        let dir1 = temp_dir("backup_op_src");
        let dir2 = temp_dir("backup_op_dst");
        let db1 = DatabaseService::open(&dir1).unwrap();
        let db2 = DatabaseService::open(&dir2).unwrap();
        let mut mgr1 = SettingsManager::load_with_root(dir1.clone());
        mgr1.settings.window_opacity = 0.0;
        mgr1.settings.sidebar_edge_delay_ms = 300;
        mgr1.settings.sidebar_hide_delay_ms = 0;

        let pkg_path = dir1.join("op_delays.copybox.json");
        profile_backup::export_package(&pkg_path, &mgr1, &db1).unwrap();

        let mut mgr2 = SettingsManager::load_with_root(dir2.clone());
        assert!(mgr2.settings.window_opacity > 0.5);
        assert_eq!(mgr2.settings.sidebar_hide_delay_ms, 150);

        profile_backup::import_package(&pkg_path, &mut mgr2, &db2).unwrap();
        assert!((mgr2.settings.window_opacity - 0.0).abs() < 1e-9);
        assert_eq!(mgr2.settings.sidebar_edge_delay_ms, 300);
        assert_eq!(mgr2.settings.sidebar_hide_delay_ms, 0);

        drop(db1);
        drop(db2);
        let _ = fs::remove_dir_all(&dir1);
        let _ = fs::remove_dir_all(&dir2);
    }

    #[test]
    fn test_batch_compressed_rich_formats_zero_recompress_roundtrip() {
        use crate::models::{ClipboardItem, RichFormatPayload, RICH_FORMAT_NAME_HTML, RICH_FORMAT_NAME_RTF};
        use crate::rich_compress::compress_rich_bytes;

        let dir1 = temp_dir("rich_batch_src");
        let dir2 = temp_dir("rich_batch_dst");
        let db1 = DatabaseService::open(&dir1).unwrap();
        let db2 = DatabaseService::open(&dir2).unwrap();

        let html = b"Version:0.9\r\n<html><body><b>CopyBox v5.2.5</b></body></html>".to_vec();
        let rtf = br"{\rtf1\ansi\b CopyBox v5.2.5\b0}".to_vec();
        let mut it1 = ClipboardItem {
            item_type: "Text".to_string(),
            content: "CopyBox v5.2.5".to_string(),
            sha256: "sha_rich_batch_1".to_string(),
            pending_rich_formats: vec![
                RichFormatPayload {
                    format_name: RICH_FORMAT_NAME_HTML.to_string(),
                    raw_bytes: html.clone(),
                },
                RichFormatPayload {
                    format_name: RICH_FORMAT_NAME_RTF.to_string(),
                    raw_bytes: rtf.clone(),
                },
            ],
            ..Default::default()
        };
        db1.insert_item(&mut it1).unwrap();
        assert!(it1.id > 0);

        let empty_map = db1.get_compressed_rich_formats_batch(&[], 512 * 1024).unwrap();
        assert!(empty_map.is_empty());

        let batch = db1
            .get_compressed_rich_formats_batch(&[it1.id], 512 * 1024)
            .unwrap();
        let rows = batch.get(&it1.id).expect("compressed rich rows");
        assert_eq!(rows.len(), 2);

        // Destination DB has matching row without rich formats, plus one already populated
        let mut dst_empty = ClipboardItem {
            item_type: "Text".to_string(),
            content: "CopyBox v5.2.5".to_string(),
            sha256: "sha_rich_batch_1".to_string(),
            ..Default::default()
        };
        db2.insert_item(&mut dst_empty).unwrap();

        let mut dst_existing = ClipboardItem {
            item_type: "Text".to_string(),
            content: "Already rich".to_string(),
            sha256: "sha_rich_batch_existing".to_string(),
            pending_rich_formats: vec![RichFormatPayload {
                format_name: RICH_FORMAT_NAME_HTML.to_string(),
                raw_bytes: b"<b>keep</b>".to_vec(),
            }],
            ..Default::default()
        };
        db2.insert_item(&mut dst_existing).unwrap();

        let entries = vec![
            (
                "sha_rich_batch_1".to_string(),
                vec![
                    (
                        RICH_FORMAT_NAME_HTML.to_string(),
                        compress_rich_bytes(&html),
                        html.len() as i64,
                    ),
                    (
                        RICH_FORMAT_NAME_RTF.to_string(),
                        compress_rich_bytes(&rtf),
                        rtf.len() as i64,
                    ),
                    // Unknown format name or non-positive raw size must be ignored
                    ("UnknownFmt".to_string(), vec![1, 2, 3], 3),
                    (RICH_FORMAT_NAME_HTML.to_string(), vec![1, 2, 3], 0),
                ],
            ),
            (
                "sha_rich_batch_existing".to_string(),
                vec![(
                    RICH_FORMAT_NAME_HTML.to_string(),
                    compress_rich_bytes(b"<b>overwrite_bad</b>"),
                    20,
                )],
            ),
        ];
        let attached = db2.attach_missing_compressed_rich_formats_tx(&entries).unwrap();
        assert_eq!(attached, 1);

        let restored = db2.get_item_rich_formats(dst_empty.id).unwrap();
        assert_eq!(restored.len(), 2);
        assert!(restored.iter().any(|r| r.format_name == RICH_FORMAT_NAME_HTML && r.raw_bytes == html));
        assert!(restored.iter().any(|r| r.format_name == RICH_FORMAT_NAME_RTF && r.raw_bytes == rtf));

        let kept = db2.get_item_rich_formats(dst_existing.id).unwrap();
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].raw_bytes, b"<b>keep</b>");

        drop(db1);
        drop(db2);
        let _ = fs::remove_dir_all(&dir1);
        let _ = fs::remove_dir_all(&dir2);
    }
}
