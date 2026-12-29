//! Linux Quick Actions backend (MPRIS media, PipeWire/Pulse/ALSA volume, backlight brightness,
//! screenshot tools, system settings, and GNOME/KDE theme toggle) using optional subprocess tools.

pub fn parse_wpctl_volume(stdout: &str) -> Option<(f32, bool)> {
    let line = stdout.lines().find(|l| l.contains("Volume:"))?;
    let muted = line.contains("[MUTED]");
    let after = line.split_once("Volume:")?.1.trim();
    let num_str = after.split_whitespace().next()?;
    let val = num_str.parse::<f32>().ok()?;
    if !val.is_finite() {
        return None;
    }
    Some((val.clamp(0.0, 1.5), muted))
}

pub fn parse_pactl_volume_percent(stdout: &str) -> Option<f32> {
    for tok in stdout.split_whitespace() {
        if let Some(pct_s) = tok.strip_suffix('%') {
            if let Ok(pct) = pct_s.parse::<f32>() {
                if pct.is_finite() {
                    return Some((pct / 100.0).clamp(0.0, 1.5));
                }
            }
        }
    }
    None
}

pub fn parse_playerctl_metadata(
    status: &str,
    meta_line: &str,
) -> (bool, bool, String, String, String) {
    let st = status.trim().to_ascii_lowercase();
    let is_playing = st == "playing";
    let has_media = is_playing || st == "paused";
    if !has_media {
        return (false, false, String::new(), String::new(), String::new());
    }
    let mut parts = meta_line.trim().splitn(3, '\t');
    let title = parts.next().unwrap_or("").trim().to_string();
    let artist = parts.next().unwrap_or("").trim().to_string();
    let player = parts.next().unwrap_or("").trim().to_string();
    (has_media, is_playing, title, artist, player)
}

pub fn parse_sysfs_brightness_ratio(cur: &str, max: &str) -> Option<f32> {
    let c = cur.trim().parse::<f64>().ok()?;
    let m = max.trim().parse::<f64>().ok()?;
    if !c.is_finite() || !m.is_finite() || m <= 0.0 {
        return None;
    }
    Some(((c / m) as f32).clamp(0.0, 1.0))
}

#[cfg(target_os = "linux")]
mod linux_qa {
    use std::process::{Command, Stdio};

    use copybox_platform::media::{MediaAction, MediaInfo};

    use crate::optional_tools::{find_executable_in_path, first_available_bin};
    use crate::sys_ctrl::is_system_light_theme;

    use super::{
        parse_pactl_volume_percent, parse_playerctl_metadata, parse_sysfs_brightness_ratio,
        parse_wpctl_volume,
    };

    fn reap_child(child: std::process::Child) {
        use std::sync::{mpsc, OnceLock};
        static TX: OnceLock<mpsc::Sender<std::process::Child>> = OnceLock::new();
        let tx = TX.get_or_init(|| {
            let (tx, rx) = mpsc::channel::<std::process::Child>();
            let _ = std::thread::Builder::new()
                .name("copybox-child-reaper".to_string())
                .spawn(move || {
                    while let Ok(mut c) = rx.recv() {
                        let _ = c.wait();
                    }
                });
            tx
        });
        let _ = tx.send(child);
    }

