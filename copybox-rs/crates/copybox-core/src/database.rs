use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use chrono::{Duration as ChronoDuration, Local};
use rusqlite::{params, Connection, OptionalExtension, Row};
use uuid::Uuid;

use crate::models::{now_iso_string, ClipboardItem, CustomTagItem, DbStats};
use crate::pinyin_search::ParsedSearchQuery;

/// Snapshot of a deleted clipboard card so a 5-second Undo (`Ctrl+Z` / Toast button)
/// restores the row, its exact `SortOrder`, tags/pin state, and cached image bytes losslessly.
#[derive(Debug, Clone)]
pub struct DeletedCardBackup {
    pub item: ClipboardItem,
    pub sort_order: i64,
    pub image_bytes: Option<Vec<u8>>,
}

/// Disk footprint breakdown for CopyBox's local SQLite database and managed image cache.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StorageUsageStats {
    pub db_bytes: u64,
    pub images_bytes: u64,
    pub image_file_count: usize,
}

impl StorageUsageStats {
    pub fn total_bytes(self) -> u64 {
        self.db_bytes.saturating_add(self.images_bytes)
    }
}

pub struct DatabaseService {
    inner: Mutex<DbInner>,
}

struct DbInner {
    storage_dir: PathBuf,
    db_path: PathBuf,
    conn: Connection,
}

impl DatabaseService {
    pub fn open(storage_dir: impl AsRef<Path>) -> rusqlite::Result<Self> {
        let inner = open_inner(storage_dir.as_ref())?;
        Ok(Self {
            inner: Mutex::new(inner),
        })
    }

    pub fn switch_storage_directory(&self, new_dir: impl AsRef<Path>) -> rusqlite::Result<()> {
        let new_inner = open_inner(new_dir.as_ref())?;
        let mut guard = self.inner.lock().unwrap();
        *guard = new_inner;
        Ok(())
    }

    pub fn storage_dir(&self) -> PathBuf {
        self.inner.lock().unwrap().storage_dir.clone()
    }

    pub fn db_path(&self) -> PathBuf {
        self.inner.lock().unwrap().db_path.clone()
    }

