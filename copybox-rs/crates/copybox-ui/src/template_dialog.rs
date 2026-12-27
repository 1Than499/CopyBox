use std::collections::HashMap;
use std::sync::Once;

use copybox_core::i18n::tr;
use copybox_core::macros::TemplateInputPrompt;
use copybox_core::theme::{get_spec, PaletteSpec, Rgba};
use copybox_win::window_fx::{get_window_long_ptr, set_window_long_ptr};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U;
use windows::Win32::Graphics::Direct2D::ID2D1HwndRenderTarget;
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetFocus, VK_BACK, VK_CONTROL, VK_DELETE, VK_END, VK_ESCAPE,
    VK_HOME, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_TAB, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW,
    IsWindow, LoadCursorW, PostQuitMessage, RegisterClassW, SendMessageW,
    SetForegroundWindow, ShowWindow, TranslateMessage, CS_HREDRAW, CS_VREDRAW,
    GWLP_USERDATA, HTCAPTION, IDC_ARROW, MSG, SW_SHOW, WM_CHAR, WM_CLOSE, WM_DESTROY,
    WM_IME_STARTCOMPOSITION, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_NCLBUTTONDOWN, WM_PAINT,
    WM_SIZE, WNDCLASSW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::gfx::{Canvas, FontRole, GfxContext, RectF, TextAlign, ThumbCache};
use crate::text_input::{position_ime_window, TextFieldState};

static REGISTER_TPL_CLASS: Once = Once::new();
const TPL_CLASS_NAME: PCWSTR = w!("CopyBoxTemplateInputDialog");

struct TplDialogData {
    gfx: GfxContext,
    rt: Option<ID2D1HwndRenderTarget>,
    spec: PaletteSpec,
    lang: String,
    prompts: Vec<TemplateInputPrompt>,
    fields: Vec<TextFieldState>,
    focused_idx: usize,
    field_rects: Vec<RectF>,
    ok_rect: RectF,
    cancel_rect: RectF,
    header_rect: RectF,
    hover_pt: Option<(f32, f32)>,
    caret_anchor: (f32, f32),
    dpi_scale: f32,
    done: bool,
    confirmed: bool,
}

