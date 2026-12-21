use crate::models::ClipboardItem;
use crate::sensitive::inspect_and_mask;

/// Strips trailing `\r\n` / `\n` from single-line items (e.g. cells copied from Excel/WPS
/// like `"北京分公司\r\n"`) while leaving genuinely multi-line text untouched.
pub fn clean_queue_item_text(raw: &str, trim_single_line_newline: bool) -> String {
    if !trim_single_line_newline {
        return raw.to_string();
    }
    let stripped = raw.trim_end_matches(['\r', '\n']);
    let stripped = stripped.trim_start_matches(['\r', '\n']);
    if !stripped.contains('\n') && !stripped.contains('\r') {
        stripped.to_string()
    } else {
        raw.to_string()
    }
}

/// Produces a crisp single-line preview for HUD toasts and queue bars, honoring sensitive-data masking
/// so API keys, passwords, ID cards, bank cards, and phone numbers never flash in plaintext on screen.
pub fn format_queue_preview(item: &ClipboardItem, mask_sensitive: bool, max_chars: usize) -> String {
    if item.is_image() {
        if let Some(title) = item.custom_title() {
            return truncate_chars(&format!("[图] {title}"), max_chars);
        }
        return "[图片]".to_string();
    }
    if item.is_file() {
        if let Some(title) = item.custom_title() {
            return truncate_chars(title, max_chars);
        }
        let first = item
            .content
            .lines()
            .map(str::trim)
            .find(|s| !s.is_empty())
            .unwrap_or("[文件]");
        let name = std::path::Path::new(first)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(first);
        let count = item
            .content
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .count();
        let label = if count > 1 {
            format!("{name} (+{})", count - 1)
        } else {
            name.to_string()
        };
        return truncate_chars(&label, max_chars);
    }
    // Slice a bounded prefix BEFORE regex masking / whitespace collapsing so 1MB+ clips stay O(1)
    let sample_limit = (max_chars.saturating_mul(6)).clamp(160, 1024);
    let sample: String = item.content.chars().take(sample_limit).collect();
    let display = if mask_sensitive {
        let m = inspect_and_mask(&sample);
        if m.is_sensitive {
            m.masked_text
        } else {
            sample
        }
    } else {
        sample
    };
    let mut collapsed = String::with_capacity(max_chars.saturating_mul(4).min(256));
    let mut count = 0usize;
    let mut prev_ws = true;
    for ch in display.chars() {
        if ch.is_whitespace() {
            if !prev_ws {
                if count >= max_chars {
                    collapsed.push('…');
                    return collapsed;
                }
                collapsed.push(' ');
                count += 1;
                prev_ws = true;
            }
        } else {
            if count >= max_chars {
                collapsed.push('…');
                return collapsed;
            }
            collapsed.push(ch);
            count += 1;
            prev_ws = false;
        }
    }
    collapsed.trim_end().to_string()
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let mut out = String::new();
    let mut count = 0usize;
    for ch in s.chars() {
        if count >= max_chars {
            out.push('…');
            return out;
        }
        out.push(ch);
        count += 1;
    }
    out
}

#[derive(Debug, Clone)]
pub struct QueueTakeResult {
    pub item: ClipboardItem,
    pub seq_num: usize,
    pub session_total: usize,
    pub remaining: usize,
    pub next_item: Option<ClipboardItem>,
    pub wrapped_loop: bool,
}

#[derive(Debug, Clone, Default)]
pub struct PasteQueueState {
    items: Vec<ClipboardItem>,
    pasted_history: Vec<ClipboardItem>,
    cursor: usize,
    reverse: bool,
    loop_mode: bool,
    session_pasted: usize,
    last_seq_hash: String,
    last_seq_ms: u64,
}

