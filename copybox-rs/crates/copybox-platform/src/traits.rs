use std::path::Path;

use copybox_core::models::{AppSettings, CustomActionItem, RichFormatPayload};
use copybox_core::updater::{UpdateCheckError, UpdateCheckOutcome};

use crate::clipboard::ClipboardCaptureResult;
use crate::startup::StartupDiagnostics;
use crate::types::NativeWindowHandle;

/// Cross-platform clipboard read/write/capture contract (implemented by `copybox-win` and `copybox-linux`).
pub trait ClipboardBackend {
    fn get_text(&self) -> Option<String>;
    fn set_text(&self, text: &str) -> bool;
    fn set_text_with_rich_formats(&self, text: &str, rich: &[RichFormatPayload]) -> bool;
    fn set_file_drop(&self, paths: &[String]) -> bool;
    fn set_file_drop_and_text(&self, paths: &[String], text: &str) -> bool;
    fn set_image_file(&self, path: &Path) -> Option<(i32, i32)>;
    fn clear(&self) -> bool;
    fn capture_current(
        &self,
        settings: &AppSettings,
        images_dir: &Path,
    ) -> ClipboardCaptureResult;
}

/// Cross-platform synthetic paste & focus-restoration contract.
pub trait PasteBackend {
    fn trigger_paste(&self, target: NativeWindowHandle, prefer_plain: bool) -> bool;
}

/// Cross-platform global hotkey registration contract.
pub trait GlobalHotkeyBackend {
    fn register_hotkey(&mut self, id: i32, mods: u32, key_code: u32) -> bool;
    fn unregister_hotkey(&mut self, id: i32);
    fn unregister_all(&mut self);
}

/// Cross-platform system tray icon contract (Win32 `Shell_NotifyIconW` / Linux DBus SNI).
pub trait TrayBackend {
    fn is_active(&self) -> bool;
    fn update_tooltip(&self, tooltip: &str);
    fn set_visible(&mut self, visible: bool, tooltip: &str);
}

/// Cross-platform OS utility services contract.
pub trait SystemServices {
    fn is_system_light_theme(&self) -> bool;
    fn get_formatted_memory_usage(&self) -> String;
    fn trim_working_set(&self);
    fn open_url_or_path(&self, target: &str) -> bool;
    fn reveal_in_file_manager(&self, path: &str) -> bool;
    fn execute_custom_action(&self, action: &CustomActionItem) -> bool;
    fn diagnose_startup_status(&self, enabled: bool) -> StartupDiagnostics;
    fn set_start_with_windows(&self, enabled: bool) -> bool;
    fn resolve_app_icon_nonblocking(&self, storage_dir: &Path, proc_name: &str) -> Option<String>;
    fn get_best_lan_ip(&self) -> String;
    fn check_latest_release(&self) -> Result<UpdateCheckOutcome, UpdateCheckError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capabilities::{DisplayServerKind, PlatformCapabilities};
    use crate::clipboard::{is_process_blacklisted, ClipboardGuard};
    use crate::types::ScreenRect;

    #[test]
    fn test_capabilities_and_geometry_types() {
        let win = PlatformCapabilities::windows_default();
        assert_eq!(win.display_server, DisplayServerKind::Windows);
        assert!(win.supports_global_hotkeys && win.supports_edge_dock && win.supports_system_backdrop);

        let x11 = PlatformCapabilities::x11_default();
        assert_eq!(x11.display_server, DisplayServerKind::X11);
        assert!(x11.supports_global_hotkeys && x11.supports_arbitrary_positioning && !x11.supports_system_backdrop);

        let wls = PlatformCapabilities::wayland_layer_shell_default();
        assert_eq!(wls.display_server, DisplayServerKind::WaylandLayerShell);
        assert!(wls.supports_edge_dock && wls.supports_background_clipboard && !wls.supports_arbitrary_positioning);

        let wb = PlatformCapabilities::wayland_basic_default();
        assert_eq!(wb.display_server, DisplayServerKind::WaylandBasic);
        assert!(!wb.supports_edge_dock && !wb.supports_background_clipboard);

        assert!(!NativeWindowHandle::NONE.is_valid());
        assert!(NativeWindowHandle(42).is_valid());
        assert_eq!(NativeWindowHandle(42).raw(), 42);

        let rc = ScreenRect { left: 10, top: 20, right: 110, bottom: 70 };
        assert_eq!(rc.width(), 100);
        assert_eq!(rc.height(), 50);
        assert!(rc.contains(10, 20));
        assert!(!rc.contains(110, 70));
    }

    #[test]
    fn test_clipboard_guard_and_cross_platform_blacklist() {
        let g = ClipboardGuard::new();
        assert!(!g.is_suppressed());
        g.notify_internal_image(640, 480, 500);
        assert!(g.is_suppressed());
        assert!(g.matches_recent_internal_image(640, 480));
        assert!(!g.matches_recent_internal_image(800, 600));

        let mut s = AppSettings::default();
        s.ignore_password_managers = true;
        s.custom_privacy_blacklist = "MyVault.exe, secret-cli".to_string();
        assert!(is_process_blacklisted("KeePassXC", &s));
        assert!(is_process_blacklisted("KeePass.exe", &s));
        assert!(is_process_blacklisted("seahorse", &s));
        assert!(is_process_blacklisted("myvault", &s));
        assert!(is_process_blacklisted("secret-cli.exe", &s));
        assert!(!is_process_blacklisted("firefox", &s));
    }
}
