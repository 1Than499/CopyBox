use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use copybox_core::update_pkg::{verify_optional_sha256, UpdatePackageError, MAX_UPDATE_DOWNLOAD_BYTES};
use copybox_core::updater::{
    is_allowed_update_redirect_host, parse_github_release_json_for_linux,
    sanitize_asset_download_url, UpdateCheckError, UpdateCheckOutcome, UpdateReleaseInfo,
    GITHUB_API_HOST, GITHUB_LATEST_RELEASE_API_PATH,
};
use copybox_core::APP_VERSION;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinuxInstallKind {
    PortableWritable,
    DebPackage,
    AppImage,
    ReadOnlySystem,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelfUpdateProgress {
    Downloading { downloaded: u64, total: u64 },
    Verifying,
    Installing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelfUpdateError {
    Cancelled,
    InvalidUrl,
    Network(String),
    Package(UpdatePackageError),
    DirNotWritable(String),
    ReplaceFailed(String),
    RelaunchFailed(String),
}

impl std::fmt::Display for SelfUpdateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => write!(f, "update cancelled"),
            Self::InvalidUrl => write!(f, "invalid or untrusted download URL"),
            Self::Network(m) => write!(f, "{m}"),
            Self::Package(e) => write!(f, "{e}"),
            Self::DirNotWritable(m) => write!(f, "directory not writable: {m}"),
            Self::ReplaceFailed(m) => write!(f, "replace failed: {m}"),
            Self::RelaunchFailed(m) => write!(f, "relaunch failed: {m}"),
        }
    }
}

impl std::error::Error for SelfUpdateError {}

/// Zero-subprocess check for writable portable Linux installs (safe to call on the UI thread).
pub fn is_portable_writable_fast(exe_path: &Path) -> bool {
    if std::env::var_os("APPIMAGE").is_some_and(|v| !v.is_empty()) {
        return false;
    }
    let path_str = exe_path.to_string_lossy();
    let is_sys_dir = path_str.starts_with("/usr/bin/")
        || path_str.starts_with("/usr/local/bin/")
        || path_str.starts_with("/opt/");
    if is_sys_dir {
        return false;
    }
    let Some(parent) = exe_path.parent() else {
        return false;
    };
    let probe = parent.join(format!(".copybox_wprobe_fast_{}", std::process::id()));
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// Detects how CopyBox was installed on Linux so self-update only runs for writable portable builds.
pub fn detect_linux_install_kind(exe_path: &Path) -> LinuxInstallKind {
    if std::env::var_os("APPIMAGE").is_some_and(|v| !v.is_empty()) {
        return LinuxInstallKind::AppImage;
    }
    let path_str = exe_path.to_string_lossy();
    let is_sys_dir = path_str.starts_with("/usr/bin/")
        || path_str.starts_with("/usr/local/bin/")
        || path_str.starts_with("/opt/");
    if is_sys_dir {
        if let Ok(out) = Command::new("dpkg")
            .args(["-S", path_str.as_ref()])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
        {
            if out.status.success() {
                return LinuxInstallKind::DebPackage;
            }
        }
        return LinuxInstallKind::ReadOnlySystem;
    }
    let Some(parent) = exe_path.parent() else {
        return LinuxInstallKind::ReadOnlySystem;
    };
    let probe = parent.join(format!(".copybox_wprobe_{}", std::process::id()));
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            LinuxInstallKind::PortableWritable
        }
        Err(_) => LinuxInstallKind::ReadOnlySystem,
    }
}

