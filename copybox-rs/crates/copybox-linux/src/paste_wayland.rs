//! Optional Wayland auto-paste helper delegating to `wtype` or `ydotool` when installed.
//! Serialized through a single worker thread with per-command timeouts and automatic fallback.

#[derive(Debug, Default, Clone, Copy)]
pub struct WaylandPasteBackend;

#[cfg(target_os = "linux")]
mod wl_impl {
    use std::path::Path;
    use std::process::{Command, Stdio};
    use std::sync::{mpsc, OnceLock};
    use std::time::{Duration, Instant};

    use crate::optional_tools::{find_executable_in_path, first_available_bin};

    enum PasteJob {
        Backspaces { count: usize },
        Paste { force_plain: bool, backspaces: usize },
    }

    fn run_with_timeout(bin: &Path, args: &[&str], timeout: Duration) -> bool {
        let Ok(mut child) = Command::new(bin)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        else {
            return false;
        };
        let deadline = Instant::now() + timeout;
        loop {
            match child.try_wait() {
                Ok(Some(status)) => return status.success(),
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(12));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return false;
                }
            }
        }
    }

    fn exec_backspaces(count: usize) -> bool {
        let n = count.min(64);
        if n == 0 {
            return true;
        }
        crate::input_hooks_linux::suppress_hooks_for_ms(320 + (n as u64) * 10);
        if let Some(bin) = find_executable_in_path("wtype") {
            let mut args = Vec::with_capacity(n * 2);
            for _ in 0..n {
                args.push("-k");
                args.push("BackSpace");
            }
            if run_with_timeout(&bin, &args, Duration::from_millis(1500)) {
                return true;
            }
        }
        if let Some(bin) = find_executable_in_path("ydotool") {
            let mut args = Vec::with_capacity(1 + n * 2);
            args.push("key");
            for _ in 0..n {
                args.push("14:1");
                args.push("14:0");
            }
            return run_with_timeout(&bin, &args, Duration::from_millis(1500));
        }
        false
    }

    fn exec_paste(force_plain: bool) -> bool {
        crate::input_hooks_linux::suppress_hooks_for_ms(320);
        if let Some(bin) = find_executable_in_path("wtype") {
            let args: &[&str] = if force_plain {
                &["-M", "ctrl", "-M", "shift", "-k", "v", "-m", "shift", "-m", "ctrl"]
            } else {
                &["-M", "ctrl", "-k", "v", "-m", "ctrl"]
            };
            if run_with_timeout(&bin, args, Duration::from_millis(1500)) {
                return true;
            }
        }
        if let Some(bin) = find_executable_in_path("ydotool") {
            // Linux input-event codes: KEY_LEFTCTRL=29, KEY_LEFTSHIFT=42, KEY_V=47
            let args: &[&str] = if force_plain {
                &["key", "29:1", "42:1", "47:1", "47:0", "42:0", "29:0"]
            } else {
                &["key", "29:1", "47:1", "47:0", "29:0"]
            };
            return run_with_timeout(&bin, args, Duration::from_millis(1500));
        }
        false
    }

    fn worker_tx() -> &'static mpsc::Sender<PasteJob> {
        static TX: OnceLock<mpsc::Sender<PasteJob>> = OnceLock::new();
        TX.get_or_init(|| {
            let (tx, rx) = mpsc::channel::<PasteJob>();
            let _ = std::thread::Builder::new()
                .name("copybox-wl-paste".to_string())
                .spawn(move || {
                    while let Ok(job) = rx.recv() {
                        match job {
                            PasteJob::Backspaces { count } => {
                                let _ = exec_backspaces(count);
                            }
                            PasteJob::Paste {
                                force_plain,
                                backspaces,
                            } => {
                                std::thread::sleep(Duration::from_millis(55));
                                if backspaces > 0 {
                                    let _ = exec_backspaces(backspaces);
                                    std::thread::sleep(Duration::from_millis(10));
                                }
                                let _ = exec_paste(force_plain);
                            }
                        }
                    }
                });
            tx
        })
    }

    pub fn is_available() -> bool {
        first_available_bin(&["wtype", "ydotool"]).is_some()
    }

    pub fn send_backspaces(count: usize) -> bool {
        if count == 0 {
            return true;
        }
        if !is_available() {
            return false;
        }
        worker_tx()
            .send(PasteJob::Backspaces { count })
            .is_ok()
    }

    pub fn trigger_paste_with_backspaces(force_plain: bool, backspaces: usize) -> bool {
        if !is_available() {
            return false;
        }
        worker_tx()
            .send(PasteJob::Paste {
                force_plain,
                backspaces,
            })
            .is_ok()
    }
}

impl WaylandPasteBackend {
    pub fn new() -> Self {
        Self
    }

    #[cfg(target_os = "linux")]
    pub fn is_available(&self) -> bool {
        wl_impl::is_available()
    }

    #[cfg(not(target_os = "linux"))]
    pub fn is_available(&self) -> bool {
        false
    }

    #[cfg(target_os = "linux")]
    pub fn send_backspaces(&self, count: usize) -> bool {
        wl_impl::send_backspaces(count)
    }

    #[cfg(not(target_os = "linux"))]
    pub fn send_backspaces(&self, _count: usize) -> bool {
        false
    }

    #[cfg(target_os = "linux")]
    pub fn trigger_paste_with_backspaces(&self, force_plain: bool, backspaces: usize) -> bool {
        wl_impl::trigger_paste_with_backspaces(force_plain, backspaces)
    }

    #[cfg(not(target_os = "linux"))]
    pub fn trigger_paste_with_backspaces(&self, _force_plain: bool, _backspaces: usize) -> bool {
        false
    }

    #[cfg(target_os = "linux")]
    pub fn trigger_paste(&self, force_plain: bool) -> bool {
        wl_impl::trigger_paste_with_backspaces(force_plain, 0)
    }

    #[cfg(not(target_os = "linux"))]
    pub fn trigger_paste(&self, _force_plain: bool) -> bool {
        false
    }
}
