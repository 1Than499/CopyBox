use std::collections::HashSet;
use std::ffi::c_void;
use std::mem::size_of;
use std::net::UdpSocket;
use std::path::Path;
use std::ptr;

use copybox_core::models::CustomActionItem;
use windows::core::{w, GUID, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    BOOL, CloseHandle, GetLastError, ERROR_ACCESS_DENIED, HANDLE, HWND, LPARAM, LocalFree, RECT,
    WPARAM,
};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    eCapture, eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator,
};
use windows::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TokenIntegrityLevel,
    TOKEN_MANDATORY_LABEL, TOKEN_QUERY,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::System::Power::{
    PowerGetActiveScheme, PowerReadACValueIndex, PowerSetActiveScheme, PowerWriteACValueIndex,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, OpenProcess, OpenProcessToken,
    QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindow, GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, SendMessageTimeoutW, GW_OWNER,
    GWL_EXSTYLE, HWND_BROADCAST, SMTO_ABORTIFHUNG, SW_SHOWNORMAL, WM_SETTINGCHANGE,
    WS_EX_TOOLWINDOW,
};

use crate::window_fx::bring_window_to_front;

const GUID_SUB_VIDEO: GUID = GUID::from_u128(0x7516b95f_f776_4464_8c53_06167f40cc99);
const GUID_VIDEO_BRIGHTNESS: GUID = GUID::from_u128(0xaded5e82_b909_4619_9949_f5d71dac0bcb);

pub fn get_master_volume() -> (i32, bool) {
    unsafe {
        let Ok(enumerator) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) else {
            return (50, false);
        };
        let Ok(device) = enumerator.GetDefaultAudioEndpoint(eRender, eConsole) else {
            return (50, false);
        };
        let Ok(ep) = device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) else {
            return (50, false);
        };
        let scalar = ep.GetMasterVolumeLevelScalar().unwrap_or(0.5);
        let muted = ep.GetMute().map(|b| b.as_bool()).unwrap_or(false);
        ((scalar * 100.0).round().clamp(0.0, 100.0) as i32, muted)
    }
}

pub fn set_master_volume(percent: i32) {
    let val = (percent.clamp(0, 100) as f32) / 100.0;
    unsafe {
        if let Ok(enumerator) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) {
            if let Ok(device) = enumerator.GetDefaultAudioEndpoint(eRender, eConsole) {
                if let Ok(ep) = device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
                    let _ = ep.SetMasterVolumeLevelScalar(val, ptr::null());
                    if percent > 0 {
                        let _ = ep.SetMute(false, ptr::null());
                    }
                }
            }
        }
    }
}

pub fn toggle_master_mute() -> bool {
    unsafe {
        if let Ok(enumerator) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) {
            if let Ok(device) = enumerator.GetDefaultAudioEndpoint(eRender, eConsole) {
                if let Ok(ep) = device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
                    let next = !ep.GetMute().map(|b| b.as_bool()).unwrap_or(false);
                    let _ = ep.SetMute(next, ptr::null());
                    return next;
                }
            }
        }
    }
    false
}

pub fn toggle_mic_mute() -> Option<bool> {
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let device = enumerator.GetDefaultAudioEndpoint(eCapture, eConsole).ok()?;
        let ep: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None).ok()?;
        let next = !ep.GetMute().ok()?.as_bool();
        ep.SetMute(next, ptr::null()).ok()?;
        Some(next)
    }
}

pub fn get_screen_brightness() -> i32 {
    unsafe {
        let mut p_scheme: *mut GUID = ptr::null_mut();
        if PowerGetActiveScheme(None, &mut p_scheme).is_ok() && !p_scheme.is_null() {
            let scheme = *p_scheme;
            let _ = LocalFree(windows::Win32::Foundation::HLOCAL(p_scheme as *mut c_void));
            let mut val = 0u32;
            if PowerReadACValueIndex(
                None,
                Some(&scheme),
                Some(&GUID_SUB_VIDEO),
                Some(&GUID_VIDEO_BRIGHTNESS),
                &mut val,
            )
            .is_ok()
            {
                return (val as i32).clamp(0, 100);
            }
        }
    }
    100
}

