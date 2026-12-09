use std::collections::{HashMap, HashSet};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;

use copybox_core::card_meta::{inspect_file_paths, inspect_local_image_text_path, FileCardMeta};
use copybox_core::database::DatabaseService;
use copybox_core::hotkeys::HotkeyAction;
use copybox_core::lan_sync::LanSyncServer;
use copybox_core::models::{ClipboardItem, CustomTagItem, DbStats};
use copybox_core::qrcode::QrMatrix;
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
    ExternalBatchCopyMerged,
    ExternalBatchQueue,
    ExternalBatchStop,
    PasteNextQueue,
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
    CardCopy(i64),
    CardEdit(i64),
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
    ToggleSingleClickPaste,
    SetDoubleClickAction(&'static str),
    ToggleHideOnDeactivate,
    ToggleFollowAppDir,
    BrowseStorageDir,
    StartBackfillOcr,
    ExportBackup,
    ImportBackup,
    ClearHistoryConfirm,
    RestartAsAdmin,
    ExitApp,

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

pub struct AppState {
    pub settings_mgr: SettingsManager,
    pub db: Arc<DatabaseService>,
    pub clip_guard: Arc<ClipboardGuard>,

    pub cards: Vec<ClipboardItem>,
    pub file_meta_cache: HashMap<i64, FileCardMeta>,
    pub custom_tags: Vec<CustomTagItem>,
    pub paste_queue: Vec<ClipboardItem>,
    pub revealed_masks: HashSet<i64>,
    pub stats: DbStats,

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

        let mut st = Self {
            settings_mgr,
            db,
            clip_guard,
            cards: Vec::new(),
            file_meta_cache: HashMap::new(),
            custom_tags: Vec::new(),
            paste_queue: Vec::new(),
            revealed_masks: HashSet::new(),
            stats: DbStats::default(),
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

    pub fn reload_all(&mut self) {
        self.custom_tags = self.db.get_custom_tags().unwrap_or_default();
        self.refresh_cards();
        self.stats = self.db.get_stats();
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

    pub fn refresh_cards(&mut self) {
        let limit = self.effective_list_limit();
        self.cards = self
            .db
            .get_recent_items(&self.search_input.text, &self.active_category, limit)
            .unwrap_or_default();
        self.file_meta_cache.clear();
        for card in &self.cards {
            if card.is_file() {
                if let Some(meta) = inspect_file_paths(&card.content, 8) {
                    self.file_meta_cache.insert(card.id, meta);
                }
            } else if !card.is_image() {
                if let Some(meta) = inspect_local_image_text_path(&card.content) {
                    self.file_meta_cache.insert(card.id, meta);
                }
            }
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