/// Shows a native Direct2D + IMM32 modal dialog for `{{input:Field=Default}}` prompts.
pub fn show_template_input_dialog(
    prompts: &[TemplateInputPrompt],
    theme_mode: &str,
    lang: &str,
) -> Option<HashMap<String, String>> {
    if prompts.is_empty() {
        return Some(HashMap::new());
    }
    let gfx = GfxContext::new().ok()?;
    let spec = get_spec(theme_mode);

    unsafe {
        let hinst = GetModuleHandleW(None).ok()?;
        REGISTER_TPL_CLASS.call_once(|| {
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(tpl_wnd_proc),
                hInstance: hinst.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: TPL_CLASS_NAME,
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);
        });

        let mon = copybox_win::window_fx::get_target_monitor_bounds("FollowCursor");
        let dpi_scale = mon.dpi_scale_x.max(1.0) as f32;
        let visible_fields = prompts.len().min(7);
        let dip_w = 380.0f32;
        let dip_h = 108.0 + visible_fields as f32 * 58.0;
        let px_w = (dip_w * dpi_scale).round() as i32;
        let px_h = (dip_h * dpi_scale).round() as i32;
        let wx = mon.work_rect.left + ((mon.work_rect.right - mon.work_rect.left) - px_w) / 2;
        let wy = mon.work_rect.top + ((mon.work_rect.bottom - mon.work_rect.top) - px_h) / 2;

        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            TPL_CLASS_NAME,
            w!("CopyBox Template Input"),
            WS_POPUP,
            wx,
            wy,
            px_w,
            px_h,
            None,
            None,
            hinst,
            None,
        )
        .ok()?;

        copybox_win::window_fx::apply_window_backdrop(hwnd, "Default", !spec.is_light, true);
        let rt = gfx
            .create_hwnd_target(hwnd, px_w as u32, px_h as u32, 96.0 * dpi_scale)
            .ok();

        let fields: Vec<TextFieldState> = prompts
            .iter()
            .map(|p| TextFieldState::new(&p.default_value))
            .collect();

        let mut data = Box::new(TplDialogData {
            gfx,
            rt,
            spec,
            lang: lang.to_string(),
            prompts: prompts.to_vec(),
            fields,
            focused_idx: 0,
            field_rects: vec![RectF::default(); prompts.len()],
            ok_rect: RectF::default(),
            cancel_rect: RectF::default(),
            header_rect: RectF::new(0.0, 0.0, dip_w, 40.0),
            hover_pt: None,
            caret_anchor: (24.0, 82.0),
            dpi_scale,
            done: false,
            confirmed: false,
        });

        let raw_ptr = &mut *data as *mut TplDialogData;
        set_window_long_ptr(hwnd, GWLP_USERDATA, raw_ptr as isize);

        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(hwnd);
        let _ = InvalidateRect(hwnd, None, false);

        // Local modal Win32 message loop until confirmed, cancelled, or window closed (Alt+F4 safe!)
        let mut msg = MSG::default();
        while !data.done {
            let ret = GetMessageW(&mut msg, None, 0, 0);
            if ret.0 <= 0 {
                if ret.0 == 0 {
                    PostQuitMessage(msg.wParam.0 as i32);
                }
                break;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        if IsWindow(hwnd).as_bool() {
            set_window_long_ptr(hwnd, GWLP_USERDATA, 0);
            data.rt = None;
            let _ = DestroyWindow(hwnd);
        } else {
            data.rt = None;
        }

        if data.confirmed {
            let mut out = HashMap::new();
            for (p, f) in data.prompts.iter().zip(data.fields.iter()) {
                out.insert(p.key.clone(), f.text.clone());
            }
            Some(out)
        } else {
            None
        }
    }
}

unsafe fn get_tpl_data(hwnd: HWND) -> Option<&'static mut TplDialogData> {
    let ptr = get_window_long_ptr(hwnd, GWLP_USERDATA) as *mut TplDialogData;
    if ptr.is_null() {
        None
    } else {
        Some(&mut *ptr)
    }
}