pub fn set_screen_brightness(percent: i32) {
    let val = percent.clamp(0, 100) as u32;
    unsafe {
        let mut p_scheme: *mut GUID = ptr::null_mut();
        if PowerGetActiveScheme(None, &mut p_scheme).is_ok() && !p_scheme.is_null() {
            let scheme = *p_scheme;
            let _ = LocalFree(windows::Win32::Foundation::HLOCAL(p_scheme as *mut c_void));
            let _ = PowerWriteACValueIndex(
                None,
                &scheme,
                Some(&GUID_SUB_VIDEO),
                Some(&GUID_VIDEO_BRIGHTNESS),
                val,
            );
            let _ = PowerSetActiveScheme(None, Some(&scheme));
        }
    }
}

/// Toggle Windows Light/Dark mode in HKCU Personalize; returns true if switched to Dark.
pub fn toggle_windows_theme() -> Option<bool> {
    unsafe {
        let subkey = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey, 0, KEY_READ | KEY_WRITE, &mut hkey).is_err() {
            return None;
        }
        let mut cur_light: u32 = 1;
        let mut sz = size_of::<u32>() as u32;
        let _ = RegQueryValueExW(
            hkey,
            w!("AppsUseLightTheme"),
            None,
            None,
            Some(&mut cur_light as *mut u32 as *mut u8),
            Some(&mut sz),
        );
        let next_light: u32 = if cur_light == 0 { 1 } else { 0 };
        let bytes = next_light.to_le_bytes();
        let _ = RegSetValueExW(hkey, w!("AppsUseLightTheme"), 0, REG_DWORD, Some(&bytes));
        let _ = RegSetValueExW(hkey, w!("SystemUsesLightTheme"), 0, REG_DWORD, Some(&bytes));
        let _ = RegCloseKey(hkey);

        let param = w!("ImmersiveColorSet");
        let _ = SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(0),
            LPARAM(param.as_ptr() as isize),
            SMTO_ABORTIFHUNG,
            200,
            None,
        );
        Some(next_light == 0)
    }
}

pub fn set_start_with_windows(enable: bool) -> bool {
    unsafe {
        let subkey = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
        let mut hkey = HKEY::default();
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey,
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        )
        .is_err()
        {
            return false;
        }
        let ok = if enable {
            if let Ok(exe) = std::env::current_exe() {
                let val = format!("\"{}\" --silent", exe.to_string_lossy());
                let wide: Vec<u16> = val.encode_utf16().chain(Some(0)).collect();
                let bytes = std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
                RegSetValueExW(hkey, w!("CopyBox"), 0, REG_SZ, Some(bytes)).is_ok()
            } else {
                false
            }
        } else {
            let _ = RegDeleteValueW(hkey, w!("CopyBox"));
            true
        };
        let _ = RegCloseKey(hkey);
        ok
    }
}

pub fn open_url_or_uri(uri: &str) -> bool {
    let trimmed = uri.trim();
    if trimmed.is_empty() {
        return false;
    }
    let wide: Vec<u16> = trimmed.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let res = ShellExecuteW(
            HWND::default(),
            w!("open"),
            PCWSTR(wide.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        );
        (res.0 as isize) > 32
    }
}

/// Opens a local file or folder with its default Windows Shell handler.
pub fn open_file_in_shell(path: &str) -> bool {
    let trimmed = path.trim();
    if trimmed.is_empty() || (!trimmed.starts_with(r"\\") && !Path::new(trimmed).exists()) {
        return false;
    }
    open_url_or_uri(trimmed)
}

