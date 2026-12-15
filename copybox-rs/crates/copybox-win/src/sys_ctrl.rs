use std::collections::HashSet;
use std::ffi::c_void;
use std::mem::size_of;
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::path::Path;
use std::ptr;

use copybox_core::models::CustomActionItem;
use windows::core::{w, GUID, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    BOOL, CloseHandle, GetLastError, ERROR_ACCESS_DENIED, ERROR_BUFFER_OVERFLOW, ERROR_SUCCESS,
    HANDLE, HWND, LPARAM, LocalFree, RECT, WPARAM,
};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    eCapture, eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator,
};
use windows::Win32::NetworkManagement::IpHelper::{
    GetAdaptersAddresses, GAA_FLAG_INCLUDE_GATEWAYS, IF_TYPE_ETHERNET_CSMACD, IF_TYPE_IEEE80211,
    IF_TYPE_PROP_VIRTUAL, IF_TYPE_SOFTWARE_LOOPBACK, IF_TYPE_TUNNEL, IP_ADAPTER_ADDRESSES_LH,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};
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

/// Queries Windows' current app theme preference (`HKCU\...\Personalize\AppsUseLightTheme`).
/// Returns `true` for Light theme, `false` for Dark theme (or when key is absent).
pub fn is_windows_apps_light_theme() -> bool {
    unsafe {
        let subkey = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey, 0, KEY_READ, &mut hkey).is_err() {
            return false;
        }
        let mut val = 0u32;
        let mut sz = size_of::<u32>() as u32;
        let ok = RegQueryValueExW(
            hkey,
            w!("AppsUseLightTheme"),
            None,
            None,
            Some(&mut val as *mut u32 as *mut u8),
            Some(&mut sz),
        )
        .is_ok();
        let _ = RegCloseKey(hkey);
        ok && val != 0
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

fn strip_verbatim_prefix(p: &str) -> &str {
    p.strip_prefix(r"\\?\").unwrap_or(p)
}

fn normalize_win_path_key(p: &str) -> String {
    strip_verbatim_prefix(p.trim())
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase()
}

pub fn format_startup_command(exe: &Path) -> String {
    let raw = exe.to_string_lossy();
    let clean = strip_verbatim_prefix(raw.as_ref());
    format!("\"{clean}\" --silent")
}

/// Extracts the executable path from a Windows `Run` registry command string
/// (handles both quoted `"D:\Folder B\CopyBox.exe" --silent` and unquoted forms).
pub fn parse_startup_exe_path(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(rest) = s.strip_prefix('"') {
        let end = rest.find('"')?;
        let exe = rest[..end].trim();
        if exe.is_empty() {
            None
        } else {
            Some(exe.to_string())
        }
    } else {
        // Unquoted path: stop at `--` flag or `.exe` boundary if present
        let lower = s.to_ascii_lowercase();
        if let Some(idx) = lower.find(".exe") {
            Some(s[..idx + 4].trim().to_string())
        } else {
            s.split_whitespace().next().map(|v| v.to_string())
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupSyncDecision {
    KeepAsIs,
    WriteCurrentExe { set_setting_true: bool },
    SetSettingTrueOnly,
}

/// Pure reconciliation policy for portable folder moves (`Folder A -> Folder B`):
/// 1. If `settings.start_with_windows == true`: always ensure `HKCU\...\Run\CopyBox` matches the
///    current executable path + `--silent` (repairs stale Folder A path automatically on launch).
/// 2. If `settings.start_with_windows == false`:
///    - If `Run\CopyBox` already points to THIS exact exe -> sync setting back to `true`.
///    - If `Run\CopyBox` points to a dead/deleted old exe path (e.g. user moved only `CopyBox.exe`
///      from A -> B without `settings.json`) -> automatically heal `Run\CopyBox` to Folder B and
///      sync `start_with_windows = true`.
///    - If `Run\CopyBox` points to a DIFFERENT still-existing exe -> do NOT hijack it!
pub fn decide_startup_sync(
    setting_enabled: bool,
    reg_raw: Option<&str>,
    reg_exe_exists: bool,
    current_exe: &Path,
) -> StartupSyncDecision {
    let expected_cmd = format_startup_command(current_exe);
    let cur_key = normalize_win_path_key(&current_exe.to_string_lossy());

    let parsed_reg = reg_raw.and_then(parse_startup_exe_path);
    let reg_matches_cur_exe = parsed_reg
        .as_deref()
        .map(|p| normalize_win_path_key(p) == cur_key)
        .unwrap_or(false);
    let reg_has_silent = reg_raw
        .map(|r| r.to_ascii_lowercase().contains("--silent"))
        .unwrap_or(false);
    let exact_match = reg_raw
        .map(|r| r.trim().eq_ignore_ascii_case(&expected_cmd))
        .unwrap_or(false)
        || (reg_matches_cur_exe && reg_has_silent);

    if setting_enabled {
        if exact_match {
            StartupSyncDecision::KeepAsIs
        } else {
            StartupSyncDecision::WriteCurrentExe {
                set_setting_true: false,
            }
        }
    } else if reg_matches_cur_exe {
        if reg_has_silent {
            StartupSyncDecision::SetSettingTrueOnly
        } else {
            StartupSyncDecision::WriteCurrentExe {
                set_setting_true: true,
            }
        }
    } else if parsed_reg.is_some() && !reg_exe_exists {
        StartupSyncDecision::WriteCurrentExe {
            set_setting_true: true,
        }
    } else {
        StartupSyncDecision::KeepAsIs
    }
}

pub fn get_start_with_windows_command() -> Option<String> {
    unsafe {
        let subkey = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey, 0, KEY_READ, &mut hkey).is_err() {
            return None;
        }
        let mut reg_type = 0u32;
        let mut byte_len = 0u32;
        let q1 = RegQueryValueExW(
            hkey,
            w!("CopyBox"),
            None,
            Some(&mut reg_type as *mut u32 as *mut _),
            None,
            Some(&mut byte_len),
        );
        if q1.is_err() || byte_len == 0 || (reg_type != REG_SZ.0 && reg_type != 2) {
            let _ = RegCloseKey(hkey);
            return None;
        }
        let mut buf = vec![0u8; byte_len as usize];
        let q2 = RegQueryValueExW(
            hkey,
            w!("CopyBox"),
            None,
            None,
            Some(buf.as_mut_ptr()),
            Some(&mut byte_len),
        );
        let _ = RegCloseKey(hkey);
        if q2.is_err() {
            return None;
        }
        let wide_len = (byte_len as usize) / 2;
        let wide: Vec<u16> = (0..wide_len)
            .map(|i| u16::from_le_bytes([buf[i * 2], buf[i * 2 + 1]]))
            .collect();
        let trimmed = match wide.iter().position(|&c| c == 0) {
            Some(pos) => &wide[..pos],
            None => &wide[..],
        };
        let s = String::from_utf16_lossy(trimmed).trim().to_string();
        if s.is_empty() { None } else { Some(s) }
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
                let val = format_startup_command(&exe);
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

/// Automatically repairs the Windows `Run\CopyBox` startup path when the portable app was moved
/// from Folder A to Folder B. Returns the reconciled `start_with_windows` boolean for settings.
pub fn reconcile_start_with_windows_on_startup(setting_enabled: bool) -> bool {
    let Ok(cur_exe) = std::env::current_exe() else {
        return setting_enabled;
    };
    let reg_raw = get_start_with_windows_command();
    let reg_exe_exists = reg_raw
        .as_deref()
        .and_then(parse_startup_exe_path)
        .map(|p| Path::new(strip_verbatim_prefix(&p)).exists())
        .unwrap_or(false);

    match decide_startup_sync(setting_enabled, reg_raw.as_deref(), reg_exe_exists, &cur_exe) {
        StartupSyncDecision::KeepAsIs => setting_enabled,
        StartupSyncDecision::SetSettingTrueOnly => true,
        StartupSyncDecision::WriteCurrentExe { set_setting_true } => {
            let wrote = set_start_with_windows(true);
            if set_setting_true {
                wrote || setting_enabled
            } else {
                setting_enabled
            }
        }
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanAdapterCandidate {
    pub ip: Ipv4Addr,
    pub friendly_name: String,
    pub description: String,
    pub if_type: u32,
    pub is_up: bool,
    pub has_real_gateway: bool,
    pub has_real_mac: bool,
    pub ipv4_metric: u32,
}

/// Returns `true` when `ip` is a loopback, APIPA link-local, RFC 2544 fake-IP/TUN (`198.18.0.0/15`,
/// used by mihomo / Clash / sing-box / Shadowrocket TUN), CGNAT overlay (`100.64.0.0/10`, used by
/// Tailscale / WireGuard / EasyTier), unspecified, or multicast/reserved address.
pub fn is_excluded_lan_ipv4(ip: Ipv4Addr) -> bool {
    let [a, b, _, _] = ip.octets();
    if ip.is_unspecified()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_multicast()
        || a >= 224
        || a == 0
    {
        return true;
    }
    // 198.18.0.0/15: mihomo / Clash Meta / sing-box / FlClash default TUN & Fake-IP range!
    if a == 198 && (b == 18 || b == 19) {
        return true;
    }
    // 100.64.0.0/10: CGNAT / Tailscale / ZeroTier / WireGuard mesh overlay (not local Wi-Fi router LAN)
    if a == 100 && (64..=127).contains(&b) {
        return true;
    }
    false
}

/// Returns `true` when an adapter's type, friendly name, or description identifies a virtual,
/// proxy TUN/TAP (mihomo / Clash / sing-box / Wintun / WireGuard / OpenVPN / Tailscale / ZeroTier),
/// hypervisor (WSL / Hyper-V / VMware / VirtualBox / Docker), Bluetooth PAN, or game-booster NIC.
pub fn is_virtual_or_tunnel_adapter(if_type: u32, friendly_name: &str, description: &str) -> bool {
    if if_type == IF_TYPE_SOFTWARE_LOOPBACK
        || if_type == IF_TYPE_TUNNEL
        || if_type == IF_TYPE_PROP_VIRTUAL
    {
        return true;
    }
    let combined = format!(
        "{} {}",
        friendly_name.to_ascii_lowercase(),
        description.to_ascii_lowercase()
    );
    const SUBSTR_DENY: &[&str] = &[
        "mihomo",
        "clash",
        "flclash",
        "wintun",
        "sing-box",
        "singbox",
        "wireguard",
        "tailscale",
        "zerotier",
        "easytier",
        "netbird",
        "openvpn",
        "tap-windows",
        "hiddify",
        "nekoray",
        "v2ray",
        "xray",
        "shadowsocks",
        "radmin",
        "hamachi",
        "nordlynx",
        "mullvad",
        "cloudflare",
        "anyconnect",
        "globalprotect",
        "easyconnect",
        "sangfor",
        "fortinet",
        "pulse secure",
        "vethernet",
        "hyper-v",
        "vmware",
        "vmnet",
        "virtualbox",
        "vbox",
        "docker",
        "podman",
        "virtual",
        "tunnel",
        "loopback",
        "npcap",
        "bluetooth",
        "蓝牙",
        "wi-fi direct",
        "teredo",
        "isatap",
        "pseudo",
        "leigod",
        "biubiu",
    ];
    if SUBSTR_DENY.iter().any(|pat| combined.contains(pat)) {
        return true;
    }
    // Whole-word token checks for short names (e.g. mihomo's default adapter named "Meta" or "TUN")
    // so we NEVER false-match hardware names like "Intel" or "Realtek".
    const TOKEN_DENY: &[&str] = &["meta", "tun", "utun", "tap", "vpn", "wsl", "warp"];
    combined
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|tok| {
            TOKEN_DENY.contains(&tok)
                || (tok.starts_with("tun") && tok[3..].chars().all(|c| c.is_ascii_digit()) && tok.len() > 3)
                || (tok.starts_with("utun") && tok[4..].chars().all(|c| c.is_ascii_digit()) && tok.len() > 4)
        })
}

/// Picks the best phone-reachable physical LAN IPv4 from enumerated adapters.
/// Strictly excludes mihomo/Clash/sing-box TUN, VPN overlays, WSL/Hyper-V/VMware/VirtualBox,
/// loopback, APIPA, `198.18.0.0/15`, and `100.64.0.0/10`.
pub fn select_best_lan_ip(candidates: &[LanAdapterCandidate]) -> Option<String> {
    let mut best: Option<(i32, u32, Ipv4Addr)> = None;
    for c in candidates {
        if !c.is_up
            || is_excluded_lan_ipv4(c.ip)
            || is_virtual_or_tunnel_adapter(c.if_type, &c.friendly_name, &c.description)
        {
            continue;
        }
        let mut score: i32 = 0;
        if c.has_real_gateway {
            score += 100;
        }
        let [a, b, _, _] = c.ip.octets();
        if a == 192 && b == 168 {
            score += 50;
        } else if a == 10 {
            score += 40;
        } else if a == 172 && (16..=31).contains(&b) {
            score += 30;
        } else {
            score += 10;
        }
        if c.if_type == IF_TYPE_IEEE80211 {
            score += 32;
        } else if c.if_type == IF_TYPE_ETHERNET_CSMACD {
            score += 30;
        }
        if c.has_real_mac {
            score += 15;
        }
        let better = match best {
            None => true,
            Some((bs, bm, _)) => score > bs || (score == bs && c.ipv4_metric < bm),
        };
        if better {
            best = Some((score, c.ipv4_metric, c.ip));
        }
    }
    best.map(|(_, _, ip)| ip.to_string())
}

fn enumerate_windows_lan_candidates() -> Vec<LanAdapterCandidate> {
    let mut out = Vec::new();
    let mut buf_len: u32 = 16 * 1024;
    let mut aligned_buf: Vec<u64> = Vec::new();
    for _ in 0..3 {
        let words = ((buf_len as usize) + 7) / 8;
        aligned_buf.resize(words.max(1), 0);
        let rc = unsafe {
            GetAdaptersAddresses(
                AF_INET.0 as u32,
                GAA_FLAG_INCLUDE_GATEWAYS,
                None,
                Some(aligned_buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH),
                &mut buf_len,
            )
        };
        if rc == ERROR_SUCCESS.0 {
            break;
        }
        if rc != ERROR_BUFFER_OVERFLOW.0 {
            return out;
        }
    }
    if aligned_buf.is_empty() {
        return out;
    }

    unsafe {
        let mut cur = aligned_buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
        while !cur.is_null() {
            let ad = &*cur;
            let is_up = ad.OperStatus == IfOperStatusUp;
            let friendly_name = if ad.FriendlyName.is_null() {
                String::new()
            } else {
                ad.FriendlyName.to_string().unwrap_or_default()
            };
            let description = if ad.Description.is_null() {
                String::new()
            } else {
                ad.Description.to_string().unwrap_or_default()
            };
            let has_real_mac = ad.PhysicalAddressLength == 6
                && ad.PhysicalAddress[..6].iter().any(|&b| b != 0);

            // Check whether this adapter carries a real non-TUN IPv4 gateway
            let mut has_real_gateway = false;
            let mut gw = ad.FirstGatewayAddress;
            while !gw.is_null() {
                let sa = (*gw).Address.lpSockaddr;
                if !sa.is_null() && (*sa).sa_family == AF_INET {
                    let sin = &*(sa as *const SOCKADDR_IN);
                    let b = sin.sin_addr.S_un.S_un_b;
                    let gw_ip = Ipv4Addr::new(b.s_b1, b.s_b2, b.s_b3, b.s_b4);
                    if !is_excluded_lan_ipv4(gw_ip) {
                        has_real_gateway = true;
                        break;
                    }
                }
                gw = (*gw).Next;
            }

            let mut ua = ad.FirstUnicastAddress;
            while !ua.is_null() {
                let sa = (*ua).Address.lpSockaddr;
                if !sa.is_null() && (*sa).sa_family == AF_INET {
                    let sin = &*(sa as *const SOCKADDR_IN);
                    let b = sin.sin_addr.S_un.S_un_b;
                    let ip = Ipv4Addr::new(b.s_b1, b.s_b2, b.s_b3, b.s_b4);
                    out.push(LanAdapterCandidate {
                        ip,
                        friendly_name: friendly_name.clone(),
                        description: description.clone(),
                        if_type: ad.IfType,
                        is_up,
                        has_real_gateway,
                        has_real_mac,
                        ipv4_metric: ad.Ipv4Metric,
                    });
                }
                ua = (*ua).Next;
            }

            cur = ad.Next;
        }
    }
    out
}

/// Fast, zero-packet-sent physical LAN IPv4 discovery:
/// Enumerates real Windows adapters via `GetAdaptersAddresses`, strictly filtering out proxy TUN
/// adapters (mihomo / Clash / sing-box / Wintun `198.18.x.x`), VPN overlays (`100.64.x.x`), and
/// WSL / Hyper-V / VMware / VirtualBox / Docker virtual switches so phones on Wi-Fi can always connect!
pub fn get_best_lan_ip() -> String {
    let candidates = enumerate_windows_lan_candidates();
    if let Some(best) = select_best_lan_ip(&candidates) {
        return best;
    }

    // Fallback UDP route probe (still strictly filtering out loopback, APIPA, 198.18/15 & 100.64/10)
    for probe in &["192.168.1.1:80", "10.0.0.1:80", "8.8.8.8:80"] {
        if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
            if sock.connect(probe).is_ok() {
                if let Ok(addr) = sock.local_addr() {
                    if let IpAddr::V4(v4) = addr.ip() {
                        if !is_excluded_lan_ipv4(v4) {
                            return v4.to_string();
                        }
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
