use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

use chrono::{Duration as ChronoDuration, Local};
use rusqlite::{params, Connection, OptionalExtension, Row};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::models::{
    now_iso_string, parse_iso_datetime, ClipboardItem, CustomTagItem, DbStats, RichFormatPayload,
    SnippetItem, LIST_PREVIEW_CONTENT_MAX_CHARS,
};
use crate::pinyin_search::{field_matches_term, ParsedSearchQuery};
use crate::rich_compress::{compress_rich_bytes, decompress_rich_bytes};

/// Maximum single decompressed rich-format payload size accepted from SQLite (32 MiB hard safety cap).
const MAX_RICH_DECOMPRESS_BYTES: usize = 32 * 1024 * 1024;
/// Maximum compressed rich-format bytes buffered in RAM for 5-second Delete Undo (2 MiB per card).
const MAX_UNDO_RICH_COMPRESSED_BYTES: usize = 2 * 1024 * 1024;
/// Maximum cumulative attachment bytes buffered across a single batch delete (32 MiB hard RAM cap).
const MAX_UNDO_BATCH_TOTAL_BYTES: usize = 32 * 1024 * 1024;

/// Snapshot of a deleted clipboard card so a 5-second Undo (`Ctrl+Z` / Toast button)
/// restores the row, its exact `SortOrder`, tags/pin state, cached image bytes,
/// and compressed rich-format payloads losslessly.
#[derive(Debug, Clone)]
pub struct DeletedCardBackup {
    pub item: ClipboardItem,
    pub sort_order: i64,
    pub image_bytes: Option<Vec<u8>>,
    /// `(FormatName, compressed_payload_blob, raw_size)`
    pub rich_formats: Vec<(String, Vec<u8>, i64)>,
}

