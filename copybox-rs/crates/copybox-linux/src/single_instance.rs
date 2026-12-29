use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IpcCommand {
    Toggle,
    Show,
    Hide,
    Quit,
}

impl IpcCommand {
    pub const fn as_wire(self) -> &'static [u8] {
        match self {
            Self::Toggle => b"TOGGLE\n",
            Self::Show => b"SHOW\n",
            Self::Hide => b"HIDE\n",
            Self::Quit => b"QUIT\n",
        }
    }

    pub fn from_wire(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "TOGGLE" => Some(Self::Toggle),
            "SHOW" => Some(Self::Show),
            "HIDE" => Some(Self::Hide),
            "QUIT" => Some(Self::Quit),
            _ => None,
        }
    }
}

pub fn default_socket_path() -> PathBuf {
    if let Ok(runtime_dir) = std::env::var("XDG_RUNTIME_DIR") {
        let trimmed = runtime_dir.trim();
        if !trimmed.is_empty() {
            let p = Path::new(trimmed);
            if p.is_absolute() && p.exists() {
                return p.join("copybox.sock");
            }
        }
    }
    let euid = unsafe { libc::geteuid() };
    PathBuf::from(format!("/tmp/copybox-{euid}.sock"))
}

pub struct ExistingInstance {
    sock_path: PathBuf,
}

impl ExistingInstance {
    pub fn send_command(&self, cmd: IpcCommand) -> bool {
        let Ok(mut stream) = UnixStream::connect(&self.sock_path) else {
            return false;
        };
        let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
        stream.write_all(cmd.as_wire()).is_ok()
    }
}

pub struct SingleInstanceGuard {
    sock_path: PathBuf,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl SingleInstanceGuard {
    pub fn try_acquire() -> Result<(Self, mpsc::Receiver<IpcCommand>), ExistingInstance> {
        Self::try_acquire_at(default_socket_path())
    }

    pub fn try_acquire_at(
        sock_path: PathBuf,
    ) -> Result<(Self, mpsc::Receiver<IpcCommand>), ExistingInstance> {
        if sock_path.exists() {
            if let Ok(stream) = UnixStream::connect(&sock_path) {
                drop(stream);
                return Err(ExistingInstance { sock_path });
            }
            // Stale socket left over from a killed/crashed process
            let _ = std::fs::remove_file(&sock_path);
        }

        if let Some(parent) = sock_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }

        let listener = match UnixListener::bind(&sock_path) {
            Ok(l) => l,
            Err(_) => {
                // Race condition: another instance bound simultaneously
                return Err(ExistingInstance { sock_path });
            }
        };
        let _ = std::fs::set_permissions(&sock_path, std::fs::Permissions::from_mode(0o600));
        let _ = listener.set_nonblocking(true);

        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let worker = std::thread::Builder::new()
            .name("copybox-ipc".to_string())
            .spawn(move || {
                let mut buf = [0u8; 64];
                while !stop_bg.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
                            if let Ok(n) = stream.read(&mut buf) {
                                if n > 0 {
                                    let msg = String::from_utf8_lossy(&buf[..n]);
                                    if let Some(cmd) = IpcCommand::from_wire(&msg) {
                                        let _ = tx.send(cmd);
                                    }
                                }
                            }
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(40));
                        }
                        Err(_) => {
                            std::thread::sleep(Duration::from_millis(80));
                        }
                    }
                }
            })
            .ok();

        Ok((
            Self {
                sock_path,
                stop,
                worker,
            },
            rx,
        ))
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
        let _ = std::fs::remove_file(&self.sock_path);
    }
}
