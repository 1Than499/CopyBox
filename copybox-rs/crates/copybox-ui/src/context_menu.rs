use std::path::{Path, PathBuf};

use copybox_core::card_meta::analyze_card_meta;
use copybox_core::hotkeys::{effective_binding, HotkeyAction};
use copybox_core::i18n::{tr, tr_fmt1};
use copybox_core::models::{ClipboardItem, CustomTagItem, SnippetItem};
use copybox_core::sensitive::{contains_sensitive_data, inspect_if_sensitive};
use copybox_core::text_transform::{
    convert_timestamp, looks_like_markdown_or_excel_table, text_contains_http_url,
    TextTransformKind,
};
use copybox_core::APP_DISPLAY_VERSION;
use copybox_win::tray::{
    TRAY_CMD_CLEAR, TRAY_CMD_CLEAR_SYS_CLIP, TRAY_CMD_DND, TRAY_CMD_ELEVATE, TRAY_CMD_EXIT,
    TRAY_CMD_EXT_BATCH, TRAY_CMD_GITHUB_RELEASES, TRAY_CMD_MINIMAL_MODE, TRAY_CMD_PAUSE,
    TRAY_CMD_SETTINGS, TRAY_CMD_SHOW,
};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    CoCreateInstance, CoFreeUnusedLibraries, CoTaskMemFree, CLSCTX_ALL,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FileOpenDialog, FileSaveDialog, IFileOpenDialog, IFileSaveDialog, IShellItem,
    SHCreateItemFromParsingName, FOS_DONTADDTORECENT, FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR,
    FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, IDYES, MB_ICONQUESTION, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO,
};

