use std::net::Ipv4Addr;
use std::path::Path;

/// Percent-decodes a UTF-8 byte sequence from an RFC 2483 `file://` URI.
fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Percent-encodes a local filesystem path for RFC 2483 `text/uri-list` (`file:///...`).
fn percent_encode_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len() + 16);
    for &b in path.as_bytes() {
        let safe = matches!(b,
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9'
            | b'-' | b'_' | b'.' | b'~' | b'/' | b':' | b'@' | b'+' | b'='
        );
        if safe {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(to_hex_upper(b >> 4));
            out.push(to_hex_upper(b & 0x0F));
        }
    }
    out
}

#[inline]
fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[inline]
fn to_hex_upper(n: u8) -> char {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    HEX[(n & 0x0F) as usize] as char
}

/// Parses an RFC 2483 `text/uri-list` payload into local filesystem paths.
/// Ignores blank lines, `#` comment lines, and non-`file://` schemes.
pub fn parse_uri_list(raw: &str) -> Vec<String> {
    let mut paths = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let rest = if let Some(r) = trimmed.strip_prefix("file://localhost/") {
            format!("/{r}")
        } else if let Some(r) = trimmed.strip_prefix("file:///") {
            format!("/{r}")
        } else if let Some(r) = trimmed.strip_prefix("file://") {
            if let Some(slash_idx) = r.find('/') {
                r[slash_idx..].to_string()
            } else {
                continue;
            }
        } else {
            continue;
        };
        let decoded = percent_decode(&rest);
        if !decoded.is_empty() {
            paths.push(decoded);
        }
    }
    paths
}

/// Formats local filesystem paths as CRLF-delimited RFC 2483 `text/uri-list`.
pub fn format_uri_list(paths: &[String]) -> String {
    let mut out = String::new();
    for p in paths {
        let trimmed = p.trim();
        if trimmed.is_empty() {
            continue;
        }
        out.push_str("file://");
        if !trimmed.starts_with('/') {
            out.push('/');
        }
        out.push_str(&percent_encode_path(trimmed));
        out.push_str("\r\n");
    }
    out
}

/// Returns true when the target X11 window belongs to a Linux terminal emulator where
/// pasting requires `Ctrl+Shift+V` instead of `Ctrl+V`.
pub fn is_terminal_window(proc_name: &str, wm_class: &str) -> bool {
    const TERMINALS: &[&str] = &[
        "gnome-terminal",
        "gnome-terminal-server",
        "konsole",
        "alacritty",
        "kitty",
        "wezterm",
        "wezterm-gui",
        "foot",
        "xfce4-terminal",
        "tilix",
        "terminator",
        "xterm",
        "urxvt",
        "rxvt-unicode",
        "st",
        "st-256color",
        "ghostty",
        "rio",
        "sakura",
        "lxterminal",
        "mate-terminal",
        "qterminal",
        "tabby",
        "hyper",
        "guake",
        "yakuake",
    ];
    let p = proc_name.trim().to_ascii_lowercase();
    let c = wm_class.trim().to_ascii_lowercase();
    for &t in TERMINALS {
        if p == t || p.starts_with(&format!("{t}-")) || c == t || c.contains(t) {
            return true;
        }
    }
    false
}

/// Renders an XDG Autostart `.desktop` entry launching CopyBox silently on login.
pub fn render_autostart_desktop_entry(exe_path: &Path) -> String {
    let exe_str = exe_path.to_string_lossy();
    let escaped = exe_str.replace('\\', "\\\\").replace('"', "\\\"");
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Version=1.0\n\
         Name=CopyBox\n\
         Comment=Native cross-platform clipboard manager\n\
         Exec=\"{escaped}\" --silent\n\
         Terminal=false\n\
         StartupNotify=false\n\
         X-GNOME-Autostart-enabled=true\n"
    )
}

/// Filters virtual/container/tunnel interfaces and scores real LAN IPv4 addresses
/// (`192.168.*` > `10.*` > `172.16-31.*` > link-local/other).
pub fn score_lan_ipv4(iface_name: &str, ip: Ipv4Addr) -> Option<i32> {
    if ip.is_loopback() || ip.is_unspecified() || ip.is_multicast() || ip.is_broadcast() {
        return None;
    }
    let name = iface_name.trim().to_ascii_lowercase();
    if name == "lo"
        || name.starts_with("docker")
        || name.starts_with("br-")
        || name.starts_with("veth")
        || name.starts_with("virbr")
        || name.starts_with("vmnet")
        || name.starts_with("vboxnet")
        || name.starts_with("zt")
        || name.starts_with("tailscale")
        || name.starts_with("wg")
        || name.starts_with("tun")
        || name.starts_with("tap")
        || name.starts_with("cni")
        || name.starts_with("flannel")
    {
        return None;
    }
    if ip.is_link_local() {
        return None;
    }
    let oct = ip.octets();
    let mut score = if oct[0] == 192 && oct[1] == 168 {
        300
    } else if oct[0] == 10 {
        200
    } else if oct[0] == 172 && (16..=31).contains(&oct[1]) {
        150
    } else {
        50
    };
    if name.starts_with("wlan") || name.starts_with("wlp") || name.starts_with("eth") || name.starts_with("enp") || name.starts_with("eno") || name.starts_with("ens") {
        score += 20;
    }
    Some(score)
}

