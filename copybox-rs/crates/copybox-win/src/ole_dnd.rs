use std::mem::{size_of, ManuallyDrop};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use windows::core::{implement, w, HRESULT, PCWSTR};
use windows::Win32::Foundation::{
    BOOL, DATA_S_SAMEFORMATETC, DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS,
    DV_E_FORMATETC, DV_E_TYMED, E_INVALIDARG, E_NOTIMPL, E_OUTOFMEMORY, HWND, POINT, POINTL,
    S_FALSE, S_OK,
};
use windows::Win32::Globalization::{WideCharToMultiByte, CP_ACP};
use windows::Win32::System::Com::{
    CoFreeUnusedLibraries, IAdviseSink, IDataObject, IDataObject_Impl, IEnumFORMATETC,
    IEnumFORMATETC_Impl, IEnumSTATDATA, DATADIR_GET, DVASPECT_CONTENT, FORMATETC, STGMEDIUM,
    STGMEDIUM_0, TYMED_HGLOBAL,
};
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows::Win32::System::Ole::{
    DoDragDrop, IDropSource, IDropSource_Impl, IDropTarget, IDropTarget_Impl, RegisterDragDrop,
    ReleaseStgMedium, RevokeDragDrop, CF_DIB, CF_DIBV5, CF_HDROP, CF_TEXT, CF_UNICODETEXT,
    DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, DROPEFFECT_NONE,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    DragQueryFileW, ILClone, ILCreateFromPathW, ILFindLastID, ILFree, ILRemoveLastID,
    SHCreateDataObject, DROPFILES, HDROP,
};
use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, GetCursorPos, WindowFromPoint, GA_ROOT};

use crate::clipboard::{
    cf_png_format_id, decode_image_bytes_bgra, encode_bgra_to_dib_bytes,
    encode_bgra_to_dibv5_bytes, encode_bgra_to_png, encode_image_file_to_dib_bytes,
    encode_image_file_to_dibv5_bytes, load_image_file_png_bytes, parse_and_trim_png_bytes,
    probe_png_decodable_with_wic, read_file_bytes_delete_safe,
};
use crate::sys_ctrl::{check_window_uipi_mismatch, UipiMismatch};

static IS_INTERNAL_DRAG: AtomicBool = AtomicBool::new(false);

struct InternalDragGuard;

impl InternalDragGuard {
    fn enter() -> Self {
        IS_INTERNAL_DRAG.store(true, Ordering::SeqCst);
        Self
    }
}

impl Drop for InternalDragGuard {
    fn drop(&mut self) {
        IS_INTERNAL_DRAG.store(false, Ordering::SeqCst);
    }
}

#[derive(Debug, Clone, Copy)]
pub struct DragOutcome {
    pub dropped: bool,
    pub effect: u32,
    pub blocked_by_uipi: bool,
    pub uipi_mismatch: UipiMismatch,
}