/// Disk footprint breakdown for CopyBox's local SQLite database and managed image cache.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StorageUsageStats {
    pub db_bytes: u64,
    pub images_bytes: u64,
    pub image_file_count: usize,
    pub rich_bytes: u64,
    pub rich_item_count: usize,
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

    fn lock_inner(&self) -> MutexGuard<'_, DbInner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Flushes WAL frames into the main SQLite database file so directory migration
    /// copies a complete, up-to-date snapshot without losing uncheckpointed history.
    pub fn checkpoint_wal(&self) {
        let guard = self.lock_inner();
        let _ = guard.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
    }

    /// Asks SQLite to release as much idle page-cache & lookaside heap memory as possible
    /// back to the process allocator (called on idle sleep and manual TrimMemoryNow).
    pub fn shrink_memory(&self) {
        let guard = self.lock_inner();
        let _ = guard.conn.execute_batch("PRAGMA shrink_memory;");
    }

    pub fn switch_storage_directory(&self, new_dir: impl AsRef<Path>) -> rusqlite::Result<()> {
        let new_inner = open_inner(new_dir.as_ref())?;
        let mut guard = self.lock_inner();
        *guard = new_inner;
        Ok(())
    }

    pub fn storage_dir(&self) -> PathBuf {
        self.lock_inner().storage_dir.clone()
    }

    pub fn db_path(&self) -> PathBuf {
        self.lock_inner().db_path.clone()
    }

    pub fn insert_item(&self, item: &mut ClipboardItem) -> rusqlite::Result<i64> {
        if item.created_at.trim().is_empty() {
            item.created_at = now_iso_string();
        }
        let rich_to_save = std::mem::take(&mut item.pending_rich_formats);
        let (rich_mask, rich_raw_total) = if !item.is_image() && !item.is_file() {
            compute_rich_meta(&rich_to_save)
        } else {
            (0u32, 0i64)
        };
        // Compress rich payloads OFF the global DB mutex so large HTML/RTF copies never block UI queries!
        let compressed_rich: Vec<(String, Vec<u8>, i64)> = if rich_mask != 0 {
            rich_to_save
                .into_iter()
                .filter(|rf| rf.mask_bit() != 0 && !rf.raw_bytes.is_empty())
                .filter_map(|rf| {
                    let raw_len = rf.raw_bytes.len() as i64;
                    let comp = compress_rich_bytes(&rf.raw_bytes);
                    if comp.is_empty() {
                        None
                    } else {
                        Some((rf.format_name, comp, raw_len))
                    }
                })
                .collect()
        } else {
            Vec::new()
        };

        let mut guard = self.lock_inner();
        let tx = guard.conn.transaction()?;
        let next_sort: i64 = tx
            .query_row(
                "SELECT COALESCE(MAX(SortOrder), 0) + 1000 FROM ClipboardItems",
                [],
                |r| r.get(0),
            )
            .unwrap_or(1000);
        tx.execute(
            "INSERT INTO ClipboardItems (ItemType, Content, Summary, SourceApp, SourceProcess, CreatedAt, IsPinned, CharCount, Sha256, CustomTag, OcrText, SortOrder, RichFormatMask, RichBytes)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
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
                rich_mask as i64,
                rich_raw_total,
            ],
        )?;
        let id = tx.last_insert_rowid();
        if !compressed_rich.is_empty() {
            let mut ins_rich = tx.prepare(
                "INSERT OR REPLACE INTO ClipboardRichFormats (ItemId, FormatName, Payload, RawSize)
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            for (fmt_name, compressed, raw_len) in &compressed_rich {
                ins_rich.execute(params![id, fmt_name, compressed, raw_len])?;
            }
        }
        tx.commit()?;
        item.id = id;
        item.rich_format_mask = rich_mask;
        item.rich_total_bytes = rich_raw_total;
        if item.is_image() {
            item.full_image_path = join_storage_rel_path(&guard.storage_dir, &item.content)
                .to_string_lossy()
                .into_owned();
        }
        Ok(id)
    }

    /// Saves or replaces rich-format payloads (`HTML Format` / `Rich Text Format`) for an existing
    /// item (e.g. upgrading a deduplicated plain-text row when the user re-copies it with formatting).
    pub fn save_item_rich_formats(
        &self,
        item_id: i64,
        formats: &[RichFormatPayload],
    ) -> rusqlite::Result<(u32, i64)> {
        let (mask, raw_total) = compute_rich_meta(formats);
        // Compress OFF the global DB mutex so UI reads never stall on big rich payloads!
        let compressed_rich: Vec<(&str, Vec<u8>, i64)> = if mask != 0 {
            formats
                .iter()
                .filter(|rf| rf.mask_bit() != 0 && !rf.raw_bytes.is_empty())
                .filter_map(|rf| {
                    let comp = compress_rich_bytes(&rf.raw_bytes);
                    if comp.is_empty() {
                        None
                    } else {
                        Some((rf.format_name.as_str(), comp, rf.raw_bytes.len() as i64))
                    }
                })
                .collect()
        } else {
            Vec::new()
        };
        let mut guard = self.lock_inner();
        let tx = guard.conn.transaction()?;
        tx.execute("DELETE FROM ClipboardRichFormats WHERE ItemId = ?1", params![item_id])?;
        if !compressed_rich.is_empty() {
            let mut ins = tx.prepare(
                "INSERT OR REPLACE INTO ClipboardRichFormats (ItemId, FormatName, Payload, RawSize)
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            for (fmt_name, compressed, raw_len) in &compressed_rich {
                ins.execute(params![item_id, fmt_name, compressed, raw_len])?;
            }
        }
        tx.execute(
            "UPDATE ClipboardItems SET RichFormatMask = ?1, RichBytes = ?2 WHERE Id = ?3",
            params![mask as i64, raw_total, item_id],
        )?;
        tx.commit()?;
        Ok((mask, raw_total))
    }

    /// Lazily loads & decompresses all rich formats attached to `item_id` strictly on-demand
    /// when pasting/copying in Rich mode (zero resident RAM in the card list!).
    pub fn get_item_rich_formats(&self, item_id: i64) -> rusqlite::Result<Vec<RichFormatPayload>> {
        let compressed_rows: Vec<(String, Vec<u8>)> = {
            let guard = self.lock_inner();
            let mut stmt = guard.conn.prepare(
                "SELECT FormatName, Payload FROM ClipboardRichFormats WHERE ItemId = ?1 ORDER BY FormatName ASC",
            )?;
            let rows = stmt.query_map(params![item_id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?))
            })?;
            rows.flatten().collect()
        };
        // Decompress OFF the global DB mutex
        let mut out = Vec::with_capacity(compressed_rows.len());
        for (fmt_name, blob) in compressed_rows {
            if let Some(raw_bytes) = decompress_rich_bytes(&blob, MAX_RICH_DECOMPRESS_BYTES) {
                if !raw_bytes.is_empty() {
                    out.push(RichFormatPayload {
                        format_name: fmt_name,
                        raw_bytes,
                    });
                }
            }
        }
        Ok(out)
    }

    /// Strips any stored rich formats from `item_id` (e.g. after the user edits text or applies
    /// a text transform so pasted formatting can never diverge from edited text).
    pub fn clear_item_rich_formats(&self, item_id: i64) -> rusqlite::Result<()> {
        let mut guard = self.lock_inner();
        let tx = guard.conn.transaction()?;
        tx.execute("DELETE FROM ClipboardRichFormats WHERE ItemId = ?1", params![item_id])?;
        tx.execute(
            "UPDATE ClipboardItems SET RichFormatMask = 0, RichBytes = 0 WHERE Id = ?1",
            params![item_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Enforces `max_rich_items` retention on unpinned, untagged cards by stripping rich-format
    /// blobs from older items while preserving their plain-text history intact.
    /// Pinned and tagged items are ALWAYS protected.
    pub fn prune_excess_rich_formats(&self, max_rich_items: i32) -> rusqlite::Result<usize> {
        if max_rich_items <= 0 {
            return Ok(0);
        }
        let mut guard = self.lock_inner();
        let victim_ids: Vec<i64> = {
            let mut stmt = guard.conn.prepare(
                "SELECT Id FROM ClipboardItems
                 WHERE RichFormatMask != 0
                   AND IsPinned = 0
                   AND (CustomTag IS NULL OR CustomTag = '')
                 ORDER BY SortOrder DESC, CreatedAt DESC, Id DESC
                 LIMIT -1 OFFSET ?1",
            )?;
            let rows = stmt.query_map(params![max_rich_items], |r| r.get::<_, i64>(0))?;
            rows.filter_map(Result::ok).collect()
        };
        if victim_ids.is_empty() {
            return Ok(0);
        }
        let tx = guard.conn.transaction()?;
        {
            let mut del = tx.prepare("DELETE FROM ClipboardRichFormats WHERE ItemId = ?1")?;
            let mut upd = tx.prepare(
                "UPDATE ClipboardItems SET RichFormatMask = 0, RichBytes = 0 WHERE Id = ?1",
            )?;
            for id in &victim_ids {
                del.execute(params![id])?;
                upd.execute(params![id])?;
            }
        }
        tx.commit()?;
        Ok(victim_ids.len())
    }

    /// Removes ALL cached rich-format blobs across history while keeping every plain-text record intact.
    /// Returns `(stripped_item_count, compressed_bytes_freed)`.
    pub fn clear_all_rich_formats(&self) -> rusqlite::Result<(usize, u64)> {
        let mut guard = self.lock_inner();
        let (item_cnt, comp_bytes): (i64, i64) = guard
            .conn
            .query_row(
                "SELECT COUNT(DISTINCT ItemId), COALESCE(SUM(LENGTH(Payload)), 0) FROM ClipboardRichFormats",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap_or((0, 0));
        let tx = guard.conn.transaction()?;
        tx.execute("DELETE FROM ClipboardRichFormats", [])?;
        tx.execute(
            "UPDATE ClipboardItems SET RichFormatMask = 0, RichBytes = 0 WHERE RichFormatMask != 0 OR RichBytes != 0",
            [],
        )?;
        tx.commit()?;
        Ok((item_cnt.max(0) as usize, comp_bytes.max(0) as u64))
    }

    pub fn get_recent_items(
        &self,
        search: &str,
        category: &str,
        limit: usize,
    ) -> rusqlite::Result<Vec<ClipboardItem>> {
        self.get_recent_items_ex(search, category, limit, false)
    }

    pub fn get_recent_items_ex(
        &self,
        search: &str,
        category: &str,
        limit: usize,
        hide_pinned_in_all: bool,
    ) -> rusqlite::Result<Vec<ClipboardItem>> {
        let guard = self.lock_inner();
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
            let escaped = trimmed_search
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_");
            conditions.push(format!(
                "(Content LIKE ?{idx} ESCAPE '\\' OR Summary LIKE ?{idx} ESCAPE '\\' OR SourceApp LIKE ?{idx} ESCAPE '\\' OR SourceProcess LIKE ?{idx} ESCAPE '\\' OR CustomTag LIKE ?{idx} ESCAPE '\\' OR OcrText LIKE ?{idx} ESCAPE '\\')"
            ));
            bind_vals.push(format!("%{escaped}%"));
        }

        let cat = category.trim();
        let cat_is_link = cat.eq_ignore_ascii_case("link");
        let cat_is_text = cat.eq_ignore_ascii_case("text");
        let cat_is_color = cat.eq_ignore_ascii_case("color");
        if !cat.is_empty() && !cat.eq_ignore_ascii_case("all") {
            if cat.eq_ignore_ascii_case("pinned") {
                conditions.push("IsPinned = 1".to_string());
            } else if cat
                .get(..4)
                .is_some_and(|p| p.eq_ignore_ascii_case("tag:"))
            {
                let tag_name = cat.get(4..).unwrap_or("").trim().to_string();
                let idx = bind_vals.len() + 1;
                conditions.push(format!("CustomTag = ?{idx} COLLATE NOCASE"));
                bind_vals.push(tag_name);
            } else if cat_is_link {
                // Tight SQL pre-filter aligned strictly with `extract_single_line_url` (.trim() removes
                // leading/trailing CR/LF/tabs/spaces). Leading `CharCount <= 1024` short-circuits
                // multi-megabyte Excel payloads in O(1) before SQLite touches `Content`!
                conditions.push(
                    "(ItemType = 'link' COLLATE NOCASE OR (ItemType = 'text' COLLATE NOCASE AND CharCount <= 1024 AND LENGTH(TRIM(Content, CHAR(9) || CHAR(10) || CHAR(13) || ' ')) <= 1024 AND INSTR(TRIM(Content, CHAR(9) || CHAR(10) || CHAR(13) || ' '), CHAR(10)) = 0 AND INSTR(TRIM(Content, CHAR(9) || CHAR(10) || CHAR(13) || ' '), CHAR(13)) = 0 AND (INSTR(LOWER(Content), 'http://') > 0 OR INSTR(LOWER(Content), 'https://') > 0)))"
                        .to_string(),
                );
            } else if cat_is_color {
                conditions.push(
                    "(ItemType = 'color' COLLATE NOCASE OR (ItemType = 'text' COLLATE NOCASE AND CharCount <= 64 AND LENGTH(Content) <= 64 AND SUBSTR(LTRIM(Content), 1, 1) IN ('#', 'r', 'R')))"
                        .to_string(),
                );
            } else {
                let idx = bind_vals.len() + 1;
                conditions.push(format!("ItemType = ?{idx} COLLATE NOCASE"));
                bind_vals.push(cat.to_string());
            }
        } else if hide_pinned_in_all && !has_search {
            conditions.push("IsPinned = 0".to_string());
        }

        let where_clause = if conditions.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", conditions.join(" AND "))
        };

        let needs_post_cat_filter = cat_is_link || cat_is_text || cat_is_color;
        let sql_limit = if use_rust_filter || needs_post_cat_filter {
            limit.max(2000)
        } else {
            limit
        };

        // Project ONLY the first `LIST_PREVIEW_CONTENT_MAX_CHARS + 1` characters of `Content`
        // for list display & Rust-side filtering so legacy multi-tens-of-MB Excel rows never
        // balloon heap RAM or crash CopyBox on open; full text is fetched on-demand by Id.
        let probe_chars = LIST_PREVIEW_CONTENT_MAX_CHARS + 1;
        let sql = format!(
            "SELECT Id, ItemType, SUBSTR(Content, 1, {probe_chars}), Summary, SourceApp, SourceProcess, CreatedAt, IsPinned, CharCount, Sha256, CustomTag, OcrText, COALESCE(ExpiresAt, ''), COALESCE(RichFormatMask, 0), COALESCE(RichBytes, 0)
             FROM ClipboardItems
             {where_clause}
             ORDER BY IsPinned DESC, SortOrder DESC, CreatedAt DESC, Id DESC
             LIMIT {sql_limit}"
        );

        let mut stmt = guard.conn.prepare(&sql)?;
        let params_refs: Vec<&dyn rusqlite::ToSql> =
            bind_vals.iter().map(|s| s as &dyn rusqlite::ToSql).collect();

        let rows = stmt.query_map(params_refs.as_slice(), |row| {
            read_list_item_row(row, &guard.storage_dir)
        })?;

        let now = Local::now();
        let search_lower = trimmed_search.to_lowercase();
        let mut out = Vec::new();
        for r in rows {
            let mut it = r?;
            if cat_is_link && !it.is_link() {
                continue;
            }
            if cat_is_text && it.is_link() {
                continue;
            }
            if cat_is_color && crate::card_meta::parse_color_swatch(&it.content).is_none() {
                continue;
            }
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
                if needs_post_cat_filter && out.len() >= limit {
                    break;
                }
            }
        }
        Ok(out)
    }

    /// Returns the genuinely most recently copied item ordered strictly by `CreatedAt DESC, Id DESC`
    /// (never biased by pinned cards or active filters), ideal for global `PastePlainLatest`.
    pub fn get_most_recently_copied_item(&self) -> rusqlite::Result<Option<ClipboardItem>> {
        let guard = self.lock_inner();
        let dir = guard.storage_dir.clone();
        guard
            .conn
            .query_row(
                "SELECT Id, ItemType, Content, Summary, SourceApp, SourceProcess, CreatedAt, IsPinned, CharCount, Sha256, CustomTag, OcrText, COALESCE(ExpiresAt, ''), COALESCE(RichFormatMask, 0), COALESCE(RichBytes, 0)
                 FROM ClipboardItems
                 ORDER BY CreatedAt DESC, Id DESC
                 LIMIT 1",
                [],
                |row| read_item_row(row, &dir),
            )
            .optional()
    }

    pub fn get_latest_item_hash(&self) -> Option<String> {
        let guard = self.lock_inner();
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
        let guard = self.lock_inner();
        // Pinning a card explicitly cancels any pending burn-after-reading timer so pinned items are never burned!
        guard.conn.execute(
            "UPDATE ClipboardItems
             SET IsPinned = CASE WHEN IsPinned = 1 THEN 0 ELSE 1 END,
                 ExpiresAt = CASE WHEN IsPinned = 0 THEN '' ELSE ExpiresAt END
             WHERE Id = ?1",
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
        let guard = self.lock_inner();
        let found: Option<ClipboardItem> = guard
            .conn
            .query_row(
                "SELECT Id, ItemType, Content, Summary, SourceApp, SourceProcess, CreatedAt, IsPinned, CharCount, Sha256, CustomTag, OcrText, COALESCE(ExpiresAt, ''), COALESCE(RichFormatMask, 0), COALESCE(RichBytes, 0)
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

    /// Issue #45: Promotes an item to the top of its pin group (`IsPinned` and `CreatedAt` untouched)
    /// by raising its `SortOrder` above the current maximum.
    /// Returns `Ok(true)` if updated, or `Ok(false)` (zero DB write) if missing or already first.
    pub fn promote_item_sort_order_to_top(&self, id: i64) -> rusqlite::Result<bool> {
        if id <= 0 {
            return Ok(false);
        }
        let guard = self.lock_inner();
        let Some((is_pinned, cur_sort)) = guard
            .conn
            .query_row(
                "SELECT COALESCE(IsPinned, 0), COALESCE(SortOrder, 0) FROM ClipboardItems WHERE Id = ?1",
                params![id],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
            )
            .optional()?
        else {
            return Ok(false);
        };
        let has_ahead: bool = guard
            .conn
            .query_row(
                "SELECT 1 FROM ClipboardItems
                 WHERE COALESCE(IsPinned, 0) = ?1 AND Id != ?2
                   AND (COALESCE(SortOrder, 0) > ?3 OR (COALESCE(SortOrder, 0) = ?3 AND Id > ?2))
                 LIMIT 1",
                params![is_pinned, id, cur_sort],
                |_| Ok(true),
            )
            .optional()?
            .unwrap_or(false);
        if !has_ahead {
            return Ok(false);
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
            "UPDATE ClipboardItems SET SortOrder = ?1 WHERE Id = ?2",
            params![next_sort, id],
        )?;
        Ok(true)
    }

    pub fn get_item_by_id(&self, id: i64) -> rusqlite::Result<Option<ClipboardItem>> {
        let guard = self.lock_inner();
        let mut stmt = guard.conn.prepare(
            "SELECT Id, ItemType, Content, Summary, SourceApp, SourceProcess, CreatedAt, IsPinned, CharCount, Sha256, CustomTag, OcrText, COALESCE(ExpiresAt, ''), COALESCE(RichFormatMask, 0), COALESCE(RichBytes, 0)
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
        let mut guard = self.lock_inner();
        let tx = guard.conn.transaction()?;
        let char_count = content.chars().count() as i64;
        let changed = tx.execute(
            "UPDATE ClipboardItems
             SET ItemType = ?1, Content = ?2, Summary = ?3, CharCount = ?4, Sha256 = ?5,
                 RichFormatMask = 0, RichBytes = 0
             WHERE Id = ?6",
            params![item_type, content, summary, char_count, sha256, id],
        )?;
        if changed > 0 {
            tx.execute("DELETE FROM ClipboardRichFormats WHERE ItemId = ?1", params![id])?;
        }
        tx.commit()?;
        Ok(changed > 0)
    }

    /// Updates ONLY the `Summary` (custom display name / note) of any card type (Text, Code,
    /// Image, or File) without touching its `Content`, `ItemType`, `Sha256`, or image path.
    pub fn update_item_summary(&self, id: i64, summary: &str) -> rusqlite::Result<bool> {
        let guard = self.lock_inner();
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
        let mut guard = self.lock_inner();
        let tx = guard.conn.transaction()?;

        let mut seen_ids: HashSet<i64> = HashSet::with_capacity(ordered_ids.len());
        let mut valid_ids: Vec<i64> = Vec::with_capacity(ordered_ids.len());
        let mut slots: Vec<i64> = Vec::with_capacity(ordered_ids.len());
        {
            let mut stmt = tx.prepare("SELECT COALESCE(SortOrder, 0) FROM ClipboardItems WHERE Id = ?1")?;
            for &id in ordered_ids {
                if !seen_ids.insert(id) {
                    continue;
                }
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
        let guard = self.lock_inner();
        let was_image = guard
            .conn
            .query_row(
                "SELECT ItemType FROM ClipboardItems WHERE Id = ?1",
                params![id],
                |r| r.get::<_, String>(0),
            )
            .optional()?
            .is_some_and(|t| t.eq_ignore_ascii_case("Image"));
        guard
            .conn
            .execute("DELETE FROM ClipboardItems WHERE Id = ?1", params![id])?;
        if was_image {
            cleanup_orphan_images(&guard.conn, &guard.storage_dir);
        }
        Ok(())
    }

    /// Deletes one or more items and captures lossless `DeletedCardBackup` snapshots (including
    /// cached image PNG/WebP bytes if any) so the user can undo accidental deletion within 5s.
    /// Oversized legacy text items (>2M chars) are still deleted cleanly from SQLite without
    /// pulling tens of megabytes into the in-memory undo snapshot.
    pub fn delete_items_with_backup(&self, ids: &[i64]) -> rusqlite::Result<Vec<DeletedCardBackup>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        const MAX_UNDO_TEXT_CHARS: i64 = 2_000_000;
        let mut guard = self.lock_inner();
        let storage_dir = guard.storage_dir.clone();
        let mut backups = Vec::with_capacity(ids.len());
        let mut ids_to_delete = Vec::with_capacity(ids.len());
        let mut deleted_any_image = false;
        let mut batch_undo_bytes = 0usize;
        {
            let mut stmt = guard.conn.prepare(
                "SELECT Id, ItemType,
                        CASE WHEN LENGTH(Content) > ?2 THEN '' ELSE Content END,
                        Summary, SourceApp, SourceProcess, CreatedAt, IsPinned, CharCount, Sha256, CustomTag, OcrText,
                        COALESCE(ExpiresAt, ''), COALESCE(RichFormatMask, 0), COALESCE(RichBytes, 0),
                        COALESCE(SortOrder, 0),
                        CASE WHEN LENGTH(Content) > ?2 THEN 1 ELSE 0 END
                 FROM ClipboardItems WHERE Id = ?1 LIMIT 1",
            )?;
            let mut rich_stmt = guard.conn.prepare(
                "SELECT FormatName, Payload, RawSize FROM ClipboardRichFormats WHERE ItemId = ?1",
            )?;
            for &id in ids {
                if let Some((mut item, sort_order, too_large)) = stmt
                    .query_row(params![id, MAX_UNDO_TEXT_CHARS], |row| {
                        let it = read_item_row(row, &storage_dir)?;
                        let so: i64 = row.get(15).unwrap_or(0);
                        let tl: i64 = row.get(16).unwrap_or(0);
                        Ok((it, so, tl != 0))
                    })
                    .optional()?
                {
                    ids_to_delete.push(item.id);
                    if item.is_image() {
                        deleted_any_image = true;
                    }
                    if too_large {
                        continue;
                    }
                    let image_bytes = if item.is_image() && !item.full_image_path.is_empty() {
                        // Cap undo in-memory image snapshot at 12 MB per image & 32 MB total per batch
                        fs::metadata(&item.full_image_path)
                            .ok()
                            .filter(|m| {
                                let sz = m.len() as usize;
                                sz <= 12 * 1024 * 1024
                                    && batch_undo_bytes.saturating_add(sz) <= MAX_UNDO_BATCH_TOTAL_BYTES
                            })
                            .and_then(|_| fs::read(&item.full_image_path).ok())
                            .inspect(|b| {
                                batch_undo_bytes = batch_undo_bytes.saturating_add(b.len());
                            })
                    } else {
                        None
                    };
                    let mut rich_formats = Vec::new();
                    if item.has_rich_formats() {
                        let mut total_comp = 0usize;
                        let mut exceeded = false;
                        if let Ok(rows) = rich_stmt.query_map(params![item.id], |r| {
                            Ok((
                                r.get::<_, String>(0)?,
                                r.get::<_, Vec<u8>>(1)?,
                                r.get::<_, i64>(2).unwrap_or(0),
                            ))
                        }) {
                            for entry in rows.flatten() {
                                total_comp = total_comp.saturating_add(entry.1.len());
                                if total_comp > MAX_UNDO_RICH_COMPRESSED_BYTES
                                    || batch_undo_bytes.saturating_add(total_comp)
                                        > MAX_UNDO_BATCH_TOTAL_BYTES
                                {
                                    exceeded = true;
                                    break;
                                }
                                rich_formats.push(entry);
                            }
                        }
                        if exceeded {
                            rich_formats.clear();
                            item.rich_format_mask = 0;
                            item.rich_total_bytes = 0;
                        } else {
                            batch_undo_bytes = batch_undo_bytes.saturating_add(total_comp);
                        }
                    }
                    backups.push(DeletedCardBackup {
                        item,
                        sort_order,
                        image_bytes,
                        rich_formats,
                    });
                }
            }
        }
        if ids_to_delete.is_empty() {
            return Ok(backups);
        }
        {
            let tx = guard.conn.transaction()?;
            {
                let mut del = tx.prepare("DELETE FROM ClipboardItems WHERE Id = ?1")?;
                for id in &ids_to_delete {
                    del.execute(params![id])?;
                }
            }
            tx.commit()?;
        }
        let all_images_backed_up = backups
            .iter()
            .all(|b| !b.item.is_image() || b.image_bytes.is_some());
        // Only sweep orphan images when an image was deleted AND all deleted images have in-memory
        // undo bytes — preserves >12MB images on disk so 5-second Undo never restores a broken link!
        if deleted_any_image && all_images_backed_up {
            cleanup_orphan_images(&guard.conn, &storage_dir);
        }
        Ok(backups)
    }

    /// Restores previously captured `DeletedCardBackup` snapshots back into SQLite and disk cache.
    pub fn restore_deleted_backups(&self, backups: &[DeletedCardBackup]) -> rusqlite::Result<usize> {
        if backups.is_empty() {
            return Ok(0);
        }
        let mut guard = self.lock_inner();
        let storage_dir = guard.storage_dir.clone();
        let mut restored = 0usize;

        for b in backups {
            if b.item.is_image() {
                if let Some(ref bytes) = b.image_bytes {
                    let target_path = join_storage_rel_path(&storage_dir, &b.item.content);
                    if !target_path.exists() {
                        if let Some(parent) = target_path.parent() {
                            let _ = fs::create_dir_all(parent);
                        }
                        let _ = fs::write(&target_path, bytes);
                    }
                }
            }
        }

        let now = Local::now();
        let tx = guard.conn.transaction()?;
        for b in backups {
            let it = &b.item;
            // Never resurrect a sensitive item whose burn-after-reading deadline already elapsed!
            if !it.is_pinned && !it.expires_at.trim().is_empty() {
                if let Some(exp_dt) = parse_iso_datetime(&it.expires_at) {
                    if exp_dt <= now {
                        continue;
                    }
                }
            }
            let n = tx.execute(
                "INSERT OR IGNORE INTO ClipboardItems
                 (Id, ItemType, Content, Summary, SourceApp, SourceProcess, CreatedAt, IsPinned, CharCount, Sha256, CustomTag, OcrText, SortOrder, ExpiresAt, RichFormatMask, RichBytes)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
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
                    it.expires_at,
                    if b.rich_formats.is_empty() { 0i64 } else { it.rich_format_mask as i64 },
                    if b.rich_formats.is_empty() { 0i64 } else { it.rich_total_bytes },
                ],
            )?;
            if n > 0 {
                if !b.rich_formats.is_empty() {
                    let mut ins_rich = tx.prepare(
                        "INSERT OR REPLACE INTO ClipboardRichFormats (ItemId, FormatName, Payload, RawSize)
                         VALUES (?1, ?2, ?3, ?4)",
                    )?;
                    for (fmt_name, blob, raw_sz) in &b.rich_formats {
                        let _ = ins_rich.execute(params![it.id, fmt_name, blob, raw_sz]);
                    }
                }
                restored += 1;
            }
        }
        tx.commit()?;
        Ok(restored)
    }

    /// Computes live disk space occupied by `clipboard.db` (+ WAL/SHM) and CopyBox-managed images.
    pub fn get_storage_usage(&self) -> StorageUsageStats {
        let guard = self.lock_inner();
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

        let (rich_item_count, rich_bytes): (usize, u64) = guard
            .conn
            .query_row(
                "SELECT COUNT(DISTINCT ItemId), COALESCE(SUM(LENGTH(Payload)), 0) FROM ClipboardRichFormats",
                [],
                |r| {
                    Ok((
                        r.get::<_, i64>(0).unwrap_or(0).max(0) as usize,
                        r.get::<_, i64>(1).unwrap_or(0).max(0) as u64,
                    ))
                },
            )
            .unwrap_or((0, 0));

        StorageUsageStats {
            db_bytes,
            images_bytes,
            image_file_count,
            rich_bytes,
            rich_item_count,
        }
    }

    /// Reclaims storage by removing unpinned, untagged images older than `older_than_days`
    /// (plus any orphaned CopyBox-managed cache files). Strictly protects pinned & tagged items
    /// and never touches non-CopyBox user files.
    pub fn clean_old_unpinned_images(&self, older_than_days: i64) -> rusqlite::Result<(usize, u64)> {
        let before = self.get_storage_usage();
        let guard = self.lock_inner();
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
            let still_referenced = collect_referenced_image_filenames(&guard.conn);
            for rel in candidate_paths {
                let p = join_storage_rel_path(&guard.storage_dir, &rel);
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
        let guard = self.lock_inner();
        // Protect pinned items and tagged items from clear-all
        guard.conn.execute(
            "DELETE FROM ClipboardItems WHERE IsPinned = 0 AND (CustomTag IS NULL OR CustomTag = '')",
            [],
        )?;
        cleanup_orphan_images(&guard.conn, &guard.storage_dir);
        Ok(())
    }

    /// Counts unpinned, untagged clipboard items subject to `prune_old_items_and_orphan_images`.
    pub fn count_unprotected_items(&self) -> usize {
        let guard = self.lock_inner();
        guard
            .conn
            .query_row(
                "SELECT COUNT(*) FROM ClipboardItems
                 WHERE IsPinned = 0 AND (CustomTag IS NULL OR CustomTag = '')",
                [],
                |r| r.get::<_, i64>(0),
            )
            .unwrap_or(0)
            .max(0) as usize
    }

    pub fn prune_old_items_and_orphan_images(&self, max_non_protected: i32) -> rusqlite::Result<usize> {
        let mut guard = self.lock_inner();
        let mut deleted = 0usize;
        let mut deleted_any_image = false;
        if max_non_protected > 0 {
            let victim_rows: Vec<(i64, bool)> = {
                let mut stmt = guard.conn.prepare(
                    "SELECT Id, ItemType FROM ClipboardItems
                     WHERE IsPinned = 0 AND (CustomTag IS NULL OR CustomTag = '')
                     ORDER BY CreatedAt DESC, Id DESC
                     LIMIT -1 OFFSET ?1",
                )?;
                let rows = stmt.query_map(params![max_non_protected], |r| {
                    let id: i64 = r.get(0)?;
                    let itype: String = r.get(1).unwrap_or_default();
                    Ok((id, itype.eq_ignore_ascii_case("Image")))
                })?;
                rows.filter_map(Result::ok).collect()
            };
            if !victim_rows.is_empty() {
                let tx = guard.conn.transaction()?;
                {
                    let mut del = tx.prepare("DELETE FROM ClipboardItems WHERE Id = ?1")?;
                    for (id, is_img) in &victim_rows {
                        if del.execute(params![id])? > 0 {
                            deleted += 1;
                            if *is_img {
                                deleted_any_image = true;
                            }
                        }
                    }
                }
                tx.commit()?;
            }
        }
        // Only walk & stat the images/ directory when an actual image row was pruned!
        if deleted_any_image {
            cleanup_orphan_images(&guard.conn, &guard.storage_dir);
        }
        Ok(deleted)
    }

    pub fn count_images_missing_ocr(&self) -> i64 {
        let guard = self.lock_inner();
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
        let guard = self.lock_inner();
        let mut stmt = guard.conn.prepare(
            "SELECT Id, ItemType, Content, Summary, SourceApp, SourceProcess, CreatedAt, IsPinned, CharCount, Sha256, CustomTag, OcrText, COALESCE(ExpiresAt, ''), COALESCE(RichFormatMask, 0), COALESCE(RichBytes, 0)
             FROM ClipboardItems
             WHERE ItemType = 'Image' AND (OcrText IS NULL OR OcrText = '')
             ORDER BY CreatedAt DESC, Id DESC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| read_item_row(r, &guard.storage_dir))?;
        rows.collect()
    }

    pub fn get_pinned_and_tagged_text_items(&self) -> rusqlite::Result<Vec<ClipboardItem>> {
        let guard = self.lock_inner();
        let mut stmt = guard.conn.prepare(
            "SELECT Id, ItemType, Content, Summary, SourceApp, SourceProcess, CreatedAt, IsPinned, CharCount, Sha256, CustomTag, OcrText, COALESCE(ExpiresAt, ''), COALESCE(RichFormatMask, 0), COALESCE(RichBytes, 0)
             FROM ClipboardItems
             WHERE ItemType != 'Image'
               AND (IsPinned = 1 OR (CustomTag IS NOT NULL AND CustomTag != '' AND COALESCE(ExpiresAt, '') = ''))
             ORDER BY CreatedAt DESC, Id DESC",
        )?;
        let rows = stmt.query_map([], |r| read_item_row(r, &guard.storage_dir))?;
        rows.collect()
    }

    pub fn get_pinned_and_tagged_items_ex(
        &self,
        include_images: bool,
    ) -> rusqlite::Result<Vec<ClipboardItem>> {
        let guard = self.lock_inner();
        let sql = if include_images {
            "SELECT Id, ItemType, Content, Summary, SourceApp, SourceProcess, CreatedAt, IsPinned, CharCount, Sha256, CustomTag, OcrText, COALESCE(ExpiresAt, ''), COALESCE(RichFormatMask, 0), COALESCE(RichBytes, 0)
             FROM ClipboardItems
             WHERE (IsPinned = 1 OR (CustomTag IS NOT NULL AND CustomTag != ''))
               AND COALESCE(ExpiresAt, '') = ''
             ORDER BY IsPinned DESC, SortOrder DESC, CreatedAt DESC, Id DESC"
        } else {
            "SELECT Id, ItemType, Content, Summary, SourceApp, SourceProcess, CreatedAt, IsPinned, CharCount, Sha256, CustomTag, OcrText, COALESCE(ExpiresAt, ''), COALESCE(RichFormatMask, 0), COALESCE(RichBytes, 0)
             FROM ClipboardItems
             WHERE ItemType != 'Image'
               AND (IsPinned = 1 OR (CustomTag IS NOT NULL AND CustomTag != ''))
               AND COALESCE(ExpiresAt, '') = ''
             ORDER BY IsPinned DESC, SortOrder DESC, CreatedAt DESC, Id DESC"
        };
        let mut stmt = guard.conn.prepare(sql)?;
        let rows = stmt.query_map([], |r| read_item_row(r, &guard.storage_dir))?;
        rows.collect()
    }

    pub fn get_all_items_for_webdav_sync(
        &self,
        include_images: bool,
        limit: usize,
    ) -> rusqlite::Result<Vec<ClipboardItem>> {
        let guard = self.lock_inner();
        let sql = if include_images {
            "SELECT Id, ItemType, Content, Summary, SourceApp, SourceProcess, CreatedAt, IsPinned, CharCount, Sha256, CustomTag, OcrText, COALESCE(ExpiresAt, ''), COALESCE(RichFormatMask, 0), COALESCE(RichBytes, 0)
             FROM ClipboardItems
             WHERE COALESCE(ExpiresAt, '') = ''
             ORDER BY IsPinned DESC, SortOrder DESC, CreatedAt DESC, Id DESC
             LIMIT ?1"
        } else {
            "SELECT Id, ItemType, Content, Summary, SourceApp, SourceProcess, CreatedAt, IsPinned, CharCount, Sha256, CustomTag, OcrText, COALESCE(ExpiresAt, ''), COALESCE(RichFormatMask, 0), COALESCE(RichBytes, 0)
             FROM ClipboardItems
             WHERE ItemType != 'Image' AND COALESCE(ExpiresAt, '') = ''
             ORDER BY IsPinned DESC, SortOrder DESC, CreatedAt DESC, Id DESC
             LIMIT ?1"
        };
        let mut stmt = guard.conn.prepare(sql)?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            read_item_row(r, &guard.storage_dir)
        })?;
        rows.collect()
    }

    pub fn get_image_items_for_webdav_sync(
        &self,
        limit: usize,
    ) -> rusqlite::Result<Vec<ClipboardItem>> {
        let guard = self.lock_inner();
        let mut stmt = guard.conn.prepare(
            "SELECT Id, ItemType, Content, Summary, SourceApp, SourceProcess, CreatedAt, IsPinned, CharCount, Sha256, CustomTag, OcrText, COALESCE(ExpiresAt, ''), COALESCE(RichFormatMask, 0), COALESCE(RichBytes, 0)
             FROM ClipboardItems
             WHERE ItemType = 'Image' AND COALESCE(ExpiresAt, '') = ''
             ORDER BY IsPinned DESC, SortOrder DESC, CreatedAt DESC, Id DESC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            read_item_row(r, &guard.storage_dir)
        })?;
        rows.collect()
    }

    pub fn snippet_exists_with_content(&self, snippet_type: &str, content: &str) -> bool {
        let guard = self.lock_inner();
        guard
            .conn
            .query_row(
                "SELECT 1 FROM Snippets WHERE SnippetType = ?1 AND Content = ?2 LIMIT 1",
                params![snippet_type, content],
                |_| Ok(true),
            )
            .optional()
            .ok()
            .flatten()
            .unwrap_or(false)
    }

    pub fn merge_backup_tags_and_items(
        &self,
        tags: &[CustomTagItem],
        snippets: &[ClipboardItem],
    ) -> rusqlite::Result<usize> {
        let guard = self.lock_inner();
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

    /// Atomically merges tags and clips (Text, Code, File, AND Image) imported from a Ditto
    /// database inside a single SQLite transaction, skipping duplicates already present in
    /// `ClipboardItems` (as well as duplicates within the batch itself).
    ///
    /// Returns `(imported, skipped_duplicate, tags_added, images_imported)`.
    pub fn merge_ditto_import_tx(
        &self,
        tags: &[CustomTagItem],
        items: &[ClipboardItem],
    ) -> rusqlite::Result<(usize, usize, usize, usize)> {
        let mut guard = self.lock_inner();
        let tx = guard.conn.transaction()?;

        // Load canonical tag name casing so imported cards reuse existing case-insensitive tags.
        let mut canonical_tags: std::collections::HashMap<String, String> =
            std::collections::HashMap::new();
        {
            let mut stmt = tx.prepare("SELECT TagName FROM CustomTags")?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
            for name in rows.flatten() {
                canonical_tags.insert(name.to_lowercase(), name);
            }
        }

        let mut next_tag_sort: i32 = tx
            .query_row(
                "SELECT COALESCE(MAX(SortOrder), 0) FROM CustomTags",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let mut tags_added = 0usize;

        for t in tags {
            let name = t.tag_name.trim();
            if name.is_empty() {
                continue;
            }
            let low = name.to_lowercase();
            if canonical_tags.contains_key(&low) {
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
            next_tag_sort += 1;
            let changed = tx.execute(
                "INSERT OR IGNORE INTO CustomTags (TagName, TagIcon, SortOrder, CreatedAt) VALUES (?1, ?2, ?3, ?4)",
                params![name, icon, next_tag_sort, created],
            )?;
            if changed > 0 {
                tags_added += 1;
                canonical_tags.insert(low, name.to_string());
            }
        }

        let mut next_sort: i64 = tx
            .query_row(
                "SELECT COALESCE(MAX(SortOrder), 0) FROM ClipboardItems",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);

        let mut imported = 0usize;
        let mut skipped_duplicate = 0usize;
        let mut images_imported = 0usize;

        {
            let mut stmt_dup_img = tx.prepare(
                "SELECT 1 FROM ClipboardItems WHERE ItemType = 'Image' AND Sha256 = ?1 LIMIT 1",
            )?;
            let mut stmt_dup_other = tx.prepare(
                "SELECT 1 FROM ClipboardItems WHERE Sha256 = ?1 AND Content = ?2 LIMIT 1",
            )?;
            let mut stmt_ins = tx.prepare(
                "INSERT INTO ClipboardItems (ItemType, Content, Summary, SourceApp, SourceProcess, CreatedAt, IsPinned, CharCount, Sha256, CustomTag, OcrText, SortOrder)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, '', ?11)",
            )?;

            for s in items {
                if s.content.is_empty() {
                    continue;
                }
                let is_img = s.is_image();
                if !s.sha256.trim().is_empty() {
                    let is_dup = if is_img {
                        stmt_dup_img
                            .query_row(params![s.sha256], |_| Ok(()))
                            .optional()?
                            .is_some()
                    } else {
                        stmt_dup_other
                            .query_row(params![s.sha256, s.content], |_| Ok(()))
                            .optional()?
                            .is_some()
                    };
                    if is_dup {
                        skipped_duplicate += 1;
                        continue;
                    }
                }
                let itype = if s.item_type.trim().is_empty() {
                    "Text"
                } else {
                    s.item_type.as_str()
                };
                let app = if s.source_app.trim().is_empty() {
                    "Ditto"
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
                let tag_raw = s.custom_tag.trim();
                let resolved_tag = if tag_raw.is_empty() {
                    ""
                } else {
                    canonical_tags
                        .get(&tag_raw.to_lowercase())
                        .map(|v| v.as_str())
                        .unwrap_or(tag_raw)
                };
                next_sort += 1000;
                stmt_ins.execute(params![
                    itype,
                    s.content,
                    s.summary,
                    app,
                    s.source_process,
                    created,
                    if s.is_pinned { 1 } else { 0 },
                    chars,
                    s.sha256,
                    resolved_tag,
                    next_sort,
                ])?;
                imported += 1;
                if is_img {
                    images_imported += 1;
                }
            }
        }

        tx.commit()?;
        Ok((imported, skipped_duplicate, tags_added, images_imported))
    }

    pub fn get_custom_tags(&self) -> rusqlite::Result<Vec<CustomTagItem>> {
        let guard = self.lock_inner();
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
        let guard = self.lock_inner();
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
        let mut guard = self.lock_inner();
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
        let guard = self.lock_inner();
        guard.conn.execute(
            "UPDATE ClipboardItems SET CustomTag = ?1 WHERE Id = ?2",
            params![tag_name.trim(), item_id],
        )?;
        Ok(())
    }

    pub fn update_item_ocr_text(&self, item_id: i64, ocr_text: &str) -> rusqlite::Result<()> {
        let guard = self.lock_inner();
        guard.conn.execute(
            "UPDATE ClipboardItems SET OcrText = ?1 WHERE Id = ?2",
            params![ocr_text.trim(), item_id],
        )?;
        Ok(())
    }

    pub fn get_stats(&self) -> DbStats {
        let guard = self.lock_inner();
        let mut db_size_bytes = fs::metadata(&guard.db_path).map(|m| m.len()).unwrap_or(0);
        for suffix in ["-wal", "-shm"] {
            let mut p = guard.db_path.as_os_str().to_os_string();
            p.push(suffix);
            db_size_bytes =
                db_size_bytes.saturating_add(fs::metadata(PathBuf::from(p)).map(|m| m.len()).unwrap_or(0));
        }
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
                let p = e.path();
                if !p.is_file() {
                    continue;
                }
                let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or_default();
                if !is_copybox_managed_cache_image(fname) {
                    continue;
                }
                if let Ok(md) = e.metadata() {
                    image_count += 1;
                    images_size_bytes = images_size_bytes.saturating_add(md.len());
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

    // -------------------------------------------------------------------------
    // v5.0.0 Reusable Snippets Library (SQLite `Snippets` table)
    // -------------------------------------------------------------------------

    pub fn insert_snippet(&self, snippet: &mut SnippetItem) -> rusqlite::Result<i64> {
        let guard = self.lock_inner();
        let now = now_iso_string();
        if snippet.created_at.trim().is_empty() {
            snippet.created_at = now.clone();
        }
        snippet.updated_at = now;
        let next_sort: i64 = guard
            .conn
            .query_row(
                "SELECT COALESCE(MAX(SortOrder), 0) + 1000 FROM Snippets",
                [],
                |r| r.get(0),
            )
            .unwrap_or(1000);
        snippet.sort_order = next_sort;
        let stype = if snippet.snippet_type.trim().is_empty() {
            "Text"
        } else {
            snippet.snippet_type.trim()
        };
        guard.conn.execute(
            "INSERT INTO Snippets (SnippetType, Title, Content, Folder, ShortcutAlias, IsPinned, UseCount, SortOrder, CreatedAt, UpdatedAt, IsSensitive)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                stype,
                snippet.title.trim(),
                snippet.content,
                snippet.folder.trim(),
                snippet.shortcut_alias.trim(),
                if snippet.is_pinned { 1 } else { 0 },
                snippet.use_count.max(0),
                snippet.sort_order,
                snippet.created_at,
                snippet.updated_at,
                if snippet.is_sensitive { 1 } else { 0 },
            ],
        )?;
        let id = guard.conn.last_insert_rowid();
        snippet.id = id;
        if snippet.is_image() {
            snippet.full_image_path = join_storage_rel_path(&guard.storage_dir, &snippet.content)
                .to_string_lossy()
                .into_owned();
        }
        Ok(id)
    }

    pub fn update_snippet(
        &self,
        id: i64,
        title: &str,
        content: &str,
        folder: &str,
        shortcut_alias: &str,
        is_sensitive: bool,
    ) -> rusqlite::Result<bool> {
        let guard = self.lock_inner();
        let n = guard.conn.execute(
            "UPDATE Snippets
             SET Title = ?1, Content = ?2, Folder = ?3, ShortcutAlias = ?4, IsSensitive = ?5, UpdatedAt = ?6
             WHERE Id = ?7",
            params![
                title.trim(),
                content,
                folder.trim(),
                shortcut_alias.trim(),
                if is_sensitive { 1 } else { 0 },
                now_iso_string(),
                id,
            ],
        )?;
        Ok(n > 0)
    }

    pub fn toggle_snippet_sensitive(&self, id: i64) -> rusqlite::Result<bool> {
        let guard = self.lock_inner();
        let cur: Option<i64> = guard
            .conn
            .query_row(
                "SELECT COALESCE(IsSensitive, 0) FROM Snippets WHERE Id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()?;
        let Some(val) = cur else {
            return Ok(false);
        };
        let next = if val == 1 { 0 } else { 1 };
        guard.conn.execute(
            "UPDATE Snippets SET IsSensitive = ?1, UpdatedAt = ?2 WHERE Id = ?3",
            params![next, now_iso_string(), id],
        )?;
        Ok(next == 1)
    }

    pub fn toggle_snippet_pin(&self, id: i64) -> rusqlite::Result<bool> {
        let guard = self.lock_inner();
        let cur: Option<i64> = guard
            .conn
            .query_row("SELECT IsPinned FROM Snippets WHERE Id = ?1", params![id], |r| r.get(0))
            .optional()?;
        let Some(val) = cur else {
            return Ok(false);
        };
        let next = if val == 1 { 0 } else { 1 };
        guard.conn.execute(
            "UPDATE Snippets SET IsPinned = ?1, UpdatedAt = ?2 WHERE Id = ?3",
            params![next, now_iso_string(), id],
        )?;
        Ok(next == 1)
    }

    pub fn increment_snippet_use_count(&self, id: i64) -> rusqlite::Result<()> {
        let guard = self.lock_inner();
        guard.conn.execute(
            "UPDATE Snippets SET UseCount = UseCount + 1 WHERE Id = ?1",
            params![id],
        )?;
        Ok(())
    }

    pub fn get_snippet_by_id(&self, id: i64) -> rusqlite::Result<Option<SnippetItem>> {
        let guard = self.lock_inner();
        let dir = guard.storage_dir.clone();
        guard
            .conn
            .query_row(
                "SELECT Id, SnippetType, Title, Content, Folder, ShortcutAlias, IsPinned, UseCount, SortOrder, CreatedAt, UpdatedAt, COALESCE(IsSensitive, 0)
                 FROM Snippets WHERE Id = ?1 LIMIT 1",
                params![id],
                |r| read_snippet_row(r, &dir),
            )
            .optional()
    }

    pub fn delete_snippet(&self, id: i64) -> rusqlite::Result<bool> {
        let guard = self.lock_inner();
        let was_image: bool = guard
            .conn
            .query_row(
                "SELECT SnippetType FROM Snippets WHERE Id = ?1",
                params![id],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten()
            .is_some_and(|t| t.eq_ignore_ascii_case("Image"));
        let n = guard
            .conn
            .execute("DELETE FROM Snippets WHERE Id = ?1", params![id])?;
        if n > 0 && was_image {
            cleanup_orphan_images(&guard.conn, &guard.storage_dir);
        }
        Ok(n > 0)
    }

    /// Moves a snippet up (`delta < 0`) or down (`delta > 0`) within its pin group by swapping `SortOrder`.
    /// When `scope_ids` is provided (e.g. a filtered folder view), swaps strictly with the adjacent
    /// visible snippet inside that scope so folder-filtered reordering always responds visibly.
    pub fn move_snippet_order_in_scope(
        &self,
        id: i64,
        delta: isize,
        scope_ids: Option<&[i64]>,
    ) -> rusqlite::Result<bool> {
        if delta == 0 {
            return Ok(false);
        }
        let mut guard = self.lock_inner();
        let rows: Vec<(i64, i64, i64)> = {
            let mut stmt = guard.conn.prepare(
                "SELECT Id, IsPinned, SortOrder FROM Snippets
                 ORDER BY IsPinned DESC, SortOrder DESC, Id DESC",
            )?;
            let mapped = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            mapped.filter_map(Result::ok).collect()
        };
        let Some(pos) = rows.iter().position(|(rid, _, _)| *rid == id) else {
            return Ok(false);
        };
        let target_idx = if let Some(scope) = scope_ids {
            let scope_set: HashSet<i64> = scope.iter().copied().collect();
            let scoped_positions: Vec<usize> = rows
                .iter()
                .enumerate()
                .filter(|(_, (rid, _, _))| scope_set.contains(rid))
                .map(|(idx, _)| idx)
                .collect();
            let Some(spos) = scoped_positions.iter().position(|&idx| idx == pos) else {
                return Ok(false);
            };
            let starget = spos as isize + delta;
            if starget < 0 || starget as usize >= scoped_positions.len() {
                return Ok(false);
            }
            scoped_positions[starget as usize]
        } else {
            let target_isize = pos as isize + delta;
            if target_isize < 0 || target_isize as usize >= rows.len() {
                return Ok(false);
            }
            target_isize as usize
        };
        if rows[pos].1 != rows[target_idx].1 {
            return Ok(false);
        }
        let mut order_ids: Vec<i64> = rows.iter().map(|(rid, _, _)| *rid).collect();
        order_ids.swap(pos, target_idx);
        let total = order_ids.len() as i64;
        let tx = guard.conn.transaction()?;
        {
            let mut upd = tx.prepare("UPDATE Snippets SET SortOrder = ?1 WHERE Id = ?2")?;
            for (idx, rid) in order_ids.into_iter().enumerate() {
                let new_order = (total - idx as i64) * 1000;
                upd.execute(params![new_order, rid])?;
            }
        }
        tx.commit()?;
        Ok(true)
    }

    pub fn move_snippet_order(&self, id: i64, delta: isize) -> rusqlite::Result<bool> {
        self.move_snippet_order_in_scope(id, delta, None)
    }

    pub fn get_snippet_folders(&self) -> rusqlite::Result<Vec<String>> {
        let guard = self.lock_inner();
        let mut stmt = guard.conn.prepare(
            "SELECT DISTINCT Folder FROM Snippets
             WHERE TRIM(Folder) != ''
             ORDER BY LOWER(Folder) ASC",
        )?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    pub fn get_all_snippets(&self) -> rusqlite::Result<Vec<SnippetItem>> {
        self.get_snippets("", "all")
    }

    /// Ultra-lightweight projection returning ONLY `(Id, ShortcutAlias, Title, SUBSTR(Content, 1, 96))`
    /// for snippets with a non-empty alias — avoids loading full snippet bodies into RAM just for
    /// alias conflict checks or Text Expander startup.
    pub fn get_snippet_alias_summaries(
        &self,
    ) -> rusqlite::Result<Vec<(i64, String, String, String)>> {
        let guard = self.lock_inner();
        let mut stmt = guard.conn.prepare(
            "SELECT Id, COALESCE(ShortcutAlias, ''), COALESCE(Title, ''), SUBSTR(Content, 1, 96)
             FROM Snippets
             WHERE ShortcutAlias IS NOT NULL AND TRIM(ShortcutAlias) != ''",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        })?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    pub fn get_snippets(&self, search: &str, folder_filter: &str) -> rusqlite::Result<Vec<SnippetItem>> {
        let guard = self.lock_inner();
        let folder = folder_filter.trim();
        let filter_folder = if folder.is_empty()
            || folder.eq_ignore_ascii_case("all")
            || folder.eq_ignore_ascii_case("snippets")
        {
            None
        } else if let Some(stripped) = folder.strip_prefix("folder:") {
            Some(stripped.trim().to_string())
        } else {
            Some(folder.to_string())
        };

        let storage_dir = guard.storage_dir.clone();
        let items: Vec<SnippetItem> = if let Some(f) = filter_folder {
            let mut stmt = guard.conn.prepare(
                "SELECT Id, SnippetType, Title, Content, Folder, ShortcutAlias, IsPinned, UseCount, SortOrder, CreatedAt, UpdatedAt, COALESCE(IsSensitive, 0)
                 FROM Snippets
                 WHERE Folder = ?1 COLLATE NOCASE
                 ORDER BY IsPinned DESC, SortOrder DESC, Id DESC",
            )?;
            let rows = stmt.query_map(params![f], |r| read_snippet_row(r, &storage_dir))?;
            rows.filter_map(Result::ok).collect()
        } else {
            let mut stmt = guard.conn.prepare(
                "SELECT Id, SnippetType, Title, Content, Folder, ShortcutAlias, IsPinned, UseCount, SortOrder, CreatedAt, UpdatedAt, COALESCE(IsSensitive, 0)
                 FROM Snippets
                 ORDER BY IsPinned DESC, SortOrder DESC, Id DESC",
            )?;
            let rows = stmt.query_map([], |r| read_snippet_row(r, &storage_dir))?;
            rows.filter_map(Result::ok).collect()
        };

        let q = search.trim();
        if q.is_empty() {
            return Ok(items);
        }
        let tokens: Vec<String> = q
            .split_whitespace()
            .map(|t| t.trim_start_matches('/').to_lowercase())
            .filter(|t| !t.is_empty())
            .collect();
        if tokens.is_empty() {
            return Ok(items);
        }
        let filtered = items
            .into_iter()
            .filter(|s| {
                tokens.iter().all(|tok| {
                    let allow_py = tok.len() >= 2
                        && tok.is_ascii()
                        && tok.bytes().all(|b| b.is_ascii_alphanumeric());
                    field_matches_term(&s.title, tok, allow_py)
                        || field_matches_term(&s.content, tok, allow_py)
                        || field_matches_term(&s.folder, tok, allow_py)
                        || field_matches_term(&s.shortcut_alias, tok, false)
                })
            })
            .collect();
        Ok(filtered)
    }

    pub fn merge_backup_snippets(&self, snippets: &[SnippetItem]) -> rusqlite::Result<usize> {
        if snippets.is_empty() {
            return Ok(0);
        }
        let guard = self.lock_inner();
        let mut next_sort: i64 = guard
            .conn
            .query_row(
                "SELECT COALESCE(MAX(SortOrder), 0) FROM Snippets",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let mut added = 0usize;
        for s in snippets {
            if s.content.is_empty() {
                continue;
            }
            let exists: i64 = guard.conn.query_row(
                "SELECT COUNT(*) FROM Snippets WHERE LOWER(Title) = LOWER(?1) AND Content = ?2",
                params![s.title.trim(), s.content],
                |r| r.get(0),
            )?;
            if exists > 0 {
                continue;
            }
            next_sort += 1000;
            let now = now_iso_string();
            let created = if s.created_at.trim().is_empty() {
                now.clone()
            } else {
                s.created_at.clone()
            };
            let updated = if s.updated_at.trim().is_empty() {
                now
            } else {
                s.updated_at.clone()
            };
            let stype = if s.snippet_type.trim().is_empty() {
                "Text"
            } else {
                s.snippet_type.trim()
            };
            guard.conn.execute(
                "INSERT INTO Snippets (SnippetType, Title, Content, Folder, ShortcutAlias, IsPinned, UseCount, SortOrder, CreatedAt, UpdatedAt, IsSensitive)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    stype,
                    s.title.trim(),
                    s.content,
                    s.folder.trim(),
                    s.shortcut_alias.trim(),
                    if s.is_pinned { 1 } else { 0 },
                    s.use_count.max(0),
                    next_sort,
                    created,
                    updated,
                    if s.is_sensitive { 1 } else { 0 },
                ],
            )?;
            added += 1;
        }
        Ok(added)
    }

    /// Atomically merges tags, pinned/tagged clipboard items, and reusable snippets in a single transaction.
    pub fn merge_backup_all_tx(
        &self,
        tags: &[CustomTagItem],
        items: &[ClipboardItem],
        snippets: &[SnippetItem],
    ) -> rusqlite::Result<usize> {
        self.merge_backup_all_tx_ex(tags, items, snippets, false)
    }

    /// Extended atomic merge supporting optional Image items/snippets and OCR text preservation (Issue #46).
    /// Returns `(added_count, inserted_item_ids_by_sha256)`.
    pub fn merge_backup_all_tx_ex(
        &self,
        tags: &[CustomTagItem],
        items: &[ClipboardItem],
        snippets: &[SnippetItem],
        allow_images: bool,
    ) -> rusqlite::Result<usize> {
        let mut guard = self.lock_inner();
        let tx = guard.conn.transaction()?;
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
            tx.execute(
                "INSERT OR IGNORE INTO CustomTags (TagName, TagIcon, SortOrder, CreatedAt) VALUES (?1, ?2, ?3, ?4)",
                params![name, icon, t.sort_order, created],
            )?;
        }

        let (mut existing_shas, mut existing_tc): (HashSet<String>, HashSet<(String, String)>) = {
            let mut shas = HashSet::new();
            let mut tc = HashSet::new();
            let mut stmt = tx.prepare("SELECT ItemType, Content, COALESCE(Sha256, '') FROM ClipboardItems")?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                    r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                    r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                ))
            })?;
            for row in rows.flatten() {
                if !row.2.is_empty() {
                    shas.insert(row.2);
                }
                if !row.1.is_empty() {
                    tc.insert((row.0, row.1));
                }
            }
            (shas, tc)
        };
        let mut next_item_sort: i64 = tx
            .query_row("SELECT COALESCE(MAX(SortOrder), 0) FROM ClipboardItems", [], |r| r.get(0))
            .unwrap_or(0);
        // Reverse so newest incoming entries end up with higher SortOrder on first import.
        {
            let mut ins_item = tx.prepare(
                "INSERT INTO ClipboardItems (ItemType, Content, Summary, SourceApp, SourceProcess, CreatedAt, IsPinned, CharCount, Sha256, CustomTag, OcrText, SortOrder)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            )?;
            for s in items.iter().rev() {
                if s.content.is_empty() || (s.is_image() && !allow_images) {
                    continue;
                }
                let itype = if s.item_type.trim().is_empty() { "Text" } else { s.item_type.as_str() };
                let norm_sha = if s.sha256.trim().is_empty() {
                    let mut hasher = Sha256::new();
                    hasher.update(itype.as_bytes());
                    hasher.update(b":");
                    hasher.update(s.content.as_bytes());
                    format!("{:x}", hasher.finalize())
                } else {
                    s.sha256.clone()
                };
                if existing_shas.contains(&norm_sha)
                    || existing_tc.contains(&(itype.to_string(), s.content.clone()))
                {
                    continue;
                }
                let app = if s.source_app.trim().is_empty() { "BackupImport" } else { s.source_app.as_str() };
                let created = if s.created_at.trim().is_empty() { now_iso_string() } else { s.created_at.clone() };
                let chars = if s.char_count > 0 { s.char_count } else { s.content.chars().count() as i64 };
                next_item_sort += 1000;
                ins_item.execute(params![
                    itype, s.content, s.summary, app, s.source_process, created,
                    if s.is_pinned { 1 } else { 0 }, chars, norm_sha, s.custom_tag, s.ocr_text, next_item_sort,
                ])?;
                existing_shas.insert(norm_sha);
                existing_tc.insert((itype.to_string(), s.content.clone()));
                added += 1;
            }
        }

        let mut existing_snips: HashSet<(String, String)> = {
            let mut stmt = tx.prepare("SELECT Title, Content FROM Snippets")?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?.trim().to_lowercase(),
                    r.get::<_, String>(1)?,
                ))
            })?;
            rows.filter_map(Result::ok).collect()
        };
        let mut next_snip_sort: i64 = tx
            .query_row("SELECT COALESCE(MAX(SortOrder), 0) FROM Snippets", [], |r| r.get(0))
            .unwrap_or(0);
        for s in snippets {
            if s.content.is_empty() || (s.is_image() && !allow_images) {
                continue;
            }
            let dedup_key = (s.title.trim().to_lowercase(), s.content.clone());
            if !existing_snips.insert(dedup_key) {
                continue;
            }
            next_snip_sort += 1000;
            let now = now_iso_string();
            let created = if s.created_at.trim().is_empty() { now.clone() } else { s.created_at.clone() };
            let updated = if s.updated_at.trim().is_empty() { now } else { s.updated_at.clone() };
            let stype = if s.snippet_type.trim().is_empty() { "Text" } else { s.snippet_type.trim() };
            tx.execute(
                "INSERT INTO Snippets (SnippetType, Title, Content, Folder, ShortcutAlias, IsPinned, UseCount, SortOrder, CreatedAt, UpdatedAt, IsSensitive)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    stype, s.title.trim(), s.content, s.folder.trim(), s.shortcut_alias.trim(),
                    if s.is_pinned { 1 } else { 0 }, s.use_count.max(0), next_snip_sort, created, updated,
                    if s.is_sensitive { 1 } else { 0 },
                ],
            )?;
            added += 1;
        }

        tx.commit()?;
        Ok(added)
    }

    pub fn get_item_id_by_sha256(&self, sha256: &str) -> rusqlite::Result<Option<i64>> {
        if sha256.trim().is_empty() {
            return Ok(None);
        }
        let guard = self.lock_inner();
        guard
            .conn
            .query_row(
                "SELECT Id FROM ClipboardItems WHERE Sha256 = ?1 ORDER BY Id DESC LIMIT 1",
                params![sha256],
                |r| r.get(0),
            )
            .optional()
    }

    pub fn get_item_id_if_missing_rich_by_sha256(
        &self,
        sha256: &str,
    ) -> rusqlite::Result<Option<i64>> {
        if sha256.trim().is_empty() {
            return Ok(None);
        }
        let guard = self.lock_inner();
        guard
            .conn
            .query_row(
                "SELECT Id FROM ClipboardItems WHERE Sha256 = ?1 AND COALESCE(RichFormatMask, 0) = 0 ORDER BY Id DESC LIMIT 1",
                params![sha256],
                |r| r.get(0),
            )
            .optional()
    }

    /// Batch-fetches already-compressed LZ4 rich-format blobs for `item_ids` in chunks of 200
    /// under a single mutex acquisition — eliminating N round-trips and redundant decompress/recompress
    /// during WebDAV sync packaging.
    pub fn get_compressed_rich_formats_batch(
        &self,
        item_ids: &[i64],
        max_raw_bytes: usize,
    ) -> rusqlite::Result<std::collections::HashMap<i64, Vec<(String, Vec<u8>)>>> {
        let mut out: std::collections::HashMap<i64, Vec<(String, Vec<u8>)>> =
            std::collections::HashMap::new();
        if item_ids.is_empty() || max_raw_bytes == 0 {
            return Ok(out);
        }
        let guard = self.lock_inner();
        let max_raw = max_raw_bytes as i64;
        for chunk in item_ids.chunks(200) {
            let mut placeholders = String::with_capacity(chunk.len() * 2);
            for i in 0..chunk.len() {
                if i > 0 {
                    placeholders.push(',');
                }
                placeholders.push('?');
            }
            let sql = format!(
                "SELECT ItemId, FormatName, Payload
                 FROM ClipboardRichFormats
                 WHERE ItemId IN ({placeholders}) AND RawSize > 0 AND RawSize <= ?
                 ORDER BY ItemId ASC, FormatName ASC"
            );
            let mut sql_params: Vec<rusqlite::types::Value> =
                Vec::with_capacity(chunk.len() + 1);
            for &id in chunk {
                sql_params.push(rusqlite::types::Value::Integer(id));
            }
            sql_params.push(rusqlite::types::Value::Integer(max_raw));
            let mut stmt = guard.conn.prepare(&sql)?;
            let rows = stmt.query_map(rusqlite::params_from_iter(sql_params), |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Vec<u8>>(2)?,
                ))
            })?;
            for row in rows.flatten() {
                if !row.2.is_empty() {
                    out.entry(row.0).or_default().push((row.1, row.2));
                }
            }
        }
        Ok(out)
    }

    /// Attaches validated pre-compressed LZ4 rich-format payloads to local rows that are still
    /// missing rich formats (`RichFormatMask == 0`) inside a single SQLite transaction.
    pub fn attach_missing_compressed_rich_formats_tx(
        &self,
        entries: &[(String, Vec<(String, Vec<u8>, i64)>)],
    ) -> rusqlite::Result<usize> {
        if entries.is_empty() {
            return Ok(0);
        }
        let mut guard = self.lock_inner();
        let tx = guard.conn.transaction()?;
        let mut attached = 0usize;
        {
            let mut find_stmt = tx.prepare(
                "SELECT Id FROM ClipboardItems
                 WHERE Sha256 = ?1 AND COALESCE(RichFormatMask, 0) = 0
                 ORDER BY Id DESC LIMIT 1",
            )?;
            let mut ins_stmt = tx.prepare(
                "INSERT OR REPLACE INTO ClipboardRichFormats (ItemId, FormatName, Payload, RawSize)
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            let mut upd_stmt = tx.prepare(
                "UPDATE ClipboardItems SET RichFormatMask = ?1, RichBytes = ?2 WHERE Id = ?3",
            )?;
            for (sha, fmts) in entries {
                if sha.trim().is_empty() || fmts.is_empty() {
                    continue;
                }
                let Some(item_id) = find_stmt
                    .query_row(params![sha], |r| r.get::<_, i64>(0))
                    .optional()?
                else {
                    continue;
                };
                let mut mask = 0u32;
                let mut raw_total = 0i64;
                let mut inserted = 0usize;
                for (fmt_name, comp, raw_len) in fmts {
                    if comp.is_empty() || *raw_len <= 0 {
                        continue;
                    }
                    let bit = RichFormatPayload {
                        format_name: fmt_name.clone(),
                        raw_bytes: Vec::new(),
                    }
                    .mask_bit();
                    if bit == 0 {
                        continue;
                    }
                    ins_stmt.execute(params![item_id, fmt_name, comp, raw_len])?;
                    mask |= bit;
                    raw_total = raw_total.saturating_add(*raw_len);
                    inserted += 1;
                }
                if inserted > 0 && mask != 0 {
                    upd_stmt.execute(params![mask as i64, raw_total, item_id])?;
                    attached += 1;
                }
            }
        }
        tx.commit()?;
        Ok(attached)
    }

    pub fn insert_starter_snippets(&self, lang: &str) -> rusqlite::Result<usize> {
        let starters = SnippetItem::starter_templates(lang);
        self.merge_backup_snippets(&starters)
    }

    /// Marks an unpinned item for sensitive burn-after-reading auto-destruction at `expires_at_iso`.
    /// Pinned cards are strictly protected and never armed for burn.
    pub fn set_item_expires_at(&self, id: i64, expires_at_iso: &str) -> rusqlite::Result<()> {
        let guard = self.lock_inner();
        guard.conn.execute(
            "UPDATE ClipboardItems SET ExpiresAt = ?1 WHERE Id = ?2 AND IsPinned = 0",
            params![expires_at_iso.trim(), id],
        )?;
        Ok(())
    }

    /// Fast O(1) indexed check indicating whether any unpinned item currently awaits burn-after-reading.
    pub fn has_pending_burn_items(&self) -> bool {
        let guard = self.lock_inner();
        guard
            .conn
            .query_row(
                "SELECT 1 FROM ClipboardItems WHERE IsPinned = 0 AND ExpiresAt IS NOT NULL AND ExpiresAt != '' LIMIT 1",
                [],
                |_| Ok(true),
            )
            .optional()
            .ok()
            .flatten()
            .unwrap_or(false)
    }

    /// Deletes all unpinned clipboard items whose `ExpiresAt` timestamp has elapsed and returns
    /// `(id, content)` pairs so the host can purge in-memory caches, modals, paste queue, and OS clipboard.
    pub fn purge_expired_items_detailed(&self) -> rusqlite::Result<Vec<(i64, String)>> {
        let now = Local::now();
        let mut guard = self.lock_inner();
        // Phase 1: scan only tiny metadata columns (Id, ExpiresAt, ItemType) — never read huge Content unless expired!
        let expired_meta: Vec<(i64, bool)> = {
            let mut stmt = guard.conn.prepare(
                "SELECT Id, ExpiresAt, ItemType
                 FROM ClipboardItems
                 WHERE IsPinned = 0 AND ExpiresAt IS NOT NULL AND ExpiresAt != ''",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2).unwrap_or_default(),
                ))
            })?;
            let mut out = Vec::new();
            for row in rows.flatten() {
                if let Some(dt) = parse_iso_datetime(&row.1) {
                    if dt <= now {
                        out.push((row.0, row.2.eq_ignore_ascii_case("Image")));
                    }
                }
            }
            out
        };
        if expired_meta.is_empty() {
            return Ok(Vec::new());
        }
        let mut expired: Vec<(i64, String)> = Vec::with_capacity(expired_meta.len());
        let mut deleted_any_image = false;
        let tx = guard.conn.transaction()?;
        {
            let mut sel = tx.prepare("SELECT Content FROM ClipboardItems WHERE Id = ?1 AND IsPinned = 0")?;
            let mut del = tx.prepare("DELETE FROM ClipboardItems WHERE Id = ?1 AND IsPinned = 0")?;
            for &(id, is_img) in &expired_meta {
                if let Some(content) = sel.query_row(params![id], |r| r.get::<_, String>(0)).optional()? {
                    if del.execute(params![id])? > 0 {
                        expired.push((id, content));
                        if is_img {
                            deleted_any_image = true;
                        }
                    }
                }
            }
        }
        tx.commit()?;
        if deleted_any_image {
            cleanup_orphan_images(&guard.conn, &guard.storage_dir);
        }
        Ok(expired)
    }

    /// Deletes all unpinned expired clipboard items and returns their content strings.
    pub fn purge_expired_items(&self) -> rusqlite::Result<Vec<String>> {
        Ok(self
            .purge_expired_items_detailed()?
            .into_iter()
            .map(|(_, c)| c)
            .collect())
    }

    /// Checkpoints WAL and compacts SQLite free pages via `VACUUM`, returning `(before_bytes, after_bytes)`.
    pub fn vacuum_database(&self) -> rusqlite::Result<(u64, u64)> {
        let guard = self.lock_inner();
        let db_size = |p: &Path| -> u64 {
            let mut total = fs::metadata(p).map(|m| m.len()).unwrap_or(0);
            for suffix in ["-wal", "-shm"] {
                let mut os = p.as_os_str().to_os_string();
                os.push(suffix);
                total = total.saturating_add(fs::metadata(PathBuf::from(os)).map(|m| m.len()).unwrap_or(0));
            }
            total
        };
        let before = db_size(&guard.db_path);
        guard.conn.execute_batch(
            "PRAGMA wal_checkpoint(TRUNCATE); VACUUM; PRAGMA wal_checkpoint(TRUNCATE);",
        )?;
        let after = db_size(&guard.db_path);
        Ok((before, after))
    }

    /// Creates a hot, WAL-consistent, compacted standalone SQLite snapshot at `dest_db_path`
    /// via `VACUUM INTO` using an independent WAL connection OFF the global DB Mutex so the
    /// main UI thread NEVER stalls during multi-hundred-MB full-data exports!
    pub fn create_consistent_snapshot(&self, dest_db_path: &Path) -> rusqlite::Result<()> {
        let db_path = {
            let guard = self.lock_inner();
            guard.db_path.clone()
        };
        let _ = fs::remove_file(dest_db_path);
        let snap_conn = Connection::open(&db_path)?;
        let _ = snap_conn.busy_timeout(Duration::from_millis(5000));
        let dest_str = dest_db_path.to_string_lossy().into_owned();
        snap_conn.execute("VACUUM INTO ?1", params![dest_str])?;
        Ok(())
    }

    /// Inspects a standalone SQLite snapshot (`clipboard.db`) and returns the set of bare image
    /// filenames referenced by `Image` items or `Image` snippets (used to whitelist archive image
    /// extraction so stray non-image payloads in untrusted ZIPs can never land on disk).
    /// Reads `(items, snippets, tags)` directly from an already-created SQLite snapshot so
    /// exported `clipboard.db`, `readable/*.json`, `readable/*.csv`, and manifest counts are
    /// guaranteed to reflect the exact same point-in-time state.
    pub fn read_snapshot_export_bundle(
        snapshot_db_path: &Path,
        storage_dir: &Path,
    ) -> rusqlite::Result<(Vec<ClipboardItem>, Vec<SnippetItem>, Vec<CustomTagItem>)> {
        let conn = Connection::open_with_flags(
            snapshot_db_path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        let items = {
            let mut stmt = conn.prepare(
                "SELECT Id, ItemType, Content, Summary, SourceApp, SourceProcess, CreatedAt,
                        IsPinned, CharCount, Sha256, CustomTag, OcrText, COALESCE(ExpiresAt, ''),
                        COALESCE(RichFormatMask, 0), COALESCE(RichBytes, 0)
                 FROM ClipboardItems
                 ORDER BY IsPinned DESC, SortOrder DESC, CreatedAt DESC, Id DESC",
            )?;
            let rows = stmt.query_map([], |r| read_item_row(r, storage_dir))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        let snippets = {
            let mut stmt = conn.prepare(
                "SELECT Id, COALESCE(SnippetType, 'Text'), Title, Content, Folder, ShortcutAlias,
                        IsPinned, UseCount, SortOrder, CreatedAt, UpdatedAt, COALESCE(IsSensitive, 0)
                 FROM Snippets
                 ORDER BY IsPinned DESC, SortOrder DESC, Id DESC",
            )?;
            let rows = stmt.query_map([], |r| read_snippet_row(r, storage_dir))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        let tags = {
            let mut stmt = conn.prepare(
                "SELECT Id, TagName, TagIcon, SortOrder, CreatedAt
                 FROM CustomTags
                 ORDER BY SortOrder ASC, Id ASC",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok(CustomTagItem {
                    id: r.get(0)?,
                    tag_name: r.get(1)?,
                    tag_icon: r.get(2)?,
                    sort_order: r.get(3)?,
                    created_at: r.get(4)?,
                })
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        Ok((items, snippets, tags))
    }

    pub fn list_snapshot_referenced_image_names(
        snapshot_db_path: &Path,
    ) -> rusqlite::Result<HashSet<String>> {
        let src_conn = Connection::open_with_flags(
            snapshot_db_path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        let mut names = HashSet::new();
        let mut push_rel = |rel: &str| {
            let trimmed = rel.trim();
            let lower = trimmed.to_ascii_lowercase();
            if let Some(rest) = lower
                .strip_prefix("images\\")
                .or_else(|| lower.strip_prefix("images/"))
            {
                let orig = &trimmed[trimmed.len() - rest.len()..];
                if !orig.is_empty()
                    && !orig.contains(['/', '\\', ':', '\0'])
                    && orig != "."
                    && orig != ".."
                {
                    names.insert(orig.to_string());
                }
            }
        };
        if let Ok(mut st) =
            src_conn.prepare("SELECT Content FROM ClipboardItems WHERE LOWER(ItemType) = 'image'")
        {
            if let Ok(rows) = st.query_map([], |r| r.get::<_, Option<String>>(0)) {
                for row in rows.flatten().flatten() {
                    push_rel(&row);
                }
            }
        }
        if let Ok(mut st) =
            src_conn.prepare("SELECT Content FROM Snippets WHERE LOWER(SnippetType) = 'image'")
        {
            if let Ok(rows) = st.query_map([], |r| r.get::<_, Option<String>>(0)) {
                for row in rows.flatten().flatten() {
                    push_rel(&row);
                }
            }
        }
        Ok(names)
    }

    /// Reads ALL clipboard items (including images & files) for full-data archive export.
    pub fn get_all_items_for_export(&self) -> rusqlite::Result<Vec<ClipboardItem>> {
        let guard = self.lock_inner();
        let storage_dir = guard.storage_dir.clone();
        let mut stmt = guard.conn.prepare(
            "SELECT Id, ItemType, Content, Summary, SourceApp, SourceProcess, CreatedAt,
                    IsPinned, CharCount, Sha256, CustomTag, OcrText, ExpiresAt,
                    RichFormatMask, RichBytes
             FROM ClipboardItems
             ORDER BY IsPinned DESC, SortOrder DESC, Id DESC",
        )?;
        let rows = stmt.query_map([], |r| read_item_row(r, &storage_dir))?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    /// Non-destructively merges a CopyBox full-data SQLite snapshot (`clipboard.db`) into the
    /// live database in a single atomic transaction: merges tags, items (dedup by SHA-256 +
    /// preserves NULL-safe legacy rows + preserves relative SortOrder without burying fresh
    /// items), rich formats (`ClipboardRichFormats`, upgrading existing plain rows), and snippets.
    pub fn merge_full_data_snapshot(
        &self,
        snapshot_db_path: &Path,
    ) -> rusqlite::Result<FullDataMergeCounts> {
        let src_conn = Connection::open_with_flags(
            snapshot_db_path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;

        // 1. Read tags from snapshot
        let mut src_tags: Vec<(String, String)> = Vec::new();
        if let Ok(mut st) =
            src_conn.prepare("SELECT TagName, TagIcon FROM CustomTags ORDER BY SortOrder ASC, Id ASC")
        {
            if let Ok(rows) = st.query_map([], |r| {
                Ok((
                    r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                    r.get::<_, Option<String>>(1)?
                        .unwrap_or_else(|| "🏷️".to_string()),
                ))
            }) {
                for row in rows.flatten() {
                    src_tags.push(row);
                }
            }
        }

        // 2. Read rich formats map (src_item_id -> Vec<(FormatName, Payload, RawSize)>)
        let mut rich_by_src_id: std::collections::HashMap<i64, Vec<(String, Vec<u8>, i64)>> =
            std::collections::HashMap::new();
        if let Ok(mut st) = src_conn.prepare(
            "SELECT ItemId, FormatName, Payload, RawSize FROM ClipboardRichFormats",
        ) {
            if let Ok(rows) = st.query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Vec<u8>>(2)?,
                    r.get::<_, Option<i64>>(3)?.unwrap_or(0),
                ))
            }) {
                for (iid, fname, payload, raw_sz) in rows.flatten() {
                    rich_by_src_id
                        .entry(iid)
                        .or_default()
                        .push((fname, payload, raw_sz));
                }
            }
        }

        // 3. Read all clipboard items from snapshot (NULL-safe across legacy v3/v4 schemas,
        //    preserving relative SortOrder + ExpiresAt burn-after-reading timestamps).
        #[allow(clippy::type_complexity)]
        let mut src_items: Vec<(
            i64,
            String,
            String,
            String,
            String,
            String,
            String,
            i64,
            i64,
            String,
            String,
            String,
            String,
            i64,
            i64,
        )> = Vec::new();
        {
            let has_rich_cols = src_conn
                .prepare("SELECT RichFormatMask, RichBytes FROM ClipboardItems LIMIT 1")
                .is_ok();
            let has_sort_col = src_conn
                .prepare("SELECT SortOrder FROM ClipboardItems LIMIT 1")
                .is_ok();
            let has_expires_col = src_conn
                .prepare("SELECT ExpiresAt FROM ClipboardItems LIMIT 1")
                .is_ok();
            let order_clause = if has_sort_col {
                "ORDER BY SortOrder ASC, CreatedAt ASC, Id ASC"
            } else {
                "ORDER BY CreatedAt ASC, Id ASC"
            };
            let expires_expr = if has_expires_col {
                "COALESCE(ExpiresAt, '')"
            } else {
                "''"
            };
            let sql = if has_rich_cols {
                format!(
                    "SELECT Id, ItemType, Content, Summary, SourceApp, SourceProcess, CreatedAt,
                            IsPinned, CharCount, Sha256, CustomTag, OcrText, {expires_expr}, RichFormatMask, RichBytes
                     FROM ClipboardItems {order_clause}"
                )
            } else {
                format!(
                    "SELECT Id, ItemType, Content, Summary, SourceApp, SourceProcess, CreatedAt,
                            IsPinned, CharCount, Sha256, CustomTag, OcrText, {expires_expr}, 0, 0
                     FROM ClipboardItems {order_clause}"
                )
            };
            let mut st = src_conn.prepare(&sql)?;
            let rows = st.query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, Option<String>>(1)?
                        .unwrap_or_else(|| "Text".to_string()),
                    r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                    r.get::<_, Option<String>>(3)?.unwrap_or_default(),
                    r.get::<_, Option<String>>(4)?.unwrap_or_default(),
                    r.get::<_, Option<String>>(5)?.unwrap_or_default(),
                    r.get::<_, Option<String>>(6)?.unwrap_or_default(),
                    r.get::<_, Option<i64>>(7)?.unwrap_or(0),
                    r.get::<_, Option<i64>>(8)?.unwrap_or(0),
                    r.get::<_, Option<String>>(9)?.unwrap_or_default(),
                    r.get::<_, Option<String>>(10)?.unwrap_or_default(),
                    r.get::<_, Option<String>>(11)?.unwrap_or_default(),
                    r.get::<_, Option<String>>(12)?.unwrap_or_default(),
                    r.get::<_, Option<i64>>(13)?.unwrap_or(0),
                    r.get::<_, Option<i64>>(14)?.unwrap_or(0),
                ))
            })?;
            for row in rows {
                src_items.push(row?);
            }
        }

        // 4. Read all snippets from snapshot (including image snippets; gracefully handle legacy ZIPs lacking IsSensitive!)
        let mut src_snippets: Vec<SnippetItem> = Vec::new();
        let src_has_snip_sensitive: bool = src_conn
            .prepare("PRAGMA table_info(Snippets)")
            .ok()
            .and_then(|mut st| {
                st.query_map([], |r| r.get::<_, String>(1))
                    .ok()
                    .map(|rows| {
                        rows.flatten()
                            .any(|col| col.eq_ignore_ascii_case("IsSensitive"))
                    })
            })
            .unwrap_or(false);
        let snip_select_sql = if src_has_snip_sensitive {
            "SELECT Id, SnippetType, Title, Content, Folder, ShortcutAlias, IsPinned, UseCount, SortOrder, CreatedAt, UpdatedAt, COALESCE(IsSensitive, 0)
             FROM Snippets ORDER BY SortOrder ASC, Id ASC"
        } else {
            "SELECT Id, SnippetType, Title, Content, Folder, ShortcutAlias, IsPinned, UseCount, SortOrder, CreatedAt, UpdatedAt, 0
             FROM Snippets ORDER BY SortOrder ASC, Id ASC"
        };
        if let Ok(mut st) = src_conn.prepare(snip_select_sql) {
            if let Ok(rows) = st.query_map([], |r| {
                Ok(SnippetItem {
                    id: r.get(0)?,
                    snippet_type: r
                        .get::<_, Option<String>>(1)?
                        .unwrap_or_else(|| "Text".to_string()),
                    title: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                    content: r.get::<_, Option<String>>(3)?.unwrap_or_default(),
                    folder: r.get::<_, Option<String>>(4)?.unwrap_or_default(),
                    shortcut_alias: r.get::<_, Option<String>>(5)?.unwrap_or_default(),
                    is_pinned: r.get::<_, Option<i64>>(6)?.unwrap_or(0) == 1,
                    is_sensitive: r.get::<_, Option<i64>>(11)?.unwrap_or(0) == 1,
                    use_count: r.get::<_, Option<i64>>(7)?.unwrap_or(0),
                    sort_order: r.get::<_, Option<i64>>(8)?.unwrap_or(0),
                    created_at: r.get::<_, Option<String>>(9)?.unwrap_or_default(),
                    updated_at: r.get::<_, Option<String>>(10)?.unwrap_or_default(),
                    full_image_path: String::new(),
                })
            }) {
                for sn in rows.flatten() {
                    src_snippets.push(sn);
                }
            }
        }
        drop(src_conn);

        // 5. Merge into live DB inside a single atomic transaction using O(1) HashSet/HashMap dedup
        //    and prepared statements (eliminates O(N*M) scans!).
        let mut guard = self.lock_inner();
        let tx = guard.conn.transaction()?;
        let mut counts = FullDataMergeCounts::default();

        // Preload existing tag names (lowercased)
        let mut existing_tags: HashSet<String> = {
            let mut st = tx.prepare("SELECT LOWER(TagName) FROM CustomTags")?;
            let rows = st.query_map([], |r| r.get::<_, String>(0))?;
            rows.flatten().collect()
        };
        let mut next_tag_sort: i64 = tx
            .query_row(
                "SELECT COALESCE(MAX(SortOrder), 0) FROM CustomTags",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        {
            let mut ins_tag = tx.prepare(
                "INSERT INTO CustomTags (TagName, TagIcon, SortOrder, CreatedAt) VALUES (?1, ?2, ?3, ?4)",
            )?;
            for (name, icon) in src_tags {
                let trimmed = name.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let lower = trimmed.to_lowercase();
                if existing_tags.insert(lower) {
                    next_tag_sort += 1;
                    let ic = if icon.trim().is_empty() { "🏷️" } else { icon.trim() };
                    ins_tag.execute(params![trimmed, ic, next_tag_sort, now_iso_string()])?;
                    counts.tags_added += 1;
                }
            }
        }

        // Preload existing Sha256 -> (Id, RichFormatMask) map for O(1) dedup & rich-format upgrade
        let mut existing_items: std::collections::HashMap<String, (i64, i64)> = {
            let mut st = tx.prepare(
                "SELECT Sha256, Id, COALESCE(RichFormatMask, 0) FROM ClipboardItems WHERE Sha256 != ''",
            )?;
            let rows = st.query_map([], |r| {
                Ok((r.get::<_, String>(0)?, (r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)))
            })?;
            rows.flatten().collect()
        };
        let had_existing_items = !existing_items.is_empty();
        // When merging into a non-empty live DB, place imported historical items chronologically
        // BELOW existing SortOrder (preserving their exact relative order) so importing an old
        // backup never buries today's fresh clipboard cards!
        let min_existing_sort: i64 = tx
            .query_row(
                "SELECT COALESCE(MIN(SortOrder), 0) FROM ClipboardItems",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let new_item_count = src_items.len() as i64;
        let mut next_sort: i64 = if had_existing_items {
            min_existing_sort.saturating_sub(new_item_count.saturating_mul(1000).saturating_add(1000))
        } else {
            0
        };

        let now_local_naive = Local::now().naive_local();
        {
            let mut ins_item = tx.prepare(
                "INSERT INTO ClipboardItems
                 (ItemType, Content, Summary, SourceApp, SourceProcess, CreatedAt, IsPinned,
                  CharCount, Sha256, CustomTag, OcrText, SortOrder, ExpiresAt, RichFormatMask, RichBytes)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            )?;
            let mut ins_rich = tx.prepare(
                "INSERT OR REPLACE INTO ClipboardRichFormats (ItemId, FormatName, Payload, RawSize)
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            let mut upd_rich_meta = tx.prepare(
                "UPDATE ClipboardItems SET RichFormatMask = ?1, RichBytes = ?2 WHERE Id = ?3",
            )?;

            for (
                src_id,
                itype,
                content,
                summary,
                source_app,
                source_proc,
                created_at,
                is_pinned,
                char_count,
                sha256,
                custom_tag,
                ocr_text,
                expires_at,
                rich_mask,
                rich_bytes,
            ) in src_items
            {
                if content.is_empty() {
                    continue;
                }
                // Never resurrect expired burn-after-reading secrets from an older snapshot!
                let exp_trim = expires_at.trim();
                if is_pinned == 0 && !exp_trim.is_empty() {
                    let is_expired = chrono::NaiveDateTime::parse_from_str(
                        exp_trim,
                        "%Y-%m-%dT%H:%M:%S",
                    )
                    .map(|dt| dt <= now_local_naive)
                    .unwrap_or(true);
                    if is_expired {
                        continue;
                    }
                }
                // Deterministic SHA-256 fallback when legacy rows have empty Sha256 (prevents infinite dupes!)
                let norm_sha = if sha256.trim().is_empty() {
                    let mut hasher = Sha256::new();
                    hasher.update(itype.as_bytes());
                    hasher.update(b":");
                    hasher.update(content.as_bytes());
                    format!("{:x}", hasher.finalize())
                } else {
                    sha256
                };
                let rich_rows = rich_by_src_id.remove(&src_id).unwrap_or_default();
                if let Some(&(existing_id, existing_mask)) = existing_items.get(&norm_sha) {
                    // Upgrade existing plain-text row with backup's preserved rich formats if missing!
                    if existing_mask == 0 && !rich_rows.is_empty() && rich_mask != 0 {
                        for (fname, payload, raw_sz) in rich_rows {
                            ins_rich.execute(params![existing_id, fname, payload, raw_sz])?;
                        }
                        upd_rich_meta.execute(params![rich_mask, rich_bytes, existing_id])?;
                        existing_items.insert(norm_sha, (existing_id, rich_mask));
                        counts.rich_items_added += 1;
                    }
                    continue;
                }
                next_sort = next_sort.saturating_add(1000);
                let eff_mask = if rich_rows.is_empty() { 0 } else { rich_mask };
                let eff_bytes = if rich_rows.is_empty() { 0 } else { rich_bytes };
                ins_item.execute(params![
                    itype,
                    content,
                    summary,
                    source_app,
                    source_proc,
                    if created_at.is_empty() { now_iso_string() } else { created_at },
                    is_pinned,
                    char_count,
                    norm_sha,
                    custom_tag,
                    ocr_text,
                    next_sort,
                    exp_trim,
                    eff_mask,
                    eff_bytes,
                ])?;
                let new_id = tx.last_insert_rowid();
                existing_items.insert(norm_sha, (new_id, eff_mask));
                counts.items_added += 1;
                if !rich_rows.is_empty() {
                    for (fname, payload, raw_sz) in rich_rows {
                        ins_rich.execute(params![new_id, fname, payload, raw_sz])?;
                    }
                    counts.rich_items_added += 1;
                }
            }
        }

        // Preload existing snippets (trimmed lower title, content) for O(1) dedup
        let mut existing_snips: HashSet<(String, String)> = {
            let mut st = tx.prepare("SELECT Title, Content FROM Snippets")?;
            let rows = st.query_map([], |r| {
                let t = r.get::<_, Option<String>>(0)?.unwrap_or_default();
                let c = r.get::<_, Option<String>>(1)?.unwrap_or_default();
                Ok((t.trim().to_lowercase(), c))
            })?;
            rows.flatten().collect()
        };
        let mut next_sn_sort: i64 = tx
            .query_row("SELECT COALESCE(MAX(SortOrder), 0) FROM Snippets", [], |r| {
                r.get(0)
            })
            .unwrap_or(0);
        {
            let mut ins_snip = tx.prepare(
                "INSERT INTO Snippets
                 (SnippetType, Title, Content, Folder, ShortcutAlias, IsPinned, UseCount, SortOrder, CreatedAt, UpdatedAt, IsSensitive)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            )?;
            for sn in src_snippets {
                if sn.content.trim().is_empty() {
                    continue;
                }
                let trimmed_title = sn.title.trim();
                let dedup_key = (trimmed_title.to_lowercase(), sn.content.clone());
                if !existing_snips.insert(dedup_key) {
                    continue;
                }
                next_sn_sort += 1000;
                ins_snip.execute(params![
                    if sn.snippet_type.trim().is_empty() { "Text" } else { sn.snippet_type.trim() },
                    trimmed_title,
                    sn.content,
                    sn.folder.trim(),
                    sn.shortcut_alias.trim(),
                    if sn.is_pinned { 1 } else { 0 },
                    sn.use_count.max(0),
                    next_sn_sort,
                    if sn.created_at.is_empty() { now_iso_string() } else { sn.created_at },
                    if sn.updated_at.is_empty() { now_iso_string() } else { sn.updated_at },
                    if sn.is_sensitive { 1 } else { 0 },
                ])?;
                counts.snippets_added += 1;
            }
        }

        tx.commit()?;
        Ok(counts)
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct FullDataMergeCounts {
    pub items_added: usize,
    pub rich_items_added: usize,
    pub snippets_added: usize,
    pub tags_added: usize,
}

fn join_storage_rel_path(storage_dir: &Path, rel: &str) -> PathBuf {
    #[cfg(windows)]
    {
        storage_dir.join(rel)
    }
    #[cfg(not(windows))]
    {
        if rel.contains('\\') {
            storage_dir.join(rel.replace('\\', "/"))
        } else {
            storage_dir.join(rel)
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
        "PRAGMA foreign_keys = ON;
         PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA busy_timeout = 3000;
         PRAGMA cache_size = -2000;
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

         CREATE TABLE IF NOT EXISTS Snippets (
             Id INTEGER PRIMARY KEY AUTOINCREMENT,
             SnippetType TEXT NOT NULL DEFAULT 'Text',
             Title TEXT NOT NULL DEFAULT '',
             Content TEXT NOT NULL,
             Folder TEXT NOT NULL DEFAULT '',
             ShortcutAlias TEXT NOT NULL DEFAULT '',
             IsPinned INTEGER NOT NULL DEFAULT 0,
             IsSensitive INTEGER NOT NULL DEFAULT 0,
             UseCount INTEGER NOT NULL DEFAULT 0,
             SortOrder INTEGER NOT NULL DEFAULT 0,
             CreatedAt TEXT NOT NULL,
             UpdatedAt TEXT NOT NULL
         );

         CREATE INDEX IF NOT EXISTS idx_items_created ON ClipboardItems(CreatedAt DESC);
         CREATE INDEX IF NOT EXISTS idx_items_sha256 ON ClipboardItems(Sha256);
         CREATE INDEX IF NOT EXISTS idx_items_pinned ON ClipboardItems(IsPinned);
         CREATE INDEX IF NOT EXISTS idx_items_type ON ClipboardItems(ItemType);
         CREATE INDEX IF NOT EXISTS idx_snippets_sort ON Snippets(IsPinned DESC, SortOrder DESC, Id DESC);
         CREATE INDEX IF NOT EXISTS idx_snippets_folder ON Snippets(Folder);",
    )?;

    ensure_v3_columns(&conn)?;
    ensure_v5_columns(&conn)?;
    ensure_v52_rich_schema(&conn)?;

    // Only purge unpinned, untagged legacy corrupt Text rows whose content is literally a CopyBox
    // hex cache path (`images\<32|64 hex>.png`), never touching user-copied paths like `images/logo.png`.
    let legacy_corrupt_ids: Vec<i64> = {
        let mut stmt = conn.prepare(
            "SELECT Id, Content FROM ClipboardItems
             WHERE ItemType = 'Text' AND IsPinned = 0 AND (CustomTag IS NULL OR CustomTag = '')
               AND (Content LIKE 'images\\%.png' OR Content LIKE 'images/%.png')",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
        rows.flatten()
            .filter(|(_, content)| {
                let fname = content
                    .strip_prefix("images\\")
                    .or_else(|| content.strip_prefix("images/"))
                    .unwrap_or("");
                fname
                    .strip_suffix(".png")
                    .is_some_and(|stem| {
                        (stem.len() == 32 || stem.len() == 64)
                            && stem.bytes().all(|b| b.is_ascii_hexdigit())
                    })
            })
            .map(|(id, _)| id)
            .collect()
    };
    if !legacy_corrupt_ids.is_empty() {
        let mut del = conn.prepare("DELETE FROM ClipboardItems WHERE Id = ?1")?;
        for id in legacy_corrupt_ids {
            let _ = del.execute(params![id]);
        }
    }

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
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_items_sort_order ON ClipboardItems(SortOrder DESC)",
        [],
    )?;
    Ok(())
}

fn ensure_v5_columns(conn: &Connection) -> rusqlite::Result<()> {
    let mut has_expires = false;
    {
        let mut stmt = conn.prepare("PRAGMA table_info(ClipboardItems)")?;
        let cols = stmt.query_map([], |r| r.get::<_, String>(1))?;
        for col in cols.flatten() {
            if col.eq_ignore_ascii_case("ExpiresAt") {
                has_expires = true;
            }
        }
    }
    if !has_expires {
        conn.execute(
            "ALTER TABLE ClipboardItems ADD COLUMN ExpiresAt TEXT DEFAULT ''",
            [],
        )?;
    }

    let mut has_snip_type = false;
    let mut has_snip_sensitive = false;
    {
        let mut stmt = conn.prepare("PRAGMA table_info(Snippets)")?;
        let cols = stmt.query_map([], |r| r.get::<_, String>(1))?;
        for col in cols.flatten() {
            if col.eq_ignore_ascii_case("SnippetType") {
                has_snip_type = true;
            } else if col.eq_ignore_ascii_case("IsSensitive") {
                has_snip_sensitive = true;
            }
        }
    }
    if !has_snip_type {
        conn.execute(
            "ALTER TABLE Snippets ADD COLUMN SnippetType TEXT NOT NULL DEFAULT 'Text'",
            [],
        )?;
    }
    if !has_snip_sensitive {
        conn.execute(
            "ALTER TABLE Snippets ADD COLUMN IsSensitive INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }
    // Partial index for O(1) burn-after-reading checks + case-insensitive folder index for Snippets
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_items_expires_at ON ClipboardItems(ExpiresAt) WHERE ExpiresAt IS NOT NULL AND ExpiresAt != ''",
        [],
    )?;
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_snippets_folder_nocase ON Snippets(Folder COLLATE NOCASE)",
        [],
    )?;
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_items_type_nocase ON ClipboardItems(ItemType COLLATE NOCASE)",
        [],
    )?;
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_items_custom_tag_nocase ON ClipboardItems(CustomTag COLLATE NOCASE)",
        [],
    )?;
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_items_created_id ON ClipboardItems(CreatedAt DESC, Id DESC)",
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
            "{\n  \"app\": \"CopyBox\",\n  \"version\": \"5.2.5\",\n  \"engine\": \"Rust + Direct2D\"\n}",
            "[代码] JSON Config",
            "VS Code",
            "Code.exe",
        ),
        (
            "Text",
            "欢迎使用 CopyBox v5.2.5：纯 Rust 原生极速离线剪贴板，支持 WebDAV 全量/图片/压缩富文本同步、0%~100% 透明度调节、侧边栏移出收回时长自定义与粘贴后自动移至顶部。",
            "欢迎使用 CopyBox v5.2.5",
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

fn read_snippet_row(r: &Row<'_>, storage_dir: &Path) -> rusqlite::Result<SnippetItem> {
    let snippet_type = r
        .get::<_, Option<String>>(1)?
        .unwrap_or_else(|| "Text".to_string());
    let content: String = r.get(3)?;
    let full_image_path = if snippet_type.eq_ignore_ascii_case("Image") {
        join_storage_rel_path(storage_dir, &content)
            .to_string_lossy()
            .into_owned()
    } else {
        String::new()
    };
    Ok(SnippetItem {
        id: r.get(0)?,
        snippet_type,
        title: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
        content,
        folder: r.get::<_, Option<String>>(4)?.unwrap_or_default(),
        shortcut_alias: r.get::<_, Option<String>>(5)?.unwrap_or_default(),
        is_pinned: r.get::<_, i64>(6)? == 1,
        is_sensitive: r.get::<_, Option<i64>>(11)?.unwrap_or(0) == 1,
        use_count: r.get::<_, Option<i64>>(7)?.unwrap_or(0),
        sort_order: r.get::<_, Option<i64>>(8)?.unwrap_or(0),
        created_at: r.get::<_, Option<String>>(9)?.unwrap_or_else(now_iso_string),
        updated_at: r.get::<_, Option<String>>(10)?.unwrap_or_else(now_iso_string),
        full_image_path,
    })
}

fn read_list_item_row(r: &Row<'_>, storage_dir: &Path) -> rusqlite::Result<ClipboardItem> {
    let mut item = read_item_row(r, storage_dir)?;
    if let Some((cut_byte, _)) = item.content.char_indices().nth(LIST_PREVIEW_CONTENT_MAX_CHARS) {
        item.content.truncate(cut_byte);
        item.content_truncated = true;
    }
    Ok(item)
}

fn compute_rich_meta(formats: &[RichFormatPayload]) -> (u32, i64) {
    let mut mask = 0u32;
    let mut raw_total = 0i64;
    for rf in formats {
        let bit = rf.mask_bit();
        if bit != 0 && !rf.raw_bytes.is_empty() {
            mask |= bit;
            raw_total = raw_total.saturating_add(rf.raw_bytes.len() as i64);
        }
    }
    (mask, raw_total)
}

fn ensure_v52_rich_schema(conn: &Connection) -> rusqlite::Result<()> {
    let mut has_rich_mask = false;
    let mut has_rich_bytes = false;
    {
        let mut stmt = conn.prepare("PRAGMA table_info(ClipboardItems)")?;
        let cols = stmt.query_map([], |r| r.get::<_, String>(1))?;
        for col in cols.flatten() {
            if col.eq_ignore_ascii_case("RichFormatMask") {
                has_rich_mask = true;
            } else if col.eq_ignore_ascii_case("RichBytes") {
                has_rich_bytes = true;
            }
        }
    }
    if !has_rich_mask {
        conn.execute(
            "ALTER TABLE ClipboardItems ADD COLUMN RichFormatMask INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }
    if !has_rich_bytes {
        conn.execute(
            "ALTER TABLE ClipboardItems ADD COLUMN RichBytes INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS ClipboardRichFormats (
             ItemId INTEGER NOT NULL,
             FormatName TEXT NOT NULL,
             Payload BLOB NOT NULL,
             RawSize INTEGER NOT NULL DEFAULT 0,
             PRIMARY KEY (ItemId, FormatName),
             FOREIGN KEY (ItemId) REFERENCES ClipboardItems(Id) ON DELETE CASCADE
         );
         CREATE INDEX IF NOT EXISTS idx_rich_item ON ClipboardRichFormats(ItemId);
         CREATE INDEX IF NOT EXISTS idx_items_rich_prune
             ON ClipboardItems(SortOrder DESC, CreatedAt DESC, Id DESC)
             WHERE RichFormatMask != 0 AND IsPinned = 0 AND (CustomTag IS NULL OR CustomTag = '');
         DELETE FROM ClipboardRichFormats WHERE ItemId NOT IN (SELECT Id FROM ClipboardItems);",
    )?;
    Ok(())
}

fn read_item_row(r: &Row<'_>, storage_dir: &Path) -> rusqlite::Result<ClipboardItem> {
    let item_type: String = r.get(1)?;
    let content: String = r.get(2)?;
    let full_image_path = if item_type.eq_ignore_ascii_case("Image") {
        join_storage_rel_path(storage_dir, &content)
            .to_string_lossy()
            .into_owned()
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
        expires_at: r.get::<_, Option<String>>(12).ok().flatten().unwrap_or_default(),
        rich_format_mask: r.get::<_, i64>(13).unwrap_or(0).max(0) as u32,
        rich_total_bytes: r.get::<_, i64>(14).unwrap_or(0).max(0),
        pending_rich_formats: Vec::new(),
        full_image_path,
        is_ocr_keyword_matched: false,
        content_truncated: false,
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

/// Collects all lowercased image cache filenames currently referenced by EITHER `ClipboardItems`
/// OR `Snippets` so neither orphan cleanup nor old-image cleanup can ever delete favorited images!
fn collect_referenced_image_filenames(conn: &Connection) -> HashSet<String> {
    let mut referenced: HashSet<String> = HashSet::new();
    for sql in [
        "SELECT Content FROM ClipboardItems WHERE ItemType = 'Image'",
        "SELECT Content FROM Snippets WHERE SnippetType = 'Image'",
    ] {
        if let Ok(mut stmt) = conn.prepare(sql) {
            if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
                for rel in rows.flatten() {
                    if let Some(fname) = Path::new(&rel).file_name() {
                        referenced.insert(fname.to_string_lossy().to_ascii_lowercase());
                    }
                }
            }
        }
    }
    referenced
}

fn cleanup_orphan_images(conn: &Connection, storage_dir: &Path) {
    let images_dir = storage_dir.join("images");
    if !images_dir.is_dir() {
        return;
    }

    let referenced = collect_referenced_image_filenames(conn);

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
