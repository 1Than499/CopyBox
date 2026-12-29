use std::path::Path;

use copybox_platform::capabilities::PlatformCapabilities;
use copybox_platform::optional_tools::LinuxEnvDiagnostics;
use copybox_platform::startup::StartupDiagnostics;

#[inline]
pub fn current_capabilities() -> PlatformCapabilities {
    #[cfg(target_os = "linux")]
    {
        copybox_linux::sys_ctrl::detect_platform_capabilities()
    }
    #[cfg(not(target_os = "linux"))]
    {
        PlatformCapabilities::current_default()
    }
}

#[inline]
pub fn is_system_light_theme() -> bool {
    #[cfg(windows)]
    {
        copybox_win::sys_ctrl::is_windows_apps_light_theme()
    }
    #[cfg(target_os = "linux")]
    {
        copybox_linux::sys_ctrl::is_system_light_theme()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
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
    #[cfg(target_os = "linux")]
    {
        copybox_linux::sys_ctrl::get_formatted_memory_usage()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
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
    #[cfg(target_os = "linux")]
    {
        copybox_linux::sys_ctrl::is_current_process_elevated()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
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
    #[cfg(target_os = "linux")]
    {
        copybox_linux::sys_ctrl::resolve_app_icon_nonblocking(storage_dir, proc_name)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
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
    #[cfg(target_os = "linux")]
    {
        copybox_linux::sys_ctrl::diagnose_startup_status(enabled)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = enabled;
        StartupDiagnostics::default()
    }
}

#[inline]
pub fn probe_linux_env_diagnostics() -> LinuxEnvDiagnostics {
    #[cfg(target_os = "linux")]
    {
        copybox_linux::optional_tools::probe_linux_env_diagnostics()
    }
    #[cfg(not(target_os = "linux"))]
    {
        LinuxEnvDiagnostics::default()
    }
}
