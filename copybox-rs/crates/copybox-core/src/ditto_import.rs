use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{DateTime, Local, SecondsFormat};
use rusqlite::{params, Connection, ErrorCode, OpenFlags};
use uuid::Uuid;

use crate::card_meta::detect_is_code;
use crate::database::DatabaseService;
use crate::lan_crypto::sha256_hex;
use crate::models::{now_iso_string, ClipboardItem, CustomTagItem};

/// Hard per-blob memory ceiling (32 MiB) so a single giant bitmap inside `Ditto.db`
/// can never cause an out-of-memory spike during import.
const MAX_DITTO_BLOB_BYTES: usize = 32 * 1024 * 1024;
const MAX_TAG_NAME_CHARS: usize = 48;
const MAX_GROUP_DEPTH: usize = 16;
const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

/// Summary counts returned after merging a `Ditto.db` database into CopyBox.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DittoImportReport {
    pub imported: usize,
    pub skipped_duplicate: usize,
    pub skipped_unsupported: usize,
    pub tags_added: usize,
    pub images_imported: usize,
}

/// Computes the next Settings history-limit preset (`500` / `1000` / `0` Unlimited) needed to
/// prevent freshly imported Ditto clips from being silently pruned on the user's very next copy.
/// Returns `None` when the current limit is already Unlimited (`<= 0`) or already large enough.
pub fn recommended_history_limit_after_import(
    current_limit: i32,
    unprotected_count: usize,
) -> Option<i32> {
    if current_limit <= 0 || unprotected_count <= current_limit as usize {
        return None;
    }
    if unprotected_count <= 500 {
        Some(500)
    } else if unprotected_count <= 1000 {
        Some(1000)
    } else {
        Some(0)
    }
}

/// Structured, user-friendly failure classification for localized UI toasts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DittoImportError {
    NotFound,
    InvalidDatabase,
    OpenFailed(String),
    MergeFailed(String),
}

impl std::fmt::Display for DittoImportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound => write!(f, "Ditto database file not found"),
            Self::InvalidDatabase => write!(f, "Selected file is not a valid Ditto database"),
            Self::OpenFailed(msg) => write!(f, "Failed to open Ditto database: {msg}"),
            Self::MergeFailed(msg) => write!(f, "Failed to merge imported items: {msg}"),
        }
    }
}

impl std::error::Error for DittoImportError {}

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Probes standard Windows locations for an existing `Ditto.db` (installer & portable).
/// Returns `None` when none exist so the file picker opens cleanly without assuming a path.
pub fn find_default_ditto_db_path() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(appdata) = std::env::var("APPDATA") {
        let p = PathBuf::from(&appdata).join("Ditto").join("Ditto.db");
        candidates.push(p);
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        candidates.push(PathBuf::from(&local).join("Ditto").join("Ditto.db"));
        // Microsoft Store packaged Ditto sandbox location
        let pkgs = PathBuf::from(&local).join("Packages");
        if let Ok(entries) = fs::read_dir(&pkgs) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                if name.starts_with("60145scottbrogden.ditto") || name.contains("ditto") {
                    let store_db = entry
                        .path()
                        .join("LocalCache")
                        .join("Roaming")
                        .join("Ditto")
                        .join("Ditto.db");
                    if store_db.is_file() {
                        candidates.push(store_db);
                    }
                }
            }
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// Decodes a UTF-16LE `CF_UNICODETEXT` byte slice up to the first NUL terminator.
pub fn decode_utf16le_nul_terminated(bytes: &[u8]) -> String {
    let mut units = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks_exact(2) {
        let u = u16::from_le_bytes([pair[0], pair[1]]);
        if u == 0 {
            break;
        }
        units.push(u);
    }
    String::from_utf16_lossy(&units)
}

/// Parses a Win32 `CF_HDROP` (`DROPFILES` header + double-NUL-terminated path list).
pub fn decode_cf_hdrop(bytes: &[u8]) -> Vec<String> {
    if bytes.len() < 20 {
        return Vec::new();
    }
    let p_files = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    let f_wide = u32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]) != 0;
    if p_files < 20 || p_files >= bytes.len() {
        return Vec::new();
    }
    let payload = &bytes[p_files..];
    let mut out = Vec::new();

    if f_wide {
        let mut cur: Vec<u16> = Vec::new();
        for pair in payload.chunks_exact(2) {
            let u = u16::from_le_bytes([pair[0], pair[1]]);
            if u == 0 {
                if cur.is_empty() {
                    break;
                }
                let s = String::from_utf16_lossy(&cur);
                if !s.trim().is_empty() {
                    out.push(s);
                }
                cur.clear();
            } else {
                cur.push(u);
            }
        }
        if !cur.is_empty() {
            let s = String::from_utf16_lossy(&cur);
            if !s.trim().is_empty() {
                out.push(s);
            }
        }
    } else {
        let mut cur: Vec<u8> = Vec::new();
        for &b in payload {
            if b == 0 {
                if cur.is_empty() {
                    break;
                }
                let s = String::from_utf8_lossy(&cur).into_owned();
                if !s.trim().is_empty() {
                    out.push(s);
                }
                cur.clear();
            } else {
                cur.push(b);
            }
        }
        if !cur.is_empty() {
            let s = String::from_utf8_lossy(&cur).into_owned();
            if !s.trim().is_empty() {
                out.push(s);
            }
        }
    }

    out
}

