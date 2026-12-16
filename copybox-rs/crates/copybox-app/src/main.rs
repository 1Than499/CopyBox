#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::Arc;

use copybox_core::database::DatabaseService;
use copybox_core::hotkeys::format_already_running_msg;
use copybox_core::i18n::tr;
use copybox_core::settings::{get_app_root_directory, SettingsManager};
use copybox_ui::window_host::run_app;
use copybox_win::tray::SingleInstanceGuard;
use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONINFORMATION, MB_OK};

fn show_info_box(title: &str, msg: &str) {
    let t: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
    let m: Vec<u16> = msg.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let _ = MessageBoxW(
            HWND::default(),
            PCWSTR(m.as_ptr()),
            PCWSTR(t.as_ptr()),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}

fn install_crash_hook() {
    std::panic::set_hook(Box::new(|info| {
        let log_path = get_app_root_directory().join("crash.log");
        let ts = copybox_core::models::now_iso_string();
        let thread = std::thread::current();
        let thread_name = thread.name().unwrap_or("unnamed");
        let entry = format!(
            "[CopyBox v{} Panic @ {ts} thread={thread_name}]\n{info}\n----------------------------------------\n",
            copybox_core::APP_VERSION
        );
        let _ = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
            .and_then(|mut f| std::io::Write::write_all(&mut f, entry.as_bytes()));
    }));
}

fn main() {
    install_crash_hook();

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    let args: Vec<String> = std::env::args().collect();
    let self_test = args.iter().any(|a| a == "--self-test");
    let start_silent = args.iter().any(|a| a == "--silent");
    let wait_mutex = args.iter().any(|a| a == "--wait-mutex");
    let custom_dir: Option<PathBuf> = args
        .windows(2)
        .find(|w| w[0] == "--data-dir")
        .map(|w| PathBuf::from(&w[1]));

    let mut settings_mgr = match custom_dir {
        Some(dir) => SettingsManager::load_with_root(dir),
        None => SettingsManager::load_default(),
    };
    let lang = settings_mgr.settings.language.clone();

    let _single_guard = if self_test {
        None
    } else {
        let mut acquired = SingleInstanceGuard::try_acquire();
        if acquired.is_none() && wait_mutex {
            for _ in 0..70 {
                std::thread::sleep(std::time::Duration::from_millis(50));
                acquired = SingleInstanceGuard::try_acquire();
                if acquired.is_some() {
                    break;
                }
            }
        }
        match acquired {
            Some(g) => Some(g),
            None => {
                let msg = format_already_running_msg(&lang, &settings_mgr.settings);
                show_info_box(tr(&lang, "AlreadyRunningTitle"), &msg);
                return;
            }
        }
    };

    // Auto-heal Windows autostart path when portable folder/exe was moved from Folder A -> Folder B
    if !self_test {
        let prev = settings_mgr.settings.start_with_windows;
        let reconciled = copybox_win::sys_ctrl::reconcile_start_with_windows_on_startup(prev);
        if reconciled != prev {
            settings_mgr.settings.start_with_windows = reconciled;
            let _ = settings_mgr.save();
        }
    }

    let storage_dir = settings_mgr.storage_dir();
    let db = match DatabaseService::open(&storage_dir) {
        Ok(d) => Arc::new(d),
        Err(e) => {
            show_info_box("CopyBox Database Error", &format!("Failed to open database: {e}"));
            return;
        }
    };

    unsafe {
        let _ = OleInitialize(None);
    }
    let res = run_app(settings_mgr, db, self_test, start_silent);
    unsafe {
        OleUninitialize();
    }

    if let Err(err) = res {
        let log_path = get_app_root_directory().join("crash.log");
        let _ = std::fs::write(log_path, &err);
        if !self_test {
            show_info_box("CopyBox Startup Error", &err);
        }
    }
}
