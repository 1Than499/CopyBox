#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayServerKind {
    Windows,
    X11,
    WaylandLayerShell,
    WaylandBasic,
}

/// Runtime platform capability probe used by the shared UI to adapt controls cleanly
/// without exposing dead toggles on restricted display servers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlatformCapabilities {
    pub display_server: DisplayServerKind,
    pub supports_global_hotkeys: bool,
    pub supports_arbitrary_positioning: bool,
    pub supports_edge_dock: bool,
    pub supports_background_clipboard: bool,
    pub supports_auto_paste: bool,
    pub supports_mouse_wake_hook: bool,
    pub supports_text_expander_hook: bool,
    pub supports_system_backdrop: bool,
    pub supports_native_ocr: bool,
}

impl PlatformCapabilities {
    pub const fn windows_default() -> Self {
        Self {
            display_server: DisplayServerKind::Windows,
            supports_global_hotkeys: true,
            supports_arbitrary_positioning: true,
            supports_edge_dock: true,
            supports_background_clipboard: true,
            supports_auto_paste: true,
            supports_mouse_wake_hook: true,
            supports_text_expander_hook: true,
            supports_system_backdrop: true,
            supports_native_ocr: true,
        }
    }

    pub const fn x11_default() -> Self {
        Self {
            display_server: DisplayServerKind::X11,
            supports_global_hotkeys: true,
            supports_arbitrary_positioning: true,
            supports_edge_dock: true,
            supports_background_clipboard: true,
            supports_auto_paste: true,
            supports_mouse_wake_hook: false,
            supports_text_expander_hook: false,
            supports_system_backdrop: false,
            supports_native_ocr: false,
        }
    }

    pub const fn wayland_layer_shell_default() -> Self {
        Self {
            display_server: DisplayServerKind::WaylandLayerShell,
            supports_global_hotkeys: true,
            supports_arbitrary_positioning: false,
            supports_edge_dock: true,
            supports_background_clipboard: true,
            supports_auto_paste: true,
            supports_mouse_wake_hook: false,
            supports_text_expander_hook: false,
            supports_system_backdrop: false,
            supports_native_ocr: false,
        }
    }

    pub const fn wayland_basic_default() -> Self {
        Self {
            display_server: DisplayServerKind::WaylandBasic,
            supports_global_hotkeys: true,
            supports_arbitrary_positioning: false,
            supports_edge_dock: false,
            supports_background_clipboard: false,
            supports_auto_paste: false,
            supports_mouse_wake_hook: false,
            supports_text_expander_hook: false,
            supports_system_backdrop: false,
            supports_native_ocr: false,
        }
    }

    pub const fn current_default() -> Self {
        #[cfg(windows)]
        {
            Self::windows_default()
        }
        #[cfg(not(windows))]
        {
            Self::wayland_basic_default()
        }
    }
}