impl PasteQueueState {
    pub fn new(reverse: bool, loop_mode: bool) -> Self {
        Self {
            items: Vec::new(),
            pasted_history: Vec::new(),
            cursor: 0,
            reverse,
            loop_mode,
            session_pasted: 0,
            last_seq_hash: String::new(),
            last_seq_ms: 0,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn items(&self) -> &[ClipboardItem] {
        &self.items
    }

    pub fn reverse(&self) -> bool {
        self.reverse
    }

    pub fn loop_mode(&self) -> bool {
        self.loop_mode
    }

    pub fn set_reverse(&mut self, rev: bool) {
        if self.reverse != rev {
            self.reverse = rev;
            self.cursor = 0;
        }
    }

    pub fn toggle_reverse(&mut self) -> bool {
        self.set_reverse(!self.reverse);
        self.reverse
    }

    pub fn set_loop_mode(&mut self, loop_mode: bool) {
        self.loop_mode = loop_mode;
        if !loop_mode {
            self.cursor = 0;
        } else if !self.items.is_empty() {
            self.cursor %= self.items.len();
        }
    }

    pub fn toggle_loop_mode(&mut self) -> bool {
        self.set_loop_mode(!self.loop_mode);
        self.loop_mode
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.pasted_history.clear();
        self.cursor = 0;
        self.session_pasted = 0;
        self.last_seq_hash.clear();
        self.last_seq_ms = 0;
    }

    pub fn can_step_back(&self) -> bool {
        (self.loop_mode && !self.items.is_empty()) || !self.pasted_history.is_empty()
    }

    pub fn persisted_ids(&self) -> Vec<i64> {
        self.items.iter().map(|i| i.id).collect()
    }

    /// Restores the most recently pasted item back to `#1` (or steps cursor backwards in loop mode),
    /// allowing instant recovery when the user accidentally pasted into the wrong field!
    pub fn step_back(&mut self) -> Option<ClipboardItem> {
        if self.loop_mode && !self.items.is_empty() {
            let len = self.items.len();
            self.cursor = (self.cursor + len - 1) % len;
            return self.peek_next().cloned();
        }
        let prev = self.pasted_history.pop()?;
        if self.reverse {
            self.items.push(prev.clone());
        } else {
            self.items.insert(0, prev.clone());
        }
        self.session_pasted = self.session_pasted.saturating_sub(1);
        self.cursor = 0;
        Some(prev)
    }

    /// Re-inserts un-pasted items (e.g. after a foreground-change safety abort during Auto-Fill All)
    /// back at the very front of the queue in their exact upcoming paste order.
    pub fn prepend_remaining(&mut self, remaining: Vec<ClipboardItem>) {
        if remaining.is_empty() {
            return;
        }
        if self.reverse {
            // In LIFO mode, the last element of `self.items` is pasted first (`#1`),
            // so push `remaining` in reverse order onto the back.
            for it in remaining.into_iter().rev() {
                self.items.push(it);
            }
        } else {
            let mut merged = remaining;
            merged.append(&mut self.items);
            self.items = merged;
        }
        self.cursor = 0;
    }

    /// Consumes a specific display slot (`0`-based in current paste order) immediately for
    /// click-to-jump pasting from the expanded Queue Drawer.
    pub fn take_display_slot(&mut self, disp_idx: usize) -> Option<QueueTakeResult> {
        let order = self.display_order_raw_indices();
        let &raw_idx = order.get(disp_idx)?;
        if self.loop_mode {
            let total = self.items.len();
            let item = self.items[raw_idx].clone();
            let cur_pos = (self.cursor + disp_idx) % total;
            let seq_num = cur_pos + 1;
            let next_cursor = (cur_pos + 1) % total;
            let wrapped_loop = next_cursor == 0;
            self.cursor = next_cursor;
            let next_item = self.peek_next().cloned();
            Some(QueueTakeResult {
                item,
                seq_num,
                session_total: total,
                remaining: total,
                next_item,
                wrapped_loop,
            })
        } else {
            let session_total = self.session_pasted + self.items.len();
            let seq_num = self.session_pasted + 1;
            let item = self.items.remove(raw_idx);
            self.push_pasted_history(item.clone());
            let remaining = self.items.len();
            if remaining == 0 {
                self.session_pasted = 0;
                self.cursor = 0;
            } else {
                self.session_pasted = seq_num;
            }
            let next_item = self.peek_next().cloned();
            Some(QueueTakeResult {
                item,
                seq_num,
                session_total,
                remaining,
                next_item,
                wrapped_loop: false,
            })
        }
    }

    fn push_pasted_history(&mut self, item: ClipboardItem) {
        self.pasted_history.push(item);
        if self.pasted_history.len() > 50 {
            let excess = self.pasted_history.len() - 50;
            self.pasted_history.drain(0..excess);
        }
    }

    /// Appends an item from external sequential copy (`Ctrl+Alt+C`), preserving intentional
    /// duplicates like `A -> B -> A` while ignoring accidental `<600ms` double-press of `Ctrl+C`
    /// on the exact same payload.
    pub fn push_sequential(&mut self, item: ClipboardItem, now_ms: u64) -> bool {
        if !item.sha256.is_empty()
            && self.last_seq_hash == item.sha256
            && now_ms.saturating_sub(self.last_seq_ms) < 600
        {
            return false;
        }
        if self.items.is_empty() {
            self.session_pasted = 0;
            self.cursor = 0;
        }
        self.last_seq_hash = item.sha256.clone();
        self.last_seq_ms = now_ms;
        self.items.push(item);
        true
    }

    /// Appends an item directly (preserving sequence and duplicates when queued from batch).
    pub fn push_back(&mut self, item: ClipboardItem) {
        if self.items.is_empty() {
            self.session_pasted = 0;
            self.cursor = 0;
        }
        self.items.push(item);
    }

    /// Toggles membership for a single card from UI (`Q` / context menu).
    /// Returns `true` if added, `false` if removed.
    pub fn toggle_card_by_id(&mut self, item: ClipboardItem) -> bool {
        if self.items.iter().any(|q| q.id == item.id) {
            self.remove_by_card_id(item.id);
            false
        } else {
            self.push_back(item);
            true
        }
    }

    pub fn contains_card_id(&self, id: i64) -> bool {
        self.items.iter().any(|q| q.id == id)
    }

    pub fn remove_by_card_id(&mut self, id: i64) {
        let old_len = self.items.len();
        let old_cursor = if old_len > 0 { self.cursor % old_len } else { 0 };
        let removed_before = if self.loop_mode && old_cursor > 0 {
            if self.reverse {
                (0..old_cursor)
                    .filter(|&bp| self.items[old_len - 1 - bp].id == id)
                    .count()
            } else {
                (0..old_cursor)
                    .filter(|&bp| self.items[bp].id == id)
                    .count()
            }
        } else {
            0
        };
        self.items.retain(|q| q.id != id);
        self.pasted_history.retain(|q| q.id != id);
        if self.items.is_empty() {
            self.cursor = 0;
            self.session_pasted = 0;
        } else if self.loop_mode {
            self.cursor = old_cursor.saturating_sub(removed_before) % self.items.len();
        } else {
            self.cursor %= self.items.len();
        }
    }

    /// Removes the most recently added item (Undo Last).
    pub fn undo_last(&mut self) -> Option<ClipboardItem> {
        let popped = self.items.pop()?;
        if self.items.is_empty() {
            self.cursor = 0;
            self.session_pasted = 0;
            self.last_seq_hash.clear();
        } else {
            self.cursor %= self.items.len();
            self.last_seq_hash = self
                .items
                .last()
                .map(|i| i.sha256.clone())
                .unwrap_or_default();
        }
        Some(popped)
    }

    /// Returns raw indices into `self.items` ordered by exact upcoming paste order (`[0]` is `#1` next).
    pub fn display_order_raw_indices(&self) -> Vec<usize> {
        let len = self.items.len();
        if len == 0 {
            return Vec::new();
        }
        let mut order: Vec<usize> = if self.reverse {
            (0..len).rev().collect()
        } else {
            (0..len).collect()
        };
        if self.loop_mode && self.cursor > 0 {
            order.rotate_left(self.cursor % len);
        }
        order
    }

    /// Returns 1-based `#1, #2...` paste-order badges for a given card ID.
    pub fn queue_positions_for_card_id(&self, id: i64) -> Vec<usize> {
        let order = self.display_order_raw_indices();
        let mut out = Vec::new();
        for (disp_pos, raw_idx) in order.into_iter().enumerate() {
            if self.items[raw_idx].id == id {
                out.push(disp_pos + 1);
            }
        }
        out
    }

    pub fn peek_next(&self) -> Option<&ClipboardItem> {
        let order = self.display_order_raw_indices();
        order.first().and_then(|&idx| self.items.get(idx))
    }

    pub fn remove_display_slot(&mut self, disp_idx: usize) -> Option<ClipboardItem> {
        let old_len = self.items.len();
        let order = self.display_order_raw_indices();
        let &raw_idx = order.get(disp_idx)?;
        let old_cursor = if old_len > 0 { self.cursor % old_len } else { 0 };
        let base_pos = (old_cursor + disp_idx) % old_len;
        let removed = self.items.remove(raw_idx);
        if self.items.is_empty() {
            self.cursor = 0;
            self.session_pasted = 0;
        } else if self.loop_mode {
            let next_cur = if base_pos < old_cursor {
                old_cursor - 1
            } else {
                old_cursor
            };
            self.cursor = next_cur % self.items.len();
        } else {
            self.cursor %= self.items.len();
        }
        Some(removed)
    }

    pub fn move_display_slot(&mut self, disp_idx: usize, delta: isize) -> bool {
        let order = self.display_order_raw_indices();
        let target = disp_idx as isize + delta;
        if target < 0 || target as usize >= order.len() {
            return false;
        }
        let raw_a = order[disp_idx];
        let raw_b = order[target as usize];
        self.items.swap(raw_a, raw_b);
        true
    }

    /// Skips the current next item (removes in pop mode, advances cursor in loop mode).
    pub fn skip_next(&mut self) -> Option<(ClipboardItem, Option<ClipboardItem>)> {
        let order = self.display_order_raw_indices();
        let &raw_idx = order.first()?;
        if self.loop_mode {
            let skipped = self.items[raw_idx].clone();
            self.cursor = (self.cursor + 1) % self.items.len();
            let following = self.peek_next().cloned();
            Some((skipped, following))
        } else {
            let skipped = self.items.remove(raw_idx);
            if self.items.is_empty() {
                self.cursor = 0;
                self.session_pasted = 0;
            }
            let following = self.peek_next().cloned();
            Some((skipped, following))
        }
    }

    /// Consumes (or advances in loop mode) the next item to paste and returns rich HUD metadata.
    pub fn take_next(&mut self) -> Option<QueueTakeResult> {
        let order = self.display_order_raw_indices();
        let &raw_idx = order.first()?;
        if self.loop_mode {
            let total = self.items.len();
            let seq_num = (self.cursor % total) + 1;
            let item = self.items[raw_idx].clone();
            self.cursor = (self.cursor + 1) % total;
            let wrapped_loop = self.cursor == 0;
            let next_item = self.peek_next().cloned();
            Some(QueueTakeResult {
                item,
                seq_num,
                session_total: total,
                remaining: total,
                next_item,
                wrapped_loop,
            })
        } else {
            let session_total = self.session_pasted + self.items.len();
            let seq_num = self.session_pasted + 1;
            let item = self.items.remove(raw_idx);
            self.push_pasted_history(item.clone());
            let remaining = self.items.len();
            if remaining == 0 {
                self.session_pasted = 0;
                self.cursor = 0;
            } else {
                self.session_pasted = seq_num;
            }
            let next_item = self.peek_next().cloned();
            Some(QueueTakeResult {
                item,
                seq_num,
                session_total,
                remaining,
                next_item,
                wrapped_loop: false,
            })
        }
    }

    /// Extracts all remaining items in current paste order for one-shot Tab/Enter sequential fill.
    /// Clears the queue unless `loop_mode` is enabled.
    pub fn take_all_in_order(&mut self) -> Vec<ClipboardItem> {
        let order = self.display_order_raw_indices();
        let out: Vec<ClipboardItem> = order
            .into_iter()
            .filter_map(|i| self.items.get(i).cloned())
            .collect();
        if !self.loop_mode {
            self.clear();
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(id: i64, text: &str, hash: &str) -> ClipboardItem {
        let mut it = ClipboardItem::default();
        it.id = id;
        it.item_type = "Text".to_string();
        it.content = text.to_string();
        it.sha256 = hash.to_string();
        it
    }

    #[test]
    fn clean_queue_item_text_trims_excel_cell_newline_only_for_single_line() {
        assert_eq!(clean_queue_item_text("北京分公司\r\n", true), "北京分公司");
        assert_eq!(clean_queue_item_text("\nAlice\r\n", true), "Alice");
        assert_eq!(clean_queue_item_text("line1\r\nline2\r\n", true), "line1\r\nline2\r\n");
        assert_eq!(clean_queue_item_text("北京分公司\r\n", false), "北京分公司\r\n");
    }

    #[test]
    fn sequential_queue_preserves_aba_duplicates_and_debounces_double_ctrl_c() {
        let mut q = PasteQueueState::new(false, false);
        assert!(q.push_sequential(mk(1, "北京", "h_bj"), 1000));
        // Accidental double-tap Ctrl+C within 600ms is debounced
        assert!(!q.push_sequential(mk(1, "北京", "h_bj"), 1300));
        assert!(q.push_sequential(mk(2, "张三", "h_zs"), 1500));
        // Legitimate A -> B -> A repeat is preserved!
        assert!(q.push_sequential(mk(1, "北京", "h_bj"), 2000));
        assert_eq!(q.len(), 3);
        assert_eq!(q.queue_positions_for_card_id(1), vec![1, 3]);
        assert_eq!(q.queue_positions_for_card_id(2), vec![2]);

        let r1 = q.take_next().unwrap();
        assert_eq!(r1.item.content, "北京");
        assert_eq!((r1.seq_num, r1.session_total, r1.remaining), (1, 3, 2));
        assert_eq!(r1.next_item.as_ref().unwrap().content, "张三");

        let r2 = q.take_next().unwrap();
        assert_eq!(r2.item.content, "张三");
        assert_eq!((r2.seq_num, r2.session_total, r2.remaining), (2, 3, 1));

        let r3 = q.take_next().unwrap();
        assert_eq!(r3.item.content, "北京");
        assert_eq!((r3.seq_num, r3.session_total, r3.remaining), (3, 3, 0));
        assert!(r3.next_item.is_none());
        assert!(q.is_empty());
    }

    #[test]
    fn queue_reverse_loop_skip_undo_and_reorder() {
        let mut q = PasteQueueState::new(false, false);
        q.push_back(mk(10, "One", "h1"));
        q.push_back(mk(20, "Two", "h2"));
        q.push_back(mk(30, "Three", "h3"));
        q.push_back(mk(40, "Oops", "h4"));
        assert_eq!(q.undo_last().unwrap().content, "Oops");
        assert_eq!(q.len(), 3);

        // Reverse LIFO: #1=Three, #2=Two, #3=One
        assert!(q.toggle_reverse());
        assert_eq!(q.peek_next().unwrap().content, "Three");
        assert_eq!(q.queue_positions_for_card_id(30), vec![1]);
        assert_eq!(q.queue_positions_for_card_id(10), vec![3]);

        // Reorder in reverse display order: move #1 (Three) down -> Two becomes #1
        assert!(q.move_display_slot(0, 1));
        assert_eq!(q.peek_next().unwrap().content, "Two");

        // Loop mode retains all items & wraps around cleanly
        assert!(q.toggle_loop_mode());
        let a = q.take_next().unwrap();
        assert_eq!((a.item.content.as_str(), a.seq_num, a.wrapped_loop), ("Two", 1, false));
        let (skipped, next_after_skip) = q.skip_next().unwrap();
        assert_eq!(skipped.content, "Three");
        assert_eq!(next_after_skip.unwrap().content, "One");
        let c = q.take_next().unwrap();
        assert_eq!((c.item.content.as_str(), c.seq_num, c.wrapped_loop), ("One", 3, true));
        assert_eq!(q.peek_next().unwrap().content, "Two");
        assert_eq!(q.len(), 3);
    }

    #[test]
    fn hud_preview_masks_sensitive_secrets() {
        let it = mk(1, "13812345678", "hp");
        let masked = format_queue_preview(&it, true, 32);
        assert!(masked.contains("••••"), "expected masked bullets, got {masked}");
        assert!(!masked.contains("13812345678"));
    }

    #[test]
    fn queue_step_back_prepend_remaining_and_jump_slot_work() {
        let mut q = PasteQueueState::new(false, false);
        q.push_back(mk(1, "A", "ha"));
        q.push_back(mk(2, "B", "hb"));
        q.push_back(mk(3, "C", "hc"));
        assert!(!q.can_step_back());

        // Pop A -> misfired -> step_back restores A right back to #1!
        let r1 = q.take_next().unwrap();
        assert_eq!(r1.item.content, "A");
        assert!(q.can_step_back());
        let restored = q.step_back().unwrap();
        assert_eq!(restored.content, "A");
        assert_eq!(q.peek_next().unwrap().content, "A");
        assert_eq!(q.len(), 3);

        // Jump-paste slot #2 ("C") directly out of order
        let jumped = q.take_display_slot(2).unwrap();
        assert_eq!(jumped.item.content, "C");
        assert_eq!(q.len(), 2);

        // Pop all remaining, then simulate focus-change abort returning unpasted items
        let taken = q.take_all_in_order();
        assert_eq!(taken.len(), 2);
        assert!(q.is_empty());
        q.prepend_remaining(taken);
        assert_eq!(q.len(), 2);
        assert_eq!(q.peek_next().unwrap().content, "A");

        // LIFO step_back + prepend_remaining preserve LIFO #1 order too!
        let mut ql = PasteQueueState::new(true, false);
        ql.push_back(mk(1, "First", "h1"));
        ql.push_back(mk(2, "Second", "h2"));
        let p = ql.take_next().unwrap();
        assert_eq!(p.item.content, "Second");
        assert_eq!(ql.step_back().unwrap().content, "Second");
        assert_eq!(ql.peek_next().unwrap().content, "Second");

        // Loop mode step_back wraps backwards cleanly
        let mut qloop = PasteQueueState::new(false, true);
        qloop.push_back(mk(1, "X", "hx"));
        qloop.push_back(mk(2, "Y", "hy"));
        let _ = qloop.take_next().unwrap(); // cursor -> 1 (Y)
        assert_eq!(qloop.peek_next().unwrap().content, "Y");
        assert_eq!(qloop.step_back().unwrap().content, "X");
        assert_eq!(qloop.peek_next().unwrap().content, "X");
    }

    #[test]
    fn loop_mode_jump_slot_and_remove_before_cursor_preserve_sequence() {
        // 1. Clicking slot #2 ("C") in loop mode advances cursor cleanly to "D" (slot #3)
        let mut q = PasteQueueState::new(false, true);
        q.push_back(mk(1, "A", "ha"));
        q.push_back(mk(2, "B", "hb"));
        q.push_back(mk(3, "C", "hc"));
        q.push_back(mk(4, "D", "hd"));
        let jumped = q.take_display_slot(2).unwrap();
        assert_eq!(jumped.item.content, "C");
        assert_eq!(jumped.next_item.as_ref().unwrap().content, "D");
        assert_eq!(q.peek_next().unwrap().content, "D");

        // 2. Removing an item BEFORE cursor ("A") must decrement cursor so "D" is NOT skipped!
        q.remove_by_card_id(1);
        assert_eq!(q.peek_next().unwrap().content, "D");

        // 3. Removing a display slot that sits behind cursor ("B") via remove_display_slot also preserves "D"
        let order = q.display_order_raw_indices();
        let b_disp = order
            .iter()
            .position(|&ri| q.items[ri].content == "B")
            .unwrap();
        let rem = q.remove_display_slot(b_disp).unwrap();
        assert_eq!(rem.content, "B");
        assert_eq!(q.peek_next().unwrap().content, "D");
    }
}