    pub fn insert_item(&self, item: &mut ClipboardItem) -> rusqlite::Result<i64> {
        let guard = self.inner.lock().unwrap();
        if item.created_at.trim().is_empty() {
            item.created_at = now_iso_string();
        }
        let next_sort: i64 = guard
            .conn
            .query_row(
                "SELECT COALESCE(MAX(SortOrder), 0) + 1000 FROM ClipboardItems",
                [],
                |r| r.get(0),
            )
            .unwrap_or(1000);
        guard.conn.execute(
            "INSERT INTO ClipboardItems (ItemType, Content, Summary, SourceApp, SourceProcess, CreatedAt, IsPinned, CharCount, Sha256, CustomTag, OcrText, SortOrder)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                item.item_type,
                item.content,
                item.summary,
                item.source_app,
                item.source_process,
                item.created_at,
                if item.is_pinned { 1 } else { 0 },
                item.char_count,
                item.sha256,
                item.custom_tag,
                item.ocr_text,
                next_sort,
            ],
        )?;
        let id = guard.conn.last_insert_rowid();
        item.id = id;
        if item.is_image() {
            item.full_image_path = guard.storage_dir.join(&item.content).to_string_lossy().into_owned();
        }
        Ok(id)
    }

    pub fn get_recent_items(
        &self,
        search: &str,
        category: &str,
        limit: usize,
    ) -> rusqlite::Result<Vec<ClipboardItem>> {
        let guard = self.inner.lock().unwrap();
        let trimmed_search = search.trim();
        let parsed_query = ParsedSearchQuery::parse(trimmed_search);
        let has_search = !parsed_query.is_empty();

        // Fast SQL-only path when search is empty OR a single pure non-ASCII literal term
        // without structured `@app`/`#tag`/`/regex/`/`date:` filters.
        let use_rust_filter = has_search
            && (parsed_query.has_structured_filters()
                || parsed_query.text_terms.len() > 1
                || parsed_query.text_terms.iter().any(|t| {
                    t.len() >= 2 && t.is_ascii() && t.bytes().all(|b| b.is_ascii_alphanumeric())
                }));

        let mut conditions: Vec<String> = Vec::new();
        let mut bind_vals: Vec<String> = Vec::new();

        if has_search && !use_rust_filter {
            let idx = bind_vals.len() + 1;
            conditions.push(format!(
                "(Content LIKE ?{idx} OR Summary LIKE ?{idx} OR SourceApp LIKE ?{idx} OR CustomTag LIKE ?{idx} OR OcrText LIKE ?{idx})"
            ));
            bind_vals.push(format!("%{trimmed_search}%"));
        }

        let cat = category.trim();
        if !cat.is_empty() && !cat.eq_ignore_ascii_case("all") {
            if cat.eq_ignore_ascii_case("pinned") {
                conditions.push("IsPinned = 1".to_string());
            } else if cat
                .get(..4)
                .is_some_and(|p| p.eq_ignore_ascii_case("tag:"))
            {
                let tag_name = cat.get(4..).unwrap_or("").trim().to_string();
                let idx = bind_vals.len() + 1;
                conditions.push(format!("LOWER(CustomTag) = LOWER(?{idx})"));
                bind_vals.push(tag_name);
            } else {
                let idx = bind_vals.len() + 1;
                conditions.push(format!("LOWER(ItemType) = LOWER(?{idx})"));
                bind_vals.push(cat.to_string());
            }
        }

        let where_clause = if conditions.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", conditions.join(" AND "))
        };

        let sql_limit = if use_rust_filter {
            limit.max(2000)
        } else {
            limit
        };

        let sql = format!(
            "SELECT Id, ItemType, Content, Summary, SourceApp, SourceProcess, CreatedAt, IsPinned, CharCount, Sha256, CustomTag, OcrText
             FROM ClipboardItems
             {where_clause}
             ORDER BY IsPinned DESC, SortOrder DESC, CreatedAt DESC, Id DESC
             LIMIT {sql_limit}"
        );

        let mut stmt = guard.conn.prepare(&sql)?;
        let params_refs: Vec<&dyn rusqlite::ToSql> =
            bind_vals.iter().map(|s| s as &dyn rusqlite::ToSql).collect();

        let rows = stmt.query_map(params_refs.as_slice(), |row| {
            read_item_row(row, &guard.storage_dir)
        })?;

        let now = Local::now();
        let search_lower = trimmed_search.to_lowercase();
        let mut out = Vec::new();
        for r in rows {
            let mut it = r?;
            if use_rust_filter {
                let (matched, ocr_hit) = parsed_query.matches_item(&it, now);
                if !matched {
                    continue;
                }
                if it.is_image() && ocr_hit {
                    it.is_ocr_keyword_matched = true;
                }
                out.push(it);
                if out.len() >= limit {
                    break;
                }
            } else {
                if it.is_image()
                    && has_search
                    && !it.ocr_text.trim().is_empty()
                    && it.ocr_text.to_lowercase().contains(&search_lower)
                {
                    it.is_ocr_keyword_matched = true;
                }
                out.push(it);
            }
        }
        Ok(out)
    }

    /// Returns the genuinely most recently copied item ordered strictly by `CreatedAt DESC, Id DESC`
    /// (never biased by pinned cards or active filters), ideal for global `PastePlainLatest`.
    pub fn get_most_recently_copied_item(&self) -> rusqlite::Result<Option<ClipboardItem>> {
        let guard = self.inner.lock().unwrap();
        let dir = guard.storage_dir.clone();
        guard
            .conn
            .query_row(
                "SELECT Id, ItemType, Content, Summary, SourceApp, SourceProcess, CreatedAt, IsPinned, CharCount, Sha256, CustomTag, OcrText
                 FROM ClipboardItems
                 ORDER BY CreatedAt DESC, Id DESC
                 LIMIT 1",
                [],
                |row| read_item_row(row, &dir),
            )
            .optional()
    }

    pub fn get_latest_item_hash(&self) -> Option<String> {
        let guard = self.inner.lock().unwrap();
        guard
            .conn
            .query_row(
                "SELECT Sha256 FROM ClipboardItems ORDER BY CreatedAt DESC, Id DESC LIMIT 1",
                [],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()
            .ok()
            .flatten()
            .flatten()
    }

    pub fn toggle_pin(&self, id: i64) -> rusqlite::Result<()> {
        let guard = self.inner.lock().unwrap();
        guard.conn.execute(
            "UPDATE ClipboardItems SET IsPinned = CASE WHEN IsPinned = 1 THEN 0 ELSE 1 END WHERE Id = ?1",
            params![id],
        )?;
        Ok(())
    }

    pub fn promote_duplicate_by_hash(
        &self,
        sha256: &str,
        source_app: &str,
        source_process: &str,
    ) -> rusqlite::Result<Option<ClipboardItem>> {
        if sha256.trim().is_empty() {
            return Ok(None);
        }
        let guard = self.inner.lock().unwrap();
        let found: Option<ClipboardItem> = guard
            .conn
            .query_row(
                "SELECT Id, ItemType, Content, Summary, SourceApp, SourceProcess, CreatedAt, IsPinned, CharCount, Sha256, CustomTag, OcrText
                 FROM ClipboardItems
                 WHERE Sha256 = ?1
                 ORDER BY CreatedAt DESC, Id DESC
                 LIMIT 1",
                params![sha256],
                |row| read_item_row(row, &guard.storage_dir),
            )
            .optional()?;

        let Some(mut item) = found else {
            return Ok(None);
        };

        let now = now_iso_string();
        let next_app = if source_app.is_empty() {
            item.source_app.clone()
        } else {
            source_app.to_string()
        };
        let next_proc = if source_process.is_empty() {
            item.source_process.clone()
        } else {
            source_process.to_string()
        };

        let next_sort: i64 = guard
            .conn
            .query_row(
                "SELECT COALESCE(MAX(SortOrder), 0) + 1000 FROM ClipboardItems",
                [],
                |r| r.get(0),
            )
            .unwrap_or(1000);
        guard.conn.execute(
            "UPDATE ClipboardItems SET CreatedAt = ?1, SourceApp = ?2, SourceProcess = ?3, SortOrder = ?4 WHERE Id = ?5",
            params![now, next_app, next_proc, next_sort, item.id],
        )?;

        item.created_at = now;
        item.source_app = next_app;
        item.source_process = next_proc;
        Ok(Some(item))
    }

    pub fn get_item_by_id(&self, id: i64) -> rusqlite::Result<Option<ClipboardItem>> {
        let guard = self.inner.lock().unwrap();
        let mut stmt = guard.conn.prepare(
            "SELECT Id, ItemType, Content, Summary, SourceApp, SourceProcess, CreatedAt, IsPinned, CharCount, Sha256, CustomTag, OcrText
             FROM ClipboardItems WHERE Id = ?1 LIMIT 1",
        )?;
        let mut rows = stmt.query(params![id])?;
        if let Some(row) = rows.next()? {
            Ok(Some(read_item_row(row, &guard.storage_dir)?))
        } else {
            Ok(None)
        }
    }

    pub fn update_item_content_and_summary(
        &self,
        id: i64,
        item_type: &str,
        content: &str,
        summary: &str,
        sha256: &str,
    ) -> rusqlite::Result<bool> {
        let guard = self.inner.lock().unwrap();
        let char_count = content.chars().count() as i64;
        let changed = guard.conn.execute(
            "UPDATE ClipboardItems
             SET ItemType = ?1, Content = ?2, Summary = ?3, CharCount = ?4, Sha256 = ?5
             WHERE Id = ?6",
            params![item_type, content, summary, char_count, sha256, id],
        )?;
        Ok(changed > 0)
    }

    /// Updates ONLY the `Summary` (custom display name / note) of any card type (Text, Code,
    /// Image, or File) without touching its `Content`, `ItemType`, `Sha256`, or image path.
    pub fn update_item_summary(&self, id: i64, summary: &str) -> rusqlite::Result<bool> {
        let guard = self.inner.lock().unwrap();
        let changed = guard.conn.execute(
            "UPDATE ClipboardItems SET Summary = ?1 WHERE Id = ?2",
            params![summary, id],
        )?;
        Ok(changed > 0)
    }

    /// Persists a user-reordered sequence of card IDs (in top-to-bottom display order,
    /// i.e. descending `SortOrder`) by reassigning their existing `SortOrder` slots cleanly
    /// without disturbing hidden/filtered-out items.
    pub fn reorder_items_order(&self, ordered_ids: &[i64]) -> rusqlite::Result<bool> {
        if ordered_ids.len() < 2 {
            return Ok(false);
        }
        let mut guard = self.inner.lock().unwrap();
        let tx = guard.conn.transaction()?;

        let mut valid_ids: Vec<i64> = Vec::with_capacity(ordered_ids.len());
        let mut slots: Vec<i64> = Vec::with_capacity(ordered_ids.len());
        {
            let mut stmt = tx.prepare("SELECT COALESCE(SortOrder, 0) FROM ClipboardItems WHERE Id = ?1")?;
            for &id in ordered_ids {
                if let Some(s) = stmt.query_row(params![id], |r| r.get::<_, i64>(0)).optional()? {
                    valid_ids.push(id);
                    slots.push(s);
                }
            }
        }
        if valid_ids.len() < 2 {
            return Ok(false);
        }

        slots.sort_unstable_by(|a, b| b.cmp(a));
        let strictly_desc = slots.windows(2).all(|w| w[0] > w[1]);
        if !strictly_desc {
            // Renormalize entire table cleanly if any duplicate/zero SortOrder values existed
            let all_ids: Vec<i64> = {
                let mut stmt = tx.prepare(
                    "SELECT Id FROM ClipboardItems ORDER BY COALESCE(SortOrder, 0) ASC, CreatedAt ASC, Id ASC",
                )?;
                let rows = stmt.query_map([], |r| r.get::<_, i64>(0))?;
                rows.filter_map(Result::ok).collect()
            };
            {
                let mut upd = tx.prepare("UPDATE ClipboardItems SET SortOrder = ?1 WHERE Id = ?2")?;
                for (i, id) in all_ids.into_iter().enumerate() {
                    upd.execute(params![(i as i64 + 1) * 1000, id])?;
                }
            }
            slots.clear();
            {
                let mut stmt = tx.prepare("SELECT COALESCE(SortOrder, 0) FROM ClipboardItems WHERE Id = ?1")?;
                for &id in &valid_ids {
                    if let Some(s) = stmt.query_row(params![id], |r| r.get::<_, i64>(0)).optional()? {
                        slots.push(s);
                    }
                }
            }
            slots.sort_unstable_by(|a, b| b.cmp(a));
        }

        {
            let mut upd = tx.prepare("UPDATE ClipboardItems SET SortOrder = ?1 WHERE Id = ?2")?;
            for (&id, &slot) in valid_ids.iter().zip(slots.iter()) {
                upd.execute(params![slot, id])?;
            }
        }

        tx.commit()?;
        Ok(true)
    }

    pub fn delete_item(&self, id: i64) -> rusqlite::Result<()> {
        let guard = self.inner.lock().unwrap();
        guard
            .conn
            .execute("DELETE FROM ClipboardItems WHERE Id = ?1", params![id])?;
        cleanup_orphan_images(&guard.conn, &guard.storage_dir);
        Ok(())
    }

    /// Deletes one or more items and captures lossless `DeletedCardBackup` snapshots (including
    /// cached image PNG/WebP bytes if any) so the user can undo accidental deletion within 5s.
    pub fn delete_items_with_backup(&self, ids: &[i64]) -> rusqlite::Result<Vec<DeletedCardBackup>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut guard = self.inner.lock().unwrap();
        let storage_dir = guard.storage_dir.clone();
        let mut backups = Vec::with_capacity(ids.len());
        {
            let mut stmt = guard.conn.prepare(
                "SELECT Id, ItemType, Content, Summary, SourceApp, SourceProcess, CreatedAt, IsPinned, CharCount, Sha256, CustomTag, OcrText, COALESCE(SortOrder, 0)
                 FROM ClipboardItems WHERE Id = ?1 LIMIT 1",
            )?;
            for &id in ids {
                if let Some((item, sort_order)) = stmt
                    .query_row(params![id], |row| {
                        let it = read_item_row(row, &storage_dir)?;
                        let so: i64 = row.get(12).unwrap_or(0);
                        Ok((it, so))
                    })
                    .optional()?
                {
                    let image_bytes = if item.is_image() && !item.full_image_path.is_empty() {
                        // Cap undo in-memory image snapshot at 12 MB per image to stay lightweight
                        fs::metadata(&item.full_image_path)
                            .ok()
                            .filter(|m| m.len() <= 12 * 1024 * 1024)
                            .and_then(|_| fs::read(&item.full_image_path).ok())
                    } else {
                        None
                    };
                    backups.push(DeletedCardBackup {
                        item,
                        sort_order,
                        image_bytes,
                    });
                }
            }
        }
        if backups.is_empty() {
            return Ok(backups);
        }
        {
            let tx = guard.conn.transaction()?;
            {
                let mut del = tx.prepare("DELETE FROM ClipboardItems WHERE Id = ?1")?;
                for b in &backups {
                    del.execute(params![b.item.id])?;
                }
            }
            tx.commit()?;
        }
        cleanup_orphan_images(&guard.conn, &storage_dir);
        Ok(backups)
    }

    /// Restores previously captured `DeletedCardBackup` snapshots back into SQLite and disk cache.
    pub fn restore_deleted_backups(&self, backups: &[DeletedCardBackup]) -> rusqlite::Result<usize> {
        if backups.is_empty() {
            return Ok(0);
        }
        let mut guard = self.inner.lock().unwrap();
        let storage_dir = guard.storage_dir.clone();
        let mut restored = 0usize;

        for b in backups {
            if b.item.is_image() {
                if let Some(ref bytes) = b.image_bytes {
                    let target_path = storage_dir.join(&b.item.content);
                    if !target_path.exists() {
                        if let Some(parent) = target_path.parent() {
                            let _ = fs::create_dir_all(parent);
                        }
                        let _ = fs::write(&target_path, bytes);
                    }
                }
            }
        }

        let tx = guard.conn.transaction()?;
        for b in backups {
            let it = &b.item;
            let n = tx.execute(
                "INSERT OR IGNORE INTO ClipboardItems
                 (Id, ItemType, Content, Summary, SourceApp, SourceProcess, CreatedAt, IsPinned, CharCount, Sha256, CustomTag, OcrText, SortOrder)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                params![
                    it.id,
                    it.item_type,
                    it.content,
                    it.summary,
                    it.source_app,
                    it.source_process,
                    it.created_at,
                    if it.is_pinned { 1 } else { 0 },
                    it.char_count,
                    it.sha256,
                    it.custom_tag,
                    it.ocr_text,
                    b.sort_order,
                ],
            )?;
            if n > 0 {
                restored += 1;
            }
        }
        tx.commit()?;
        Ok(restored)
    }

    /// Computes live disk space occupied by `clipboard.db` (+ WAL/SHM) and CopyBox-managed images.
    pub fn get_storage_usage(&self) -> StorageUsageStats {
        let guard = self.inner.lock().unwrap();
        let mut db_bytes = fs::metadata(&guard.db_path).map(|m| m.len()).unwrap_or(0);
        for suffix in ["-wal", "-shm"] {
            let mut p = guard.db_path.as_os_str().to_os_string();
            p.push(suffix);
            db_bytes = db_bytes.saturating_add(fs::metadata(PathBuf::from(p)).map(|m| m.len()).unwrap_or(0));
        }

        let mut images_bytes = 0u64;
        let mut image_file_count = 0usize;
        let img_dir = guard.storage_dir.join("images");
        if let Ok(rd) = fs::read_dir(&img_dir) {
            for ent in rd.flatten() {
                let p = ent.path();
                if !p.is_file() {
                    continue;
                }
                let fname = p
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or_default();
                if !is_copybox_managed_cache_image(fname) {
                    continue;
                }
                image_file_count += 1;
                if let Ok(meta) = ent.metadata() {
                    images_bytes = images_bytes.saturating_add(meta.len());
                }
            }
        }

        StorageUsageStats {
            db_bytes,
            images_bytes,
            image_file_count,
        }
    }

    /// Reclaims storage by removing unpinned, untagged images older than `older_than_days`
    /// (plus any orphaned CopyBox-managed cache files). Strictly protects pinned & tagged items
    /// and never touches non-CopyBox user files.
    pub fn clean_old_unpinned_images(&self, older_than_days: i64) -> rusqlite::Result<(usize, u64)> {
        let before = self.get_storage_usage();
        let guard = self.inner.lock().unwrap();
        let cutoff = (Local::now() - ChronoDuration::days(older_than_days.max(0)))
            .format("%Y-%m-%dT%H:%M:%S")
            .to_string();

        // Capture candidate relative image paths before deleting their rows so we can reclaim
        // unreferenced managed cache files immediately (without waiting for the 15s grace cutoff).
        let candidate_paths: Vec<String> = {
            let mut stmt = guard.conn.prepare(
                "SELECT Content FROM ClipboardItems
                 WHERE ItemType = 'Image'
                   AND IsPinned = 0
                   AND (CustomTag IS NULL OR CustomTag = '')
                   AND CreatedAt < ?1",
            )?;
            let rows = stmt.query_map(params![&cutoff], |r| r.get::<_, String>(0))?;
            rows.filter_map(Result::ok).collect()
        };

        let deleted_rows = guard.conn.execute(
            "DELETE FROM ClipboardItems
             WHERE ItemType = 'Image'
               AND IsPinned = 0
               AND (CustomTag IS NULL OR CustomTag = '')
               AND CreatedAt < ?1",
            params![cutoff],
        )?;

        if deleted_rows > 0 {
            let mut still_referenced: HashSet<String> = HashSet::new();
            if let Ok(mut stmt) = guard
                .conn
                .prepare("SELECT Content FROM ClipboardItems WHERE ItemType = 'Image'")
            {
                if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
                    for rel in rows.flatten() {
                        if let Some(fname) = Path::new(&rel).file_name() {
                            still_referenced.insert(fname.to_string_lossy().to_ascii_lowercase());
                        }
                    }
                }
            }
            for rel in candidate_paths {
                let p = guard.storage_dir.join(&rel);
                if let Some(fname) = p.file_name().and_then(|s| s.to_str()) {
                    if is_copybox_managed_cache_image(fname)
                        && !still_referenced.contains(&fname.to_ascii_lowercase())
                    {
                        let _ = fs::remove_file(&p);
                    }
                }
            }
            let _ = guard.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        }
        cleanup_orphan_images(&guard.conn, &guard.storage_dir);
        drop(guard);

        let after = self.get_storage_usage();
        let freed = before.total_bytes().saturating_sub(after.total_bytes());
        Ok((deleted_rows, freed))
    }

    pub fn clear_all(&self) -> rusqlite::Result<()> {
        let guard = self.inner.lock().unwrap();
        // Protect pinned items and tagged items from clear-all
        guard.conn.execute(
            "DELETE FROM ClipboardItems WHERE IsPinned = 0 AND (CustomTag IS NULL OR CustomTag = '')",
            [],
        )?;
        cleanup_orphan_images(&guard.conn, &guard.storage_dir);
        Ok(())
    }

    pub fn prune_old_items_and_orphan_images(&self, max_non_protected: i32) -> rusqlite::Result<usize> {
        let guard = self.inner.lock().unwrap();
        let mut deleted = 0usize;
        if max_non_protected > 0 {
            deleted = guard.conn.execute(
                "DELETE FROM ClipboardItems
                 WHERE Id IN (
                     SELECT Id FROM ClipboardItems
                     WHERE IsPinned = 0 AND (CustomTag IS NULL OR CustomTag = '')
                     ORDER BY CreatedAt DESC, Id DESC
                     LIMIT -1 OFFSET ?1
                 )",
                params![max_non_protected],
            )?;
        }
        // Only walk & stat the images/ directory when rows were actually pruned!
        if deleted > 0 {
            cleanup_orphan_images(&guard.conn, &guard.storage_dir);
        }
        Ok(deleted)
    }

    pub fn count_images_missing_ocr(&self) -> i64 {
        let guard = self.inner.lock().unwrap();
        guard
            .conn
            .query_row(
                "SELECT COUNT(*) FROM ClipboardItems WHERE ItemType = 'Image' AND (OcrText IS NULL OR OcrText = '')",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0)
    }

    pub fn get_images_missing_ocr(&self, limit: usize) -> rusqlite::Result<Vec<ClipboardItem>> {
        let guard = self.inner.lock().unwrap();
        let mut stmt = guard.conn.prepare(
            "SELECT Id, ItemType, Content, Summary, SourceApp, SourceProcess, CreatedAt, IsPinned, CharCount, Sha256, CustomTag, OcrText
             FROM ClipboardItems
             WHERE ItemType = 'Image' AND (OcrText IS NULL OR OcrText = '')
             ORDER BY CreatedAt DESC, Id DESC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| read_item_row(r, &guard.storage_dir))?;
        rows.collect()
    }

    pub fn get_pinned_and_tagged_text_items(&self) -> rusqlite::Result<Vec<ClipboardItem>> {
        let guard = self.inner.lock().unwrap();
        let mut stmt = guard.conn.prepare(
            "SELECT Id, ItemType, Content, Summary, SourceApp, SourceProcess, CreatedAt, IsPinned, CharCount, Sha256, CustomTag, OcrText
             FROM ClipboardItems
             WHERE ItemType != 'Image' AND (IsPinned = 1 OR (CustomTag IS NOT NULL AND CustomTag != ''))
             ORDER BY CreatedAt DESC, Id DESC",
        )?;
        let rows = stmt.query_map([], |r| read_item_row(r, &guard.storage_dir))?;
        rows.collect()
    }

    pub fn merge_backup_tags_and_items(
        &self,
        tags: &[CustomTagItem],
        snippets: &[ClipboardItem],
    ) -> rusqlite::Result<usize> {
        let guard = self.inner.lock().unwrap();
        let mut added = 0usize;

        for t in tags {
            let name = t.tag_name.trim();
            if name.is_empty() {
                continue;
            }
            let icon = if t.tag_icon.trim().is_empty() {
                "🏷️"
            } else {
                t.tag_icon.trim()
            };
            let created = if t.created_at.trim().is_empty() {
                now_iso_string()
            } else {
                t.created_at.clone()
            };
            guard.conn.execute(
                "INSERT OR IGNORE INTO CustomTags (TagName, TagIcon, SortOrder, CreatedAt) VALUES (?1, ?2, ?3, ?4)",
                params![name, icon, t.sort_order, created],
            )?;
        }

        let mut next_sort: i64 = guard
            .conn
            .query_row(
                "SELECT COALESCE(MAX(SortOrder), 0) FROM ClipboardItems",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);

        for s in snippets {
            if s.content.is_empty() || s.is_image() {
                continue;
            }
            if !s.sha256.trim().is_empty() {
                let exists: i64 = guard.conn.query_row(
                    "SELECT COUNT(*) FROM ClipboardItems WHERE Sha256 = ?1 AND Content = ?2",
                    params![s.sha256, s.content],
                    |r| r.get(0),
                )?;
                if exists > 0 {
                    continue;
                }
            }
            let itype = if s.item_type.trim().is_empty() {
                "Text"
            } else {
                s.item_type.as_str()
            };
            let app = if s.source_app.trim().is_empty() {
                "BackupImport"
            } else {
                s.source_app.as_str()
            };
            let created = if s.created_at.trim().is_empty() {
                now_iso_string()
            } else {
                s.created_at.clone()
            };
            let chars = if s.char_count > 0 {
                s.char_count
            } else {
                s.content.chars().count() as i64
            };
            next_sort += 1000;
            guard.conn.execute(
                "INSERT INTO ClipboardItems (ItemType, Content, Summary, SourceApp, SourceProcess, CreatedAt, IsPinned, CharCount, Sha256, CustomTag, OcrText, SortOrder)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, '', ?11)",
                params![
                    itype,
                    s.content,
                    s.summary,
                    app,
                    s.source_process,
                    created,
                    if s.is_pinned { 1 } else { 0 },
                    chars,
                    s.sha256,
                    s.custom_tag,
                    next_sort,
                ],
            )?;
            added += 1;
        }
        Ok(added)
    }

    pub fn get_custom_tags(&self) -> rusqlite::Result<Vec<CustomTagItem>> {
        let guard = self.inner.lock().unwrap();
        let mut stmt = guard.conn.prepare(
            "SELECT Id, TagName, TagIcon, SortOrder, CreatedAt FROM CustomTags ORDER BY SortOrder ASC, Id ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(CustomTagItem {
                id: r.get(0)?,
                tag_name: r.get(1)?,
                tag_icon: r.get::<_, Option<String>>(2)?.unwrap_or_else(|| "🏷️".to_string()),
                sort_order: r.get::<_, Option<i32>>(3)?.unwrap_or(0),
                created_at: r.get::<_, Option<String>>(4)?.unwrap_or_else(now_iso_string),
            })
        })?;
        rows.collect()
    }

    pub fn add_custom_tag(&self, tag_name: &str, tag_icon: &str) -> rusqlite::Result<bool> {
        let clean = tag_name.trim();
        if clean.is_empty() {
            return Ok(false);
        }
        let icon = if tag_icon.trim().is_empty() {
            "🏷️"
        } else {
            tag_icon.trim()
        };
        let guard = self.inner.lock().unwrap();
        let existing: i64 = guard.conn.query_row(
            "SELECT COUNT(*) FROM CustomTags WHERE LOWER(TagName) = LOWER(?1)",
            params![clean],
            |r| r.get(0),
        )?;
        if existing > 0 {
            return Ok(false);
        }
        guard.conn.execute(
            "INSERT INTO CustomTags (TagName, TagIcon, SortOrder, CreatedAt)
             VALUES (?1, ?2, (SELECT COALESCE(MAX(SortOrder), 0) + 1 FROM CustomTags), ?3)",
            params![clean, icon, now_iso_string()],
        )?;
        Ok(true)
    }

    pub fn delete_custom_tag(&self, tag_name: &str) -> rusqlite::Result<()> {
        let clean = tag_name.trim();
        if clean.is_empty() {
            return Ok(());
        }
        let mut guard = self.inner.lock().unwrap();
        let tx = guard.conn.transaction()?;
        tx.execute(
            "DELETE FROM CustomTags WHERE LOWER(TagName) = LOWER(?1)",
            params![clean],
        )?;
        tx.execute(
            "UPDATE ClipboardItems SET CustomTag = '' WHERE LOWER(CustomTag) = LOWER(?1)",
            params![clean],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn set_item_custom_tag(&self, item_id: i64, tag_name: &str) -> rusqlite::Result<()> {
        let guard = self.inner.lock().unwrap();
        guard.conn.execute(
            "UPDATE ClipboardItems SET CustomTag = ?1 WHERE Id = ?2",
            params![tag_name.trim(), item_id],
        )?;
        Ok(())
    }

    pub fn update_item_ocr_text(&self, item_id: i64, ocr_text: &str) -> rusqlite::Result<()> {
        let guard = self.inner.lock().unwrap();
        guard.conn.execute(
            "UPDATE ClipboardItems SET OcrText = ?1 WHERE Id = ?2",
            params![ocr_text.trim(), item_id],
        )?;
        Ok(())
    }

    pub fn get_stats(&self) -> DbStats {
        let guard = self.inner.lock().unwrap();
        let db_size_bytes = fs::metadata(&guard.db_path).map(|m| m.len()).unwrap_or(0);
        let (total_count, pinned_count) = guard
            .conn
            .query_row(
                "SELECT COUNT(*), COALESCE(SUM(CASE WHEN IsPinned = 1 THEN 1 ELSE 0 END), 0) FROM ClipboardItems",
                [],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
            )
            .unwrap_or((0, 0));

        let mut image_count = 0i64;
        let mut images_size_bytes = 0u64;
        let images_dir = guard.storage_dir.join("images");
        if let Ok(entries) = fs::read_dir(images_dir) {
            for e in entries.flatten() {
                if let Ok(md) = e.metadata() {
                    if md.is_file() {
                        image_count += 1;
                        images_size_bytes += md.len();
                    }
                }
            }
        }

        DbStats {
            db_size_bytes,
            total_count,
            pinned_count,
            image_count,
            images_size_bytes,
        }
    }
}

fn resolve_db_path(storage_dir: &Path) -> PathBuf {
    let default_db = storage_dir.join("clipboard.db");
    let alias_db = storage_dir.join("clipvault.db");
    if !default_db.exists() && alias_db.exists() {
        alias_db
    } else {
        default_db
    }
}

fn open_inner(storage_dir: &Path) -> rusqlite::Result<DbInner> {
    let _ = fs::create_dir_all(storage_dir);
    let _ = fs::create_dir_all(storage_dir.join("images"));
    let db_path = resolve_db_path(storage_dir);
    let conn = Connection::open(&db_path)?;
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA busy_timeout = 3000;
         PRAGMA cache_size = -8000;
         PRAGMA temp_store = MEMORY;

         CREATE TABLE IF NOT EXISTS ClipboardItems (
             Id INTEGER PRIMARY KEY AUTOINCREMENT,
             ItemType TEXT NOT NULL,
             Content TEXT NOT NULL,
             Summary TEXT NOT NULL,
             SourceApp TEXT,
             SourceProcess TEXT,
             CreatedAt TEXT NOT NULL,
             IsPinned INTEGER DEFAULT 0,
             CharCount INTEGER DEFAULT 0,
             Sha256 TEXT,
             CustomTag TEXT DEFAULT '',
             OcrText TEXT DEFAULT '',
             SortOrder INTEGER DEFAULT 0
         );

         CREATE TABLE IF NOT EXISTS CustomTags (
             Id INTEGER PRIMARY KEY AUTOINCREMENT,
             TagName TEXT NOT NULL UNIQUE COLLATE NOCASE,
             TagIcon TEXT DEFAULT '🏷️',
             SortOrder INTEGER DEFAULT 0,
             CreatedAt TEXT NOT NULL
         );

         CREATE INDEX IF NOT EXISTS idx_items_created ON ClipboardItems(CreatedAt DESC);
         CREATE INDEX IF NOT EXISTS idx_items_sha256 ON ClipboardItems(Sha256);
         CREATE INDEX IF NOT EXISTS idx_items_pinned ON ClipboardItems(IsPinned);",
    )?;

    ensure_v3_columns(&conn)?;

    let _ = conn.execute(
        "DELETE FROM ClipboardItems WHERE ItemType = 'Text' AND (Content LIKE 'images\\%.png' OR Content LIKE 'images/%.png')",
        [],
    );

    seed_if_empty(&conn)?;

    Ok(DbInner {
        storage_dir: storage_dir.to_path_buf(),
        db_path,
        conn,
    })
}

