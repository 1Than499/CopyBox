//! Optional Linux helper component detection and distro-specific install command guidance.

pub fn parse_os_release_distro(content: &str) -> (String, String) {
    let mut id = String::new();
    let mut id_like = String::new();
    let mut pretty = String::new();

    for raw in content.lines() {
        let line = raw.trim();
        if let Some(v) = line.strip_prefix("ID=") {
            id = v.trim_matches('"').trim_matches('\'').to_ascii_lowercase();
        } else if let Some(v) = line.strip_prefix("ID_LIKE=") {
            id_like = v.trim_matches('"').trim_matches('\'').to_ascii_lowercase();
        } else if let Some(v) = line.strip_prefix("PRETTY_NAME=") {
            pretty = v.trim_matches('"').trim_matches('\'').to_string();
        }
    }

    let combined = format!("{id} {id_like}");
    let family = if combined.contains("debian")
        || combined.contains("ubuntu")
        || combined.contains("linuxmint")
        || combined.contains("pop")
        || combined.contains("deepin")
        || combined.contains("uos")
        || combined.contains("kali")
    {
        "debian"
    } else if combined.contains("arch")
        || combined.contains("manjaro")
        || combined.contains("endeavouros")
        || combined.contains("cachyos")
        || combined.contains("garuda")
    {
        "arch"
    } else if combined.contains("fedora")
        || combined.contains("rhel")
        || combined.contains("centos")
        || combined.contains("rocky")
        || combined.contains("alma")
    {
        "fedora"
    } else {
        "other"
    };

    let name = if !pretty.is_empty() {
        pretty
    } else if !id.is_empty() {
        id
    } else {
        "Linux".to_string()
    };
    (family.to_string(), name)
}

pub fn parse_tesseract_langs(stdout: &str) -> (bool, bool) {
    let mut has_chi_sim = false;
    let mut has_eng = false;
    for line in stdout.lines() {
        let t = line.trim();
        if t == "chi_sim" {
            has_chi_sim = true;
        } else if t == "eng" {
            has_eng = true;
        }
    }
    (has_chi_sim, has_eng)
}

pub fn recommended_cmd_for_family<'a>(
    family: &str,
    debian: &'a str,
    arch: &'a str,
    fedora: &'a str,
) -> &'a str {
    match family {
        "arch" => arch,
        "fedora" => fedora,
        _ => debian,
    }
}

