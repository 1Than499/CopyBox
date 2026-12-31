use serde::Deserialize;

use crate::GITHUB_RELEASES_URL;

pub const GITHUB_LATEST_RELEASE_API_PATH: &str = "/repos/1Than499/CopyBox/releases/latest";
pub const GITHUB_API_HOST: &str = "api.github.com";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateLineKind {
    Heading,
    Bullet,
    Text,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateSummaryLine {
    pub kind: UpdateLineKind,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateReleaseInfo {
    pub tag_name: String,
    pub version: String,
    pub title: String,
    pub published_date: String,
    pub html_url: String,
    pub summary_lines: Vec<UpdateSummaryLine>,
    pub asset_hint: Option<String>,
    pub download_url: Option<String>,
    pub asset_name: Option<String>,
    pub asset_size: u64,
    pub asset_sha256: Option<String>,
}

impl UpdateReleaseInfo {
    pub fn is_zip_asset(&self) -> bool {
        self.asset_name
            .as_deref()
            .or(self.download_url.as_deref())
            .is_some_and(|n| n.to_ascii_lowercase().ends_with(".zip"))
    }

    pub fn is_linux_tarball_asset(&self) -> bool {
        self.asset_name
            .as_deref()
            .or(self.download_url.as_deref())
            .is_some_and(|n| n.to_ascii_lowercase().ends_with(".tar.gz"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateCheckOutcome {
    UpdateAvailable(UpdateReleaseInfo),
    UpToDate { latest_version: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateCheckError {
    Network,
    RateLimited,
    NoRelease,
    Parse,
}

/// Extracts `(major, minor, patch)` from tag/version strings such as `"v5.2.2"`, `"5.3.0-beta.1"`,
/// or `"v5.2.1"`. Returns `None` if fewer than 2 numeric components exist.
pub fn parse_semver_tuple(raw: &str) -> Option<(u32, u32, u32)> {
    let trimmed = raw.trim().trim_start_matches(|c| c == 'v' || c == 'V');
    if trimmed.is_empty() {
        return None;
    }
    let core = trimmed
        .split(|c| c == '-' || c == '+' || c == ' ')
        .next()
        .unwrap_or("");
    let mut parts = core.split('.');
    let major: u32 = parts.next()?.parse().ok()?;
    let minor: u32 = parts.next()?.parse().ok()?;
    let patch_str = parts.next().unwrap_or("0");
    let patch_digits: String = patch_str.chars().take_while(|c| c.is_ascii_digit()).collect();
    let patch: u32 = if patch_digits.is_empty() {
        0
    } else {
        patch_digits.parse().ok()?
    };
    Some((major, minor, patch))
}

fn has_prerelease_suffix(raw: &str) -> bool {
    let trimmed = raw.trim().trim_start_matches(|c| c == 'v' || c == 'V');
    let without_build = trimmed.split('+').next().unwrap_or(trimmed);
    without_build
        .split_once('-')
        .is_some_and(|(_, pre)| !pre.trim().is_empty())
}

/// Returns `true` strictly when `latest` represents a newer version than `current`,
/// treating stable releases as newer than same-number pre-releases (e.g., `5.3.0` > `5.3.0-rc.1`).
pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver_tuple(current), parse_semver_tuple(latest)) {
        (Some(cur), Some(lat)) => {
            let cur_key = (cur.0, cur.1, cur.2, !has_prerelease_suffix(current));
            let lat_key = (lat.0, lat.1, lat.2, !has_prerelease_suffix(latest));
            lat_key > cur_key
        }
        _ => false,
    }
}

/// Normalizes a release tag to a clean version string (e.g. `"v5.3.0"` -> `"5.3.0"`).
pub fn normalize_version_string(raw: &str) -> String {
    let trimmed = raw.trim().trim_start_matches(|c| c == 'v' || c == 'V');
    if let Some((ma, mi, pa)) = parse_semver_tuple(trimmed) {
        if has_prerelease_suffix(trimmed) {
            if let Some((_, pre)) = trimmed.split('+').next().unwrap_or(trimmed).split_once('-') {
                let clean_pre = pre.trim();
                if !clean_pre.is_empty() {
                    return format!("{ma}.{mi}.{pa}-{clean_pre}");
                }
            }
        }
        format!("{ma}.{mi}.{pa}")
    } else {
        trimmed.to_string()
    }
}

/// Validates that a GitHub release URL points strictly to our official GitHub Releases path so a
/// malformed or tampered response can never bypass prefix checks or traverse to another repo.
pub fn sanitize_release_url(raw: &str) -> String {
    let t = raw.trim();
    if t == GITHUB_RELEASES_URL {
        return t.to_string();
    }
    let releases_prefix = format!("{GITHUB_RELEASES_URL}/");
    let Some(rest) = t.strip_prefix(&releases_prefix) else {
        return GITHUB_RELEASES_URL.to_string();
    };
    if rest.is_empty()
        || t.bytes().any(|b| {
            b <= 0x20 || b >= 0x7F || matches!(b, b'\\' | b'"' | b'\'' | b'<' | b'>' | b'`')
        })
    {
        return GITHUB_RELEASES_URL.to_string();
    }
    let path_part = rest
        .split(|c| c == '?' || c == '#')
        .next()
        .unwrap_or("");
    if path_part.is_empty() {
        return GITHUB_RELEASES_URL.to_string();
    }
    for seg in path_part.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return GITHUB_RELEASES_URL.to_string();
        }
        let low = seg.to_ascii_lowercase();
        if low.contains("%2e") || low.contains("%2f") || low.contains("%5c") {
            return GITHUB_RELEASES_URL.to_string();
        }
    }
    t.to_string()
}

fn find_matching_md_link_end(after_open_bracket: &str) -> Option<(usize, usize)> {
    let close_br = after_open_bracket.find(']')?;
    let label = &after_open_bracket[..close_br];
    if label.contains('[') {
        return None;
    }
    let after_br = &after_open_bracket[close_br + 1..];
    if !after_br.starts_with('(') {
        return None;
    }
    let url_end = after_br[1..].find(')')?;
    Some((close_br, close_br + 1 + 1 + url_end + 1))
}

fn strip_markdown_inline(input: &str) -> String {
    // 1. Drop inline markdown images `![alt](url)` safely without stalling on stray `![`
    let mut no_img = String::with_capacity(input.len());
    let mut cursor = 0usize;
    while cursor < input.len() {
        if let Some(rel) = input[cursor..].find("![") {
            let start = cursor + rel;
            no_img.push_str(&input[cursor..start]);
            if let Some((_, total_after_br)) = find_matching_md_link_end(&input[start + 2..]) {
                cursor = start + 2 + total_after_br;
                continue;
            }
            no_img.push_str("![");
            cursor = start + 2;
        } else {
            no_img.push_str(&input[cursor..]);
            break;
        }
    }

    // 2. Replace markdown links `[label](url)` with `label`
    let mut out = String::with_capacity(no_img.len());
    cursor = 0;
    while cursor < no_img.len() {
        if let Some(rel_open) = no_img[cursor..].find('[') {
            let open = cursor + rel_open;
            out.push_str(&no_img[cursor..open]);
            let rest = &no_img[open + 1..];
            if let Some((label_len, total_after_br)) = find_matching_md_link_end(rest) {
                out.push_str(&rest[..label_len]);
                cursor = open + 1 + total_after_br;
                continue;
            }
            out.push('[');
            cursor = open + 1;
        } else {
            out.push_str(&no_img[cursor..]);
            break;
        }
    }

    // 3. Strip only well-formed HTML tags `</?[A-Za-z][^<>]*>` so prose like `< 12MB` stays intact
    let mut no_html = String::with_capacity(out.len());
    cursor = 0;
    while cursor < out.len() {
        if let Some(rel_lt) = out[cursor..].find('<') {
            let lt = cursor + rel_lt;
            no_html.push_str(&out[cursor..lt]);
            let after_lt = &out[lt + 1..];
            let starts_tag = after_lt
                .as_bytes()
                .first()
                .is_some_and(|&b| {
                    b.is_ascii_alphabetic()
                        || (b == b'/'
                            && after_lt
                                .as_bytes()
                                .get(1)
                                .is_some_and(|b2| b2.is_ascii_alphabetic()))
                        || after_lt.starts_with("!--")
                });
            if starts_tag {
                if let Some(gt_rel) = after_lt.find('>') {
                    if !after_lt[..gt_rel].contains('<') {
                        cursor = lt + 1 + gt_rel + 1;
                        continue;
                    }
                }
            }
            no_html.push('<');
            cursor = lt + 1;
        } else {
            no_html.push_str(&out[cursor..]);
            break;
        }
    }

    // 4. Strip bold/italic/code markdown markers (`**`, `__`, `` ` ``, `~~`)
    let cleaned = no_html
        .replace("**", "")
        .replace("__", "")
        .replace("~~", "")
        .replace('`', "");

    // Collapse repeated spaces and cap line length safely on UTF-8 char boundary
    let mut final_str = String::with_capacity(cleaned.len().min(320));
    let mut prev_space = false;
    let mut char_count = 0usize;
    const MAX_LINE_CHARS: usize = 300;
    for ch in cleaned.trim().chars() {
        if char_count >= MAX_LINE_CHARS {
            final_str.push('…');
            break;
        }
        if ch == ' ' || ch == '\t' {
            if !prev_space {
                final_str.push(' ');
                prev_space = true;
                char_count += 1;
            }
        } else {
            final_str.push(ch);
            prev_space = false;
            char_count += 1;
        }
    }
    final_str
}

fn is_markdown_table_divider(trimmed: &str) -> bool {
    trimmed.starts_with('|')
        && trimmed.contains('-')
        && trimmed
            .chars()
            .all(|c| matches!(c, '|' | ':' | '-' | ' ' | '\t'))
}

/// Parses GitHub Release Markdown body into clean, structured summary lines ready for native
/// Direct2D display (strips images, tables, HTML tags/comments, raw links, and horizontal rules).
pub fn parse_release_summary_lines(body: &str, max_lines: usize) -> Vec<UpdateSummaryLine> {
    let mut lines: Vec<UpdateSummaryLine> = Vec::new();
    let mut in_code_fence = false;
    let mut in_html_comment = false;

    for raw_line in body.lines() {
        if lines.len() >= max_lines {
            break;
        }
        let trimmed = raw_line.trim();
        if in_html_comment {
            if trimmed.contains("-->") {
                in_html_comment = false;
            }
            continue;
        }
        if trimmed.starts_with("<!--") {
            if !trimmed.contains("-->") {
                in_html_comment = true;
            }
            continue;
        }
        if trimmed.starts_with("```") {
            in_code_fence = !in_code_fence;
            continue;
        }
        if in_code_fence || trimmed.is_empty() {
            continue;
        }
        if trimmed.chars().all(|c| c == '-' || c == '*' || c == '_' || c == '=')
            || is_markdown_table_divider(trimmed)
        {
            continue;
        }

        // Heading (`# ...`, `## ...`, `### ...`)
        if trimmed.starts_with('#') {
            let heading_raw = trimmed.trim_start_matches('#').trim();
            let text = strip_markdown_inline(heading_raw);
            if !text.is_empty() {
                lines.push(UpdateSummaryLine {
                    kind: UpdateLineKind::Heading,
                    text,
                });
            }
            continue;
        }

        // Blockquote (`> ...`) -> skip GitHub [!NOTE]/[!TIP] markers, keep plain text
        if let Some(bq) = trimmed.strip_prefix('>') {
            let inner = bq.trim();
            if inner.starts_with("[!") && inner.ends_with(']') {
                continue;
            }
            let text = strip_markdown_inline(inner);
            if !text.is_empty() {
                lines.push(UpdateSummaryLine {
                    kind: UpdateLineKind::Text,
                    text,
                });
            }
            continue;
        }

        // Bullet item (`- ...`, `* ...`, `• ...`, or `1. ...`)
        if let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| trimmed.strip_prefix("• "))
        {
            let text = strip_markdown_inline(rest);
            if !text.is_empty() {
                lines.push(UpdateSummaryLine {
                    kind: UpdateLineKind::Bullet,
                    text,
                });
            }
            continue;
        }
        if let Some((num_part, rest)) = trimmed.split_once(". ") {
            if !num_part.is_empty() && num_part.chars().all(|c| c.is_ascii_digit()) {
                let text = strip_markdown_inline(rest);
                if !text.is_empty() {
                    lines.push(UpdateSummaryLine {
                        kind: UpdateLineKind::Bullet,
                        text,
                    });
                }
                continue;
            }
        }

        // Markdown table row (`| col1 | col2 |`) -> join non-empty cells cleanly
        if trimmed.starts_with('|') && trimmed.ends_with('|') {
            let cells: Vec<String> = trimmed
                .trim_matches('|')
                .split('|')
                .map(strip_markdown_inline)
                .filter(|c| !c.is_empty())
                .collect();
            if !cells.is_empty() {
                lines.push(UpdateSummaryLine {
                    kind: UpdateLineKind::Bullet,
                    text: cells.join(" · "),
                });
            }
            continue;
        }

        let text = strip_markdown_inline(trimmed);
        if !text.is_empty() {
            lines.push(UpdateSummaryLine {
                kind: UpdateLineKind::Text,
                text,
            });
        }
    }
    lines
}

fn format_asset_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

/// Validates that a release asset download URL strictly matches our official GitHub Releases
/// download path (`https://github.com/1Than499/CopyBox/releases/download/<tag>/<file>`).
pub fn sanitize_asset_download_url(raw: &str) -> Option<String> {
    let t = raw.trim();
    let prefix = format!("{GITHUB_RELEASES_URL}/download/");
    let rest = t.strip_prefix(&prefix)?;
    if rest.is_empty()
        || t.bytes().any(|b| {
            b <= 0x20 || b >= 0x7F || matches!(b, b'\\' | b'"' | b'\'' | b'<' | b'>' | b'`' | b'?' | b'#')
        })
    {
        return None;
    }
    let mut segs = rest.split('/');
    let tag = segs.next()?;
    let file = segs.next()?;
    if segs.next().is_some() || tag.is_empty() || file.is_empty() {
        return None;
    }
    for seg in [tag, file] {
        if seg == "." || seg == ".." {
            return None;
        }
        let low = seg.to_ascii_lowercase();
        if low.contains("%2e") || low.contains("%2f") || low.contains("%5c") {
            return None;
        }
    }
    Some(t.to_string())
}

/// Checks whether a redirect target host is permitted during self-update download.
pub fn is_allowed_update_redirect_host(host: &str, allow_loopback: bool) -> bool {
    let clean = host.trim().trim_matches(['[', ']']).to_ascii_lowercase();
    if clean.is_empty() {
        return false;
    }
    if allow_loopback && (clean == "127.0.0.1" || clean == "localhost" || clean == "::1") {
        return true;
    }
    clean == "github.com"
        || clean.ends_with(".github.com")
        || clean.ends_with(".githubusercontent.com")
}

/// Parses GitHub Release API asset `digest` (`"sha256:<64-hex>"`) into lowercase 64-hex.
pub fn parse_asset_sha256_digest(digest: Option<&str>) -> Option<String> {
    let raw = digest?.trim();
    let hex_part = raw
        .strip_prefix("sha256:")
        .or_else(|| raw.strip_prefix("SHA256:"))?;
    if hex_part.len() == 64 && hex_part.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(hex_part.to_ascii_lowercase())
    } else {
        None
    }
}

#[derive(Deserialize)]
struct GhAsset {
    #[serde(default)]
    name: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    browser_download_url: String,
    #[serde(default)]
    digest: Option<String>,
}

#[derive(Deserialize)]
struct GhRelease {
    #[serde(default)]
    tag_name: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    published_at: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AssetArch {
    X64,
    X86,
    Arm64,
    Neutral,
}

fn classify_asset_arch(lower_name: &str) -> AssetArch {
    // Check 64-bit tokens BEFORE `x86` so `x86_64` / `x86-64` never misclassifies as 32-bit x86!
    if lower_name.contains("x86_64")
        || lower_name.contains("x86-64")
        || lower_name.contains("amd64")
        || lower_name.contains("win64")
        || lower_name.contains("x64")
    {
        AssetArch::X64
    } else if lower_name.contains("arm64") || lower_name.contains("aarch64") {
        AssetArch::Arm64
    } else if lower_name.contains("x86")
        || lower_name.contains("i686")
        || lower_name.contains("i386")
        || lower_name.contains("win32")
        || lower_name.contains("ia32")
    {
        AssetArch::X86
    } else {
        AssetArch::Neutral
    }
}

/// Parses GitHub's `/releases/latest` JSON payload and compares it with `current_version`.
/// Pure function with zero I/O, fully unit-testable across x64 & x86 builds.
pub fn parse_github_release_json(
    json_str: &str,
    current_version: &str,
    is_32bit: bool,
) -> Result<UpdateCheckOutcome, UpdateCheckError> {
    let clean_json = json_str.trim_start_matches('\u{feff}');
    let rel: GhRelease = serde_json::from_str(clean_json).map_err(|_| UpdateCheckError::Parse)?;
    if rel.tag_name.trim().is_empty()
        || rel.draft
        || rel.prerelease
        || has_prerelease_suffix(&rel.tag_name)
    {
        return Err(UpdateCheckError::NoRelease);
    }
    let latest_version = normalize_version_string(&rel.tag_name);
    if !is_newer_version(current_version, &rel.tag_name) {
        return Ok(UpdateCheckOutcome::UpToDate { latest_version });
    }

    let title = {
        let t = rel.name.trim();
        if t.is_empty() {
            format!("CopyBox v{latest_version}")
        } else {
            t.to_string()
        }
    };
    let published_date = rel
        .published_at
        .trim()
        .split('T')
        .next()
        .unwrap_or("")
        .to_string();
    let html_url = sanitize_release_url(&rel.html_url);
    let summary_lines = parse_release_summary_lines(&rel.body, 36);

    let want_arch = if is_32bit {
        AssetArch::X86
    } else {
        AssetArch::X64
    };
    let picked_asset = rel
        .assets
        .iter()
        .filter_map(|a| {
            let low = a.name.to_ascii_lowercase();
            let is_zip = low.ends_with(".zip");
            let is_exe = low.ends_with(".exe");
            if !is_zip && !is_exe {
                return None;
            }
            let arch = classify_asset_arch(&low);
            let arch_score: i32 = if arch == want_arch {
                100
            } else if !is_32bit && arch == AssetArch::Neutral {
                // 32-bit builds must NEVER fall back to an arch-neutral bare `CopyBox.exe` (which is x64).
                50
            } else {
                return None;
            };
            let ext_score: i32 = if is_zip { 10 } else { 5 };
            Some((arch_score + ext_score, a))
        })
        .max_by_key(|(score, _)| *score)
        .map(|(_, a)| a);
    let asset_hint = picked_asset.map(|a| {
        if a.size > 0 {
            format!("{} ({})", a.name, format_asset_size(a.size))
        } else {
            a.name.clone()
        }
    });
    let download_url = picked_asset.and_then(|a| sanitize_asset_download_url(&a.browser_download_url));
    let asset_name = picked_asset.map(|a| a.name.clone());
    let asset_size = picked_asset.map(|a| a.size).unwrap_or(0);
    let asset_sha256 = picked_asset.and_then(|a| parse_asset_sha256_digest(a.digest.as_deref()));

    Ok(UpdateCheckOutcome::UpdateAvailable(UpdateReleaseInfo {
        tag_name: rel.tag_name.trim().to_string(),
        version: latest_version,
        title,
        published_date,
        html_url,
        summary_lines,
        asset_hint,
        download_url,
        asset_name,
        asset_size,
        asset_sha256,
    }))
}

/// Parses GitHub's `/releases/latest` JSON payload for Linux builds.
/// Strictly matches the target architecture (`x86_64`/`amd64` or `aarch64`/`arm64`), excludes
/// Windows `.exe`/`.zip` assets, and prioritizes `.tar.gz` (+20) > `.AppImage` (+12) > `.deb` (+8).
pub fn parse_github_release_json_for_linux(
    json_str: &str,
    current_version: &str,
    is_arm64: bool,
) -> Result<UpdateCheckOutcome, UpdateCheckError> {
    let clean_json = json_str.trim_start_matches('\u{feff}');
    let rel: GhRelease = serde_json::from_str(clean_json).map_err(|_| UpdateCheckError::Parse)?;
    if rel.tag_name.trim().is_empty()
        || rel.draft
        || rel.prerelease
        || has_prerelease_suffix(&rel.tag_name)
    {
        return Err(UpdateCheckError::NoRelease);
    }
    let latest_version = normalize_version_string(&rel.tag_name);
    if !is_newer_version(current_version, &rel.tag_name) {
        return Ok(UpdateCheckOutcome::UpToDate { latest_version });
    }

    let title = {
        let t = rel.name.trim();
        if t.is_empty() {
            format!("CopyBox v{latest_version}")
        } else {
            t.to_string()
        }
    };
    let published_date = rel
        .published_at
        .trim()
        .split('T')
        .next()
        .unwrap_or("")
        .to_string();
    let html_url = sanitize_release_url(&rel.html_url);
    let summary_lines = parse_release_summary_lines(&rel.body, 36);

    let want_arch = if is_arm64 {
        AssetArch::Arm64
    } else {
        AssetArch::X64
    };
    let picked_asset = rel
        .assets
        .iter()
        .filter_map(|a| {
            let low = a.name.to_ascii_lowercase();
            if low.ends_with(".exe") || low.ends_with(".zip") {
                return None;
            }
            let ext_score: i32 = if low.ends_with(".tar.gz") {
                20
            } else if low.ends_with(".appimage") {
                12
            } else if low.ends_with(".deb") {
                8
            } else {
                return None;
            };
            let is_win_named = low.contains("windows") || low.contains("win64") || low.contains("win32");
            if is_win_named {
                return None;
            }
            let arch = classify_asset_arch(&low);
            if arch != want_arch {
                return None;
            }
            Some((100 + ext_score, a))
        })
        .max_by_key(|(score, _)| *score)
        .map(|(_, a)| a);

    let asset_hint = picked_asset.map(|a| {
        if a.size > 0 {
            format!("{} ({})", a.name, format_asset_size(a.size))
        } else {
            a.name.clone()
        }
    });
    let download_url = picked_asset.and_then(|a| sanitize_asset_download_url(&a.browser_download_url));
    let asset_name = picked_asset.map(|a| a.name.clone());
    let asset_size = picked_asset.map(|a| a.size).unwrap_or(0);
    let asset_sha256 = picked_asset.and_then(|a| parse_asset_sha256_digest(a.digest.as_deref()));

    Ok(UpdateCheckOutcome::UpdateAvailable(UpdateReleaseInfo {
        tag_name: rel.tag_name.trim().to_string(),
        version: latest_version,
        title,
        published_date,
        html_url,
        summary_lines,
        asset_hint,
        download_url,
        asset_name,
        asset_size,
        asset_sha256,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_parsing_and_comparison_handle_prefixes_and_edge_cases() {
        assert_eq!(parse_semver_tuple("5.2.1"), Some((5, 2, 1)));
        assert_eq!(parse_semver_tuple("v5.3.0"), Some((5, 3, 0)));
        assert_eq!(parse_semver_tuple("V6.0.0-rc.1"), Some((6, 0, 0)));
        assert_eq!(parse_semver_tuple("5.2"), Some((5, 2, 0)));
        assert_eq!(parse_semver_tuple("invalid"), None);

        assert!(is_newer_version("5.2.1", "v5.2.2"));
        assert!(is_newer_version("5.2.1", "v5.3.0"));
        assert!(is_newer_version("5.2.1", "6.0.0"));
        assert!(!is_newer_version("5.2.1", "v5.2.1"));
        assert!(!is_newer_version("5.2.1", "v5.2.0"));
        assert!(!is_newer_version("5.2.1", "v5.1.9"));
    }

    #[test]
    fn release_json_parser_extracts_clean_summary_arch_asset_and_url_safety() {
        let sample = r###"{
            "tag_name": "v5.3.0",
            "name": "CopyBox v5.3.0 — 顶部停靠与更新提醒",
            "published_at": "2026-12-28T10:20:00Z",
            "html_url": "https://github.com/1Than499/CopyBox/releases/tag/v5.3.0",
            "draft": false,
            "prerelease": false,
            "body": "## ✨ 本版核心更新\r\n![preview](https://example.com/demo.png)\r\n- **顶部屏幕停靠**：支持 `1~5` 列自适应宽屏与极简网格\r\n- **复制成功提示音**：支持 [独立开关](https://github.com/1Than499/CopyBox) 与免打扰静音\r\n- **Windows 32 位适配**：原生零依赖 PE32 便携包\r\n---\r\n### 🐛 问题修复\r\n1. 修复 Win10 文件管理器搜索框与路径栏失焦问题\r\n",
            "assets": [
                {"name": "CopyBox-v5.3.0-Windows-x64-Portable.zip", "size": 2516582},
                {"name": "CopyBox-v5.3.0-Windows-x86-Portable.zip", "size": 2411724}
            ]
        }"###;

        let out_x64 = parse_github_release_json(sample, "5.2.1", false).unwrap();
        let UpdateCheckOutcome::UpdateAvailable(rel) = out_x64 else {
            panic!("expected UpdateAvailable");
        };
        assert_eq!(rel.version, "5.3.0");
        assert_eq!(rel.published_date, "2026-12-28");
        assert_eq!(
            rel.html_url,
            "https://github.com/1Than499/CopyBox/releases/tag/v5.3.0"
        );
        assert_eq!(
            rel.asset_hint.as_deref(),
            Some("CopyBox-v5.3.0-Windows-x64-Portable.zip (2.4 MB)")
        );
        assert_eq!(rel.summary_lines.len(), 6);
        assert_eq!(rel.summary_lines[0].kind, UpdateLineKind::Heading);
        assert!(rel.summary_lines[0].text.contains("本版核心更新"));
        assert_eq!(rel.summary_lines[1].kind, UpdateLineKind::Bullet);
        assert!(!rel.summary_lines[1].text.contains("**"));
        assert!(!rel.summary_lines[1].text.contains('`'));
        assert!(rel.summary_lines[2].text.contains("独立开关"));
        assert!(!rel.summary_lines[2].text.contains("https://"));

        // x86 build picks the x86 package automatically
        let out_x86 = parse_github_release_json(sample, "5.2.1", true).unwrap();
        let UpdateCheckOutcome::UpdateAvailable(rel86) = out_x86 else {
            panic!("expected UpdateAvailable for x86");
        };
        assert!(rel86.asset_hint.unwrap().contains("x86"));

        // Same version -> UpToDate
        assert_eq!(
            parse_github_release_json(sample, "5.3.0", false).unwrap(),
            UpdateCheckOutcome::UpToDate {
                latest_version: "5.3.0".to_string()
            }
        );

        // Untrusted release URL falls back safely to official GITHUB_RELEASES_URL
        assert_eq!(
            sanitize_release_url("https://evil.example.com/phish"),
            GITHUB_RELEASES_URL
        );
        assert_eq!(
            sanitize_release_url("javascript:alert(1)"),
            GITHUB_RELEASES_URL
        );
        // Prefix-bypass & path-traversal attacks MUST be blocked
        assert_eq!(
            sanitize_release_url("https://github.com/1Than499/CopyBox-Malware/releases/tag/v9.9.9"),
            GITHUB_RELEASES_URL
        );
        assert_eq!(
            sanitize_release_url("https://github.com/1Than499/CopyBox/releases/../../attacker/fake"),
            GITHUB_RELEASES_URL
        );
        assert_eq!(
            sanitize_release_url("https://github.com/1Than499/CopyBox/releases/%2e%2e/evil"),
            GITHUB_RELEASES_URL
        );
        assert_eq!(
            sanitize_release_url("https://github.com/1Than499/CopyBox/releases/tag/v5.3.0 bad"),
            GITHUB_RELEASES_URL
        );
        assert_eq!(
            sanitize_release_url(GITHUB_RELEASES_URL),
            GITHUB_RELEASES_URL
        );

        // Pre-release comparison & Markdown inline edge cases (`< 12MB`, `[修复] [#42](url)`, multiline comments)
        assert!(is_newer_version("5.3.0-rc.1", "v5.3.0"));
        assert!(!is_newer_version("5.3.0", "v5.3.0-rc.1"));
        let md = "<!--\nsecret comment\n-->\n- [修复] 修复 [#42](https://example.com) 内存 < 12MB 且延迟 <5ms\n| 项目 | 值 |\n| :-- | --: |\n| 耗时 | < 10ms |\n";
        let parsed = parse_release_summary_lines(md, 20);
        assert_eq!(parsed.len(), 3);
        assert!(!parsed.iter().any(|l| l.text.contains("secret comment")));
        assert!(parsed[0].text.contains("[修复]"));
        assert!(parsed[0].text.contains("#42"));
        assert!(parsed[0].text.contains("< 12MB"));
        assert!(parsed[0].text.contains("<5ms"));
        assert!(parsed[2].text.contains("< 10ms"));

        // `x86_64` asset name must match x64 and NEVER be mis-selected by 32-bit x86 builds!
        let sample_x86_64 = r###"{
            "tag_name": "v5.3.1",
            "html_url": "https://github.com/1Than499/CopyBox/releases/tag/v5.3.1",
            "assets": [
                {"name": "CopyBox-v5.3.1-x86_64-Portable.zip", "size": 2500000},
                {"name": "CopyBox-v5.3.1-win32-Portable.zip", "size": 2400000},
                {"name": "CopyBox-v5.3.1-arm64.zip", "size": 2400000}
            ]
        }"###;
        let UpdateCheckOutcome::UpdateAvailable(r64) =
            parse_github_release_json(sample_x86_64, "5.2.2", false).unwrap()
        else {
            panic!("expected x64 update");
        };
        assert!(r64.asset_hint.unwrap().contains("x86_64"));
        let UpdateCheckOutcome::UpdateAvailable(r32) =
            parse_github_release_json(sample_x86_64, "5.2.2", true).unwrap()
        else {
            panic!("expected x86 update");
        };
        assert!(r32.asset_hint.unwrap().contains("win32"));

        // Self-update download_url whitelist, digest parser, redirect host guard, and x86 bare exe guard
        let good_dl = "https://github.com/1Than499/CopyBox/releases/download/v5.3.0/CopyBox-v5.3.0-Windows-x64-Portable.zip";
        let good_sha = "A".repeat(64);
        let sample_dl = format!(
            r#"{{"tag_name":"v5.3.0","html_url":"https://github.com/1Than499/CopyBox/releases/tag/v5.3.0","assets":[{{"name":"CopyBox.exe","size":4900000,"browser_download_url":"https://github.com/1Than499/CopyBox/releases/download/v5.3.0/CopyBox.exe"}},{{"name":"CopyBox-v5.3.0-Windows-x64-Portable.zip","size":2500000,"browser_download_url":"{good_dl}","digest":"sha256:{good_sha}"}}]}}"#
        );
        let UpdateCheckOutcome::UpdateAvailable(rd64) =
            parse_github_release_json(&sample_dl, "5.2.4", false).unwrap()
        else {
            panic!("expected x64 download release");
        };
        assert_eq!(rd64.download_url.as_deref(), Some(good_dl));
        assert_eq!(rd64.asset_size, 2_500_000);
        assert_eq!(rd64.asset_sha256.as_deref(), Some(good_sha.to_ascii_lowercase().as_str()));
        assert!(rd64.is_zip_asset());

        // 32-bit MUST NOT pick arch-neutral bare CopyBox.exe
        let UpdateCheckOutcome::UpdateAvailable(rd32) =
            parse_github_release_json(&sample_dl, "5.2.4", true).unwrap()
        else {
            panic!("expected x86 release outcome");
        };
        assert_eq!(rd32.download_url, None);
        assert_eq!(rd32.asset_name, None);

        assert_eq!(sanitize_asset_download_url("https://evil.example/CopyBox.exe"), None);
        assert_eq!(sanitize_asset_download_url("https://github.com/1Than499/CopyBox/releases/download/v5.3.0/../evil.exe"), None);
        assert_eq!(sanitize_asset_download_url("https://github.com/1Than499/CopyBox/releases/download/v5.3.0/a.exe?x=1"), None);
        assert_eq!(parse_asset_sha256_digest(Some("sha256:short")), None);
        assert_eq!(parse_asset_sha256_digest(Some("md5:abc")), None);
        assert!(is_allowed_update_redirect_host("objects.githubusercontent.com", false));
        assert!(is_allowed_update_redirect_host("github.com", false));
        assert!(!is_allowed_update_redirect_host("127.0.0.1", false));
        assert!(is_allowed_update_redirect_host("127.0.0.1", true));
        assert!(!is_allowed_update_redirect_host("evil-github.com", false));
    }

    #[test]
    fn linux_release_asset_picker_selects_matching_arch_and_prefers_tarball() {
        let sample = r#"{
            "tag_name": "v5.3.0",
            "name": "CopyBox v5.3.0",
            "html_url": "https://github.com/1Than499/CopyBox/releases/tag/v5.3.0",
            "body": "- Added Linux WebDAV",
            "assets": [
                {"name": "CopyBox-v5.3.0-Windows-x64-Portable.zip", "size": 2500000, "browser_download_url": "https://github.com/1Than499/CopyBox/releases/download/v5.3.0/CopyBox-v5.3.0-Windows-x64-Portable.zip"},
                {"name": "CopyBox-v5.3.0-Linux-x86_64.deb", "size": 5100000, "browser_download_url": "https://github.com/1Than499/CopyBox/releases/download/v5.3.0/CopyBox-v5.3.0-Linux-x86_64.deb"},
                {"name": "CopyBox-v5.3.0-Linux-x86_64.AppImage", "size": 6200000, "browser_download_url": "https://github.com/1Than499/CopyBox/releases/download/v5.3.0/CopyBox-v5.3.0-Linux-x86_64.AppImage"},
                {"name": "CopyBox-v5.3.0-Linux-x86_64.tar.gz", "size": 4800000, "browser_download_url": "https://github.com/1Than499/CopyBox/releases/download/v5.3.0/CopyBox-v5.3.0-Linux-x86_64.tar.gz"},
                {"name": "CopyBox-v5.3.0-Linux-arm64.deb", "size": 4900000, "browser_download_url": "https://github.com/1Than499/CopyBox/releases/download/v5.3.0/CopyBox-v5.3.0-Linux-arm64.deb"}
            ]
        }"#;
        let UpdateCheckOutcome::UpdateAvailable(x64) =
            parse_github_release_json_for_linux(sample, "5.2.5", false).unwrap()
        else {
            panic!("expected x86_64 Linux update");
        };
        assert_eq!(x64.asset_name.as_deref(), Some("CopyBox-v5.3.0-Linux-x86_64.tar.gz"));
        assert!(x64.is_linux_tarball_asset());

        let UpdateCheckOutcome::UpdateAvailable(arm) =
            parse_github_release_json_for_linux(sample, "5.2.5", true).unwrap()
        else {
            panic!("expected arm64 Linux update");
        };
        assert_eq!(arm.asset_name.as_deref(), Some("CopyBox-v5.3.0-Linux-arm64.deb"));
        assert!(!arm.is_linux_tarball_asset());
    }
}