/// Extracts `(width, height)` from a PNG IHDR chunk when valid.
fn probe_png_dimensions(png: &[u8]) -> Option<(u32, u32)> {
    if png.len() < 24 || !png.starts_with(PNG_MAGIC) || &png[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes([png[16], png[17], png[18], png[19]]);
    let h = u32::from_be_bytes([png[20], png[21], png[22], png[23]]);
    if w == 0 || h == 0 || w > 65536 || h > 65536 {
        return None;
    }
    Some((w, h))
}

fn unix_secs_to_iso(secs: Option<i64>) -> String {
    match secs {
        Some(s) if s > 0 => DateTime::from_timestamp(s, 0)
            .map(|dt| {
                dt.with_timezone(&Local)
                    .to_rfc3339_opts(SecondsFormat::AutoSi, false)
            })
            .unwrap_or_else(now_iso_string),
        _ => now_iso_string(),
    }
}

fn is_sticky_order(val: Option<f64>) -> bool {
    match val {
        Some(v) => v.is_finite() && v != 0.0 && v > -9_000_000.0,
        None => false,
    }
}

fn sanitize_tag_segment(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn clamp_tag_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.chars().count() <= MAX_TAG_NAME_CHARS {
        trimmed.to_string()
    } else {
        trimmed.chars().take(MAX_TAG_NAME_CHARS).collect()
    }
}

fn resolve_group_names(raw_groups: &HashMap<i64, (i64, String)>) -> HashMap<i64, String> {
    let mut resolved = HashMap::with_capacity(raw_groups.len());
    for &gid in raw_groups.keys() {
        let mut parts: Vec<String> = Vec::new();
        let mut visited: HashSet<i64> = HashSet::new();
        let mut cur = gid;
        for _ in 0..MAX_GROUP_DEPTH {
            if !visited.insert(cur) {
                break;
            }
            let Some((parent_id, name)) = raw_groups.get(&cur) else {
                break;
            };
            let seg = sanitize_tag_segment(name);
            if !seg.is_empty() {
                parts.push(seg);
            }
            if *parent_id <= 0 || *parent_id == cur {
                break;
            }
            cur = *parent_id;
        }
        if !parts.is_empty() {
            parts.reverse();
            let joined = clamp_tag_name(&parts.join("/"));
            if !joined.is_empty() {
                resolved.insert(gid, joined);
            }
        }
    }
    resolved
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum DittoFormatKind {
    // Lower enum rank = higher selection priority (text beats bitmap preview on Office/Excel clips).
    Hdrop = 0,
    UnicodeText = 1,
    AnsiText = 2,
    Png = 3,
    DibV5 = 4,
    Dib = 5,
}

impl DittoFormatKind {
    fn parse(raw: &str) -> Option<Self> {
        let s = raw.trim();
        if s.eq_ignore_ascii_case("CF_HDROP") {
            Some(Self::Hdrop)
        } else if s.eq_ignore_ascii_case("CF_UNICODETEXT") {
            Some(Self::UnicodeText)
        } else if s.eq_ignore_ascii_case("CF_TEXT") {
            Some(Self::AnsiText)
        } else if s.eq_ignore_ascii_case("PNG") || s.eq_ignore_ascii_case("image/png") {
            Some(Self::Png)
        } else if s.eq_ignore_ascii_case("CF_DIBV5") {
            Some(Self::DibV5)
        } else if s.eq_ignore_ascii_case("CF_DIB") {
            Some(Self::Dib)
        } else {
            None
        }
    }

    fn is_non_text(self) -> bool {
        matches!(self, Self::Hdrop | Self::Png | Self::DibV5 | Self::Dib)
    }
}

fn is_placeholder_mtext(m_text: &str) -> bool {
    let t = m_text.trim();
    t.is_empty()
        || t.eq_ignore_ascii_case("CF_DIB")
        || t.eq_ignore_ascii_case("CF_DIBV5")
        || t.eq_ignore_ascii_case("CF_HDROP")
        || t.eq_ignore_ascii_case("PNG")
}

fn make_text_summary(text: &str, is_code: bool, quick_paste: &str) -> String {
    let qp = quick_paste.trim();
    if !qp.is_empty() {
        return qp.to_string();
    }
    let mut summary: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if summary.chars().count() > 80 {
        summary = summary.chars().take(80).collect::<String>() + "...";
    }
    if is_code {
        format!("[代码] {summary}")
    } else {
        summary
    }
}

fn make_file_summary(files: &[String], quick_paste: &str) -> String {
    let qp = quick_paste.trim();
    if !qp.is_empty() {
        return qp.to_string();
    }
    let first_raw = files.first().map(|s| s.as_str()).unwrap_or("");
    let first_path = Path::new(first_raw);
    let first_name = first_path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| first_raw.to_string());
    if files.len() == 1 {
        let is_unc = first_raw.starts_with("\\\\") || first_raw.starts_with("//");
        if !is_unc && first_path.is_dir() {
            format!("[文件夹] {first_name}")
        } else {
            format!("[文件] {first_name}")
        }
    } else {
        format!("[文件列表] {first_name} 等 {} 项", files.len())
    }
}

fn make_image_summary(png_bytes: &[u8], quick_paste: &str) -> String {
    let qp = quick_paste.trim();
    if !qp.is_empty() {
        return qp.to_string();
    }
    if let Some((w, h)) = probe_png_dimensions(png_bytes) {
        format!("[截图/图片] {w} × {h} px")
    } else {
        "[截图/图片]".to_string()
    }
}

struct MainClipRow {
    id: i64,
    l_date: Option<i64>,
    m_text: String,
    parent_id: i64,
    quick_paste: String,
    is_pinned: bool,
}

fn is_lock_error(err: &rusqlite::Error) -> bool {
    matches!(
        err,
        rusqlite::Error::SqliteFailure(e, _)
            if matches!(
                e.code,
                ErrorCode::DatabaseBusy
                    | ErrorCode::DatabaseLocked
                    | ErrorCode::CannotOpen
                    | ErrorCode::ReadOnly
                    | ErrorCode::PermissionDenied
            )
    )
}

fn has_sibling_wal(source_db: &Path) -> bool {
    let mut os = source_db.as_os_str().to_os_string();
    os.push("-wal");
    Path::new(&os).is_file()
}

fn open_temp_snapshot(source_db: &Path) -> Result<(Connection, TempDirGuard), DittoImportError> {
    let dir = std::env::temp_dir().join(format!(
        "copybox_ditto_import_{}",
        Uuid::new_v4().simple()
    ));
    fs::create_dir_all(&dir).map_err(|e| DittoImportError::OpenFailed(e.to_string()))?;
    let guard = TempDirGuard(dir.clone());

    let file_name = source_db
        .file_name()
        .map(|s| s.to_os_string())
        .unwrap_or_else(|| "Ditto.db".into());
    let dst_db = dir.join(&file_name);
    fs::copy(source_db, &dst_db).map_err(|e| DittoImportError::OpenFailed(e.to_string()))?;

    // Copy sibling WAL/SHM if present so uncommitted transactions in a live Ditto instance are captured.
    for suffix in ["-wal", "-shm"] {
        let mut src_s = source_db.as_os_str().to_os_string();
        src_s.push(suffix);
        let src_side = Path::new(&src_s);
        if src_side.is_file() {
            let mut dst_s = dst_db.as_os_str().to_os_string();
            dst_s.push(suffix);
            let _ = fs::copy(src_side, Path::new(&dst_s));
        }
    }

    let conn = Connection::open_with_flags(
        &dst_db,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .or_else(|_| {
        Connection::open_with_flags(
            &dst_db,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
    })
    .map_err(|e| DittoImportError::OpenFailed(e.to_string()))?;
    let _ = conn.busy_timeout(Duration::from_millis(1000));
    let _ = conn.execute_batch("PRAGMA query_only = ON;");
    Ok((conn, guard))
}

fn open_direct_readonly(source_db: &Path) -> Result<Connection, rusqlite::Error> {
    let conn = Connection::open_with_flags(
        source_db,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    let _ = conn.busy_timeout(Duration::from_millis(500));
    let _ = conn.execute_batch("PRAGMA query_only = ON;");
    // Probe sqlite_master immediately so locked/corrupt files surface here.
    let _ = conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| {
        r.get::<_, i64>(0)
    })?;
    Ok(conn)
}

struct ParsedDittoData {
    tags: Vec<CustomTagItem>,
    items: Vec<ClipboardItem>,
    skipped_unsupported: usize,
    images_prepared: Vec<(String, Vec<u8>)>,
}

fn inspect_table_columns(
    conn: &Connection,
    table: &str,
) -> Result<HashMap<String, String>, rusqlite::Error> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info(\"{table}\")"))?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(1))?;
    let mut map = HashMap::new();
    for name in rows.flatten() {
        map.insert(name.to_ascii_lowercase(), name);
    }
    Ok(map)
}