    fn run_capture(bin: &std::path::Path, args: &[&str]) -> Option<String> {
        use std::io::Read;
        use std::time::{Duration, Instant};
        let mut child = Command::new(bin)
            .args(args)
            .env("LC_ALL", "C")
            .env("LANG", "C")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let deadline = Instant::now() + Duration::from_millis(1500);
        let status = loop {
            match child.try_wait() {
                Ok(Some(st)) => break st,
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(15));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
            }
        };
        if !status.success() {
            return None;
        }
        let mut buf = Vec::new();
        if let Some(mut stdout) = child.stdout.take() {
            let _ = stdout.read_to_end(&mut buf);
        }
        Some(String::from_utf8_lossy(&buf).into_owned())
    }

    fn run_status_timeout(bin: &std::path::Path, args: &[&str]) -> bool {
        use std::time::{Duration, Instant};
        let Ok(mut child) = Command::new(bin)
            .args(args)
            .env("LC_ALL", "C")
            .env("LANG", "C")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        else {
            return false;
        };
        let deadline = Instant::now() + Duration::from_millis(1500);
        loop {
            match child.try_wait() {
                Ok(Some(st)) => return st.success(),
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(15));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return false;
                }
            }
        }
    }

    fn spawn_detached(bin: &std::path::Path, args: &[&str]) -> bool {
        match Command::new(bin)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(child) => {
                reap_child(child);
                true
            }
            Err(_) => false,
        }
    }

    pub fn query_media_info() -> MediaInfo {
        let Some(bin) = find_executable_in_path("playerctl") else {
            return MediaInfo::default();
        };
        let status = run_capture(&bin, &["status"]).unwrap_or_default();
        let meta = run_capture(&bin, &["metadata", "--format", "{{title}}\t{{artist}}\t{{playerName}}"])
            .unwrap_or_default();
        let (has_media, is_playing, title, artist, source_app_id) =
            parse_playerctl_metadata(&status, &meta);
        MediaInfo {
            has_media,
            title,
            artist,
            is_playing,
            source_app_id,
        }
    }

    pub fn control_media(action: MediaAction) -> bool {
        if let Some(bin) = find_executable_in_path("playerctl") {
            let sub = match action {
                MediaAction::TogglePlayPause => "play-pause",
                MediaAction::Next => "next",
                MediaAction::Previous => "previous",
            };
            return Command::new(bin)
                .arg(sub)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
        }
        false
    }

    pub fn get_volume_and_mute() -> (f32, bool) {
        if let Some(bin) = find_executable_in_path("wpctl") {
            if let Some(out) = run_capture(&bin, &["get-volume", "@DEFAULT_AUDIO_SINK@"]) {
                if let Some(res) = parse_wpctl_volume(&out) {
                    return (res.0.clamp(0.0, 1.0), res.1);
                }
            }
        }
        if let Some(bin) = find_executable_in_path("pactl") {
            if let Some(v_out) = run_capture(&bin, &["get-sink-volume", "@DEFAULT_SINK@"]) {
                let vol = parse_pactl_volume_percent(&v_out).unwrap_or(0.5);
                let muted = run_capture(&bin, &["get-sink-mute", "@DEFAULT_SINK@"])
                    .is_some_and(|s| s.to_ascii_lowercase().contains("yes"));
                return (vol.clamp(0.0, 1.0), muted);
            }
        }
        if let Some(bin) = find_executable_in_path("amixer") {
            if let Some(out) = run_capture(&bin, &["get", "Master"]) {
                let vol = parse_pactl_volume_percent(&out).unwrap_or(0.5);
                let muted = out.contains("[off]");
                return (vol.clamp(0.0, 1.0), muted);
            }
        }
        (0.5, false)
    }

    pub fn set_master_volume(level: f32) -> bool {
        let clamped = level.clamp(0.0, 1.0);
        let pct = (clamped * 100.0).round() as i32;
        if let Some(bin) = find_executable_in_path("wpctl") {
            let val = format!("{clamped:.2}");
            if run_status_timeout(&bin, &["set-volume", "@DEFAULT_AUDIO_SINK@", &val]) {
                return true;
            }
        }
        if let Some(bin) = find_executable_in_path("pactl") {
            let val = format!("{pct}%");
            if run_status_timeout(&bin, &["set-sink-volume", "@DEFAULT_SINK@", &val]) {
                return true;
            }
        }
        if let Some(bin) = find_executable_in_path("amixer") {
            let val = format!("{pct}%");
            if run_status_timeout(&bin, &["sset", "Master", &val]) {
                return true;
            }
        }
        false
    }

    pub fn toggle_volume_mute() -> Option<bool> {
        if let Some(bin) = find_executable_in_path("wpctl") {
            if run_status_timeout(&bin, &["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"]) {
                return Some(get_volume_and_mute().1);
            }
        }
        if let Some(bin) = find_executable_in_path("pactl") {
            if run_status_timeout(&bin, &["set-sink-mute", "@DEFAULT_SINK@", "toggle"]) {
                return Some(get_volume_and_mute().1);
            }
        }
        if let Some(bin) = find_executable_in_path("amixer") {
            if run_status_timeout(&bin, &["sset", "Master", "toggle"]) {
                return Some(get_volume_and_mute().1);
            }
        }
        None
    }

    pub fn toggle_mic_mute() -> Option<bool> {
        if let Some(bin) = find_executable_in_path("wpctl") {
            if run_status_timeout(&bin, &["set-mute", "@DEFAULT_AUDIO_SOURCE@", "toggle"]) {
                let muted = run_capture(&bin, &["get-volume", "@DEFAULT_AUDIO_SOURCE@"])
                    .is_some_and(|s| s.contains("[MUTED]"));
                return Some(muted);
            }
        }
        if let Some(bin) = find_executable_in_path("pactl") {
            if run_status_timeout(&bin, &["set-source-mute", "@DEFAULT_SOURCE@", "toggle"]) {
                let muted = run_capture(&bin, &["get-source-mute", "@DEFAULT_SOURCE@"])
                    .is_some_and(|s| s.to_ascii_lowercase().contains("yes"));
                return Some(muted);
            }
        }
        None
    }

    pub fn get_brightness() -> Option<f32> {
        if let Ok(entries) = std::fs::read_dir("/sys/class/backlight") {
            for ent in entries.flatten() {
                let p = ent.path();
                let cur = std::fs::read_to_string(p.join("brightness")).ok();
                let max = std::fs::read_to_string(p.join("max_brightness")).ok();
                if let (Some(c), Some(m)) = (cur, max) {
                    if let Some(r) = parse_sysfs_brightness_ratio(&c, &m) {
                        return Some(r);
                    }
                }
            }
        }
        if let Some(bin) = find_executable_in_path("brightnessctl") {
            if let Some(out) = run_capture(&bin, &["-m"]) {
                // format: device,class,value,percent%,max
                if let Some(pct_tok) = out.split(',').nth(3) {
                    if let Some(num) = pct_tok.trim().strip_suffix('%') {
                        if let Ok(pct) = num.parse::<f32>() {
                            return Some((pct / 100.0).clamp(0.0, 1.0));
                        }
                    }
                }
            }
        }
        None
    }

    pub fn set_brightness(level: f32) -> bool {
        let pct = (level.clamp(0.05, 1.0) * 100.0).round() as i32;
        if let Some(bin) = find_executable_in_path("brightnessctl") {
            let val = format!("{pct}%");
            return run_status_timeout(&bin, &["set", &val]);
        }
        false
    }

    pub fn trigger_screenshot() -> bool {
        if let Some((name, bin)) = first_available_bin(&[
            "flameshot",
            "spectacle",
            "gnome-screenshot",
            "xfce4-screenshooter",
        ]) {
            let args: &[&str] = match name {
                "flameshot" => &["gui"],
                "spectacle" => &["-r"],
                "gnome-screenshot" => &["-a"],
                "xfce4-screenshooter" => &["-r"],
                _ => &[],
            };
            return spawn_detached(&bin, args);
        }
        if let (Some(grim), Some(slurp), Some(wl_copy)) = (
            find_executable_in_path("grim"),
            find_executable_in_path("slurp"),
            find_executable_in_path("wl-copy"),
        ) {
            // Run slurp first and abort cleanly if cancelled (Esc) so clipboard is NEVER wiped!
            let _ = std::thread::Builder::new()
                .name("copybox-wl-screenshot".to_string())
                .spawn(move || {
                    let Ok(sel) = Command::new(slurp)
                        .stdin(Stdio::null())
                        .stderr(Stdio::null())
                        .output()
                    else {
                        return;
                    };
                    if !sel.status.success() {
                        return;
                    }
                    let geom = String::from_utf8_lossy(&sel.stdout).trim().to_string();
                    if geom.is_empty() {
                        return;
                    }
                    let Ok(img) = Command::new(grim)
                        .args(["-g", &geom, "-"])
                        .stdin(Stdio::null())
                        .stderr(Stdio::null())
                        .output()
                    else {
                        return;
                    };
                    if !img.status.success() || img.stdout.is_empty() {
                        return;
                    }
                    if let Ok(mut copy_child) = Command::new(wl_copy)
                        .args(["-t", "image/png"])
                        .stdin(Stdio::piped())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn()
                    {
                        if let Some(mut stdin) = copy_child.stdin.take() {
                            use std::io::Write;
                            let _ = stdin.write_all(&img.stdout);
                        }
                        reap_child(copy_child);
                    }
                });
            return true;
        }
        false
    }

    pub fn open_wifi_settings() -> bool {
        if let Some(bin) = find_executable_in_path("gnome-control-center") {
            return spawn_detached(&bin, &["wifi"]);
        }
        if let Some((_, bin)) = first_available_bin(&["kcmshell6", "kcmshell5"]) {
            return spawn_detached(&bin, &["kcm_networkmanagement"]);
        }
        if let Some(bin) = find_executable_in_path("nm-connection-editor") {
            return spawn_detached(&bin, &[]);
        }
        false
    }

    pub fn open_bluetooth_settings() -> bool {
        if let Some(bin) = find_executable_in_path("gnome-control-center") {
            return spawn_detached(&bin, &["bluetooth"]);
        }
        if let Some((_, bin)) = first_available_bin(&["kcmshell6", "kcmshell5"]) {
            return spawn_detached(&bin, &["kcm_bluetooth"]);
        }
        if let Some(bin) = find_executable_in_path("blueman-manager") {
            return spawn_detached(&bin, &[]);
        }
        false
    }

    pub fn open_system_settings() -> bool {
        if let Some((_, bin)) = first_available_bin(&[
            "gnome-control-center",
            "systemsettings",
            "xfce4-settings-manager",
        ]) {
            return spawn_detached(&bin, &[]);
        }
        false
    }

    pub fn toggle_system_theme() -> Option<bool> {
        let cur_light = is_system_light_theme();
        let to_dark = cur_light;
        let desktop = std::env::var("XDG_CURRENT_DESKTOP")
            .unwrap_or_default()
            .to_ascii_lowercase();
        let try_kde = || -> Option<bool> {
            let bin = find_executable_in_path("plasma-apply-colorscheme")?;
            let scheme = if to_dark { "BreezeDark" } else { "BreezeLight" };
            run_status_timeout(&bin, &[scheme]).then_some(to_dark)
        };
        let try_gnome = || -> Option<bool> {
            let bin = find_executable_in_path("gsettings")?;
            let val = if to_dark { "prefer-dark" } else { "default" };
            run_status_timeout(&bin, &["set", "org.gnome.desktop.interface", "color-scheme", val])
                .then_some(to_dark)
        };
        if desktop.contains("kde") || desktop.contains("plasma") {
            try_kde().or_else(try_gnome)
        } else {
            try_gnome().or_else(try_kde)
        }
    }
}

