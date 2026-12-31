use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::database::DatabaseService;
use crate::models::{now_iso_string, AppSettings, ClipboardItem, CustomTagItem, SnippetItem};
use crate::APP_VERSION;

pub fn serialize_settings_json(settings: &AppSettings) -> String {
    let mut copy = settings.clone();
    // Never export machine-bound DPAPI secret blobs into portable full-data ZIP archives.
    copy.webdav_password_protected.clear();
    copy.webdav_e2e_password_protected.clear();
    copy.sanitize();
    serde_json::to_string_pretty(&copy).unwrap_or_else(|_| "{}".to_string())
}

/// Restores portable user preferences from an imported full-data archive's `settings.json`
/// into the local `AppSettings`, while strictly preserving machine-local paths (`storage_directory`,
/// `follow_app_directory`, `portable_mode`, `start_with_windows`) and merging custom definitions
/// without wiping local unconflicted custom categories/rules/actions.
pub fn merge_imported_full_data_settings(target: &mut AppSettings, incoming: &AppSettings) {
    let local_storage_dir = target.storage_directory.clone();
    let local_follow_app_dir = target.follow_app_directory;
    let local_portable_mode = target.portable_mode;
    let local_start_with_windows = target.start_with_windows;
    let local_bg = target.custom_background_image_path.clone();
    let local_custom_cats = target.custom_categories.clone();
    let local_custom_rules = target.custom_auto_rules.clone();
    let local_custom_actions = target.custom_actions.clone();
    let local_persisted_queue_ids = target.persisted_queue_ids.clone();
    let local_webdav_enabled = target.webdav_enabled;
    let local_webdav_url = target.webdav_url.clone();
    let local_webdav_username = target.webdav_username.clone();
    let local_webdav_pwd = target.webdav_password_protected.clone();
    let local_webdav_e2e = target.webdav_e2e_password_protected.clone();
    let local_webdav_sync_snippets = target.webdav_sync_snippets;
    let local_webdav_sync_tags = target.webdav_sync_tags;
    let local_webdav_sync_settings = target.webdav_sync_settings;
    let local_webdav_sync_pinned = target.webdav_sync_pinned_items;
    let local_webdav_sync_all_history = target.webdav_sync_all_history;
    let local_webdav_sync_images = target.webdav_sync_images;
    let local_webdav_tag_filter = target.webdav_sync_tag_filter.clone();
    let local_webdav_auto_startup = target.webdav_auto_sync_on_startup;
    let local_webdav_last_sync = target.webdav_last_sync_at.clone();

    *target = incoming.clone();
    target.storage_directory = local_storage_dir;
    target.follow_app_directory = local_follow_app_dir;
    target.portable_mode = local_portable_mode;
    target.start_with_windows = local_start_with_windows;
    // Never overwrite local SQLite row IDs or machine-bound WebDAV DPAPI credentials!
    target.persisted_queue_ids = local_persisted_queue_ids;
    target.webdav_enabled = local_webdav_enabled;
    target.webdav_url = local_webdav_url;
    target.webdav_username = local_webdav_username;
    target.webdav_password_protected = local_webdav_pwd;
    target.webdav_e2e_password_protected = local_webdav_e2e;
    target.webdav_sync_snippets = local_webdav_sync_snippets;
    target.webdav_sync_tags = local_webdav_sync_tags;
    target.webdav_sync_settings = local_webdav_sync_settings;
    target.webdav_sync_pinned_items = local_webdav_sync_pinned;
    target.webdav_sync_all_history = local_webdav_sync_all_history;
    target.webdav_sync_images = local_webdav_sync_images;
    target.webdav_sync_tag_filter = local_webdav_tag_filter;
    target.webdav_auto_sync_on_startup = local_webdav_auto_startup;
    target.webdav_last_sync_at = local_webdav_last_sync;
    if target.custom_background_image_path.trim().is_empty()
        || !Path::new(&target.custom_background_image_path).exists()
    {
        target.custom_background_image_path = local_bg;
    }

    // Preserve local unconflicted custom categories, rules, and actions alongside imported ones
    for local_cc in local_custom_cats {
        if !target.custom_categories.iter().any(|c| c.id == local_cc.id) {
            target.custom_categories.push(local_cc);
        }
    }
    for local_r in local_custom_rules {
        if !target.custom_auto_rules.iter().any(|r| r.id == local_r.id) {
            target.custom_auto_rules.push(local_r);
        }
    }
    for local_a in local_custom_actions {
        if !target
            .custom_actions
            .iter()
            .any(|a| a.id == local_a.id || a.name.eq_ignore_ascii_case(&local_a.name))
        {
            target.custom_actions.push(local_a);
        }
    }
    target.sanitize();
}

pub const FULL_DATA_ARCHIVE_FORMAT: &str = "CopyBoxFullDataArchiveV1";

const MAX_ARCHIVE_BYTES: u64 = 1024 * 1024 * 1024; // 1 GiB safety cap
const MAX_SINGLE_ENTRY_BYTES: usize = 256 * 1024 * 1024; // 256 MiB per file cap

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct FullDataManifest {
    pub format: String,
    pub version: String,
    pub exported_at: String,
    pub item_count: usize,
    pub image_count: usize,
    pub snippet_count: usize,
    pub tag_count: usize,
}

#[derive(Debug, Clone, Default)]
pub struct FullDataExportReport {
    pub item_count: usize,
    pub image_count: usize,
    pub snippet_count: usize,
    pub tag_count: usize,
    pub archive_bytes: u64,
}

#[derive(Debug, Clone, Default)]
pub struct FullDataImportReport {
    pub items_added: usize,
    pub rich_items_added: usize,
    pub images_copied: usize,
    pub snippets_added: usize,
    pub tags_added: usize,
    pub imported_settings: Option<AppSettings>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
struct ReadableHistoryExport<'a> {
    version: &'a str,
    exported_at: &'a str,
    tags: &'a [CustomTagItem],
    snippets: &'a [SnippetItem],
    items: &'a [ClipboardItem],
}

// ============================================================================
// Pure Safe Rust Standard PKZIP (Method 0 Store + Table IEEE CRC-32 + UTF-8 Bit 11)
// ============================================================================

const fn build_crc32_table() -> [u32; 256] {
    let mut tbl = [0u32; 256];
    let mut i = 0usize;
    while i < 256 {
        let mut crc = i as u32;
        let mut j = 0;
        while j < 8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
            j += 1;
        }
        tbl[i] = crc;
        i += 1;
    }
    tbl
}

const CRC32_TABLE: [u32; 256] = build_crc32_table();