use crate::gfx::GfxContext;
use crate::icons::IconKind;
use crate::popup_menu::{
    show_themed_popup_menu, PopupMenuEntry, PopupMenuHeader, PopupMenuItem, PopupPlacement,
};
use crate::state::AppState;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CardMenuChoice {
    Copy,
    PastePlain,
    Edit,
    Rename,
    OpenUrl,
    OpenFile,
    RevealInExplorer,
    CopyFilePath,
    FormatJson,
    Transform(TextTransformKind),
    PinScreen,
    ExtractOcr,
    ToggleMask,
    ToggleQueue,
    TogglePin,
    SaveToSnippets,
    ShowQrCode,
    AssignTag(String),
    ClearTag,
    CreateNewTag,
    Delete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnippetMenuChoice {
    Paste,
    Copy,
    Edit,
    ToggleReveal,
    ToggleSensitive,
    PinScreen,
    TogglePin,
    MoveUp,
    MoveDown,
    Enqueue,
    ShowQrCode,
    Delete,
}

const CMD_COPY: u32 = 1001;
const CMD_PASTE_PLAIN: u32 = 1002;
const CMD_OPEN_URL: u32 = 1003;
const CMD_FORMAT_JSON: u32 = 1004;
const CMD_PIN_SCREEN: u32 = 1005;
const CMD_OCR: u32 = 1006;
const CMD_TOGGLE_MASK: u32 = 1007;
const CMD_TOGGLE_QUEUE: u32 = 1008;
const CMD_TOGGLE_PIN: u32 = 1009;
const CMD_CLEAR_TAG: u32 = 1010;
const CMD_NEW_TAG: u32 = 1011;
const CMD_DELETE: u32 = 1012;
const CMD_OPEN_FILE: u32 = 1013;
const CMD_REVEAL_FILE: u32 = 1014;
const CMD_COPY_FILE_PATH: u32 = 1015;
const CMD_EDIT: u32 = 1016;
const CMD_RENAME: u32 = 1017;
const CMD_SAVE_TO_SNIPPETS: u32 = 1018;
const CMD_SHOW_QR: u32 = 1019;
const CMD_TF_CLEAN_URL: u32 = 1020;
const CMD_TF_MERGE_PDF: u32 = 1021;
const CMD_TF_DEDUP_LINES: u32 = 1022;
const CMD_TF_SORT_LINES: u32 = 1023;
const CMD_TF_TIMESTAMP: u32 = 1024;
const CMD_TF_URL_CODEC: u32 = 1025;
const CMD_TF_BASE64: u32 = 1026;
const CMD_TF_MD_EXCEL: u32 = 1027;
const CMD_TF_COLOR_HEX: u32 = 1028;
const CMD_TF_COLOR_RGB: u32 = 1029;
const CMD_TF_COLOR_HSL: u32 = 1030;
const CMD_TAG_BASE: u32 = 2000;

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Builds the CopyBox-styled System Tray popup menu header & entries (default `Ctrl+Alt+C` label).
pub fn build_tray_context_menu(
    lang: &str,
    is_paused: bool,
    is_dnd: bool,
    is_ext_batch: bool,
    is_elevated: bool,
) -> (PopupMenuHeader, Vec<PopupMenuEntry>) {
    build_tray_context_menu_with_hotkey(
        lang,
        is_paused,
        is_dnd,
        is_ext_batch,
        is_elevated,
        None,
    )
}

/// Builds the System Tray popup menu with a dynamically formatted `ExternalBatch` shortcut label.
pub fn build_tray_context_menu_with_hotkey(
    lang: &str,
    is_paused: bool,
    is_dnd: bool,
    is_ext_batch: bool,
    is_elevated: bool,
    ext_batch_hotkey: Option<&str>,
) -> (PopupMenuHeader, Vec<PopupMenuEntry>) {
    build_tray_context_menu_full(
        lang,
        is_paused,
        is_dnd,
        is_ext_batch,
        is_elevated,
        false,
        ext_batch_hotkey,
    )
}

pub fn build_tray_context_menu_full(
    lang: &str,
    is_paused: bool,
    is_dnd: bool,
    is_ext_batch: bool,
    is_elevated: bool,
    is_minimal: bool,
    ext_batch_hotkey: Option<&str>,
) -> (PopupMenuHeader, Vec<PopupMenuEntry>) {
    let is_en = lang.to_ascii_lowercase().starts_with("en");
    let status_badge = if is_paused {
        Some((
            if is_en { "Paused" } else { "已暂停" }.to_string(),
            true,
        ))
    } else if is_dnd {
        Some((
            if is_en { "DND" } else { "免打扰" }.to_string(),
            true,
        ))
    } else if is_ext_batch {
        Some((
            if is_en { "Queue" } else { "队列中" }.to_string(),
            false,
        ))
    } else {
        Some((
            if is_en { "Active" } else { "监听中" }.to_string(),
            false,
        ))
    };

    let header = PopupMenuHeader {
        title: tr(lang, "AppTitle").to_string(),
        version: format!("v{APP_DISPLAY_VERSION}"),
        status_badge,
    };

    let pause_label = if is_paused {
        tr(lang, "TrayResume")
    } else {
        tr(lang, "TrayPause")
    };
    let pause_icon = if is_paused {
        IconKind::Play
    } else {
        IconKind::Pause
    };

    let ext_batch_label = match ext_batch_hotkey.map(str::trim).filter(|s| !s.is_empty()) {
        Some(hk) => tr_fmt1(lang, "TrayExtBatchDyn", hk),
        None => tr(lang, "TrayExtBatch").to_string(),
    };
    let mut entries = vec![
        PopupMenuEntry::Item(
            PopupMenuItem::new(TRAY_CMD_SHOW, tr(lang, "TrayShow")).icon(IconKind::AppWindow),
        ),
        PopupMenuEntry::Item(
            PopupMenuItem::new(TRAY_CMD_MINIMAL_MODE, tr(lang, "TrayMinimalMode"))
                .icon(IconKind::MinimalMode)
                .checked(is_minimal),
        ),
        PopupMenuEntry::Separator,
        PopupMenuEntry::Item(
            PopupMenuItem::new(TRAY_CMD_EXT_BATCH, ext_batch_label)
                .icon(IconKind::LayersPlus)
                .checked(is_ext_batch),
        ),
        PopupMenuEntry::Item(
            PopupMenuItem::new(TRAY_CMD_PAUSE, pause_label)
                .icon(pause_icon)
                .checked(is_paused),
        ),
        PopupMenuEntry::Item(
            PopupMenuItem::new(TRAY_CMD_DND, tr(lang, "TrayDndMode"))
                .icon(IconKind::BellOff)
                .checked(is_dnd),
        ),
        PopupMenuEntry::Separator,
        PopupMenuEntry::Item(
            PopupMenuItem::new(TRAY_CMD_CLEAR_SYS_CLIP, tr(lang, "TrayClearSysClip"))
                .icon(IconKind::Broom),
        ),
        PopupMenuEntry::Item(
            PopupMenuItem::new(TRAY_CMD_CLEAR, tr(lang, "TrayClear")).icon(IconKind::Trash),
        ),
        PopupMenuEntry::Item(
            PopupMenuItem::new(TRAY_CMD_SETTINGS, tr(lang, "TraySettings"))
                .icon(IconKind::Settings),
        ),
        PopupMenuEntry::Item(
            PopupMenuItem::new(TRAY_CMD_GITHUB_RELEASES, tr(lang, "TrayGithubReleases"))
                .icon(IconKind::Globe),
        ),
    ];

    if is_elevated {
        entries.push(PopupMenuEntry::Item(
            PopupMenuItem::new(0, tr(lang, "TrayAlreadyAdmin"))
                .icon(IconKind::Shield)
                .checked(true)
                .disabled(true),
        ));
    } else {
        entries.push(PopupMenuEntry::Item(
            PopupMenuItem::new(TRAY_CMD_ELEVATE, tr(lang, "TrayRestartAsAdmin"))
                .icon(IconKind::Shield),
        ));
    }

    entries.push(PopupMenuEntry::Separator);
    entries.push(PopupMenuEntry::Item(
        PopupMenuItem::new(TRAY_CMD_EXIT, tr(lang, "TrayExit"))
            .icon(IconKind::Power)
            .danger(true),
    ));

    (header, entries)
}

pub fn show_tray_context_menu(
    gfx: &GfxContext,
    st: &AppState,
    lang: &str,
    is_paused: bool,
    is_dnd: bool,
    is_ext_batch: bool,
    is_elevated: bool,
) -> u32 {
    let ext_hk = effective_binding(&st.settings_mgr.settings, HotkeyAction::ExternalBatch);
    let (header, entries) = build_tray_context_menu_full(
        lang,
        is_paused,
        is_dnd,
        is_ext_batch,
        is_elevated,
        st.settings_mgr.settings.minimal_ui_mode,
        Some(ext_hk.as_str()),
    );
    show_themed_popup_menu(gfx, st, Some(header), entries, PopupPlacement::TrayUpward).unwrap_or(0)
}

/// Builds the CopyBox-styled Card right-click menu (including cascaded Transform & Tag submenus).
fn utf8_prefix(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

pub fn build_card_context_menu(
    lang: &str,
    item: &ClipboardItem,
    tags: &[CustomTagItem],
    in_queue: bool,
    auto_mask: bool,
    is_revealed: bool,
) -> Vec<PopupMenuEntry> {
    let mut entries: Vec<PopupMenuEntry> = Vec::new();
    let scan = utf8_prefix(&item.content, 16_384);
    let meta = analyze_card_meta(&item.content, item.is_image(), item.is_file());
    let is_sens = !item.is_image()
        && !item.is_file()
        && auto_mask
        && inspect_if_sensitive(utf8_prefix(&item.content, 8_192)).is_some();

    entries.push(PopupMenuEntry::Item(
        PopupMenuItem::new(CMD_COPY, tr(lang, "MenuCopy")).icon(IconKind::Copy),
    ));
    if !item.is_image() && !item.is_file() {
        entries.push(PopupMenuEntry::Item(
            PopupMenuItem::new(CMD_PASTE_PLAIN, tr(lang, "MenuPastePlainText"))
                .icon(IconKind::Clipboard),
        ));
        entries.push(PopupMenuEntry::Item(
            PopupMenuItem::new(CMD_EDIT, tr(lang, "MenuEditCard")).icon(IconKind::Edit),
        ));
    }
    entries.push(PopupMenuEntry::Item(
        PopupMenuItem::new(CMD_RENAME, tr(lang, "MenuRenameCard")).icon(IconKind::Note),
    ));
    if item.is_file() {
        entries.push(PopupMenuEntry::Item(
            PopupMenuItem::new(CMD_COPY_FILE_PATH, tr(lang, "MenuCopyFilePath"))
                .icon(IconKind::Link),
        ));
        entries.push(PopupMenuEntry::Item(
            PopupMenuItem::new(CMD_OPEN_FILE, tr(lang, "MenuOpenFile")).icon(IconKind::FileDoc),
        ));
        entries.push(PopupMenuEntry::Item(
            PopupMenuItem::new(CMD_REVEAL_FILE, tr(lang, "MenuRevealInExplorer"))
                .icon(IconKind::FolderOpen),
        ));
    }
    if meta.extracted_url.is_some() {
        entries.push(PopupMenuEntry::Item(
            PopupMenuItem::new(CMD_OPEN_URL, tr(lang, "MenuOpenUrl")).icon(IconKind::Globe),
        ));
    }
    if meta.is_json {
        entries.push(PopupMenuEntry::Item(
            PopupMenuItem::new(CMD_FORMAT_JSON, tr(lang, "MenuFormatJson")).icon(IconKind::Code),
        ));
    }
    if !item.is_image() && !item.is_file() {
        let mut tf_sub: Vec<PopupMenuEntry> = Vec::new();
        let has_url = text_contains_http_url(scan);
        let has_nl = scan.contains('\n');
        let has_ts = item.content.len() <= 64 && convert_timestamp(&item.content).is_some();
        let has_tbl = looks_like_markdown_or_excel_table(scan);
        let has_color = meta.color_swatch.is_some();

        let mut added_top = false;
        if has_url {
            tf_sub.push(PopupMenuEntry::Item(
                PopupMenuItem::new(CMD_TF_CLEAN_URL, tr(lang, "TransformCleanUrl"))
                    .icon(IconKind::Link),
            ));
            added_top = true;
        }
        if has_color {
            tf_sub.push(PopupMenuEntry::Item(
                PopupMenuItem::new(CMD_TF_COLOR_HEX, tr(lang, "TransformColorHex"))
                    .icon(IconKind::Sparkles),
            ));
            tf_sub.push(PopupMenuEntry::Item(
                PopupMenuItem::new(CMD_TF_COLOR_RGB, tr(lang, "TransformColorRgb"))
                    .icon(IconKind::Sparkles),
            ));
            tf_sub.push(PopupMenuEntry::Item(
                PopupMenuItem::new(CMD_TF_COLOR_HSL, tr(lang, "TransformColorHsl"))
                    .icon(IconKind::Sparkles),
            ));
            added_top = true;
        }
        if has_ts {
            tf_sub.push(PopupMenuEntry::Item(
                PopupMenuItem::new(CMD_TF_TIMESTAMP, tr(lang, "TransformTimestamp"))
                    .icon(IconKind::Sparkles),
            ));
            added_top = true;
        }
        if has_tbl {
            tf_sub.push(PopupMenuEntry::Item(
                PopupMenuItem::new(CMD_TF_MD_EXCEL, tr(lang, "TransformMdExcel"))
                    .icon(IconKind::Grid),
            ));
            added_top = true;
        }
        if has_nl {
            tf_sub.push(PopupMenuEntry::Item(
                PopupMenuItem::new(CMD_TF_MERGE_PDF, tr(lang, "TransformMergePdf"))
                    .icon(IconKind::CompactList),
            ));
            tf_sub.push(PopupMenuEntry::Item(
                PopupMenuItem::new(CMD_TF_DEDUP_LINES, tr(lang, "TransformDedupLines"))
                    .icon(IconKind::CompactList),
            ));
            tf_sub.push(PopupMenuEntry::Item(
                PopupMenuItem::new(CMD_TF_SORT_LINES, tr(lang, "TransformSortLines"))
                    .icon(IconKind::CompactList),
            ));
            added_top = true;
        }
        if added_top {
            tf_sub.push(PopupMenuEntry::Separator);
        }
        if !has_url {
            tf_sub.push(PopupMenuEntry::Item(
                PopupMenuItem::new(CMD_TF_CLEAN_URL, tr(lang, "TransformCleanUrl"))
                    .icon(IconKind::Link),
            ));
        }
        if !has_nl {
            tf_sub.push(PopupMenuEntry::Item(
                PopupMenuItem::new(CMD_TF_MERGE_PDF, tr(lang, "TransformMergePdf"))
                    .icon(IconKind::CompactList),
            ));
        }
        tf_sub.push(PopupMenuEntry::Item(
            PopupMenuItem::new(CMD_TF_URL_CODEC, tr(lang, "TransformUrlCodec"))
                .icon(IconKind::Code),
        ));
        tf_sub.push(PopupMenuEntry::Item(
            PopupMenuItem::new(CMD_TF_BASE64, tr(lang, "TransformBase64")).icon(IconKind::Code),
        ));
        if !has_ts {
            tf_sub.push(PopupMenuEntry::Item(
                PopupMenuItem::new(CMD_TF_TIMESTAMP, tr(lang, "TransformTimestamp"))
                    .icon(IconKind::Sparkles),
            ));
        }
        if !has_tbl {
            tf_sub.push(PopupMenuEntry::Item(
                PopupMenuItem::new(CMD_TF_MD_EXCEL, tr(lang, "TransformMdExcel"))
                    .icon(IconKind::Grid),
            ));
        }

        entries.push(PopupMenuEntry::Item(
            PopupMenuItem::new(0, tr(lang, "MenuTransformSub"))
                .icon(IconKind::Sparkles)
                .submenu(tf_sub),
        ));
    }
    if !item.is_file() {
        entries.push(PopupMenuEntry::Item(
            PopupMenuItem::new(CMD_PIN_SCREEN, tr(lang, "MenuPinScreen"))
                .icon(IconKind::PinScreen),
        ));
    }
    if item.is_image() {
        entries.push(PopupMenuEntry::Item(
            PopupMenuItem::new(CMD_OCR, tr(lang, "OcrExtractBtn")).icon(IconKind::Ocr),
        ));
    }
    if is_sens {
        entries.push(PopupMenuEntry::Item(
            PopupMenuItem::new(
                CMD_TOGGLE_MASK,
                if is_revealed {
                    tr(lang, "MenuToggleMaskHide")
                } else {
                    tr(lang, "MenuToggleMaskShow")
                },
            )
            .icon(IconKind::Eye),
        ));
    }

    entries.push(PopupMenuEntry::Separator);
    entries.push(PopupMenuEntry::Item(
        PopupMenuItem::new(
            CMD_TOGGLE_QUEUE,
            if in_queue {
                tr(lang, "MenuDequeue")
            } else {
                tr(lang, "MenuEnqueue")
            },
        )
        .icon(IconKind::LayersPlus)
        .checked(in_queue),
    ));
    entries.push(PopupMenuEntry::Item(
        PopupMenuItem::new(
            CMD_TOGGLE_PIN,
            if item.is_pinned {
                tr(lang, "MenuUnpin")
            } else {
                tr(lang, "MenuPin")
            },
        )
        .icon(IconKind::Pin)
        .checked(item.is_pinned),
    ));
    entries.push(PopupMenuEntry::Item(
        PopupMenuItem::new(CMD_SAVE_TO_SNIPPETS, tr(lang, "MenuSaveToSnippets"))
            .icon(IconKind::Star),
    ));
    if !item.is_image() && !item.is_file() {
        entries.push(PopupMenuEntry::Item(
            PopupMenuItem::new(CMD_SHOW_QR, tr(lang, "MenuShowQrCode")).icon(IconKind::QrCode),
        ));
    }

    // Tag assignment submenu
    let tag_sub = build_tag_assign_entries(lang, item, tags);
    entries.push(PopupMenuEntry::Item(
        PopupMenuItem::new(0, tr(lang, "TagAssignBtnTip"))
            .icon(IconKind::Tag)
            .submenu(tag_sub),
    ));

    entries.push(PopupMenuEntry::Separator);
    entries.push(PopupMenuEntry::Item(
        PopupMenuItem::new(CMD_DELETE, tr(lang, "MenuDelete"))
            .icon(IconKind::Trash)
            .danger(true),
    ));

    entries
}

fn build_tag_assign_entries(
    lang: &str,
    item: &ClipboardItem,
    tags: &[CustomTagItem],
) -> Vec<PopupMenuEntry> {
    let mut sub: Vec<PopupMenuEntry> = Vec::new();
    for (idx, t) in tags.iter().enumerate() {
        let is_cur = item.custom_tag == t.tag_name;
        sub.push(PopupMenuEntry::Item(
            PopupMenuItem::new(CMD_TAG_BASE + idx as u32, &t.tag_name)
                .icon(IconKind::Tag)
                .checked(is_cur),
        ));
    }
    if item.has_custom_tag() {
        if !sub.is_empty() {
            sub.push(PopupMenuEntry::Separator);
        }
        sub.push(PopupMenuEntry::Item(
            PopupMenuItem::new(CMD_CLEAR_TAG, tr_fmt1(lang, "TagRemoveItem", &item.custom_tag))
                .icon(IconKind::Close)
                .danger(true),
        ));
    }
    if !sub.is_empty() {
        sub.push(PopupMenuEntry::Separator);
    }
    sub.push(PopupMenuEntry::Item(
        PopupMenuItem::new(CMD_NEW_TAG, tr(lang, "TagCreateNewMenu")).icon(IconKind::Plus),
    ));
    sub
}

pub fn show_card_context_menu(
    gfx: &GfxContext,
    st: &AppState,
    lang: &str,
    item: &ClipboardItem,
    tags: &[CustomTagItem],
    in_queue: bool,
    auto_mask: bool,
    is_revealed: bool,
) -> Option<CardMenuChoice> {
    // Snapshot tag names by value BEFORE entering the modal Win32 message loop so no re-entrant
    // state refresh can ever invalidate the `tags` slice across the popup lifetime!
    let tag_names: Vec<String> = tags.iter().map(|t| t.tag_name.clone()).collect();
    let entries = build_card_context_menu(lang, item, tags, in_queue, auto_mask, is_revealed);
    let cmd = show_themed_popup_menu(gfx, st, None, entries, PopupPlacement::CursorStandard)?;

    match cmd {
        CMD_COPY => Some(CardMenuChoice::Copy),
        CMD_PASTE_PLAIN => Some(CardMenuChoice::PastePlain),
        CMD_EDIT => Some(CardMenuChoice::Edit),
        CMD_RENAME => Some(CardMenuChoice::Rename),
        CMD_OPEN_URL => Some(CardMenuChoice::OpenUrl),
        CMD_OPEN_FILE => Some(CardMenuChoice::OpenFile),
        CMD_REVEAL_FILE => Some(CardMenuChoice::RevealInExplorer),
        CMD_COPY_FILE_PATH => Some(CardMenuChoice::CopyFilePath),
        CMD_FORMAT_JSON => Some(CardMenuChoice::FormatJson),
        CMD_TF_CLEAN_URL => Some(CardMenuChoice::Transform(TextTransformKind::CleanUrlTracking)),
        CMD_TF_MERGE_PDF => Some(CardMenuChoice::Transform(TextTransformKind::MergePdfLines)),
        CMD_TF_DEDUP_LINES => Some(CardMenuChoice::Transform(TextTransformKind::DedupLines)),
        CMD_TF_SORT_LINES => Some(CardMenuChoice::Transform(TextTransformKind::SortLines)),
        CMD_TF_TIMESTAMP => Some(CardMenuChoice::Transform(TextTransformKind::ConvertTimestamp)),
        CMD_TF_URL_CODEC => Some(CardMenuChoice::Transform(TextTransformKind::UrlEncodeDecode)),
        CMD_TF_BASE64 => Some(CardMenuChoice::Transform(TextTransformKind::Base64EncodeDecode)),
        CMD_TF_MD_EXCEL => Some(CardMenuChoice::Transform(
            TextTransformKind::MarkdownExcelTable,
        )),
        CMD_TF_COLOR_HEX => Some(CardMenuChoice::Transform(TextTransformKind::ColorToHex)),
        CMD_TF_COLOR_RGB => Some(CardMenuChoice::Transform(TextTransformKind::ColorToRgb)),
        CMD_TF_COLOR_HSL => Some(CardMenuChoice::Transform(TextTransformKind::ColorToHsl)),
        CMD_PIN_SCREEN => Some(CardMenuChoice::PinScreen),
        CMD_OCR => Some(CardMenuChoice::ExtractOcr),
        CMD_TOGGLE_MASK => Some(CardMenuChoice::ToggleMask),
        CMD_TOGGLE_QUEUE => Some(CardMenuChoice::ToggleQueue),
        CMD_TOGGLE_PIN => Some(CardMenuChoice::TogglePin),
        CMD_SAVE_TO_SNIPPETS => Some(CardMenuChoice::SaveToSnippets),
        CMD_SHOW_QR => Some(CardMenuChoice::ShowQrCode),
        CMD_CLEAR_TAG => Some(CardMenuChoice::ClearTag),
        CMD_NEW_TAG => Some(CardMenuChoice::CreateNewTag),
        CMD_DELETE => Some(CardMenuChoice::Delete),
        n if n >= CMD_TAG_BASE => {
            let idx = (n - CMD_TAG_BASE) as usize;
            tag_names.get(idx).cloned().map(CardMenuChoice::AssignTag)
        }
        _ => None,
    }
}

pub fn show_tag_assign_menu(
    gfx: &GfxContext,
    st: &AppState,
    lang: &str,
    item: &ClipboardItem,
    tags: &[CustomTagItem],
) -> Option<CardMenuChoice> {
    let tag_names: Vec<String> = tags.iter().map(|t| t.tag_name.clone()).collect();
    let entries = build_tag_assign_entries(lang, item, tags);
    let cmd = show_themed_popup_menu(gfx, st, None, entries, PopupPlacement::CursorStandard)?;
    match cmd {
        CMD_CLEAR_TAG => Some(CardMenuChoice::ClearTag),
        CMD_NEW_TAG => Some(CardMenuChoice::CreateNewTag),
        n if n >= CMD_TAG_BASE => {
            let idx = (n - CMD_TAG_BASE) as usize;
            tag_names.get(idx).cloned().map(CardMenuChoice::AssignTag)
        }
        _ => None,
    }
}

/// Themed Direct2D popup menu triggered by the Tag filter icon on Minimal Mode's left rail.
/// Respects user-renamed built-in category labels AND includes all user-created custom categories!
pub fn show_minimal_tag_filter_menu(
    gfx: &GfxContext,
    st: &AppState,
    lang: &str,
    active_cat: &str,
    tags: &[CustomTagItem],
) -> Option<String> {
    const M_ALL: u32 = 4001;
    const M_PINNED: u32 = 4002;
    const M_CODE: u32 = 4003;
    const M_LINK: u32 = 4004;
    const M_TEXT: u32 = 4005;
    const M_IMAGE: u32 = 4006;
    const M_FILE: u32 = 4007;
    const M_COLOR: u32 = 4008;
    const M_CUSTOM_BASE: u32 = 4100;
    const M_TAG_BASE: u32 = 4400;
    const M_MANAGE_CATS: u32 = 4799;

    let s = &st.settings_mgr.settings;
    let label_or = |id: &str, fallback_key: &str| -> String {
        s.resolve_category_label(lang, id)
            .unwrap_or_else(|| tr(lang, fallback_key).to_string())
    };

    let mut entries = vec![
        PopupMenuEntry::Item(
            PopupMenuItem::new(M_ALL, label_or("all", "MinimalTagMenuAll"))
                .icon(IconKind::Clipboard)
                .checked(active_cat == "all"),
        ),
        PopupMenuEntry::Item(
            PopupMenuItem::new(M_PINNED, label_or("pinned", "MinimalTagMenuPinned"))
                .icon(IconKind::Pin)
                .checked(active_cat == "pinned"),
        ),
        PopupMenuEntry::Item(
            PopupMenuItem::new(M_CODE, label_or("code", "MinimalTagMenuCode"))
                .icon(IconKind::Code)
                .checked(active_cat == "code"),
        ),
        PopupMenuEntry::Item(
            PopupMenuItem::new(M_LINK, label_or("link", "MinimalTagMenuLink"))
                .icon(IconKind::Link)
                .checked(active_cat == "link"),
        ),
        PopupMenuEntry::Item(
            PopupMenuItem::new(M_TEXT, label_or("text", "SidebarFilterText"))
                .icon(IconKind::Note)
                .checked(active_cat == "text"),
        ),
        PopupMenuEntry::Item(
            PopupMenuItem::new(M_IMAGE, label_or("image", "SidebarFilterImage"))
                .icon(IconKind::Image)
                .checked(active_cat == "image"),
        ),
        PopupMenuEntry::Item(
            PopupMenuItem::new(M_FILE, label_or("file", "SidebarFilterFile"))
                .icon(IconKind::Folder)
                .checked(active_cat == "file"),
        ),
        PopupMenuEntry::Item(
            PopupMenuItem::new(M_COLOR, tr(lang, "MinimalTagMenuColor"))
                .icon(IconKind::Sparkles)
                .checked(active_cat == "color"),
        ),
    ];

    // Snapshot category & tag keys BEFORE entering the modal popup message loop so async state
    // mutations during menu display can never shift index mapping!
    let mut custom_keys: Vec<String> = Vec::with_capacity(s.custom_categories.len());
    if !s.custom_categories.is_empty() {
        entries.push(PopupMenuEntry::Separator);
        for (i, cc) in s.custom_categories.iter().enumerate() {
            let key = cc.category_key();
            entries.push(PopupMenuEntry::Item(
                PopupMenuItem::new(M_CUSTOM_BASE + i as u32, cc.name.clone())
                    .icon(IconKind::Sparkles)
                    .checked(active_cat == key),
            ));
            custom_keys.push(key);
        }
    }

    let mut tag_keys: Vec<String> = Vec::with_capacity(tags.len());
    if !tags.is_empty() {
        entries.push(PopupMenuEntry::Separator);
        for (i, tag) in tags.iter().enumerate() {
            let key = format!("tag:{}", tag.tag_name);
            let label = if tag.tag_icon.trim().is_empty() {
                format!("# {}", tag.tag_name)
            } else {
                format!("{} {}", tag.tag_icon.trim(), tag.tag_name)
            };
            entries.push(PopupMenuEntry::Item(
                PopupMenuItem::new(M_TAG_BASE + i as u32, label)
                    .icon(IconKind::Tag)
                    .checked(active_cat == key),
            ));
            tag_keys.push(key);
        }
    }

    entries.push(PopupMenuEntry::Separator);
    entries.push(PopupMenuEntry::Item(
        PopupMenuItem::new(M_MANAGE_CATS, tr(lang, "MinimalMenuManageCats")).icon(IconKind::Edit),
    ));

    let cmd = show_themed_popup_menu(gfx, st, None, entries, PopupPlacement::CursorStandard)?;
    match cmd {
        M_MANAGE_CATS => Some("__manage_categories__".to_string()),
        M_ALL => Some("all".to_string()),
        M_PINNED => Some("pinned".to_string()),
        M_CODE => Some("code".to_string()),
        M_LINK => Some("link".to_string()),
        M_TEXT => Some("text".to_string()),
        M_IMAGE => Some("image".to_string()),
        M_FILE => Some("file".to_string()),
        M_COLOR => Some("color".to_string()),
        n if (M_CUSTOM_BASE..M_TAG_BASE).contains(&n) => {
            let idx = (n - M_CUSTOM_BASE) as usize;
            custom_keys.get(idx).cloned()
        }
        n if n >= M_TAG_BASE => {
            let idx = (n - M_TAG_BASE) as usize;
            tag_keys.get(idx).cloned()
        }
        _ => None,
    }
}

/// Themed Direct2D popup menu triggered by the `⋯` More button at the bottom of Minimal Mode's
/// left rail: exposes every user-selected quick action tool plus 1-click Settings and direct
/// category/toolbar customization without cluttering the rail itself.
pub fn show_minimal_quick_tools_menu(
    gfx: &GfxContext,
    st: &AppState,
    lang: &str,
) -> Option<crate::state::UiAction> {
    const M_TOOL_BASE: u32 = 4800;
    const M_OPEN_SETTINGS: u32 = 4997;
    const M_MANAGE_CATS: u32 = 4998;
    const M_MANAGE_TOOLS: u32 = 4999;

    let mut actions: Vec<crate::state::UiAction> = Vec::new();
    let mut entries: Vec<PopupMenuEntry> = Vec::new();
    for id in &st.settings_mgr.settings.search_toolbar_buttons {
        if id == "density" {
            // Card density applies only to Standard view; skip it inside Minimal Stream Mode's menu
            continue;
        }
        if let Some((icon, active, action)) = crate::sidebar_view::toolbar_button_meta(st, id) {
            let idx = actions.len() as u32;
            let lbl = crate::sidebar_view::toolbar_button_label(lang, id);
            entries.push(PopupMenuEntry::Item(
                PopupMenuItem::new(M_TOOL_BASE + idx, lbl)
                    .icon(icon)
                    .checked(active),
            ));
            actions.push(action);
        }
    }
    if !entries.is_empty() {
        entries.push(PopupMenuEntry::Separator);
    }
    let in_settings = matches!(
        st.sidebar_view,
        crate::state::SidebarView::Settings | crate::state::SidebarView::Hotkeys
    );
    entries.push(PopupMenuEntry::Item(
        PopupMenuItem::new(
            M_OPEN_SETTINGS,
            tr(
                lang,
                if in_settings {
                    "MinimalMenuBackToClip"
                } else {
                    "MinimalMenuSettings"
                },
            ),
        )
        .icon(if in_settings {
            IconKind::Back
        } else {
            IconKind::Settings
        }),
    ));
    entries.push(PopupMenuEntry::Separator);
    entries.push(PopupMenuEntry::Item(
        PopupMenuItem::new(M_MANAGE_CATS, tr(lang, "MinimalMenuManageCats")).icon(IconKind::Edit),
    ));
    entries.push(PopupMenuEntry::Item(
        PopupMenuItem::new(M_MANAGE_TOOLS, tr(lang, "MinimalMenuManageTools")).icon(IconKind::Sparkles),
    ));

    let cmd = show_themed_popup_menu(gfx, st, None, entries, PopupPlacement::CursorStandard)?;
    match cmd {
        M_OPEN_SETTINGS => Some(if in_settings {
            crate::state::UiAction::CloseSettings
        } else {
            crate::state::UiAction::OpenSettings
        }),
        M_MANAGE_CATS => Some(crate::state::UiAction::OpenManageCategoriesOverlay),
        M_MANAGE_TOOLS => Some(crate::state::UiAction::OpenManageToolbarButtonsOverlay),
        _ => {
            let idx = cmd.checked_sub(M_TOOL_BASE)? as usize;
            actions.into_iter().nth(idx)
        }
    }
}

pub fn show_snippet_context_menu(
    gfx: &GfxContext,
    st: &AppState,
    lang: &str,
    snippet: &SnippetItem,
    auto_mask: bool,
    is_revealed: bool,
) -> Option<SnippetMenuChoice> {
    const S_PASTE: u32 = 3001;
    const S_COPY: u32 = 3002;
    const S_EDIT: u32 = 3003;
    const S_PIN: u32 = 3004;
    const S_UP: u32 = 3005;
    const S_DOWN: u32 = 3006;
    const S_QUEUE: u32 = 3007;
    const S_DEL: u32 = 3008;
    const S_QR: u32 = 3009;
    const S_PIN_SCREEN: u32 = 3010;
    const S_TOGGLE_REVEAL: u32 = 3011;
    const S_TOGGLE_SENSITIVE: u32 = 3012;

    let is_plain_text_snip = !snippet.is_image() && !snippet.is_file() && !snippet.is_queue_group();
    let has_mask = is_plain_text_snip
        && (snippet.is_sensitive || (auto_mask && contains_sensitive_data(&snippet.content)));

    let mut entries = vec![
        PopupMenuEntry::Item(
            PopupMenuItem::new(S_PASTE, tr(lang, "MenuSnippetPaste")).icon(IconKind::Clipboard),
        ),
        PopupMenuEntry::Item(
            PopupMenuItem::new(S_COPY, tr(lang, "MenuSnippetCopy")).icon(IconKind::Copy),
        ),
        PopupMenuEntry::Item(
            PopupMenuItem::new(S_EDIT, tr(lang, "MenuSnippetEdit")).icon(IconKind::Edit),
        ),
    ];
    if has_mask {
        entries.push(PopupMenuEntry::Item(
            PopupMenuItem::new(
                S_TOGGLE_REVEAL,
                if is_revealed {
                    tr(lang, "MenuSnippetHide")
                } else {
                    tr(lang, "MenuSnippetReveal")
                },
            )
            .icon(IconKind::Eye),
        ));
    }
    if is_plain_text_snip {
        entries.push(PopupMenuEntry::Item(
            PopupMenuItem::new(
                S_TOGGLE_SENSITIVE,
                if snippet.is_sensitive {
                    tr(lang, "MenuSnippetDisableMask")
                } else {
                    tr(lang, "MenuSnippetEnableMask")
                },
            )
            .icon(IconKind::Eye)
            .checked(snippet.is_sensitive),
        ));
    }
    entries.extend([
        PopupMenuEntry::Separator,
        PopupMenuEntry::Item(
            PopupMenuItem::new(
                S_PIN,
                if snippet.is_pinned {
                    tr(lang, "MenuSnippetUnpin")
                } else {
                    tr(lang, "MenuSnippetPin")
                },
            )
            .icon(IconKind::Pin)
            .checked(snippet.is_pinned),
        ),
        PopupMenuEntry::Item(
            PopupMenuItem::new(S_UP, tr(lang, "MenuSnippetMoveUp")).icon(IconKind::ArrowUp),
        ),
        PopupMenuEntry::Item(
            PopupMenuItem::new(S_DOWN, tr(lang, "MenuSnippetMoveDown")).icon(IconKind::ArrowDown),
        ),
        PopupMenuEntry::Item(
            PopupMenuItem::new(S_QUEUE, tr(lang, "MenuSnippetEnqueue")).icon(IconKind::LayersPlus),
        ),
    ]);
    if !snippet.is_file() {
        entries.push(PopupMenuEntry::Item(
            PopupMenuItem::new(S_PIN_SCREEN, tr(lang, "MenuPinScreen"))
                .icon(IconKind::PinScreen),
        ));
    }
    if !snippet.is_image() && !snippet.is_file() {
        entries.push(PopupMenuEntry::Item(
            PopupMenuItem::new(S_QR, tr(lang, "MenuShowQrCode")).icon(IconKind::QrCode),
        ));
    }
    entries.push(PopupMenuEntry::Separator);
    entries.push(PopupMenuEntry::Item(
        PopupMenuItem::new(S_DEL, tr(lang, "MenuSnippetDelete"))
            .icon(IconKind::Trash)
            .danger(true),
    ));

    let cmd = show_themed_popup_menu(gfx, st, None, entries, PopupPlacement::CursorStandard)?;
    match cmd {
        S_PASTE => Some(SnippetMenuChoice::Paste),
        S_COPY => Some(SnippetMenuChoice::Copy),
        S_EDIT => Some(SnippetMenuChoice::Edit),
        S_TOGGLE_REVEAL => Some(SnippetMenuChoice::ToggleReveal),
        S_TOGGLE_SENSITIVE => Some(SnippetMenuChoice::ToggleSensitive),
        S_PIN_SCREEN => Some(SnippetMenuChoice::PinScreen),
        S_PIN => Some(SnippetMenuChoice::TogglePin),
        S_UP => Some(SnippetMenuChoice::MoveUp),
        S_DOWN => Some(SnippetMenuChoice::MoveDown),
        S_QUEUE => Some(SnippetMenuChoice::Enqueue),
        S_QR => Some(SnippetMenuChoice::ShowQrCode),
        S_DEL => Some(SnippetMenuChoice::Delete),
        _ => None,
    }
}

pub fn show_tag_delete_menu(gfx: &GfxContext, st: &AppState, lang: &str, tag_name: &str) -> bool {
    let entries = vec![PopupMenuEntry::Item(
        PopupMenuItem::new(1, tr_fmt1(lang, "TagDeleteMenu", tag_name))
            .icon(IconKind::Trash)
            .danger(true),
    )];
    show_themed_popup_menu(gfx, st, None, entries, PopupPlacement::CursorStandard) == Some(1)
}

pub fn confirm_dialog(hwnd: HWND, title: &str, msg: &str) -> bool {
    unsafe {
        let t = to_wide(title);
        let m = to_wide(msg);
        let mut flags = MB_YESNO | MB_ICONQUESTION;
        if hwnd.0.is_null() {
            flags |= MB_SETFOREGROUND | MB_TOPMOST;
        }
        MessageBoxW(hwnd, PCWSTR(m.as_ptr()), PCWSTR(t.as_ptr()), flags) == IDYES
    }
}

unsafe fn pwstr_to_pathbuf(ps: PWSTR) -> Option<PathBuf> {
    if ps.is_null() {
        return None;
    }
    let mut len = 0usize;
    while *ps.0.add(len) != 0 {
        len += 1;
    }
    let s = String::from_utf16_lossy(std::slice::from_raw_parts(ps.0, len));
    CoTaskMemFree(Some(ps.0 as *const _));
    Some(PathBuf::from(s))
}

/// Restores the process Current Working Directory and unloads idle Shell preview/thumbnail COM
/// extensions after any Windows File Open/Save dialog closes so CopyBox NEVER holds a directory
/// or file handle blocking deletion in File Explorer.
struct DialogHandleCleanupGuard {
    saved_cwd: Option<PathBuf>,
}

impl DialogHandleCleanupGuard {
    fn enter() -> Self {
        Self {
            saved_cwd: std::env::current_dir().ok(),
        }
    }
}

impl Drop for DialogHandleCleanupGuard {
    fn drop(&mut self) {
        if let Some(ref dir) = self.saved_cwd {
            let _ = std::env::set_current_dir(dir);
        }
        unsafe {
            CoFreeUnusedLibraries();
        }
    }
}

pub fn pick_folder(hwnd: HWND) -> Option<PathBuf> {
    let _guard = DialogHandleCleanupGuard::enter();
    unsafe {
        let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL).ok()?;
        let opts = dlg.GetOptions().ok()?;
        dlg.SetOptions(
            opts | FOS_PICKFOLDERS
                | FOS_FORCEFILESYSTEM
                | FOS_PATHMUSTEXIST
                | FOS_NOCHANGEDIR
                | FOS_DONTADDTORECENT,
        )
        .ok()?;
        dlg.Show(hwnd).ok()?;
        let item = dlg.GetResult().ok()?;
        let ps = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let res = pwstr_to_pathbuf(ps);
        drop(item);
        drop(dlg);
        res
    }
}

pub fn pick_open_file(hwnd: HWND, filter_name: &str, filter_spec: &str) -> Option<PathBuf> {
    pick_open_file_with_dir(hwnd, filter_name, filter_spec, None)
}

pub fn pick_open_file_with_dir(
    hwnd: HWND,
    filter_name: &str,
    filter_spec: &str,
    initial_dir: Option<&Path>,
) -> Option<PathBuf> {
    let _guard = DialogHandleCleanupGuard::enter();
    unsafe {
        let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL).ok()?;
        let opts = dlg.GetOptions().ok()?;
        dlg.SetOptions(
            opts | FOS_FORCEFILESYSTEM
                | FOS_PATHMUSTEXIST
                | FOS_NOCHANGEDIR
                | FOS_DONTADDTORECENT,
        )
        .ok()?;
        let n = to_wide(filter_name);
        let s = to_wide(filter_spec);
        let filters = [COMDLG_FILTERSPEC {
            pszName: PCWSTR(n.as_ptr()),
            pszSpec: PCWSTR(s.as_ptr()),
        }];
        let _ = dlg.SetFileTypes(&filters);
        if let Some(dir) = initial_dir.filter(|d| d.is_dir()) {
            let dir_w = to_wide(&dir.to_string_lossy());
            if let Ok(folder) =
                SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(dir_w.as_ptr()), None)
            {
                let _ = dlg.SetFolder(&folder);
            }
        }
        dlg.Show(hwnd).ok()?;
        let item = dlg.GetResult().ok()?;
        let ps = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let res = pwstr_to_pathbuf(ps);
        drop(item);
        drop(dlg);
        res
    }
}

pub fn pick_save_file(
    hwnd: HWND,
    default_name: &str,
    filter_name: &str,
    filter_spec: &str,
) -> Option<PathBuf> {
    let _guard = DialogHandleCleanupGuard::enter();
    unsafe {
        let dlg: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_ALL).ok()?;
        let opts = dlg.GetOptions().ok()?;
        dlg.SetOptions(
            opts | FOS_FORCEFILESYSTEM
                | FOS_OVERWRITEPROMPT
                | FOS_NOCHANGEDIR
                | FOS_DONTADDTORECENT,
        )
        .ok()?;
        let n = to_wide(filter_name);
        let s = to_wide(filter_spec);
        let filters = [COMDLG_FILTERSPEC {
            pszName: PCWSTR(n.as_ptr()),
            pszSpec: PCWSTR(s.as_ptr()),
        }];
        let _ = dlg.SetFileTypes(&filters);
        let def = to_wide(default_name);
        let _ = dlg.SetFileName(PCWSTR(def.as_ptr()));
        dlg.Show(hwnd).ok()?;
        let item = dlg.GetResult().ok()?;
        let ps = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let res = pwstr_to_pathbuf(ps);
        drop(item);
        drop(dlg);
        res
    }
}