/// Checks GitHub Releases API via system `curl`, selecting the matching Linux architecture asset.
pub fn check_latest_github_release() -> Result<UpdateCheckOutcome, UpdateCheckError> {
    let url = format!("https://{GITHUB_API_HOST}{GITHUB_LATEST_RELEASE_API_PATH}");
    let out = Command::new("curl")
        .args([
            "-fsSL",
            "--max-time",
            "8",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            &format!("User-Agent: CopyBox/{APP_VERSION}"),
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
    let is_arm64 = cfg!(target_arch = "aarch64");
    parse_github_release_json_for_linux(body, APP_VERSION, is_arm64)
}

/// Parses `tar -tvzf` verbose listing and rejects non-regular entries (symlinks, hardlinks,
/// device nodes, FIFOs), link markers, absolute paths, NUL bytes, or `..` traversal components.
pub fn validate_tar_entries_safe(listing: &str) -> Result<(), UpdatePackageError> {
    for raw in listing.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let Some(kind) = line.chars().next() else {
            continue;
        };
        if !matches!(kind, '-' | 'd') {
            return Err(UpdatePackageError::CorruptArchive(format!(
                "unsafe tar entry type '{kind}': {line}"
            )));
        }
        let mut rest = line;
        for _ in 0..5 {
            rest = rest.trim_start();
            let Some(ws_pos) = rest.find(char::is_whitespace) else {
                return Err(UpdatePackageError::CorruptArchive(format!(
                    "malformed tar listing line: {line}"
                )));
            };
            rest = &rest[ws_pos..];
        }
        let entry = rest.trim_start();
        if entry.is_empty() {
            return Err(UpdatePackageError::CorruptArchive(format!(
                "missing tar entry path: {line}"
            )));
        }
        if entry.contains(" -> ") || entry.contains(" link to ") {
            return Err(UpdatePackageError::CorruptArchive(format!(
                "unsafe tar link entry: {entry}"
            )));
        }
        if entry.starts_with('/') || entry.starts_with('\\') || entry.contains('\0') {
            return Err(UpdatePackageError::CorruptArchive(format!(
                "unsafe tar entry path: {entry}"
            )));
        }
        if entry.split('/').any(|seg| seg == "..") || entry.split('\\').any(|seg| seg == "..") {
            return Err(UpdatePackageError::CorruptArchive(format!(
                "unsafe tar traversal entry: {entry}"
            )));
        }
    }
    Ok(())
}

/// Strictly validates an ELF64 little-endian binary matches the expected Linux CPU architecture.
pub fn validate_elf64_binary(bytes: &[u8], expect_arm64: bool) -> Result<(), UpdatePackageError> {
    if bytes.len() < 20 || &bytes[0..4] != b"\x7FELF" || bytes[4] != 2 || bytes[5] != 1 {
        return Err(UpdatePackageError::CorruptArchive(
            "invalid ELF64 little-endian binary header".to_string(),
        ));
    }
    let e_machine = u16::from_le_bytes([bytes[18], bytes[19]]);
    let expected = if expect_arm64 { 0x00B7 } else { 0x003E };
    if e_machine != expected {
        return Err(UpdatePackageError::ArchMismatch {
            expect_32bit: false,
            found_machine: e_machine,
        });
    }
    Ok(())
}

fn extract_host_from_url(url: &str) -> Option<&str> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.starts_with('[') {
        let end = authority.find(']')?;
        Some(&authority[1..end])
    } else {
        Some(authority.split(':').next().unwrap_or(authority))
    }
}

fn find_extracted_copybox_binary(root: &Path) -> Option<PathBuf> {
    let canon_root = root.canonicalize().ok()?;
    find_extracted_copybox_binary_inner(root, &canon_root)
}

fn find_extracted_copybox_binary_inner(dir: &Path, canon_root: &Path) -> Option<PathBuf> {
    let direct = dir.join("CopyBox");
    if let Ok(meta) = std::fs::symlink_metadata(&direct) {
        if meta.file_type().is_file() {
            if let Ok(canon) = direct.canonicalize() {
                if canon.starts_with(canon_root) {
                    return Some(canon);
                }
            }
        }
    }
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&p) else {
            continue;
        };
        let ft = meta.file_type();
        if ft.is_dir() {
            if let Some(found) = find_extracted_copybox_binary_inner(&p, canon_root) {
                return Some(found);
            }
        } else if ft.is_file() && p.file_name().and_then(|n| n.to_str()) == Some("CopyBox") {
            if let Ok(canon) = p.canonicalize() {
                if canon.starts_with(canon_root) {
                    return Some(canon);
                }
            }
        }
    }
    None
}