fn find_table_name(conn: &Connection, lower_target: &str) -> Result<Option<String>, rusqlite::Error> {
    let mut stmt =
        conn.prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND LOWER(name) = ?1")?;
    let mut rows = stmt.query(params![lower_target])?;
    if let Some(row) = rows.next()? {
        Ok(Some(row.get(0)?))
    } else {
        Ok(None)
    }
}

enum ReadError {
    Sql(rusqlite::Error),
    InvalidSchema,
}

impl From<rusqlite::Error> for ReadError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Sql(e)
    }
}

fn read_ditto_from_conn<F>(conn: &Connection, dib_to_png: &F) -> Result<ParsedDittoData, ReadError>
where
    F: Fn(&[u8]) -> Option<Vec<u8>>,
{
    let Some(main_tbl) = find_table_name(conn, "main")? else {
        return Err(ReadError::InvalidSchema);
    };
    let Some(data_tbl) = find_table_name(conn, "data")? else {
        return Err(ReadError::InvalidSchema);
    };

    let main_cols = inspect_table_columns(conn, &main_tbl)?;
    let data_cols = inspect_table_columns(conn, &data_tbl)?;

    let Some(col_id) = main_cols.get("lid").cloned() else {
        return Err(ReadError::InvalidSchema);
    };
    let col_mtext = main_cols
        .get("mtext")
        .map(|c| format!("COALESCE(\"{c}\", '')"))
        .unwrap_or_else(|| "''".to_string());
    let col_date = main_cols
        .get("ldate")
        .map(|c| format!("CAST(\"{c}\" AS INTEGER)"))
        .unwrap_or_else(|| "NULL".to_string());
    let col_is_group = main_cols
        .get("bisgroup")
        .map(|c| format!("COALESCE(\"{c}\", 0)"))
        .unwrap_or_else(|| "0".to_string());
    let col_parent = main_cols
        .get("lparentid")
        .map(|c| format!("COALESCE(\"{c}\", -1)"))
        .unwrap_or_else(|| "-1".to_string());
    let col_dont_del = main_cols
        .get("ldontautodelete")
        .map(|c| format!("COALESCE(\"{c}\", 0)"))
        .unwrap_or_else(|| "0".to_string());
    let col_sticky = main_cols
        .get("stickycliporder")
        .map(|c| format!("CAST(\"{c}\" AS REAL)"))
        .unwrap_or_else(|| "NULL".to_string());
    let col_qp = main_cols
        .get("quickpastetext")
        .map(|c| format!("COALESCE(\"{c}\", '')"))
        .unwrap_or_else(|| "''".to_string());

    // 1. Load groups (`bIsGroup != 0`) -> CustomTags map
    let mut raw_groups: HashMap<i64, (i64, String)> = HashMap::new();
    let mut group_order: Vec<i64> = Vec::new();
    {
        let sql = format!(
            "SELECT \"{col_id}\", {col_parent}, {col_mtext}
             FROM \"{main_tbl}\"
             WHERE {col_is_group} != 0
             ORDER BY \"{col_id}\" ASC"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        for r in rows {
            let (gid, pid, name) = r?;
            group_order.push(gid);
            raw_groups.insert(gid, (pid, name));
        }
    }
    let group_names = resolve_group_names(&raw_groups);
    let mut tags: Vec<CustomTagItem> = Vec::new();
    let mut seen_tag_lower: HashSet<String> = HashSet::new();
    for gid in group_order {
        if let Some(name) = group_names.get(&gid) {
            let low = name.to_lowercase();
            if seen_tag_lower.insert(low) {
                tags.push(CustomTagItem {
                    id: 0,
                    tag_name: name.clone(),
                    tag_icon: "🏷️".to_string(),
                    sort_order: 0,
                    created_at: now_iso_string(),
                });
            }
        }
    }

    // 2. Load clip metadata ordered chronologically (oldest first so newest gets highest SortOrder)
    let mut clips: Vec<MainClipRow> = Vec::new();
    {
        let sql = format!(
            "SELECT \"{col_id}\", {col_date}, {col_mtext}, {col_parent}, {col_dont_del}, {col_sticky}, {col_qp}
             FROM \"{main_tbl}\"
             WHERE {col_is_group} = 0
             ORDER BY COALESCE({col_date}, 0) ASC, \"{col_id}\" ASC"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([], |r| {
            let id: i64 = r.get(0)?;
            let l_date: Option<i64> = r.get(1)?;
            let m_text: String = r.get(2)?;
            let parent_id: i64 = r.get(3)?;
            let dont_del: i64 = r.get(4)?;
            let sticky: Option<f64> = r.get(5)?;
            let quick_paste: String = r.get(6)?;
            Ok(MainClipRow {
                id,
                l_date,
                m_text,
                parent_id,
                quick_paste,
                is_pinned: dont_del != 0 || is_sticky_order(sticky),
            })
        })?;
        for r in rows {
            clips.push(r?);
        }
    }

    // 3. Prepare lazy Data queries so oversized / unused blobs are never allocated into RAM.
    let has_data_cols = data_cols.contains_key("lid")
        && data_cols.contains_key("lparentid")
        && data_cols.contains_key("strclipboardformat")
        && data_cols.contains_key("oodata");
    if !has_data_cols {
        return Err(ReadError::InvalidSchema);
    }
    let d_id = &data_cols["lid"];
    let d_parent = &data_cols["lparentid"];
    let d_fmt = &data_cols["strclipboardformat"];
    let d_blob = &data_cols["oodata"];

    // Pre-scan Data metadata ONCE in O(N) into a HashMap keyed by parent clip ID to avoid
    // O(N^2) table scans on legacy Ditto databases lacking an index on Data(lParentID).
    let mut data_meta_by_parent: HashMap<i64, (Vec<(DittoFormatKind, i64, usize)>, bool)> =
        HashMap::with_capacity(clips.len());
    {
        let mut stmt_all_meta = conn.prepare(&format!(
            "SELECT \"{d_parent}\", \"{d_id}\", COALESCE(\"{d_fmt}\", ''), COALESCE(length(\"{d_blob}\"), 0)
             FROM \"{data_tbl}\""
        ))?;
        let rows = stmt_all_meta.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
            ))
        })?;
        for r in rows {
            let (parent_id, data_id, fmt_name, len_i64) = r?;
            if let Some(kind) = DittoFormatKind::parse(&fmt_name) {
                let entry = data_meta_by_parent.entry(parent_id).or_default();
                if kind.is_non_text() {
                    entry.1 = true;
                }
                if len_i64 > 0 && (len_i64 as usize) <= MAX_DITTO_BLOB_BYTES {
                    entry.0.push((kind, data_id, len_i64 as usize));
                }
            }
        }
    }
    let mut stmt_blob = conn.prepare(&format!(
        "SELECT \"{d_blob}\" FROM \"{data_tbl}\" WHERE \"{d_id}\" = ?1"
    ))?;

    let mut items: Vec<ClipboardItem> = Vec::with_capacity(clips.len());
    let mut images_prepared: Vec<(String, Vec<u8>)> = Vec::new();
    let mut seen_image_hashes: HashSet<String> = HashSet::new();
    let mut skipped_unsupported = 0usize;

    for clip in clips {
        let (mut candidates, saw_non_text_format) = data_meta_by_parent
            .remove(&clip.id)
            .unwrap_or_default();
        candidates.sort_by_key(|c| (c.0, c.1));

        let created_at = unix_secs_to_iso(clip.l_date);
        let custom_tag = group_names
            .get(&clip.parent_id)
            .cloned()
            .unwrap_or_default();

        let mut built: Option<ClipboardItem> = None;

        for (kind, data_id, _) in candidates {
            let blob_opt: Option<Vec<u8>> = stmt_blob
                .query_row(params![data_id], |r| r.get::<_, Option<Vec<u8>>>(0))
                .ok()
                .flatten();
            let Some(blob) = blob_opt else {
                continue;
            };
            if blob.is_empty() || blob.len() > MAX_DITTO_BLOB_BYTES {
                continue;
            }

            match kind {
                DittoFormatKind::Hdrop => {
                    let files = decode_cf_hdrop(&blob);
                    if !files.is_empty() {
                        let content = files.join("\r\n");
                        let hash = sha256_hex(content.as_bytes());
                        let summary = make_file_summary(&files, &clip.quick_paste);
                        built = Some(ClipboardItem {
                            item_type: "File".to_string(),
                            char_count: content.chars().count() as i64,
                            content,
                            summary,
                            source_app: "Ditto".to_string(),
                            created_at: created_at.clone(),
                            is_pinned: clip.is_pinned,
                            sha256: hash,
                            custom_tag: custom_tag.clone(),
                            ..Default::default()
                        });
                        break;
                    }
                }
                DittoFormatKind::UnicodeText => {
                    let text = decode_utf16le_nul_terminated(&blob);
                    if !text.is_empty() {
                        let is_code = detect_is_code(&text);
                        let hash = sha256_hex(text.as_bytes());
                        let summary = make_text_summary(&text, is_code, &clip.quick_paste);
                        built = Some(ClipboardItem {
                            item_type: if is_code { "Code" } else { "Text" }.to_string(),
                            char_count: text.chars().count() as i64,
                            content: text,
                            summary,
                            source_app: "Ditto".to_string(),
                            created_at: created_at.clone(),
                            is_pinned: clip.is_pinned,
                            sha256: hash,
                            custom_tag: custom_tag.clone(),
                            ..Default::default()
                        });
                        break;
                    }
                }
                DittoFormatKind::AnsiText => {
                    let end = blob.iter().position(|&b| b == 0).unwrap_or(blob.len());
                    let raw = &blob[..end];
                    if raw.is_empty() {
                        continue;
                    }
                    // If raw ANSI is not valid UTF-8 (e.g. GBK/CP936), prefer Ditto's UTF-8 `mText`
                    // preview over lossy replacement bytes when available.
                    let text = match std::str::from_utf8(raw) {
                        Ok(s) => s.to_string(),
                        Err(_) if !is_placeholder_mtext(&clip.m_text) => clip.m_text.clone(),
                        Err(_) => String::from_utf8_lossy(raw).into_owned(),
                    };
                    if !text.is_empty() {
                        let is_code = detect_is_code(&text);
                        let hash = sha256_hex(text.as_bytes());
                        let summary = make_text_summary(&text, is_code, &clip.quick_paste);
                        built = Some(ClipboardItem {
                            item_type: if is_code { "Code" } else { "Text" }.to_string(),
                            char_count: text.chars().count() as i64,
                            content: text,
                            summary,
                            source_app: "Ditto".to_string(),
                            created_at: created_at.clone(),
                            is_pinned: clip.is_pinned,
                            sha256: hash,
                            custom_tag: custom_tag.clone(),
                            ..Default::default()
                        });
                        break;
                    }
                }
                DittoFormatKind::Png => {
                    if blob.starts_with(PNG_MAGIC) {
                        let hash = sha256_hex(&blob);
                        let rel_path = format!("images\\{hash}.png");
                        let summary = make_image_summary(&blob, &clip.quick_paste);
                        let byte_len = blob.len() as i64;
                        if seen_image_hashes.insert(hash.clone()) {
                            images_prepared.push((hash.clone(), blob));
                        }
                        built = Some(ClipboardItem {
                            item_type: "Image".to_string(),
                            content: rel_path,
                            summary,
                            source_app: "Ditto".to_string(),
                            created_at: created_at.clone(),
                            is_pinned: clip.is_pinned,
                            char_count: byte_len,
                            sha256: hash,
                            custom_tag: custom_tag.clone(),
                            ..Default::default()
                        });
                        break;
                    }
                }
                DittoFormatKind::DibV5 | DittoFormatKind::Dib => {
                    if let Some(png_bytes) = dib_to_png(&blob) {
                        if png_bytes.starts_with(PNG_MAGIC) {
                            let hash = sha256_hex(&png_bytes);
                            let rel_path = format!("images\\{hash}.png");
                            let summary = make_image_summary(&png_bytes, &clip.quick_paste);
                            let byte_len = png_bytes.len() as i64;
                            if seen_image_hashes.insert(hash.clone()) {
                                images_prepared.push((hash.clone(), png_bytes));
                            }
                            built = Some(ClipboardItem {
                                item_type: "Image".to_string(),
                                content: rel_path,
                                summary,
                                source_app: "Ditto".to_string(),
                                created_at: created_at.clone(),
                                is_pinned: clip.is_pinned,
                                char_count: byte_len,
                                sha256: hash,
                                custom_tag: custom_tag.clone(),
                                ..Default::default()
                            });
                            break;
                        }
                    }
                }
            }
        }

        if built.is_none() && !saw_non_text_format && !is_placeholder_mtext(&clip.m_text) {
            let text = clip.m_text;
            let is_code = detect_is_code(&text);
            let hash = sha256_hex(text.as_bytes());
            let summary = make_text_summary(&text, is_code, &clip.quick_paste);
            built = Some(ClipboardItem {
                item_type: if is_code { "Code" } else { "Text" }.to_string(),
                char_count: text.chars().count() as i64,
                content: text,
                summary,
                source_app: "Ditto".to_string(),
                created_at,
                is_pinned: clip.is_pinned,
                sha256: hash,
                custom_tag,
                ..Default::default()
            });
        }

        match built {
            Some(item) => items.push(item),
            None => skipped_unsupported += 1,
        }
    }

    Ok(ParsedDittoData {
        tags,
        items,
        skipped_unsupported,
        images_prepared,
    })
}

