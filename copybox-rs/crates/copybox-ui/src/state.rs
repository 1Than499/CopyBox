use std::collections::{HashMap, HashSet};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;

use copybox_core::card_meta::{
    analyze_card_meta, inspect_file_paths, inspect_local_image_text_path, tokenize_code_preview,
    CardSmartMeta, CodeToken, FileCardMeta,
};
use copybox_core::database::{DatabaseService, DeletedCardBackup, StorageUsageStats};
use copybox_core::hotkeys::HotkeyAction;
use copybox_core::lan_sync::LanSyncServer;
use copybox_core::models::{ClipboardItem, CustomTagItem, DbStats, FileOutputMode};
use copybox_core::qrcode::QrMatrix;
use copybox_core::queue::PasteQueueState;
use copybox_core::sensitive::{inspect_if_sensitive, SensitiveInspection};
use copybox_core::settings::SettingsManager;
use copybox_win::clipboard::ClipboardGuard;
use copybox_win::media::MediaInfo;
use windows::Win32::Foundation::HWND;

use crate::gfx::RectF;
use crate::multiline_input::MultilineTextField;
use crate::text_input::TextFieldState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarView {
    Clipboard,
    Actions,
    Settings,
    Hotkeys,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveOverlay {
    None,
    LanSync,
    AddTag,
    AddAction,
    EditCard,
    RenameCard,
    CenteredSettings,
    CenteredHotkeys,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusedField {
    None,
    Search,
    SettingsSearch,
    Scratchpad,
    Blacklist,
    AddTagName,
    AddTagIcon,
    AddTagTemplate,
    AddActionName,
    AddActionCmd,
    AddActionHotkey,
    EditCardSummary,
    EditCardBody,
    RenameCardInput,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollbarTarget {
    CardList,
    Settings,
    Hotkeys,
    EditCardBody,
}

#[derive(Debug, Clone, Copy)]
pub struct ScrollbarGeometry {
    pub target: ScrollbarTarget,
    pub track: RectF,
    pub hit_rect: RectF,
    pub thumb_rect: RectF,
    pub max_scroll: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum UiAction {
    // Top chrome & navigation
    SwitchTab(SidebarView),
    OpenSettings,
    CloseSettings,
    TogglePinWindow,
    ToggleLanOverlay,
    QuickToggleTheme,
    MinimizeWindow,
    CloseWindow,
    DragWindowHeader,

    // Search & Filters
    FocusField(FocusedField),
    ClearSearch,
    SelectCategory(String),
    DeleteCustomTag(String),
    OpenAddTagOverlay,

    // Scratchpad, Multi-select, External Batch & Queue
    ToggleCompactListMode,
    ToggleScratchpad,
    CopyScratchpad,
    ClearScratchpad,
    ToggleMultiSelectMode,
    ToggleCardMultiSelect(usize),
    MultiCopyMerged,
    MultiPasteMerged,
    MultiAddToQueue,
    MultiDeleteSelected,
    ClearMultiSelect,
    CycleMultiCopySeparator,
    ToggleExternalBatch,
    ExternalBatchToggleMode,
    ExternalBatchUndoLast,
    ExternalBatchCopyMerged,
    ExternalBatchQueue,
    ExternalBatchStop,
    ToggleQueueExpanded,
    PasteNextQueue,
    StepBackQueue,
    DismissStepBackBanner,
    SkipNextQueue,
    PasteAllQueue,
    UndoLastQueue,
    ToggleQueueOrder,
    ToggleQueueLoop,
    ToggleQueueBatchSep,
    QueueMoveSlot(usize, isize),
    QueueRemoveSlot(usize),
    QueueJumpPasteSlot(usize),
    QueueDrawerPage(isize),
    ClearQueue,

    // Clipboard cards
    SelectCard(usize),
    CardToggleMask(i64),
    CardExtractOcr(i64),
    CardPinScreen(i64),
    CardOpenUrl(i64),
    CardOpenFile(i64),
    CardRevealFile(i64),
    CardCopyFilePath(i64),
    SetCardFileMode(i64, FileOutputMode),
    CardCopy(i64),
    CardEdit(i64),
    CardRename(i64),
    CardTogglePin(i64),
    CardAssignTagMenu(i64),
    CardContextMenu(i64),
    CardDelete(i64),

    // Quick Actions Dashboard
    MediaPrev,
    MediaPlayPause,
    MediaNext,
    SysOpenWifi,
    SysOpenBluetooth,
    SysOpenSettings,
    SysOpenSnip,
    SysToggleWinTheme,
    SysToggleMicMute,
    SysClearClipboard,
    RunCustomAction(usize),
    DeleteCustomAction(usize),
    OpenAddActionOverlay,
    SliderBrightness,
    SliderVolume,
    ToggleVolumeMute,

    // Settings Controls
    SetWindowMode(&'static str),
    SetCursorPanelStyle(&'static str),
    ToggleCursorPanelStyle,
    SetCursorAnchor(&'static str),
    TogglePreferTextCaret,
    ToggleAutoFocusSearch,
    ClearSettingsSearch,
    ToggleWindowAnimations,
    ResetWindowSizes,
    SetMainHotkey(&'static str, &'static str),
    ToggleTakeoverWinV,
    OpenHotkeysView,
    CloseHotkeysView,
    StartRecordHotkey(HotkeyAction),
    ClearHotkey(HotkeyAction),
    ResetAllHotkeys,
    SetLanguage(&'static str),
    SetDockEdge(&'static str),
    SliderSidebarEdgeDelay,
    SetSidebarEdgeDelay(i32),
    SetMonitorStrategy(&'static str),
    SliderSidebarHeight,
    SetSidebarHeight(i32),
    SetSidebarVerticalAlign(&'static str),
    ToggleHoverPreview,
    ToggleShowActionsModule,
    ToggleStartWithWindows,
    SetTheme(&'static str),
    BrowseWallpaper,
    SliderOpacity,
    SliderFontSize,
    SetFontSizePercent(i32),
    SetBackdrop(&'static str),
    ToggleSoundEffects,
    ToggleFullscreenDnd,
    ToggleManualDnd,
    ToggleAutoMask,
    ToggleIgnorePwdManagers,
    ToggleDeduplicate,
    SetMaxHistory(i32),
    SetCloseAction(&'static str),
    ToggleShowTrayIcon,
    ToggleSingleClickPaste,
    SetDefaultFileOutputMode(&'static str),
    ToggleDetectTextFilePaths,
    SetExternalBatchMode(&'static str),
    SetQueueOrder(bool),
    SetQueueBatchSep(&'static str),
    SetQueueBatchSpeed(&'static str),
    SetQueueAutoAdvance(&'static str),
    ToggleQueuePlainText,
    ToggleQueueTrimNewline,
    ToggleQueueHud,
    ToggleQueueHudPersistent,
    ToggleQueuePersistLoop,
    SetDoubleClickAction(&'static str),
    ToggleHideOnDeactivate,
    ToggleFollowAppDir,
    BrowseStorageDir,
    StartBackfillOcr,
    ExportBackup,
    ImportBackup,
    CleanOldImages,
    ClearHistoryConfirm,
    RestartAsAdmin,
    OpenGithubReleases,
    OpenGithubRepo,
    ExitApp,

    // Undo Toast
    UndoLastDelete,

    // Overlays
    LanCopyUrl,
    LanHideOverlay,
    LanStopService,
    OverlayCancel,
    AddTagSave,
    AddActionToggleActivate,
    AddActionSave,
    EditCardFormatJson,
    EditCardStripBlanks,
    EditCardTrimLines,
    EditCardRestore,
    EditCardSave,
    EditCardSaveAsNew,
    EditCardSaveAndPaste,
    RenameCardSave,
    RenameCardClear,

    // Footer & Scrollbars
    TrimMemoryNow,
    Scrollbar(ScrollbarTarget),
}

#[derive(Debug, Clone)]
pub struct HitZone {
    pub rect: RectF,
    pub action: UiAction,
    pub hand_cursor: bool,
    pub card_idx: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct CardReorderDrag {
    pub item_id: i64,
    pub is_pinned: bool,
    pub orig_cards: Vec<ClipboardItem>,
    pub orig_index: usize,
    pub current_index: usize,
    pub cursor_dip: (f32, f32),
    pub grab_offset_dip: (f32, f32),
    pub card_size_dip: (f32, f32),
    pub suppress_swap_with_id: Option<i64>,
    pub last_swap_cursor_dip: (f32, f32),
    pub last_swap_move_dir: (f32, f32),
    pub blocked_cross_pin: bool,
}

#[derive(Debug, Clone)]
pub struct CachedCardVisual {
    pub fingerprint: u64,
    pub auto_mask: bool,
    pub meta: CardSmartMeta,
    pub sensitive: Option<SensitiveInspection>,
    pub code_tokens: Option<Vec<CodeToken>>,
    pub preview_snippet: String,
    pub color_label: String,
    pub custom_title: Option<String>,
}

/// Fast O(1) fingerprint of a card's visual content (never scans huge strings end-to-end).
pub fn card_content_fingerprint(item: &ClipboardItem) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    let mut mix = |bytes: &[u8]| {
        for &b in bytes {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
    };
    mix(item.item_type.as_bytes());
    mix(&(item.content.len() as u64).to_le_bytes());
    mix(item.summary.as_bytes());
    mix(item.sha256.as_bytes());
    let cb = item.content.as_bytes();
    let head = cb.len().min(64);
    mix(&cb[..head]);
    if cb.len() > 64 {
        mix(&cb[cb.len() - 64..]);
    }
    h
}

pub struct AppState {
    pub settings_mgr: SettingsManager,
    pub db: Arc<DatabaseService>,
    pub clip_guard: Arc<ClipboardGuard>,

    pub cards: Vec<ClipboardItem>,
    pub cards_version: u64,
    pub file_meta_cache: HashMap<i64, FileCardMeta>,
    pub file_meta_checked: HashMap<i64, u64>,
    pub card_visual_cache: HashMap<i64, Arc<CachedCardVisual>>,
    pub sidebar_layout_ver: u64,
    pub sidebar_layout_fs_bits: u32,
    pub sidebar_layout_compact: bool,
    pub sidebar_card_heights: Vec<f32>,
    pub sidebar_card_offsets: Vec<f32>,
    pub sidebar_total_h: f32,
    pub file_card_modes: HashMap<i64, FileOutputMode>,
    pub custom_tags: Vec<CustomTagItem>,
    pub paste_queue: PasteQueueState,
    pub queue_expanded: bool,
    pub queue_drawer_offset: usize,
    pub revealed_masks: HashSet<i64>,
    pub stats: DbStats,
    pub storage_usage: StorageUsageStats,
    pub system_is_light_theme: bool,
    pub undo_delete: Option<(Vec<DeletedCardBackup>, Instant)>,

    pub active_category: String,
    pub selected_index: usize,
    pub hovered_card_idx: Option<usize>,
    pub hovered_card_rect: Option<RectF>,
    pub hovered_zone_idx: Option<usize>,

    // In-app multi-select & External batch copy
    pub multi_select_mode: bool,
    pub selected_card_ids: Vec<i64>,
    pub multi_select_anchor: Option<usize>,
    pub external_batch_active: bool,
    pub external_batch_items: Vec<ClipboardItem>,

    pub sidebar_view: SidebarView,
    pub overlay: ActiveOverlay,
    pub focused: FocusedField,
    pub is_pinned: bool,

    pub search_input: TextFieldState,
    pub settings_search_input: TextFieldState,
    pub scratchpad_input: TextFieldState,
    pub scratchpad_expanded: bool,
    pub blacklist_input: TextFieldState,

    // Add Tag modal fields
    pub add_tag_name: TextFieldState,
    pub add_tag_icon: TextFieldState,
    pub add_tag_template: TextFieldState,

    // Add Action modal fields
    pub add_action_name: TextFieldState,
    pub add_action_cmd: TextFieldState,
    pub add_action_hotkey: TextFieldState,
    pub add_action_activate: bool,

    // Inline Text Card Editor fields (v4.9.0)
    pub edit_card_id: Option<i64>,
    pub edit_card_is_code: bool,
    pub edit_orig_content: String,
    pub edit_orig_summary: String,
    pub edit_summary_input: TextFieldState,
    pub edit_body_input: MultilineTextField,

    // Universal Card Rename / Custom Note modal fields (v4.9.5)
    pub rename_card_id: Option<i64>,
    pub rename_card_input: TextFieldState,

    // Scroll offsets
    pub list_scroll_y: f32,
    pub list_max_scroll: f32,
    pub settings_scroll_y: f32,
    pub settings_max_scroll: f32,
    pub hotkeys_scroll_y: f32,
    pub hotkeys_max_scroll: f32,
    pub pills_scroll_x: f32,
    pub pills_max_scroll: f32,
    pub pills_rect: RectF,
    pub tags_scroll_x: f32,
    pub tags_max_scroll: f32,
    pub tags_rect: RectF,

    // Interactive shortcut recorder
    pub recording_hotkey: Option<HotkeyAction>,

    // Active drag slider & interactive scrollbars
    pub dragging_slider: Option<UiAction>,
    pub slider_track_rect: RectF,
    pub active_scrollbars: Vec<ScrollbarGeometry>,
    pub dragging_scrollbar: Option<ScrollbarTarget>,
    pub has_right_resize_edge: bool,

    // System hardware & live telemetry
    pub brightness: i32,
    pub volume: i32,
    pub vol_muted: bool,
    pub media: MediaInfo,
    pub memory_text: String,
    pub toast: Option<(String, Instant)>,

    // LAN Quick Drop
    pub lan_server: Option<LanSyncServer>,
    pub lan_qr: Option<QrMatrix>,
    pub lan_status: String,

    // OCR backfill
    pub ocr_backfill_progress: Option<(usize, usize)>,
    pub ocr_backfill_cancel: Arc<AtomicBool>,

    // Window focus & interaction state
    pub target_hwnd: HWND,
    pub drag_drop_hover: bool,
    pub card_reorder: Option<CardReorderDrag>,
    pub card_rects: Vec<(usize, RectF)>,
    pub list_viewport: RectF,
    pub is_elevated: bool,
    pub wide_cols: usize,
    pub resize_badge: Option<(i32, i32, Option<usize>, Instant)>,
    pub caret_anchor_dip: (f32, f32),
    pub hit_zones: Vec<HitZone>,
    pub hit_clip_stack: Vec<RectF>,
}

impl AppState {
    pub fn new(
        settings_mgr: SettingsManager,
        db: Arc<DatabaseService>,
        clip_guard: Arc<ClipboardGuard>,
    ) -> Self {
        let scratch = settings_mgr.settings.scratchpad_content.clone();
        let scratch_expanded = !scratch.is_empty();
        let blacklist = settings_mgr.settings.custom_privacy_blacklist.clone();
        let q_rev = settings_mgr.settings.queue_paste_reverse;
        let q_loop = settings_mgr.settings.queue_loop_mode;

        let mut st = Self {
            settings_mgr,
            db,
            clip_guard,
            cards: Vec::new(),
            cards_version: 1,
            file_meta_cache: HashMap::new(),
            file_meta_checked: HashMap::new(),
            card_visual_cache: HashMap::new(),
            sidebar_layout_ver: 0,
            sidebar_layout_fs_bits: 0,
            sidebar_layout_compact: false,
            sidebar_card_heights: Vec::new(),
            sidebar_card_offsets: Vec::new(),
            sidebar_total_h: 10.0,
            file_card_modes: HashMap::new(),
            custom_tags: Vec::new(),
            paste_queue: PasteQueueState::new(q_rev, q_loop),
            queue_expanded: false,
            queue_drawer_offset: 0,
            revealed_masks: HashSet::new(),
            stats: DbStats::default(),
            storage_usage: StorageUsageStats::default(),
            system_is_light_theme: copybox_win::sys_ctrl::is_windows_apps_light_theme(),
            undo_delete: None,
            active_category: "all".to_string(),
            selected_index: 0,
            hovered_card_idx: None,
            hovered_card_rect: None,
            hovered_zone_idx: None,
            multi_select_mode: false,
            selected_card_ids: Vec::new(),
            multi_select_anchor: None,
            external_batch_active: false,
            external_batch_items: Vec::new(),
            sidebar_view: SidebarView::Clipboard,
            overlay: ActiveOverlay::None,
            focused: FocusedField::None,
            is_pinned: false,
            search_input: TextFieldState::new(""),
            settings_search_input: TextFieldState::new(""),
            scratchpad_input: TextFieldState::new(scratch),
            scratchpad_expanded: scratch_expanded,
            blacklist_input: TextFieldState::new(blacklist),
            add_tag_name: TextFieldState::new(""),
            add_tag_icon: TextFieldState::new("#"),
            add_tag_template: TextFieldState::new(""),
            add_action_name: TextFieldState::new(""),
            add_action_cmd: TextFieldState::new(""),
            add_action_hotkey: TextFieldState::new(""),
            add_action_activate: true,
            edit_card_id: None,
            edit_card_is_code: false,
            edit_orig_content: String::new(),
            edit_orig_summary: String::new(),
            edit_summary_input: TextFieldState::new(""),
            edit_body_input: MultilineTextField::new(""),
            rename_card_id: None,
            rename_card_input: TextFieldState::new(""),
            list_scroll_y: 0.0,
            list_max_scroll: 0.0,
            settings_scroll_y: 0.0,
            settings_max_scroll: 0.0,
            hotkeys_scroll_y: 0.0,
            hotkeys_max_scroll: 0.0,
            pills_scroll_x: 0.0,
            pills_max_scroll: 0.0,
            pills_rect: RectF::default(),
            tags_scroll_x: 0.0,
            tags_max_scroll: 0.0,
            tags_rect: RectF::default(),
            recording_hotkey: None,
            dragging_slider: None,
            slider_track_rect: RectF::default(),
            active_scrollbars: Vec::with_capacity(4),
            dragging_scrollbar: None,
            has_right_resize_edge: true,
            brightness: 100,
            volume: 50,
            vol_muted: false,
            media: MediaInfo::default(),
            memory_text: copybox_win::memory::get_formatted_memory_usage(),
            toast: None,
            lan_server: None,
            lan_qr: None,
            lan_status: String::new(),
            ocr_backfill_progress: None,
            ocr_backfill_cancel: Arc::new(AtomicBool::new(false)),
            target_hwnd: HWND::default(),
            drag_drop_hover: false,
            card_reorder: None,
            card_rects: Vec::with_capacity(32),
            list_viewport: RectF::default(),
            is_elevated: copybox_win::sys_ctrl::is_current_process_elevated(),
            wide_cols: 2,
            resize_badge: None,
            caret_anchor_dip: (24.0, 110.0),
            hit_zones: Vec::with_capacity(128),
            hit_clip_stack: Vec::with_capacity(4),
        };
        st.reload_all();
        st
    }

    pub fn lang(&self) -> &str {
        &self.settings_mgr.settings.language
    }

    /// Returns the effective output mode (`File` / `Path` / `Both`) for a File card:
    /// per-card override takes precedence, falling back to `settings.default_file_output_mode`.
    pub fn effective_file_mode(&self, item_id: i64) -> FileOutputMode {
        self.file_card_modes
            .get(&item_id)
            .copied()
            .unwrap_or_else(|| self.settings_mgr.settings.effective_default_file_output_mode())
    }

    pub fn reload_all(&mut self) {
        self.custom_tags = self.db.get_custom_tags().unwrap_or_default();
        self.refresh_cards();
        self.stats = self.db.get_stats();
    }

    pub fn refresh_storage_usage(&mut self) {
        self.storage_usage = self.db.get_storage_usage();
    }

    pub fn set_undo_delete(&mut self, backups: Vec<DeletedCardBackup>) {
        if backups.is_empty() {
            return;
        }
        self.undo_delete = Some((backups, Instant::now()));
    }

    /// Returns remaining deleted item count while the 5-second undo window is open;
    /// automatically drops the snapshot once 5.0 seconds have elapsed so zero RAM lingers.
    pub fn active_undo_delete_count(&mut self) -> Option<usize> {
        if let Some((_, t0)) = &self.undo_delete {
            if t0.elapsed().as_secs_f32() > 5.0 {
                self.undo_delete = None;
            }
        }
        self.undo_delete.as_ref().map(|(b, _)| b.len())
    }

    pub fn take_undo_delete(&mut self) -> Option<Vec<DeletedCardBackup>> {
        let _ = self.active_undo_delete_count()?;
        self.undo_delete.take().map(|(b, _)| b)
    }

    /// Computes how many rows to fetch from SQLite so selecting 200 / 500 / 1000 / Unlimited
    /// in Settings is genuinely respected by the virtualized card list (never capped at 150!).
    pub fn effective_list_limit(&self) -> usize {
        let max_h = self.settings_mgr.settings.max_history_count;
        if max_h <= 0 {
            2000
        } else {
            // Add buffer (+100) so pinned/tagged protected items never push regular items out of view
            (max_h as usize).saturating_add(100).clamp(200, 5000)
        }
    }

    pub fn bump_cards_version(&mut self) {
        self.cards_version = self.cards_version.wrapping_add(1).max(1);
    }

    /// Lazily inspects and caches file/local-image metadata for a single card index.
    /// Already-checked cards with matching content fingerprint return in O(1) with ZERO disk syscalls!
    pub fn ensure_file_meta_for_card(&mut self, idx: usize) {
        let Some(card) = self.cards.get(idx) else {
            return;
        };
        if card.is_image() {
            return;
        }
        let id = card.id;
        let fp = card_content_fingerprint(card);
        if self.file_meta_checked.get(&id) == Some(&fp) {
            return;
        }
        let is_file = card.is_file();
        let next_meta = if is_file {
            inspect_file_paths(&card.content, 8)
        } else {
            inspect_local_image_text_path(&card.content)
        };
        self.file_meta_checked.insert(id, fp);
        let prev_had_img = self
            .file_meta_cache
            .get(&id)
            .is_some_and(|m| m.is_single_local_image() || (m.total_count > 1 && m.first_image_entry().is_some()));
        let next_has_img = next_meta
            .as_ref()
            .is_some_and(|m| m.is_single_local_image() || (m.total_count > 1 && m.first_image_entry().is_some()));
        if let Some(meta) = next_meta {
            self.file_meta_cache.insert(id, meta);
        } else {
            self.file_meta_cache.remove(&id);
        }
        if prev_had_img != next_has_img {
            self.bump_cards_version();
        }
    }

    /// Returns a cheaply-cloned `Arc<CachedCardVisual>` for card `idx` (computing smart meta,
    /// sensitive regex masking, code syntax tokens, custom title & preview snippet ONLY ONCE per card!).
    pub fn get_or_build_card_visual(&mut self, idx: usize) -> Option<Arc<CachedCardVisual>> {
        let item = self.cards.get(idx)?;
        let id = item.id;
        let fp = card_content_fingerprint(item);
        let auto_mask = self.settings_mgr.settings.auto_mask_sensitive_data;
        if let Some(hit) = self.card_visual_cache.get(&id) {
            if hit.fingerprint == fp && hit.auto_mask == auto_mask {
                return Some(Arc::clone(hit));
            }
        }

        let is_img = item.is_image();
        let is_file = item.is_file();
        let is_code = item.is_code();
        // Skip expensive serde_json::from_str when item is already typed as Code!
        let meta = if is_img || is_file || item.content.trim().is_empty() {
            CardSmartMeta {
                color_swatch: None,
                extracted_url: None,
                is_json: false,
            }
        } else if is_code {
            CardSmartMeta {
                color_swatch: copybox_core::card_meta::parse_color_swatch(&item.content),
                extracted_url: copybox_core::card_meta::extract_single_line_url(&item.content),
                is_json: false,
            }
        } else {
            analyze_card_meta(&item.content, false, false)
        };
        let sensitive = if !is_img && !is_file && auto_mask {
            // Cap regex scan window at 8 KB on a safe UTF-8 boundary so mega-pastes never hitch UI
            let slice = if item.content.len() > 8_192 {
                let mut end = 8_192;
                while end > 0 && !item.content.is_char_boundary(end) {
                    end -= 1;
                }
                &item.content[..end]
            } else {
                item.content.as_str()
            };
            inspect_if_sensitive(slice).map(|mut ins| {
                if ins.masked_text.chars().nth(320).is_some() {
                    let mut trunc: String = ins.masked_text.chars().take(320).collect();
                    trunc.push_str("...");
                    ins.masked_text = trunc;
                }
                ins
            })
        } else {
            None
        };
        let code_tokens = if !is_img && !is_file && (is_code || meta.is_json) {
            Some(tokenize_code_preview(&item.content))
        } else {
            None
        };
        let preview_src = if is_file {
            if !item.summary.is_empty() {
                item.summary.as_str()
            } else {
                item.content.as_str()
            }
        } else {
            item.content.as_str()
        };
        let preview_snippet = if is_img {
            String::new()
        } else if preview_src.chars().nth(260).is_some() {
            let mut s: String = preview_src.chars().take(260).collect();
            s.push_str("...");
            s
        } else {
            preview_src.to_string()
        };
        let color_label = if meta.color_swatch.is_some() {
            item.content.trim().to_string()
        } else {
            String::new()
        };
        let custom_title = crate::widgets::custom_card_title(item).map(str::to_string);

        if self.card_visual_cache.len() > 2048 {
            let live_ids: HashSet<i64> = self.cards.iter().map(|c| c.id).collect();
            self.card_visual_cache.retain(|k, _| live_ids.contains(k));
        }

        let built = Arc::new(CachedCardVisual {
            fingerprint: fp,
            auto_mask,
            meta,
            sensitive,
            code_tokens,
            preview_snippet,
            color_label,
            custom_title,
        });
        self.card_visual_cache.insert(id, Arc::clone(&built));
        Some(built)
    }

    pub fn refresh_cards(&mut self) {
        let limit = self.effective_list_limit();
        self.cards = self
            .db
            .get_recent_items(&self.search_input.text, &self.active_category, limit)
            .unwrap_or_default();
        self.bump_cards_version();

        // Keep persistent caches across reloads (NEVER clear file_meta_cache & re-stat 1,000 files!).
        // Prune stale IDs only when caches grow large.
        if self.file_meta_checked.len() > 4096 || self.card_visual_cache.len() > 2048 {
            let live_ids: HashSet<i64> = self.cards.iter().map(|c| c.id).collect();
            self.file_meta_checked.retain(|k, _| live_ids.contains(k));
            self.file_meta_cache.retain(|k, _| live_ids.contains(k));
            self.card_visual_cache.retain(|k, _| live_ids.contains(k));
        }

        // Eagerly warm ONLY the first 36 cards (already-cached entries do 0 disk syscalls);
        // deeper items (#37..#1000+) are inspected lazily on-demand when scrolled into view!
        let eager_count = self.cards.len().min(36);
        for i in 0..eager_count {
            self.ensure_file_meta_for_card(i);
        }
        if self.selected_index >= self.cards.len() {
            self.selected_index = 0;
        }
    }

    /// 1-based selection order if card `id` is currently multi-selected.
    pub fn multi_select_position(&self, id: i64) -> Option<usize> {
        self.selected_card_ids
            .iter()
            .position(|&x| x == id)
            .map(|p| p + 1)
    }

    pub fn toggle_multi_select_card(&mut self, idx: usize) {
        let Some(id) = self.cards.get(idx).map(|c| c.id) else {
            return;
        };
        if let Some(pos) = self.selected_card_ids.iter().position(|&x| x == id) {
            self.selected_card_ids.remove(pos);
        } else {
            self.selected_card_ids.push(id);
        }
        self.multi_select_anchor = Some(idx);
        self.selected_index = idx;
    }

    pub fn range_multi_select_cards(&mut self, idx: usize) {
        if idx >= self.cards.len() {
            return;
        }
        let anchor = self
            .multi_select_anchor
            .unwrap_or(self.selected_index)
            .min(self.cards.len().saturating_sub(1));
        let (lo, hi) = if anchor <= idx {
            (anchor, idx)
        } else {
            (idx, anchor)
        };
        for i in lo..=hi {
            let id = self.cards[i].id;
            if !self.selected_card_ids.contains(&id) {
                self.selected_card_ids.push(id);
            }
        }
        self.selected_index = idx;
    }

    pub fn select_all_visible_cards(&mut self) {
        self.multi_select_mode = true;
        for c in &self.cards {
            if !self.selected_card_ids.contains(&c.id) {
                self.selected_card_ids.push(c.id);
            }
        }
    }

    pub fn clear_multi_select(&mut self) {
        self.selected_card_ids.clear();
        self.multi_select_anchor = None;
        self.multi_select_mode = false;
    }

    /// Resolves currently multi-selected items in exact user selection order.
    pub fn selected_multi_items(&self) -> Vec<ClipboardItem> {
        let mut out = Vec::with_capacity(self.selected_card_ids.len());
        for &id in &self.selected_card_ids {
            if let Some(item) = self.cards.iter().find(|c| c.id == id) {
                out.push(item.clone());
            } else if let Ok(Some(item)) = self.db.get_item_by_id(id) {
                out.push(item);
            }
        }
        out
    }

    pub fn set_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    pub fn active_toast(&mut self) -> Option<&str> {
        if let Some((_, t0)) = &self.toast {
            if t0.elapsed().as_secs_f32() > 2.2 {
                self.toast = None;
            }
        }
        self.toast.as_ref().map(|(s, _)| s.as_str())
    }

    pub fn set_resize_badge(&mut self, dip_w: i32, dip_h: i32, cols: Option<usize>) {
        self.resize_badge = Some((dip_w, dip_h, cols, Instant::now()));
    }

    pub fn active_resize_badge(&mut self) -> Option<(i32, i32, Option<usize>)> {
        if let Some((w, h, cols, t0)) = self.resize_badge {
            if t0.elapsed().as_millis() > 900 {
                self.resize_badge = None;
                return None;
            }
            return Some((w, h, cols));
        }
        None
    }

    pub fn active_text_field_mut(&mut self) -> Option<&mut TextFieldState> {
        match self.focused {
            FocusedField::Search => Some(&mut self.search_input),
            FocusedField::SettingsSearch => Some(&mut self.settings_search_input),
            FocusedField::Scratchpad => Some(&mut self.scratchpad_input),
            FocusedField::Blacklist => Some(&mut self.blacklist_input),
            FocusedField::AddTagName => Some(&mut self.add_tag_name),
            FocusedField::AddTagIcon => Some(&mut self.add_tag_icon),
            FocusedField::AddTagTemplate => Some(&mut self.add_tag_template),
            FocusedField::AddActionName => Some(&mut self.add_action_name),
            FocusedField::AddActionCmd => Some(&mut self.add_action_cmd),
            FocusedField::AddActionHotkey => Some(&mut self.add_action_hotkey),
            FocusedField::EditCardSummary => Some(&mut self.edit_summary_input),
            FocusedField::RenameCardInput => Some(&mut self.rename_card_input),
            FocusedField::EditCardBody | FocusedField::None => None,
        }
    }

    pub fn push_hit_clip(&mut self, rect: RectF) {
        self.hit_clip_stack.push(rect);
    }

    pub fn pop_hit_clip(&mut self) {
        self.hit_clip_stack.pop();
    }

    fn clip_rect_active(&self, rect: RectF) -> Option<RectF> {
        let mut r = rect;
        for c in &self.hit_clip_stack {
            let x1 = r.x.max(c.x);
            let y1 = r.y.max(c.y);
            let x2 = (r.x + r.w).min(c.x + c.w);
            let y2 = (r.y + r.h).min(c.y + c.h);
            if x2 <= x1 || y2 <= y1 {
                return None;
            }
            r = RectF::new(x1, y1, x2 - x1, y2 - y1);
        }
        Some(r)
    }

    pub fn push_hit(&mut self, rect: RectF, action: UiAction, hand_cursor: bool) {
        let Some(clipped) = self.clip_rect_active(rect) else {
            return;
        };
        self.hit_zones.push(HitZone {
            rect: clipped,
            action,
            hand_cursor,
            card_idx: None,
        });
    }

    pub fn push_card_hit(&mut self, rect: RectF, idx: usize) {
        let Some(clipped) = self.clip_rect_active(rect) else {
            return;
        };
        self.hit_zones.push(HitZone {
            rect: clipped,
            action: UiAction::SelectCard(idx),
            hand_cursor: true,
            card_idx: Some(idx),
        });
    }

    pub fn hit_test(&self, px: f32, py: f32) -> Option<(usize, &HitZone)> {
        // Reverse order: top-most drawn controls (hover action buttons / overlays) win!
        for (i, z) in self.hit_zones.iter().enumerate().rev() {
            if z.rect.contains(px, py) {
                return Some((i, z));
            }
        }
        None
    }

    pub fn hit_test_scrollbar(&self, px: f32, py: f32) -> Option<ScrollbarGeometry> {
        for sb in self.active_scrollbars.iter().rev() {
            if sb.hit_rect.contains(px, py) {
                return Some(*sb);
            }
        }
        None
    }

    pub fn scrollbar_by_target(&self, target: ScrollbarTarget) -> Option<ScrollbarGeometry> {
        self.active_scrollbars
            .iter()
            .rev()
            .find(|sb| sb.target == target)
            .copied()
    }

    pub fn get_scroll_y(&self, target: ScrollbarTarget) -> f32 {
        match target {
            ScrollbarTarget::CardList => self.list_scroll_y,
            ScrollbarTarget::Settings => self.settings_scroll_y,
            ScrollbarTarget::Hotkeys => self.hotkeys_scroll_y,
            ScrollbarTarget::EditCardBody => self.edit_body_input.scroll_y,
        }
    }

    pub fn set_scroll_y(&mut self, target: ScrollbarTarget, val: f32) {
        match target {
            ScrollbarTarget::CardList => {
                self.list_scroll_y = val.clamp(0.0, self.list_max_scroll);
            }
            ScrollbarTarget::Settings => {
                self.settings_scroll_y = val.clamp(0.0, self.settings_max_scroll);
            }
            ScrollbarTarget::Hotkeys => {
                self.hotkeys_scroll_y = val.clamp(0.0, self.hotkeys_max_scroll);
            }
            ScrollbarTarget::EditCardBody => {
                self.edit_body_input.scroll_y = val.clamp(0.0, self.edit_body_input.max_scroll_y);
            }
        }
    }
}
