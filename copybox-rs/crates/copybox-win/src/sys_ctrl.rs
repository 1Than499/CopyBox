use std::collections::HashSet;
use std::ffi::c_void;
use std::mem::size_of;
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;

use copybox_core::models::CustomActionItem;
use windows::core::{w, GUID, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    BOOL, CloseHandle, GetLastError, ERROR_ACCESS_DENIED, ERROR_BUFFER_OVERFLOW,
    ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, HANDLE, HWND, LPARAM, LocalFree, RECT, WAIT_OBJECT_0,
    WPARAM,
};
use windows::Win32::Globalization::{
    MultiByteToWideChar, CP_ACP, CP_OEMCP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS,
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
    GetSidIdentifierAuthority, GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation,
    TokenElevationType, TokenElevationTypeDefault, TokenIntegrityLevel, TokenUser,
    TOKEN_ELEVATION_TYPE, TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TOKEN_USER,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::System::Power::{
    GetSystemPowerStatus, PowerGetActiveScheme, PowerReadACValueIndex, PowerReadDCValueIndex,
    PowerSetActiveScheme, PowerWriteACValueIndex, PowerWriteDCValueIndex, SYSTEM_POWER_STATUS,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY, KEY_WRITE, REG_BINARY,
    REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetExitCodeProcess, OpenProcess, OpenProcessToken,
    QueryFullProcessImageNameW, WaitForSingleObject, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Shell::{
    ShellExecuteExW, ShellExecuteW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindow, GetWindowRect, GetWindowTextLengthW,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, SendMessageTimeoutW, GW_OWNER,
    GWL_EXSTYLE, HWND_BROADCAST, SMTO_ABORTIFHUNG, SW_HIDE, SW_SHOWNORMAL, WM_SETTINGCHANGE,
    WS_EX_TOOLWINDOW,
};

use crate::window_fx::bring_window_to_front;

const GUID_SUB_VIDEO: GUID = GUID::from_u128(0x7516b95f_f776_4464_8c53_06167f40cc99);
const GUID_VIDEO_BRIGHTNESS: GUID = GUID::from_u128(0xaded5e82_b909_4619_9949_f5d71dac0bcb);

pub fn get_master_volume() -> (i32, bool) {
    let _com = crate::clipboard::ComThreadGuard::enter();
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
    let _com = crate::clipboard::ComThreadGuard::enter();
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
    let _com = crate::clipboard::ComThreadGuard::enter();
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
    let _com = crate::clipboard::ComThreadGuard::enter();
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

fn is_on_battery_power() -> bool {
    unsafe {
        let mut sps = SYSTEM_POWER_STATUS::default();
        GetSystemPowerStatus(&mut sps).is_ok() && sps.ACLineStatus == 0
    }
}

pub fn get_screen_brightness() -> i32 {
    let on_dc = is_on_battery_power();
    unsafe {
        let mut p_scheme: *mut GUID = ptr::null_mut();
        if PowerGetActiveScheme(None, &mut p_scheme).is_ok() && !p_scheme.is_null() {
            let scheme = *p_scheme;
            let _ = LocalFree(windows::Win32::Foundation::HLOCAL(p_scheme as *mut c_void));
            let mut val = 0u32;
            let ok = if on_dc {
                PowerReadDCValueIndex(
                    None,
                    Some(&scheme),
                    Some(&GUID_SUB_VIDEO),
                    Some(&GUID_VIDEO_BRIGHTNESS),
                    &mut val,
                ) == ERROR_SUCCESS.0
            } else {
                PowerReadACValueIndex(
                    None,
                    Some(&scheme),
                    Some(&GUID_SUB_VIDEO),
                    Some(&GUID_VIDEO_BRIGHTNESS),
                    &mut val,
                )
                .is_ok()
            };
            if ok {
                return (val as i32).clamp(0, 100);
            }
        }
    }
    100
}

pub fn set_screen_brightness(percent: i32) {
    let val = percent.clamp(0, 100) as u32;
    let on_dc = is_on_battery_power();
    unsafe {
        let mut p_scheme: *mut GUID = ptr::null_mut();
        if PowerGetActiveScheme(None, &mut p_scheme).is_ok() && !p_scheme.is_null() {
            let scheme = *p_scheme;
            let _ = LocalFree(windows::Win32::Foundation::HLOCAL(p_scheme as *mut c_void));
            if on_dc {
                let _ = PowerWriteDCValueIndex(
                    None,
                    &scheme,
                    Some(&GUID_SUB_VIDEO),
                    Some(&GUID_VIDEO_BRIGHTNESS),
                    val,
                );
            } else {
                let _ = PowerWriteACValueIndex(
                    None,
                    &scheme,
                    Some(&GUID_SUB_VIDEO),
                    Some(&GUID_VIDEO_BRIGHTNESS),
                    val,
                );
            }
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

        // Broadcast asynchronously so hung top-level windows never stall the UI thread!
        std::thread::spawn(|| {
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
        });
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

pub const STARTUP_TASK_NAME: &str = "CopyBoxAutoStart";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const STARTUP_APPROVED_ENABLED_BYTES: [u8; 12] = [0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

/// Windows 10/11 `Explorer\StartupApproved\Run` binary convention:
/// Even leading byte (`0x02`, `0x06`, ...) = enabled; odd leading byte (`0x03`, `0x07`, ...) = disabled.
pub fn is_startup_approved_disabled(bytes: &[u8]) -> bool {
    !bytes.is_empty() && (bytes[0] & 1) == 1
}

/// Checks whether `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run\CopyBox`
/// currently marks CopyBox as disabled in Windows Task Manager / Startup Apps.
pub fn is_run_startup_approved_disabled() -> bool {
    unsafe {
        let subkey =
            w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey, 0, KEY_READ, &mut hkey).is_err() {
            return false;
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
        if q1.is_err() || byte_len == 0 || byte_len > 256 || reg_type != REG_BINARY.0 {
            let _ = RegCloseKey(hkey);
            return false;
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
        q2.is_ok() && is_startup_approved_disabled(&buf)
    }
}

/// Clears any Task Manager / optimizer `StartupApproved\Run` disable entry for CopyBox.
/// When `enable == true`, resets an existing disabled value to the canonical enabled bytes (`02 00..`);
/// when `enable == false`, deletes the entry cleanly so no stale disabled bit remains.
pub fn reset_run_startup_approved(enable: bool) {
    unsafe {
        let subkey =
            w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey, 0, KEY_READ | KEY_WRITE, &mut hkey).is_err() {
            return;
        }
        if enable {
            let mut reg_type = 0u32;
            let mut byte_len = 0u32;
            let exists = RegQueryValueExW(
                hkey,
                w!("CopyBox"),
                None,
                Some(&mut reg_type as *mut u32 as *mut _),
                None,
                Some(&mut byte_len),
            )
            .is_ok();
            if exists {
                let _ = RegSetValueExW(
                    hkey,
                    w!("CopyBox"),
                    0,
                    REG_BINARY,
                    Some(&STARTUP_APPROVED_ENABLED_BYTES),
                );
            }
        } else {
            let _ = RegDeleteValueW(hkey, w!("CopyBox"));
        }
        let _ = RegCloseKey(hkey);
    }
}

fn query_reg_sz_value(root: HKEY, subkey: PCWSTR, value_name: &str, wow64_64: bool) -> Option<String> {
    unsafe {
        let mut hkey = HKEY::default();
        let access = if wow64_64 {
            KEY_READ | KEY_WOW64_64KEY
        } else {
            KEY_READ
        };
        if RegOpenKeyExW(root, subkey, 0, access, &mut hkey).is_err() {
            return None;
        }
        let w_name: Vec<u16> = value_name.encode_utf16().chain(Some(0)).collect();
        let mut reg_type = 0u32;
        let mut byte_len = 0u32;
        let q1 = RegQueryValueExW(
            hkey,
            PCWSTR(w_name.as_ptr()),
            None,
            Some(&mut reg_type as *mut u32 as *mut _),
            None,
            Some(&mut byte_len),
        );
        if q1.is_err() || byte_len == 0 || byte_len > 8192 || (reg_type != REG_SZ.0 && reg_type != 2) {
            let _ = RegCloseKey(hkey);
            return None;
        }
        let mut buf = vec![0u8; byte_len as usize];
        let q2 = RegQueryValueExW(
            hkey,
            PCWSTR(w_name.as_ptr()),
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

/// Checks if a compatibility flags string contains `RUNASADMIN` (as set by File Properties ->
/// Compatibility -> "Run this program as an administrator").
pub fn compat_flags_contain_runasadmin(flags: &str) -> bool {
    flags
        .split_whitespace()
        .any(|tok| tok.eq_ignore_ascii_case("RUNASADMIN"))
}

/// Checks both HKCU and HKLM `AppCompatFlags\Layers` to detect whether Windows forces `exe` to
/// require UAC elevation (which causes Explorer to silently skip BOTH `Run` and `shell:startup`!).
pub fn has_runasadmin_compat_flag(exe: &Path) -> bool {
    let raw = strip_verbatim_prefix(&exe.to_string_lossy()).to_string();
    let subkey = w!(r"Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers");
    for (root, wow64) in [
        (HKEY_CURRENT_USER, false),
        (HKEY_LOCAL_MACHINE, true),
        (HKEY_LOCAL_MACHINE, false),
    ] {
        if let Some(flags) = query_reg_sz_value(root, subkey, &raw, wow64) {
            if compat_flags_contain_runasadmin(&flags) {
                return true;
            }
        }
    }
    false
}

/// Validates canonical Windows SID syntax (`S-1-<auth>-<sub1>-...`, ASCII digits and hyphens only)
/// before interpolating into Task Scheduler XML or CLI arguments.
pub fn is_valid_windows_sid(s: &str) -> bool {
    let t = s.trim();
    if t.len() < 7 || t.len() > 128 || !t.starts_with("S-1-") {
        return false;
    }
    let parts: Vec<&str> = t.split('-').collect();
    if parts.len() < 4 {
        return false;
    }
    parts[2..]
        .iter()
        .all(|p| !p.is_empty() && p.len() <= 20 && p.bytes().all(|b| b.is_ascii_digit()))
}

/// Returns `true` when Windows UAC Split-Token is active (`TokenElevationTypeFull` or
/// `TokenElevationTypeLimited`). Returns `false` when UAC is disabled or running under the
/// built-in Administrator account (`TokenElevationTypeDefault`), where Explorer itself runs
/// elevated and does NOT skip `HKCU\...\Run` or `shell:startup`.
pub fn is_uac_split_token_active() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| unsafe {
        let mut h_tok = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut h_tok).is_err() {
            return true;
        }
        let mut elev_type = TOKEN_ELEVATION_TYPE(0);
        let mut ret_len = 0u32;
        let ok = GetTokenInformation(
            h_tok,
            TokenElevationType,
            Some(&mut elev_type as *mut TOKEN_ELEVATION_TYPE as *mut c_void),
            size_of::<TOKEN_ELEVATION_TYPE>() as u32,
            &mut ret_len,
        )
        .is_ok();
        let _ = CloseHandle(h_tok);
        if !ok {
            return true;
        }
        elev_type != TokenElevationTypeDefault
    })
}

/// Returns the current interactive Windows user's canonical SID string (e.g. `S-1-5-21-...`)
/// using pure Win32 token queries (zero subprocess overhead).
pub fn get_current_user_sid() -> Option<String> {
    unsafe {
        let mut h_tok = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut h_tok).is_err() {
            return None;
        }
        let mut len = 0u32;
        let _ = GetTokenInformation(h_tok, TokenUser, None, 0, &mut len);
        if (len as usize) < size_of::<TOKEN_USER>() {
            let _ = CloseHandle(h_tok);
            return None;
        }
        let words = ((len as usize) + 7) / 8;
        let mut buf = vec![0u64; words];
        let ok = GetTokenInformation(
            h_tok,
            TokenUser,
            Some(buf.as_mut_ptr() as *mut c_void),
            (words * 8) as u32,
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(h_tok);
        if !ok {
            return None;
        }
        let tu = &*(buf.as_ptr() as *const TOKEN_USER);
        let sid = tu.User.Sid;
        if sid.0.is_null() {
            return None;
        }
        let auth_ptr = GetSidIdentifierAuthority(sid);
        let count_ptr = GetSidSubAuthorityCount(sid);
        if auth_ptr.is_null() || count_ptr.is_null() {
            return None;
        }
        let v = (*auth_ptr).Value;
        let auth: u64 = ((v[0] as u64) << 40)
            | ((v[1] as u64) << 32)
            | ((v[2] as u64) << 24)
            | ((v[3] as u64) << 16)
            | ((v[4] as u64) << 8)
            | (v[5] as u64);
        let count = *count_ptr as u32;
        let mut out = format!("S-1-{auth}");
        for i in 0..count {
            let sub = GetSidSubAuthority(sid, i);
            if sub.is_null() {
                return None;
            }
            out.push('-');
            out.push_str(&(*sub).to_string());
        }
        Some(out)
    }
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 16);
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn xml_unescape(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// Builds a canonical Windows Task Scheduler 1.2 XML definition for `\CopyBoxAutoStart`:
/// - `LogonTrigger` scoped to `user_sid` with 2-second delay (avoids logon I/O & Explorer tray storm)
/// - `DisallowStartIfOnBatteries = false` & `StopIfGoingOnBatteries = false` (works on laptops on DC!)
/// - `ExecutionTimeLimit = PT0S` (never killed after 72 hours!)
/// - Properly XML-escaped & quoted `<Command>` + `<WorkingDirectory>` for spaces & CJK paths.
pub fn build_startup_task_xml(user_sid: &str, exe: &Path, highest_available: bool) -> String {
    let clean_exe = strip_verbatim_prefix(&exe.to_string_lossy()).to_string();
    let work_dir = Path::new(&clean_exe)
        .parent()
        .map(|p| strip_verbatim_prefix(&p.to_string_lossy()).to_string())
        .unwrap_or_default();
    let quoted_cmd = format!("\"{clean_exe}\"");
    let run_level = if highest_available {
        "HighestAvailable"
    } else {
        "LeastPrivilege"
    };
    let sid_esc = xml_escape(user_sid.trim());
    let cmd_esc = xml_escape(&quoted_cmd);
    let dir_esc = xml_escape(&work_dir);

    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\r\n\
<Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\r\n\
  <RegistrationInfo>\r\n\
    <Description>CopyBox Auto Start on Windows Logon</Description>\r\n\
  </RegistrationInfo>\r\n\
  <Triggers>\r\n\
    <LogonTrigger>\r\n\
      <Enabled>true</Enabled>\r\n\
      <UserId>{sid_esc}</UserId>\r\n\
      <Delay>PT2S</Delay>\r\n\
    </LogonTrigger>\r\n\
  </Triggers>\r\n\
  <Principals>\r\n\
    <Principal id=\"Author\">\r\n\
      <UserId>{sid_esc}</UserId>\r\n\
      <LogonType>InteractiveToken</LogonType>\r\n\
      <RunLevel>{run_level}</RunLevel>\r\n\
    </Principal>\r\n\
  </Principals>\r\n\
  <Settings>\r\n\
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>\r\n\
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>\r\n\
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>\r\n\
    <AllowHardTerminate>false</AllowHardTerminate>\r\n\
    <StartWhenAvailable>true</StartWhenAvailable>\r\n\
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>\r\n\
    <IdleSettings>\r\n\
      <StopOnIdleEnd>false</StopOnIdleEnd>\r\n\
      <RestartOnIdle>false</RestartOnIdle>\r\n\
    </IdleSettings>\r\n\
    <AllowStartOnDemand>true</AllowStartOnDemand>\r\n\
    <Enabled>true</Enabled>\r\n\
    <Hidden>false</Hidden>\r\n\
    <RunOnlyIfIdle>false</RunOnlyIfIdle>\r\n\
    <WakeToRun>false</WakeToRun>\r\n\
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>\r\n\
    <Priority>7</Priority>\r\n\
  </Settings>\r\n\
  <Actions Context=\"Author\">\r\n\
    <Exec>\r\n\
      <Command>{cmd_esc}</Command>\r\n\
      <Arguments>--silent</Arguments>\r\n\
      <WorkingDirectory>{dir_esc}</WorkingDirectory>\r\n\
    </Exec>\r\n\
  </Actions>\r\n\
</Task>\r\n"
    )
}

fn extract_xml_tag_value<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&close)?;
    Some(xml[start..start + end].trim())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupTaskInfo {
    pub exe_path: String,
    pub highest_available: bool,
    pub enabled: bool,
}

/// Parses `<Command>`, `<RunLevel>`, and `<Settings><Enabled>` from `schtasks /Query /XML` output.
pub fn parse_startup_task_xml(xml: &str) -> Option<StartupTaskInfo> {
    let raw_cmd = extract_xml_tag_value(xml, "Command")?;
    let unescaped = xml_unescape(raw_cmd);
    let exe_path = parse_startup_exe_path(&unescaped)?;
    let highest_available = extract_xml_tag_value(xml, "RunLevel")
        .map(|v| v.eq_ignore_ascii_case("HighestAvailable"))
        .unwrap_or(false);
    let enabled = xml
        .find("<Settings>")
        .and_then(|pos| extract_xml_tag_value(&xml[pos..], "Enabled"))
        .map(|v| !v.eq_ignore_ascii_case("false"))
        .unwrap_or(true);
    Some(StartupTaskInfo {
        exe_path,
        highest_available,
        enabled,
    })
}

fn schtasks_exe_path() -> PathBuf {
    let sys_root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    sys_root.join("System32").join("schtasks.exe")
}

/// Fast (<0.05ms, zero-process-spawn) check whether `\CopyBoxAutoStart` exists in Task Scheduler registry cache.
/// Returns `Some(false)` when definitely absent, `Some(true)` when present, or `None` if inaccessible.
fn startup_task_cache_exists() -> Option<bool> {
    unsafe {
        let subkey = w!(
            r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Schedule\TaskCache\Tree\CopyBoxAutoStart"
        );
        let mut hkey = HKEY::default();
        let err = RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            subkey,
            0,
            KEY_READ | KEY_WOW64_64KEY,
            &mut hkey,
        );
        if err == ERROR_SUCCESS {
            let _ = RegCloseKey(hkey);
            Some(true)
        } else if err == ERROR_FILE_NOT_FOUND {
            Some(false)
        } else {
            None
        }
    }
}

fn decode_win32_codepage(bytes: &[u8], codepage: u32) -> Option<String> {
    if bytes.is_empty() {
        return Some(String::new());
    }
    unsafe {
        let needed = MultiByteToWideChar(codepage, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, None);
        if needed <= 0 {
            return None;
        }
        let mut wide = vec![0u16; needed as usize];
        let written = MultiByteToWideChar(
            codepage,
            MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0),
            bytes,
            Some(&mut wide),
        );
        if written <= 0 {
            return None;
        }
        Some(String::from_utf16_lossy(&wide[..written as usize]))
    }
}

fn decode_schtasks_output(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if let Ok(utf8) = std::str::from_utf8(bytes) {
        return utf8.to_string();
    }
    decode_win32_codepage(bytes, CP_OEMCP)
        .or_else(|| decode_win32_codepage(bytes, CP_ACP))
        .unwrap_or_else(|| String::from_utf8_lossy(bytes).into_owned())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupTaskProbe {
    Absent,
    Present(StartupTaskInfo),
    /// Task exists in `TaskCache\Tree\CopyBoxAutoStart`, but current non-elevated token could not
    /// read its XML (never treat as Absent or overwrite `HKCU\...\Run`!).
    PresentUnreadable,
}

fn startup_task_xml_file_path() -> PathBuf {
    let sys_root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    // Under WOW64 (32-bit process on 64-bit Windows), `System32\Tasks` redirects to
    // `SysWOW64\Tasks`, missing 64-bit Task Scheduler XMLs. Check `Sysnative\Tasks` first!
    #[cfg(target_pointer_width = "32")]
    {
        let sysnative = sys_root.join("Sysnative").join("Tasks").join(STARTUP_TASK_NAME);
        if sysnative.exists() {
            return sysnative;
        }
    }
    sys_root.join("System32").join("Tasks").join(STARTUP_TASK_NAME)
}

/// Probes `\CopyBoxAutoStart` with 0.1ms direct XML read first (zero subprocess!), falling back
/// to `schtasks.exe /Query /XML`, and preserving `PresentUnreadable` if ACL blocks non-admin reads.
pub fn probe_startup_task() -> StartupTaskProbe {
    let cache = startup_task_cache_exists();
    if cache == Some(false) {
        return StartupTaskProbe::Absent;
    }
    // 1. Fast path (~0.1ms, zero subprocess): Task Scheduler grants the `<Principal><UserId>` SID
    //    `(R)` permission on `%SystemRoot%\System32\Tasks\CopyBoxAutoStart` directly.
    if let Ok(bytes) = std::fs::read(startup_task_xml_file_path()) {
        let xml = decode_schtasks_output(&bytes);
        if let Some(info) = parse_startup_task_xml(&xml) {
            return StartupTaskProbe::Present(info);
        }
    }
    // 2. Fallback to `schtasks.exe /Query /TN CopyBoxAutoStart /XML`
    if let Ok(out) = Command::new(schtasks_exe_path())
        .args(["/Query", "/TN", STARTUP_TASK_NAME, "/XML"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        if out.status.success() {
            let xml = decode_schtasks_output(&out.stdout);
            if let Some(info) = parse_startup_task_xml(&xml) {
                return StartupTaskProbe::Present(info);
            }
        }
    }
    if cache == Some(true) {
        StartupTaskProbe::PresentUnreadable
    } else {
        StartupTaskProbe::Absent
    }
}

/// Queries the `\CopyBoxAutoStart` Windows Scheduled Task if registered and readable.
pub fn get_startup_task_info() -> Option<StartupTaskInfo> {
    match probe_startup_task() {
        StartupTaskProbe::Present(info) => Some(info),
        _ => None,
    }
}

/// Directly registers `\CopyBoxAutoStart` using `schtasks.exe /Create /XML /F` (zero console flash).
/// Succeeds immediately when running with Administrator privileges (or permitted accounts).
pub fn install_startup_task_direct(
    user_sid: &str,
    exe: &Path,
    highest_available: bool,
) -> bool {
    let sid = user_sid.trim();
    if !is_valid_windows_sid(sid) {
        return false;
    }
    static SEQ: AtomicU64 = AtomicU64::new(1);
    let xml = build_startup_task_xml(sid, exe, highest_available);
    let tmp = std::env::temp_dir().join(format!(
        "copybox_task_{}_{}.xml",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let mut utf16_bytes = Vec::with_capacity(2 + xml.len() * 2);
    utf16_bytes.extend_from_slice(&[0xFF, 0xFE]); // UTF-16LE BOM required by Task Scheduler XML
    for u in xml.encode_utf16() {
        utf16_bytes.extend_from_slice(&u.to_le_bytes());
    }
    if std::fs::write(&tmp, &utf16_bytes).is_err() {
        return false;
    }
    let ok = Command::new(schtasks_exe_path())
        .args(["/Create", "/TN", STARTUP_TASK_NAME, "/XML"])
        .arg(&tmp)
        .arg("/F")
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    let _ = std::fs::remove_file(&tmp);
    ok
}

/// Directly deletes `\CopyBoxAutoStart` from Task Scheduler. Returns `true` if deleted or already absent.
pub fn remove_startup_task_direct() -> bool {
    if startup_task_cache_exists() == Some(false) {
        return true;
    }
    let out = Command::new(schtasks_exe_path())
        .args(["/Delete", "/TN", STARTUP_TASK_NAME, "/F"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    match out {
        Ok(o) if o.status.success() => true,
        _ => startup_task_cache_exists() == Some(false),
    }
}

fn run_self_elevated_and_wait(parent_hwnd: HWND, args: &str) -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let clean = strip_verbatim_prefix(&exe.to_string_lossy()).to_string();
    let w_exe: Vec<u16> = clean.encode_utf16().chain(Some(0)).collect();
    let w_args: Vec<u16> = args.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let mut sei = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            hwnd: parent_hwnd,
            lpVerb: w!("runas"),
            lpFile: PCWSTR(w_exe.as_ptr()),
            lpParameters: PCWSTR(w_args.as_ptr()),
            lpDirectory: PCWSTR::null(),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        if ShellExecuteExW(&mut sei).is_err() {
            return false;
        }
        if sei.hProcess.0.is_null() {
            return false;
        }
        let wait = WaitForSingleObject(sei.hProcess, 15_000);
        let mut code = 1u32;
        let ok = wait == WAIT_OBJECT_0
            && GetExitCodeProcess(sei.hProcess, &mut code).is_ok()
            && code == 0;
        let _ = CloseHandle(sei.hProcess);
        ok
    }
}

/// Installs `\CopyBoxAutoStart` (for current user SID and current exe).
/// Runs directly if already elevated; otherwise triggers a single one-shot UAC helper invocation of
/// `CopyBox.exe --install-startup-task` (passing the original user's SID!) and cleans up `Run\CopyBox`.
pub fn enable_task_scheduler_startup_for(parent_hwnd: HWND, highest_available: bool) -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let Some(sid) = get_current_user_sid() else {
        return false;
    };
    let ok = if install_startup_task_direct(&sid, &exe, highest_available) {
        true
    } else if !is_current_process_elevated() {
        let mut args = format!("--install-startup-task --user-sid {sid}");
        if highest_available {
            args.push_str(" --elevated");
        }
        run_self_elevated_and_wait(parent_hwnd, &args)
    } else {
        false
    };
    if ok {
        // Remove Registry Run entry to prevent duplicate startup launches
        let _ = set_registry_run_startup(false);
        reset_run_startup_approved(false);
    }
    ok
}

pub fn enable_task_scheduler_startup(highest_available: bool) -> bool {
    enable_task_scheduler_startup_for(HWND::default(), highest_available)
}

/// Removes `\CopyBoxAutoStart` if present, falling back to a one-shot UAC helper if access is denied.
pub fn disable_task_scheduler_startup_for(parent_hwnd: HWND, allow_uac_prompt: bool) -> bool {
    if remove_startup_task_direct() {
        return true;
    }
    if allow_uac_prompt && !is_current_process_elevated() {
        return run_self_elevated_and_wait(parent_hwnd, "--remove-startup-task");
    }
    false
}

pub fn disable_task_scheduler_startup(allow_uac_prompt: bool) -> bool {
    disable_task_scheduler_startup_for(HWND::default(), allow_uac_prompt)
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

pub fn set_registry_run_startup(enable: bool) -> bool {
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
        if ok {
            reset_run_startup_approved(enable);
        }
        ok
    }
}

/// Switches autostart back to standard `HKCU\...\Run` registry mode and cleans up any Scheduled Task.
/// Short-circuits without touching `Run` if task removal fails or UAC is cancelled (prevents dual launch!).
pub fn switch_startup_to_registry_for(parent_hwnd: HWND) -> bool {
    if !disable_task_scheduler_startup_for(parent_hwnd, true) {
        return false;
    }
    set_registry_run_startup(true)
}

pub fn switch_startup_to_registry() -> bool {
    switch_startup_to_registry_for(HWND::default())
}

/// Enables or disables Windows autostart across both Registry (`Run` + `StartupApproved`) and
/// Windows Task Scheduler (`\CopyBoxAutoStart`):
/// - Only automatically chooses `HighestAvailable` Task Scheduler when `RUNASADMIN` compat flag is
///   set under UAC Split-Token (or when a Scheduled Task is already active), so temporarily clicking
///   "Restart as Admin" never hijacks normal Medium-integrity autostart and breaks Drag & Drop!
/// - When enabling in standard mode, writes `Run\CopyBox`, clears any `StartupApproved\Run` disabled
///   bit, and verifies read-back so antivirus blocks are detected immediately.
/// - When disabling, removes `\CopyBoxAutoStart` FIRST (aborting cleanly if UAC is cancelled) before
///   deleting `Run\CopyBox` and `StartupApproved\Run\CopyBox`.
pub fn set_start_with_windows_for(parent_hwnd: HWND, enable: bool) -> bool {
    if enable {
        let cur_exe = std::env::current_exe().ok();
        let has_compat_admin = cur_exe
            .as_deref()
            .map(has_runasadmin_compat_flag)
            .unwrap_or(false);
        let uac_split = is_uac_split_token_active();
        let task_probe = probe_startup_task();

        if uac_split && has_compat_admin {
            if enable_task_scheduler_startup_for(parent_hwnd, true) {
                return true;
            }
        } else {
            match task_probe {
                StartupTaskProbe::Present(task) => {
                    if enable_task_scheduler_startup_for(
                        parent_hwnd,
                        task.highest_available || (uac_split && has_compat_admin),
                    ) {
                        return true;
                    }
                    return false;
                }
                StartupTaskProbe::PresentUnreadable => {
                    if enable_task_scheduler_startup_for(parent_hwnd, uac_split && has_compat_admin)
                    {
                        return true;
                    }
                    return false;
                }
                StartupTaskProbe::Absent => {}
            }
        }

        // Standard HKCU\...\Run path + clear any StartupApproved disable bit + read-back verification
        if !set_registry_run_startup(true) {
            return false;
        }
        if let Some(exe) = cur_exe {
            let cur_key = normalize_win_path_key(&exe.to_string_lossy());
            let verified = get_start_with_windows_command()
                .and_then(|c| parse_startup_exe_path(&c))
                .map(|p| normalize_win_path_key(&p) == cur_key)
                .unwrap_or(false);
            if !verified {
                return false;
            }
        }
        true
    } else {
        // Delete Scheduled Task first so cancelling UAC does not leave half-deleted state!
        if !disable_task_scheduler_startup_for(parent_hwnd, true) {
            return false;
        }
        set_registry_run_startup(false)
    }
}

pub fn set_start_with_windows(enable: bool) -> bool {
    set_start_with_windows_for(HWND::default(), enable)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupHealth {
    /// Autostart is off in settings and nothing active targets this executable.
    Disabled,
    /// Healthy Task Scheduler logon trigger (`highest_available = true` supports Admin without UAC).
    TaskSchedulerOk { highest_available: bool },
    /// Healthy `HKCU\...\Run` entry and not disabled in `StartupApproved\Run`.
    RegistryRunOk,
    /// `Run` entry exists, but Windows Task Manager / optimizer marked `StartupApproved\Run` disabled!
    BlockedByStartupApproved,
    /// Executable has `RUNASADMIN` compat flag under UAC Split-Token while using Registry `Run`
    /// (or a `LeastPrivilege` task) — Windows Explorer silently skips it at logon!
    BlockedByRunAsAdmin,
    /// Registered path points to a different location or Scheduled Task is disabled.
    PathMismatchOrTaskDisabled,
    /// Settings expects autostart ON, but neither Registry nor Task Scheduler has an active entry
    /// (e.g. blocked by security software).
    NotRegistered,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupDiagnostics {
    pub health: StartupHealth,
    pub is_task_scheduler: bool,
    pub task_highest: bool,
    pub has_runasadmin_compat: bool,
    pub startup_approved_disabled: bool,
}

impl Default for StartupDiagnostics {
    fn default() -> Self {
        Self {
            health: StartupHealth::Disabled,
            is_task_scheduler: false,
            task_highest: false,
            has_runasadmin_compat: false,
            startup_approved_disabled: false,
        }
    }
}

/// Pure classifier for startup diagnostics (fully unit-testable without mutating Windows state).
/// Respects UAC Split-Token (`uac_split_token`), `PresentUnreadable` ACL edge cases, and multi-copy
/// isolation (never warns about another intact copy's path when `setting_enabled == false`).
pub fn evaluate_startup_diagnostics(
    setting_enabled: bool,
    current_exe: &Path,
    task_probe: &StartupTaskProbe,
    reg_raw: Option<&str>,
    startup_approved_disabled: bool,
    has_runasadmin_compat: bool,
    uac_split_token: bool,
) -> StartupDiagnostics {
    let cur_key = normalize_win_path_key(&current_exe.to_string_lossy());
    let runas_blocks_explorer = uac_split_token && has_runasadmin_compat;

    match task_probe {
        StartupTaskProbe::Present(t) => {
            let matches = normalize_win_path_key(&t.exe_path) == cur_key;
            if !setting_enabled && !matches {
                // Another installation owns the scheduled task; this copy has autostart OFF.
                return StartupDiagnostics {
                    health: StartupHealth::Disabled,
                    is_task_scheduler: false,
                    task_highest: false,
                    has_runasadmin_compat,
                    startup_approved_disabled,
                };
            }
            let health = if !t.enabled || !matches {
                StartupHealth::PathMismatchOrTaskDisabled
            } else if runas_blocks_explorer && !t.highest_available {
                StartupHealth::BlockedByRunAsAdmin
            } else {
                StartupHealth::TaskSchedulerOk {
                    highest_available: t.highest_available,
                }
            };
            return StartupDiagnostics {
                health,
                is_task_scheduler: true,
                task_highest: t.highest_available,
                has_runasadmin_compat,
                startup_approved_disabled,
            };
        }
        StartupTaskProbe::PresentUnreadable => {
            if !setting_enabled {
                return StartupDiagnostics {
                    health: StartupHealth::Disabled,
                    is_task_scheduler: false,
                    task_highest: false,
                    has_runasadmin_compat,
                    startup_approved_disabled,
                };
            }
            return StartupDiagnostics {
                health: StartupHealth::TaskSchedulerOk {
                    highest_available: has_runasadmin_compat,
                },
                is_task_scheduler: true,
                task_highest: has_runasadmin_compat,
                has_runasadmin_compat,
                startup_approved_disabled,
            };
        }
        StartupTaskProbe::Absent => {}
    }

    let reg_exe = reg_raw.and_then(parse_startup_exe_path);
    let reg_matches = reg_exe
        .as_deref()
        .map(|p| normalize_win_path_key(p) == cur_key)
        .unwrap_or(false);

    if !setting_enabled && !reg_matches {
        // Autostart is OFF for this copy (either unregistered or owned by another intact copy).
        return StartupDiagnostics {
            health: StartupHealth::Disabled,
            is_task_scheduler: false,
            task_highest: false,
            has_runasadmin_compat,
            startup_approved_disabled,
        };
    }

    let health = if reg_exe.is_none() {
        StartupHealth::NotRegistered
    } else if !reg_matches {
        StartupHealth::PathMismatchOrTaskDisabled
    } else if startup_approved_disabled {
        StartupHealth::BlockedByStartupApproved
    } else if runas_blocks_explorer {
        StartupHealth::BlockedByRunAsAdmin
    } else {
        StartupHealth::RegistryRunOk
    };

    StartupDiagnostics {
        health,
        is_task_scheduler: false,
        task_highest: false,
        has_runasadmin_compat,
        startup_approved_disabled,
    }
}

/// Inspects live Windows Registry, `StartupApproved\Run`, `AppCompatFlags\Layers`, and Task Scheduler
/// to report the true effective autostart state for the Settings UI.
pub fn diagnose_startup_status(setting_enabled: bool) -> StartupDiagnostics {
    let Ok(cur_exe) = std::env::current_exe() else {
        return StartupDiagnostics::default();
    };
    let task_probe = probe_startup_task();
    let reg_raw = get_start_with_windows_command();
    let approved_disabled = is_run_startup_approved_disabled();
    let compat_admin = has_runasadmin_compat_flag(&cur_exe);
    let uac_split = is_uac_split_token_active();
    evaluate_startup_diagnostics(
        setting_enabled,
        &cur_exe,
        &task_probe,
        reg_raw.as_deref(),
        approved_disabled,
        compat_admin,
        uac_split,
    )
}

/// Automatically repairs Windows autostart (both `Run\CopyBox` + `StartupApproved\Run` and
/// `\CopyBoxAutoStart` Task Scheduler) when the portable app was moved from Folder A to Folder B,
/// or when Task Manager / optimizer silently disabled `StartupApproved\Run`, or when `RUNASADMIN`
/// compat flag is set under UAC Split-Token while elevated.
/// Never hijacks normal Medium-integrity autostart during a temporary "Restart as Admin" session!
pub fn reconcile_start_with_windows_on_startup(setting_enabled: bool) -> bool {
    let Ok(cur_exe) = std::env::current_exe() else {
        return setting_enabled;
    };
    let cur_key = normalize_win_path_key(&cur_exe.to_string_lossy());
    let elevated = is_current_process_elevated();
    let compat_admin = has_runasadmin_compat_flag(&cur_exe);
    let uac_split = is_uac_split_token_active();

    // 1. Reconcile Task Scheduler first if `\CopyBoxAutoStart` exists
    match probe_startup_task() {
        StartupTaskProbe::Present(task) => {
            let task_matches = normalize_win_path_key(&task.exe_path) == cur_key;
            let task_exe_exists = Path::new(strip_verbatim_prefix(&task.exe_path)).exists();
            if setting_enabled {
                let need_upgrade_highest = uac_split && compat_admin && !task.highest_available;
                if (!task_matches || !task.enabled || need_upgrade_highest) && elevated {
                    let _ = enable_task_scheduler_startup(
                        task.highest_available || (uac_split && compat_admin),
                    );
                } else if task_matches && get_start_with_windows_command().is_some() {
                    // Clean stale duplicate Registry Run entry
                    let _ = set_registry_run_startup(false);
                }
                return true;
            } else if task_matches {
                return true;
            } else if !task_exe_exists {
                if elevated {
                    let _ = enable_task_scheduler_startup(
                        task.highest_available || (uac_split && compat_admin),
                    );
                }
                return true;
            } else {
                return false;
            }
        }
        StartupTaskProbe::PresentUnreadable => {
            // Task Scheduler entry exists; never duplicate into `HKCU\...\Run`!
            return setting_enabled;
        }
        StartupTaskProbe::Absent => {}
    }

    // 2. Only auto-upgrade Registry Run -> Task Scheduler when `RUNASADMIN` compat flag is actively
    //    set under UAC Split-Token AND we are already elevated (zero UAC prompt, fixes Explorer skip
    //    without breaking normal users who temporarily clicked "Restart as Admin" once!).
    if setting_enabled && elevated && uac_split && compat_admin {
        if enable_task_scheduler_startup(true) {
            return true;
        }
    }

    // 3. Reconcile standard HKCU\...\Run + StartupApproved\Run
    let reg_raw = get_start_with_windows_command();
    let reg_exe_exists = reg_raw
        .as_deref()
        .and_then(parse_startup_exe_path)
        .map(|p| Path::new(strip_verbatim_prefix(&p)).exists())
        .unwrap_or(false);

    match decide_startup_sync(setting_enabled, reg_raw.as_deref(), reg_exe_exists, &cur_exe) {
        StartupSyncDecision::KeepAsIs => {
            if setting_enabled && is_run_startup_approved_disabled() {
                reset_run_startup_approved(true);
            }
            setting_enabled
        }
        StartupSyncDecision::SetSettingTrueOnly => {
            if is_run_startup_approved_disabled() {
                reset_run_startup_approved(true);
            }
            true
        }
        StartupSyncDecision::WriteCurrentExe { set_setting_true } => {
            let wrote = set_registry_run_startup(true);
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
        let res = ShellExecuteW(
            HWND::default(),
            w!("open"),
            PCWSTR(w_target.as_ptr()),
            arg_ptr,
            None,
            SW_SHOWNORMAL,
        );
        (res.0 as isize) > 32
    }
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
        let ex = crate::window_fx::get_window_long_ptr(hwnd, GWL_EXSTYLE);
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
    let mut succeeded = false;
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
            succeeded = true;
            break;
        }
        if rc != ERROR_BUFFER_OVERFLOW.0 {
            return out;
        }
    }
    if !succeeded || aligned_buf.is_empty() {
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
    if (len as usize) < size_of::<TOKEN_MANDATORY_LABEL>() {
        return None;
    }
    let words = ((len as usize) + 7) / 8;
    let mut buf = vec![0u64; words];
    let buf_bytes = (words * 8) as u32;
    if GetTokenInformation(
        h_tok,
        TokenIntegrityLevel,
        Some(buf.as_mut_ptr() as *mut c_void),
        buf_bytes,
        &mut len,
    )
    .is_err()
        || (len as usize) < size_of::<TOKEN_MANDATORY_LABEL>()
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

/// Returns the Mandatory Integrity Level RID for the current process (cached once per process).
pub fn get_current_process_integrity_rid() -> u32 {
    static CACHED_RID: OnceLock<u32> = OnceLock::new();
    *CACHED_RID.get_or_init(|| unsafe {
        let mut h_tok = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut h_tok).is_ok() {
            let rid = query_token_integrity_rid(h_tok);
            let _ = CloseHandle(h_tok);
            if let Some(v) = rid {
                return v;
            }
        }
        SECURITY_MANDATORY_MEDIUM_RID
    })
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
            if target_rid > self_rid && target_rid >= SECURITY_MANDATORY_HIGH_RID {
                UipiMismatch::TargetHigher
            } else if self_rid >= SECURITY_MANDATORY_HIGH_RID && self_rid > target_rid {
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
    let exe_raw = exe.to_string_lossy();
    let exe_str = strip_verbatim_prefix(&exe_raw);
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
