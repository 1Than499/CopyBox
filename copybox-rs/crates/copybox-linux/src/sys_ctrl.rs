use std::collections::HashMap;
use std::ffi::CStr;
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};

use copybox_core::models::CustomActionItem;
use copybox_core::settings::get_user_config_dir;
use copybox_core::updater::{parse_github_release_json, UpdateCheckError, UpdateCheckOutcome};
use copybox_platform::capabilities::PlatformCapabilities;
use copybox_platform::startup::{StartupDiagnostics, StartupHealth};
use copybox_platform::traits::SystemServices;

use crate::util::{parse_proc_statm_rss_bytes, render_autostart_desktop_entry, score_lan_ipv4};

/// Detects the active Linux display server and returns the matching `PlatformCapabilities`.
pub fn detect_platform_capabilities() -> PlatformCapabilities {
    let wayland = std::env::var("WAYLAND_DISPLAY")
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false);
    let session_type = std::env::var("XDG_SESSION_TYPE")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let desktop = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let x11 = std::env::var("DISPLAY")
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false);

    if wayland || session_type == "wayland" {
        let supports_layer_shell = desktop.contains("kde")
            || desktop.contains("hyprland")
            || desktop.contains("sway")
            || desktop.contains("river")
            || desktop.contains("niri")
            || desktop.contains("wayfire")
            || desktop.contains("wlroots")
            || desktop.contains("cosmic");
        let mut caps = if supports_layer_shell {
            PlatformCapabilities::wayland_layer_shell_default()
        } else {
            PlatformCapabilities::wayland_basic_default()
        };
        let has_evdev = crate::input_hooks_linux::probe_evdev_readable();
        caps.supports_mouse_wake_hook = has_evdev;
        caps.supports_text_expander_hook = has_evdev;
        caps.supports_system_backdrop = desktop.contains("kde")
            || desktop.contains("hyprland")
            || desktop.contains("sway")
            || desktop.contains("cosmic")
            || desktop.contains("deepin");
        caps
    } else if x11 {
        let mut caps = PlatformCapabilities::x11_default();
        caps.supports_mouse_wake_hook = true;
        caps.supports_text_expander_hook = true;
        caps.supports_system_backdrop = true;
        caps
    } else {
        PlatformCapabilities::wayland_basic_default()
    }
}

pub fn get_private_working_set_bytes() -> u64 {
    let Ok(statm) = std::fs::read_to_string("/proc/self/statm") else {
        return 0;
    };
    let page_size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    if page_size <= 0 {
        return 0;
    }
    parse_proc_statm_rss_bytes(&statm, page_size as u64).unwrap_or(0)
}

pub fn get_formatted_memory_usage() -> String {
    let bytes = get_private_working_set_bytes();
    let mb = bytes as f64 / (1024.0 * 1024.0);
    format!("{mb:.1} MB")
}

pub fn trim_working_set() {
    #[cfg(target_env = "gnu")]
    unsafe {
        let _ = libc::malloc_trim(0);
    }
}

pub fn is_system_light_theme() -> bool {
    // 1. GNOME / GTK4 color-scheme via gsettings
    if let Ok(out) = Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "color-scheme"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    {
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
            if s.contains("prefer-dark") {
                return false;
            }
            if s.contains("prefer-light") || s.contains("default") {
                return true;
            }
        }
    }

    // 2. KDE Plasma kdeglobals fallback
    let kdeglobals = get_user_config_dir().join("kdeglobals");
    if let Ok(txt) = std::fs::read_to_string(kdeglobals) {
        let lower = txt.to_ascii_lowercase();
        if lower.contains("breezedark") || lower.contains("colorscheme=dark") {
            return false;
        }
        if lower.contains("breezelight") || lower.contains("colorscheme=breezeclassic") {
            return true;
        }
    }

    false
}

pub fn is_current_process_elevated() -> bool {
    unsafe { libc::geteuid() == 0 }
}

pub fn open_url_or_path(target: &str) -> bool {
    let t = target.trim();
    if t.is_empty() {
        return false;
    }
    Command::new("xdg-open")
        .arg(t)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
}

