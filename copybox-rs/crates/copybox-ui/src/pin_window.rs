use std::path::{Path, PathBuf};
use std::sync::Once;

use copybox_core::theme::Rgba;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D_SIZE_U};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap, ID2D1HwndRenderTarget, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_CONTROL,
    VK_ESCAPE,
};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW,
    GetWindowRect, LoadCursorW, RegisterClassW, SendMessageW, SetLayeredWindowAttributes,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW, GWLP_USERDATA,
    HTCAPTION, HWND_TOPMOST, IDC_SIZEALL, LWA_ALPHA, SWP_NOACTIVATE, SWP_NOZORDER, SW_SHOW,
    WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_NCLBUTTONDOWN, WM_PAINT, WM_RBUTTONUP, WM_SIZE, WNDCLASSW, WS_EX_LAYERED,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::gfx::{load_d2d_bitmap_scaled, Canvas, FontRole, GfxContext, RectF, TextAlign, ThumbCache};
use crate::icons::{draw_icon, IconKind};

static REGISTER_PIN_CLASS: Once = Once::new();
const PIN_CLASS_NAME: PCWSTR = w!("CopyBoxPinImageWindow");

struct PinWindowData {
    gfx: GfxContext,
    rt: Option<ID2D1HwndRenderTarget>,
    bitmap: Option<ID2D1Bitmap>,
    img_path: PathBuf,
    orig_w: u32,
    orig_h: u32,
    zoom: f32,
    opacity: f32,
    hovered: bool,
    tracking_mouse: bool,
    close_rect: RectF,
    dpi_scale: f32,
}

pub fn spawn_pin_image_window(image_path: &Path) -> bool {
    if !image_path.exists() {
        return false;
    }
    let Ok(gfx) = GfxContext::new() else {
        return false;
    };

    unsafe {
        let Ok(hinst) = GetModuleHandleW(None) else {
            return false;
        };
        REGISTER_PIN_CLASS.call_once(|| {
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
                lpfnWndProc: Some(pin_wnd_proc),
                hInstance: hinst.into(),
                hCursor: LoadCursorW(None, IDC_SIZEALL).unwrap_or_default(),
                lpszClassName: PIN_CLASS_NAME,
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);
        });

        let mon = copybox_win::window_fx::get_target_monitor_bounds("FollowCursor");
        let dpi_scale = mon.dpi_scale_x.max(1.0) as f32;
        let max_w = ((mon.work_rect.right - mon.work_rect.left) as f32 * 0.72).max(200.0);
        let max_h = ((mon.work_rect.bottom - mon.work_rect.top) as f32 * 0.72).max(200.0);

        // Probe image dimensions via WIC before creating window
        let (orig_w, orig_h) = probe_image_size(&gfx, image_path).unwrap_or((420, 300));
        let fit_scale = (max_w / orig_w as f32).min(max_h / orig_h as f32).min(1.0);
        let win_w = ((orig_w as f32 * fit_scale).round() as i32).max(120);
        let win_h = ((orig_h as f32 * fit_scale).round() as i32).max(90);

        let cx = mon.work_rect.left + ((mon.work_rect.right - mon.work_rect.left) - win_w) / 2;
        let cy = mon.work_rect.top + ((mon.work_rect.bottom - mon.work_rect.top) - win_h) / 2;

        let Ok(hwnd) = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            PIN_CLASS_NAME,
            w!("CopyBox Pin"),
            WS_POPUP,
            cx,
            cy,
            win_w,
            win_h,
            None,
            None,
            hinst,
            None,
        ) else {
            return false;
        };

        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
        copybox_win::window_fx::apply_window_backdrop(hwnd, "Default", true, true);

        let rt = gfx
            .create_hwnd_target(hwnd, win_w as u32, win_h as u32, 96.0 * dpi_scale)
            .ok();
        let bitmap = rt.as_ref().and_then(|target| {
            let base: &windows::Win32::Graphics::Direct2D::ID2D1RenderTarget = target;
            load_d2d_bitmap_scaled(&gfx.wic, base, image_path, 0).map(|(b, _, _)| b)
        });
        if bitmap.is_none() {
            let _ = DestroyWindow(hwnd);
            return false;
        }

        let data = Box::new(PinWindowData {
            gfx,
            rt,
            bitmap,
            img_path: image_path.to_path_buf(),
            orig_w,
            orig_h,
            zoom: fit_scale,
            opacity: 1.0,
            hovered: false,
            tracking_mouse: false,
            close_rect: RectF::default(),
            dpi_scale,
        });
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(data) as isize);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = InvalidateRect(hwnd, None, false);
        true
    }
}

