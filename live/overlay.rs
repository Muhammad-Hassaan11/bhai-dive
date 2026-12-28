//! A click-through label that follows the pointer, so it is always clear when Bhai is driving.
use super::{Phase, Shared};
use std::sync::OnceLock;
use windows::{
    core::w,
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::*,
    },
};

const W: i32 = 380;
const H: i32 = 64;
/// Windows colors are blue, green, red.
const RED: u32 = 0x002626DC;
const CLEAR: COLORREF = COLORREF(0x00FF00FF);
static SHARED: OnceLock<&'static Shared> = OnceLock::new();

fn caption() -> Option<(String, COLORREF)> {
    let v = SHARED.get()?.view();
    let (text, color) = match v.phase {
        Phase::Acting => (v.doing.clone(), RED),
        Phase::Looking | Phase::Thinking => ("Reading the screen".into(), RED),
        Phase::Waiting if v.request.is_some() => ("Waiting for your OK".into(), RED),
        Phase::Waiting if v.question.is_some() => ("Waiting for your answer".into(), RED),
        Phase::Yielding | Phase::Paused => ("Paused. You have control".into(), RED),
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
                let _ = SetWindowPos(h, Some(HWND_TOPMOST), p.x - 32, p.y - 8, W, H, SWP_NOACTIVATE | SWP_SHOWWINDOW);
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

    // A large red arrow whose tip sits exactly on the real pointer.
    let ring = CreatePen(PS_SOLID, 3, COLORREF(0x00FFFFFF));
    let fill = CreateSolidBrush(color);
    let old_pen = SelectObject(dc, ring.into());
    let old_brush = SelectObject(dc, fill.into());
    let arrow = [(0, 0), (0, 40), (10, 31), (17, 47), (25, 43), (18, 28), (31, 27)]
        .map(|(x, y)| POINT { x: 32 + x, y: 8 + y });
    let _ = Polygon(dc, &arrow);

    let font = CreateFontW(-15, 0, 0, 0, 600, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
    let old_font = SelectObject(dc, font.into());
    let mut line: Vec<u16> = text.encode_utf16().collect();
    let mut size = RECT { left: 0, top: 0, right: W - 102, bottom: 24 };
    DrawTextW(dc, &mut line.clone(), &mut size, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
    let right = (84 + size.right + 12).min(W - 2);
    let pill = CreateSolidBrush(COLORREF(0x001C1C1C));
    let edge = CreatePen(PS_SOLID, 1, COLORREF(0x001C1C1C));
    SelectObject(dc, pill.into());
    SelectObject(dc, edge.into());
    let _ = RoundRect(dc, 72, 18, right, 46, 14, 14);
    SetBkMode(dc, TRANSPARENT);
    SetTextColor(dc, COLORREF(0x00FFFFFF));
    let mut area = RECT { left: 84, top: 18, right: right - 10, bottom: 46 };
    DrawTextW(dc, &mut line, &mut area, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX);

    SelectObject(dc, old_font);
    SelectObject(dc, old_brush);
    SelectObject(dc, old_pen);
    for o in [HGDIOBJ::from(ring), fill.into(), font.into(), pill.into(), edge.into()] {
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