pub fn reveal_in_file_manager(path: &str) -> bool {
    let p = Path::new(path.trim());
    if !p.exists() {
        if let Some(parent) = p.parent() {
            if parent.exists() {
                return open_url_or_path(&parent.to_string_lossy());
            }
        }
        return false;
    }

    let abs = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let uri = format!("file://{}", abs.to_string_lossy());
    let dbus_ok = Command::new("dbus-send")
        .args([
            "--session",
            "--dest=org.freedesktop.FileManager1",
            "--type=method_call",
            "/org/freedesktop/FileManager1",
            "org.freedesktop.FileManager1.ShowItems",
            &format!("array:string:{uri}"),
            "string:",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|st| st.success())
        .unwrap_or(false);
    if dbus_ok {
        return true;
    }

    if abs.is_file() {
        if let Some(parent) = abs.parent() {
            return open_url_or_path(&parent.to_string_lossy());
        }
    }
    open_url_or_path(&abs.to_string_lossy())
}

pub fn execute_custom_action(action: &CustomActionItem) -> bool {
    let raw = action.command_or_path.trim();
    if raw.is_empty() {
        return false;
    }
    if raw.starts_with("http://") || raw.starts_with("https://") || raw.starts_with("file://") {
        return open_url_or_path(raw);
    }
    let p = Path::new(raw);
    if p.exists() && p.is_dir() {
        return open_url_or_path(raw);
    }
    if p.exists() {
        return Command::new(raw)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_ok();
    }
    Command::new("sh")
        .args(["-c", raw])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
}

pub fn autostart_desktop_path() -> PathBuf {
    get_user_config_dir().join("autostart").join("copybox.desktop")
}

pub fn set_start_with_linux(enabled: bool) -> bool {
    let path = autostart_desktop_path();
    if !enabled {
        return if path.exists() {
            std::fs::remove_file(&path).is_ok()
        } else {
            true
        };
    }
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    if let Some(parent) = path.parent() {
        if std::fs::create_dir_all(parent).is_err() {
            return false;
        }
    }
    let content = render_autostart_desktop_entry(&exe);
    std::fs::write(&path, content).is_ok()
}

pub fn diagnose_startup_status(enabled: bool) -> StartupDiagnostics {
    let path = autostart_desktop_path();
    if !enabled {
        return StartupDiagnostics {
            health: StartupHealth::Disabled,
            ..Default::default()
        };
    }
    let Ok(content) = std::fs::read_to_string(&path) else {
        return StartupDiagnostics {
            health: StartupHealth::NotRegistered,
            ..Default::default()
        };
    };
    if content
        .lines()
        .any(|l| l.trim().eq_ignore_ascii_case("Hidden=true") || l.trim().eq_ignore_ascii_case("X-GNOME-Autostart-enabled=false"))
    {
        return StartupDiagnostics {
            health: StartupHealth::BlockedByStartupApproved,
            startup_approved_disabled: true,
            ..Default::default()
        };
    }
    let Ok(exe) = std::env::current_exe() else {
        return StartupDiagnostics {
            health: StartupHealth::RegistryRunOk,
            ..Default::default()
        };
    };
    let exe_str = exe.to_string_lossy();
    let has_matching_exec = content
        .lines()
        .find(|l| l.trim_start().starts_with("Exec="))
        .is_some_and(|l| l.contains(exe_str.as_ref()));
    let health = if has_matching_exec {
        StartupHealth::RegistryRunOk
    } else {
        StartupHealth::PathMismatchOrTaskDisabled
    };
    StartupDiagnostics {
        health,
        ..Default::default()
    }
}

pub fn reconcile_start_with_linux_on_startup(enabled: bool) -> bool {
    if !enabled {
        return false;
    }
    let diag = diagnose_startup_status(true);
    if diag.health == StartupHealth::PathMismatchOrTaskDisabled {
        let _ = set_start_with_linux(true);
    }
    true
}

pub fn get_best_lan_ip() -> String {
    let mut best: Option<(i32, Ipv4Addr)> = None;
    unsafe {
        let mut ifap: *mut libc::ifaddrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut ifap) == 0 && !ifap.is_null() {
            let mut cur = ifap;
            while !cur.is_null() {
                let ifa = &*cur;
                if !ifa.ifa_addr.is_null()
                    && !ifa.ifa_name.is_null()
                    && (*ifa.ifa_addr).sa_family as i32 == libc::AF_INET
                    && (ifa.ifa_flags & libc::IFF_UP as u32) != 0
                {
                    let name = CStr::from_ptr(ifa.ifa_name).to_string_lossy();
                    let sa = &*(ifa.ifa_addr as *const libc::sockaddr_in);
                    let ip = Ipv4Addr::from(u32::from_be(sa.sin_addr.s_addr));
                    if let Some(score) = score_lan_ipv4(&name, ip) {
                        if best.is_none_or(|(bs, _)| score > bs) {
                            best = Some((score, ip));
                        }
                    }
                }
                cur = ifa.ifa_next;
            }
            libc::freeifaddrs(ifap);
        }
    }
    if let Some((_, ip)) = best {
        return ip.to_string();
    }
    // Fallback route probe without sending any packet
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("8.8.8.8:80").is_ok() {
            if let Ok(local) = sock.local_addr() {
                if let IpAddr::V4(v4) = local.ip() {
                    if !v4.is_loopback() && !v4.is_unspecified() {
                        return v4.to_string();
                    }
                }
            }
        }
    }
    "127.0.0.1".to_string()
}