fn ensure_v3_columns(conn: &Connection) -> rusqlite::Result<()> {
    let mut has_tag = false;
    let mut has_ocr = false;
    let mut has_sort_order = false;
    {
        let mut stmt = conn.prepare("PRAGMA table_info(ClipboardItems)")?;
        let cols = stmt.query_map([], |r| r.get::<_, String>(1))?;
        for col in cols.flatten() {
            if col.eq_ignore_ascii_case("CustomTag") {
                has_tag = true;
            } else if col.eq_ignore_ascii_case("OcrText") {
                has_ocr = true;
            } else if col.eq_ignore_ascii_case("SortOrder") {
                has_sort_order = true;
            }
        }
    }
    if !has_tag {
        conn.execute("ALTER TABLE ClipboardItems ADD COLUMN CustomTag TEXT DEFAULT ''", [])?;
    }
    if !has_ocr {
        conn.execute("ALTER TABLE ClipboardItems ADD COLUMN OcrText TEXT DEFAULT ''", [])?;
    }
    if !has_sort_order {
        conn.execute("ALTER TABLE ClipboardItems ADD COLUMN SortOrder INTEGER DEFAULT 0", [])?;
        let ids: Vec<i64> = {
            let mut stmt =
                conn.prepare("SELECT Id FROM ClipboardItems ORDER BY CreatedAt ASC, Id ASC")?;
            let rows = stmt.query_map([], |r| r.get::<_, i64>(0))?;
            rows.filter_map(Result::ok).collect()
        };
        if !ids.is_empty() {
            let tx = conn.unchecked_transaction()?;
            {
                let mut upd =
                    tx.prepare("UPDATE ClipboardItems SET SortOrder = ?1 WHERE Id = ?2")?;
                for (i, id) in ids.into_iter().enumerate() {
                    upd.execute(params![(i as i64 + 1) * 1000, id])?;
                }
            }
            tx.commit()?;
        }
    }
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_items_custom_tag ON ClipboardItems(CustomTag)",
        [],
    )?;
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_items_pinned_sort ON ClipboardItems(IsPinned DESC, SortOrder DESC, CreatedAt DESC, Id DESC)",
        [],
    )?;
    Ok(())
}

