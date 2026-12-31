#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::Arc;

use copybox_core::database::DatabaseService;
use copybox_core::settings::{get_app_root_directory, SettingsManager};
#[cfg(windows)]
use copybox_core::hotkeys::format_already_running_msg;
#[cfg(windows)]
use copybox_core::i18n::tr;
#[cfg(windows)]
use copybox_win::tray::SingleInstanceGuard;
#[cfg(windows)]
use windows::core::PCWSTR;
#[cfg(windows)]
use windows::Win32::Foundation::HWND;
#[cfg(windows)]
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
#[cfg(windows)]
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONINFORMATION, MB_OK};

#[cfg(windows)]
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

#[cfg(not(windows))]
fn show_info_box(title: &str, msg: &str) {
    eprintln!("[{title}] {msg}");
}

fn append_crash_log(entry: &str) {
    let primary = get_app_root_directory().join("crash.log");
    let wrote = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&primary)
        .and_then(|mut f| std::io::Write::write_all(&mut f, entry.as_bytes()))
        .is_ok();
    if !wrote {
        let fallback_dir = copybox_core::settings::get_local_app_data_dir().join("CopyBox");
        let _ = std::fs::create_dir_all(&fallback_dir);
        let fallback = fallback_dir.join("crash.log");
        let _ = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&fallback)
            .and_then(|mut f| std::io::Write::write_all(&mut f, entry.as_bytes()));
    }
}

fn install_crash_hook() {
    std::panic::set_hook(Box::new(|info| {
        let ts = copybox_core::models::now_iso_string();
        let thread = std::thread::current();
        let thread_name = thread.name().unwrap_or("unnamed");
        let entry = format!(
            "[CopyBox v{} Panic @ {ts} thread={thread_name}]\n{info}\n----------------------------------------\n",
            copybox_core::APP_VERSION
        );
        append_crash_log(&entry);
    }));
}

fn open_database_with_retry(
    storage_dir: &PathBuf,
    start_silent: bool,
    self_test: bool,
) -> Option<Arc<DatabaseService>> {
    let max_attempts = if start_silent { 6 } else { 1 };
    let mut last_err = String::new();
    for attempt in 0..max_attempts {
        match DatabaseService::open(storage_dir) {
            Ok(d) => return Some(Arc::new(d)),
            Err(e) => {
                last_err = e.to_string();
                if attempt + 1 < max_attempts {
                    std::thread::sleep(std::time::Duration::from_millis(500));
                }
            }
        }
    }
    let ts = copybox_core::models::now_iso_string();
    let entry = format!(
        "[CopyBox v{} Database Open Error @ {ts} silent={start_silent} dir={}]\n{last_err}\n----------------------------------------\n",
        copybox_core::APP_VERSION,
        storage_dir.display()
    );
    append_crash_log(&entry);
    if !start_silent && !self_test {
        show_info_box(
            "CopyBox Database Error",
            &format!("Failed to open database: {last_err}"),
        );
    }
    None
}

#[cfg(windows)]
fn main() {
    install_crash_hook();

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    let args: Vec<String> = std::env::args().collect();

    // One-shot elevated helper modes for Windows Task Scheduler autostart (invoked via UAC `runas`)
    if args.iter().any(|a| a == "--install-startup-task") {
        let arg_sid = args
            .windows(2)
            .find(|w| w[0] == "--user-sid")
            .map(|w| w[1].clone())
            .filter(|s| copybox_win::sys_ctrl::is_valid_windows_sid(s));
        let user_sid = arg_sid
            .or_else(copybox_win::sys_ctrl::get_current_user_sid)
            .unwrap_or_default();
        let highest = args.iter().any(|a| a == "--elevated");
        let ok = std::env::current_exe()
            .ok()
            .map(|exe| {
                copybox_win::sys_ctrl::install_startup_task_direct(&user_sid, &exe, highest)
            })
            .unwrap_or(false);
        std::process::exit(if ok { 0 } else { 1 });
    }
    if args.iter().any(|a| a == "--remove-startup-task") {
        let ok = copybox_win::sys_ctrl::remove_startup_task_direct();
        std::process::exit(if ok { 0 } else { 1 });
    }

    let self_test = args.iter().any(|a| a == "--self-test");
    let start_silent = args.iter().any(|a| a == "--silent");
    let wait_mutex = args.iter().any(|a| a == "--wait-mutex");
    let cleanup_old_exe = args.iter().any(|a| a == "--cleanup-old-exe");
    let updated_from: Option<String> = args
        .windows(2)
        .find(|w| w[0] == "--updated-from")
        .map(|w| w[1].trim().to_string())
        .filter(|s| !s.is_empty());
    let custom_dir: Option<PathBuf> = args
        .windows(2)
        .find(|w| w[0] == "--data-dir")
        .map(|w| PathBuf::from(&w[1]));

    let mut settings_mgr = match custom_dir {
        Some(ref dir) => SettingsManager::load_with_root(dir.clone()),
        None => SettingsManager::load_default(),
    };
    if !self_test {
        let _ = std::env::set_current_dir(get_app_root_directory());
    }
    let lang = settings_mgr.settings.language.clone();

    let _single_guard = if self_test {
        None
    } else {
        let mut acquired = SingleInstanceGuard::try_acquire();
        if acquired.is_none() && wait_mutex {
            // Up to 8.0s wait covers Defender scanning of freshly swapped executables during self-update relaunch.
            for _ in 0..160 {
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
                if !start_silent {
                    let msg = format_already_running_msg(&lang, &settings_mgr.settings);
                    show_info_box(tr(&lang, "AlreadyRunningTitle"), &msg);
                }
                return;
            }
        }
    };

    // Auto-heal Windows autostart path when portable folder/exe was moved from Folder A -> Folder B
    // and clean up any leftover `.old`/`.new` binary artifacts after an in-place self-update.
    if !self_test {
        if let Ok(cur_exe) = std::env::current_exe() {
            copybox_win::updater::cleanup_old_update_artifacts(&cur_exe, cleanup_old_exe);
        }
        let prev = settings_mgr.settings.start_with_windows;
        let reconciled = copybox_win::sys_ctrl::reconcile_start_with_windows_on_startup(prev);
        if reconciled != prev {
            settings_mgr.settings.start_with_windows = reconciled;
            let _ = settings_mgr.save();
        }
    }

    let storage_dir = settings_mgr.storage_dir();
    let Some(db) = open_database_with_retry(&storage_dir, start_silent, self_test) else {
        return;
    };

    let ole_ok = unsafe { OleInitialize(None).is_ok() };
    let res = copybox_ui::window_host::run_app_with_updated_from(
        settings_mgr,
        db,
        self_test,
        start_silent,
        updated_from,
    );
    if ole_ok {
        unsafe {
            OleUninitialize();
        }
    }

    if let Err(err) = res {
        let ts = copybox_core::models::now_iso_string();
        let entry = format!(
            "[CopyBox v{} Startup/Run Error @ {ts}]\n{err}\n----------------------------------------\n",
            copybox_core::APP_VERSION
        );
        append_crash_log(&entry);
        if !self_test {
            show_info_box("CopyBox Startup Error", &err);
        }
    }
}