struct TempUpdateDir(PathBuf);

impl Drop for TempUpdateDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Downloads a verified Linux `.tar.gz` portable release via `curl`, validates SHA-256 / tar paths /
/// ELF64 header, and atomically replaces the running executable via POSIX `rename`.
pub fn download_and_stage_self_update<F>(
    info: &UpdateReleaseInfo,
    target_exe: &Path,
    cancel: Arc<AtomicBool>,
    mut on_progress: F,
) -> Result<PathBuf, SelfUpdateError>
where
    F: FnMut(SelfUpdateProgress),
{
    if detect_linux_install_kind(target_exe) != LinuxInstallKind::PortableWritable {
        return Err(SelfUpdateError::DirNotWritable(
            target_exe
                .parent()
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
        ));
    }
    let raw_url = info
        .download_url
        .as_deref()
        .ok_or(SelfUpdateError::InvalidUrl)?;
    let safe_url = sanitize_asset_download_url(raw_url).ok_or(SelfUpdateError::InvalidUrl)?;
    if !info.is_linux_tarball_asset() {
        return Err(SelfUpdateError::InvalidUrl);
    }

    let tmp_dir = TempUpdateDir(std::env::temp_dir().join(format!(
        "copybox_upd_{}",
        std::process::id()
    )));
    let _ = std::fs::remove_dir_all(&tmp_dir.0);
    std::fs::create_dir_all(&tmp_dir.0)
        .map_err(|e| SelfUpdateError::ReplaceFailed(e.to_string()))?;

    let archive_path = tmp_dir.0.join("update.tar.gz");
    let total_hint = info.asset_size;
    on_progress(SelfUpdateProgress::Downloading {
        downloaded: 0,
        total: total_hint,
    });

    let mut child = Command::new("curl")
        .args([
            "--silent",
            "--show-error",
            "--fail",
            "--location",
            "--max-redirs",
            "5",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            "15",
            "--max-time",
            "180",
            "--max-filesize",
            &MAX_UPDATE_DOWNLOAD_BYTES.to_string(),
            "-A",
            &format!("CopyBox/{APP_VERSION}"),
            "-o",
            &archive_path.to_string_lossy(),
            "-w",
            "%{url_effective}",
            &safe_url,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| SelfUpdateError::Network(format!("curl spawn failed: {e}")))?;

    let mut last_poll = Instant::now();
    let status = loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(SelfUpdateError::Cancelled);
        }
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if last_poll.elapsed() >= Duration::from_millis(120) {
                    last_poll = Instant::now();
                    let dl = std::fs::metadata(&archive_path)
                        .map(|m| m.len())
                        .unwrap_or(0);
                    on_progress(SelfUpdateProgress::Downloading {
                        downloaded: dl,
                        total: total_hint,
                    });
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            Err(e) => return Err(SelfUpdateError::Network(format!("curl poll failed: {e}"))),
        }
    };

    let mut eff_url = String::new();
    if let Some(mut stdout) = child.stdout.take() {
        use std::io::Read;
        let _ = stdout.read_to_string(&mut eff_url);
    }
    if !status.success() {
        let mut stderr = String::new();
        if let Some(mut se) = child.stderr.take() {
            use std::io::Read;
            let _ = se.read_to_string(&mut stderr);
        }
        let msg = stderr.trim();
        return Err(SelfUpdateError::Network(if msg.is_empty() {
            format!("curl exited with {status}")
        } else {
            msg.to_string()
        }));
    }
    if let Some(host) = extract_host_from_url(eff_url.trim()) {
        if !is_allowed_update_redirect_host(host, false) {
            return Err(SelfUpdateError::InvalidUrl);
        }
    }

    on_progress(SelfUpdateProgress::Verifying);
    let archive_bytes =
        std::fs::read(&archive_path).map_err(|e| SelfUpdateError::Network(e.to_string()))?;
    if archive_bytes.len() > MAX_UPDATE_DOWNLOAD_BYTES {
        return Err(SelfUpdateError::Package(UpdatePackageError::PayloadTooLarge));
    }
    verify_optional_sha256(&archive_bytes, info.asset_sha256.as_deref())
        .map_err(SelfUpdateError::Package)?;

    // Pre-validate every tar entry type and path against symlink/hardlink/path traversal before extracting
    let list_out = Command::new("tar")
        .args(["-tvzf", &archive_path.to_string_lossy()])
        .stdin(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| SelfUpdateError::ReplaceFailed(format!("tar list failed: {e}")))?;
    if !list_out.status.success() {
        return Err(SelfUpdateError::Package(UpdatePackageError::CorruptArchive(
            "failed to list tar.gz archive".to_string(),
        )));
    }
    validate_tar_entries_safe(&String::from_utf8_lossy(&list_out.stdout))
        .map_err(SelfUpdateError::Package)?;

    let extract_dir = tmp_dir.0.join("extracted");
    std::fs::create_dir_all(&extract_dir)
        .map_err(|e| SelfUpdateError::ReplaceFailed(e.to_string()))?;
    let ext_status = Command::new("tar")
        .args([
            "-xzf",
            &archive_path.to_string_lossy(),
            "-C",
            &extract_dir.to_string_lossy(),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .status()
        .map_err(|e| SelfUpdateError::ReplaceFailed(format!("tar extract failed: {e}")))?;
    if !ext_status.success() {
        return Err(SelfUpdateError::Package(UpdatePackageError::CorruptArchive(
            "failed to extract tar.gz archive".to_string(),
        )));
    }

    let bin_path = find_extracted_copybox_binary(&extract_dir)
        .ok_or(SelfUpdateError::Package(UpdatePackageError::MissingExecutable))?;
    let bin_bytes = std::fs::read(&bin_path)
        .map_err(|e| SelfUpdateError::ReplaceFailed(format!("read new binary: {e}")))?;
    validate_elf64_binary(&bin_bytes, cfg!(target_arch = "aarch64"))
        .map_err(SelfUpdateError::Package)?;

    on_progress(SelfUpdateProgress::Installing);
    let parent = target_exe
        .parent()
        .ok_or_else(|| SelfUpdateError::DirNotWritable("missing parent dir".to_string()))?;
    let staged = parent.join(format!(".CopyBox.new.{}", std::process::id()));
    {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&staged)
            .map_err(|e| SelfUpdateError::DirNotWritable(e.to_string()))?;
        f.write_all(&bin_bytes)
            .map_err(|e| SelfUpdateError::ReplaceFailed(e.to_string()))?;
        f.sync_all()
            .map_err(|e| SelfUpdateError::ReplaceFailed(e.to_string()))?;
    }
    std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755))
        .map_err(|e| SelfUpdateError::ReplaceFailed(e.to_string()))?;
    // POSIX rename atomically replaces the target even while the old inode is still executing!
    std::fs::rename(&staged, target_exe).map_err(|e| {
        let _ = std::fs::remove_file(&staged);
        SelfUpdateError::ReplaceFailed(e.to_string())
    })?;

    Ok(target_exe.to_path_buf())
}