#[derive(Clone)]
enum IconCacheEntry {
    Pending,
    Ready(String),
    Missing,
}

fn icon_cache() -> &'static Mutex<HashMap<String, IconCacheEntry>> {
    static CACHE: OnceLock<Mutex<HashMap<String, IconCacheEntry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn sanitize_icon_slug(proc_name: &str) -> String {
    proc_name
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn find_icon_name_from_desktop_files(proc_lower: &str) -> Option<String> {
    let mut dirs = vec![
        PathBuf::from("/usr/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
    ];
    if let Ok(home) = std::env::var("HOME") {
        dirs.push(PathBuf::from(home).join(".local/share/applications"));
    }
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let stem = p
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let stem_match = stem == proc_lower || stem.ends_with(&format!(".{proc_lower}"));
            let Ok(text) = std::fs::read_to_string(&p) else {
                continue;
            };
            let mut exec_match = stem_match;
            let mut icon_val: Option<String> = None;
            let mut in_desktop_entry = false;
            for line in text.lines() {
                let t = line.trim();
                if t.starts_with('[') {
                    in_desktop_entry = t == "[Desktop Entry]";
                    continue;
                }
                if !in_desktop_entry {
                    continue;
                }
                if let Some(v) = t.strip_prefix("Icon=") {
                    icon_val = Some(v.trim().to_string());
                } else if let Some(v) = t.strip_prefix("Exec=") {
                    let bin = v.split_whitespace().next().unwrap_or("").trim_matches('"');
                    let base = Path::new(bin)
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    if base == proc_lower {
                        exec_match = true;
                    }
                }
            }
            if exec_match {
                if let Some(ic) = icon_val {
                    if !ic.is_empty() {
                        return Some(ic);
                    }
                }
            }
        }
    }
    None
}

fn find_icon_png_path(icon_name: &str) -> Option<PathBuf> {
    let direct = Path::new(icon_name);
    if direct.is_absolute() && direct.exists() {
        if direct
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("png"))
        {
            return Some(direct.to_path_buf());
        }
        return None;
    }

    let mut roots = vec![
        PathBuf::from("/usr/share/icons/hicolor"),
        PathBuf::from("/usr/share/pixmaps"),
    ];
    if let Ok(home) = std::env::var("HOME") {
        roots.push(PathBuf::from(home).join(".local/share/icons/hicolor"));
    }

    let sizes = ["64x64", "48x48", "128x128", "32x32", "256x256", "24x24"];
    for root in roots {
        if root.ends_with("pixmaps") {
            let cand = root.join(format!("{icon_name}.png"));
            if cand.exists() {
                return Some(cand);
            }
            continue;
        }
        for sz in sizes {
            let cand = root.join(sz).join("apps").join(format!("{icon_name}.png"));
            if cand.exists() {
                return Some(cand);
            }
        }
    }
    None
}

