//! A click-through label that follows the pointer, so it is always clear when Bhai is driving.
use super::{Phase, Shared};
use std::sync::OnceLock;
use windows::{
    core::w,
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::*,
    },
};

const W: i32 = 380;
const H: i32 = 64;
const CLEAR: COLORREF = COLORREF(0x00FF00FF);
static SHARED: OnceLock<&'static Shared> = OnceLock::new();

fn caption() -> Option<(String, COLORREF)> {
    let v = SHARED.get()?.view();
    let (text, color) = match v.phase {
        Phase::Acting => (v.doing.clone(), 0x00F6823B),
        Phase::Looking | Phase::Thinking => ("Thinking…".into(), 0x00F6823B),
        Phase::Waiting if v.request.is_some() => ("Waiting for your OK".into(), 0x000B9EF5),
        _ => return None,
    };
    Some((text, COLORREF(color)))
}

unsafe extern "system" fn procedure(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => {
            let p = super::input::cursor();
            let show = caption().is_some();
            if show {
                let _ = SetWindowPos(h, Some(HWND_TOPMOST), p.x - 32, p.y - 32, W, H, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                let _ = InvalidateRect(Some(h), None, false);
            } else {
                let _ = ShowWindow(h, SW_HIDE);
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut paint);
            // Draw off screen first so the label does not flicker.
            let memory = CreateCompatibleDC(Some(dc));
            let bitmap = CreateCompatibleBitmap(dc, W, H);
            let old = SelectObject(memory, bitmap.into());
            draw(memory);
            let _ = BitBlt(dc, 0, 0, W, H, Some(memory), 0, 0, SRCCOPY);
            SelectObject(memory, old);
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(memory);
            let _ = EndPaint(h, &paint);
            LRESULT(0)
        }
        _ => DefWindowProcW(h, msg, w, l),
    }
}

unsafe fn draw(dc: HDC) {
    let all = RECT { left: 0, top: 0, right: W, bottom: H };
    let clear = CreateSolidBrush(CLEAR);
    FillRect(dc, &all, clear);
    let _ = DeleteObject(clear.into());
    let Some((text, color)) = caption() else { return };

    let ring = CreatePen(PS_SOLID, 4, color);
    let old_pen = SelectObject(dc, ring.into());
    let old_brush = SelectObject(dc, GetStockObject(NULL_BRUSH));
    let _ = Ellipse(dc, 12, 12, 52, 52);

    let font = CreateFontW(-15, 0, 0, 0, 600, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
    let old_font = SelectObject(dc, font.into());
    let mut line: Vec<u16> = text.encode_utf16().collect();
    let mut size = RECT { left: 0, top: 0, right: W - 90, bottom: 24 };
    DrawTextW(dc, &mut line.clone(), &mut size, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
    let right = (72 + size.right + 12).min(W - 2);
    let pill = CreateSolidBrush(COLORREF(0x002A1F1B));
    let edge = CreatePen(PS_SOLID, 1, COLORREF(0x002A1F1B));
    SelectObject(dc, pill.into());
    SelectObject(dc, edge.into());
    let _ = RoundRect(dc, 60, 18, right, 46, 14, 14);
    SetBkMode(dc, TRANSPARENT);
    SetTextColor(dc, COLORREF(0x00FFFFFF));
    let mut area = RECT { left: 72, top: 18, right: right - 10, bottom: 46 };
    DrawTextW(dc, &mut line, &mut area, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX);

    SelectObject(dc, old_font);
    SelectObject(dc, old_brush);
    SelectObject(dc, old_pen);
    for o in [HGDIOBJ::from(ring), font.into(), pill.into(), edge.into()] {
        let _ = DeleteObject(o);
    }
}

pub fn run(shared: &'static Shared) {
    let _ = SHARED.set(shared);
    unsafe {
        let Ok(module) = GetModuleHandleW(None) else { return };
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: module.into(),
            lpszClassName: w!("BhaiPointer"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let Ok(h) = CreateWindowExW(style, w!("BhaiPointer"), w!(""), WS_POPUP, 0, 0, W, H, None, None, Some(module.into()), None) else { return };
        let _ = SetLayeredWindowAttributes(h, CLEAR, 245, LWA_COLORKEY | LWA_ALPHA);
        let _ = SetWindowDisplayAffinity(h, WDA_EXCLUDEFROMCAPTURE);
        SetTimer(Some(h), 1, 16, None);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
    }
}
