use std::path::PathBuf;

use copybox_core::card_meta::analyze_card_meta;
use copybox_core::i18n::{tr, tr_fmt1};
use copybox_core::models::{ClipboardItem, CustomTagItem};
use copybox_core::sensitive::inspect_and_mask;
use copybox_core::text_transform::{
    convert_markdown_excel_table, convert_timestamp, text_contains_http_url, TextTransformKind,
};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FileOpenDialog, FileSaveDialog, IFileOpenDialog, IFileSaveDialog, FOS_FORCEFILESYSTEM,
    FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, MessageBoxW, SetForegroundWindow,
    TrackPopupMenuEx, IDYES, MB_ICONQUESTION, MB_YESNO, MF_POPUP, MF_SEPARATOR, MF_STRING,
    TPM_LEFTALIGN, TPM_RETURNCMD, TPM_TOPALIGN,
};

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
    AssignTag(String),
    ClearTag,
    CreateNewTag,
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

pub fn show_card_context_menu(
    hwnd: HWND,
    lang: &str,
    item: &ClipboardItem,
    tags: &[CustomTagItem],
    in_queue: bool,
    auto_mask: bool,
    is_revealed: bool,
) -> Option<CardMenuChoice> {
    unsafe {
        let hmenu = CreatePopupMenu().ok()?;
        let add = |id: u32, text: &str| {
            let w = to_wide(text);
            let _ = AppendMenuW(hmenu, MF_STRING, id as usize, PCWSTR(w.as_ptr()));
        };
        let sep = || {
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
        };

        let meta = analyze_card_meta(&item.content, item.is_image(), item.is_file());
        let is_sens = !item.is_image()
            && !item.is_file()
            && auto_mask
            && inspect_and_mask(&item.content).is_sensitive;

        add(CMD_COPY, tr(lang, "MenuCopy"));
        if !item.is_image() && !item.is_file() {
            add(CMD_PASTE_PLAIN, tr(lang, "MenuPastePlainText"));
            add(CMD_EDIT, tr(lang, "MenuEditCard"));
        }
        add(CMD_RENAME, tr(lang, "MenuRenameCard"));
        if item.is_file() {
            add(CMD_COPY_FILE_PATH, tr(lang, "MenuCopyFilePath"));
            add(CMD_OPEN_FILE, tr(lang, "MenuOpenFile"));
            add(CMD_REVEAL_FILE, tr(lang, "MenuRevealInExplorer"));
        }
        if meta.extracted_url.is_some() {
            add(CMD_OPEN_URL, tr(lang, "MenuOpenUrl"));
        }
        if meta.is_json {
            add(CMD_FORMAT_JSON, tr(lang, "MenuFormatJson"));
        }
        if !item.is_image() && !item.is_file() {
            if let Ok(tf_sub) = CreatePopupMenu() {
                let add_tf = |id: u32, text: &str| {
                    let w = to_wide(text);
                    let _ = AppendMenuW(tf_sub, MF_STRING, id as usize, PCWSTR(w.as_ptr()));
                };
                let sep_tf = || {
                    let _ = AppendMenuW(tf_sub, MF_SEPARATOR, 0, PCWSTR::null());
                };

                let has_url = text_contains_http_url(&item.content);
                let has_nl = item.content.contains('\n');
                let has_ts = convert_timestamp(&item.content).is_some();
                let has_tbl = convert_markdown_excel_table(&item.content).is_some();
                let has_color = meta.color_swatch.is_some();

                let mut added_top = false;
                if has_url {
                    add_tf(CMD_TF_CLEAN_URL, tr(lang, "TransformCleanUrl"));
                    added_top = true;
                }
                if has_color {
                    add_tf(CMD_TF_COLOR_HEX, tr(lang, "TransformColorHex"));
                    add_tf(CMD_TF_COLOR_RGB, tr(lang, "TransformColorRgb"));
                    add_tf(CMD_TF_COLOR_HSL, tr(lang, "TransformColorHsl"));
                    added_top = true;
                }
                if has_ts {
                    add_tf(CMD_TF_TIMESTAMP, tr(lang, "TransformTimestamp"));
                    added_top = true;
                }
                if has_tbl {
                    add_tf(CMD_TF_MD_EXCEL, tr(lang, "TransformMdExcel"));
                    added_top = true;
                }
                if has_nl {
                    add_tf(CMD_TF_MERGE_PDF, tr(lang, "TransformMergePdf"));
                    add_tf(CMD_TF_DEDUP_LINES, tr(lang, "TransformDedupLines"));
                    add_tf(CMD_TF_SORT_LINES, tr(lang, "TransformSortLines"));
                    added_top = true;
                }
                if added_top {
                    sep_tf();
                }
                if !has_url {
                    add_tf(CMD_TF_CLEAN_URL, tr(lang, "TransformCleanUrl"));
                }
                if !has_nl {
                    add_tf(CMD_TF_MERGE_PDF, tr(lang, "TransformMergePdf"));
                }
                add_tf(CMD_TF_URL_CODEC, tr(lang, "TransformUrlCodec"));
                add_tf(CMD_TF_BASE64, tr(lang, "TransformBase64"));
                if !has_ts {
                    add_tf(CMD_TF_TIMESTAMP, tr(lang, "TransformTimestamp"));
                }
                if !has_tbl {
                    add_tf(CMD_TF_MD_EXCEL, tr(lang, "TransformMdExcel"));
                }

                let tf_title = to_wide(tr(lang, "MenuTransformSub"));
                let _ = AppendMenuW(
                    hmenu,
                    MF_POPUP,
                    tf_sub.0 as usize,
                    PCWSTR(tf_title.as_ptr()),
                );
            }
        }
        if item.is_image() {
            add(CMD_PIN_SCREEN, tr(lang, "MenuPinScreen"));
            add(CMD_OCR, tr(lang, "OcrExtractBtn"));
        }
        if is_sens {
            add(
                CMD_TOGGLE_MASK,
                if is_revealed {
                    tr(lang, "MenuToggleMaskHide")
                } else {
                    tr(lang, "MenuToggleMaskShow")
                },
            );
        }

        sep();
        add(
            CMD_TOGGLE_QUEUE,
            if in_queue {
                tr(lang, "MenuDequeue")
            } else {
                tr(lang, "MenuEnqueue")
            },
        );
        add(
            CMD_TOGGLE_PIN,
            if item.is_pinned {
                tr(lang, "MenuUnpin")
            } else {
                tr(lang, "MenuPin")
            },
        );

        // Tag submenu
        if let Ok(sub) = CreatePopupMenu() {
            for (idx, t) in tags.iter().enumerate() {
                let mark = if item.custom_tag == t.tag_name { "✓ " } else { "" };
                let label = to_wide(&format!("{mark}{}", t.tag_name));
                let _ = AppendMenuW(
                    sub,
                    MF_STRING,
                    (CMD_TAG_BASE + idx as u32) as usize,
                    PCWSTR(label.as_ptr()),
                );
            }
            if item.has_custom_tag() {
                let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR::null());
                let rm = to_wide(&tr_fmt1(lang, "TagRemoveItem", &item.custom_tag));
                let _ = AppendMenuW(sub, MF_STRING, CMD_CLEAR_TAG as usize, PCWSTR(rm.as_ptr()));
            }
            let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR::null());
            let nw = to_wide(tr(lang, "TagCreateNewMenu"));
            let _ = AppendMenuW(sub, MF_STRING, CMD_NEW_TAG as usize, PCWSTR(nw.as_ptr()));

            let sub_title = to_wide(tr(lang, "TagAssignBtnTip"));
            let _ = AppendMenuW(
                hmenu,
                MF_POPUP,
                sub.0 as usize,
                PCWSTR(sub_title.as_ptr()),
            );
        }

        sep();
        add(CMD_DELETE, tr(lang, "MenuDelete"));

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenuEx(
            hmenu,
            (TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RETURNCMD).0,
            pt.x,
            pt.y,
            hwnd,
            None,
        )
        .0 as u32;
        let _ = DestroyMenu(hmenu);

        match cmd {
            0 => None,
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
            CMD_TF_MD_EXCEL => Some(CardMenuChoice::Transform(TextTransformKind::MarkdownExcelTable)),
            CMD_TF_COLOR_HEX => Some(CardMenuChoice::Transform(TextTransformKind::ColorToHex)),
            CMD_TF_COLOR_RGB => Some(CardMenuChoice::Transform(TextTransformKind::ColorToRgb)),
            CMD_TF_COLOR_HSL => Some(CardMenuChoice::Transform(TextTransformKind::ColorToHsl)),
            CMD_PIN_SCREEN => Some(CardMenuChoice::PinScreen),
            CMD_OCR => Some(CardMenuChoice::ExtractOcr),
            CMD_TOGGLE_MASK => Some(CardMenuChoice::ToggleMask),
            CMD_TOGGLE_QUEUE => Some(CardMenuChoice::ToggleQueue),
            CMD_TOGGLE_PIN => Some(CardMenuChoice::TogglePin),
            CMD_CLEAR_TAG => Some(CardMenuChoice::ClearTag),
            CMD_NEW_TAG => Some(CardMenuChoice::CreateNewTag),
            CMD_DELETE => Some(CardMenuChoice::Delete),
            n if n >= CMD_TAG_BASE => {
                let idx = (n - CMD_TAG_BASE) as usize;
                tags.get(idx).map(|t| CardMenuChoice::AssignTag(t.tag_name.clone()))
            }
            _ => None,
        }
    }
}