/// Parses the second field (resident set size in pages) of Linux `/proc/self/statm`.
pub fn parse_proc_statm_rss_bytes(statm_content: &str, page_size: u64) -> Option<u64> {
    if page_size == 0 {
        return None;
    }
    let rss_pages: u64 = statm_content.split_whitespace().nth(1)?.parse().ok()?;
    Some(rss_pages.saturating_mul(page_size))
}

/// Evaluates whether a screen pointer position sits inside a 3px outer edge-dwell trigger strip
/// while automatically skipping internal seams shared between adjacent monitors.
pub fn eval_edge_dwell_hit(
    pt_x: i32,
    pt_y: i32,
    monitors: &[(i32, i32, i32, i32)], // (left, top, right, bottom)
    dock_edge: &str,
    primary_only: bool,
) -> bool {
    if monitors.is_empty() {
        return false;
    }
    let mon = if primary_only {
        monitors[0]
    } else if let Some(&m) = monitors
        .iter()
        .find(|&&(l, t, r, b)| pt_x >= l && pt_x < r && pt_y >= t && pt_y < b)
    {
        m
    } else {
        return false;
    };
    let (l, t, r, b) = mon;
    const THRESH: i32 = 3;
    let edge = dock_edge.trim().to_ascii_lowercase();
    if edge == "left" {
        if (pt_x - l).abs() > THRESH || pt_y < t || pt_y >= b {
            return false;
        }
        // Skip internal seam where another monitor sits immediately to the left
        let is_seam = monitors.iter().any(|&(ol, ot, or, ob)| {
            (or - l).abs() <= 4 && ol < l && pt_y >= ot && pt_y < ob
        });
        !is_seam
    } else if edge == "top" {
        if (pt_y - t).abs() > THRESH || pt_x < l || pt_x >= r {
            return false;
        }
        let is_seam = monitors.iter().any(|&(ol, ot, or, ob)| {
            (ob - t).abs() <= 4 && ot < t && pt_x >= ol && pt_x < or
        });
        !is_seam
    } else {
        if (r - 1 - pt_x).abs() > THRESH || pt_y < t || pt_y >= b {
            return false;
        }
        let is_seam = monitors.iter().any(|&(ol, ot, _or, ob)| {
            (ol - r).abs() <= 4 && ol >= r && pt_y >= ot && pt_y < ob
        });
        !is_seam
    }
}

/// Cross-platform payload for native outbound drag-and-drop (X11 XDND v5 / Wayland wl_data_source).
/// Strictly copy-only (`XdndActionCopy` / `DndAction::Copy`) to protect user source files.
#[derive(Debug, Clone, Default)]
pub struct ExternalDragPayload {
    pub text: Option<String>,
    pub uri_paths: Vec<String>,
    pub image_png: Option<Vec<u8>>,
}

impl ExternalDragPayload {
    pub fn is_empty(&self) -> bool {
        self.text.as_deref().is_none_or(|t| t.is_empty())
            && self.uri_paths.is_empty()
            && self.image_png.as_deref().is_none_or(|b| b.is_empty())
    }

    pub fn offered_mimes(&self) -> Vec<&'static str> {
        let mut mimes = Vec::with_capacity(4);
        if !self.uri_paths.is_empty() {
            mimes.push("text/uri-list");
        }
        if self.image_png.as_deref().is_some_and(|b| !b.is_empty()) {
            mimes.push("image/png");
        }
        if self.text.as_deref().is_some_and(|t| !t.is_empty()) {
            mimes.push("text/plain;charset=utf-8");
            mimes.push("UTF8_STRING");
        }
        mimes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_uri_list_roundtrip_utf8_and_spaces() {
        let paths = vec![
            "/home/user/文档/测试 文件.txt".to_string(),
            "/tmp/hello world (1).png".to_string(),
        ];
        let encoded = format_uri_list(&paths);
        assert!(encoded.contains("file:///home/user/"));
        assert!(encoded.contains("%20"));
        assert!(encoded.contains("\r\n"));

        let with_comments = format!("# copybox comment\r\n\r\n{encoded}http://example.com/ignored\r\n");
        assert_eq!(parse_uri_list(&with_comments), paths);
    }