/// Imports clips and groups from a Ditto SQLite database (`Ditto.db`) into CopyBox.
///
/// - Strictly read-only against `source_db` (never writes to or modifies the user's file).
/// - Automatically snapshots to a temporary directory (including `-wal`/`-shm`) when a
///   running Ditto instance holds a WAL journal or lock, cleaning up via RAII on exit.
/// - Maps Ditto groups (`bIsGroup != 0`) to CopyBox clipboard custom tag groups (`CustomTags`).
/// - Skips duplicates already present in CopyBox (and duplicates within `Ditto.db` itself).
/// - Keeps `copybox-core` OS-agnostic by accepting `dib_to_png` to convert `CF_DIB`/`CF_DIBV5`.
pub fn import_ditto_db<F>(
    source_db: &Path,
    db: &DatabaseService,
    dib_to_png: F,
) -> Result<DittoImportReport, DittoImportError>
where
    F: Fn(&[u8]) -> Option<Vec<u8>>,
{
    if !source_db.is_file() {
        return Err(DittoImportError::NotFound);
    }

    let parsed = if has_sibling_wal(source_db) {
        let (conn, _guard) = open_temp_snapshot(source_db)?;
        read_ditto_from_conn(&conn, &dib_to_png).map_err(|e| match e {
            ReadError::InvalidSchema => DittoImportError::InvalidDatabase,
            ReadError::Sql(err) => classify_sql_error(err),
        })?
    } else {
        match open_direct_readonly(source_db) {
            Ok(conn) => match read_ditto_from_conn(&conn, &dib_to_png) {
                Ok(data) => data,
                Err(ReadError::InvalidSchema) => return Err(DittoImportError::InvalidDatabase),
                Err(ReadError::Sql(err)) if is_lock_error(&err) => {
                    drop(conn);
                    let (snap_conn, _guard) = open_temp_snapshot(source_db)?;
                    read_ditto_from_conn(&snap_conn, &dib_to_png).map_err(|e| match e {
                        ReadError::InvalidSchema => DittoImportError::InvalidDatabase,
                        ReadError::Sql(err2) => classify_sql_error(err2),
                    })?
                }
                Err(ReadError::Sql(err)) => return Err(classify_sql_error(err)),
            },
            Err(err) if is_lock_error(&err) => {
                let (snap_conn, _guard) = open_temp_snapshot(source_db)?;
                read_ditto_from_conn(&snap_conn, &dib_to_png).map_err(|e| match e {
                    ReadError::InvalidSchema => DittoImportError::InvalidDatabase,
                    ReadError::Sql(err2) => classify_sql_error(err2),
                })?
            }
            Err(err) => return Err(classify_sql_error(err)),
        }
    };

    // Persist new PNG files into `<storage_dir>/images/<64-hex-sha256>.png`.
    // Track newly created files so a failed DB transaction rolls them back cleanly.
    let storage_dir = db.storage_dir();
    let images_dir = storage_dir.join("images");
    let mut written_files: Vec<PathBuf> = Vec::new();
    let mut valid_image_hashes: HashSet<String> = HashSet::new();
    let mut failed_image_hashes: HashSet<String> = HashSet::new();

    if !parsed.images_prepared.is_empty() {
        let _ = fs::create_dir_all(&images_dir);
    }

    for (hash, bytes) in parsed.images_prepared {
        let full_path = images_dir.join(format!("{hash}.png"));
        if full_path.is_file() {
            valid_image_hashes.insert(hash);
            continue;
        }
        match fs::write(&full_path, &bytes) {
            Ok(()) => {
                written_files.push(full_path);
                valid_image_hashes.insert(hash);
            }
            Err(_) => {
                failed_image_hashes.insert(hash);
            }
        }
    }

    let mut skipped_unsupported = parsed.skipped_unsupported;
    let mut items_to_merge = Vec::with_capacity(parsed.items.len());
    for item in parsed.items {
        if item.is_image()
            && (failed_image_hashes.contains(&item.sha256)
                || !valid_image_hashes.contains(&item.sha256))
        {
            skipped_unsupported += 1;
            continue;
        }
        items_to_merge.push(item);
    }

    let (imported, skipped_duplicate, tags_added, images_imported) = match db
        .merge_ditto_import_tx(&parsed.tags, &items_to_merge)
    {
        Ok(counts) => counts,
        Err(e) => {
            for f in written_files {
                let _ = fs::remove_file(f);
            }
            return Err(DittoImportError::MergeFailed(e.to_string()));
        }
    };

    Ok(DittoImportReport {
        imported,
        skipped_duplicate,
        skipped_unsupported,
        tags_added,
        images_imported,
    })
}