pub fn show_tag_assign_menu(
    hwnd: HWND,
    lang: &str,
    item: &ClipboardItem,
    tags: &[CustomTagItem],
) -> Option<CardMenuChoice> {
    unsafe {
        let hmenu = CreatePopupMenu().ok()?;
        for (idx, t) in tags.iter().enumerate() {
            let mark = if item.custom_tag == t.tag_name { "✓ " } else { "" };
            let label = to_wide(&format!("{mark}{}", t.tag_name));
            let _ = AppendMenuW(
                hmenu,
                MF_STRING,
                (CMD_TAG_BASE + idx as u32) as usize,
                PCWSTR(label.as_ptr()),
            );
        }
        if item.has_custom_tag() {
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
            let rm = to_wide(&tr_fmt1(lang, "TagRemoveItem", &item.custom_tag));
            let _ = AppendMenuW(hmenu, MF_STRING, CMD_CLEAR_TAG as usize, PCWSTR(rm.as_ptr()));
        }
        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
        let nw = to_wide(tr(lang, "TagCreateNewMenu"));
        let _ = AppendMenuW(hmenu, MF_STRING, CMD_NEW_TAG as usize, PCWSTR(nw.as_ptr()));

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenuEx(
            hmenu,
            (TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RETURNCMD).0,
            pt.x,
            pt.y,
            hwnd,
            None,
        )
        .0 as u32;
        let _ = DestroyMenu(hmenu);

        match cmd {
            0 => None,
            CMD_CLEAR_TAG => Some(CardMenuChoice::ClearTag),
            CMD_NEW_TAG => Some(CardMenuChoice::CreateNewTag),
            n if n >= CMD_TAG_BASE => {
                let idx = (n - CMD_TAG_BASE) as usize;
                tags.get(idx).map(|t| CardMenuChoice::AssignTag(t.tag_name.clone()))
            }
            _ => None,
        }
    }
}