pub fn launch_updated_copybox(exe_path: &Path, prev_version: &str) -> Result<(), SelfUpdateError> {
    Command::new(exe_path)
        .args(["--wait-mutex", "--updated-from", prev_version])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| SelfUpdateError::RelaunchFailed(e.to_string()))
}

pub fn cleanup_old_update_artifacts(exe_path: &Path) {
    let Some(parent) = exe_path.parent() else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(parent) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let s = name.to_string_lossy();
        if s.starts_with(".CopyBox.new.") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elf64_header_validation_checks_arch() {
        let mut x64 = vec![0u8; 64];
        x64[0..4].copy_from_slice(b"\x7FELF");
        x64[4] = 2;
        x64[5] = 1;
        x64[18..20].copy_from_slice(&0x003Eu16.to_le_bytes());
        assert!(validate_elf64_binary(&x64, false).is_ok());
        assert!(validate_elf64_binary(&x64, true).is_err());

        let mut arm = x64.clone();
        arm[18..20].copy_from_slice(&0x00B7u16.to_le_bytes());
        assert!(validate_elf64_binary(&arm, true).is_ok());
        assert!(validate_elf64_binary(&arm, false).is_err());

        assert!(validate_elf64_binary(b"MZnotelf", false).is_err());
    }

    #[test]
    fn tar_entry_safety_rejects_traversal_and_abs_paths() {
        let ok_listing = "\
drwxr-xr-x 0/0         0 2026-12-29 10:00 CopyBox/
-rwxr-xr-x 0/0  12345678 2026-12-29 10:00 CopyBox/CopyBox
-rw-r--r-- 0/0       512 2026-12-29 10:00 CopyBox/README.txt
";
        assert!(validate_tar_entries_safe(ok_listing).is_ok());
        assert!(
            validate_tar_entries_safe("-rw-r--r-- 0/0 10 2026-12-29 10:00 /etc/passwd\n").is_err()
        );
        assert!(
            validate_tar_entries_safe("-rwxr-xr-x 0/0 10 2026-12-29 10:00 CopyBox/../../evil\n")
                .is_err()
        );
        assert!(
            validate_tar_entries_safe("-rwxr-xr-x 0/0 10 2026-12-29 10:00 ../CopyBox\n").is_err()
        );
        assert!(validate_tar_entries_safe(
            "lrwxrwxrwx 0/0 0 2026-12-29 10:00 CopyBox/CopyBox -> /etc/passwd\n"
        )
        .is_err());
        assert!(validate_tar_entries_safe(
            "hrwxr-xr-x 0/0 0 2026-12-29 10:00 CopyBox/CopyBox link to /bin/sh\n"
        )
        .is_err());
        assert!(validate_tar_entries_safe(
            "crw-r--r-- 0/0 1,3 2026-12-29 10:00 CopyBox/null\n"
        )
        .is_err());
        assert!(validate_tar_entries_safe(
            "-rw-r--r-- 0/0 0 2026-12-29 10:00 CopyBox/fake -> /etc/shadow\n"
        )
        .is_err());
    }

    #[test]
    fn find_extracted_binary_rejects_external_symlink() {
        let base = std::env::temp_dir().join(format!("copybox_sym_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let extract = base.join("extracted");
        let outside = base.join("outside_bin");
        std::fs::create_dir_all(&extract).unwrap();
        std::fs::write(&outside, b"evil").unwrap();
        std::os::unix::fs::symlink(&outside, extract.join("CopyBox")).unwrap();
        assert_eq!(find_extracted_copybox_binary(&extract), None);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn portable_writable_fast_checks_dir_without_dpkg() {
        let dir = std::env::temp_dir().join(format!("copybox_fast_kind_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let fake_exe = dir.join("CopyBox");
        std::fs::write(&fake_exe, b"demo").unwrap();
        assert!(is_portable_writable_fast(&fake_exe));
        assert!(!is_portable_writable_fast(Path::new("/usr/bin/CopyBox")));
        assert!(!is_portable_writable_fast(Path::new("/usr/local/bin/CopyBox")));
        assert!(!is_portable_writable_fast(Path::new("/opt/copybox/CopyBox")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn detect_install_kind_distinguishes_writable_temp() {
        let dir = std::env::temp_dir().join(format!("copybox_inst_kind_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let fake_exe = dir.join("CopyBox");
        std::fs::write(&fake_exe, b"demo").unwrap();
        assert_eq!(detect_linux_install_kind(&fake_exe), LinuxInstallKind::PortableWritable);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