pub fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc = (crc >> 8) ^ CRC32_TABLE[((crc ^ b as u32) & 0xFF) as usize];
    }
    !crc
}

/// RAII temporary SQLite file guard: automatically removes the temp `.db` and any `-wal`/`-shm`/`-journal`
/// sidecars even on early `?` error returns.
struct TempDbGuard(PathBuf);

impl Drop for TempDbGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
        let base = self.0.as_os_str().to_string_lossy();
        for suffix in ["-wal", "-shm", "-journal"] {
            let _ = fs::remove_file(format!("{base}{suffix}"));
        }
    }
}

fn is_windows_reserved_stem(stem: &str) -> bool {
    let up = stem.to_ascii_uppercase();
    matches!(
        up.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

fn is_allowed_image_filename(fname: &str) -> bool {
    if fname.is_empty()
        || fname.contains(['/', '\\', ':', '\0'])
        || fname == "."
        || fname == ".."
    {
        return false;
    }
    let path = Path::new(fname);
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    if !matches!(
        ext.to_ascii_lowercase().as_str(),
        "png" | "webp" | "jpg" | "jpeg"
    ) {
        return false;
    }
    let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
        return false;
    };
    !stem.is_empty() && !is_windows_reserved_stem(stem)
}

struct ZipWrittenEntry {
    name_bytes: Vec<u8>,
    crc32: u32,
    size: u32,
    local_header_offset: u32,
}

struct ZipStoreWriter<W: Write> {
    out: W,
    offset: u64,
    entries: Vec<ZipWrittenEntry>,
}

impl<W: Write> ZipStoreWriter<W> {
    fn new(out: W) -> Self {
        Self {
            out,
            offset: 0,
            entries: Vec::new(),
        }
    }

    fn add_entry(&mut self, name: &str, data: &[u8]) -> std::io::Result<()> {
        let name_bytes = name.as_bytes();
        if name_bytes.len() > u16::MAX as usize {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "ZIP entry name too long",
            ));
        }
        let size = u32::try_from(data.len()).map_err(|_| {
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "ZIP entry exceeds 4 GiB")
        })?;
        let local_offset = u32::try_from(self.offset).map_err(|_| {
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "ZIP archive exceeds 4 GiB")
        })?;
        let crc = crc32_ieee(data);
        let flags: u16 = 0x0800; // UTF-8 filename flag (Language encoding flag EFS)

        // Local file header (30 bytes + name)
        let mut hdr = [0u8; 30];
        hdr[0..4].copy_from_slice(&0x0403_4B50u32.to_le_bytes());
        hdr[4..6].copy_from_slice(&20u16.to_le_bytes()); // version needed: 2.0
        hdr[6..8].copy_from_slice(&flags.to_le_bytes());
        hdr[8..10].copy_from_slice(&0u16.to_le_bytes()); // method 0: Store
        hdr[10..12].copy_from_slice(&0u16.to_le_bytes()); // mod time
        hdr[12..14].copy_from_slice(&0x5421u16.to_le_bytes()); // mod date
        hdr[14..18].copy_from_slice(&crc.to_le_bytes());
        hdr[18..22].copy_from_slice(&size.to_le_bytes());
        hdr[22..26].copy_from_slice(&size.to_le_bytes());
        hdr[26..28].copy_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        hdr[28..30].copy_from_slice(&0u16.to_le_bytes());

        self.out.write_all(&hdr)?;
        self.out.write_all(name_bytes)?;
        self.out.write_all(data)?;
        self.offset += 30 + name_bytes.len() as u64 + data.len() as u64;

        self.entries.push(ZipWrittenEntry {
            name_bytes: name_bytes.to_vec(),
            crc32: crc,
            size,
            local_header_offset: local_offset,
        });
        Ok(())
    }

    fn finish(mut self) -> std::io::Result<u64> {
        let cd_offset = u32::try_from(self.offset).map_err(|_| {
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "ZIP archive exceeds 4 GiB")
        })?;
        let cd_start = self.offset;
        let flags: u16 = 0x0800;

        for e in &self.entries {
            let mut cd = [0u8; 46];
            cd[0..4].copy_from_slice(&0x0201_4B50u32.to_le_bytes());
            cd[4..6].copy_from_slice(&20u16.to_le_bytes()); // version made by
            cd[6..8].copy_from_slice(&20u16.to_le_bytes()); // version needed
            cd[8..10].copy_from_slice(&flags.to_le_bytes());
            cd[10..12].copy_from_slice(&0u16.to_le_bytes()); // method 0: Store
            cd[12..14].copy_from_slice(&0u16.to_le_bytes());
            cd[14..16].copy_from_slice(&0x5421u16.to_le_bytes());
            cd[16..20].copy_from_slice(&e.crc32.to_le_bytes());
            cd[20..24].copy_from_slice(&e.size.to_le_bytes());
            cd[24..28].copy_from_slice(&e.size.to_le_bytes());
            cd[28..30].copy_from_slice(&(e.name_bytes.len() as u16).to_le_bytes());
            cd[30..32].copy_from_slice(&0u16.to_le_bytes()); // extra len
            cd[32..34].copy_from_slice(&0u16.to_le_bytes()); // comment len
            cd[34..36].copy_from_slice(&0u16.to_le_bytes()); // disk start
            cd[36..38].copy_from_slice(&0u16.to_le_bytes()); // internal attrs
            cd[38..42].copy_from_slice(&0u32.to_le_bytes()); // external attrs
            cd[42..46].copy_from_slice(&e.local_header_offset.to_le_bytes());

            self.out.write_all(&cd)?;
            self.out.write_all(&e.name_bytes)?;
            self.offset += 46 + e.name_bytes.len() as u64;
        }

        let cd_size = u32::try_from(self.offset - cd_start).map_err(|_| {
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "Central directory too large")
        })?;
        let count = u16::try_from(self.entries.len()).map_err(|_| {
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "Too many ZIP entries")
        })?;

        let mut eocd = [0u8; 22];
        eocd[0..4].copy_from_slice(&0x0605_4B50u32.to_le_bytes());
        eocd[4..6].copy_from_slice(&0u16.to_le_bytes());
        eocd[6..8].copy_from_slice(&0u16.to_le_bytes());
        eocd[8..10].copy_from_slice(&count.to_le_bytes());
        eocd[10..12].copy_from_slice(&count.to_le_bytes());
        eocd[12..16].copy_from_slice(&cd_size.to_le_bytes());
        eocd[16..20].copy_from_slice(&cd_offset.to_le_bytes());
        eocd[20..22].copy_from_slice(&0u16.to_le_bytes());

        self.out.write_all(&eocd)?;
        self.out.flush()?;
        self.offset += 22;
        Ok(self.offset)
    }
}