fn classify_sql_error(err: rusqlite::Error) -> DittoImportError {
    match &err {
        rusqlite::Error::SqliteFailure(e, _)
            if matches!(
                e.code,
                ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt | ErrorCode::FileLockingProtocolFailed
            ) =>
        {
            DittoImportError::InvalidDatabase
        }
        _ => DittoImportError::OpenFailed(err.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::is_copybox_managed_cache_image;

    fn make_temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "copybox_ditto_test_{label}_{}",
            Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn utf16le_z(s: &str) -> Vec<u8> {
        let mut out = Vec::with_capacity((s.len() + 1) * 2);
        for u in s.encode_utf16() {
            out.extend_from_slice(&u.to_le_bytes());
        }
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    fn build_hdrop_wide(paths: &[&str]) -> Vec<u8> {
        let mut out = vec![0u8; 20];
        out[0..4].copy_from_slice(&20u32.to_le_bytes()); // pFiles
        out[16..20].copy_from_slice(&1u32.to_le_bytes()); // fWide = TRUE
        for p in paths {
            for u in p.encode_utf16() {
                out.extend_from_slice(&u.to_le_bytes());
            }
            out.extend_from_slice(&0u16.to_le_bytes());
        }
        out.extend_from_slice(&0u16.to_le_bytes()); // double NUL
        out
    }

    fn build_hdrop_ansi(paths: &[&str]) -> Vec<u8> {
        let mut out = vec![0u8; 20];
        out[0..4].copy_from_slice(&20u32.to_le_bytes());
        out[16..20].copy_from_slice(&0u32.to_le_bytes()); // fWide = FALSE
        for p in paths {
            out.extend_from_slice(p.as_bytes());
            out.push(0);
        }
        out.push(0);
        out
    }

    fn minimal_png(w: u32, h: u32) -> Vec<u8> {
        let mut png = Vec::new();
        png.extend_from_slice(PNG_MAGIC);
        png.extend_from_slice(&13u32.to_be_bytes());
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&w.to_be_bytes());
        png.extend_from_slice(&h.to_be_bytes());
        png.extend_from_slice(&[8, 6, 0, 0, 0]);
        png.extend_from_slice(&[0, 0, 0, 0]); // dummy CRC (IHDR header check only)
        png
    }

    #[test]
    fn test_decode_utf16le_and_hdrop() {
        let raw = utf16le_z("你好 CopyBox 🚀\r\n第二行");
        assert_eq!(decode_utf16le_nul_terminated(&raw), "你好 CopyBox 🚀\r\n第二行");

        let with_trailing = [utf16le_z("abc"), utf16le_z("ignored")].concat();
        assert_eq!(decode_utf16le_nul_terminated(&with_trailing), "abc");

        let wide = build_hdrop_wide(&[r"C:\工作\文档.docx", r"D:\photo.png"]);
        assert_eq!(
            decode_cf_hdrop(&wide),
            vec![r"C:\工作\文档.docx".to_string(), r"D:\photo.png".to_string()]
        );

        let ansi = build_hdrop_ansi(&[r"C:\a.txt", r"C:\b.log"]);
        assert_eq!(
            decode_cf_hdrop(&ansi),
            vec![r"C:\a.txt".to_string(), r"C:\b.log".to_string()]
        );

        assert!(decode_cf_hdrop(&[0u8; 10]).is_empty());
    }

    #[test]
    fn test_resolve_group_names_nested_and_cycle_safe() {
        let mut map = HashMap::new();
        map.insert(1, (-1, "工作".to_string()));
        map.insert(2, (1, "  常用  ".to_string()));
        map.insert(3, (4, "环A".to_string()));
        map.insert(4, (3, "环B".to_string()));
        map.insert(5, (-1, "   ".to_string()));

        let res = resolve_group_names(&map);
        assert_eq!(res.get(&1).map(|s| s.as_str()), Some("工作"));
        assert_eq!(res.get(&2).map(|s| s.as_str()), Some("工作/常用"));
        assert!(res.contains_key(&3));
        assert!(res.contains_key(&4));
        assert!(!res.contains_key(&5));
    }

    #[test]
    fn test_import_ditto_full_pipeline_readonly_and_dedupe() {
        let dir = make_temp_dir("full");
        let _guard = TempDirGuard(dir.clone());
        let ditto_path = dir.join("Ditto.db");
        let cb_dir = dir.join("copybox_data");
        fs::create_dir_all(&cb_dir).unwrap();

        let png_a = minimal_png(320, 180);
        let png_from_dib = minimal_png(64, 64);

        {
            let conn = Connection::open(&ditto_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE Main (
                    lID INTEGER PRIMARY KEY,
                    lDate INTEGER,
                    mText TEXT,
                    lDontAutoDelete INTEGER DEFAULT 0,
                    bIsGroup INTEGER DEFAULT 0,
                    lParentID INTEGER DEFAULT -1,
                    QuickPasteText TEXT DEFAULT '',
                    stickyClipOrder REAL
                );
                CREATE TABLE Data (
                    lID INTEGER PRIMARY KEY,
                    lParentID INTEGER,
                    strClipBoardFormat TEXT,
                    ooData BLOB
                );",
            )
            .unwrap();

            // Groups: 1 = 工作, 2 = 工作/模板
            conn.execute(
                "INSERT INTO Main (lID, bIsGroup, lParentID, mText) VALUES (1, 1, -1, '工作')",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO Main (lID, bIsGroup, lParentID, mText) VALUES (2, 1, 1, '模板')",
                [],
            )
            .unwrap();

            // 10: UTF-16LE Chinese + Emoji + QuickPasteText + stickyClipOrder > 0 + nested group
            conn.execute(
                "INSERT INTO Main (lID, lDate, mText, lDontAutoDelete, bIsGroup, lParentID, QuickPasteText, stickyClipOrder)
                 VALUES (10, 1700000100, 'preview', 0, 0, 2, '上线口令', 5.0)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO Data (lID, lParentID, strClipBoardFormat, ooData) VALUES (100, 10, 'CF_UNICODETEXT', ?1)",
                params![utf16le_z("你好世界 🌍")],
            )
            .unwrap();

            // 11: Excel-style clip having BOTH CF_UNICODETEXT and CF_DIB -> must prefer text!
            conn.execute(
                "INSERT INTO Main (lID, lDate, mText, lDontAutoDelete, bIsGroup, lParentID, stickyClipOrder)
                 VALUES (11, 1700000200, 'A1\tB1', 0, 0, -1, 0.0)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO Data (lID, lParentID, strClipBoardFormat, ooData) VALUES (101, 11, 'CF_DIB', ?1)",
                params![vec![1u8, 2, 3, 4]],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO Data (lID, lParentID, strClipBoardFormat, ooData) VALUES (102, 11, 'CF_UNICODETEXT', ?1)",
                params![utf16le_z("A1\tB1")],
            )
            .unwrap();

            // 12: CF_TEXT ASCII/UTF-8 with lDontAutoDelete != 0 -> pinned
            conn.execute(
                "INSERT INTO Main (lID, lDate, mText, lDontAutoDelete, bIsGroup, lParentID)
                 VALUES (12, 1700000300, 'plain', 1700000300, 0, 1)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO Data (lID, lParentID, strClipBoardFormat, ooData) VALUES (103, 12, 'CF_TEXT', ?1)",
                params![b"hello ansi\0".to_vec()],
            )
            .unwrap();

            // 13: mText fallback (no Data rows)
            conn.execute(
                "INSERT INTO Main (lID, lDate, mText, bIsGroup, lParentID)
                 VALUES (13, 1700000400, '{\"key\":\"val\"}', 0, -1)",
                [],
            )
            .unwrap();

            // 14: Raw PNG image
            conn.execute(
                "INSERT INTO Main (lID, lDate, mText, bIsGroup, lParentID, QuickPasteText)
                 VALUES (14, 1700000500, 'PNG', 0, 1, '')",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO Data (lID, lParentID, strClipBoardFormat, ooData) VALUES (104, 14, 'PNG', ?1)",
                params![png_a.clone()],
            )
            .unwrap();

            // 15: CF_DIB image converted via callback
            conn.execute(
                "INSERT INTO Main (lID, lDate, mText, bIsGroup, lParentID)
                 VALUES (15, 1700000600, 'CF_DIB', 0, -1)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO Data (lID, lParentID, strClipBoardFormat, ooData) VALUES (105, 15, 'CF_DIB', ?1)",
                params![vec![0xAAu8; 40]],
            )
            .unwrap();

            // 16: CF_HDROP wide files
            conn.execute(
                "INSERT INTO Main (lID, lDate, mText, bIsGroup, lParentID)
                 VALUES (16, 1700000700, 'CF_HDROP', 0, -1)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO Data (lID, lParentID, strClipBoardFormat, ooData) VALUES (106, 16, 'CF_HDROP', ?1)",
                params![build_hdrop_wide(&[r"C:\test\one.txt", r"C:\test\two.txt"])],
            )
            .unwrap();

            // 17: Unconvertible CF_DIB -> must be skipped, NOT imported as literal "CF_DIB"
            conn.execute(
                "INSERT INTO Main (lID, lDate, mText, bIsGroup, lParentID)
                 VALUES (17, 1700000800, 'CF_DIB', 0, -1)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO Data (lID, lParentID, strClipBoardFormat, ooData) VALUES (107, 17, 'CF_DIB', ?1)",
                params![vec![0xFFu8; 8]],
            )
            .unwrap();

            // 18: Duplicate of clip 11 inside Ditto.db itself
            conn.execute(
                "INSERT INTO Main (lID, lDate, mText, bIsGroup, lParentID)
                 VALUES (18, 1700000900, 'A1\tB1', 0, -1)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO Data (lID, lParentID, strClipBoardFormat, ooData) VALUES (108, 18, 'CF_UNICODETEXT', ?1)",
                params![utf16le_z("A1\tB1")],
            )
            .unwrap();
        }

        let before_bytes = fs::read(&ditto_path).unwrap();
        let db = DatabaseService::open(&cb_dir).unwrap();
        let initial_count = db.get_recent_items("", "all", 100).unwrap().len();
        let dib_png_clone = png_from_dib.clone();

        let report = import_ditto_db(&ditto_path, &db, move |dib| {
            if dib.first() == Some(&0xAA) {
                Some(dib_png_clone.clone())
            } else {
                None
            }
        })
        .unwrap();

        // Original Ditto.db must remain byte-for-byte identical.
        assert_eq!(fs::read(&ditto_path).unwrap(), before_bytes);

        assert_eq!(report.tags_added, 2);
        assert_eq!(report.imported, 7);
        assert_eq!(report.images_imported, 2);
        assert_eq!(report.skipped_duplicate, 1);
        assert_eq!(report.skipped_unsupported, 1);

        let tags = db.get_custom_tags().unwrap();
        let tag_names: Vec<&str> = tags.iter().map(|t| t.tag_name.as_str()).collect();
        assert_eq!(tag_names, vec!["工作", "工作/模板"]);

        let items = db.get_recent_items("", "all", 100).unwrap();
        assert_eq!(items.len(), initial_count + 7);
        assert_eq!(
            items.iter().filter(|i| i.source_app == "Ditto").count(),
            7
        );
        assert!(!items.iter().any(|i| i.content == "CF_DIB"));

        let cjk = items.iter().find(|i| i.content == "你好世界 🌍").unwrap();
        assert!(cjk.is_pinned);
        assert_eq!(cjk.custom_tag, "工作/模板");
        assert_eq!(cjk.custom_title(), Some("上线口令"));
        assert_eq!(cjk.source_app, "Ditto");
        assert_eq!(
            DateTime::parse_from_rfc3339(&cjk.created_at)
                .unwrap()
                .timestamp(),
            1700000100
        );

        let excel = items.iter().find(|i| i.content == "A1\tB1").unwrap();
        assert_eq!(excel.item_type, "Text");
        assert!(!excel.is_pinned);

        let ansi = items.iter().find(|i| i.content == "hello ansi").unwrap();
        assert!(ansi.is_pinned);
        assert_eq!(ansi.custom_tag, "工作");

        let img = items
            .iter()
            .find(|i| i.is_image() && i.sha256 == sha256_hex(&png_a))
            .unwrap();
        assert_eq!(img.summary, "[截图/图片] 320 × 180 px");
        let fname = Path::new(&img.content).file_name().unwrap().to_str().unwrap();
        assert!(is_copybox_managed_cache_image(fname));
        assert_eq!(fs::read(&img.full_image_path).unwrap(), png_a);

        let files = items.iter().find(|i| i.item_type == "File").unwrap();
        assert_eq!(files.content, "C:\\test\\one.txt\r\nC:\\test\\two.txt");

        // Re-import must skip every existing clip and add zero duplicate tags.
        let report2 = import_ditto_db(&ditto_path, &db, move |dib| {
            if dib.first() == Some(&0xAA) {
                Some(png_from_dib.clone())
            } else {
                None
            }
        })
        .unwrap();
        assert_eq!(report2.imported, 0);
        assert_eq!(report2.tags_added, 0);
        assert_eq!(report2.skipped_duplicate, 8);
        assert_eq!(report2.skipped_unsupported, 1);
    }

    #[test]
    fn test_import_ditto_rejects_invalid_and_missing_files() {
        let dir = make_temp_dir("invalid");
        let _guard = TempDirGuard(dir.clone());
        let db = DatabaseService::open(dir.join("cb")).unwrap();

        assert_eq!(
            import_ditto_db(&dir.join("missing.db"), &db, |_| None),
            Err(DittoImportError::NotFound)
        );

        let garbage = dir.join("garbage.db");
        fs::write(&garbage, b"not a sqlite file").unwrap();
        assert_eq!(
            import_ditto_db(&garbage, &db, |_| None),
            Err(DittoImportError::InvalidDatabase)
        );

        // CopyBox's own database is valid SQLite but lacks Ditto's Main/Data tables.
        assert_eq!(
            import_ditto_db(&db.db_path(), &db, |_| None),
            Err(DittoImportError::InvalidDatabase)
        );
    }

    #[test]
    fn test_import_ditto_legacy_schema_without_optional_columns() {
        let dir = make_temp_dir("legacy");
        let _guard = TempDirGuard(dir.clone());
        let ditto_path = dir.join("LegacyDitto.db");
        {
            let conn = Connection::open(&ditto_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE Main (lID INTEGER PRIMARY KEY, lDate INTEGER, mText TEXT);
                 CREATE TABLE Data (lID INTEGER PRIMARY KEY, lParentID INTEGER, strClipBoardFormat TEXT, ooData BLOB);",
            )
            .unwrap();
            conn.execute(
                "INSERT INTO Main (lID, lDate, mText) VALUES (1, 1600000000, 'legacy clip')",
                [],
            )
            .unwrap();
        }
        let db = DatabaseService::open(dir.join("cb")).unwrap();
        let report = import_ditto_db(&ditto_path, &db, |_| None).unwrap();
        assert_eq!(report.imported, 1);
        let items = db.get_recent_items("", "all", 10).unwrap();
        assert_eq!(items[0].content, "legacy clip");
        assert!(!items[0].is_pinned);
    }

    #[test]
    fn test_import_ditto_wal_snapshot_and_case_insensitive_tag_reuse() {
        let dir = make_temp_dir("wal");
        let _guard = TempDirGuard(dir.clone());
        let ditto_path = dir.join("DittoWal.db");
        let cb_dir = dir.join("cb");
        let db = DatabaseService::open(&cb_dir).unwrap();
        assert!(db.add_custom_tag("Work", "💼").unwrap());

        // Keep an open WAL-mode writer connection so `-wal` exists on disk.
        let writer = Connection::open(&ditto_path).unwrap();
        writer
            .execute_batch(
                "PRAGMA journal_mode = WAL;
                 CREATE TABLE Main (lID INTEGER PRIMARY KEY, lDate INTEGER, mText TEXT, bIsGroup INTEGER DEFAULT 0, lParentID INTEGER DEFAULT -1);
                 CREATE TABLE Data (lID INTEGER PRIMARY KEY, lParentID INTEGER, strClipBoardFormat TEXT, ooData BLOB);",
            )
            .unwrap();
        writer
            .execute(
                "INSERT INTO Main (lID, bIsGroup, lParentID, mText) VALUES (1, 1, -1, 'work')",
                [],
            )
            .unwrap();
        writer
            .execute(
                "INSERT INTO Main (lID, lDate, mText, bIsGroup, lParentID) VALUES (2, 1700001000, 'wal item', 0, 1)",
                [],
            )
            .unwrap();
        writer
            .execute(
                "INSERT INTO Data (lID, lParentID, strClipBoardFormat, ooData) VALUES (1, 2, 'CF_UNICODETEXT', ?1)",
                params![utf16le_z("来自 WAL 的条目")],
            )
            .unwrap();

        assert!(has_sibling_wal(&ditto_path));
        let before_wal = fs::read(ditto_path.with_extension("db-wal")).unwrap();

        let report = import_ditto_db(&ditto_path, &db, |_| None).unwrap();
        assert_eq!(report.imported, 1);
        assert_eq!(report.tags_added, 0); // reused existing "Work" tag case-insensitively

        let items = db.get_recent_items("", "tag:Work", 10).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].content, "来自 WAL 的条目");
        assert_eq!(items[0].custom_tag, "Work"); // canonical casing preserved

        // Original WAL file untouched.
        assert_eq!(fs::read(ditto_path.with_extension("db-wal")).unwrap(), before_wal);
        drop(writer);
    }

    #[test]
    fn test_recommended_history_limit_after_import_presets_and_prune_protection() {
        // Already unlimited or within limit -> no change
        assert_eq!(recommended_history_limit_after_import(0, 5000), None);
        assert_eq!(recommended_history_limit_after_import(-1, 5000), None);
        assert_eq!(recommended_history_limit_after_import(200, 200), None);
        assert_eq!(recommended_history_limit_after_import(500, 350), None);

        // Smooth step-up through UI presets: 200 -> 500 -> 1000 -> 0 (Unlimited)
        assert_eq!(recommended_history_limit_after_import(200, 201), Some(500));
        assert_eq!(recommended_history_limit_after_import(200, 500), Some(500));
        assert_eq!(recommended_history_limit_after_import(200, 501), Some(1000));
        assert_eq!(recommended_history_limit_after_import(500, 1000), Some(1000));
        assert_eq!(recommended_history_limit_after_import(1000, 1001), Some(0));
        assert_eq!(recommended_history_limit_after_import(200, 2500), Some(0));

        // Verify DatabaseService::count_unprotected_items ignores pinned/tagged rows
        let dir = make_temp_dir("limit_guard");
        let _guard = TempDirGuard(dir.clone());
        let db = DatabaseService::open(dir.join("cb")).unwrap();
        let base_unprotected = db.count_unprotected_items();
        let mut pinned = ClipboardItem {
            item_type: "Text".to_string(),
            content: "pinned item".to_string(),
            summary: "pinned item".to_string(),
            is_pinned: true,
            ..Default::default()
        };
        let mut tagged = ClipboardItem {
            item_type: "Text".to_string(),
            content: "tagged item".to_string(),
            summary: "tagged item".to_string(),
            custom_tag: "Work".to_string(),
            ..Default::default()
        };
        let mut plain = ClipboardItem {
            item_type: "Text".to_string(),
            content: "plain item".to_string(),
            summary: "plain item".to_string(),
            ..Default::default()
        };
        db.insert_item(&mut pinned).unwrap();
        db.insert_item(&mut tagged).unwrap();
        db.insert_item(&mut plain).unwrap();
        assert_eq!(db.count_unprotected_items(), base_unprotected + 1);
    }
}