#[cfg(target_os = "linux")]
mod linux_probe {
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};

    use copybox_platform::capabilities::DisplayServerKind;
    use copybox_platform::optional_tools::{LinuxEnvDiagnostics, OptionalToolInfo};

    use crate::sys_ctrl::detect_platform_capabilities;

    use super::{parse_os_release_distro, parse_tesseract_langs};

    pub fn find_executable_in_path(name: &str) -> Option<PathBuf> {
        let path_var = std::env::var_os("PATH")?;
        for dir in std::env::split_paths(&path_var) {
            let cand = dir.join(name);
            if let Ok(meta) = std::fs::metadata(&cand) {
                if meta.is_file() && (meta.permissions().mode() & 0o111 != 0) {
                    return Some(cand);
                }
            }
        }
        None
    }

    pub fn first_available_bin(names: &[&'static str]) -> Option<(&'static str, PathBuf)> {
        for &n in names {
            if let Some(p) = find_executable_in_path(n) {
                return Some((n, p));
            }
        }
        None
    }

    pub fn probe_linux_env_diagnostics() -> LinuxEnvDiagnostics {
        let os_release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
        let (distro_family, distro_name) = parse_os_release_distro(&os_release);
        let caps = detect_platform_capabilities();
        let display_label = match caps.display_server {
            DisplayServerKind::X11 => "X11".to_string(),
            DisplayServerKind::WaylandLayerShell => "Wayland (layer-shell)".to_string(),
            DisplayServerKind::WaylandBasic => "Wayland".to_string(),
            DisplayServerKind::Windows => "Windows".to_string(),
        };

        let mut tools = Vec::with_capacity(6);

        // 1. File / folder dialog (zenity / kdialog)
        let dlg = first_available_bin(&["zenity", "kdialog"]);
        tools.push(OptionalToolInfo {
            id: "file_dialog",
            title_zh: "文件与目录选择弹窗",
            title_en: "File & Folder Dialogs",
            purpose_zh: "用于导入/导出配置、全量数据 ZIP 备份、自定义壁纸与切换数据目录",
            purpose_en: "Used for backup export/import, full-data ZIP, wallpaper & storage folder pickers",
            installed: dlg.is_some(),
            partial_note_zh: String::new(),
            partial_note_en: String::new(),
            detected_bin: dlg.map(|(n, _)| n.to_string()).unwrap_or_default(),
            install_cmd_debian: "sudo apt install zenity",
            install_cmd_arch: "sudo pacman -S zenity",
            install_cmd_fedora: "sudo dnf install zenity",
        });

        // 2. Audio player (pw-play / paplay / aplay)
        let audio = first_available_bin(&["pw-play", "paplay", "aplay"]);
        tools.push(OptionalToolInfo {
            id: "audio_player",
            title_zh: "复制与交互提示音",
            title_en: "Audio Feedback Player",
            purpose_zh: "用于播放复制成功提示音、粘贴提示音与轻巧操作音效",
            purpose_en: "Plays copy-captured chime, paste cue, and subtle interaction sounds",
            installed: audio.is_some(),
            partial_note_zh: String::new(),
            partial_note_en: String::new(),
            detected_bin: audio.map(|(n, _)| n.to_string()).unwrap_or_default(),
            install_cmd_debian: "sudo apt install pipewire-audio-client-libraries pulseaudio-utils",
            install_cmd_arch: "sudo pacman -S pipewire-audio",
            install_cmd_fedora: "sudo dnf install pipewire-utils",
        });

        // 3. Offline OCR (tesseract)
        let tess = first_available_bin(&["tesseract"]);
        let (tess_installed, tess_bin, tess_note_zh, tess_note_en) = if let Some((n, _)) = tess {
            let langs_out = Command::new("tesseract")
                .arg("--list-langs")
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
                .ok()
                .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
                .unwrap_or_default();
            let (has_chi, has_eng) = parse_tesseract_langs(&langs_out);
            let (nz, ne) = if has_chi {
                (String::new(), String::new())
            } else if has_eng {
                (
                    "仅检测到英文，建议补装中文语言包".to_string(),
                    "English only; install chi_sim for Chinese OCR".to_string(),
                )
            } else {
                (
                    "未检测到常用语言包，建议安装中文语言包".to_string(),
                    "Language packs missing; install chi_sim/eng".to_string(),
                )
            };
            (true, n.to_string(), nz, ne)
        } else {
            (false, String::new(), String::new(), String::new())
        };
        tools.push(OptionalToolInfo {
            id: "ocr_tesseract",
            title_zh: "离线图片 OCR 识字搜索",
            title_en: "Offline Image OCR",
            purpose_zh: "离线识别截图与图片中的文字并支持搜索命中（零联网上传）",
            purpose_en: "Extracts text from copied images offline for instant search",
            installed: tess_installed,
            partial_note_zh: tess_note_zh,
            partial_note_en: tess_note_en,
            detected_bin: tess_bin,
            install_cmd_debian: "sudo apt install tesseract-ocr tesseract-ocr-chi-sim",
            install_cmd_arch: "sudo pacman -S tesseract tesseract-data-chi_sim tesseract-data-eng",
            install_cmd_fedora: "sudo dnf install tesseract tesseract-langpack-chi_sim",
        });

        // 4. Wayland auto-paste (wtype / ydotool)
        let is_x11 = caps.display_server == DisplayServerKind::X11;
        let wl_paste = if is_x11 {
            None
        } else {
            first_available_bin(&["wtype", "ydotool"])
        };
        tools.push(OptionalToolInfo {
            id: "wayland_paste",
            title_zh: "Wayland 自动模拟粘贴",
            title_en: "Wayland Auto-Paste",
            purpose_zh: if is_x11 {
                "当前为 X11 会话，已原生支持自动粘贴"
            } else {
                "Wayland 下未安装时仅复制到剪贴板，安装后可一键自动粘贴"
            },
            purpose_en: if is_x11 {
                "Native auto-paste active on X11 session"
            } else {
                "Optional helper to auto-send Ctrl+V on Wayland (otherwise copies only)"
            },
            installed: is_x11 || wl_paste.is_some(),
            partial_note_zh: String::new(),
            partial_note_en: String::new(),
            detected_bin: if is_x11 {
                "X11 原生".to_string()
            } else {
                wl_paste.map(|(n, _)| n.to_string()).unwrap_or_default()
            },
            install_cmd_debian: "sudo apt install wtype",
            install_cmd_arch: "sudo pacman -S wtype",
            install_cmd_fedora: "sudo dnf install wtype",
        });

        // 5. curl (WebDAV sync & GitHub online updater)
        let curl = first_available_bin(&["curl"]);
        tools.push(OptionalToolInfo {
            id: "curl_updater",
            title_zh: "WebDAV 同步与在线更新 (curl)",
            title_en: "WebDAV Sync & Updater (curl)",
            purpose_zh: "用于 WebDAV 加密云同步、检查 GitHub 新版本及便携版原地更新（凭据通过 stdin 传递，不出现在命令行）",
            purpose_en: "Enables encrypted WebDAV sync, GitHub release checks, and portable in-place updates (credentials passed via stdin)",
            installed: curl.is_some(),
            partial_note_zh: String::new(),
            partial_note_en: String::new(),
            detected_bin: curl.map(|(n, _)| n.to_string()).unwrap_or_default(),
            install_cmd_debian: "sudo apt install curl",
            install_cmd_arch: "sudo pacman -S curl",
            install_cmd_fedora: "sudo dnf install curl",
        });

        // 6. xdg-open
        let xdg = first_available_bin(&["xdg-open"]);
        tools.push(OptionalToolInfo {
            id: "xdg_open",
            title_zh: "打开链接与定位文件",
            title_en: "Open URLs & Reveal Files",
            purpose_zh: "调用系统浏览器打开链接、在文件管理器中显示本地文件",
            purpose_en: "Opens links in browser and reveals local files in file manager",
            installed: xdg.is_some(),
            partial_note_zh: String::new(),
            partial_note_en: String::new(),
            detected_bin: xdg.map(|(n, _)| n.to_string()).unwrap_or_default(),
            install_cmd_debian: "sudo apt install xdg-utils",
            install_cmd_arch: "sudo pacman -S xdg-utils",
            install_cmd_fedora: "sudo dnf install xdg-utils",
        });

        // 7. Quick Actions: Media control (playerctl)
        let media = first_available_bin(&["playerctl"]);
        tools.push(OptionalToolInfo {
            id: "media_control",
            title_zh: "快捷面板 · 媒体控制",
            title_en: "Quick Actions · Media Control",
            purpose_zh: "读取 MPRIS 当前曲目并控制播放 / 暂停 / 切歌",
            purpose_en: "Displays MPRIS track info and controls play/pause/next/prev",
            installed: media.is_some(),
            partial_note_zh: String::new(),
            partial_note_en: String::new(),
            detected_bin: media.map(|(n, _)| n.to_string()).unwrap_or_default(),
            install_cmd_debian: "sudo apt install playerctl",
            install_cmd_arch: "sudo pacman -S playerctl",
            install_cmd_fedora: "sudo dnf install playerctl",
        });

        // 8. Quick Actions: Volume control (wpctl / pactl / amixer)
        let vol = first_available_bin(&["wpctl", "pactl", "amixer"]);
        tools.push(OptionalToolInfo {
            id: "volume_control",
            title_zh: "快捷面板 · 音量与麦克风",
            title_en: "Quick Actions · Volume & Mic",
            purpose_zh: "调整系统主音量、扬声器静音与麦克风静音",
            purpose_en: "Controls master volume, output mute, and microphone mute",
            installed: vol.is_some(),
            partial_note_zh: String::new(),
            partial_note_en: String::new(),
            detected_bin: vol.map(|(n, _)| n.to_string()).unwrap_or_default(),
            install_cmd_debian: "sudo apt install wireplumber pulseaudio-utils",
            install_cmd_arch: "sudo pacman -S wireplumber",
            install_cmd_fedora: "sudo dnf install wireplumber",
        });

        // 9. Quick Actions: Brightness control (brightnessctl)
        let bri = first_available_bin(&["brightnessctl"]);
        tools.push(OptionalToolInfo {
            id: "brightness_control",
            title_zh: "快捷面板 · 屏幕亮度调节",
            title_en: "Quick Actions · Brightness",
            purpose_zh: "通过滑块调节笔记本或外接背光亮度",
            purpose_en: "Adjusts display backlight brightness from Quick Actions",
            installed: bri.is_some(),
            partial_note_zh: String::new(),
            partial_note_en: String::new(),
            detected_bin: bri.map(|(n, _)| n.to_string()).unwrap_or_default(),
            install_cmd_debian: "sudo apt install brightnessctl",
            install_cmd_arch: "sudo pacman -S brightnessctl",
            install_cmd_fedora: "sudo dnf install brightnessctl",
        });

        // 10. Quick Actions: Screenshot tool
        let shot = first_available_bin(&[
            "flameshot",
            "spectacle",
            "gnome-screenshot",
            "xfce4-screenshooter",
            "grim",
        ]);
        tools.push(OptionalToolInfo {
            id: "screenshot_tool",
            title_zh: "快捷面板 · 一键区域截屏",
            title_en: "Quick Actions · Screenshot",
            purpose_zh: "从快捷操作面板发起区域截图并写入剪贴板",
            purpose_en: "Launches region screenshot tool from Quick Actions",
            installed: shot.is_some(),
            partial_note_zh: String::new(),
            partial_note_en: String::new(),
            detected_bin: shot.map(|(n, _)| n.to_string()).unwrap_or_default(),
            install_cmd_debian: "sudo apt install gnome-screenshot",
            install_cmd_arch: "sudo pacman -S grim slurp",
            install_cmd_fedora: "sudo dnf install gnome-screenshot",
        });

        // 11. Global input hooks (X11 XInput2 native / Wayland optional evdev input group)
        let evdev_ok = !is_x11 && crate::input_hooks_linux::probe_evdev_readable();
        tools.push(OptionalToolInfo {
            id: "input_hooks",
            title_zh: "全局输入钩子（双击/鼠标/短语展开）",
            title_en: "Global Input Hooks (Double-Tap / Mouse / Expander)",
            purpose_zh: if is_x11 {
                "当前 X11 会话已原生支持 XInput2 被动监听，无需额外权限"
            } else {
                "可选：加入 input 组在 Wayland 启用双击快唤、鼠标长按与 ;; 展开（纯内存匹配，重登生效，可随时 gpasswd -d 撤销）"
            },
            purpose_en: if is_x11 {
                "Native X11 XInput2 passive hook active; no extra permissions needed"
            } else {
                "Optional: join input group for Wayland double-tap, mouse hold & ;; expander (in-memory only; relogin required)"
            },
            installed: is_x11 || evdev_ok,
            partial_note_zh: String::new(),
            partial_note_en: String::new(),
            detected_bin: if is_x11 {
                "X11 XInput2 原生".to_string()
            } else if evdev_ok {
                "evdev 只读".to_string()
            } else {
                String::new()
            },
            install_cmd_debian: "sudo usermod -aG input $USER",
            install_cmd_arch: "sudo usermod -aG input $USER",
            install_cmd_fedora: "sudo usermod -aG input $USER",
        });

        LinuxEnvDiagnostics {
            distro_family,
            distro_name,
            display_label,
            tools,
        }
    }
}