fn is_safe_archive_path(name: &str) -> bool {
    if name.is_empty()
        || name.starts_with('/')
        || name.starts_with('\\')
        || name.contains(':')
        || name.contains('\0')
    {
        return false;
    }
    for seg in name.split(['/', '\\']) {
        if seg == ".." || seg == "." || seg.is_empty() {
            return false;
        }
    }
    true
}

fn read_u16_le(buf: &[u8], off: usize) -> Option<u16> {
    let end = off.checked_add(2)?;
    let s = buf.get(off..end)?;
    Some(u16::from_le_bytes([s[0], s[1]]))
}

fn read_u32_le(buf: &[u8], off: usize) -> Option<u32> {
    let end = off.checked_add(4)?;
    let s = buf.get(off..end)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// Zero-copy reads and CRC-verifies all Method-0 (Store) entries from a standard PKZIP archive.
/// Enforces strict ZipSlip path safety, unique local-header offsets (blocks overlapping-offset
/// Zip Bombs), per-entry caps, and cumulative total uncompressed byte limit.
fn read_zip_store_entries<'a>(bytes: &'a [u8]) -> Result<HashMap<String, &'a [u8]>, String> {
    if bytes.len() < 22 {
        return Err("Archive is too small to be a valid ZIP file".to_string());
    }
    // Locate EOCD signature scanning backward up to 64 KiB + 22 bytes
    let min_pos = bytes.len().saturating_sub(65_557);
    let mut eocd_pos = None;
    let mut pos = bytes.len() - 22;
    loop {
        if read_u32_le(bytes, pos) == Some(0x0605_4B50) {
            let comment_len = read_u16_le(bytes, pos + 20).unwrap_or(0) as usize;
            if pos + 22 + comment_len == bytes.len() {
                eocd_pos = Some(pos);
                break;
            }
        }
        if pos == min_pos {
            break;
        }
        pos -= 1;
    }
    let eocd_pos = eocd_pos.ok_or_else(|| "Invalid ZIP archive (missing EOCD)".to_string())?;
    let total_entries = read_u16_le(bytes, eocd_pos + 10).unwrap_or(0) as usize;
    let cd_size = read_u32_le(bytes, eocd_pos + 12).unwrap_or(0) as usize;
    let cd_offset = read_u32_le(bytes, eocd_pos + 16).unwrap_or(0) as usize;

    let cd_end = cd_offset
        .checked_add(cd_size)
        .ok_or_else(|| "Corrupt ZIP central directory offset".to_string())?;
    if cd_end > eocd_pos {
        return Err("Corrupt ZIP central directory bounds".to_string());
    }

    let mut map: HashMap<String, &'a [u8]> = HashMap::with_capacity(total_entries.min(4096));
    let mut seen_offsets: HashSet<usize> = HashSet::with_capacity(total_entries.min(4096));
    let mut occupied_spans: Vec<(usize, usize)> = Vec::with_capacity(total_entries.min(4096));
    let mut total_uncomp: u64 = 0;
    let mut cur = cd_offset;
    for _ in 0..total_entries {
        if cur.checked_add(46).is_none_or(|e| e > cd_end)
            || read_u32_le(bytes, cur) != Some(0x0201_4B50)
        {
            return Err("Corrupt ZIP central directory entry".to_string());
        }
        let method = read_u16_le(bytes, cur + 10).unwrap_or(0);
        if method != 0 {
            return Err(format!(
                "Unsupported ZIP compression method ({method}); please select an archive exported by CopyBox"
            ));
        }
        let expected_crc = read_u32_le(bytes, cur + 16).unwrap_or(0);
        let comp_size = read_u32_le(bytes, cur + 20).unwrap_or(0) as usize;
        let uncomp_size = read_u32_le(bytes, cur + 24).unwrap_or(0) as usize;
        let name_len = read_u16_le(bytes, cur + 28).unwrap_or(0) as usize;
        let extra_len = read_u16_le(bytes, cur + 30).unwrap_or(0) as usize;
        let comment_len = read_u16_le(bytes, cur + 32).unwrap_or(0) as usize;
        let local_off = read_u32_le(bytes, cur + 42).unwrap_or(0) as usize;

        if comp_size != uncomp_size || uncomp_size > MAX_SINGLE_ENTRY_BYTES {
            return Err("ZIP entry size invalid or exceeds safety limit".to_string());
        }
        total_uncomp = total_uncomp.saturating_add(uncomp_size as u64);
        if total_uncomp > MAX_ARCHIVE_BYTES {
            return Err("ZIP total uncompressed size exceeds 1 GiB safety limit".to_string());
        }
        if !seen_offsets.insert(local_off) {
            return Err("Overlapping ZIP local file header rejected".to_string());
        }
        let name_end = cur
            .checked_add(46)
            .and_then(|v| v.checked_add(name_len))
            .ok_or_else(|| "Corrupt ZIP entry name".to_string())?;
        if name_end > cd_end {
            return Err("ZIP entry name out of bounds".to_string());
        }
        let raw_name = std::str::from_utf8(&bytes[cur + 46..name_end])
            .map_err(|_| "Non-UTF8 ZIP entry name".to_string())?;
        let norm_name = raw_name.replace('\\', "/");
        if !is_safe_archive_path(&norm_name) {
            return Err(format!("Unsafe archive path rejected: {raw_name}"));
        }

        // Parse local file header and verify payload + CRC-32 (checked_add prevents 32-bit wrap!)
        if local_off.checked_add(30).is_none_or(|e| e > bytes.len())
            || read_u32_le(bytes, local_off) != Some(0x0403_4B50)
        {
            return Err("Corrupt ZIP local file header".to_string());
        }
        let lh_name_len = read_u16_le(bytes, local_off + 26).unwrap_or(0) as usize;
        let lh_extra_len = read_u16_le(bytes, local_off + 28).unwrap_or(0) as usize;
        let data_start = local_off
            .checked_add(30)
            .and_then(|v| v.checked_add(lh_name_len))
            .and_then(|v| v.checked_add(lh_extra_len))
            .ok_or_else(|| "Corrupt ZIP local header offset".to_string())?;
        let data_end = data_start
            .checked_add(comp_size)
            .ok_or_else(|| "Corrupt ZIP data span".to_string())?;
        if data_end > bytes.len() {
            return Err("ZIP entry payload truncated".to_string());
        }
        occupied_spans.push((local_off, data_end));
        let payload = &bytes[data_start..data_end];
        if crc32_ieee(payload) != expected_crc {
            return Err(format!("CRC-32 checksum mismatch for {norm_name}"));
        }
        map.insert(norm_name, payload);

        cur = name_end
            .checked_add(extra_len)
            .and_then(|v| v.checked_add(comment_len))
            .ok_or_else(|| "Corrupt ZIP central directory stride".to_string())?;
    }
    // Verify no two entry byte spans [local_off, data_end) overlap (blocks nested Zip-Bomb reuse)
    occupied_spans.sort_unstable_by_key(|&(start, _)| start);
    for w in occupied_spans.windows(2) {
        if w[0].1 > w[1].0 {
            return Err("Overlapping ZIP entry byte range rejected".to_string());
        }
    }
    Ok(map)
}