unsafe extern "system" fn tpl_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            if let Some(d) = get_tpl_data(hwnd) {
                paint_tpl_dialog(hwnd, d);
            }
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_SIZE => {
            if let Some(d) = get_tpl_data(hwnd) {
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
            if let Some(d) = get_tpl_data(hwnd) {
                let px = (lparam.0 & 0xFFFF) as i16 as f32 / d.dpi_scale;
                let py = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / d.dpi_scale;
                let prev_btns = d
                    .hover_pt
                    .map(|(ox, oy)| (d.ok_rect.contains(ox, oy), d.cancel_rect.contains(ox, oy)));
                let next_btns = Some((d.ok_rect.contains(px, py), d.cancel_rect.contains(px, py)));
                d.hover_pt = Some((px, py));
                if prev_btns != next_btns {
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let mut should_drag_header = false;
            if let Some(d) = get_tpl_data(hwnd) {
                let px = (lparam.0 & 0xFFFF) as i16 as f32 / d.dpi_scale;
                let py = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / d.dpi_scale;
                if d.ok_rect.contains(px, py) {
                    d.confirmed = true;
                    d.done = true;
                    return LRESULT(0);
                }
                if d.cancel_rect.contains(px, py) {
                    d.confirmed = false;
                    d.done = true;
                    return LRESULT(0);
                }
                for (i, r) in d.field_rects.iter().enumerate() {
                    if r.contains(px, py) {
                        d.focused_idx = i;
                        let _ = InvalidateRect(hwnd, None, false);
                        return LRESULT(0);
                    }
                }
                if d.header_rect.contains(px, py) {
                    should_drag_header = true;
                }
            }
            // Drop `&mut TplDialogData` BEFORE synchronous `SendMessageW(HTCAPTION)` to avoid re-entrant aliasing UB!
            if should_drag_header {
                let _ = ReleaseCapture();
                let _ =
                    SendMessageW(hwnd, WM_NCLBUTTONDOWN, WPARAM(HTCAPTION as usize), LPARAM(0));
            }
            LRESULT(0)
        }
        WM_IME_STARTCOMPOSITION => {
            if let Some(d) = get_tpl_data(hwnd) {
                position_ime_window(hwnd, d.caret_anchor.0, d.caret_anchor.1, d.dpi_scale);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_KEYDOWN => {
            if let Some(d) = get_tpl_data(hwnd) {
                let vk = wparam.0 as u16;
                let ctrl = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                let shift = (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
                if vk == VK_ESCAPE.0 {
                    d.confirmed = false;
                    d.done = true;
                } else if vk == VK_RETURN.0 {
                    d.confirmed = true;
                    d.done = true;
                } else if vk == VK_TAB.0 && !d.fields.is_empty() {
                    if shift {
                        d.focused_idx = (d.focused_idx + d.fields.len() - 1) % d.fields.len();
                    } else {
                        d.focused_idx = (d.focused_idx + 1) % d.fields.len();
                    }
                } else if ctrl && vk == VK_V.0 {
                    if let Some(clip) = copybox_win::clipboard::get_clipboard_text() {
                        let single = clip.replace(['\r', '\n'], " ");
                        if let Some(f) = d.fields.get_mut(d.focused_idx) {
                            f.insert_str(&single);
                        }
                    }
                } else if let Some(f) = d.fields.get_mut(d.focused_idx) {
                    if vk == VK_BACK.0 {
                        f.backspace();
                    } else if vk == VK_DELETE.0 {
                        f.delete();
                    } else if vk == VK_LEFT.0 {
                        f.move_left();
                    } else if vk == VK_RIGHT.0 {
                        f.move_right();
                    } else if vk == VK_HOME.0 {
                        f.move_home();
                    } else if vk == VK_END.0 {
                        f.move_end();
                    }
                }
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_CHAR => {
            if let Some(d) = get_tpl_data(hwnd) {
                if let Some(ch) = char::from_u32(wparam.0 as u32) {
                    if !ch.is_control() {
                        if let Some(f) = d.fields.get_mut(d.focused_idx) {
                            f.insert_char(ch);
                            let _ = InvalidateRect(hwnd, None, false);
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            if let Some(d) = get_tpl_data(hwnd) {
                d.confirmed = false;
                d.done = true;
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            if let Some(d) = get_tpl_data(hwnd) {
                d.done = true;
            }
            set_window_long_ptr(hwnd, GWLP_USERDATA, 0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn paint_tpl_dialog(hwnd: HWND, d: &mut TplDialogData) {
    let mut rc = RECT::default();
    if GetClientRect(hwnd, &mut rc).is_err() {
        return;
    }
    let dip_w = (rc.right - rc.left) as f32 / d.dpi_scale;
    let dip_h = (rc.bottom - rc.top) as f32 / d.dpi_scale;

    if d.rt.is_none() {
        let px_w = (rc.right - rc.left).max(1) as u32;
        let px_h = (rc.bottom - rc.top).max(1) as u32;
        d.rt = d.gfx.create_hwnd_target(hwnd, px_w, px_h, 96.0 * d.dpi_scale).ok();
    }
    let Some(ref rt) = d.rt else { return };
    rt.BeginDraw();
    let mut thumbs = ThumbCache::new();
    let base: &windows::Win32::Graphics::Direct2D::ID2D1RenderTarget = rt;
    let c = Canvas::new(&d.gfx, base, &mut thumbs);

    let bg = d.spec.canvas.with_alpha(255);
    let border = d.spec.border.with_alpha(255);
    let input_bg = d.spec.input_bg.with_alpha(255);
    let text_p = d.spec.text_primary.with_alpha(255);
    let text_s = d.spec.text_secondary.with_alpha(255);
    let accent = d.spec.accent.with_alpha(255);

    c.clear(bg);
    c.stroke_rounded(RectF::new(0.5, 0.5, dip_w - 1.0, dip_h - 1.0), 10.0, 1.0, border);
    c.draw_text(
        tr(&d.lang, "TemplateDialogTitle"),
        RectF::new(16.0, 10.0, dip_w - 32.0, 24.0),
        FontRole::Title13Semi,
        text_p,
        TextAlign::Left,
        true,
    );
    c.draw_line(14.0, 40.0, dip_w - 14.0, 40.0, 1.0, border);

    let mut y = 50.0;
    for (i, prompt) in d.prompts.iter().enumerate().take(7) {
        c.draw_text(
            &prompt.label,
            RectF::new(16.0, y, dip_w - 32.0, 18.0),
            FontRole::Ui115,
            text_s,
            TextAlign::Left,
            true,
        );
        y += 20.0;
        let fr = RectF::new(16.0, y, dip_w - 32.0, 30.0);
        if i < d.field_rects.len() {
            d.field_rects[i] = fr;
        }
        let focused = d.focused_idx == i;
        c.fill_rounded(fr, 6.0, input_bg);
        c.stroke_rounded(fr.inset(0.5), 6.0, 1.0, if focused { accent } else { border });

        let field = &d.fields[i];
        let tr_r = RectF::new(fr.x + 10.0, fr.y, fr.w - 20.0, fr.h);
        if !field.text.is_empty() {
            c.draw_text(&field.text, tr_r, FontRole::Ui115, text_p, TextAlign::Left, true);
        }
        if focused {
            let cx = (tr_r.x + c.gfx.measure_text_width(field.prefix_up_to_cursor(), FontRole::Ui115))
                .min(tr_r.x + tr_r.w - 1.0);
            let cy = fr.y + 7.0;
            c.draw_line(cx, cy, cx, cy + 16.0, 1.3, accent);
            d.caret_anchor = (cx, cy + 18.0);
        }
        y += 38.0;
    }

    let cancel_r = RectF::new(dip_w - 154.0, dip_h - 42.0, 64.0, 28.0);
    let ok_r = RectF::new(dip_w - 82.0, dip_h - 42.0, 66.0, 28.0);
    d.cancel_rect = cancel_r;
    d.ok_rect = ok_r;

    let cancel_h = d.hover_pt.map(|(x, y)| cancel_r.contains(x, y)).unwrap_or(false);
    let ok_h = d.hover_pt.map(|(x, y)| ok_r.contains(x, y)).unwrap_or(false);

    c.fill_rounded(
        cancel_r,
        6.0,
        if cancel_h {
            d.spec.surface_hover.with_alpha(255)
        } else {
            d.spec.surface.with_alpha(255)
        },
    );
    c.stroke_rounded(cancel_r.inset(0.5), 6.0, 1.0, border);
    c.draw_text(
        tr(&d.lang, "BtnCancel"),
        cancel_r,
        FontRole::Ui115,
        text_p,
        TextAlign::Center,
        true,
    );

    c.fill_rounded(
        ok_r,
        6.0,
        if ok_h {
            Rgba::new(
                accent.r.saturating_add(16),
                accent.g.saturating_add(16),
                accent.b.saturating_add(16),
                255,
            )
        } else {
            accent
        },
    );
    c.draw_text(
        tr(&d.lang, "TemplateDialogConfirm"),
        ok_r,
        FontRole::Ui115Med,
        Rgba::new(255, 255, 255, 255),
        TextAlign::Center,
        true,
    );

    if rt.EndDraw(None, None).is_err() {
        // Recover cleanly from D2DERR_RECREATE_TARGET (screen lock / RDP / GPU TDR)
        d.rt = None;
        let _ = InvalidateRect(hwnd, None, false);
    }
}