pub fn resolve_app_icon_nonblocking(storage_dir: &Path, proc_name: &str) -> Option<String> {
    let key = sanitize_icon_slug(proc_name);
    if key.is_empty() {
        return None;
    }
    let cache = icon_cache();
    if let Ok(mut map) = cache.lock() {
        match map.get(&key) {
            Some(IconCacheEntry::Ready(p)) => return Some(p.clone()),
            Some(IconCacheEntry::Pending) | Some(IconCacheEntry::Missing) => return None,
            None => {
                map.insert(key.clone(), IconCacheEntry::Pending);
            }
        }
    } else {
        return None;
    }

    let dir = storage_dir.join("app_icons");
    let target = dir.join(format!("{key}.png"));
    if target.exists() {
        let p = target.to_string_lossy().into_owned();
        if let Ok(mut map) = cache.lock() {
            map.insert(key, IconCacheEntry::Ready(p.clone()));
        }
        return Some(p);
    }

    let proc_lower = proc_name.trim().to_ascii_lowercase();
    let _ = std::thread::Builder::new()
        .name("copybox-icon-scan".to_string())
        .spawn(move || {
            let found = find_icon_name_from_desktop_files(&proc_lower)
                .and_then(|name| find_icon_png_path(&name))
                .or_else(|| find_icon_png_path(&proc_lower));
            let result = if let Some(src) = found {
                let _ = std::fs::create_dir_all(&dir);
                if std::fs::copy(&src, &target).is_ok() {
                    IconCacheEntry::Ready(target.to_string_lossy().into_owned())
                } else {
                    IconCacheEntry::Missing
                }
            } else {
                IconCacheEntry::Missing
            };
            if let Ok(mut map) = icon_cache().lock() {
                map.insert(key, result);
            }
        });
    None
}

pub fn check_latest_release() -> Result<UpdateCheckOutcome, UpdateCheckError> {
    let url = format!(
        "https://{}{}",
        copybox_core::updater::GITHUB_API_HOST,
        copybox_core::updater::GITHUB_LATEST_RELEASE_API_PATH
    );
    let out = Command::new("curl")
        .args([
            "-fsSL",
            "--max-time",
            "8",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            &format!("User-Agent: CopyBox/{}", copybox_core::APP_VERSION),
            "-w",
            "\n%{http_code}",
            &url,
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|_| UpdateCheckError::Network)?;

    let text = String::from_utf8_lossy(&out.stdout);
    let (body, code_str) = match text.rsplit_once('\n') {
        Some((b, c)) => (b, c.trim()),
        None => ("", text.trim()),
    };
    if code_str == "403" || code_str == "429" {
        return Err(UpdateCheckError::RateLimited);
    }
    if code_str == "404" {
        return Err(UpdateCheckError::NoRelease);
    }
    if !out.status.success() || body.trim().is_empty() {
        return Err(UpdateCheckError::Network);
    }
    let is_32bit = cfg!(target_pointer_width = "32");
    parse_github_release_json(body, copybox_core::APP_VERSION, is_32bit)
}

pub struct LinuxSystemServices;

impl SystemServices for LinuxSystemServices {
    fn is_system_light_theme(&self) -> bool {
        is_system_light_theme()
    }

    fn get_formatted_memory_usage(&self) -> String {
        get_formatted_memory_usage()
    }

    fn trim_working_set(&self) {
        trim_working_set();
    }

    fn open_url_or_path(&self, target: &str) -> bool {
        open_url_or_path(target)
    }

    fn reveal_in_file_manager(&self, path: &str) -> bool {
        reveal_in_file_manager(path)
    }

    fn execute_custom_action(&self, action: &CustomActionItem) -> bool {
        execute_custom_action(action)
    }

    fn diagnose_startup_status(&self, enabled: bool) -> StartupDiagnostics {
        diagnose_startup_status(enabled)
    }

    fn set_start_with_windows(&self, enabled: bool) -> bool {
        set_start_with_linux(enabled)
    }

    fn resolve_app_icon_nonblocking(&self, storage_dir: &Path, proc_name: &str) -> Option<String> {
        resolve_app_icon_nonblocking(storage_dir, proc_name)
    }

    fn get_best_lan_ip(&self) -> String {
        get_best_lan_ip()
    }

    fn check_latest_release(&self) -> Result<UpdateCheckOutcome, UpdateCheckError> {
        check_latest_release()
    }
}