fn seed_if_empty(conn: &Connection) -> rusqlite::Result<()> {
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM ClipboardItems", [], |r| r.get(0))?;
    if count > 0 {
        return Ok(());
    }
    let now = now_iso_string();
    let seeds = [
        (
            "Code",
            "{\n  \"app\": \"CopyBox\",\n  \"version\": \"4.9.4\",\n  \"engine\": \"Rust + Direct2D\"\n}",
            "[代码] JSON Config",
            "VS Code",
            "Code.exe",
        ),
        (
            "Text",
            "欢迎使用 CopyBox v4.9.4 纯 Rust 原生版：文件卡片四态输出、千条历史零卡顿虚拟化、Win+V 接管与本地离线隐私守护。",
            "欢迎使用 CopyBox v4.9.4 纯 Rust 原生版",
            "CopyBox",
            "CopyBox.exe",
        ),
    ];
    for (idx, (itype, content, summary, app, proc_name)) in seeds.into_iter().enumerate() {
        conn.execute(
            "INSERT INTO ClipboardItems (ItemType, Content, Summary, SourceApp, SourceProcess, CreatedAt, IsPinned, CharCount, Sha256, CustomTag, OcrText, SortOrder)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7, ?8, '', '', ?9)",
            params![
                itype,
                content,
                summary,
                app,
                proc_name,
                now,
                content.chars().count() as i64,
                Uuid::new_v4().simple().to_string(),
                (idx as i64 + 1) * 1000,
            ],
        )?;
    }
    Ok(())
}

