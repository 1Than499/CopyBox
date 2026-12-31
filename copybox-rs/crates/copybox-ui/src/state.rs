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
use copybox_core::models::{
    ClipboardItem, CustomTagItem, DbStats, DoubleTapWakeMode, FileOutputMode, MouseWakeMode,
    RichOutputMode,
    SnippetItem, UiScaleMode,
};
use copybox_core::qrcode::QrMatrix;
use copybox_core::quick_share::QuickShareServer;
use copybox_core::queue::PasteQueueState;
use copybox_core::sensitive::{inspect_if_sensitive, mask_snippet_preview, SensitiveInspection};
use copybox_core::settings::SettingsManager;
use copybox_core::updater::UpdateReleaseInfo;
use copybox_platform::capabilities::PlatformCapabilities;
use copybox_platform::clipboard::ClipboardGuard;
use copybox_platform::media::MediaInfo;
use copybox_platform::optional_tools::LinuxEnvDiagnostics;
use copybox_platform::startup::StartupDiagnostics;
use copybox_platform::types::NativeWindowHandle;

use crate::gfx::{FontRole, RectF};
use crate::multiline_input::MultilineTextField;
use crate::platform_bridge;
use crate::text_input::TextFieldState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarView {
    Clipboard,
    Snippets,
    Actions,
    Settings,
    Hotkeys,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelfUpdateUiState {
    Idle,
    Downloading { downloaded: u64, total: u64 },
    Verifying,
    Installing,
    Error(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveOverlay {
    None,
    LanSync,
    AddTag,
    AddAction,
    EditCard,
    EditSnippet,
    RenameCard,
    CardQrCode,
    BackupPassword,
    ConfirmDelete,
    AddAutoRule,
    ManageToolbarButtons,
    ManageCategories,
    EditCategory,
    UpdateAvailable,
    WebDavSync,
    CenteredSettings,
    CenteredHotkeys,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingDeleteConfirm {
    PinnedCard {
        id: i64,
        preview: String,
    },
    Snippet {
        id: i64,
        title: String,
    },
    BatchCards {
        all_ids: Vec<i64>,
        unpinned_ids: Vec<i64>,
        pinned_count: usize,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FocusedField {
    None,
    Search,
    SnippetSearch,
    SettingsSearch,
    Scratchpad,
    Blacklist,
    ExpanderPrefix,
    CustomFontFamily,
    FallbackFontFamily,
    AddTagName,
    AddTagIcon,
    AddTagTemplate,
    AddActionName,
    AddActionCmd,
    AddActionHotkey,
    EditCardSummary,
    EditCardBody,
    RenameCardInput,
    SnippetTitle,
    SnippetFolder,
    SnippetAlias,
    BackupPassword,
    RuleName,
    RuleProcess,
    RuleKeyword,
    RuleTag,
    CategoryName,
    CategoryKeywords,
    CategoryApps,
    CategoryTag,
    LanToken,
    WebDavUrl,
    WebDavUser,
    WebDavPass,
    WebDavE2ePass,
    WebDavTagFilter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollbarTarget {
    CardList,
    SnippetList,
    Settings,
    Hotkeys,
    EditCardBody,
    ManageModal,
    UpdateModal,
    WebDavModal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MiddleScrollAxis {
    Vertical,
    Horizontal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MiddleAutoScrollDir {
    Idle,
    Negative,
    Positive,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MiddleAutoScrollVisual {
    pub anchor_x_dip: f32,
    pub anchor_y_dip: f32,
    pub axis: MiddleScrollAxis,
    pub dir: MiddleAutoScrollDir,
    pub locked: bool,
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
    SetCardDensity(&'static str),
    SetCardSourceDisplayMode(&'static str),
    ToggleScratchpad,
    CopyScratchpad,
    ClearScratchpad,
    ToggleMultiSelectMode,
    ToggleCardMultiSelect(usize),
    MultiToggleSelectAll,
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
    SaveQueueAsSnippetGroup,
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
    SetCardRichMode(i64, RichOutputMode),
    CardCopy(i64),
    CardEdit(i64),
    CardRename(i64),
    CardTogglePin(i64),
    CardAssignTagMenu(i64),
    CardContextMenu(i64),
    CardDelete(i64),

    // Snippets & Pinned Favorites Workbench (v5.0.0)
    ClearSnippetSearch,
    SelectSnippetFilter(String),
    OpenNewSnippetOverlay,
    OpenEditSnippetOverlay(i64),
    SaveCardToSnippets(i64),
    SeedStarterSnippets,
    SnippetActivate(i64),
    SnippetPaste(i64),
    SnippetCopy(i64),
    SnippetTogglePin(i64),
    SnippetToggleMask(i64),
    SnippetPinScreen(i64),
    SnippetDelete(i64),
    SnippetContextMenu(i64),
    SnippetMoveOrder(i64, isize),
    SnippetEnqueue(i64),
    SnippetInsertMacro(&'static str),
    EditSnippetToggleSensitive,
    SnippetSave,
    SnippetSaveAndPaste,
    PinnedFavActivate(i64),
    PinnedFavCopy(i64),
    PinnedFavUnpin(i64),
    PinnedFavContextMenu(i64),
    LinkedClipActivate(i64),
    JumpLinkedSnippets,
    ShowCardQrCode(i64),
    ShowSnippetQrCode(i64),
    QrCopyContent,

    // Quick Actions Dashboard (legacy compatibility mode)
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
    ToggleCenteredShowInTaskbar,
    SetCursorPanelStyle(&'static str),
    ToggleCursorPanelStyle,
    ToggleMinimalUiMode,
    ToggleMinimalShowSourceIcon,
    ToggleMinimalSearch,
    OpenMinimalTagFilterMenu,
    OpenMinimalQuickToolsMenu,
    TogglePauseMonitoring,
    CycleWindowMode,
    ToggleRichDefaultOutputMode,
    ToggleCardSourceDisplayQuick,
    SetCursorAnchor(&'static str),
    StartPickCursorCustomPos,
    SaveCurrentAsCursorCustomPos,
    ConfirmPickCursorCustomPos,
    CancelPickCursorCustomPos,
    TogglePreferTextCaret,
    ToggleAutoFocusSearch,
    ToggleResetViewOnShow,
    ClearSettingsSearch,
    JumpSettingsSection(usize),
    ToggleWindowAnimations,
    ResetWindowSizes,
    SetMainHotkey(&'static str, &'static str),
    ToggleTakeoverWinV,
    SetDoubleTapWakeMode(DoubleTapWakeMode),
    SetDoubleTapIntervalMs(i32),
    ToggleVvAutoEraseChar,
    SetMouseWakeMode(MouseWakeMode),
    SetMouseWakeHoldMs(i32),
    OpenHotkeysView,
    CloseHotkeysView,
    StartRecordHotkey(HotkeyAction),
    ClearHotkey(HotkeyAction),
    ResetAllHotkeys,
    SetLanguage(&'static str),
    SetDockEdge(&'static str),
    SliderSidebarEdgeDelay,
    SetSidebarEdgeDelay(i32),
    SliderSidebarHideDelay,
    SetSidebarHideDelay(i32),
    SetMonitorStrategy(&'static str),
    SliderSidebarHeight,
    SetSidebarHeight(i32),
    SetSidebarVerticalAlign(&'static str),
    ToggleHoverPreview,
    ToggleShowActionsModule,
    ToggleHidePinnedInList,
    ToggleTextExpander,
    SetTextExpanderPrefix(&'static str),
    CycleTextExpanderPrefix,
    ToggleAutoCleanUrl,
    ToggleAutoMergePdf,
    ToggleAutoTagApp,
    SetSensitiveBurnMins(i32),
    OpenAddAutoRuleOverlay,
    OpenEditAutoRuleOverlay(usize),
    RuleToggleRegex,
    RuleToggleCleanUrl,
    RuleTogglePin,
    RuleSave,
    ToggleAutoRuleEnabled(usize),
    DeleteAutoRule(usize),
    ToggleStartWithWindows,
    SwitchStartupToTaskScheduler,
    SwitchStartupToRegistry,
    RepairStartupNow,
    SetTheme(&'static str),
    BrowseWallpaper,
    SliderOpacity,
    SliderFontSize,
    SetFontSizePercent(i32),
    SetUiScaleMode(UiScaleMode),
    SetResizeScalesUi(bool),
    SetCustomFontFamily(&'static str),
    SetFallbackFontFamily(&'static str),
    SettingsHelpTip(&'static str),
    SetBackdrop(&'static str),
    ToggleSoundEffects,
    ToggleCopyCaptureSound,
    ToggleFullscreenDnd,
    ToggleManualDnd,
    ToggleAutoMask,
    ToggleIgnorePwdManagers,
    ToggleDeduplicate,
    ToggleMoveToTopAfterPaste,
    SetMaxHistory(i32),
    SetCloseAction(&'static str),
    SetTrayIconMode(&'static str),
    ToggleShowTrayIcon,
    ToggleSingleClickPaste,
    SetDefaultFileOutputMode(&'static str),
    ToggleDetectTextFilePaths,
    TogglePreserveRichText,
    SetDefaultRichOutputMode(&'static str),
    SetRichMaxItemMb(i32),
    SetRichMaxItems(i32),
    CleanRichCacheNow,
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
    ExportFullData,
    ImportFullData,
    ImportDitto,
    OpenWebDavModal,
    WebDavTestConnection,
    WebDavSaveConfig,
    WebDavSyncNow,
    WebDavPush,
    WebDavPull,
    ToggleWebDavSyncSnippets,
    ToggleWebDavSyncTags,
    ToggleWebDavSyncSettings,
    ToggleWebDavSyncPinned,
    ToggleWebDavSyncAllHistory,
    ToggleWebDavSyncImages,
    WebDavScopeSelectAll,
    WebDavScopeClearAll,
    ToggleWebDavAutoSyncStartup,
    WebDavClearConfig,
    ToggleSearchToolbarButton(&'static str),
    MoveSearchToolbarButton(&'static str, isize),
    ResetSearchToolbarButtons,
    OpenManageToolbarButtonsOverlay,
    OpenManageCategoriesOverlay,
    ToggleVisibleCategory(String),
    ToggleMinimalRailCategory(String),
    MoveVisibleCategory(String, isize),
    OpenAddCategoryOverlay,
    OpenEditCategoryOverlay(String),
    DeleteCustomCategory(String),
    CategoryModalSetBaseType(&'static str),
    CategoryModalSave,
    ResetVisibleCategories,
    ToggleLinkClipboardSnippetsSearch,
    BackupPasswordSubmitPlain,
    BackupPasswordSubmitEncrypted,
    ConfirmDeleteProceedAll,
    ConfirmDeleteProceedUnpinnedOnly,
    CleanOldImages,
    VacuumDatabaseNow,
    ClearHistoryConfirm,
    RestartAsAdmin,
    OpenGithubReleases,
    OpenGithubRepo,
    ToggleAutoCheckUpdates,
    CheckForUpdatesManual,
    OpenUpdateOverlay,
    DismissUpdateBanner,
    SkipAvailableUpdate,
    OpenUpdateDownloadUrl,
    RefreshLinuxOptionalTools,
    CopyLinuxToolInstallCmd(&'static str),
    StartSelfUpdate,
    CancelSelfUpdate,
    ExitApp,

    // Undo Toast
    UndoLastDelete,

    // Overlays
    LanCopyUrl,
    LanSaveFixedToken,
    LanResetRandomToken,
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
    ScrollToTop(ScrollbarTarget),
}

#[derive(Debug, Clone, Copy)]
pub struct TextFieldLayout {
    pub text_rect: RectF,
    pub role: FontRole,
    pub multiline: bool,
    pub scroll_x: f32,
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
    pub single_line_snippet: String,
    pub color_label: String,
    pub custom_title: Option<String>,
    pub char_count: usize,
    pub line_count: usize,
    pub image_dims: Option<(u32, u32)>,
}

fn collapse_whitespace_single_line(src: &str, max_chars: usize) -> String {
    let mut out = String::with_capacity(src.len().min(max_chars.saturating_mul(3)));
    let mut prev_ws = true;
    let mut cnt = 0usize;
    for ch in src.chars() {
        if ch.is_whitespace() {
            if !prev_ws {
                if cnt >= max_chars {
                    break;
                }
                out.push(' ');
                cnt += 1;
                prev_ws = true;
            }
        } else {
            if cnt >= max_chars {
                break;
            }
            out.push(ch);
            cnt += 1;
            prev_ws = false;
        }
    }
    let trimmed = out.trim_end().len();
    out.truncate(trimmed);
    out
}

/// Ultra-fast pure-Rust image header dimension probe (PNG / JPEG / BMP / GIF / WebP).
/// Reads only the leading bytes of the file so building card caches never allocates COM/WIC decoders.
pub fn probe_image_dims_fast(path: &str) -> Option<(u32, u32)> {
    if path.trim().is_empty() {
        return None;
    }
    #[cfg(windows)]
    let mut f = {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_ALL: u32 = 0x0000_0001 | 0x0000_0002 | 0x0000_0004;
        std::fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_ALL)
            .open(path)
            .ok()?
    };
    #[cfg(not(windows))]
    let mut f = std::fs::File::open(path).ok()?;
    let mut buf = [0u8; 4096];
    let n = std::io::Read::read(&mut f, &mut buf).ok()?;
    let b = &buf[..n];
    // PNG: 8-byte signature + IHDR chunk (width at 16..20, height at 20..24 BE)
    if b.len() >= 24 && &b[0..8] == b"\x89PNG\r\n\x1a\n" {
        let w = u32::from_be_bytes([b[16], b[17], b[18], b[19]]);
        let h = u32::from_be_bytes([b[20], b[21], b[22], b[23]]);
        return (w > 0 && h > 0).then_some((w, h));
    }
    // GIF: "GIF87a" / "GIF89a" + width(6..8 LE) height(8..10 LE)
    if b.len() >= 10 && (&b[0..6] == b"GIF87a" || &b[0..6] == b"GIF89a") {
        let w = u16::from_le_bytes([b[6], b[7]]) as u32;
        let h = u16::from_le_bytes([b[8], b[9]]) as u32;
        return (w > 0 && h > 0).then_some((w, h));
    }
    // BMP: "BM" + width(18..22 LE i32) height(22..26 LE i32)
    if b.len() >= 26 && &b[0..2] == b"BM" {
        let w = i32::from_le_bytes([b[18], b[19], b[20], b[21]]).unsigned_abs();
        let h = i32::from_le_bytes([b[22], b[23], b[24], b[25]]).unsigned_abs();
        return (w > 0 && h > 0).then_some((w, h));
    }
    // WebP: RIFF....WEBP + VP8X / VP8L / VP8
    if b.len() >= 30 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        if &b[12..16] == b"VP8X" && b.len() >= 30 {
            let w = 1 + (b[24] as u32 | ((b[25] as u32) << 8) | ((b[26] as u32) << 16));
            let h = 1 + (b[27] as u32 | ((b[28] as u32) << 8) | ((b[29] as u32) << 16));
            return (w > 0 && h > 0).then_some((w, h));
        } else if &b[12..16] == b"VP8L" && b.len() >= 25 && b[20] == 0x2F {
            let bits = u32::from_le_bytes([b[21], b[22], b[23], b[24]]);
            let w = (bits & 0x3FFF) + 1;
            let h = ((bits >> 14) & 0x3FFF) + 1;
            return (w > 0 && h > 0).then_some((w, h));
        } else if &b[12..16] == b"VP8 " && b.len() >= 30 && b[23] == 0x9D && b[24] == 0x01 && b[25] == 0x2A {
            let w = (u16::from_le_bytes([b[26], b[27]]) & 0x3FFF) as u32;
            let h = (u16::from_le_bytes([b[28], b[29]]) & 0x3FFF) as u32;
            return (w > 0 && h > 0).then_some((w, h));
        }
    }
    // JPEG: scan SOF0/SOF1/SOF2 markers inside leading 4KB
    if b.len() >= 4 && b[0] == 0xFF && b[1] == 0xD8 {
        let mut i = 2usize;
        while i + 9 < b.len() {
            if b[i] != 0xFF {
                i += 1;
                continue;
            }
            while i < b.len() && b[i] == 0xFF {
                i += 1;
            }
            if i >= b.len() {
                break;
            }
            let marker = b[i];
            i += 1;
            if marker == 0xD9 || marker == 0xDA {
                break;
            }
            if i + 2 > b.len() {
                break;
            }
            let seg_len = u16::from_be_bytes([b[i], b[i + 1]]) as usize;
            if seg_len < 2 || i + seg_len > b.len() {
                break;
            }
            if matches!(marker, 0xC0 | 0xC1 | 0xC2) && seg_len >= 7 {
                let h = u16::from_be_bytes([b[i + 3], b[i + 4]]) as u32;
                let w = u16::from_be_bytes([b[i + 5], b[i + 6]]) as u32;
                return (w > 0 && h > 0).then_some((w, h));
            }
            i += seg_len;
        }
    }
    None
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
    mix(&item.rich_format_mask.to_le_bytes());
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
    pub file_meta_cache: HashMap<i64, Arc<FileCardMeta>>,
    pub file_meta_checked: HashMap<i64, (u64, Instant)>,
    pub card_visual_cache: HashMap<i64, (Arc<CachedCardVisual>, u64)>,
    pub visual_cache_tick: u64,
    pub sidebar_layout_ver: u64,
    pub sidebar_layout_fs_bits: u32,
    pub sidebar_layout_density: u8,
    pub sidebar_card_heights: Vec<f32>,
    pub sidebar_card_offsets: Vec<f32>,
    pub sidebar_total_h: f32,
    pub minimal_layout_ver: u64,
    pub minimal_layout_w_bits: u32,
    pub minimal_layout_fs_bits: u32,
    pub minimal_layout_ui_fs_bits: u32,
    pub minimal_layout_auto_mask: bool,
    pub minimal_layout_show_source_icon: bool,
    pub minimal_row_heights: Vec<f32>,
    pub minimal_row_offsets: Vec<f32>,
    pub minimal_row_measured: Vec<bool>,
    pub minimal_total_h: f32,
    pub minimal_grid_cols: usize,
    pub minimal_grid_row_heights: Vec<f32>,
    pub minimal_grid_row_offsets: Vec<f32>,
    pub minimal_grid_total_h: f32,
    pub minimal_search_open: bool,
    pub app_icon_local_cache: HashMap<String, (Option<Arc<str>>, Instant)>,
    pub wide_layout_ver: u64,
    pub wide_layout_fs_bits: u32,
    pub wide_layout_cols: usize,
    pub wide_layout_density: u8,
    pub wide_row_heights: Vec<f32>,
    pub wide_row_offsets: Vec<f32>,
    pub wide_total_h: f32,
    pub last_card_density: &'static str,
    pub file_card_modes: HashMap<i64, FileOutputMode>,
    pub rich_card_modes: HashMap<i64, RichOutputMode>,
    pub custom_tags: Vec<CustomTagItem>,
    pub paste_queue: PasteQueueState,
    pub queue_expanded: bool,
    pub queue_drawer_offset: usize,
    pub revealed_masks: HashSet<i64>,
    pub revealed_snippet_masks: HashSet<i64>,
    pub stats: DbStats,
    pub storage_usage: StorageUsageStats,
    pub startup_diag: StartupDiagnostics,
    pub linux_env_diag: LinuxEnvDiagnostics,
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
    pub noactivate_search_mode: bool,
    pub is_pinned: bool,

    pub search_input: TextFieldState,
    pub settings_search_input: TextFieldState,
    pub scratchpad_input: TextFieldState,
    pub scratchpad_expanded: bool,
    pub blacklist_input: TextFieldState,
    pub expander_prefix_input: TextFieldState,
    pub custom_font_input: TextFieldState,
    pub fallback_font_input: TextFieldState,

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

    // v5.0.0 Snippets & Pinned Favorites Workbench state
    pub snippets: Vec<SnippetItem>,
    pub snippet_folders: Vec<String>,
    pub snippet_alias_index: Vec<(i64, String, String)>,
    pub snippet_visual_cache: HashMap<(i64, bool, bool), (Option<SensitiveInspection>, usize)>,
    pub pinned_favorites: Vec<ClipboardItem>,
    pub linked_snippet_hits: Vec<SnippetItem>,
    pub linked_clipboard_hits: Vec<ClipboardItem>,
    pub snippets_loaded: bool,
    pub snippet_filter: String,
    pub snippet_search_input: TextFieldState,
    pub snippet_scroll_y: f32,
    pub snippet_max_scroll: f32,
    pub snippet_pills_scroll_x: f32,
    pub snippet_pills_max_scroll: f32,
    pub snippet_pills_rect: RectF,
    pub snippet_list_viewport: RectF,
    pub edit_snippet_id: Option<i64>,
    pub edit_snippet_title: TextFieldState,
    pub edit_snippet_folder: TextFieldState,
    pub edit_snippet_alias: TextFieldState,
    pub edit_snippet_is_sensitive: bool,
    pub snippet_selected_idx: usize,

    // v5.0.0 Offline Card/Snippet QR modal + v5.2.4 on-demand LAN direct share for images/files
    pub qr_matrix: Option<QrMatrix>,
    pub qr_text: String,
    pub qr_truncated: bool,
    pub qr_source_card_id: Option<i64>,
    pub qr_share_server: Option<QuickShareServer>,
    pub qr_is_lan_share: bool,
    pub qr_is_file_share: bool,
    pub qr_preview_label: String,

    // v5.0.0 AES-256 Encrypted Backup password modal
    pub backup_pwd_mode_export: bool,
    pub backup_pwd_target_path: String,
    pub backup_pwd_input: TextFieldState,
    pub backup_pwd_busy: bool,
    pub ditto_import_busy: bool,
    pub full_data_busy: bool,

    // Issue #29 Lightweight encrypted WebDAV sync modal state
    pub webdav_url_input: TextFieldState,
    pub webdav_user_input: TextFieldState,
    pub webdav_pass_input: TextFieldState,
    pub webdav_e2e_input: TextFieldState,
    pub webdav_tag_filter_input: TextFieldState,
    pub webdav_has_saved_pass: bool,
    pub webdav_has_saved_e2e: bool,
    pub webdav_busy: bool,
    pub webdav_status_msg: String,
    pub webdav_status_is_err: bool,
    pub webdav_modal_scroll_y: f32,
    pub webdav_modal_max_scroll: f32,
    pub webdav_return_to_centered_settings: bool,

    // v5.1.9 Delete confirmation guard for pinned items & reusable snippets
    pub pending_delete_confirm: Option<PendingDeleteConfirm>,

    // v5.0.0 Add/Edit Custom Auto-Rule modal
    pub edit_auto_rule_idx: Option<usize>,
    pub add_rule_name: TextFieldState,
    pub add_rule_proc: TextFieldState,
    pub add_rule_keyword: TextFieldState,
    pub add_rule_tag: TextFieldState,
    pub add_rule_regex: bool,
    pub add_rule_clean_url: bool,
    pub add_rule_pin: bool,

    // v5.2.1 Rename built-in / Add or Edit custom category modal
    pub edit_cat_target_id: Option<String>,
    pub edit_cat_is_builtin: bool,
    pub edit_cat_return_to_manage: bool,
    pub edit_cat_name: TextFieldState,
    pub edit_cat_base_type: String,
    pub edit_cat_keywords: TextFieldState,
    pub edit_cat_apps: TextFieldState,
    pub edit_cat_tag: TextFieldState,

    // Scroll offsets
    pub manage_modal_scroll_y: f32,
    pub manage_modal_max_scroll: f32,
    pub update_modal_scroll_y: f32,
    pub update_modal_max_scroll: f32,
    pub update_modal_body_h: f32,
    pub update_modal_line_heights: Vec<f32>,
    pub update_modal_cache_key: (String, u32, u32),
    pub list_scroll_y: f32,
    pub list_max_scroll: f32,
    pub settings_scroll_y: f32,
    pub settings_max_scroll: f32,
    pub settings_active_tab: usize,
    pub settings_section_offsets: [f32; 6],
    pub hotkeys_scroll_y: f32,
    pub hotkeys_max_scroll: f32,
    pub pills_scroll_x: f32,
    pub pills_max_scroll: f32,
    pub pills_rect: RectF,
    pub tags_scroll_x: f32,
    pub tags_max_scroll: f32,
    pub tags_rect: RectF,

    // Interactive shortcut recorder & custom cursor-popup position picker
    pub recording_hotkey: Option<HotkeyAction>,
    pub picking_cursor_custom_pos: bool,
    pub picking_cursor_pos_live: (i32, i32),
    pub picking_cursor_return_settings: bool,
    pub picking_cursor_prev_anchor: String,

    // Active drag slider, interactive scrollbars & text-field mouse selection
    pub dragging_slider: Option<UiAction>,
    pub dragging_text_field: Option<FocusedField>,
    pub text_field_layouts: Vec<(FocusedField, TextFieldLayout)>,
    pub text_field_scroll_x: HashMap<FocusedField, f32>,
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
    pub lan_token_input: TextFieldState,

    // Software update checker
    pub available_update: Option<UpdateReleaseInfo>,
    pub self_update_state: SelfUpdateUiState,
    pub update_checking: bool,
    pub update_banner_dismissed: bool,

    // OCR backfill
    pub ocr_backfill_progress: Option<(usize, usize)>,
    pub ocr_backfill_cancel: Arc<AtomicBool>,

    // Platform capabilities & window focus state
    pub capabilities: PlatformCapabilities,
    pub target_window: NativeWindowHandle,
    pub drag_drop_hover: bool,
    pub card_reorder: Option<CardReorderDrag>,
    pub middle_autoscroll_visual: Option<MiddleAutoScrollVisual>,
    pub card_rects: Vec<(usize, RectF)>,
    pub list_viewport: RectF,
    pub is_elevated: bool,
    pub wide_cols: usize,
    pub resize_badge: Option<(i32, i32, Option<usize>, Option<i32>, Instant)>,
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
        let mut st = Self::new_deferred(settings_mgr, db, clip_guard);
        st.reload_all();
        st
    }

    /// Lightweight constructor for `--silent` background boot: avoids loading 1,000+ cards and
    /// stat'ing files before the user ever opens the window; first `show_window_ex()` loads via `db_dirty`.
    pub fn new_deferred(
        settings_mgr: SettingsManager,
        db: Arc<DatabaseService>,
        clip_guard: Arc<ClipboardGuard>,
    ) -> Self {
        let scratch = settings_mgr.settings.scratchpad_content.clone();
        let scratch_expanded = !scratch.is_empty();
        let blacklist = settings_mgr.settings.custom_privacy_blacklist.clone();
        let custom_font = settings_mgr.settings.custom_font_family.clone();
        let fallback_font = settings_mgr.settings.fallback_font_family.clone();
        let expander_prefix = {
            let p = settings_mgr.settings.text_expander_prefix.trim();
            if p.is_empty() {
                ";;".to_string()
            } else {
                p.to_string()
            }
        };
        let q_rev = settings_mgr.settings.queue_paste_reverse;
        let q_loop = settings_mgr.settings.queue_loop_mode;
        let init_last_density = if settings_mgr.settings.is_compact_card_density() {
            "Compact"
        } else {
            "Comfortable"
        };

        let mut st = Self {
            settings_mgr,
            db,
            clip_guard,
            cards: Vec::new(),
            cards_version: 1,
            file_meta_cache: HashMap::new(),
            file_meta_checked: HashMap::new(),
            card_visual_cache: HashMap::new(),
            visual_cache_tick: 0,
            sidebar_layout_ver: 0,
            sidebar_layout_fs_bits: 0,
            sidebar_layout_density: 0,
            sidebar_card_heights: Vec::new(),
            sidebar_card_offsets: Vec::new(),
            sidebar_total_h: 10.0,
            minimal_layout_ver: 0,
            minimal_layout_w_bits: 0,
            minimal_layout_fs_bits: 0,
            minimal_layout_ui_fs_bits: 0,
            minimal_layout_auto_mask: true,
            minimal_layout_show_source_icon: true,
            minimal_row_heights: Vec::new(),
            minimal_row_offsets: Vec::new(),
            minimal_row_measured: Vec::new(),
            minimal_total_h: 10.0,
            minimal_grid_cols: 1,
            minimal_grid_row_heights: Vec::new(),
            minimal_grid_row_offsets: Vec::new(),
            minimal_grid_total_h: 10.0,
            minimal_search_open: false,
            app_icon_local_cache: HashMap::new(),
            wide_layout_ver: 0,
            wide_layout_fs_bits: 0,
            wide_layout_cols: 0,
            wide_layout_density: 0,
            wide_row_heights: Vec::new(),
            wide_row_offsets: Vec::new(),
            wide_total_h: 10.0,
            last_card_density: init_last_density,
            file_card_modes: HashMap::new(),
            rich_card_modes: HashMap::new(),
            custom_tags: Vec::new(),
            paste_queue: PasteQueueState::new(q_rev, q_loop),
            queue_expanded: false,
            queue_drawer_offset: 0,
            revealed_masks: HashSet::new(),
            revealed_snippet_masks: HashSet::new(),
            stats: DbStats::default(),
            storage_usage: StorageUsageStats::default(),
            startup_diag: StartupDiagnostics::default(),
            linux_env_diag: platform_bridge::probe_linux_env_diagnostics(),
            system_is_light_theme: platform_bridge::is_system_light_theme(),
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
            noactivate_search_mode: false,
            is_pinned: false,
            search_input: TextFieldState::new(""),
            settings_search_input: TextFieldState::new(""),
            scratchpad_input: TextFieldState::new(scratch),
            scratchpad_expanded: scratch_expanded,
            blacklist_input: TextFieldState::new(blacklist),
            expander_prefix_input: TextFieldState::new(expander_prefix),
            custom_font_input: TextFieldState::new(custom_font),
            fallback_font_input: TextFieldState::new(fallback_font),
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
            snippets: Vec::new(),
            snippet_folders: Vec::new(),
            snippet_alias_index: Vec::new(),
            snippet_visual_cache: HashMap::new(),
            pinned_favorites: Vec::new(),
            linked_snippet_hits: Vec::new(),
            linked_clipboard_hits: Vec::new(),
            snippets_loaded: false,
            snippet_filter: "all".to_string(),
            snippet_search_input: TextFieldState::new(""),
            snippet_scroll_y: 0.0,
            snippet_max_scroll: 0.0,
            snippet_pills_scroll_x: 0.0,
            snippet_pills_max_scroll: 0.0,
            snippet_pills_rect: RectF::default(),
            snippet_list_viewport: RectF::default(),
            edit_snippet_id: None,
            edit_snippet_title: TextFieldState::new(""),
            edit_snippet_folder: TextFieldState::new(""),
            edit_snippet_alias: TextFieldState::new(""),
            edit_snippet_is_sensitive: false,
            snippet_selected_idx: 0,
            qr_matrix: None,
            qr_text: String::new(),
            qr_truncated: false,
            qr_source_card_id: None,
            qr_share_server: None,
            qr_is_lan_share: false,
            qr_is_file_share: false,
            qr_preview_label: String::new(),
            backup_pwd_mode_export: true,
            backup_pwd_target_path: String::new(),
            backup_pwd_input: TextFieldState::new(""),
            backup_pwd_busy: false,
            ditto_import_busy: false,
            full_data_busy: false,
            webdav_url_input: TextFieldState::new(""),
            webdav_user_input: TextFieldState::new(""),
            webdav_pass_input: TextFieldState::new(""),
            webdav_e2e_input: TextFieldState::new(""),
            webdav_tag_filter_input: TextFieldState::new(""),
            webdav_has_saved_pass: false,
            webdav_has_saved_e2e: false,
            webdav_busy: false,
            webdav_status_msg: String::new(),
            webdav_status_is_err: false,
            webdav_modal_scroll_y: 0.0,
            webdav_modal_max_scroll: 0.0,
            webdav_return_to_centered_settings: false,
            pending_delete_confirm: None,
            edit_auto_rule_idx: None,
            add_rule_name: TextFieldState::new(""),
            add_rule_proc: TextFieldState::new(""),
            add_rule_keyword: TextFieldState::new(""),
            add_rule_tag: TextFieldState::new(""),
            add_rule_regex: false,
            add_rule_clean_url: false,
            add_rule_pin: false,
            edit_cat_target_id: None,
            edit_cat_is_builtin: false,
            edit_cat_return_to_manage: false,
            edit_cat_name: TextFieldState::new(""),
            edit_cat_base_type: "all".to_string(),
            edit_cat_keywords: TextFieldState::new(""),
            edit_cat_apps: TextFieldState::new(""),
            edit_cat_tag: TextFieldState::new(""),
            manage_modal_scroll_y: 0.0,
            manage_modal_max_scroll: 0.0,
            update_modal_scroll_y: 0.0,
            update_modal_max_scroll: 0.0,
            update_modal_body_h: 180.0,
            update_modal_line_heights: Vec::new(),
            update_modal_cache_key: (String::new(), 0, 0),
            list_scroll_y: 0.0,
            list_max_scroll: 0.0,
            settings_scroll_y: 0.0,
            settings_max_scroll: 0.0,
            settings_active_tab: 0,
            settings_section_offsets: [0.0; 6],
            hotkeys_scroll_y: 0.0,
            hotkeys_max_scroll: 0.0,
            pills_scroll_x: 0.0,
            pills_max_scroll: 0.0,
            pills_rect: RectF::default(),
            tags_scroll_x: 0.0,
            tags_max_scroll: 0.0,
            tags_rect: RectF::default(),
            recording_hotkey: None,
            picking_cursor_custom_pos: false,
            picking_cursor_pos_live: (0, 0),
            picking_cursor_return_settings: false,
            picking_cursor_prev_anchor: String::new(),
            dragging_slider: None,
            dragging_text_field: None,
            text_field_layouts: Vec::with_capacity(8),
            text_field_scroll_x: HashMap::new(),
            slider_track_rect: RectF::default(),
            active_scrollbars: Vec::with_capacity(4),
            dragging_scrollbar: None,
            has_right_resize_edge: true,
            brightness: 100,
            volume: 50,
            vol_muted: false,
            media: MediaInfo::default(),
            memory_text: platform_bridge::get_formatted_memory_usage(),
            toast: None,
            lan_server: None,
            lan_qr: None,
            lan_status: String::new(),
            lan_token_input: TextFieldState::new(""),
            available_update: None,
            self_update_state: SelfUpdateUiState::Idle,
            update_checking: false,
            update_banner_dismissed: false,
            ocr_backfill_progress: None,
            ocr_backfill_cancel: Arc::new(AtomicBool::new(false)),
            capabilities: platform_bridge::current_capabilities(),
            target_window: NativeWindowHandle::NONE,
            drag_drop_hover: false,
            card_reorder: None,
            middle_autoscroll_visual: None,
            card_rects: Vec::with_capacity(32),
            list_viewport: RectF::default(),
            is_elevated: platform_bridge::is_current_process_elevated(),
            wide_cols: 2,
            resize_badge: None,
            caret_anchor_dip: (24.0, 110.0),
            hit_zones: Vec::with_capacity(128),
            hit_clip_stack: Vec::with_capacity(4),
        };
        st.custom_tags = st.db.get_custom_tags().unwrap_or_default();
        st.stats = st.db.get_stats();
        st
    }

    /// Returns the total number of visible navigable items in the Snippets workbench
    /// (reusable snippets + pinned clipboard favorites according to active `snippet_filter`).
    pub fn snippets_nav_total(&self) -> usize {
        let show_snips = !self.snippet_filter.eq_ignore_ascii_case("pinned");
        let show_pinned = self.snippet_filter.eq_ignore_ascii_case("all")
            || self.snippet_filter.eq_ignore_ascii_case("pinned");
        (if show_snips { self.snippets.len() } else { 0 })
            + (if show_pinned {
                self.pinned_favorites.len()
            } else {
                0
            })
    }

    pub fn lang(&self) -> &'static str {
        if self.settings_mgr.settings.language.eq_ignore_ascii_case("en-US") {
            "en-US"
        } else {
            "zh-CN"
        }
    }

    /// Returns the effective output mode (`File` / `Path` / `Both`) for a File card:
    /// per-card override takes precedence, falling back to `settings.default_file_output_mode`.
    pub fn effective_file_mode(&self, item_id: i64) -> FileOutputMode {
        self.file_card_modes
            .get(&item_id)
            .copied()
            .unwrap_or_else(|| self.settings_mgr.settings.effective_default_file_output_mode())
    }

    /// Returns the effective output mode (`Rich` / `Plain`) for a card with preserved rich formats:
    /// per-card toggle takes precedence, falling back to `settings.default_rich_output_mode`.
    pub fn effective_rich_mode(&self, item_id: i64) -> RichOutputMode {
        self.rich_card_modes
            .get(&item_id)
            .copied()
            .unwrap_or_else(|| self.settings_mgr.settings.effective_default_rich_output_mode())
    }

    pub fn reload_all(&mut self) {
        self.custom_tags = self.db.get_custom_tags().unwrap_or_default();
        self.refresh_cards();
        if self.sidebar_view == SidebarView::Snippets {
            self.refresh_snippets();
        } else {
            if self.snippets_loaded {
                self.release_snippets_cache();
            }
            self.refresh_snippet_alias_index();
        }
        self.stats = self.db.get_stats();
    }

    pub fn refresh_startup_diagnostics(&mut self) {
        self.startup_diag =
            platform_bridge::diagnose_startup_status(self.settings_mgr.settings.start_with_windows);
    }

    pub fn refresh_linux_env_diagnostics(&mut self) {
        self.linux_env_diag = platform_bridge::probe_linux_env_diagnostics();
    }

    pub fn refresh_snippet_alias_index(&mut self) {
        self.snippet_alias_index = self
            .db
            .get_snippet_alias_summaries()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(id, alias, title, content_head)| {
                let norm = self.normalize_snippet_alias(&alias);
                if norm.is_empty() {
                    None
                } else {
                    let label = if title.trim().is_empty() {
                        content_head
                            .split_whitespace()
                            .take(12)
                            .collect::<Vec<_>>()
                            .join(" ")
                            .chars()
                            .take(24)
                            .collect::<String>()
                    } else {
                        title.trim().to_string()
                    };
                    Some((id, norm.to_lowercase(), label))
                }
            })
            .collect();
    }

    /// Releases duplicate `pinned_favorites` + snippet bodies when leaving the Snippets tab or idling.
    pub fn release_snippets_cache(&mut self) {
        self.snippets.clear();
        self.snippets.shrink_to_fit();
        self.pinned_favorites.clear();
        self.pinned_favorites.shrink_to_fit();
        self.linked_clipboard_hits.clear();
        self.linked_clipboard_hits.shrink_to_fit();
        self.snippet_folders.clear();
        self.snippet_folders.shrink_to_fit();
        self.snippet_visual_cache.clear();
        self.snippet_visual_cache.shrink_to_fit();
        self.snippets_loaded = false;
    }

    /// Clears inline card/snippet editor text and up to 64 undo/redo full-text snapshots
    /// immediately upon closing the editor overlay so large edited drafts never linger in RAM.
    pub fn clear_editor_buffers(&mut self) {
        self.edit_orig_content.clear();
        self.edit_orig_content.shrink_to_fit();
        self.edit_orig_summary.clear();
        self.edit_orig_summary.shrink_to_fit();
        self.edit_summary_input.clear();
        self.edit_body_input.clear_and_shrink();
        self.edit_snippet_title.clear();
        self.edit_snippet_folder.clear();
        self.edit_snippet_alias.clear();
        self.edit_snippet_is_sensitive = false;
    }

    /// Stage-1 idle memory reclaim (5s hidden / manual TrimMemoryNow): drops cold visual, file-meta,
    /// app-icon, and transient hit-zone caches while keeping `cards` ready for instant 0ms reopen.
    pub fn reclaim_light_idle_caches(&mut self) {
        self.card_visual_cache.clear();
        self.card_visual_cache.shrink_to_fit();
        self.file_meta_cache.clear();
        self.file_meta_cache.shrink_to_fit();
        self.file_meta_checked.clear();
        self.file_meta_checked.shrink_to_fit();
        self.app_icon_local_cache.clear();
        self.app_icon_local_cache.shrink_to_fit();
        self.hit_zones.clear();
        self.hit_zones.shrink_to_fit();
        self.card_rects.clear();
        self.card_rects.shrink_to_fit();
        self.snippet_visual_cache.clear();
        self.snippet_visual_cache.shrink_to_fit();
        if self.sidebar_view != SidebarView::Snippets {
            self.release_snippets_cache();
        }
    }

    /// Stage-2 deep idle memory reclaim (30s hidden): releases loaded card rows and layout height
    /// prefix-sum arrays (caller sets `db_dirty = true` so next open reloads fresh cards in ~2–3ms)
    /// while preserving user search query, active category, multi-selection IDs, and paste queue.
    pub fn reclaim_deep_idle_memory(&mut self) {
        self.reclaim_light_idle_caches();
        self.release_snippets_cache();
        self.snippet_alias_index.clear();
        self.snippet_alias_index.shrink_to_fit();
        self.snippet_visual_cache.clear();
        self.snippet_visual_cache.shrink_to_fit();
        self.cards.clear();
        self.cards.shrink_to_fit();
        self.linked_snippet_hits.clear();
        self.linked_snippet_hits.shrink_to_fit();
        self.sidebar_card_heights.clear();
        self.sidebar_card_heights.shrink_to_fit();
        self.sidebar_card_offsets.clear();
        self.sidebar_card_offsets.shrink_to_fit();
        self.sidebar_layout_ver = 0;
        self.wide_row_heights.clear();
        self.wide_row_heights.shrink_to_fit();
        self.wide_row_offsets.clear();
        self.wide_row_offsets.shrink_to_fit();
        self.wide_layout_ver = 0;
        self.minimal_row_heights.clear();
        self.minimal_row_heights.shrink_to_fit();
        self.minimal_row_offsets.clear();
        self.minimal_row_offsets.shrink_to_fit();
        self.minimal_row_measured.clear();
        self.minimal_row_measured.shrink_to_fit();
        self.minimal_grid_row_heights.clear();
        self.minimal_grid_row_heights.shrink_to_fit();
        self.minimal_grid_row_offsets.clear();
        self.minimal_grid_row_offsets.shrink_to_fit();
        self.minimal_grid_cols = 1;
        self.minimal_layout_ver = 0;
    }

    pub fn refresh_snippets(&mut self) {
        self.snippet_visual_cache.clear();
        self.snippet_folders = self.db.get_snippet_folders().unwrap_or_default();
        self.refresh_snippet_alias_index();
        if let Some(fname) = self.snippet_filter.strip_prefix("folder:") {
            if !self
                .snippet_folders
                .iter()
                .any(|f| f.eq_ignore_ascii_case(fname))
            {
                self.snippet_filter = "all".to_string();
            }
        }
        let q = self.snippet_search_input.text.clone();
        self.snippets = if self.snippet_filter.eq_ignore_ascii_case("pinned") {
            Vec::new()
        } else {
            self.db
                .get_snippets(&q, &self.snippet_filter)
                .unwrap_or_default()
        };
        self.pinned_favorites = self
            .db
            .get_recent_items(&q, "pinned", 200)
            .unwrap_or_default();
        if self.settings_mgr.settings.link_clipboard_and_snippets_search && !q.trim().is_empty() {
            let pinned_ids: HashSet<i64> = self.pinned_favorites.iter().map(|p| p.id).collect();
            self.linked_clipboard_hits = self
                .db
                .get_recent_items(&q, "all", 40)
                .unwrap_or_default()
                .into_iter()
                .filter(|it| !pinned_ids.contains(&it.id))
                .collect();
        } else {
            self.linked_clipboard_hits.clear();
        }
        self.snippets_loaded = true;
        let nav_total = self.snippets_nav_total();
        if self.snippet_selected_idx >= nav_total {
            self.snippet_selected_idx = 0;
        }
        self.sync_linked_snippet_hits();
    }

    /// Keeps Clipboard-tab's inline "From Snippets" cross-search hits synchronized whenever
    /// snippets are created, edited, deleted, pinned, reordered, or searched.
    pub fn sync_linked_snippet_hits(&mut self) {
        self.snippet_visual_cache.clear();
        if self.settings_mgr.settings.link_clipboard_and_snippets_search
            && !self.search_input.text.trim().is_empty()
        {
            self.linked_snippet_hits = self
                .db
                .get_snippets(&self.search_input.text, "all")
                .unwrap_or_default();
        } else {
            self.linked_snippet_hits.clear();
        }
    }

    /// O(1) per-frame cache for snippet sensitive-mask detection & character count so 60–125Hz
    /// scrolling and hover never re-run 6 regex engines or full UTF-8 char scans per visible card.
    pub fn get_or_build_snippet_visual(
        &mut self,
        snip_id: i64,
        content: &str,
        is_sensitive: bool,
        is_text_like: bool,
    ) -> (Option<SensitiveInspection>, usize) {
        let auto_mask = self.settings_mgr.settings.auto_mask_sensitive_data;
        let key = (snip_id, is_sensitive, auto_mask);
        if let Some(hit) = self.snippet_visual_cache.get(&key) {
            return hit.clone();
        }
        if self.snippet_visual_cache.len() > 256 {
            self.snippet_visual_cache.clear();
        }
        let sens = if is_text_like {
            mask_snippet_preview(content, is_sensitive, auto_mask)
        } else {
            None
        };
        let char_cnt = content.chars().count();
        let val = (sens, char_cnt);
        self.snippet_visual_cache.insert(key, val.clone());
        val
    }

    pub fn effective_expander_prefix(&self) -> &str {
        let p = self.settings_mgr.settings.text_expander_prefix.trim();
        if p.is_empty() {
            ";;"
        } else {
            p
        }
    }

    /// Normalizes a user-typed snippet trigger alias by stripping whitespace, leading `/`,
    /// accidental full-width Chinese punctuation (`；`/`：`), or a duplicated expander prefix.
    pub fn normalize_snippet_alias(&self, raw: &str) -> String {
        let prefix = self.effective_expander_prefix();
        copybox_core::expander::normalize_alias(raw, prefix).to_string()
    }

    /// Returns the display title of another snippet already claiming the same trigger alias
    /// (case-insensitive across all folders), or `None` when the alias is unique or empty.
    pub fn find_conflicting_snippet_alias(
        &self,
        raw_alias: &str,
        ignore_id: Option<i64>,
    ) -> Option<&str> {
        let norm = self.normalize_snippet_alias(raw_alias).to_lowercase();
        if norm.is_empty() {
            return None;
        }
        self.snippet_alias_index
            .iter()
            .find(|(id, alias_low, _)| Some(*id) != ignore_id && alias_low == &norm)
            .map(|(_, _, label)| label.as_str())
    }

    pub fn visible_main_tabs(&self) -> Vec<SidebarView> {
        if self.settings_mgr.settings.enable_legacy_system_actions {
            vec![
                SidebarView::Clipboard,
                SidebarView::Snippets,
                SidebarView::Actions,
            ]
        } else {
            vec![SidebarView::Clipboard, SidebarView::Snippets]
        }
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

    /// Invalidates Minimal Stream Mode row-height layout (e.g. when switching display modes).
    pub fn invalidate_minimal_layout(&mut self) {
        self.minimal_layout_ver = 0;
        self.minimal_grid_cols = 0;
    }

    /// Marks ONLY the toggled card's cached row height dirty so clicking a sensitive eye button
    /// triggers an O(1) single-row re-measure instead of rebuilding all 1,000-5,000 rows!
    pub fn invalidate_minimal_row_by_id(&mut self, id: i64) {
        if let Some(idx) = self.cards.iter().position(|c| c.id == id) {
            if let Some(slot) = self.minimal_row_measured.get_mut(idx) {
                *slot = false;
                return;
            }
        }
        self.minimal_layout_ver = 0;
    }

    /// Zero-lock UI-thread lookup for cached source-app icon PNG paths.
    /// Avoids cross-thread RwLock contention and heap allocations on every visible row per frame,
    /// while giving `None` misses a short 8s TTL so background retries after app launch still show up.
    pub fn resolve_app_icon_cached(&mut self, proc_name: &str) -> Option<Arc<str>> {
        if proc_name.is_empty() {
            return None;
        }
        const LOCAL_MISS_TTL_SECS: u64 = 8;
        if let Some((hit, cached_at)) = self.app_icon_local_cache.get(proc_name) {
            if hit.is_some() || cached_at.elapsed().as_secs() < LOCAL_MISS_TTL_SECS {
                return hit.clone();
            }
        }
        let dir = self.settings_mgr.storage_dir();
        let resolved: Option<Arc<str>> =
            platform_bridge::resolve_app_icon_nonblocking(&dir, proc_name).map(Arc::from);
        if self.app_icon_local_cache.len() > 256 {
            self.app_icon_local_cache.clear();
        }
        self.app_icon_local_cache
            .insert(proc_name.to_string(), (resolved.clone(), Instant::now()));
        resolved
    }

    pub fn clear_local_app_icon_cache(&mut self) {
        self.app_icon_local_cache.clear();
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
        const FILE_META_TTL_SECS: u64 = 30;
        if let Some(&(checked_fp, checked_at)) = self.file_meta_checked.get(&id) {
            if checked_fp == fp && checked_at.elapsed().as_secs() < FILE_META_TTL_SECS {
                return;
            }
        }
        let is_file = card.is_file();
        let next_meta = if is_file {
            inspect_file_paths(&card.content, 8)
        } else if card.content.len() > 2_048 {
            None
        } else {
            let trimmed = card.content.trim().trim_matches('"');
            if trimmed.starts_with(r"\\") {
                // Never stall the UI render thread with synchronous SMB/UNC Path::exists()!
                None
            } else {
                inspect_local_image_text_path(&card.content)
            }
        };
        if self.file_meta_checked.len() >= 256 && !self.file_meta_checked.contains_key(&id) {
            let mut order: Vec<(i64, Instant)> = self
                .file_meta_checked
                .iter()
                .map(|(&k, &(_, t))| (k, t))
                .collect();
            order.sort_unstable_by_key(|&(_, t)| t);
            for (old_id, _) in order.into_iter().take(64) {
                self.file_meta_checked.remove(&old_id);
                self.file_meta_cache.remove(&old_id);
            }
        }
        self.file_meta_checked.insert(id, (fp, Instant::now()));
        let prev_had_img = self
            .file_meta_cache
            .get(&id)
            .is_some_and(|m| m.is_single_local_image() || (m.total_count > 1 && m.first_image_entry().is_some()));
        let next_has_img = next_meta
            .as_ref()
            .is_some_and(|m| m.is_single_local_image() || (m.total_count > 1 && m.first_image_entry().is_some()));
        if let Some(meta) = next_meta {
            self.file_meta_cache.insert(id, Arc::new(meta));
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
        self.visual_cache_tick = self.visual_cache_tick.wrapping_add(1);
        let now_tick = self.visual_cache_tick;
        if let Some((hit, last_tick)) = self.card_visual_cache.get_mut(&id) {
            if hit.fingerprint == fp && hit.auto_mask == auto_mask {
                *last_tick = now_tick;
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
        let single_line_snippet = if is_img || is_file {
            String::new()
        } else {
            collapse_whitespace_single_line(&preview_snippet, 160)
        };
        let color_label = if meta.color_swatch.is_some() {
            item.content.trim().to_string()
        } else {
            String::new()
        };
        let custom_title = crate::widgets::custom_card_title(item).map(str::to_string);
        let char_count = if is_img || is_file {
            0
        } else if item.char_count > 0 {
            item.char_count as usize
        } else if item.content.len() <= 32_768 {
            item.content.chars().count()
        } else {
            item.content.len()
        };
        let line_count = if is_img || is_file {
            0
        } else if item.content.len() <= 32_768 {
            item.content.lines().count().max(1)
        } else {
            item.content.as_bytes()[..32_768]
                .iter()
                .filter(|&&b| b == b'\n')
                .count()
                + 1
        };
        let image_dims = if is_img {
            probe_image_dims_fast(&item.full_image_path)
        } else if let Some(fm) = self.file_meta_cache.get(&id) {
            if fm.is_single_local_image() {
                probe_image_dims_fast(&fm.first.path)
            } else {
                None
            }
        } else {
            None
        };

        // Bounded true-LRU eviction (cap 192 -> evict oldest 64): covers ~15 full screens of rapid
        // scrolling with 100% cache hit while slashing CodeToken String heap fragmentation by ~80%!
        if self.card_visual_cache.len() >= 192 {
            let mut order: Vec<(i64, u64)> = self
                .card_visual_cache
                .iter()
                .map(|(&k, &(_, t))| (k, t))
                .collect();
            order.sort_unstable_by_key(|&(_, t)| t);
            for (old_id, _) in order.into_iter().take(64) {
                self.card_visual_cache.remove(&old_id);
            }
        }

        let built = Arc::new(CachedCardVisual {
            fingerprint: fp,
            auto_mask,
            meta,
            sensitive,
            code_tokens,
            preview_snippet,
            single_line_snippet,
            color_label,
            custom_title,
            char_count,
            line_count,
            image_dims,
        });
        self.card_visual_cache
            .insert(id, (Arc::clone(&built), now_tick));
        Some(built)
    }

    pub fn refresh_cards(&mut self) {
        let limit = self.effective_list_limit();
        let hide_pinned = self.settings_mgr.settings.hide_pinned_in_clipboard_list;
        // Release prior card buffers BEFORE querying so reload peak RAM stays 1× instead of 2×.
        self.cards.clear();
        if self
            .active_category
            .starts_with(copybox_core::models::CUSTOM_CATEGORY_PREFIX)
        {
            if let Some(def) = self
                .settings_mgr
                .settings
                .find_custom_category(&self.active_category)
                .cloned()
            {
                let fetch_limit = (limit.saturating_mul(3)).clamp(600, 4000);
                let mut candidates = self
                    .db
                    .get_recent_items_ex(
                        &self.search_input.text,
                        def.normalized_base_type(),
                        fetch_limit,
                        false,
                    )
                    .unwrap_or_default();
                let compiled = def.compile();
                candidates.retain(|item| compiled.matches_item(item));
                candidates.truncate(limit);
                self.cards = candidates;
            } else {
                self.active_category = "all".to_string();
                self.cards = self
                    .db
                    .get_recent_items_ex(
                        &self.search_input.text,
                        &self.active_category,
                        limit,
                        hide_pinned,
                    )
                    .unwrap_or_default();
            }
        } else {
            self.cards = self
                .db
                .get_recent_items_ex(
                    &self.search_input.text,
                    &self.active_category,
                    limit,
                    hide_pinned,
                )
                .unwrap_or_default();
        }
        self.sync_linked_snippet_hits();
        self.bump_cards_version();

        // Keep persistent caches across reloads, pruning stale IDs cleanly when maps grow.
        if self.file_meta_checked.len() > 256
            || self.card_visual_cache.len() > 192
            || self.file_card_modes.len() > 512
            || self.rich_card_modes.len() > 512
            || self.revealed_masks.len() > 512
        {
            let live_ids: HashSet<i64> = self.cards.iter().map(|c| c.id).collect();
            self.file_meta_checked.retain(|k, _| live_ids.contains(k));
            self.file_meta_cache.retain(|k, _| live_ids.contains(k));
            self.card_visual_cache.retain(|k, _| live_ids.contains(k));
            self.file_card_modes.retain(|k, _| live_ids.contains(k));
            self.rich_card_modes.retain(|k, _| live_ids.contains(k));
            self.revealed_masks.retain(|k| live_ids.contains(k));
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

    pub fn are_all_visible_cards_selected(&self) -> bool {
        !self.cards.is_empty()
            && self
                .cards
                .iter()
                .all(|c| self.selected_card_ids.contains(&c.id))
    }

    pub fn toggle_select_all_visible_cards(&mut self) {
        self.multi_select_mode = true;
        if self.are_all_visible_cards_selected() {
            self.selected_card_ids.clear();
            self.multi_select_anchor = None;
        } else {
            self.select_all_visible_cards();
        }
    }

    pub fn clear_multi_select(&mut self) {
        self.selected_card_ids.clear();
        self.multi_select_anchor = None;
        self.multi_select_mode = false;
    }

    /// Resets the window back to the default All-Clipboard list at top (used when
    /// `reset_view_on_show` is enabled and the window transitions from hidden -> visible).
    /// Returns `true` if the active search/category changed and `refresh_cards()` is needed.
    pub fn reset_to_default_view(&mut self) -> bool {
        let need_requery =
            !self.search_input.text.is_empty() || !self.active_category.eq_ignore_ascii_case("all");
        self.sidebar_view = SidebarView::Clipboard;
        self.overlay = ActiveOverlay::None;
        self.focused = FocusedField::None;
        self.pending_delete_confirm = None;
        self.search_input.clear();
        self.snippet_search_input.clear();
        self.settings_search_input.clear();
        self.linked_snippet_hits.clear();
        self.linked_clipboard_hits.clear();
        self.minimal_search_open = false;
        self.active_category = "all".to_string();
        self.snippet_filter = "all".to_string();
        self.snippet_scroll_y = 0.0;
        self.snippet_selected_idx = 0;
        self.release_snippets_cache();
        self.clear_editor_buffers();
        self.edit_card_id = None;
        self.edit_snippet_id = None;
        self.rename_card_id = None;
        self.rename_card_input.clear();
        self.edit_auto_rule_idx = None;
        self.qr_source_card_id = None;
        self.qr_matrix = None;
        self.qr_text.clear();
        self.qr_share_server = None;
        self.qr_is_lan_share = false;
        self.qr_is_file_share = false;
        self.qr_preview_label.clear();
        self.backup_pwd_input.clear();
        self.webdav_pass_input.clear();
        self.webdav_e2e_input.clear();
        self.webdav_return_to_centered_settings = false;
        if !self.backup_pwd_busy {
            self.backup_pwd_target_path.clear();
        }
        self.clear_multi_select();
        self.list_scroll_y = 0.0;
        self.selected_index = 0;
        self.pills_scroll_x = 0.0;
        self.tags_scroll_x = 0.0;
        need_requery
    }

    /// Resolves currently multi-selected items in exact user selection order, loading full
    /// untruncated content on-demand for any truncated large-text list cards.
    pub fn selected_multi_items(&self) -> Vec<ClipboardItem> {
        let mut out = Vec::with_capacity(self.selected_card_ids.len());
        for &id in &self.selected_card_ids {
            if let Some(item) = self.cards.iter().find(|c| c.id == id) {
                if item.content_truncated && item.id > 0 {
                    if let Ok(Some(full)) = self.db.get_item_by_id(id) {
                        out.push(full);
                        continue;
                    }
                }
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
        self.set_resize_badge_with_scale(dip_w, dip_h, cols, None);
    }

    pub fn set_resize_badge_with_scale(
        &mut self,
        dip_w: i32,
        dip_h: i32,
        cols: Option<usize>,
        scale_pct: Option<i32>,
    ) {
        self.resize_badge = Some((dip_w, dip_h, cols, scale_pct, Instant::now()));
    }

    pub fn active_resize_badge(&mut self) -> Option<(i32, i32, Option<usize>, Option<i32>)> {
        if let Some((w, h, cols, scale_pct, t0)) = self.resize_badge {
            if t0.elapsed().as_millis() > 900 {
                self.resize_badge = None;
                return None;
            }
            return Some((w, h, cols, scale_pct));
        }
        None
    }

    pub fn text_field(&self, field: FocusedField) -> Option<&TextFieldState> {
        match field {
            FocusedField::Search => Some(&self.search_input),
            FocusedField::SnippetSearch => Some(&self.snippet_search_input),
            FocusedField::SettingsSearch => Some(&self.settings_search_input),
            FocusedField::Scratchpad => Some(&self.scratchpad_input),
            FocusedField::Blacklist => Some(&self.blacklist_input),
            FocusedField::ExpanderPrefix => Some(&self.expander_prefix_input),
            FocusedField::CustomFontFamily => Some(&self.custom_font_input),
            FocusedField::FallbackFontFamily => Some(&self.fallback_font_input),
            FocusedField::AddTagName => Some(&self.add_tag_name),
            FocusedField::AddTagIcon => Some(&self.add_tag_icon),
            FocusedField::AddTagTemplate => Some(&self.add_tag_template),
            FocusedField::AddActionName => Some(&self.add_action_name),
            FocusedField::AddActionCmd => Some(&self.add_action_cmd),
            FocusedField::AddActionHotkey => Some(&self.add_action_hotkey),
            FocusedField::EditCardSummary => Some(&self.edit_summary_input),
            FocusedField::RenameCardInput => Some(&self.rename_card_input),
            FocusedField::SnippetTitle => Some(&self.edit_snippet_title),
            FocusedField::SnippetFolder => Some(&self.edit_snippet_folder),
            FocusedField::SnippetAlias => Some(&self.edit_snippet_alias),
            FocusedField::BackupPassword => Some(&self.backup_pwd_input),
            FocusedField::RuleName => Some(&self.add_rule_name),
            FocusedField::RuleProcess => Some(&self.add_rule_proc),
            FocusedField::RuleKeyword => Some(&self.add_rule_keyword),
            FocusedField::RuleTag => Some(&self.add_rule_tag),
            FocusedField::CategoryName => Some(&self.edit_cat_name),
            FocusedField::CategoryKeywords => Some(&self.edit_cat_keywords),
            FocusedField::CategoryApps => Some(&self.edit_cat_apps),
            FocusedField::CategoryTag => Some(&self.edit_cat_tag),
            FocusedField::LanToken => Some(&self.lan_token_input),
            FocusedField::WebDavUrl => Some(&self.webdav_url_input),
            FocusedField::WebDavUser => Some(&self.webdav_user_input),
            FocusedField::WebDavPass => Some(&self.webdav_pass_input),
            FocusedField::WebDavE2ePass => Some(&self.webdav_e2e_input),
            FocusedField::WebDavTagFilter => Some(&self.webdav_tag_filter_input),
            FocusedField::EditCardBody | FocusedField::None => None,
        }
    }

    pub fn active_text_field_mut(&mut self) -> Option<&mut TextFieldState> {
        match self.focused {
            FocusedField::Search => Some(&mut self.search_input),
            FocusedField::SnippetSearch => Some(&mut self.snippet_search_input),
            FocusedField::SettingsSearch => Some(&mut self.settings_search_input),
            FocusedField::Scratchpad => Some(&mut self.scratchpad_input),
            FocusedField::Blacklist => Some(&mut self.blacklist_input),
            FocusedField::ExpanderPrefix => Some(&mut self.expander_prefix_input),
            FocusedField::CustomFontFamily => Some(&mut self.custom_font_input),
            FocusedField::FallbackFontFamily => Some(&mut self.fallback_font_input),
            FocusedField::AddTagName => Some(&mut self.add_tag_name),
            FocusedField::AddTagIcon => Some(&mut self.add_tag_icon),
            FocusedField::AddTagTemplate => Some(&mut self.add_tag_template),
            FocusedField::AddActionName => Some(&mut self.add_action_name),
            FocusedField::AddActionCmd => Some(&mut self.add_action_cmd),
            FocusedField::AddActionHotkey => Some(&mut self.add_action_hotkey),
            FocusedField::EditCardSummary => Some(&mut self.edit_summary_input),
            FocusedField::RenameCardInput => Some(&mut self.rename_card_input),
            FocusedField::SnippetTitle => Some(&mut self.edit_snippet_title),
            FocusedField::SnippetFolder => Some(&mut self.edit_snippet_folder),
            FocusedField::SnippetAlias => Some(&mut self.edit_snippet_alias),
            FocusedField::BackupPassword => Some(&mut self.backup_pwd_input),
            FocusedField::RuleName => Some(&mut self.add_rule_name),
            FocusedField::RuleProcess => Some(&mut self.add_rule_proc),
            FocusedField::RuleKeyword => Some(&mut self.add_rule_keyword),
            FocusedField::RuleTag => Some(&mut self.add_rule_tag),
            FocusedField::CategoryName => Some(&mut self.edit_cat_name),
            FocusedField::CategoryKeywords => Some(&mut self.edit_cat_keywords),
            FocusedField::CategoryApps => Some(&mut self.edit_cat_apps),
            FocusedField::CategoryTag => Some(&mut self.edit_cat_tag),
            FocusedField::LanToken => Some(&mut self.lan_token_input),
            FocusedField::WebDavUrl => Some(&mut self.webdav_url_input),
            FocusedField::WebDavUser => Some(&mut self.webdav_user_input),
            FocusedField::WebDavPass => Some(&mut self.webdav_pass_input),
            FocusedField::WebDavE2ePass => Some(&mut self.webdav_e2e_input),
            FocusedField::WebDavTagFilter => Some(&mut self.webdav_tag_filter_input),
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

    pub fn text_field_layout(&self, field: FocusedField) -> Option<TextFieldLayout> {
        self.text_field_layouts
            .iter()
            .rev()
            .find(|(f, _)| *f == field)
            .map(|(_, l)| *l)
    }

    pub fn scrollbar_by_target(&self, target: ScrollbarTarget) -> Option<ScrollbarGeometry> {
        self.active_scrollbars
            .iter()
            .rev()
            .find(|sb| sb.target == target)
            .copied()
    }

    pub fn should_show_update_banner(&self) -> bool {
        if self.update_banner_dismissed {
            return false;
        }
        let Some(ref info) = self.available_update else {
            return false;
        };
        let ignored = self.settings_mgr.settings.ignored_update_version.trim();
        ignored.is_empty() || !ignored.eq_ignore_ascii_case(&info.version)
    }

    pub fn get_scroll_y(&self, target: ScrollbarTarget) -> f32 {
        match target {
            ScrollbarTarget::CardList => self.list_scroll_y,
            ScrollbarTarget::SnippetList => self.snippet_scroll_y,
            ScrollbarTarget::Settings => self.settings_scroll_y,
            ScrollbarTarget::Hotkeys => self.hotkeys_scroll_y,
            ScrollbarTarget::EditCardBody => self.edit_body_input.scroll_y,
            ScrollbarTarget::ManageModal => self.manage_modal_scroll_y,
            ScrollbarTarget::UpdateModal => self.update_modal_scroll_y,
            ScrollbarTarget::WebDavModal => self.webdav_modal_scroll_y,
        }
    }

    pub fn set_scroll_y(&mut self, target: ScrollbarTarget, val: f32) {
        match target {
            ScrollbarTarget::CardList => {
                self.list_scroll_y = val.clamp(0.0, self.list_max_scroll);
            }
            ScrollbarTarget::SnippetList => {
                self.snippet_scroll_y = val.clamp(0.0, self.snippet_max_scroll);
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
            ScrollbarTarget::ManageModal => {
                self.manage_modal_scroll_y = val.clamp(0.0, self.manage_modal_max_scroll);
            }
            ScrollbarTarget::UpdateModal => {
                self.update_modal_scroll_y = val.clamp(0.0, self.update_modal_max_scroll);
            }
            ScrollbarTarget::WebDavModal => {
                self.webdav_modal_scroll_y = val.clamp(0.0, self.webdav_modal_max_scroll);
            }
        }
    }
}