    #[test]
    fn test_is_terminal_window() {
        assert!(is_terminal_window("gnome-terminal-server", "Gnome-terminal"));
        assert!(is_terminal_window("kitty", "kitty"));
        assert!(is_terminal_window("alacritty", "Alacritty"));
        assert!(is_terminal_window("wezterm-gui", "org.wezfurlong.wezterm"));
        assert!(is_terminal_window("konsole", "konsole"));
        assert!(is_terminal_window("ghostty", "com.mitchellh.ghostty"));
        assert!(!is_terminal_window("firefox", "Navigator"));
        assert!(!is_terminal_window("code", "Code"));
    }

    #[test]
    fn test_render_autostart_desktop_entry() {
        let entry = render_autostart_desktop_entry(Path::new("/opt/My CopyBox/CopyBox"));
        assert!(entry.contains("[Desktop Entry]"));
        assert!(entry.contains("Exec=\"/opt/My CopyBox/CopyBox\" --silent"));
        assert!(entry.contains("X-GNOME-Autostart-enabled=true"));
    }

    #[test]
    fn test_score_lan_ipv4_filters_virtual_interfaces() {
        assert_eq!(score_lan_ipv4("lo", Ipv4Addr::new(127, 0, 0, 1)), None);
        assert_eq!(score_lan_ipv4("docker0", Ipv4Addr::new(172, 17, 0, 1)), None);
        assert_eq!(score_lan_ipv4("br-1234", Ipv4Addr::new(192, 168, 99, 1)), None);
        assert_eq!(score_lan_ipv4("vethabcd", Ipv4Addr::new(10, 0, 0, 2)), None);
        assert_eq!(score_lan_ipv4("tailscale0", Ipv4Addr::new(100, 64, 0, 1)), None);
        assert_eq!(score_lan_ipv4("wg0", Ipv4Addr::new(10, 8, 0, 2)), None);
        assert_eq!(score_lan_ipv4("virbr0", Ipv4Addr::new(192, 168, 122, 1)), None);
        assert_eq!(score_lan_ipv4("eth0", Ipv4Addr::new(169, 254, 1, 2)), None);

        let s_192 = score_lan_ipv4("wlan0", Ipv4Addr::new(192, 168, 1, 10)).unwrap();
        let s_10 = score_lan_ipv4("enp3s0", Ipv4Addr::new(10, 0, 0, 5)).unwrap();
        let s_172 = score_lan_ipv4("eth0", Ipv4Addr::new(172, 16, 5, 4)).unwrap();
        assert!(s_192 > s_10 && s_10 > s_172);
    }

    #[test]
    fn test_parse_proc_statm_rss_bytes() {
        assert_eq!(
            parse_proc_statm_rss_bytes("12345 2048 1024 100 0 4000 0", 4096),
            Some(2048 * 4096)
        );
        assert_eq!(parse_proc_statm_rss_bytes("bad", 4096), None);
        assert_eq!(parse_proc_statm_rss_bytes("10 20", 0), None);
    }

    #[test]
    fn test_eval_edge_dwell_hit_single_and_dual_seam() {
        let single = [(0, 0, 1920, 1080)];
        assert!(eval_edge_dwell_hit(1919, 500, &single, "Right", false));
        assert!(!eval_edge_dwell_hit(1850, 500, &single, "Right", false));
        assert!(eval_edge_dwell_hit(0, 400, &single, "Left", false));
        assert!(eval_edge_dwell_hit(600, 1, &single, "Top", false));

        // Dual side-by-side monitors: seam at x=1920 must NOT trigger Right on monitor 0 or Left on monitor 1
        let dual = [(0, 0, 1920, 1080), (1920, 0, 3840, 1080)];
        assert!(!eval_edge_dwell_hit(1919, 500, &dual, "Right", false));
        assert!(!eval_edge_dwell_hit(1920, 500, &dual, "Left", false));
        assert!(eval_edge_dwell_hit(3839, 500, &dual, "Right", false));
        assert!(eval_edge_dwell_hit(0, 500, &dual, "Left", false));
    }

    #[test]
    fn test_eval_edge_dwell_primary_only() {
        let dual = [(0, 0, 1920, 1080), (1920, 0, 3840, 1080)];
        assert!(!eval_edge_dwell_hit(3839, 500, &dual, "Right", true));
        assert!(eval_edge_dwell_hit(0, 500, &dual, "Left", true));
    }

    #[test]
    fn test_external_drag_payload_offered_mimes() {
        let empty = ExternalDragPayload::default();
        assert!(empty.is_empty());
        assert!(empty.offered_mimes().is_empty());

        let img = ExternalDragPayload {
            text: None,
            uri_paths: vec!["/tmp/a.png".to_string()],
            image_png: Some(vec![0x89, 0x50, 0x4E, 0x47]),
        };
        assert!(!img.is_empty());
        assert_eq!(img.offered_mimes(), vec!["text/uri-list", "image/png"]);

        let txt = ExternalDragPayload {
            text: Some("hello".to_string()),
            uri_paths: vec![],
            image_png: None,
        };
        assert_eq!(
            txt.offered_mimes(),
            vec!["text/plain;charset=utf-8", "UTF8_STRING"]
        );
    }
}
