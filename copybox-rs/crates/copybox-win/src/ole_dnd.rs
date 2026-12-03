use std::mem::{size_of, ManuallyDrop};
use std::ptr;

use windows::core::{implement, HRESULT};
use windows::Win32::Foundation::{
    BOOL, DATA_S_SAMEFORMATETC, DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS,
    DV_E_FORMATETC, E_INVALIDARG, E_NOTIMPL, E_OUTOFMEMORY, S_OK,
};
use windows::Win32::System::Com::{
    IAdviseSink, IDataObject, IDataObject_Impl, IEnumFORMATETC, IEnumSTATDATA, DVASPECT_CONTENT,
    FORMATETC, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Ole::{
    DoDragDrop, IDropSource, IDropSource_Impl, CF_HDROP, CF_UNICODETEXT, DROPEFFECT,
    DROPEFFECT_COPY,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::DROPFILES;

#[implement(IDataObject)]
struct CopyBoxDragData {
    text_utf16: Option<Vec<u16>>,
    file_paths_utf16: Option<Vec<u16>>,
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

            if fmt.cfFormat == CF_UNICODETEXT.0 {
                if let Some(ref utf16) = self.text_utf16 {
                    let bytes = utf16.len() * 2;
                    let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes)?;
                    let dst = GlobalLock(hmem) as *mut u16;
                    if dst.is_null() {
                        return Err(E_OUTOFMEMORY.into());
                    }
                    ptr::copy_nonoverlapping(utf16.as_ptr(), dst, utf16.len());
                    let _ = GlobalUnlock(hmem);
                    return Ok(STGMEDIUM {
                        tymed: TYMED_HGLOBAL.0 as u32,
                        u: STGMEDIUM_0 { hGlobal: hmem },
                        pUnkForRelease: ManuallyDrop::new(None),
                    });
                }
            } else if fmt.cfFormat == CF_HDROP.0 {
                if let Some(ref wide_files) = self.file_paths_utf16 {
                    let total = size_of::<DROPFILES>() + wide_files.len() * 2;
                    let hmem = GlobalAlloc(GMEM_MOVEABLE, total)?;
                    let dst = GlobalLock(hmem) as *mut u8;
                    if dst.is_null() {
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
            if fmt.cfFormat == CF_UNICODETEXT.0 && self.text_utf16.is_some() {
                S_OK
            } else if fmt.cfFormat == CF_HDROP.0 && self.file_paths_utf16.is_some() {
                S_OK
            } else {
                DV_E_FORMATETC
            }
        }
    }

    fn GetCanonicalFormatEtc(&self, _: *const FORMATETC, out: *mut FORMATETC) -> HRESULT {
        unsafe {
            if !out.is_null() {
                (*out).ptd = ptr::null_mut();
            }
        }
        DATA_S_SAMEFORMATETC
    }

    fn SetData(&self, _: *const FORMATETC, _: *const STGMEDIUM, _: BOOL) -> windows::core::Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn EnumFormatEtc(&self, _: u32) -> windows::core::Result<IEnumFORMATETC> {
        Err(E_NOTIMPL.into())
    }

    fn DAdvise(&self, _: *const FORMATETC, _: u32, _: Option<&IAdviseSink>) -> windows::core::Result<u32> {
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

pub fn build_data_object(text: Option<&str>, file_paths: Option<&[String]>) -> IDataObject {
    let text_utf16 = text.map(|t| t.encode_utf16().chain(Some(0)).collect());
    let file_paths_utf16 = file_paths.and_then(|paths| {
        if paths.is_empty() {
            return None;
        }
        let mut buf = Vec::new();
        for p in paths {
            buf.extend(p.encode_utf16());
            buf.push(0);
        }
        buf.push(0);
        Some(buf)
    });
    CopyBoxDragData {
        text_utf16,
        file_paths_utf16,
    }
    .into()
}

pub fn start_ole_drag(text: Option<&str>, file_paths: Option<&[String]>) -> bool {
    let data = build_data_object(text, file_paths);
    let src: IDropSource = CopyBoxDropSource.into();
    let mut effect = DROPEFFECT(0);
    unsafe {
        let hr = DoDragDrop(&data, &src, DROPEFFECT_COPY, &mut effect);
        hr == DRAGDROP_S_DROP
    }
}

pub fn verify_data_object_roundtrip(text: &str, file_path: &str) -> bool {
    let files = [file_path.to_string()];
    let obj = build_data_object(Some(text), Some(&files));
    let fmt_txt = FORMATETC {
        cfFormat: CF_UNICODETEXT.0,
        ptd: ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    let fmt_file = FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    unsafe { obj.QueryGetData(&fmt_txt) == S_OK && obj.QueryGetData(&fmt_file) == S_OK }
}