#[cfg(target_os = "linux")]
fn main() {
    use copybox_linux::single_instance::{IpcCommand, SingleInstanceGuard};

    install_crash_hook();

    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("CopyBox v{}", copybox_core::APP_VERSION);
        return;
    }

    let self_test = args.iter().any(|a| a == "--self-test");
    let start_silent = args.iter().any(|a| a == "--silent");
    let wait_mutex = args.iter().any(|a| a == "--wait-mutex");
    let updated_from: Option<String> = args
        .windows(2)
        .find(|w| w[0] == "--updated-from")
        .map(|w| w[1].trim().to_string())
        .filter(|s| !s.is_empty());
    let ipc_cmd = if args.iter().any(|a| a == "--toggle") {
        Some(IpcCommand::Toggle)
    } else if args.iter().any(|a| a == "--show") {
        Some(IpcCommand::Show)
    } else if args.iter().any(|a| a == "--hide") {
        Some(IpcCommand::Hide)
    } else if args.iter().any(|a| a == "--quit") {
        Some(IpcCommand::Quit)
    } else {
        None
    };

    let custom_dir: Option<PathBuf> = args
        .windows(2)
        .find(|w| w[0] == "--data-dir")
        .map(|w| PathBuf::from(&w[1]));

    let mut settings_mgr = match custom_dir {
        Some(ref dir) => SettingsManager::load_with_root(dir.clone()),
        None => SettingsManager::load_default(),
    };

    let (_single_guard, ipc_rx) = if self_test {
        (None, None)
    } else {
        let mut res = SingleInstanceGuard::try_acquire();
        if res.is_err() && wait_mutex {
            for _ in 0..70 {
                std::thread::sleep(std::time::Duration::from_millis(50));
                res = SingleInstanceGuard::try_acquire();
                if res.is_ok() {
                    break;
                }
            }
        }
        match res {
            Ok((guard, rx)) => {
                if matches!(ipc_cmd, Some(IpcCommand::Quit)) {
                    return;
                }
                (Some(guard), Some(rx))
            }
            Err(existing) => {
                let cmd = ipc_cmd.unwrap_or(IpcCommand::Toggle);
                if !start_silent || ipc_cmd.is_some() {
                    let _ = existing.send_command(cmd);
                }
                return;
            }
        }
    };

    if !self_test {
        if let Ok(cur_exe) = std::env::current_exe() {
            copybox_linux::updater::cleanup_old_update_artifacts(&cur_exe);
        }
        let prev = settings_mgr.settings.start_with_windows;
        let reconciled = copybox_linux::sys_ctrl::reconcile_start_with_linux_on_startup(prev);
        if reconciled != prev {
            settings_mgr.settings.start_with_windows = reconciled;
            let _ = settings_mgr.save();
        }
    }

    let storage_dir = settings_mgr.storage_dir();
    let Some(db) = open_database_with_retry(&storage_dir, start_silent, self_test) else {
        std::process::exit(1);
    };

    let _caps = copybox_platform::capabilities::PlatformCapabilities::current_default();
    let res = copybox_ui::linux_host::run_app_with_updated_from(
        settings_mgr,
        db,
        self_test,
        start_silent,
        ipc_rx,
        updated_from,
    );
    if let Err(err) = res {
        let ts = copybox_core::models::now_iso_string();
        let entry = format!(
            "[CopyBox v{} Linux Startup/Run Error @ {ts}]\n{err}\n----------------------------------------\n",
            copybox_core::APP_VERSION
        );
        append_crash_log(&entry);
        if !self_test {
            show_info_box("CopyBox Startup Error", &err);
        } else {
            eprintln!("SELF_TEST_FAIL|{err}");
        }
        std::process::exit(1);
    }
}
