pub mod clipboard;
pub mod hotkey;
pub mod media;
pub mod memory;
pub mod ocr;
pub mod ole_dnd;
pub mod paste;
pub mod sound;
pub mod sys_ctrl;
pub mod tray;
pub mod window_fx;

#[cfg(test)]
mod tests {
    use super::*;
    use copybox_core::models::AppSettings;

    #[test]
    fn test_memory_sound_hotkey_and_ocr_cjk_cleanup() {
        let mem_bytes = memory::get_private_working_set_bytes();
        assert!(mem_bytes > 0);
        let fmt = memory::get_formatted_memory_usage();
        assert!(fmt.ends_with(" MB"));

        let wav = sound::synthesize_dual_tone_wav(587.33, 880.0, 42, 0.08);
        assert_eq!(&wav[0..4], b"RIFF");
        assert!(wav.len() > 44);

        let (mods, vk) = hotkey::try_parse_hotkey_gesture("Ctrl+Alt+S").expect("parse hotkey");
        assert!(mods != 0 && vk == b'S' as u32);
        assert!(hotkey::try_parse_hotkey_gesture("S").is_none());

        assert_eq!(
            ocr::clean_cjk_ocr_spaces("你 好 世 界 CopyBox v4.0 测 试"),
            "你好世界 CopyBox v4.0 测试"
        );

        let mut s = AppSettings::default();
        s.custom_privacy_blacklist = "SecApp.exe, MyVault".to_string();
        assert!(clipboard::is_process_blacklisted("1Password", &s));
        assert!(clipboard::is_process_blacklisted("SecApp", &s));
        assert!(!clipboard::is_process_blacklisted("Code", &s));

        let ip = sys_ctrl::get_best_lan_ip();
        assert!(!ip.is_empty());

        let mon = window_fx::get_target_monitor_bounds("Primary");
        assert!(mon.monitor_rect.right > mon.monitor_rect.left);
        assert!(mon.dpi_scale_x >= 1.0);

        assert!(ole_dnd::verify_data_object_roundtrip(
            "CopyBox OLE test",
            r"C:\nonexistent_copybox_fallback_test.png"
        ));

        // Verify real Windows Explorer-identical SHCreateDataObject on an existing temp file + integrity RID API
        assert!(sys_ctrl::get_current_process_integrity_rid() >= 0x1000);
        let tmp_file = std::env::temp_dir().join("copybox_ole_shell_test.txt");
        let _ = std::fs::write(&tmp_file, b"copybox-shell-dnd-test");
        unsafe {
            let _ = windows::Win32::System::Ole::OleInitialize(None);
        }
        let shell_ok = ole_dnd::verify_shell_data_object_on_real_file(&tmp_file);
        unsafe {
            windows::Win32::System::Ole::OleUninitialize();
        }
        let _ = std::fs::remove_file(&tmp_file);
        assert!(shell_ok);
    }

    #[test]
    fn test_wasapi_and_media_and_dib_alpha_fix() {
        let (vol, _muted) = sys_ctrl::get_master_volume();
        assert!((0..=100).contains(&vol));

        let _media = media::query_current_media();

        let mut fake_dib = vec![10, 20, 30, 0, 40, 50, 60, 0];
        clipboard::fix_dib_zero_alpha(&mut fake_dib);
        assert_eq!(fake_dib[3], 255);
        assert_eq!(fake_dib[7], 255);
    }
}