/// Opens Windows File Explorer and highlights `path` directly (`/select,"<path>"`).
/// Falls back to opening the parent directory if the file itself was moved or deleted.
pub fn reveal_file_in_explorer(path: &str) -> bool {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return false;
    }
    let p = Path::new(trimmed);
    let args = if trimmed.starts_with(r"\\") || p.exists() {
        format!("/select,\"{}\"", trimmed.replace('"', ""))
    } else if let Some(parent) = p.parent().filter(|d| d.exists()) {
        format!("\"{}\"", parent.to_string_lossy().replace('"', ""))
    } else {
        return false;
    };
    let w_args: Vec<u16> = args.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let res = ShellExecuteW(
            HWND::default(),
            w!("open"),
            w!("explorer.exe"),
            PCWSTR(w_args.as_ptr()),
            None,
            SW_SHOWNORMAL,
        );
        (res.0 as isize) > 32
    }
}

pub fn execute_custom_action(action: &CustomActionItem) -> bool {
    let raw = action.command_or_path.trim();
    if raw.is_empty() {
        return false;
    }
    let is_uri = raw.contains("://") || (raw.ends_with(':') && !raw.contains(['\\', '/']));
    if action.activate_existing_instance && !is_uri {
        if try_activate_existing_window(raw) {
            return true;
        }
    }
    let (target, args) = split_command_args(raw);
    let w_target: Vec<u16> = target.encode_utf16().chain(Some(0)).collect();
    let w_args: Vec<u16> = args.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let arg_ptr = if args.is_empty() {
            PCWSTR::null()
        } else {
            PCWSTR(w_args.as_ptr())
        };
        let _ = ShellExecuteW(
            HWND::default(),
            w!("open"),
            PCWSTR(w_target.as_ptr()),
            arg_ptr,
            None,
            SW_SHOWNORMAL,
        );
    }
    false
}

fn split_command_args(raw: &str) -> (String, String) {
    let t = raw.trim();
    if let Some(rest) = t.strip_prefix('"') {
        if let Some(end) = rest.find('"') {
            return (rest[..end].trim().to_string(), rest[end + 1..].trim().to_string());
        }
    }
    if Path::new(t).exists() {
        return (t.to_string(), String::new());
    }
    if let Some(sp) = t.find(' ') {
        return (t[..sp].trim().to_string(), t[sp + 1..].trim().to_string());
    }
    (t.to_string(), String::new())
}

fn try_activate_existing_window(raw: &str) -> bool {
    let (exe_tok, _) = split_command_args(raw);
    let base = Path::new(&exe_tok)
        .file_stem()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if base.is_empty() {
        return false;
    }

    let mut targets: HashSet<String> = HashSet::new();
    targets.insert(base.clone());
    match base.as_str() {
        "calc" => {
            targets.insert("calculatorapp".into());
            targets.insert("win32calc".into());
        }
        "wt" => {
            targets.insert("windowsterminal".into());
        }
        "edge" => {
            targets.insert("msedge".into());
        }
        "vscode" => {
            targets.insert("code".into());
        }
        _ => {}
    }

    struct SearchCtx {
        targets: HashSet<String>,
        self_pid: u32,
        found: HWND,
    }

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut SearchCtx);
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        if GetWindow(hwnd, GW_OWNER).map(|o| !o.0.is_null()).unwrap_or(false) {
            return BOOL(1);
        }
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if (ex & (WS_EX_TOOLWINDOW.0 as isize)) != 0 {
            return BOOL(1);
        }
        let mut cloaked = 0i32;
        if DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut i32 as *mut c_void,
            size_of::<i32>() as u32,
        )
        .is_ok()
            && cloaked != 0
        {
            return BOOL(1);
        }

        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 || pid == ctx.self_pid {
            return BOOL(1);
        }

        let mut proc_stem = String::new();
        if let Ok(hp) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            let mut buf = [0u16; 512];
            let mut len = buf.len() as u32;
            if QueryFullProcessImageNameW(hp, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
                .is_ok()
                && len > 0
            {
                let full = String::from_utf16_lossy(&buf[..len as usize]);
                if let Some(st) = Path::new(&full).file_stem() {
                    proc_stem = st.to_string_lossy().to_ascii_lowercase();
                }
            }
            let _ = CloseHandle(hp);
        }

        if !ctx.targets.contains(&proc_stem) {
            return BOOL(1);
        }

        let mut cls_buf = [0u16; 64];
        let clen = GetClassNameW(hwnd, &mut cls_buf) as usize;
        if clen > 0 {
            let cls = String::from_utf16_lossy(&cls_buf[..clen]);
            if cls.eq_ignore_ascii_case("Progman")
                || cls.eq_ignore_ascii_case("WorkerW")
                || cls.eq_ignore_ascii_case("Shell_TrayWnd")
            {
                return BOOL(1);
            }
        }

        if !IsIconic(hwnd).as_bool() {
            let mut rc = RECT::default();
            if GetWindowRect(hwnd, &mut rc).is_ok()
                && (rc.right - rc.left < 40 || rc.bottom - rc.top < 40)
            {
                return BOOL(1);
            }
        }

        if GetWindowTextLengthW(hwnd) > 0 {
            ctx.found = hwnd;
            return BOOL(0);
        }
        BOOL(1)
    }

    let mut ctx = SearchCtx {
        targets,
        self_pid: unsafe { GetCurrentProcessId() },
        found: HWND::default(),
    };
    unsafe {
        let _ = EnumWindows(Some(enum_proc), LPARAM(&mut ctx as *mut SearchCtx as isize));
    }
    if !ctx.found.0.is_null() {
        bring_window_to_front(ctx.found);
        return true;
    }
    false
}