fn read_file_delete_safe(path: &Path, max_bytes: u64) -> std::io::Result<Vec<u8>> {
    #[cfg(windows)]
    let f = {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_ALL: u32 = 0x0000_0001 | 0x0000_0002 | 0x0000_0004;
        fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_ALL)
            .open(path)?
    };
    #[cfg(not(windows))]
    let f = fs::File::open(path)?;

    let len = f.metadata()?.len();
    if len > max_bytes {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "File exceeds safety limit",
        ));
    }
    let cap = usize::try_from(len).map_err(|_| {
        std::io::Error::new(
            std::io::ErrorKind::OutOfMemory,
            "Archive too large for process address space",
        )
    })?;
    let mut buf = Vec::new();
    buf.try_reserve_exact(cap).map_err(|_| {
        std::io::Error::new(
            std::io::ErrorKind::OutOfMemory,
            "Insufficient contiguous memory to read archive",
        )
    })?;
    f.take(max_bytes).read_to_end(&mut buf)?;
    Ok(buf)
}

fn push_csv_escaped_field(out: &mut String, raw: &str) {
    if !raw.contains([',', '"', '\r', '\n']) {
        out.push_str(raw);
    } else {
        out.push('"');
        for ch in raw.chars() {
            if ch == '"' {
                out.push('"');
            }
            out.push(ch);
        }
        out.push('"');
    }
}

fn build_readable_csv(items: &[ClipboardItem]) -> Vec<u8> {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(items.len() * 96 + 128);
    // UTF-8 BOM so Microsoft Excel & WPS Spreadsheets open CJK text cleanly on double-click
    out.push('\u{FEFF}');
    out.push_str("Id,Type,CreatedAt,Pinned,Tag,SourceApp,Summary,Content,OcrText\r\n");
    for it in items {
        let _ = write!(out, "{},", it.id);
        push_csv_escaped_field(&mut out, &it.item_type);
        out.push(',');
        push_csv_escaped_field(&mut out, &it.created_at);
        out.push_str(if it.is_pinned { ",1," } else { ",0," });
        push_csv_escaped_field(&mut out, &it.custom_tag);
        out.push(',');
        push_csv_escaped_field(&mut out, &it.source_app);
        out.push(',');
        push_csv_escaped_field(&mut out, &it.summary);
        out.push(',');
        push_csv_escaped_field(&mut out, &it.content);
        out.push(',');
        push_csv_escaped_field(&mut out, &it.ocr_text);
        out.push_str("\r\n");
    }
    out.into_bytes()
}

fn collect_referenced_image_filenames(
    storage_dir: &Path,
    items: &[ClipboardItem],
    snippets: &[SnippetItem],
) -> Vec<(String, PathBuf)> {
    let images_dir = storage_dir.join("images");
    let mut seen: HashSet<String> = HashSet::new();
    let mut files: Vec<(String, PathBuf)> = Vec::new();

    let mut try_push = |rel: &str| {
        let trimmed = rel.trim();
        let lower = trimmed.to_ascii_lowercase();
        if let Some(rest) = lower
            .strip_prefix("images\\")
            .or_else(|| lower.strip_prefix("images/"))
        {
            let orig_name = &trimmed[trimmed.len() - rest.len()..];
            if !orig_name.contains(['/', '\\', ':', '\0'])
                && orig_name != "."
                && orig_name != ".."
                && !orig_name.is_empty()
            {
                let key = orig_name.to_ascii_lowercase();
                if seen.insert(key) {
                    let full = images_dir.join(orig_name);
                    if full.is_file() {
                        files.push((orig_name.to_string(), full));
                    }
                }
            }
        }
    };

    for it in items {
        if it.is_image() {
            try_push(&it.content);
        }
    }
    for sn in snippets {
        if sn.is_image() {
            try_push(&sn.content);
        }
    }
    files
}