fn read_item_row(r: &Row<'_>, storage_dir: &Path) -> rusqlite::Result<ClipboardItem> {
    let item_type: String = r.get(1)?;
    let content: String = r.get(2)?;
    let full_image_path = if item_type.eq_ignore_ascii_case("Image") {
        storage_dir.join(&content).to_string_lossy().into_owned()
    } else {
        String::new()
    };
    Ok(ClipboardItem {
        id: r.get(0)?,
        item_type,
        content,
        summary: r.get(3)?,
        source_app: r.get::<_, Option<String>>(4)?.unwrap_or_default(),
        source_process: r.get::<_, Option<String>>(5)?.unwrap_or_default(),
        created_at: r.get(6)?,
        is_pinned: r.get::<_, i64>(7)? == 1,
        char_count: r.get(8)?,
        sha256: r.get::<_, Option<String>>(9)?.unwrap_or_default(),
        custom_tag: r.get::<_, Option<String>>(10)?.unwrap_or_default(),
        ocr_text: r.get::<_, Option<String>>(11)?.unwrap_or_default(),
        full_image_path,
        is_ocr_keyword_matched: false,
    })
}

/// Returns `true` ONLY for auto-generated CopyBox image cache filenames
/// (`<64-hex-sha256>.png` / `.webp` or legacy `<32-hex-uuid>.png` / `.webp`).
/// Guarantees `cleanup_orphan_images` NEVER deletes unrelated user files even if
/// `CopyBox.exe` is placed directly on Desktop next to an existing `images/` folder!
pub fn is_copybox_managed_cache_image(file_name: &str) -> bool {
    let lower = file_name.trim().to_ascii_lowercase();
    let stem = if let Some(s) = lower.strip_suffix(".png") {
        s
    } else if let Some(s) = lower.strip_suffix(".webp") {
        s
    } else {
        return false;
    };
    (stem.len() == 64 || stem.len() == 32) && stem.bytes().all(|b| b.is_ascii_hexdigit())
}