/// Fast, zero-packet-sent physical LAN IPv4 discovery (automatically picks active gateway NIC, skips WSL/Hyper-V).
pub fn get_best_lan_ip() -> String {
    for probe in &["192.168.1.1:80", "10.0.0.1:80", "8.8.8.8:80"] {
        if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
            if sock.connect(probe).is_ok() {
                if let Ok(addr) = sock.local_addr() {
                    let ip = addr.ip().to_string();
                    if !ip.starts_with("127.") && !ip.starts_with("169.254.") {
                        return ip;
                    }
                }
            }
        }
    }
    "127.0.0.1".to_string()
}

const SECURITY_MANDATORY_MEDIUM_RID: u32 = 0x2000;
const SECURITY_MANDATORY_HIGH_RID: u32 = 0x3000;

unsafe fn query_token_integrity_rid(h_tok: HANDLE) -> Option<u32> {
    let mut len = 0u32;
    let _ = GetTokenInformation(h_tok, TokenIntegrityLevel, None, 0, &mut len);
    if len == 0 {
        return None;
    }
    let mut buf = vec![0u8; len as usize];
    if GetTokenInformation(
        h_tok,
        TokenIntegrityLevel,
        Some(buf.as_mut_ptr() as *mut c_void),
        len,
        &mut len,
    )
    .is_err()
    {
        return None;
    }
    let tml = &*(buf.as_ptr() as *const TOKEN_MANDATORY_LABEL);
    let sid = tml.Label.Sid;
    if sid.0.is_null() {
        return None;
    }
    let count_ptr = GetSidSubAuthorityCount(sid);
    if count_ptr.is_null() || *count_ptr == 0 {
        return None;
    }
    let rid_ptr = GetSidSubAuthority(sid, (*count_ptr as u32) - 1);
    if rid_ptr.is_null() {
        return None;
    }
    Some(*rid_ptr)
}

/// Returns the Mandatory Integrity Level RID for the current process (e.g. 0x2000 Medium, 0x3000 High).
pub fn get_current_process_integrity_rid() -> u32 {
    unsafe {
        let mut h_tok = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut h_tok).is_ok() {
            let rid = query_token_integrity_rid(h_tok);
            let _ = CloseHandle(h_tok);
            if let Some(v) = rid {
                return v;
            }
        }
    }
    SECURITY_MANDATORY_MEDIUM_RID
}

