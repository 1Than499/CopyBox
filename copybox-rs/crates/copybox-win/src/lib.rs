#![cfg(windows)]

pub mod app_icon;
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
pub mod updater;
pub mod webdav;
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

    #[test]
    fn test_cursor_popup_rect_flip_clamp_and_hidpi() {
        use windows::Win32::Foundation::{POINT, RECT};
        let mon = window_fx::MonitorBounds {
            monitor_rect: RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            },
            work_rect: RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1032, // 48px Taskbar at bottom
            },
            dpi_scale_x: 1.5,
            dpi_scale_y: 1.5,
        };

        // 1. Center of monitor, NearCursor: places cleanly to bottom-right of cursor
        let (x, y, w, h) = window_fx::compute_cursor_popup_rect_in_bounds(
            POINT { x: 400, y: 200 },
            mon,
            360.0,
            560.0,
            false,
        );
        assert_eq!(w, 540); // 360 * 1.5
        assert_eq!(h, 840); // 560 * 1.5
        assert!(x > 400 && x + w <= 1920);
        assert!(y >= 0 && y + h <= 1032);

        // 2. Near bottom-right corner: flips left & clamps above Taskbar (never clips!)
        let (x2, y2, w2, h2) = window_fx::compute_cursor_popup_rect_in_bounds(
            POINT { x: 1880, y: 1000 },
            mon,
            360.0,
            560.0,
            false,
        );
        assert!(x2 < 1880 && x2 >= 0);
        assert!(x2 + w2 <= 1920);
        assert!(y2 >= 0 && y2 + h2 <= 1032);

        // 3. CenterOnCursor near top-left edge: clamps cleanly inside work_rect
        let (x3, y3, w3, h3) = window_fx::compute_cursor_popup_rect_in_bounds(
            POINT { x: 20, y: 20 },
            mon,
            780.0,
            500.0,
            true,
        );
        assert!(x3 >= 0 && x3 + w3 <= 1920);
        assert!(y3 >= 0 && y3 + h3 <= 1032);
    }

    #[test]
    fn test_startup_path_auto_heal_when_moved_from_folder_a_to_b() {
        use std::path::Path;
        use sys_ctrl::{
            decide_startup_sync, format_startup_command, parse_startup_exe_path,
            StartupSyncDecision,
        };

        let exe_a = Path::new(r"D:\工具软件\Folder A\CopyBox.exe");
        let exe_b = Path::new(r"D:\我的应用\Folder B\CopyBox.exe");
        let cmd_a = format_startup_command(exe_a);
        let cmd_b = format_startup_command(exe_b);
        assert_eq!(cmd_a, "\"D:\\工具软件\\Folder A\\CopyBox.exe\" --silent");
        assert_eq!(
            format_startup_command(Path::new(r"\\?\D:\我的应用\Folder B\CopyBox.exe")),
            cmd_b
        );
        assert_eq!(
            parse_startup_exe_path(&cmd_a).as_deref(),
            Some(r"D:\工具软件\Folder A\CopyBox.exe")
        );
        assert_eq!(
            parse_startup_exe_path(r"D:\FolderA\CopyBox.exe --silent").as_deref(),
            Some(r"D:\FolderA\CopyBox.exe")
        );

        // 1. Whole portable folder moved A -> B (settings.json has StartWithWindows=true, registry still points to A)
        assert_eq!(
            decide_startup_sync(true, Some(&cmd_a), false, exe_b),
            StartupSyncDecision::WriteCurrentExe {
                set_setting_true: false
            }
        );
        // Even if old A copy still exists on disk, B's explicit StartWithWindows=true must update registry to B!
        assert_eq!(
            decide_startup_sync(true, Some(&cmd_a), true, exe_b),
            StartupSyncDecision::WriteCurrentExe {
                set_setting_true: false
            }
        );

        // 2. Already synced to B -> KeepAsIs (zero redundant registry writes)
        assert_eq!(
            decide_startup_sync(true, Some(&cmd_b), true, exe_b),
            StartupSyncDecision::KeepAsIs
        );

        // 3. Only CopyBox.exe moved A -> B (no settings.json, so setting defaults false; registry points to dead A)
        assert_eq!(
            decide_startup_sync(false, Some(&cmd_a), false, exe_b),
            StartupSyncDecision::WriteCurrentExe {
                set_setting_true: true
            }
        );

        // 4. Another intact installation still exists at A, and B is a fresh test copy (setting=false) -> DO NOT hijack A!
        assert_eq!(
            decide_startup_sync(false, Some(&cmd_a), true, exe_b),
            StartupSyncDecision::KeepAsIs
        );

        // 5. Registry points to B itself while settings.json was reset (setting=false) -> sync UI setting back to true
        assert_eq!(
            decide_startup_sync(false, Some(&cmd_b), true, exe_b),
            StartupSyncDecision::SetSettingTrueOnly
        );

        // 6. Autostart explicitly disabled (no registry entry, setting=false) -> KeepAsIs
        assert_eq!(
            decide_startup_sync(false, None, false, exe_b),
            StartupSyncDecision::KeepAsIs
        );
    }

    #[test]
    fn test_file_output_mode_both_writes_hdrop_and_text_to_clipboard() {
        let _clip_lock = clipboard::CLIPBOARD_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        use copybox_core::models::{ClipboardItem, FileOutputMode};
        use windows::Win32::System::DataExchange::IsClipboardFormatAvailable;
        use windows::Win32::System::Ole::{CF_HDROP, CF_UNICODETEXT};

        let tmp_file = std::env::temp_dir().join("copybox_file_mode_both_test.txt");
        std::fs::write(&tmp_file, b"copybox-dual-format-test").unwrap();
        let path_str = tmp_file.to_string_lossy().into_owned();

        let mut item = ClipboardItem::default();
        item.item_type = "File".to_string();
        item.content = path_str.clone();
        let settings = AppSettings::default();
        let guard = clipboard::ClipboardGuard::new();

        // 1. Mode::Path -> CF_UNICODETEXT present, CF_HDROP absent
        assert!(paste::copy_item_to_clipboard_with_mode(
            &item,
            &settings,
            &guard,
            None,
            false,
            FileOutputMode::Path
        ));
        unsafe {
            assert!(IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).is_ok());
            assert!(IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_err());
        }
        assert_eq!(
            clipboard::get_clipboard_text().as_deref(),
            Some(path_str.as_str())
        );

        // 2. Mode::File -> CF_HDROP present, CF_UNICODETEXT absent
        assert!(paste::copy_item_to_clipboard_with_mode(
            &item,
            &settings,
            &guard,
            None,
            false,
            FileOutputMode::File
        ));
        unsafe {
            assert!(IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_ok());
            assert!(IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).is_err());
        }

        // 3. Mode::Both -> BOTH CF_HDROP and CF_UNICODETEXT present simultaneously!
        assert!(paste::copy_item_to_clipboard_with_mode(
            &item,
            &settings,
            &guard,
            None,
            false,
            FileOutputMode::Both
        ));
        unsafe {
            assert!(
                IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_ok(),
                "Both mode must provide CF_HDROP for file-aware apps"
            );
            assert!(
                IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).is_ok(),
                "Both mode must also provide CF_UNICODETEXT for text editors/terminals"
            );
        }
        assert_eq!(
            clipboard::get_clipboard_text().as_deref(),
            Some(path_str.as_str())
        );

        // 4. Mode::Sequential copy-only -> ALSO writes dual-format (CF_HDROP + CF_UNICODETEXT)
        assert!(paste::copy_item_to_clipboard_with_mode(
            &item,
            &settings,
            &guard,
            None,
            false,
            FileOutputMode::Sequential
        ));
        unsafe {
            assert!(IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_ok());
            assert!(IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).is_ok());
        }

        let _ = std::fs::remove_file(&tmp_file);
    }

    #[test]
    fn test_file_ole_drag_forbids_move_effect_to_protect_source_files() {
        use windows::Win32::System::Ole::{DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE};

        let file_eff = ole_dnd::allowed_drag_effects(true);
        assert_ne!(file_eff.0 & DROPEFFECT_COPY.0, 0);
        assert_ne!(file_eff.0 & DROPEFFECT_LINK.0, 0);
        assert_eq!(
            file_eff.0 & DROPEFFECT_MOVE.0,
            0,
            "File drags from CopyBox must NEVER allow DROPEFFECT_MOVE (protects Desktop/source files!)"
        );

        let text_eff = ole_dnd::allowed_drag_effects(false);
        assert_ne!(text_eff.0 & DROPEFFECT_COPY.0, 0);
        assert_ne!(text_eff.0 & DROPEFFECT_MOVE.0, 0);
    }

    #[test]
    fn test_lan_ip_skips_mihomo_tun_vpn_and_virtual_adapters() {
        use std::net::Ipv4Addr;
        use sys_ctrl::{is_excluded_lan_ipv4, is_virtual_or_tunnel_adapter, select_best_lan_ip, LanAdapterCandidate};

        // 1. Live machine check: even when mihomo TUN ("Meta" / 198.18.0.1) is Up with lowest metric,
        //    get_best_lan_ip() MUST NEVER return 198.18.x.x or 100.64.x.x!
        let live_ip = sys_ctrl::get_best_lan_ip();
        println!("Live get_best_lan_ip() = {live_ip}");
        if let Ok(v4) = live_ip.parse::<Ipv4Addr>() {
            assert!(
                !v4.octets().starts_with(&[198, 18]) && !v4.octets().starts_with(&[198, 19]),
                "get_best_lan_ip() must NEVER return mihomo TUN IP (got {live_ip})"
            );
        }

        // 2. Unit assertions on IP range & adapter name filters
        assert!(is_excluded_lan_ipv4(Ipv4Addr::new(198, 18, 0, 1)));
        assert!(is_excluded_lan_ipv4(Ipv4Addr::new(198, 19, 255, 1)));
        assert!(is_excluded_lan_ipv4(Ipv4Addr::new(100, 64, 0, 1)));
        assert!(is_excluded_lan_ipv4(Ipv4Addr::new(100, 101, 5, 8)));
        assert!(is_excluded_lan_ipv4(Ipv4Addr::new(169, 254, 60, 44)));
        assert!(is_excluded_lan_ipv4(Ipv4Addr::new(127, 0, 0, 1)));
        assert!(!is_excluded_lan_ipv4(Ipv4Addr::new(192, 168, 31, 23)));
        assert!(!is_excluded_lan_ipv4(Ipv4Addr::new(10, 20, 30, 40)));
        assert!(!is_excluded_lan_ipv4(Ipv4Addr::new(172, 16, 8, 99)));

        // Hardware NICs must NOT be false-matched
        assert!(!is_virtual_or_tunnel_adapter(6, "以太网", "Realtek PCIe GbE Family Controller"));
        assert!(!is_virtual_or_tunnel_adapter(71, "WLAN", "Intel(R) Wi-Fi 6 AX201 160MHz"));
        assert!(!is_virtual_or_tunnel_adapter(6, "Ethernet", "Realtek Gaming 2.5GbE Family Controller"));

        // mihomo / Clash / sing-box / Wintun / WSL / VMware / Tailscale MUST be rejected
        assert!(is_virtual_or_tunnel_adapter(53, "Meta", "Meta Tunnel"));
        assert!(is_virtual_or_tunnel_adapter(6, "Meta", "Meta Tunnel"));
        assert!(is_virtual_or_tunnel_adapter(6, "Clash", "Wintun Userspace Tunnel"));
        assert!(is_virtual_or_tunnel_adapter(6, "mihomo", "WireGuard Tunnel"));
        assert!(is_virtual_or_tunnel_adapter(6, "sing-box", "sing-tun"));
        assert!(is_virtual_or_tunnel_adapter(6, "vEthernet (WSL)", "Hyper-V Virtual Ethernet Adapter"));
        assert!(is_virtual_or_tunnel_adapter(6, "VMware Network Adapter VMnet8", "VMware Virtual Ethernet"));

        // 3. Realistic multi-adapter ranking: mihomo TUN (metric 0) + WSL + VMware + Tailscale + real LAN
        let candidates = vec![
            LanAdapterCandidate {
                ip: Ipv4Addr::new(198, 18, 0, 1),
                friendly_name: "Meta".to_string(),
                description: "Meta Tunnel".to_string(),
                if_type: 53,
                is_up: true,
                has_real_gateway: false,
                has_real_mac: false,
                ipv4_metric: 0,
            },
            LanAdapterCandidate {
                ip: Ipv4Addr::new(172, 19, 0, 1),
                friendly_name: "FlClash".to_string(),
                description: "Wintun Userspace Tunnel".to_string(),
                if_type: 6,
                is_up: true,
                has_real_gateway: true,
                has_real_mac: false,
                ipv4_metric: 1,
            },
            LanAdapterCandidate {
                ip: Ipv4Addr::new(172, 24, 16, 1),
                friendly_name: "vEthernet (WSL)".to_string(),
                description: "Hyper-V Virtual Ethernet Adapter".to_string(),
                if_type: 6,
                is_up: true,
                has_real_gateway: false,
                has_real_mac: true,
                ipv4_metric: 15,
            },
            LanAdapterCandidate {
                ip: Ipv4Addr::new(100, 100, 1, 2),
                friendly_name: "Tailscale".to_string(),
                description: "Tailscale Tunnel".to_string(),
                if_type: 53,
                is_up: true,
                has_real_gateway: false,
                has_real_mac: false,
                ipv4_metric: 5,
            },
            LanAdapterCandidate {
                ip: Ipv4Addr::new(192, 168, 31, 23),
                friendly_name: "以太网".to_string(),
                description: "Realtek PCIe GbE Family Controller".to_string(),
                if_type: 6,
                is_up: true,
                has_real_gateway: true,
                has_real_mac: true,
                ipv4_metric: 25,
            },
            LanAdapterCandidate {
                ip: Ipv4Addr::new(192, 168, 50, 99),
                friendly_name: "WLAN".to_string(),
                description: "Intel(R) Wi-Fi 6 AX201 160MHz".to_string(),
                if_type: 71,
                is_up: false, // Disconnected!
                has_real_gateway: true,
                has_real_mac: true,
                ipv4_metric: 20,
            },
        ];
        assert_eq!(select_best_lan_ip(&candidates).as_deref(), Some("192.168.31.23"));
    }

    #[test]
    fn test_issue28_startup_approved_runasadmin_sid_and_task_scheduler_xml() {
        use std::path::Path;
        use sys_ctrl::{
            build_startup_task_xml, compat_flags_contain_runasadmin, evaluate_startup_diagnostics,
            format_startup_command, get_current_user_sid, is_startup_approved_disabled,
            is_valid_windows_sid, parse_startup_task_xml, StartupHealth, StartupTaskInfo,
            StartupTaskProbe,
        };

        // 1. Windows 10/11 StartupApproved\Run binary bit semantics
        assert!(!is_startup_approved_disabled(&[]));
        assert!(!is_startup_approved_disabled(&[0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
        assert!(!is_startup_approved_disabled(&[0x06, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
        assert!(is_startup_approved_disabled(&[0x03, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
        assert!(is_startup_approved_disabled(&[0x07, 0x01, 0x02, 0x03]));

        // 2. AppCompatFlags\Layers RUNASADMIN parser & SID validation (blocks XML injection)
        assert!(compat_flags_contain_runasadmin("~ RUNASADMIN HIGHDPIAWARE"));
        assert!(compat_flags_contain_runasadmin("runasadmin"));
        assert!(!compat_flags_contain_runasadmin("~ HIGHDPIAWARE WIN8RTM"));
        assert!(is_valid_windows_sid("S-1-5-21-3623811015-3361044348-30300820-1013"));
        assert!(!is_valid_windows_sid(""));
        assert!(!is_valid_windows_sid("S-1-5"));
        assert!(!is_valid_windows_sid("S-1-5-21</UserId><Exec>"));

        // 3. Pure Win32 current user SID retrieval (no subprocess)
        let sid = get_current_user_sid().expect("current user SID must resolve");
        assert!(is_valid_windows_sid(&sid), "unexpected SID format: {sid}");

        // 4. Task Scheduler XML generation & roundtrip parsing with spaces, CJK, and `&`
        let exe = Path::new(r"D:\工具 & 软件\Copy Box\CopyBox.exe");
        let xml_admin = build_startup_task_xml(&sid, exe, true);
        assert!(xml_admin.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"));
        assert!(xml_admin.contains("<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>"));
        assert!(xml_admin.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
        assert!(xml_admin.contains("<Delay>PT2S</Delay>"));
        assert!(xml_admin.contains("<Arguments>--silent</Arguments>"));
        assert!(xml_admin.contains("工具 &amp; 软件"));
        let parsed_admin = parse_startup_task_xml(&xml_admin).expect("parse admin task XML");
        assert_eq!(parsed_admin.exe_path, r"D:\工具 & 软件\Copy Box\CopyBox.exe");
        assert!(parsed_admin.highest_available);
        assert!(parsed_admin.enabled);

        let xml_user = build_startup_task_xml(&sid, exe, false);
        let parsed_user = parse_startup_task_xml(&xml_user).expect("parse least-privilege XML");
        assert!(!parsed_user.highest_available);
        assert!(parsed_user.enabled);

        // 5. Diagnostic state machine covers all failure modes, UAC Split-Token, ACL unreadable, & multi-copy
        let cmd_cur = format_startup_command(exe);
        let cmd_old = format_startup_command(Path::new(r"C:\Old\CopyBox.exe"));
        let absent = StartupTaskProbe::Absent;

        assert_eq!(
            evaluate_startup_diagnostics(false, exe, &absent, None, false, false, true).health,
            StartupHealth::Disabled
        );
        // Multi-copy isolation: setting=false when another copy owns Run or Task must stay Disabled (no false warning!)
        assert_eq!(
            evaluate_startup_diagnostics(false, exe, &absent, Some(&cmd_old), false, false, true)
                .health,
            StartupHealth::Disabled
        );
        let task_other = StartupTaskProbe::Present(StartupTaskInfo {
            exe_path: r"C:\Old\CopyBox.exe".to_string(),
            highest_available: true,
            enabled: true,
        });
        assert_eq!(
            evaluate_startup_diagnostics(false, exe, &task_other, None, false, false, true).health,
            StartupHealth::Disabled
        );
        // Standard healthy Registry Run
        assert_eq!(
            evaluate_startup_diagnostics(true, exe, &absent, Some(&cmd_cur), false, false, true)
                .health,
            StartupHealth::RegistryRunOk
        );
        // Disabled in Task Manager StartupApproved\Run
        assert_eq!(
            evaluate_startup_diagnostics(true, exe, &absent, Some(&cmd_cur), true, false, true)
                .health,
            StartupHealth::BlockedByStartupApproved
        );
        // RUNASADMIN under UAC Split-Token -> BlockedByRunAsAdmin
        assert_eq!(
            evaluate_startup_diagnostics(true, exe, &absent, Some(&cmd_cur), false, true, true)
                .health,
            StartupHealth::BlockedByRunAsAdmin
        );
        // UAC disabled (built-in Admin / TokenElevationTypeDefault) -> Explorer runs elevated too, so RegistryRunOk!
        assert_eq!(
            evaluate_startup_diagnostics(true, exe, &absent, Some(&cmd_cur), false, true, false)
                .health,
            StartupHealth::RegistryRunOk
        );
        assert_eq!(
            evaluate_startup_diagnostics(true, exe, &absent, Some(&cmd_old), false, false, true)
                .health,
            StartupHealth::PathMismatchOrTaskDisabled
        );
        assert_eq!(
            evaluate_startup_diagnostics(true, exe, &absent, None, false, false, true).health,
            StartupHealth::NotRegistered
        );

        let task_hi = StartupTaskProbe::Present(StartupTaskInfo {
            exe_path: r"D:\工具 & 软件\Copy Box\CopyBox.exe".to_string(),
            highest_available: true,
            enabled: true,
        });
        assert_eq!(
            evaluate_startup_diagnostics(true, exe, &task_hi, None, false, true, true).health,
            StartupHealth::TaskSchedulerOk {
                highest_available: true
            }
        );

        let task_low = StartupTaskProbe::Present(StartupTaskInfo {
            exe_path: r"D:\工具 & 软件\Copy Box\CopyBox.exe".to_string(),
            highest_available: false,
            enabled: true,
        });
        assert_eq!(
            evaluate_startup_diagnostics(true, exe, &task_low, None, false, false, true).health,
            StartupHealth::TaskSchedulerOk {
                highest_available: false
            }
        );
        // LeastPrivilege task cannot satisfy RUNASADMIN compatibility flag under UAC Split-Token!
        assert_eq!(
            evaluate_startup_diagnostics(true, exe, &task_low, None, false, true, true).health,
            StartupHealth::BlockedByRunAsAdmin
        );
        // Non-elevated ACL unreadable task must never falsely report NotRegistered!
        assert_eq!(
            evaluate_startup_diagnostics(
                true,
                exe,
                &StartupTaskProbe::PresentUnreadable,
                None,
                false,
                false,
                true,
            )
            .health,
            StartupHealth::TaskSchedulerOk {
                highest_available: false
            }
        );
    }
}