fn probe_image_size(gfx: &GfxContext, path: &Path) -> Option<(u32, u32)> {
    unsafe {
        let wide: Vec<u16> = path
            .to_string_lossy()
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let dec = gfx
            .wic
            .CreateDecoderFromFilename(
                PCWSTR(wide.as_ptr()),
                None,
                windows::Win32::Foundation::GENERIC_READ,
                windows::Win32::Graphics::Imaging::WICDecodeMetadataCacheOnLoad,
            )
            .ok()?;
        let frame = dec.GetFrame(0).ok()?;
        let (mut w, mut h) = (0u32, 0u32);
        frame.GetSize(&mut w, &mut h).ok()?;
        if w > 0 && h > 0 {
            Some((w, h))
        } else {
            None
        }
    }
}

unsafe fn get_pin_data(hwnd: HWND) -> Option<&'static mut PinWindowData> {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PinWindowData;
    if ptr.is_null() {
        None
    } else {
        Some(&mut *ptr)
    }
}

unsafe extern "system" fn pin_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            if let Some(d) = get_pin_data(hwnd) {
                paint_pin_window(hwnd, d);
            }
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_SIZE => {
            if let Some(d) = get_pin_data(hwnd) {
                let mut rc = RECT::default();
                if GetClientRect(hwnd, &mut rc).is_ok() {
                    let w = (rc.right - rc.left).max(1) as u32;
                    let h = (rc.bottom - rc.top).max(1) as u32;
                    if let Some(ref rt) = d.rt {
                        let _ = rt.Resize(&D2D_SIZE_U { width: w, height: h });
                    }
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if let Some(d) = get_pin_data(hwnd) {
                if !d.tracking_mouse {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    let _ = TrackMouseEvent(&mut tme);
                    d.tracking_mouse = true;
                }
                if !d.hovered {
                    d.hovered = true;
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            if let Some(d) = get_pin_data(hwnd) {
                d.tracking_mouse = false;
                d.hovered = false;
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            if let Some(d) = get_pin_data(hwnd) {
                let px = (lparam.0 & 0xFFFF) as i16 as f32 / d.dpi_scale;
                let py = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / d.dpi_scale;
                if d.hovered && d.close_rect.contains(px, py) {
                    let _ = DestroyWindow(hwnd);
                    return LRESULT(0);
                }
            }
            let _ = ReleaseCapture();
            let _ = SendMessageW(hwnd, WM_NCLBUTTONDOWN, WPARAM(HTCAPTION as usize), LPARAM(0));
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK | WM_RBUTTONUP => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 as u16 == VK_ESCAPE.0 {
                let _ = DestroyWindow(hwnd);
                return LRESULT(0);
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            if let Some(d) = get_pin_data(hwnd) {
                let delta = ((wparam.0 >> 16) as i16) as f32 / 120.0;
                let ctrl_down = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                if ctrl_down {
                    d.opacity = (d.opacity + delta * 0.08).clamp(0.20, 1.0);
                    let a = (d.opacity * 255.0).round() as u8;
                    let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), a, LWA_ALPHA);
                    let _ = InvalidateRect(hwnd, None, false);
                } else {
                    let next_zoom = (d.zoom * if delta > 0.0 { 1.1 } else { 0.9 }).clamp(0.25, 3.5);
                    d.zoom = next_zoom;
                    let nw = ((d.orig_w as f32 * d.zoom).round() as i32).max(80);
                    let nh = ((d.orig_h as f32 * d.zoom).round() as i32).max(80);
                    let mut wr = RECT::default();
                    if GetWindowRect(hwnd, &mut wr).is_ok() {
                        let center = POINT {
                            x: (wr.left + wr.right) / 2,
                            y: (wr.top + wr.bottom) / 2,
                        };
                        let _ = SetWindowPos(
                            hwnd,
                            HWND_TOPMOST,
                            center.x - nw / 2,
                            center.y - nh / 2,
                            nw,
                            nh,
                            SWP_NOACTIVATE | SWP_NOZORDER,
                        );
                    }
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PinWindowData;
            if !ptr.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                // Drop D2D bitmap + render target cleanly to reclaim VRAM/RAM immediately
                let mut boxed = Box::from_raw(ptr);
                boxed.bitmap = None;
                boxed.rt = None;
                drop(boxed);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn paint_pin_window(hwnd: HWND, d: &mut PinWindowData) {
    let mut rc = RECT::default();
    if GetClientRect(hwnd, &mut rc).is_err() {
        return;
    }
    let px_w = (rc.right - rc.left).max(1) as u32;
    let px_h = (rc.bottom - rc.top).max(1) as u32;

    if d.rt.is_none() {
        d.rt = d
            .gfx
            .create_hwnd_target(hwnd, px_w, px_h, 96.0 * d.dpi_scale)
            .ok();
        if let Some(ref target) = d.rt {
            let base: &windows::Win32::Graphics::Direct2D::ID2D1RenderTarget = target;
            d.bitmap = load_d2d_bitmap_scaled(&d.gfx.wic, base, &d.img_path, 0).map(|(b, _, _)| b);
        }
    }

    let Some(ref rt) = d.rt else { return };
    let dip_w = px_w as f32 / d.dpi_scale;
    let dip_h = px_h as f32 / d.dpi_scale;

    rt.BeginDraw();
    rt.Clear(Some(&crate::gfx::d2d_color(Rgba::new(0x14, 0x14, 0x18, 255))));
    if let Some(ref bmp) = d.bitmap {
        let dest = D2D_RECT_F {
            left: 0.0,
            top: 0.0,
            right: dip_w,
            bottom: dip_h,
        };
        rt.DrawBitmap(bmp, Some(&dest), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
    }

    let mut thumbs = ThumbCache::new();
    let base: &windows::Win32::Graphics::Direct2D::ID2D1RenderTarget = rt;
    let canvas = Canvas::new(&d.gfx, base, &mut thumbs);
    canvas.stroke_rounded(
        RectF::new(0.5, 0.5, dip_w - 1.0, dip_h - 1.0),
        4.0,
        1.5,
        if d.hovered {
            Rgba::new(0x3B, 0x82, 0xF6, 220)
        } else {
            Rgba::new(0x45, 0x45, 0x52, 180)
        },
    );

    if d.hovered {
        // Close button top-right
        let cr = RectF::new((dip_w - 28.0).max(4.0), 6.0, 22.0, 22.0);
        d.close_rect = cr;
        canvas.fill_rounded(cr, 11.0, Rgba::new(0x11, 0x11, 0x14, 200));
        draw_icon(&canvas, IconKind::Close, cr.inset(5.0), Rgba::new(255, 255, 255, 240));

        // Bottom HUD zoom & opacity badge
        let hud = format!(
            "{:.0}% · {:.0}%",
            d.zoom * 100.0,
            d.opacity * 100.0
        );
        let hw = (d.gfx.measure_text_width(&hud, FontRole::Mono10) + 16.0).min(dip_w - 12.0);
        let hr = RectF::new(6.0, (dip_h - 24.0).max(6.0), hw, 18.0);
        canvas.fill_rounded(hr, 5.0, Rgba::new(0x11, 0x11, 0x14, 195));
        canvas.draw_text(
            &hud,
            hr,
            FontRole::Mono10,
            Rgba::new(244, 244, 245, 240),
            TextAlign::Center,
            true,
        );
    }

    if rt.EndDraw(None, None).is_err() {
        d.bitmap = None;
        d.rt = None;
    }
}