/// Returns true when CopyBox itself is running with High/Administrator integrity (RID >= 0x3000).
pub fn is_current_process_elevated() -> bool {
    get_current_process_integrity_rid() >= SECURITY_MANDATORY_HIGH_RID
}

/// Returns `Ok(rid)` for `pid`, or `Err(true)` when access was denied (typically a higher-integrity process).
pub fn get_process_integrity_rid(pid: u32) -> Result<u32, bool> {
    if pid == 0 {
        return Err(false);
    }
    unsafe {
        match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            Ok(h_proc) => {
                let mut h_tok = HANDLE::default();
                let res = if OpenProcessToken(h_proc, TOKEN_QUERY, &mut h_tok).is_ok() {
                    let rid = query_token_integrity_rid(h_tok);
                    let _ = CloseHandle(h_tok);
                    rid.ok_or(false)
                } else {
                    Err(GetLastError() == ERROR_ACCESS_DENIED)
                };
                let _ = CloseHandle(h_proc);
                res
            }
            Err(_) => Err(GetLastError() == ERROR_ACCESS_DENIED),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UipiMismatch {
    None,
    /// CopyBox is Medium and target is High (Admin) — Windows blocks drop upward.
    TargetHigher,
    /// CopyBox is High (Admin) and target is Medium/Low — Windows blocks COM callback across MIC.
    SelfHigher,
}

/// Detects cross-integrity UIPI mismatch between CopyBox and `target_hwnd` in either direction.
pub fn check_window_uipi_mismatch(target_hwnd: HWND) -> UipiMismatch {
    if target_hwnd.0.is_null() {
        return UipiMismatch::None;
    }
    let self_pid = unsafe { GetCurrentProcessId() };
    let mut target_pid = 0u32;
    unsafe {
        let _ = GetWindowThreadProcessId(target_hwnd, Some(&mut target_pid));
    }
    if target_pid == 0 || target_pid == self_pid {
        return UipiMismatch::None;
    }
    let self_rid = get_current_process_integrity_rid();
    match get_process_integrity_rid(target_pid) {
        Ok(target_rid) => {
            if self_rid < SECURITY_MANDATORY_HIGH_RID && target_rid >= SECURITY_MANDATORY_HIGH_RID {
                UipiMismatch::TargetHigher
            } else if self_rid >= SECURITY_MANDATORY_HIGH_RID
                && target_rid < SECURITY_MANDATORY_HIGH_RID
            {
                UipiMismatch::SelfHigher
            } else {
                UipiMismatch::None
            }
        }
        Err(access_denied) => {
            if access_denied && self_rid < SECURITY_MANDATORY_HIGH_RID {
                UipiMismatch::TargetHigher
            } else {
                UipiMismatch::None
            }
        }
    }
}

/// Detects whether `target_hwnd` belongs to a process running at a strictly higher Windows integrity level
/// than CopyBox itself (in which case Windows UIPI blocks cross-process OLE Drag & Drop into it).
pub fn is_window_elevated_above_self(target_hwnd: HWND) -> bool {
    check_window_uipi_mismatch(target_hwnd) == UipiMismatch::TargetHigher
}

/// Launches a new elevated instance of CopyBox via the standard Windows UAC `runas` verb.
/// Uses `--wait-mutex` so the elevated instance cleanly takes over once this process exits.
pub fn restart_as_administrator(start_silent: bool) -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let exe_str = exe.to_string_lossy();
    let args = if start_silent {
        "--wait-mutex --silent"
    } else {
        "--wait-mutex"
    };
    let w_exe: Vec<u16> = exe_str.encode_utf16().chain(Some(0)).collect();
    let w_args: Vec<u16> = args.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let res = ShellExecuteW(
            HWND::default(),
            w!("runas"),
            PCWSTR(w_exe.as_ptr()),
            PCWSTR(w_args.as_ptr()),
            None,
            SW_SHOWNORMAL,
        );
        (res.0 as isize) > 32
    }
}
