use std::path::Path;

use copybox_platform::capabilities::PlatformCapabilities;
use copybox_platform::startup::StartupDiagnostics;

#[inline]
pub fn current_capabilities() -> PlatformCapabilities {
    PlatformCapabilities::current_default()
}

#[inline]
pub fn is_system_light_theme() -> bool {
    #[cfg(windows)]
    {
        copybox_win::sys_ctrl::is_windows_apps_light_theme()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[inline]
pub fn get_formatted_memory_usage() -> String {
    #[cfg(windows)]
    {
        copybox_win::memory::get_formatted_memory_usage()
    }
    #[cfg(not(windows))]
    {
        "0.0 MB".to_string()
    }
}

#[inline]
pub fn is_current_process_elevated() -> bool {
    #[cfg(windows)]
    {
        copybox_win::sys_ctrl::is_current_process_elevated()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[inline]
pub fn resolve_app_icon_nonblocking(storage_dir: &Path, proc_name: &str) -> Option<String> {
    #[cfg(windows)]
    {
        copybox_win::app_icon::resolve_app_icon_nonblocking(storage_dir, proc_name)
    }
    #[cfg(not(windows))]
    {
        let _ = (storage_dir, proc_name);
        None
    }
}

#[inline]
pub fn diagnose_startup_status(enabled: bool) -> StartupDiagnostics {
    #[cfg(windows)]
    {
        copybox_win::sys_ctrl::diagnose_startup_status(enabled)
    }
    #[cfg(not(windows))]
    {
        let _ = enabled;
        StartupDiagnostics::default()
    }
}
