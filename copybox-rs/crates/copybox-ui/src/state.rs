use std::collections::HashSet;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;

use copybox_core::database::DatabaseService;
use copybox_core::lan_sync::LanSyncServer;
use copybox_core::models::{ClipboardItem, CustomTagItem, DbStats};
use copybox_core::qrcode::QrMatrix;
use copybox_core::settings::SettingsManager;
use copybox_win::clipboard::ClipboardGuard;
use copybox_win::media::MediaInfo;
use windows::Win32::Foundation::HWND;

use crate::gfx::RectF;
use crate::text_input::TextFieldState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarView {
    Clipboard,
    Actions,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveOverlay {
    None,
    LanSync,
    AddTag,
    AddAction,
    CenteredSettings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusedField {
    None,
    Search,
    Scratchpad,
    Blacklist,
    AddTagName,
    AddTagIcon,
    AddTagTemplate,
    AddActionName,
    AddActionCmd,
    AddActionHotkey,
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

    // Scratchpad & Queue
    ToggleScratchpad,
    CopyScratchpad,
    ClearScratchpad,
    PasteNextQueue,
    ClearQueue,

    // Clipboard cards
    SelectCard(usize),
    CardToggleMask(i64),
    CardExtractOcr(i64),
    CardPinScreen(i64),
    CardOpenUrl(i64),
    CardCopy(i64),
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
    SetMainHotkey(&'static str, &'static str),
    SetLanguage(&'static str),
    SetDockEdge(&'static str),
    SetMonitorStrategy(&'static str),
    ToggleStartWithWindows,
    SetTheme(&'static str),
    BrowseWallpaper,
    SliderOpacity,
    SetBackdrop(&'static str),
    ToggleSoundEffects,
    ToggleFullscreenDnd,
    ToggleManualDnd,
    ToggleAutoMask,
    ToggleIgnorePwdManagers,
    ToggleDeduplicate,
    SetMaxHistory(i32),
    SetCloseAction(&'static str),
    SetDoubleClickAction(&'static str),
    ToggleHideOnDeactivate,
    ToggleFollowAppDir,
    BrowseStorageDir,
    StartBackfillOcr,
    ExportBackup,
    ImportBackup,
    ClearHistoryConfirm,
    ExitApp,

    // Overlays
    LanCopyUrl,
    LanHideOverlay,
    LanStopService,
    OverlayCancel,
    AddTagSave,
    AddActionToggleActivate,
    AddActionSave,

    // Footer
    TrimMemoryNow,
}

#[derive(Debug, Clone)]
pub struct HitZone {
    pub rect: RectF,
    pub action: UiAction,
    pub hand_cursor: bool,
    pub card_idx: Option<usize>,
}

pub struct AppState {
    pub settings_mgr: SettingsManager,
    pub db: Arc<DatabaseService>,
    pub clip_guard: Arc<ClipboardGuard>,

    pub cards: Vec<ClipboardItem>,
    pub custom_tags: Vec<CustomTagItem>,
    pub paste_queue: Vec<ClipboardItem>,
    pub revealed_masks: HashSet<i64>,
    pub stats: DbStats,

    pub active_category: String,
    pub selected_index: usize,
    pub hovered_card_idx: Option<usize>,
    pub hovered_zone_idx: Option<usize>,

    pub sidebar_view: SidebarView,
    pub overlay: ActiveOverlay,
    pub focused: FocusedField,
    pub is_pinned: bool,

    pub search_input: TextFieldState,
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

    // Scroll offsets
    pub list_scroll_y: f32,
    pub list_max_scroll: f32,
    pub settings_scroll_y: f32,
    pub settings_max_scroll: f32,
    pub pills_scroll_x: f32,

    // Active drag slider
    pub dragging_slider: Option<UiAction>,
    pub slider_track_rect: RectF,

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
            custom_tags: Vec::new(),
            paste_queue: Vec::new(),
            revealed_masks: HashSet::new(),
            stats: DbStats::default(),
            active_category: "all".to_string(),
            selected_index: 0,
            hovered_card_idx: None,
            hovered_zone_idx: None,
            sidebar_view: SidebarView::Clipboard,
            overlay: ActiveOverlay::None,
            focused: FocusedField::None,
            is_pinned: false,
            search_input: TextFieldState::new(""),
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
            list_scroll_y: 0.0,
            list_max_scroll: 0.0,
            settings_scroll_y: 0.0,
            settings_max_scroll: 0.0,
            pills_scroll_x: 0.0,
            dragging_slider: None,
            slider_track_rect: RectF::default(),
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

    pub fn refresh_cards(&mut self) {
        self.cards = self
            .db
            .get_recent_items(&self.search_input.text, &self.active_category, 150)
            .unwrap_or_default();
        if self.selected_index >= self.cards.len() {
            self.selected_index = 0;
        }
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

    pub fn active_text_field_mut(&mut self) -> Option<&mut TextFieldState> {
        match self.focused {
            FocusedField::Search => Some(&mut self.search_input),
            FocusedField::Scratchpad => Some(&mut self.scratchpad_input),
            FocusedField::Blacklist => Some(&mut self.blacklist_input),
            FocusedField::AddTagName => Some(&mut self.add_tag_name),
            FocusedField::AddTagIcon => Some(&mut self.add_tag_icon),
            FocusedField::AddTagTemplate => Some(&mut self.add_tag_template),
            FocusedField::AddActionName => Some(&mut self.add_action_name),
            FocusedField::AddActionCmd => Some(&mut self.add_action_cmd),
            FocusedField::AddActionHotkey => Some(&mut self.add_action_hotkey),
            FocusedField::None => None,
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
}
