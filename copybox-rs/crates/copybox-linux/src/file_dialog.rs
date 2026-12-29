//! Optional subprocess-based file/folder picker using `zenity` or `kdialog` on Linux.

use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileDialogOutcome {
    Selected(PathBuf),
    Cancelled,
    NoToolAvailable,
}

pub fn build_zenity_filter(label: &str, patterns: &[&str]) -> Option<String> {
    let cleaned: Vec<&str> = patterns
        .iter()
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .collect();
    if cleaned.is_empty() {
        return None;
    }
    Some(format!("{label} | {}", cleaned.join(" ")))
}

pub fn build_kdialog_filter(label: &str, patterns: &[&str]) -> String {
    let cleaned: Vec<&str> = patterns
        .iter()
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .collect();
    if cleaned.is_empty() {
        return "*".to_string();
    }
    format!("{} ({})", cleaned.join(" "), label)
}

#[cfg(target_os = "linux")]
mod linux_dlg {
    use std::path::PathBuf;
    use std::process::{Command, Stdio};

    use crate::optional_tools::first_available_bin;

    use super::{build_kdialog_filter, build_zenity_filter, FileDialogOutcome};

    fn run_and_parse(mut cmd: Command) -> FileDialogOutcome {
        let Ok(out) = cmd.stdin(Stdio::null()).stderr(Stdio::null()).output() else {
            return FileDialogOutcome::NoToolAvailable;
        };
        if !out.status.success() {
            return FileDialogOutcome::Cancelled;
        }
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if s.is_empty() {
            FileDialogOutcome::Cancelled
        } else {
            FileDialogOutcome::Selected(PathBuf::from(s))
        }
    }

    pub fn pick_open_file(title: &str, filter_label: &str, patterns: &[&str]) -> FileDialogOutcome {
        let Some((tool, bin)) = first_available_bin(&["zenity", "kdialog"]) else {
            return FileDialogOutcome::NoToolAvailable;
        };
        let mut cmd = Command::new(bin);
        if tool == "zenity" {
            cmd.args(["--file-selection", "--title", title]);
            if let Some(f) = build_zenity_filter(filter_label, patterns) {
                cmd.args(["--file-filter", &f]);
            }
            cmd.args(["--file-filter", "All files | *"]);
        } else {
            let filter = build_kdialog_filter(filter_label, patterns);
            cmd.args(["--title", title, "--getopenfilename", ".", &filter]);
        }
        run_and_parse(cmd)
    }

    pub fn pick_save_file(
        title: &str,
        default_name: &str,
        filter_label: &str,
        patterns: &[&str],
    ) -> FileDialogOutcome {
        let Some((tool, bin)) = first_available_bin(&["zenity", "kdialog"]) else {
            return FileDialogOutcome::NoToolAvailable;
        };
        let mut cmd = Command::new(bin);
        if tool == "zenity" {
            cmd.args([
                "--file-selection",
                "--save",
                "--confirm-overwrite",
                "--title",
                title,
            ]);
            if !default_name.trim().is_empty() {
                cmd.args(["--filename", default_name]);
            }
            if let Some(f) = build_zenity_filter(filter_label, patterns) {
                cmd.args(["--file-filter", &f]);
            }
        } else {
            let filter = build_kdialog_filter(filter_label, patterns);
            cmd.args([
                "--title",
                title,
                "--getsavefilename",
                default_name,
                &filter,
            ]);
        }
        run_and_parse(cmd)
    }

    pub fn pick_directory(title: &str) -> FileDialogOutcome {
        let Some((tool, bin)) = first_available_bin(&["zenity", "kdialog"]) else {
            return FileDialogOutcome::NoToolAvailable;
        };
        let mut cmd = Command::new(bin);
        if tool == "zenity" {
            cmd.args(["--file-selection", "--directory", "--title", title]);
        } else {
            cmd.args(["--title", title, "--getexistingdirectory", "."]);
        }
        run_and_parse(cmd)
    }
}

#[cfg(target_os = "linux")]
pub use linux_dlg::{pick_directory, pick_open_file, pick_save_file};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dialog_filter_formatters_work() {
        assert_eq!(
            build_zenity_filter("Images", &["*.png", "*.jpg"]),
            Some("Images | *.png *.jpg".to_string())
        );
        assert_eq!(build_zenity_filter("Empty", &[]), None);
        assert_eq!(
            build_kdialog_filter("ZIP", &["*.zip"]),
            "*.zip (ZIP)".to_string()
        );
        assert_eq!(build_kdialog_filter("Any", &[]), "*".to_string());
    }
}