/// Exports the COMPLETE CopyBox data package into a standard portable `.zip` archive:
/// - `copybox_data_manifest.json` (version & counts)
/// - `clipboard.db` (hot WAL-consistent SQLite snapshot via `VACUUM INTO`, incl. rich formats)
/// - `settings.json` (current user settings)
/// - `images/<file>` (all referenced screenshots/images losslessly)
/// - `readable/clipboard_history.json` & `readable/clipboard_history.csv` (UTF-8 BOM Excel-ready)
/// Safe to execute on a background worker thread!
pub fn export_full_data_archive(
    dest_zip: &Path,
    db: &DatabaseService,
    settings_json: &str,
) -> Result<FullDataExportReport, String> {
    let storage_dir = db.storage_dir();
    let exported_at = now_iso_string();

    // 1. Hot WAL-consistent SQLite snapshot FIRST (off-mutex via WAL concurrent reader),
    //    protected by TempDbGuard so early error returns never leak temp files.
    let tmp_db = TempDbGuard(std::env::temp_dir().join(format!(
        "copybox_snap_{}_{}.db",
        std::process::id(),
        Uuid::new_v4().simple()
    )));
    db.create_consistent_snapshot(&tmp_db.0)
        .map_err(|e| format!("Failed to snapshot database: {e}"))?;

    // Read items/snippets/tags directly from the consistent point-in-time snapshot DB so
    // `clipboard.db`, `readable/*.json`, `readable/*.csv`, and `manifest` match 100% atomically!
    let (items, snippets, tags) = DatabaseService::read_snapshot_export_bundle(&tmp_db.0, &storage_dir)
        .map_err(|e| format!("Failed to read database snapshot contents: {e}"))?;
    let image_files = collect_referenced_image_filenames(&storage_dir, &items, &snippets);

    let db_bytes = read_file_delete_safe(&tmp_db.0, MAX_SINGLE_ENTRY_BYTES as u64)
        .map_err(|e| format!("Failed to read database snapshot: {e}"))?;
    drop(tmp_db);

    let readable_json = serde_json::to_vec_pretty(&ReadableHistoryExport {
        version: APP_VERSION,
        exported_at: &exported_at,
        tags: &tags,
        snippets: &snippets,
        items: &items,
    })
    .map_err(|e| format!("Failed to serialize readable JSON: {e}"))?;
    let readable_csv = build_readable_csv(&items);
    let item_count = items.len();
    let snippet_count = snippets.len();
    let tag_count = tags.len();
    drop(items);
    drop(snippets);
    drop(tags);

    if let Some(parent) = dest_zip.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp_zip = dest_zip.with_extension(format!(
        "{}.{}.cbzip.tmp",
        std::process::id(),
        Uuid::new_v4().simple()
    ));

    // Stream each image one at a time directly into the ZIP writer (zero bulk image RAM buffer!)
    // and write manifest at the end with exact image_count while enforcing MAX_ARCHIVE_BYTES.
    let mut actual_images_written = 0usize;
    let write_res: std::io::Result<u64> = (|| {
        let file = fs::File::create(&tmp_zip)?;
        let buf = std::io::BufWriter::with_capacity(64 * 1024, file);
        let mut zw = ZipStoreWriter::new(buf);
        let mut est_total: u64 = (db_bytes.len()
            + settings_json.len()
            + readable_json.len()
            + readable_csv.len()
            + 64 * 1024) as u64;
        if est_total > MAX_ARCHIVE_BYTES {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "Export data exceeds 1 GiB archive safety limit",
            ));
        }

        zw.add_entry("clipboard.db", &db_bytes)?;
        zw.add_entry("settings.json", settings_json.as_bytes())?;
        zw.add_entry("readable/clipboard_history.json", &readable_json)?;
        zw.add_entry("readable/clipboard_history.csv", &readable_csv)?;

        for (fname, full_path) in &image_files {
            if !is_allowed_image_filename(fname) {
                continue;
            }
            if let Ok(img_bytes) = read_file_delete_safe(full_path, 64 * 1024 * 1024) {
                if !img_bytes.is_empty() {
                    let next_total = est_total.saturating_add(img_bytes.len() as u64 + 128);
                    if next_total > MAX_ARCHIVE_BYTES {
                        return Err(std::io::Error::new(
                            std::io::ErrorKind::InvalidData,
                            "Total archive size exceeds 1 GiB import safety limit",
                        ));
                    }
                    est_total = next_total;
                    zw.add_entry(&format!("images/{fname}"), &img_bytes)?;
                    actual_images_written += 1;
                }
            }
        }

        let manifest = FullDataManifest {
            format: FULL_DATA_ARCHIVE_FORMAT.to_string(),
            version: APP_VERSION.to_string(),
            exported_at: exported_at.clone(),
            item_count,
            image_count: actual_images_written,
            snippet_count,
            tag_count,
        };
        let manifest_bytes = serde_json::to_vec_pretty(&manifest).map_err(|e| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("Failed to serialize manifest: {e}"),
            )
        })?;
        zw.add_entry("copybox_data_manifest.json", &manifest_bytes)?;
        zw.finish()
    })();

    let archive_bytes = match write_res {
        Ok(sz) => sz,
        Err(e) => {
            let _ = fs::remove_file(&tmp_zip);
            return Err(format!("Failed to write ZIP archive: {e}"));
        }
    };

    if fs::rename(&tmp_zip, dest_zip).is_err() {
        let copy_res = fs::copy(&tmp_zip, dest_zip);
        let _ = fs::remove_file(&tmp_zip);
        copy_res.map_err(|e| format!("Failed to finalize ZIP file: {e}"))?;
    }

    Ok(FullDataExportReport {
        item_count,
        image_count: actual_images_written,
        snippet_count,
        tag_count,
        archive_bytes,
    })
}