fn cleanup_orphan_images(conn: &Connection, storage_dir: &Path) {
    let images_dir = storage_dir.join("images");
    if !images_dir.is_dir() {
        return;
    }

    let mut referenced: HashSet<String> = HashSet::new();
    if let Ok(mut stmt) = conn.prepare("SELECT Content FROM ClipboardItems WHERE ItemType = 'Image'") {
        if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
            for rel in rows.flatten() {
                if let Some(fname) = Path::new(&rel).file_name() {
                    referenced.insert(fname.to_string_lossy().to_ascii_lowercase());
                }
            }
        }
    }

    let safe_cutoff = SystemTime::now()
        .checked_sub(Duration::from_secs(15))
        .unwrap_or(SystemTime::UNIX_EPOCH);

    if let Ok(entries) = fs::read_dir(&images_dir) {
        for e in entries.flatten() {
            let p = e.path();
            if !p.is_file() {
                continue;
            }
            let Some(name) = p.file_name() else { continue };
            let name_lower = name.to_string_lossy().to_ascii_lowercase();
            if !is_copybox_managed_cache_image(&name_lower) {
                continue;
            }
            if referenced.contains(&name_lower) {
                continue;
            }
            if let Ok(md) = e.metadata() {
                if let Ok(modified) = md.modified() {
                    if modified < safe_cutoff {
                        let _ = fs::remove_file(&p);
                    }
                }
            }
        }
    }
}
