pub mod keymap;
pub mod util;

#[cfg(target_os = "linux")]
pub mod clipboard_x11;
#[cfg(target_os = "linux")]
pub mod hotkey_x11;
#[cfg(target_os = "linux")]
pub mod paste_x11;
#[cfg(target_os = "linux")]
pub mod single_instance;
#[cfg(target_os = "linux")]
pub mod sys_ctrl;
#[cfg(target_os = "linux")]
pub mod tray;
#[cfg(target_os = "linux")]
pub mod x11_window_info;