pub fn show_tag_delete_menu(hwnd: HWND, lang: &str, tag_name: &str) -> bool {
    unsafe {
        let Ok(hmenu) = CreatePopupMenu() else {
            return false;
        };
        let label = to_wide(&tr_fmt1(lang, "TagDeleteMenu", tag_name));
        let _ = AppendMenuW(hmenu, MF_STRING, 1, PCWSTR(label.as_ptr()));
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenuEx(
            hmenu,
            (TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RETURNCMD).0,
            pt.x,
            pt.y,
            hwnd,
            None,
        )
        .0 as u32;
        let _ = DestroyMenu(hmenu);
        cmd == 1
    }
}

pub fn confirm_dialog(hwnd: HWND, title: &str, msg: &str) -> bool {
    unsafe {
        let t = to_wide(title);
        let m = to_wide(msg);
        MessageBoxW(
            hwnd,
            PCWSTR(m.as_ptr()),
            PCWSTR(t.as_ptr()),
            MB_YESNO | MB_ICONQUESTION,
        ) == IDYES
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

pub fn pick_folder(hwnd: HWND) -> Option<PathBuf> {
    unsafe {
        let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL).ok()?;
        let opts = dlg.GetOptions().ok()?;
        dlg.SetOptions(opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST)
            .ok()?;
        dlg.Show(hwnd).ok()?;
        let item = dlg.GetResult().ok()?;
        let ps = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        pwstr_to_pathbuf(ps)
    }
}

pub fn pick_open_file(hwnd: HWND, filter_name: &str, filter_spec: &str) -> Option<PathBuf> {
    unsafe {
        let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL).ok()?;
        let opts = dlg.GetOptions().ok()?;
        dlg.SetOptions(opts | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST)
            .ok()?;
        let n = to_wide(filter_name);
        let s = to_wide(filter_spec);
        let filters = [COMDLG_FILTERSPEC {
            pszName: PCWSTR(n.as_ptr()),
            pszSpec: PCWSTR(s.as_ptr()),
        }];
        let _ = dlg.SetFileTypes(&filters);
        dlg.Show(hwnd).ok()?;
        let item = dlg.GetResult().ok()?;
        let ps = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        pwstr_to_pathbuf(ps)
    }
}

pub fn pick_save_file(
    hwnd: HWND,
    default_name: &str,
    filter_name: &str,
    filter_spec: &str,
) -> Option<PathBuf> {
    unsafe {
        let dlg: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_ALL).ok()?;
        let opts = dlg.GetOptions().ok()?;
        dlg.SetOptions(opts | FOS_FORCEFILESYSTEM | FOS_OVERWRITEPROMPT)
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
        pwstr_to_pathbuf(ps)
    }
}
