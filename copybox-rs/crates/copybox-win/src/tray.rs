use std::mem::size_of;

use copybox_core::i18n::tr;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HWND, LPARAM, POINT, WPARAM,
};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, LoadIconW, PostMessageW,
    SetForegroundWindow, TrackPopupMenuEx, HICON, IDI_APPLICATION, MF_CHECKED, MF_GRAYED,
    MF_SEPARATOR, MF_STRING, MF_UNCHECKED, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RETURNCMD, WM_APP,
    WM_NULL,
};

pub const WM_TRAY_ICON: u32 = WM_APP + 101;
pub const TRAY_CMD_SHOW: u32 = 1001;
pub const TRAY_CMD_PAUSE: u32 = 1002;
pub const TRAY_CMD_DND: u32 = 1003;
pub const TRAY_CMD_CLEAR: u32 = 1004;
pub const TRAY_CMD_SETTINGS: u32 = 1005;
pub const TRAY_CMD_EXIT: u32 = 1006;
pub const TRAY_CMD_EXT_BATCH: u32 = 1007;
pub const TRAY_CMD_ELEVATE: u32 = 1008;
pub const TRAY_CMD_GITHUB_RELEASES: u32 = 1009;
pub const TRAY_CMD_CLEAR_SYS_CLIP: u32 = 1010;
pub const TRAY_CMD_MINIMAL_MODE: u32 = 1011;

pub struct SingleInstanceGuard {
    handle: HANDLE,
}

impl SingleInstanceGuard {
    pub fn try_acquire() -> Option<Self> {
        unsafe {
            let h = CreateMutexW(None, true, w!("CopyBox_SingleInstance_Mutex_98765")).ok()?;
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = CloseHandle(h);
                return None;
            }
            Some(Self { handle: h })
        }
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.handle);
        }
    }
}

pub struct TrayIcon {
    hwnd: HWND,
    id: u32,
    active: bool,
}

impl TrayIcon {
    pub fn add(hwnd: HWND, icon: Option<HICON>, tooltip: &str) -> Self {
        let nid = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_TRAY_ICON,
            hIcon: icon.unwrap_or_else(|| unsafe { LoadIconW(None, IDI_APPLICATION).unwrap_or_default() }),
            szTip: build_tip(tooltip),
            ..Default::default()
        };
        let ok = unsafe { Shell_NotifyIconW(NIM_ADD, &nid).as_bool() };
        Self {
            hwnd,
            id: 1,
            active: ok,
        }
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn update_tooltip(&self, tooltip: &str) {
        if !self.active {
            return;
        }
        let nid = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: self.id,
            uFlags: NIF_TIP,
            szTip: build_tip(tooltip),
            ..Default::default()
        };
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    /// Re-registers the tray icon after Windows Explorer restarts (`TaskbarCreated` message).
    pub fn re_add(&mut self, icon: Option<HICON>, tooltip: &str) {
        let nid = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: self.id,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_TRAY_ICON,
            hIcon: icon
                .unwrap_or_else(|| unsafe { LoadIconW(None, IDI_APPLICATION).unwrap_or_default() }),
            szTip: build_tip(tooltip),
            ..Default::default()
        };
        self.active = unsafe { Shell_NotifyIconW(NIM_ADD, &nid).as_bool() };
    }

    pub fn show_context_menu(
        &self,
        lang: &str,
        is_paused: bool,
        is_dnd: bool,
        is_ext_batch: bool,
        is_elevated: bool,
    ) -> u32 {
        unsafe {
            let Ok(menu) = CreatePopupMenu() else { return 0 };
            let add_item = |id: u32, text: &str, checked: Option<bool>, disabled: bool| {
                let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
                let mut flags = MF_STRING;
                if let Some(c) = checked {
                    flags |= if c { MF_CHECKED } else { MF_UNCHECKED };
                }
                if disabled {
                    flags |= MF_GRAYED;
                }
                let _ = AppendMenuW(menu, flags, id as usize, PCWSTR(wide.as_ptr()));
            };

            add_item(TRAY_CMD_SHOW, tr(lang, "TrayShow"), None, false);
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            add_item(
                TRAY_CMD_EXT_BATCH,
                tr(lang, "TrayExtBatch"),
                Some(is_ext_batch),
                false,
            );
            let pause_label = if is_paused {
                tr(lang, "TrayResume")
            } else {
                tr(lang, "TrayPause")
            };
            add_item(TRAY_CMD_PAUSE, pause_label, Some(is_paused), false);
            add_item(TRAY_CMD_DND, tr(lang, "TrayDndMode"), Some(is_dnd), false);
            add_item(
                TRAY_CMD_CLEAR_SYS_CLIP,
                tr(lang, "TrayClearSysClip"),
                None,
                false,
            );
            add_item(TRAY_CMD_CLEAR, tr(lang, "TrayClear"), None, false);
            add_item(TRAY_CMD_SETTINGS, tr(lang, "TraySettings"), None, false);
            add_item(
                TRAY_CMD_GITHUB_RELEASES,
                tr(lang, "TrayGithubReleases"),
                None,
                false,
            );
            if is_elevated {
                add_item(0, tr(lang, "TrayAlreadyAdmin"), Some(true), true);
            } else {
                add_item(TRAY_CMD_ELEVATE, tr(lang, "TrayRestartAsAdmin"), None, false);
            }
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            add_item(TRAY_CMD_EXIT, tr(lang, "TrayExit"), None, false);

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(self.hwnd);
            let cmd = TrackPopupMenuEx(
                menu,
                (TPM_RETURNCMD | TPM_LEFTALIGN | TPM_BOTTOMALIGN).0,
                pt.x,
                pt.y,
                self.hwnd,
                None,
            );
            // KB135788: force clean task switch so next tray popup never fails to dismiss
            let _ = PostMessageW(self.hwnd, WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);
            cmd.0 as u32
        }
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        if self.active {
            let nid = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.hwnd,
                uID: self.id,
                ..Default::default()
            };
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            }
            self.active = false;
        }
    }
}

fn build_tip(text: &str) -> [u16; 128] {
    let mut dst = [0u16; 128];
    for (i, ch) in text.encode_utf16().take(127).enumerate() {
        dst[i] = ch;
    }
    dst
}
