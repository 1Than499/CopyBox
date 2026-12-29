//! Optional Wayland auto-paste helper delegating to `wtype` or `ydotool` when installed.

#[derive(Debug, Default, Clone, Copy)]
pub struct WaylandPasteBackend;

impl WaylandPasteBackend {
    pub fn new() -> Self {
        Self
    }

    #[cfg(target_os = "linux")]
    pub fn is_available(&self) -> bool {
        crate::optional_tools::first_available_bin(&["wtype", "ydotool"]).is_some()
    }

    #[cfg(not(target_os = "linux"))]
    pub fn is_available(&self) -> bool {
        false
    }

    #[cfg(target_os = "linux")]
    pub fn send_backspaces(&self, count: usize) -> bool {
        use std::process::{Command, Stdio};

        let n = count.min(64);
        if n == 0 {
            return true;
        }
        let Some((tool, bin)) = crate::optional_tools::first_available_bin(&["wtype", "ydotool"])
        else {
            return false;
        };
        crate::input_hooks_linux::suppress_hooks_for_ms(300 + (n as u64) * 10);
        let mut cmd = Command::new(bin);
        if tool == "wtype" {
            for _ in 0..n {
                cmd.args(["-k", "BackSpace"]);
            }
        } else {
            cmd.arg("key");
            for _ in 0..n {
                cmd.args(["14:1", "14:0"]);
            }
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    #[cfg(not(target_os = "linux"))]
    pub fn send_backspaces(&self, _count: usize) -> bool {
        false
    }

    #[cfg(target_os = "linux")]
    pub fn trigger_paste(&self, force_plain: bool) -> bool {
        use std::process::{Command, Stdio};
        use std::time::Duration;

        let Some((tool, bin)) = crate::optional_tools::first_available_bin(&["wtype", "ydotool"])
        else {
            return false;
        };

        crate::input_hooks_linux::suppress_hooks_for_ms(300);

        // Spawn briefly after hiding so the compositor returns keyboard focus to the target app.
        let _ = std::thread::Builder::new()
            .name("copybox-wl-paste".to_string())
            .spawn(move || {
                std::thread::sleep(Duration::from_millis(55));
                let mut cmd = Command::new(bin);
                if tool == "wtype" {
                    if force_plain {
                        cmd.args(["-M", "ctrl", "-M", "shift", "-k", "v", "-m", "shift", "-m", "ctrl"]);
                    } else {
                        cmd.args(["-M", "ctrl", "-k", "v", "-m", "ctrl"]);
                    }
                } else if force_plain {
                    // Linux input-event codes: KEY_LEFTCTRL=29, KEY_LEFTSHIFT=42, KEY_V=47
                    cmd.args(["key", "29:1", "42:1", "47:1", "47:0", "42:0", "29:0"]);
                } else {
                    cmd.args(["key", "29:1", "47:1", "47:0", "29:0"]);
                }
                let _ = cmd
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            });
        true
    }

    #[cfg(not(target_os = "linux"))]
    pub fn trigger_paste(&self, _force_plain: bool) -> bool {
        false
    }
}