impl Default for DragOutcome {
    fn default() -> Self {
        Self {
            dropped: false,
            effect: 0,
            blocked_by_uipi: false,
            uipi_mismatch: UipiMismatch::None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum DroppedPayload {
    Files(Vec<String>),
    Text(String),
}

#[derive(Debug, Clone)]
pub enum DropTargetEvent {
    HoverChanged(bool),
    Dropped(DroppedPayload),
}

fn cf_preferred_drop_effect() -> u16 {
    static CF: OnceLock<u16> = OnceLock::new();
    *CF.get_or_init(|| unsafe { RegisterClipboardFormatW(w!("Preferred DropEffect")) as u16 })
}

fn cf_filename_w() -> u16 {
    static CF: OnceLock<u16> = OnceLock::new();
    *CF.get_or_init(|| unsafe { RegisterClipboardFormatW(w!("FileNameW")) as u16 })
}

fn cf_shell_idlist() -> u16 {
    static CF: OnceLock<u16> = OnceLock::new();
    *CF.get_or_init(|| unsafe { RegisterClipboardFormatW(w!("Shell IDList Array")) as u16 })
}

fn make_hglobal_format(cf: u16) -> FORMATETC {
    FORMATETC {
        cfFormat: cf,
        ptd: ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    }
}

unsafe fn alloc_hglobal_bytes(data: &[u8]) -> windows::core::Result<STGMEDIUM> {
    let alloc_len = data.len().max(1);
    let hmem = GlobalAlloc(GMEM_MOVEABLE, alloc_len)?;
    let dst = GlobalLock(hmem) as *mut u8;
    if dst.is_null() {
        let _ = windows::Win32::Foundation::GlobalFree(hmem);
        return Err(E_OUTOFMEMORY.into());
    }
    if data.is_empty() {
        *dst = 0;
    } else {
        ptr::copy_nonoverlapping(data.as_ptr(), dst, data.len());
    }
    let _ = GlobalUnlock(hmem);
    Ok(STGMEDIUM {
        tymed: TYMED_HGLOBAL.0 as u32,
        u: STGMEDIUM_0 { hGlobal: hmem },
        pUnkForRelease: ManuallyDrop::new(None),
    })
}

fn encode_ansi_cp_acp(utf16_with_null: &[u16]) -> Option<Vec<u8>> {
    if utf16_with_null.is_empty() {
        return None;
    }
    unsafe {
        let needed = WideCharToMultiByte(CP_ACP, 0, utf16_with_null, None, None, None);
        if needed <= 0 {
            return None;
        }
        let mut buf = vec![0u8; needed as usize];
        let written = WideCharToMultiByte(
            CP_ACP,
            0,
            utf16_with_null,
            Some(&mut buf),
            None,
            None,
        );
        if written <= 0 {
            return None;
        }
        buf.truncate(written as usize);
        if buf.last().copied() != Some(0) {
            buf.push(0);
        }
        Some(buf)
    }
}

#[implement(IEnumFORMATETC)]
struct CopyBoxEnumFormatEtc {
    formats: Vec<FORMATETC>,
    index: AtomicUsize,
}

impl CopyBoxEnumFormatEtc {
    fn new(formats: Vec<FORMATETC>, index: usize) -> Self {
        Self {
            formats,
            index: AtomicUsize::new(index),
        }
    }
}

impl IEnumFORMATETC_Impl for CopyBoxEnumFormatEtc_Impl {
    fn Next(&self, celt: u32, rgelt: *mut FORMATETC, pceltfetched: *mut u32) -> HRESULT {
        if rgelt.is_null() {
            return E_INVALIDARG;
        }
        if celt > 1 && pceltfetched.is_null() {
            return E_INVALIDARG;
        }
        let mut fetched = 0u32;
        while fetched < celt {
            let idx = self.index.load(Ordering::Relaxed);
            if idx >= self.formats.len() {
                break;
            }
            unsafe {
                ptr::write(rgelt.add(fetched as usize), self.formats[idx]);
            }
            self.index.store(idx + 1, Ordering::Relaxed);
            fetched += 1;
        }
        if !pceltfetched.is_null() {
            unsafe {
                *pceltfetched = fetched;
            }
        }
        if fetched == celt {
            S_OK
        } else {
            S_FALSE
        }
    }

    fn Skip(&self, celt: u32) -> windows::core::Result<()> {
        let cur = self.index.load(Ordering::Relaxed);
        let next = cur.saturating_add(celt as usize);
        if next <= self.formats.len() {
            self.index.store(next, Ordering::Relaxed);
            Ok(())
        } else {
            self.index.store(self.formats.len(), Ordering::Relaxed);
            Err(S_FALSE.into())
        }
    }

    fn Reset(&self) -> windows::core::Result<()> {
        self.index.store(0, Ordering::Relaxed);
        Ok(())
    }

    fn Clone(&self) -> windows::core::Result<IEnumFORMATETC> {
        let idx = self.index.load(Ordering::Relaxed);
        Ok(CopyBoxEnumFormatEtc::new(self.formats.clone(), idx).into())
    }
}

struct StoredFormat {
    cf: u16,
    dw_aspect: u32,
    lindex: i32,
    bytes: Vec<u8>,
}

#[implement(IDataObject)]
struct CopyBoxDragData {
    text_utf16: Option<Vec<u16>>,
    text_ansi: Option<Vec<u8>>,
    file_paths_utf16: Option<Vec<u16>>,
    single_file_utf16: Option<Vec<u16>>,
    dib_image_path: Option<PathBuf>,
    extra_formats: Mutex<Vec<StoredFormat>>,
}

impl CopyBoxDragData {
    fn supported_formats(&self) -> Vec<FORMATETC> {
        let mut fmts = Vec::with_capacity(8);
        let push_unique = |list: &mut Vec<FORMATETC>, f: FORMATETC| {
            if !list
                .iter()
                .any(|x| x.cfFormat == f.cfFormat && x.dwAspect == f.dwAspect && x.lindex == f.lindex)
            {
                list.push(f);
            }
        };
        if self.file_paths_utf16.is_some() {
            push_unique(&mut fmts, make_hglobal_format(CF_HDROP.0));
            let cf_pref = cf_preferred_drop_effect();
            if cf_pref != 0 {
                push_unique(&mut fmts, make_hglobal_format(cf_pref));
            }
        }
        if self.single_file_utf16.is_some() {
            let cf_fn = cf_filename_w();
            if cf_fn != 0 {
                push_unique(&mut fmts, make_hglobal_format(cf_fn));
            }
        }
        if self.text_utf16.is_some() {
            push_unique(&mut fmts, make_hglobal_format(CF_UNICODETEXT.0));
        }
        if self.text_ansi.is_some() {
            push_unique(&mut fmts, make_hglobal_format(CF_TEXT.0));
        }
        if self.dib_image_path.is_some() {
            let cf_png = cf_png_format_id() as u16;
            if cf_png != 0 {
                push_unique(&mut fmts, make_hglobal_format(cf_png));
            }
            push_unique(&mut fmts, make_hglobal_format(CF_DIBV5.0));
            push_unique(&mut fmts, make_hglobal_format(CF_DIB.0));
        }
        if let Ok(extras) = self.extra_formats.lock() {
            for item in extras.iter() {
                push_unique(
                    &mut fmts,
                    FORMATETC {
                        cfFormat: item.cf,
                        ptd: ptr::null_mut(),
                        dwAspect: item.dw_aspect,
                        lindex: item.lindex,
                        tymed: TYMED_HGLOBAL.0 as u32,
                    },
                );
            }
        }
        fmts
    }

    fn find_extra(&self, fmt: &FORMATETC) -> Option<Vec<u8>> {
        let extras = self.extra_formats.lock().ok()?;
        extras
            .iter()
            .find(|x| {
                x.cf == fmt.cfFormat
                    && x.dw_aspect == fmt.dwAspect
                    && (x.lindex == fmt.lindex || x.lindex == -1 || fmt.lindex == -1)
            })
            .map(|x| x.bytes.clone())
    }
}

impl IDataObject_Impl for CopyBoxDragData_Impl {
    fn GetData(&self, pformatetcin: *const FORMATETC) -> windows::core::Result<STGMEDIUM> {
        unsafe {
            if pformatetcin.is_null() {
                return Err(E_INVALIDARG.into());
            }
            let fmt = &*pformatetcin;
            if (fmt.tymed & TYMED_HGLOBAL.0 as u32) == 0 {
                return Err(DV_E_FORMATETC.into());
            }

            if let Some(extra) = self.find_extra(fmt) {
                return alloc_hglobal_bytes(&extra);
            }

            if fmt.dwAspect != DVASPECT_CONTENT.0 || (fmt.lindex != -1 && fmt.lindex != 0) {
                return Err(DV_E_FORMATETC.into());
            }

            if fmt.cfFormat == CF_UNICODETEXT.0 {
                if let Some(ref utf16) = self.text_utf16 {
                    let bytes = std::slice::from_raw_parts(
                        utf16.as_ptr() as *const u8,
                        utf16.len() * 2,
                    );
                    return alloc_hglobal_bytes(bytes);
                }
            } else if fmt.cfFormat == CF_TEXT.0 {
                if let Some(ref ansi) = self.text_ansi {
                    return alloc_hglobal_bytes(ansi);
                }
            } else if fmt.cfFormat == CF_HDROP.0 {
                if let Some(ref wide_files) = self.file_paths_utf16 {
                    let total = size_of::<DROPFILES>() + wide_files.len() * 2;
                    let hmem = GlobalAlloc(GMEM_MOVEABLE, total)?;
                    let dst = GlobalLock(hmem) as *mut u8;
                    if dst.is_null() {
                        let _ = windows::Win32::Foundation::GlobalFree(hmem);
                        return Err(E_OUTOFMEMORY.into());
                    }
                    let df = DROPFILES {
                        pFiles: size_of::<DROPFILES>() as u32,
                        pt: Default::default(),
                        fNC: false.into(),
                        fWide: true.into(),
                    };
                    ptr::write(dst as *mut DROPFILES, df);
                    ptr::copy_nonoverlapping(
                        wide_files.as_ptr() as *const u8,
                        dst.add(size_of::<DROPFILES>()),
                        wide_files.len() * 2,
                    );
                    let _ = GlobalUnlock(hmem);
                    return Ok(STGMEDIUM {
                        tymed: TYMED_HGLOBAL.0 as u32,
                        u: STGMEDIUM_0 { hGlobal: hmem },
                        pUnkForRelease: ManuallyDrop::new(None),
                    });
                }
            } else if fmt.cfFormat == cf_preferred_drop_effect() && fmt.cfFormat != 0 {
                if self.file_paths_utf16.is_some() {
                    let eff = DROPEFFECT_COPY.0.to_le_bytes();
                    return alloc_hglobal_bytes(&eff);
                }
            } else if fmt.cfFormat == cf_filename_w() && fmt.cfFormat != 0 {
                if let Some(ref single) = self.single_file_utf16 {
                    let bytes = std::slice::from_raw_parts(
                        single.as_ptr() as *const u8,
                        single.len() * 2,
                    );
                    return alloc_hglobal_bytes(bytes);
                }
            } else if fmt.cfFormat == cf_png_format_id() as u16 && fmt.cfFormat != 0 {
                if let Some(ref img_path) = self.dib_image_path {
                    if let Some((_, _, png_bytes)) = load_image_file_png_bytes(img_path) {
                        return alloc_hglobal_bytes(&png_bytes);
                    }
                }
            } else if fmt.cfFormat == CF_DIBV5.0 {
                if let Some(ref img_path) = self.dib_image_path {
                    if let Some((_, _, dibv5_bytes)) = encode_image_file_to_dibv5_bytes(img_path) {
                        return alloc_hglobal_bytes(&dibv5_bytes);
                    }
                }
            } else if fmt.cfFormat == CF_DIB.0 {
                if let Some(ref img_path) = self.dib_image_path {
                    if let Some((_, _, dib_bytes)) = encode_image_file_to_dib_bytes(img_path) {
                        return alloc_hglobal_bytes(&dib_bytes);
                    }
                }
            }
            Err(DV_E_FORMATETC.into())
        }
    }

    fn GetDataHere(&self, _: *const FORMATETC, _: *mut STGMEDIUM) -> windows::core::Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn QueryGetData(&self, pformatetc: *const FORMATETC) -> HRESULT {
        unsafe {
            if pformatetc.is_null() {
                return E_INVALIDARG;
            }
            let fmt = &*pformatetc;
            if (fmt.tymed & TYMED_HGLOBAL.0 as u32) == 0 {
                return DV_E_FORMATETC;
            }
            if self.find_extra(fmt).is_some() {
                return S_OK;
            }
            if fmt.dwAspect != DVASPECT_CONTENT.0 || (fmt.lindex != -1 && fmt.lindex != 0) {
                return DV_E_FORMATETC;
            }
            if fmt.cfFormat == CF_UNICODETEXT.0 && self.text_utf16.is_some() {
                S_OK
            } else if fmt.cfFormat == CF_TEXT.0 && self.text_ansi.is_some() {
                S_OK
            } else if fmt.cfFormat == CF_HDROP.0 && self.file_paths_utf16.is_some() {
                S_OK
            } else if fmt.cfFormat == cf_preferred_drop_effect()
                && fmt.cfFormat != 0
                && self.file_paths_utf16.is_some()
            {
                S_OK
            } else if fmt.cfFormat == cf_filename_w()
                && fmt.cfFormat != 0
                && self.single_file_utf16.is_some()
            {
                S_OK
            } else if (fmt.cfFormat == CF_DIB.0
                || fmt.cfFormat == CF_DIBV5.0
                || (fmt.cfFormat == cf_png_format_id() as u16 && fmt.cfFormat != 0))
                && self.dib_image_path.is_some()
            {
                S_OK
            } else {
                DV_E_FORMATETC
            }
        }
    }

    fn GetCanonicalFormatEtc(&self, inp: *const FORMATETC, out: *mut FORMATETC) -> HRESULT {
        unsafe {
            if !out.is_null() {
                if !inp.is_null() {
                    *out = *inp;
                }
                (*out).ptd = ptr::null_mut();
            }
        }
        DATA_S_SAMEFORMATETC
    }

    fn SetData(
        &self,
        pformatetc: *const FORMATETC,
        pmedium: *const STGMEDIUM,
        frelease: BOOL,
    ) -> windows::core::Result<()> {
        unsafe {
            if pformatetc.is_null() || pmedium.is_null() {
                return Err(E_INVALIDARG.into());
            }
            let fmt = &*pformatetc;
            let med = &*pmedium;
            if med.tymed != TYMED_HGLOBAL.0 as u32 {
                return Err(DV_E_TYMED.into());
            }
            let hmem = med.u.hGlobal;
            let mut copied = Vec::new();
            if !hmem.is_invalid() {
                let sz = GlobalSize(hmem);
                if sz > 0 {
                    let src = GlobalLock(hmem) as *const u8;
                    if !src.is_null() {
                        copied.extend_from_slice(std::slice::from_raw_parts(src, sz));
                        let _ = GlobalUnlock(hmem);
                    }
                }
            }
            if let Ok(mut extras) = self.extra_formats.lock() {
                if let Some(existing) = extras.iter_mut().find(|x| {
                    x.cf == fmt.cfFormat && x.dw_aspect == fmt.dwAspect && x.lindex == fmt.lindex
                }) {
                    existing.bytes = copied;
                } else {
                    extras.push(StoredFormat {
                        cf: fmt.cfFormat,
                        dw_aspect: fmt.dwAspect,
                        lindex: fmt.lindex,
                        bytes: copied,
                    });
                }
            }
            if frelease.as_bool() {
                let mut owned = ptr::read(pmedium);
                ReleaseStgMedium(&mut owned);
            }
            Ok(())
        }
    }

    fn EnumFormatEtc(&self, dwdirection: u32) -> windows::core::Result<IEnumFORMATETC> {
        if dwdirection == DATADIR_GET.0 as u32 {
            Ok(CopyBoxEnumFormatEtc::new(self.supported_formats(), 0).into())
        } else {
            Err(E_NOTIMPL.into())
        }
    }

    fn DAdvise(
        &self,
        _: *const FORMATETC,
        _: u32,
        _: Option<&IAdviseSink>,
    ) -> windows::core::Result<u32> {
        Err(E_NOTIMPL.into())
    }

    fn DUnadvise(&self, _: u32) -> windows::core::Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn EnumDAdvise(&self) -> windows::core::Result<IEnumSTATDATA> {
        Err(E_NOTIMPL.into())
    }
}

#[implement(IDropSource)]
struct CopyBoxDropSource;

impl IDropSource_Impl for CopyBoxDropSource_Impl {
    fn QueryContinueDrag(&self, esc: BOOL, key_state: MODIFIERKEYS_FLAGS) -> HRESULT {
        if esc.as_bool() {
            DRAGDROP_S_CANCEL
        } else if (key_state.0 & 1) == 0 {
            DRAGDROP_S_DROP
        } else {
            S_OK
        }
    }

    fn GiveFeedback(&self, _effect: DROPEFFECT) -> HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

fn normalize_win32_path(raw: &str) -> String {
    let trimmed = raw.trim().replace('/', "\\");
    if let Some(stripped) = trimmed.strip_prefix(r"\\?\") {
        stripped.to_string()
    } else {
        trimmed
    }
}

/// Builds a genuine, pure Windows Explorer Shell `IDataObject` via `SHCreateDataObject(..., None)`
/// when all dragged files exist on disk in the same parent folder.
/// Passes `None` for `pdtInner` so Windows `shell32.dll`'s native `CIDLDataObj` handles 100% of
/// Shell/Chromium drag formats (`CF_HDROP`, `Shell IDList Array`, `FileNameW`, `DragContext`
/// `TYMED_ISTREAM`, `DragImageBits`, `DropDescription`) identically to File Explorer, then attaches
/// `Preferred DropEffect = COPY` (and optional `CF_DIB` for image cards) directly via `SetData`.
fn try_build_shell_data_object(
    paths: &[String],
    dib_image_path: Option<&Path>,
) -> Option<IDataObject> {
    if paths.is_empty() {
        return None;
    }
    let normalized: Vec<String> = paths.iter().map(|p| normalize_win32_path(p)).collect();
    let mut shared_parent: Option<String> = None;
    for p in &normalized {
        // Never block the STA UI thread probing offline SMB/UNC network paths!
        if p.starts_with("\\\\") || p.starts_with("//") {
            return None;
        }
        let path_obj = Path::new(p);
        if !path_obj.exists() {
            return None;
        }
        let parent = path_obj.parent()?.to_string_lossy().to_ascii_lowercase();
        if parent.is_empty() {
            return None;
        }
        match &shared_parent {
            None => shared_parent = Some(parent),
            Some(prev) if prev != &parent => return None,
            _ => {}
        }
    }

    unsafe {
        let mut full_pidls: Vec<*mut ITEMIDLIST> = Vec::with_capacity(normalized.len());
        for p in &normalized {
            let wide: Vec<u16> = p.encode_utf16().chain(Some(0)).collect();
            let pidl = ILCreateFromPathW(PCWSTR(wide.as_ptr()));
            if pidl.is_null() {
                for prev in full_pidls {
                    ILFree(Some(prev as *const _));
                }
                return None;
            }
            full_pidls.push(pidl);
        }

        let parent_pidl = ILClone(full_pidls[0] as *const _);
        if parent_pidl.is_null() || !ILRemoveLastID(Some(parent_pidl)).as_bool() {
            if !parent_pidl.is_null() {
                ILFree(Some(parent_pidl as *const _));
            }
            for pidl in full_pidls {
                ILFree(Some(pidl as *const _));
            }
            return None;
        }

        let child_pidls: Vec<*const ITEMIDLIST> = full_pidls
            .iter()
            .map(|&pidl| ILFindLastID(pidl as *const _) as *const ITEMIDLIST)
            .collect();

        let shell_res: windows::core::Result<IDataObject> = SHCreateDataObject(
            Some(parent_pidl as *const _),
            Some(&child_pidls),
            None::<&IDataObject>,
        );

        ILFree(Some(parent_pidl as *const _));
        for pidl in full_pidls {
            ILFree(Some(pidl as *const _));
        }

        let shell_obj = shell_res.ok()?;
        let cf_pref = cf_preferred_drop_effect();
        if cf_pref != 0 {
            let fmt = make_hglobal_format(cf_pref);
            if let Ok(mut med) = alloc_hglobal_bytes(&DROPEFFECT_COPY.0.to_le_bytes()) {
                if shell_obj.SetData(&fmt, &med, true).is_err() {
                    ReleaseStgMedium(&mut med);
                }
            }
        }
        // Attach PNG (full alpha), and for images <= 16 MP also attach CF_DIBV5 & CF_DIB
        // sequentially (dropping each buffer before encoding the next to keep drag peak RAM low).
        if let Some(img_path) = dib_image_path {
            const MAX_PREATTACH_FILE_BYTES: usize = 8 * 1024 * 1024;
            const MAX_PREATTACH_DIB_PIXELS: u64 = 16_000_000;
            if let Some(raw_bytes) = read_file_bytes_delete_safe(img_path, MAX_PREATTACH_FILE_BYTES) {
                let cf_png = cf_png_format_id() as u16;
                let attach_fmt = |cf: u16, data: &[u8]| {
                    if cf != 0 && !data.is_empty() {
                        let f = make_hglobal_format(cf);
                        if let Ok(mut med) = alloc_hglobal_bytes(data) {
                            if shell_obj.SetData(&f, &med, true).is_err() {
                                ReleaseStgMedium(&mut med);
                            }
                        }
                    }
                };
                if let Some((pw, ph, trimmed)) = parse_and_trim_png_bytes(&raw_bytes) {
                    let pixels = (pw.max(0) as u64).saturating_mul(ph.max(0) as u64);
                    if pixels > MAX_PREATTACH_DIB_PIXELS {
                        if probe_png_decodable_with_wic(trimmed).is_some() {
                            attach_fmt(cf_png, trimmed);
                        }
                    } else if let Some((dw, dh, bgra)) = decode_image_bytes_bgra(&raw_bytes) {
                        if dw == pw && dh == ph {
                            attach_fmt(cf_png, trimmed);
                        } else if let Some(enc) = encode_bgra_to_png(dw as u32, dh as u32, &bgra) {
                            attach_fmt(cf_png, &enc);
                        }
                        drop(raw_bytes);
                        if let Some(dibv5) = encode_bgra_to_dibv5_bytes(dw, dh, &bgra) {
                            attach_fmt(CF_DIBV5.0, &dibv5);
                        }
                        if let Some(dib) = encode_bgra_to_dib_bytes(dw, dh, &bgra) {
                            attach_fmt(CF_DIB.0, &dib);
                        }
                    }
                } else if let Some((dw, dh, bgra)) = decode_image_bytes_bgra(&raw_bytes) {
                    drop(raw_bytes);
                    if dw > 0 && dh > 0 {
                        if let Some(enc) = encode_bgra_to_png(dw as u32, dh as u32, &bgra) {
                            attach_fmt(cf_png, &enc);
                        }
                        let pixels = (dw as u64).saturating_mul(dh as u64);
                        if pixels <= MAX_PREATTACH_DIB_PIXELS {
                            if let Some(dibv5) = encode_bgra_to_dibv5_bytes(dw, dh, &bgra) {
                                attach_fmt(CF_DIBV5.0, &dibv5);
                            }
                            if let Some(dib) = encode_bgra_to_dib_bytes(dw, dh, &bgra) {
                                attach_fmt(CF_DIB.0, &dib);
                            }
                        }
                    }
                }
            }
        }
        Some(shell_obj)
    }
}

pub fn build_data_object(
    text: Option<&str>,
    file_paths: Option<&[String]>,
    dib_image_path: Option<&Path>,
) -> IDataObject {
    let text_utf16: Option<Vec<u16>> = text.map(|t| t.encode_utf16().chain(Some(0)).collect());
    let text_ansi: Option<Vec<u8>> = text_utf16.as_deref().and_then(encode_ansi_cp_acp);

    if text.is_none() {
        if let Some(paths) = file_paths.filter(|p| !p.is_empty()) {
            if let Some(shell_obj) = try_build_shell_data_object(paths, dib_image_path) {
                return shell_obj;
            }
        }
    }

    let (file_paths_utf16, single_file_utf16) = match file_paths {
        Some(paths) if !paths.is_empty() => {
            let norm: Vec<String> = paths.iter().map(|p| normalize_win32_path(p)).collect();
            let mut buf = Vec::new();
            for p in &norm {
                buf.extend(p.encode_utf16());
                buf.push(0);
            }
            buf.push(0);
            let single = if norm.len() == 1 {
                Some(norm[0].encode_utf16().chain(Some(0)).collect())
            } else {
                None
            };
            (Some(buf), single)
        }
        _ => (None, None),
    };

    CopyBoxDragData {
        text_utf16,
        text_ansi,
        file_paths_utf16,
        single_file_utf16,
        dib_image_path: dib_image_path.map(|p| p.to_path_buf()),
        extra_formats: Mutex::new(Vec::new()),
    }
    .into()
}

pub fn start_ole_drag(text: Option<&str>, file_paths: Option<&[String]>) -> bool {
    start_ole_drag_ex(text, file_paths, None).dropped
}

/// Computes safe OLE `DoDragDrop` allowed effects:
/// - **Real files on disk (`has_files == true`)**: STRICTLY forbid `DROPEFFECT_MOVE`!
///   A clipboard manager must NEVER allow Windows Explorer (e.g. same-drive drag or `Shift` held)
///   to move/remove the user's original files from Desktop or source folders!
/// - **In-memory text drags (`has_files == false`)**: allow `COPY | MOVE | LINK` so Chromium/Electron
///   rich textboxes whose `dragover` defaults to `move` accept cleanly (CopyBox never deletes text).
pub fn allowed_drag_effects(has_files: bool) -> DROPEFFECT {
    if has_files {
        DROPEFFECT_COPY | DROPEFFECT_LINK
    } else {
        DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK
    }
}

pub fn start_ole_drag_ex(
    text: Option<&str>,
    file_paths: Option<&[String]>,
    dib_image_path: Option<&Path>,
) -> DragOutcome {
    let _guard = InternalDragGuard::enter();
    let data = build_data_object(text, file_paths, dib_image_path);
    let src: IDropSource = CopyBoxDropSource.into();
    let mut effect = DROPEFFECT(0);
    let ok_effects = allowed_drag_effects(file_paths.is_some());
    unsafe {
        let hr = DoDragDrop(&data, &src, ok_effects, &mut effect);
        drop(data);
        drop(src);
        CoFreeUnusedLibraries();
        let dropped = hr == DRAGDROP_S_DROP && effect != DROPEFFECT_NONE;
        let mut uipi_mismatch = UipiMismatch::None;
        if !dropped && hr != DRAGDROP_S_CANCEL {
            let mut pt = POINT::default();
            if GetCursorPos(&mut pt).is_ok() {
                let under = WindowFromPoint(pt);
                if !under.0.is_null() {
                    let root = GetAncestor(under, GA_ROOT);
                    let probe_hwnd = if !root.0.is_null() { root } else { under };
                    uipi_mismatch = check_window_uipi_mismatch(probe_hwnd);
                }
            }
        }
        let blocked_by_uipi = uipi_mismatch != UipiMismatch::None;
        DragOutcome {
            dropped,
            effect: effect.0,
            blocked_by_uipi,
            uipi_mismatch,
        }
    }
}

#[implement(IDropTarget)]
struct CopyBoxDropTarget {
    cb: Arc<dyn Fn(DropTargetEvent) + Send + Sync>,
    can_accept: AtomicBool,
}

fn data_object_has_supported_drop(data: &IDataObject) -> bool {
    let f_hdrop = make_hglobal_format(CF_HDROP.0);
    let f_text = make_hglobal_format(CF_UNICODETEXT.0);
    unsafe { data.QueryGetData(&f_hdrop) == S_OK || data.QueryGetData(&f_text) == S_OK }
}

fn extract_dropped_payload(data: &IDataObject) -> Option<DroppedPayload> {
    unsafe {
        // 1. Prefer CF_HDROP (external files/folders dragged from Explorer / Desktop)
        let f_hdrop = make_hglobal_format(CF_HDROP.0);
        if let Ok(mut med) = data.GetData(&f_hdrop) {
            let mut files = Vec::new();
            if med.tymed == TYMED_HGLOBAL.0 as u32 {
                let hglobal = med.u.hGlobal;
                if !hglobal.is_invalid() {
                    let hdrop = HDROP(hglobal.0);
                    let count = DragQueryFileW(hdrop, u32::MAX, None);
                    for i in 0..count {
                        let needed = DragQueryFileW(hdrop, i, None);
                        if needed > 0 {
                            let mut buf = vec![0u16; (needed + 1) as usize];
                            let got = DragQueryFileW(hdrop, i, Some(&mut buf));
                            if got > 0 {
                                let s = String::from_utf16_lossy(&buf[..got as usize]);
                                if !s.trim().is_empty() {
                                    files.push(s);
                                }
                            }
                        }
                    }
                }
            }
            ReleaseStgMedium(&mut med);
            if !files.is_empty() {
                return Some(DroppedPayload::Files(files));
            }
        }

        // 2. Fallback to CF_UNICODETEXT (selected text dragged from Browser / IDE / Word)
        const MAX_DROP_TEXT_BYTES: usize = 4 * 1024 * 1024;
        let f_text = make_hglobal_format(CF_UNICODETEXT.0);
        if let Ok(mut med) = data.GetData(&f_text) {
            let mut extracted = None;
            if med.tymed == TYMED_HGLOBAL.0 as u32 {
                let hglobal = med.u.hGlobal;
                if !hglobal.is_invalid() {
                    let bytes = GlobalSize(hglobal);
                    let ptr = GlobalLock(hglobal) as *const u16;
                    if !ptr.is_null() {
                        if bytes >= 2 {
                            let max_u16 = bytes / 2;
                            let probe_limit = max_u16.min(MAX_DROP_TEXT_BYTES.saturating_add(1));
                            let probe = std::slice::from_raw_parts(ptr, probe_limit);
                            let len_opt = match probe.iter().position(|&c| c == 0) {
                                Some(pos) => Some(pos),
                                None if max_u16 > MAX_DROP_TEXT_BYTES => None,
                                None => Some(probe.len()),
                            };
                            if let Some(len) = len_opt {
                                let valid = &probe[..len];
                                let mut utf8_bytes = 0usize;
                                let mut within = true;
                                for res in std::char::decode_utf16(valid.iter().copied()) {
                                    utf8_bytes = utf8_bytes
                                        .saturating_add(res.unwrap_or('\u{FFFD}').len_utf8());
                                    if utf8_bytes > MAX_DROP_TEXT_BYTES {
                                        within = false;
                                        break;
                                    }
                                }
                                if within && utf8_bytes > 0 {
                                    let mut s = String::new();
                                    if s.try_reserve_exact(utf8_bytes).is_ok() {
                                        for res in std::char::decode_utf16(valid.iter().copied()) {
                                            s.push(res.unwrap_or('\u{FFFD}'));
                                        }
                                        if !s.trim().is_empty() {
                                            extracted = Some(s);
                                        }
                                    }
                                }
                            }
                        }
                        let _ = GlobalUnlock(hglobal);
                    }
                }
            }
            ReleaseStgMedium(&mut med);
            if let Some(txt) = extracted {
                return Some(DroppedPayload::Text(txt));
            }
        }
    }
    None
}

impl IDropTarget_Impl for CopyBoxDropTarget_Impl {
    fn DragEnter(
        &self,
        pdataobj: Option<&IDataObject>,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        let accepted = !IS_INTERNAL_DRAG.load(Ordering::Relaxed)
            && pdataobj.map(data_object_has_supported_drop).unwrap_or(false);
        self.can_accept.store(accepted, Ordering::SeqCst);
        if !pdweffect.is_null() {
            unsafe {
                let allowed = *pdweffect;
                *pdweffect = if accepted && (allowed.0 & DROPEFFECT_COPY.0) != 0 {
                    DROPEFFECT_COPY
                } else {
                    DROPEFFECT_NONE
                };
            }
        }
        if accepted {
            (self.cb)(DropTargetEvent::HoverChanged(true));
        }
        Ok(())
    }

    fn DragOver(
        &self,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        let accepted =
            !IS_INTERNAL_DRAG.load(Ordering::Relaxed) && self.can_accept.load(Ordering::Relaxed);
        if !pdweffect.is_null() {
            unsafe {
                let allowed = *pdweffect;
                *pdweffect = if accepted && (allowed.0 & DROPEFFECT_COPY.0) != 0 {
                    DROPEFFECT_COPY
                } else {
                    DROPEFFECT_NONE
                };
            }
        }
        Ok(())
    }

    fn DragLeave(&self) -> windows::core::Result<()> {
        if self.can_accept.swap(false, Ordering::SeqCst) {
            (self.cb)(DropTargetEvent::HoverChanged(false));
        }
        Ok(())
    }

    fn Drop(
        &self,
        pdataobj: Option<&IDataObject>,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        self.can_accept.store(false, Ordering::SeqCst);
        (self.cb)(DropTargetEvent::HoverChanged(false));

        if IS_INTERNAL_DRAG.load(Ordering::Relaxed) {
            if !pdweffect.is_null() {
                unsafe {
                    *pdweffect = DROPEFFECT_NONE;
                }
            }
            return Ok(());
        }

        let payload = pdataobj.and_then(extract_dropped_payload);
        if let Some(p) = payload {
            if !pdweffect.is_null() {
                unsafe {
                    let allowed = *pdweffect;
                    *pdweffect = if (allowed.0 & DROPEFFECT_COPY.0) != 0 {
                        DROPEFFECT_COPY
                    } else {
                        DROPEFFECT_NONE
                    };
                }
            }
            (self.cb)(DropTargetEvent::Dropped(p));
        } else if !pdweffect.is_null() {
            unsafe {
                *pdweffect = DROPEFFECT_NONE;
            }
        }
        Ok(())
    }
}

pub fn register_drop_target(
    hwnd: HWND,
    cb: Arc<dyn Fn(DropTargetEvent) + Send + Sync>,
) -> bool {
    let target: IDropTarget = CopyBoxDropTarget {
        cb,
        can_accept: AtomicBool::new(false),
    }
    .into();
    unsafe { RegisterDragDrop(hwnd, &target).is_ok() }
}

pub fn revoke_drop_target(hwnd: HWND) {
    unsafe {
        let _ = RevokeDragDrop(hwnd);
    }
}

pub fn verify_data_object_roundtrip(text: &str, file_path: &str) -> bool {
    let files = [file_path.to_string()];
    let obj = build_data_object(Some(text), Some(&files), Some(Path::new(file_path)));
    let fmt_txt = make_hglobal_format(CF_UNICODETEXT.0);
    let fmt_ansi = make_hglobal_format(CF_TEXT.0);
    let fmt_file = make_hglobal_format(CF_HDROP.0);
    let fmt_pref = make_hglobal_format(cf_preferred_drop_effect());
    let fmt_png = make_hglobal_format(cf_png_format_id() as u16);
    let fmt_dibv5 = make_hglobal_format(CF_DIBV5.0);
    let fmt_dib = make_hglobal_format(CF_DIB.0);
    unsafe {
        if obj.QueryGetData(&fmt_txt) != S_OK
            || obj.QueryGetData(&fmt_ansi) != S_OK
            || obj.QueryGetData(&fmt_file) != S_OK
            || obj.QueryGetData(&fmt_pref) != S_OK
            || obj.QueryGetData(&fmt_png) != S_OK
            || obj.QueryGetData(&fmt_dibv5) != S_OK
            || obj.QueryGetData(&fmt_dib) != S_OK
        {
            return false;
        }
        // Verify SetData -> QueryGetData -> GetData roundtrip (used by IDropTargetHelper & Chromium)
        let custom_cf = RegisterClipboardFormatW(w!("CopyBoxTestCustomDragFormat")) as u16;
        if custom_cf != 0 {
            let fmt_custom = make_hglobal_format(custom_cf);
            let payload = b"ok-shell-drag";
            let Ok(mut med) = alloc_hglobal_bytes(payload) else {
                return false;
            };
            if obj.SetData(&fmt_custom, &med, true).is_err() {
                ReleaseStgMedium(&mut med);
                return false;
            }
            if obj.QueryGetData(&fmt_custom) != S_OK {
                return false;
            }
            let Ok(mut got) = obj.GetData(&fmt_custom) else {
                return false;
            };
            let ptr = GlobalLock(got.u.hGlobal) as *const u8;
            let sz = GlobalSize(got.u.hGlobal);
            let matched = !ptr.is_null()
                && sz >= payload.len()
                && std::slice::from_raw_parts(ptr, payload.len()) == payload;
            if !ptr.is_null() {
                let _ = GlobalUnlock(got.u.hGlobal);
            }
            ReleaseStgMedium(&mut got);
            if !matched {
                return false;
            }
        }
        let Ok(en) = obj.EnumFormatEtc(DATADIR_GET.0 as u32) else {
            return false;
        };
        let mut buf = [FORMATETC::default(); 12];
        let mut fetched = 0u32;
        let _ = en.Next(&mut buf, Some(&mut fetched));
        if fetched < 5 {
            return false;
        }
        let slice = &buf[..fetched as usize];
        let has_hdrop = slice.iter().any(|f| f.cfFormat == CF_HDROP.0);
        let has_text = slice.iter().any(|f| f.cfFormat == CF_UNICODETEXT.0);
        let has_ansi = slice.iter().any(|f| f.cfFormat == CF_TEXT.0);
        let has_png = slice.iter().any(|f| f.cfFormat == cf_png_format_id() as u16);
        let has_dibv5 = slice.iter().any(|f| f.cfFormat == CF_DIBV5.0);
        let has_dib = slice.iter().any(|f| f.cfFormat == CF_DIB.0);
        if !(has_hdrop && has_text && has_ansi && has_png && has_dibv5 && has_dib) {
            return false;
        }
        if en.Reset().is_err() {
            return false;
        }
        let Ok(cloned) = en.Clone() else {
            return false;
        };
        let mut single = [FORMATETC::default(); 1];
        let mut got1 = 0u32;
        cloned.Next(&mut single, Some(&mut got1)) == S_OK && got1 == 1
    }
}

/// Verifies Windows Explorer-identical pure `SHCreateDataObject(..., None)` on a real existing file.
pub fn verify_shell_data_object_on_real_file(real_path: &Path) -> bool {
    let Some(path_str) = real_path.to_str() else {
        return false;
    };
    let files = [path_str.to_string()];
    let obj = build_data_object(None, Some(&files), Some(real_path));
    let fmt_hdrop = make_hglobal_format(CF_HDROP.0);
    let fmt_hida = make_hglobal_format(cf_shell_idlist());
    let fmt_pref = make_hglobal_format(cf_preferred_drop_effect());
    unsafe {
        if obj.QueryGetData(&fmt_hdrop) != S_OK
            || obj.QueryGetData(&fmt_hida) != S_OK
            || obj.QueryGetData(&fmt_pref) != S_OK
        {
            return false;
        }
        match extract_dropped_payload(&obj) {
            Some(DroppedPayload::Files(list)) => {
                list.len() == 1
                    && list[0].eq_ignore_ascii_case(&normalize_win32_path(path_str))
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod marshal_tests {
    use super::*;
    use std::sync::mpsc;
    use windows::core::Interface;
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::Com::IStream;
    use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE,
    };

    #[link(name = "ole32")]
    extern "system" {
        fn CoMarshalInterface(
            pstm: *mut core::ffi::c_void,
            riid: *const windows::core::GUID,
            punk: *mut core::ffi::c_void,
            dwdestcontext: u32,
            pvdestcontext: *mut core::ffi::c_void,
            mshlflags: u32,
        ) -> HRESULT;
        fn CoUnmarshalInterface(
            pstm: *mut core::ffi::c_void,
            riid: *const windows::core::GUID,
            ppv: *mut *mut core::ffi::c_void,
        ) -> HRESULT;
    }

    fn run_cross_sta_test(build_fn: impl FnOnce() -> IDataObject, expect_text: Option<&str>, expect_file: Option<&str>) {
        use windows::Win32::System::Com::StructuredStorage::CreateStreamOnHGlobal;
        use windows::Win32::System::Com::STREAM_SEEK_SET;
        unsafe {
            let _ = OleInitialize(None);
        }
        let obj = build_fn();
        let stm: IStream = unsafe { CreateStreamOnHGlobal(HGLOBAL::default(), true).unwrap() };
        // MSHCTX_LOCAL = 0 (real cross-process standard marshaler!), MSHLFLAGS_NORMAL = 0
        let hr = unsafe {
            CoMarshalInterface(
                stm.as_raw(),
                &IDataObject::IID,
                obj.as_raw(),
                0,
                ptr::null_mut(),
                0,
            )
        };
        assert!(hr.is_ok(), "CoMarshalInterface(MSHCTX_LOCAL) failed: {hr:?}");
        unsafe {
            let _ = stm.Seek(0, STREAM_SEEK_SET, None);
        }
        let stm_raw_usize = stm.into_raw() as usize;
        let expect_text = expect_text.map(str::to_string);
        let expect_file = expect_file.map(str::to_string);
        let (tx, rx) = mpsc::channel::<Result<(), String>>();

        let worker = std::thread::spawn(move || {
            let res = (|| -> Result<(), String> {
                unsafe {
                    let _ = OleInitialize(None);
                    let stm = IStream::from_raw(stm_raw_usize as *mut core::ffi::c_void);
                    let mut raw_proxy: *mut core::ffi::c_void = ptr::null_mut();
                    let uhr = CoUnmarshalInterface(stm.as_raw(), &IDataObject::IID, &mut raw_proxy);
                    if uhr.is_err() {
                        return Err(format!("CoUnmarshalInterface(MSHCTX_LOCAL): {uhr:?}"));
                    }
                    let proxy = IDataObject::from_raw(raw_proxy);

                    if let Some(ref exp) = expect_text {
                        let f = make_hglobal_format(CF_UNICODETEXT.0);
                        let q = proxy.QueryGetData(&f);
                        if q != S_OK {
                            return Err(format!("proxy QueryGetData(CF_UNICODETEXT) = {q:?}"));
                        }
                        let mut med = proxy
                            .GetData(&f)
                            .map_err(|e| format!("proxy GetData(CF_UNICODETEXT): {e:?}"))?;
                        let ptr = GlobalLock(med.u.hGlobal) as *const u16;
                        let sz = GlobalSize(med.u.hGlobal);
                        let slice = std::slice::from_raw_parts(ptr, sz / 2);
                        let len = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
                        let got = String::from_utf16_lossy(&slice[..len]);
                        let _ = GlobalUnlock(med.u.hGlobal);
                        ReleaseStgMedium(&mut med);
                        if &got != exp {
                            return Err(format!("text mismatch: got={got:?} exp={exp:?}"));
                        }
                    }

                    if let Some(ref exp_f) = expect_file {
                        let f = make_hglobal_format(CF_HDROP.0);
                        let q = proxy.QueryGetData(&f);
                        if q != S_OK {
                            return Err(format!("proxy QueryGetData(CF_HDROP) = {q:?}"));
                        }
                        match extract_dropped_payload(&proxy) {
                            Some(DroppedPayload::Files(list))
                                if list.len() == 1 && list[0].eq_ignore_ascii_case(exp_f) => {}
                            other => return Err(format!("file mismatch: got={other:?} exp={exp_f:?}")),
                        }
                    }

                    // Also test EnumFormatEtc across COM proxy
                    let en = proxy
                        .EnumFormatEtc(DATADIR_GET.0 as u32)
                        .map_err(|e| format!("proxy EnumFormatEtc: {e:?}"))?;
                    let mut buf = [FORMATETC::default(); 8];
                    let mut got_n = 0u32;
                    let _ = en.Next(&mut buf, Some(&mut got_n));
                    if got_n == 0 {
                        return Err("proxy EnumFormatEtc returned 0 formats".to_string());
                    }

                    drop(en);
                    drop(proxy);
                    OleUninitialize();
                }
                Ok(())
            })();
            let _ = tx.send(res);
        });

        // Pump STA messages on server thread while worker executes COM RPC calls!
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            if let Ok(r) = rx.try_recv() {
                let _ = worker.join();
                drop(obj);
                unsafe { OleUninitialize(); }
                r.expect("cross-STA COM proxy call failed");
                return;
            }
            assert!(std::time::Instant::now() < deadline, "STA COM proxy call timed out!");
            unsafe {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, HWND::default(), 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    #[test]
    fn test_cross_sta_com_marshaling_text_and_shell_file() {
        run_cross_sta_test(
            || build_data_object(Some("Hello CopyBox 拖放测试"), None, None),
            Some("Hello CopyBox 拖放测试"),
            None,
        );

        let tmp = std::env::temp_dir().join("copybox_cross_sta_test.txt");
        let _ = std::fs::write(&tmp, b"cross-sta-file");
        let tmp_str = tmp.to_string_lossy().into_owned();
        run_cross_sta_test(
            || build_data_object(None, Some(&[tmp_str.clone()]), None),
            None,
            Some(&tmp_str),
        );
        run_cross_sta_test(
            || build_data_object(None, Some(&[tmp_str.clone()]), Some(&tmp)),
            None,
            Some(&tmp_str),
        );
        let _ = std::fs::remove_file(&tmp);
    }
}