#[cfg(target_os = "linux")]
pub use linux_probe::{find_executable_in_path, first_available_bin, probe_linux_env_diagnostics};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_os_release_identifies_major_families() {
        let ubuntu = "NAME=\"Ubuntu\"\nID=ubuntu\nID_LIKE=debian\nPRETTY_NAME=\"Ubuntu 22.04.4 LTS\"\n";
        let (fam, name) = parse_os_release_distro(ubuntu);
        assert_eq!(fam, "debian");
        assert_eq!(name, "Ubuntu 22.04.4 LTS");

        let arch = "ID=manjaro\nID_LIKE=arch\nPRETTY_NAME=\"Manjaro Linux\"\n";
        assert_eq!(parse_os_release_distro(arch).0, "arch");

        let fedora = "ID=fedora\nPRETTY_NAME=\"Fedora Linux 40\"\n";
        assert_eq!(parse_os_release_distro(fedora).0, "fedora");

        let other = "ID=nixos\n";
        let (fam2, name2) = parse_os_release_distro(other);
        assert_eq!(fam2, "other");
        assert_eq!(name2, "nixos");
    }

    #[test]
    fn parse_tesseract_langs_detects_chi_sim_and_eng() {
        let out = "List of available languages (3):\nchi_sim\neng\nosd\n";
        assert_eq!(parse_tesseract_langs(out), (true, true));
        assert_eq!(parse_tesseract_langs("eng\nosd\n"), (false, true));
        assert_eq!(parse_tesseract_langs(""), (false, false));
    }

    #[test]
    fn recommended_cmd_selects_distro_package_manager() {
        assert_eq!(
            recommended_cmd_for_family("arch", "apt", "pacman", "dnf"),
            "pacman"
        );
        assert_eq!(
            recommended_cmd_for_family("fedora", "apt", "pacman", "dnf"),
            "dnf"
        );
        assert_eq!(
            recommended_cmd_for_family("debian", "apt", "pacman", "dnf"),
            "apt"
        );
        assert_eq!(
            recommended_cmd_for_family("other", "apt", "pacman", "dnf"),
            "apt"
        );
    }
}