/// Imports a CopyBox full-data `.zip` archive non-destructively into the live `DatabaseService`:
/// - Verifies ZIP structure, CRC-32 checksums, manifest format, non-overlapping offsets, and ZipSlip safety
/// - Stages `clipboard.db` first and extracts ONLY referenced, extension-whitelisted image assets
/// - Merges clipboard history (including rich formats), custom tags, and snippets (dedup by SHA-256)
/// Safe to execute on a background worker thread!
pub fn import_full_data_archive(
    src_zip: &Path,
    db: &DatabaseService,
) -> Result<FullDataImportReport, String> {
    let raw_zip = read_file_delete_safe(src_zip, MAX_ARCHIVE_BYTES)
        .map_err(|e| format!("Failed to read archive: {e}"))?;
    let entries = read_zip_store_entries(&raw_zip)?;

    let manifest_raw = entries
        .get("copybox_data_manifest.json")
        .copied()
        .ok_or_else(|| "Not a CopyBox full data archive (missing manifest)".to_string())?;
    let manifest: FullDataManifest = serde_json::from_slice(manifest_raw)
        .map_err(|e| format!("Invalid archive manifest: {e}"))?;
    if manifest.format != FULL_DATA_ARCHIVE_FORMAT {
        return Err(format!("Unsupported archive format: {}", manifest.format));
    }

    let db_raw = entries
        .get("clipboard.db")
        .copied()
        .ok_or_else(|| "Archive missing clipboard.db".to_string())?;
    if db_raw.len() < 100 || &db_raw[0..16] != b"SQLite format 3\0" {
        return Err("Archive clipboard.db is not a valid SQLite database".to_string());
    }

    // 1. Stage snapshot DB under RAII TempDbGuard and inspect its genuine referenced image set
    let tmp_db = TempDbGuard(std::env::temp_dir().join(format!(
        "copybox_imp_{}_{}.db",
        std::process::id(),
        Uuid::new_v4().simple()
    )));
    fs::write(&tmp_db.0, db_raw).map_err(|e| format!("Failed to stage snapshot DB: {e}"))?;
    let referenced_imgs: HashSet<String> =
        DatabaseService::list_snapshot_referenced_image_names(&tmp_db.0)
            .map_err(|e| format!("Failed to inspect snapshot image references: {e}"))?
            .into_iter()
            .map(|n| n.to_ascii_lowercase())
            .collect();

    // 2. Copy ONLY referenced, extension-whitelisted image assets into storage_dir/images/
    let images_dir = db.storage_dir().join("images");
    let _ = fs::create_dir_all(&images_dir);
    let mut images_copied = 0usize;
    for (entry_name, payload) in &entries {
        if let Some(fname) = entry_name.strip_prefix("images/") {
            if !is_allowed_image_filename(fname)
                || !referenced_imgs.contains(&fname.to_ascii_lowercase())
            {
                continue;
            }
            let dest = images_dir.join(fname);
            if !dest.exists() && !payload.is_empty() {
                let tmp = images_dir.join(format!("{}.{}.tmp", fname, std::process::id()));
                let ok = if fs::write(&tmp, payload).is_ok() {
                    if fs::rename(&tmp, &dest).is_ok() {
                        true
                    } else {
                        let _ = fs::remove_file(&tmp);
                        dest.exists() || fs::write(&dest, payload).is_ok()
                    }
                } else {
                    let _ = fs::remove_file(&tmp);
                    false
                };
                if ok {
                    images_copied += 1;
                }
            }
        }
    }

    // Parse optional settings.json before dropping archive buffer so portable preferences
    // (custom categories, minimal rail pins, 14 toolbar buttons, theme, hotkeys, rules) restore cleanly!
    let imported_settings: Option<AppSettings> = entries.get("settings.json").and_then(|raw| {
        let text = std::str::from_utf8(raw).ok()?.trim_start_matches('\u{feff}').trim();
        if text.is_empty() || text == "{}" {
            return None;
        }
        let mut val = serde_json::from_str::<serde_json::Value>(text).ok()?;
        crate::settings::strip_json_nulls_recursive(&mut val);
        let mut parsed = serde_json::from_value::<AppSettings>(val).ok()?;
        parsed.sanitize();
        Some(parsed)
    });

    // Drop zip buffer BEFORE DB merge to release bulk RAM early!
    drop(entries);
    drop(raw_zip);

    // 3. Merge non-destructively into live DB (TempDbGuard auto-cleans tmp_db on exit/error)
    let counts = db
        .merge_full_data_snapshot(&tmp_db.0)
        .map_err(|e| format!("Failed to merge database snapshot: {e}"))?;

    Ok(FullDataImportReport {
        items_added: counts.items_added,
        rich_items_added: counts.rich_items_added,
        images_copied,
        snippets_added: counts.snippets_added,
        tags_added: counts.tags_added,
        imported_settings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{RichFormatPayload, RICH_FORMAT_NAME_HTML};

    fn tmp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "copybox_fulldata_{tag}_{}",
            Uuid::new_v4().simple()
        ));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn test_full_data_zip_export_import_roundtrip_images_rich_snippets_and_security() {
        let src_dir = tmp_dir("src");
        let dst_dir = tmp_dir("dst");
        let db1 = DatabaseService::open(&src_dir).unwrap();
        db1.clear_all().unwrap();

        // Seed tag, text+rich item, image item (with real PNG file), and snippet
        db1.add_custom_tag("项目资料", "#").unwrap();
        let mut rich_item = ClipboardItem {
            item_type: "Text".to_string(),
            content: "2026 Q4 季度汇报，含\"逗号\"与换行\n第二行".to_string(),
            summary: "2026 Q4 季度汇报".to_string(),
            source_app: "WPS Writer".to_string(),
            source_process: "wps.exe".to_string(),
            is_pinned: true,
            custom_tag: "项目资料".to_string(),
            sha256: "sha_rich_full_1".to_string(),
            pending_rich_formats: vec![RichFormatPayload {
                format_name: RICH_FORMAT_NAME_HTML.to_string(),
                raw_bytes: b"<html><body><b>2026 Q4</b></body></html>".to_vec(),
            }],
            ..Default::default()
        };
        db1.insert_item(&mut rich_item).unwrap();

        let img_dir = src_dir.join("images");
        fs::create_dir_all(&img_dir).unwrap();
        let img_name = format!("{}.png", "a".repeat(64));
        let fake_png = b"\x89PNG\r\n\x1a\nfake-png-bytes-for-zip-test".to_vec();
        fs::write(img_dir.join(&img_name), &fake_png).unwrap();
        let mut img_item = ClipboardItem {
            item_type: "Image".to_string(),
            content: format!("images\\{img_name}"),
            summary: "[截图/图片] 320 × 240 px".to_string(),
            source_app: "Snipaste".to_string(),
            source_process: "Snipaste.exe".to_string(),
            sha256: "sha_img_full_1".to_string(),
            ..Default::default()
        };
        db1.insert_item(&mut img_item).unwrap();

        let mut snip = SnippetItem {
            title: "发票抬头".to_string(),
            content: "北京示例科技有限公司 91110000123456789X".to_string(),
            folder: "财务".to_string(),
            shortcut_alias: "fp".to_string(),
            is_pinned: true,
            ..Default::default()
        };
        db1.insert_snippet(&mut snip).unwrap();

        let zip_path = src_dir.join("CopyBox-FullData-Test.zip");
        let exp = export_full_data_archive(&zip_path, &db1, r#"{"ThemeMode":"Dark"}"#)
            .expect("export full data zip");
        assert_eq!(exp.item_count, 2);
        assert_eq!(exp.image_count, 1);
        assert_eq!(exp.snippet_count, 1);
        assert_eq!(exp.tag_count, 1);
        assert!(exp.archive_bytes > 200);

        // Verify readable UTF-8 BOM CSV & JSON exist inside the ZIP
        let raw_zip = fs::read(&zip_path).unwrap();
        let entries = read_zip_store_entries(&raw_zip).unwrap();
        let csv_bytes = entries.get("readable/clipboard_history.csv").unwrap();
        assert_eq!(&csv_bytes[0..3], b"\xEF\xBB\xBF", "CSV must start with UTF-8 BOM");
        let csv_str = std::str::from_utf8(&csv_bytes[3..]).unwrap();
        assert!(csv_str.contains("2026 Q4 季度汇报"));
        assert!(entries.contains_key("readable/clipboard_history.json"));
        assert!(entries.contains_key("settings.json"));
        assert_eq!(
            entries.get(&format!("images/{img_name}")).copied(),
            Some(fake_png.as_slice())
        );

        // Import into a brand-new empty DB and verify lossless restoration of items, images, rich formats & snippets!
        let db2 = DatabaseService::open(&dst_dir).unwrap();
        db2.clear_all().unwrap();
        let imp = import_full_data_archive(&zip_path, &db2).expect("import full data zip");
        assert_eq!(imp.items_added, 2);
        assert_eq!(imp.rich_items_added, 1);
        assert_eq!(imp.images_copied, 1);
        assert_eq!(imp.snippets_added, 1);
        assert_eq!(imp.tags_added, 1);

        // Imported image file exists on disk with exact bytes
        assert_eq!(fs::read(dst_dir.join("images").join(&img_name)).unwrap(), fake_png);

        // Imported rich item retains its rich HTML payload & pin/tag state!
        let restored = db2.get_recent_items("2026 Q4", "all", 10).unwrap();
        assert_eq!(restored.len(), 1);
        assert!(restored[0].is_pinned);
        assert_eq!(restored[0].custom_tag, "项目资料");
        assert!(restored[0].has_rich_formats());
        let rfs = db2.get_item_rich_formats(restored[0].id).unwrap();
        assert_eq!(rfs.len(), 1);
        assert_eq!(rfs[0].raw_bytes, b"<html><body><b>2026 Q4</b></body></html>");

        // Re-importing the exact same archive deduplicates cleanly (0 duplicate items/images/snippets)
        let imp2 = import_full_data_archive(&zip_path, &db2).expect("re-import dedup");
        assert_eq!(imp2.items_added, 0);
        assert_eq!(imp2.images_copied, 0);
        assert_eq!(imp2.snippets_added, 0);

        // Security: ZipSlip path traversal MUST be rejected!
        let mut evil_buf = Vec::new();
        {
            let mut zw = ZipStoreWriter::new(&mut evil_buf);
            zw.add_entry("../evil.txt", b"pwned").unwrap();
            zw.finish().unwrap();
        }
        assert!(read_zip_store_entries(&evil_buf).is_err());

        // Security: corrupted CRC-32 byte MUST be rejected!
        let mut corrupt_zip = raw_zip.clone();
        if let Some(pos) = corrupt_zip.windows(8).position(|w| w == b"fake-png") {
            corrupt_zip[pos] ^= 0xFF;
        }
        assert!(read_zip_store_entries(&corrupt_zip).is_err());

        drop(db1);
        drop(db2);
        let _ = fs::remove_dir_all(&src_dir);
        let _ = fs::remove_dir_all(&dst_dir);
    }

    #[test]
    fn test_v521_audit_zip_bomb_image_whitelist_null_legacy_merge_and_url_category() {
        use crate::models::{CustomCategoryDef, CUSTOM_CATEGORY_PREFIX};

        // 1. Overlapping local_header_offset Zip Bomb MUST be rejected
        let mut bomb_zip = Vec::new();
        {
            let mut zw = ZipStoreWriter::new(&mut bomb_zip);
            zw.add_entry("a.txt", b"hello-world").unwrap();
            zw.add_entry("b.txt", b"hello-world").unwrap();
            zw.finish().unwrap();
        }
        // Patch the second central directory entry's local_header_offset (at CD+42) to point to 0
        let eocd_pos = bomb_zip.len() - 22;
        let cd_off = u32::from_le_bytes(bomb_zip[eocd_pos + 16..eocd_pos + 20].try_into().unwrap())
            as usize;
        let first_name_len =
            u16::from_le_bytes(bomb_zip[cd_off + 28..cd_off + 30].try_into().unwrap()) as usize;
        let second_cd = cd_off + 46 + first_name_len;
        assert_eq!(&bomb_zip[second_cd..second_cd + 4], b"PK\x01\x02");
        bomb_zip[second_cd + 42..second_cd + 46].copy_from_slice(&0u32.to_le_bytes());
        assert!(
            read_zip_store_entries(&bomb_zip).is_err(),
            "duplicate local_header_offset Zip Bomb must be rejected"
        );

        // 2. Image filename whitelist & reserved Windows device names
        assert!(is_allowed_image_filename("a1b2c3.png"));
        assert!(is_allowed_image_filename("photo.WEBP"));
        assert!(!is_allowed_image_filename("malware.exe"));
        assert!(!is_allowed_image_filename("script.bat"));
        assert!(!is_allowed_image_filename("CON.png"));
        assert!(!is_allowed_image_filename("nul.jpg"));
        assert!(!is_allowed_image_filename("..\\evil.png"));

        // 3. Legacy SQLite snapshot with NULL optional columns & empty Sha256 merges cleanly,
        //    preserves relative order BELOW existing newer rows, and ignores unreferenced/exe files!
        let work_dir = std::env::temp_dir().join(format!(
            "cb_v521_audit_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let dst_dir = work_dir.join("dst");
        fs::create_dir_all(&dst_dir).unwrap();
        let db = DatabaseService::open(&dst_dir).unwrap();
        db.clear_all().unwrap();

        let mut existing = ClipboardItem {
            item_type: "Text".to_string(),
            content: "Today newest item".to_string(),
            summary: "Today newest item".to_string(),
            sha256: "today-newest-hash".to_string(),
            ..Default::default()
        };
        db.insert_item(&mut existing).unwrap();

        // Build legacy snapshot DB with NULL columns + an unreferenced & exe file in ZIP
        let snap_path = work_dir.join("legacy.db");
        {
            let conn = rusqlite::Connection::open(&snap_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE ClipboardItems (
                    Id INTEGER PRIMARY KEY AUTOINCREMENT,
                    ItemType TEXT NOT NULL,
                    Content TEXT NOT NULL,
                    Summary TEXT,
                    SourceApp TEXT,
                    SourceProcess TEXT,
                    CreatedAt TEXT,
                    IsPinned INTEGER DEFAULT 0,
                    Sha256 TEXT,
                    CharCount INTEGER DEFAULT 0,
                    CustomTag TEXT,
                    OcrText TEXT,
                    SortOrder INTEGER DEFAULT 0
                );",
            )
            .unwrap();
            conn.execute(
                "INSERT INTO ClipboardItems (ItemType, Content, Summary, SourceApp, SourceProcess, CreatedAt, IsPinned, Sha256, CharCount, CustomTag, OcrText, SortOrder)
                 VALUES ('Text', '\nhttps://copybox.example/v521\r\n', NULL, NULL, NULL, NULL, 0, NULL, 28, NULL, NULL, 200)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO ClipboardItems (ItemType, Content, Summary, SourceApp, SourceProcess, CreatedAt, IsPinned, Sha256, CharCount, CustomTag, OcrText, SortOrder)
                 VALUES ('Image', 'images\\ref_ok.png', NULL, NULL, NULL, NULL, 0, '', 12, NULL, NULL, 100)",
                [],
            )
            .unwrap();
        }
        let snap_bytes = fs::read(&snap_path).unwrap();
        let manifest_bytes = serde_json::to_vec(&FullDataManifest {
            format: FULL_DATA_ARCHIVE_FORMAT.to_string(),
            version: APP_VERSION.to_string(),
            exported_at: now_iso_string(),
            item_count: 2,
            image_count: 1,
            snippet_count: 0,
            tag_count: 0,
        })
        .unwrap();
        let zip_path = work_dir.join("legacy_full.zip");
        {
            let mut zf = fs::File::create(&zip_path).unwrap();
            let mut zw = ZipStoreWriter::new(&mut zf);
            zw.add_entry("copybox_data_manifest.json", &manifest_bytes)
                .unwrap();
            zw.add_entry("clipboard.db", &snap_bytes).unwrap();
            zw.add_entry("images/ref_ok.png", b"\x89PNG\r\n\x1a\nref")
                .unwrap();
            zw.add_entry("images/orphan_unused.png", b"\x89PNG\r\n\x1a\norphan")
                .unwrap();
            zw.add_entry("images/payload.exe", b"MZ-evil").unwrap();
            zw.finish().unwrap();
        }

        let imp1 = import_full_data_archive(&zip_path, &db).expect("legacy NULL merge must succeed");
        assert_eq!(imp1.items_added, 2);
        assert_eq!(imp1.images_copied, 1);
        assert!(dst_dir.join("images").join("ref_ok.png").exists());
        assert!(!dst_dir.join("images").join("orphan_unused.png").exists());
        assert!(!dst_dir.join("images").join("payload.exe").exists());

        // Existing today's item MUST remain at the top ahead of merged older items,
        // and source relative ordering (SortOrder 200 before 100) MUST be preserved!
        let all = db.get_recent_items("", "all", 20).unwrap();
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].content, "Today newest item");
        assert!(all[1].content.contains("https://copybox.example/v521"));
        assert_eq!(all[2].content, "images\\ref_ok.png");

        // Re-importing NULL/empty-Sha256 archive MUST deduplicate cleanly!
        let imp2 = import_full_data_archive(&zip_path, &db).expect("re-import dedup");
        assert_eq!(imp2.items_added, 0);

        // 4. Legacy URL with surrounding CR/LF appears in "link" and NOT in "text" (never vanishes!)
        let links = db.get_recent_items("", "link", 20).unwrap();
        assert_eq!(links.len(), 1);
        assert!(links[0].content.contains("https://copybox.example/v521"));
        let texts = db.get_recent_items("", "text", 20).unwrap();
        assert_eq!(texts.len(), 1);
        assert_eq!(texts[0].content, "Today newest item");

        // 5. CompiledCustomCategory parity & composite Emoji rail_glyph preservation
        let cc = CustomCategoryDef {
            id: "work".to_string(),
            name: "🎄工作".to_string(),
            base_type: "link".to_string(),
            match_keywords: "copybox, github".to_string(),
            match_apps: String::new(),
            match_tag: String::new(),
        };
        assert_eq!(cc.category_key(), format!("{CUSTOM_CATEGORY_PREFIX}work"));
        assert_eq!(cc.rail_glyph(), "🎄");
        let cc_zwj = CustomCategoryDef {
            id: "dev".to_string(),
            name: "👨‍💻代码".to_string(),
            ..Default::default()
        };
        assert_eq!(cc_zwj.rail_glyph(), "👨‍💻");
        let compiled = cc.compile();
        assert!(compiled.matches_item(&links[0]));
        assert!(!compiled.matches_item(&texts[0]));

        drop(db);
        let _ = fs::remove_dir_all(&work_dir);
    }

    #[test]
    fn test_v521_full_data_zip_restores_settings_minimal_rail_and_preserves_local_paths() {
        use crate::models::CustomCategoryDef;

        let src_dir = tmp_dir("settings_src");
        let dst_dir = tmp_dir("settings_dst");
        let src_db = DatabaseService::open(&src_dir).unwrap();
        let dst_db = DatabaseService::open(&dst_dir).unwrap();

        let mut c1 = ClipboardItem {
            item_type: "Text".to_string(),
            content: "Full data settings test".to_string(),
            summary: "Full data settings test".to_string(),
            sha256: "fd_settings_1".to_string(),
            ..Default::default()
        };
        src_db.insert_item(&mut c1).unwrap();

        let mut src_settings = AppSettings::default();
        src_settings.storage_directory = r"Z:\OldMachine\CopyBox".to_string();
        src_settings.start_with_windows = false;
        src_settings.minimal_ui_mode = true;
        src_settings.toggle_search_toolbar_button("pause_monitor");
        let wx_key = src_settings
            .upsert_custom_category(CustomCategoryDef {
                id: "c_wx99".to_string(),
                name: "微信".to_string(),
                base_type: "text".to_string(),
                match_apps: "WeChat".to_string(),
                ..Default::default()
            })
            .unwrap();
        src_settings.minimal_rail_categories = vec![wx_key.clone(), "link".to_string()];

        let zip_path = dst_dir.join("full_with_settings.zip");
        let settings_json = serialize_settings_json(&src_settings);
        export_full_data_archive(&zip_path, &src_db, &settings_json).unwrap();

        let rep = import_full_data_archive(&zip_path, &dst_db).expect("import full archive");
        let imported = rep
            .imported_settings
            .expect("full-data ZIP import MUST parse and return settings.json");
        assert_eq!(imported.minimal_rail_categories, vec![wx_key.clone(), "link".to_string()]);
        assert!(imported.has_search_toolbar_button("pause_monitor"));

        // Merge into target machine with distinct local path, startup flag, and local custom category
        let mut local_settings = AppSettings::default();
        local_settings.storage_directory = dst_dir.to_string_lossy().into_owned();
        local_settings.start_with_windows = true;
        let local_key = local_settings
            .upsert_custom_category(CustomCategoryDef {
                id: "c_local1".to_string(),
                name: "本地笔记".to_string(),
                ..Default::default()
            })
            .unwrap();

        merge_imported_full_data_settings(&mut local_settings, &imported);
        assert_eq!(
            local_settings.storage_directory,
            dst_dir.to_string_lossy().into_owned(),
            "local storage_directory must never be overwritten by another machine's path"
        );
        assert!(local_settings.start_with_windows, "local startup flag preserved");
        assert!(local_settings.minimal_ui_mode);
        assert!(local_settings.has_search_toolbar_button("pause_monitor"));
        assert_eq!(local_settings.minimal_rail_categories, vec![wx_key.clone(), "link".to_string()]);
        assert!(local_settings.find_custom_category(&wx_key).is_some());
        assert!(
            local_settings.find_custom_category(&local_key).is_some(),
            "local unconflicted custom category must be preserved on merge"
        );

        drop(src_db);
        drop(dst_db);
        let _ = fs::remove_dir_all(&src_dir);
        let _ = fs::remove_dir_all(&dst_dir);
    }
}