#[cfg(target_os = "linux")]
pub use linux_qa::{
    control_media, get_brightness, get_volume_and_mute, open_bluetooth_settings,
    open_system_settings, open_wifi_settings, query_media_info, set_brightness,
    set_master_volume, toggle_mic_mute, toggle_system_theme, toggle_volume_mute,
    trigger_screenshot,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_wpctl_volume_handles_normal_and_muted() {
        assert_eq!(parse_wpctl_volume("Volume: 0.65\n"), Some((0.65, false)));
        assert_eq!(
            parse_wpctl_volume("Volume: 0.42 [MUTED]\n"),
            Some((0.42, true))
        );
        assert_eq!(parse_wpctl_volume("invalid"), None);
    }

    #[test]
    fn parse_pactl_volume_percent_extracts_ratio() {
        let out = "Volume: front-left: 42598 /  65% / -11.24 dB,   front-right: 42598 /  65% / -11.24 dB\n";
        let v = parse_pactl_volume_percent(out).unwrap();
        assert!((v - 0.65).abs() < 0.001);
        assert_eq!(parse_pactl_volume_percent("no percent"), None);
    }

    #[test]
    fn parse_playerctl_metadata_handles_playing_paused_and_stopped() {
        let (has, playing, title, artist, app) =
            parse_playerctl_metadata("Playing\n", "Midnight\tArtist\tspotify\n");
        assert!(has && playing);
        assert_eq!(title, "Midnight");
        assert_eq!(artist, "Artist");
        assert_eq!(app, "spotify");

        let (has2, playing2, ..) = parse_playerctl_metadata("Stopped\n", "");
        assert!(!has2 && !playing2);
    }

    #[test]
    fn parse_sysfs_brightness_ratio_clamps_safely() {
        let r = parse_sysfs_brightness_ratio("512\n", "1024\n").unwrap();
        assert!((r - 0.5).abs() < 0.001);
        assert_eq!(parse_sysfs_brightness_ratio("10", "0"), None);
    }
}
