//! What Bhai can see: one window's identity, its accessible controls and a picture of its monitor.
use anyhow::{ensure, Context, Result};
use image::{codecs::jpeg::JpegEncoder, imageops, RgbImage};
use std::ffi::c_void;
use windows::{
    core::{Interface, PWSTR},
    Win32::{
        Foundation::{CloseHandle, HWND, POINT, RECT},
        Graphics::{
            Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED},
            Gdi::{
                BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
                GetDIBits, GetMonitorInfoW, MonitorFromWindow, ReleaseDC, SelectObject, BITMAPINFO,
                BITMAPINFOHEADER, CAPTUREBLT, DIB_RGB_COLORS, MONITORINFO,
                MONITOR_DEFAULTTOPRIMARY, SRCCOPY,
            },
        },
        System::{
            Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED},
            Variant::{VARIANT, VT_BSTR},
            Threading::{
                GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
                PROCESS_QUERY_LIMITED_INFORMATION,
            },
        },
        UI::{Accessibility::*, WindowsAndMessaging::*},
    },
};

const MAX_WIDTH: u32 = 1280;
const MAX_CONTROLS: usize = 140;
const MAX_TEXT: usize = 7000;

#[derive(Clone, Debug)]
pub struct Control {
    pub name: String,
    pub kind: &'static str,
    pub value: String,
    pub rect: RECT,
    pub secret: bool,
    pub focused: bool,
}

impl Control {
    pub fn center(&self) -> POINT {
        POINT {
            x: (self.rect.left + self.rect.right) / 2,
            y: (self.rect.top + self.rect.bottom) / 2,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Window {
    pub handle: isize,
    pub title: String,
    pub process: String,
    pub rect: RECT,
}

pub struct Frame {
    pub window: Window,
    pub monitor: RECT,
    pub width: u32,
    pub height: u32,
    pub jpeg: Vec<u8>,
    pub controls: Vec<Control>,
    /// Readable text on screen, so small print and captions are exact instead of guessed.
    pub text: String,
    thumb: Vec<u8>,
}

impl Frame {
    /// Image position to desktop pixels. `per_mille` is for models that answer on a 0-1000 grid.
    pub fn to_screen(&self, x: f64, y: f64, per_mille: bool) -> Result<POINT> {
        let (w, h) = if per_mille {
            (1000., 1000.)
        } else {
            (self.width as f64, self.height as f64)
        };
        ensure!(
            (0. ..=w).contains(&x) && (0. ..=h).contains(&y),
            "Position {x},{y} is outside the picture"
        );
        let m = &self.monitor;
        Ok(POINT {
            x: m.left + ((x / w) * (m.right - m.left - 1) as f64).round() as i32,
            y: m.top + ((y / h) * (m.bottom - m.top - 1) as f64).round() as i32,
        })
    }

    /// True when nothing visible changed, which means the last action had no effect.
    pub fn looks_like(&self, other: &Frame) -> bool {
        let seen = |f: &Frame| -> Vec<(String, String)> {
            f.controls.iter().map(|c| (c.name.clone(), c.value.clone())).collect()
        };
        self.window.handle == other.window.handle
            && self.window.title == other.window.title
            && self.thumb.len() == other.thumb.len()
            && self.thumb.iter().zip(&other.thumb).all(|(a, b)| a.abs_diff(*b) < 6)
            && seen(self) == seen(other)
    }

    #[cfg(test)]
    pub fn synthetic(monitor: RECT, width: u32, height: u32, controls: Vec<Control>) -> Self {
        Frame { window: Window::default(), monitor, width, height, jpeg: vec![1, 2, 3], controls, text: String::new(), thumb: vec![] }
    }
}

fn hwnd(handle: isize) -> HWND {
    HWND(handle as *mut c_void)
}

fn pid(h: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    pid
}

fn process_name(h: HWND) -> String {
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid(h)) else {
            return "unknown".into();
        };
        let mut buffer = [0u16; 1024];
        let mut len = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        if ok.is_err() {
            return "unknown".into();
        }
        let path = String::from_utf16_lossy(&buffer[..len as usize]);
        let file = path.rsplit('\\').next().unwrap_or("unknown");
        file.strip_suffix(".exe").or(file.strip_suffix(".EXE")).unwrap_or(file).into()
    }
}

fn describe(h: HWND) -> Window {
    let mut text = [0u16; 512];
    let mut rect = RECT::default();
    let len = unsafe {
        let _ = GetWindowRect(h, &mut rect);
        GetWindowTextW(h, &mut text)
    };
    Window {
        handle: h.0 as isize,
        title: clean(&String::from_utf16_lossy(&text[..len.max(0) as usize]), 160),
        process: process_name(h),
        rect,
    }
}

fn cloaked(h: HWND) -> bool {
    let mut value = 0u32;
    unsafe { DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut value as *mut _ as *mut c_void, 4) }.is_ok()
        && value != 0
}

/// The front window that isn't Bhai's own panel.
pub fn target() -> Window {
    unsafe {
        let me = GetCurrentProcessId();
        let front = GetForegroundWindow();
        if !front.is_invalid() && pid(front) != me {
            return describe(front);
        }
        let mut next = GetTopWindow(None);
        while let Ok(h) = next {
            let mut r = RECT::default();
            let _ = GetWindowRect(h, &mut r);
            let tool = GetWindowLongW(h, GWL_EXSTYLE) as u32 & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0);
            if IsWindowVisible(h).as_bool()
                && !IsIconic(h).as_bool()
                && pid(h) != me
                && tool == 0
                && r.right - r.left > 60
                && r.bottom - r.top > 60
                && GetWindowTextLengthW(h) > 0
                && !cloaked(h)
            {
                return describe(h);
            }
            next = GetWindow(h, GW_HWNDNEXT);
        }
        describe(GetShellWindow())
    }
}

/// Bring the planned window back after the user clicked Bhai's panel.
pub fn refocus(window: &Window) {
    unsafe {
        if pid(GetForegroundWindow()) == GetCurrentProcessId() {
            let _ = SetForegroundWindow(hwnd(window.handle));
            std::thread::sleep(std::time::Duration::from_millis(120));
        }
    }
}

/// Same window, same place, and really in front.
pub fn still_current(window: &Window) -> bool {
    unsafe {
        let front = GetForegroundWindow();
        let mut rect = RECT::default();
        let _ = GetWindowRect(hwnd(window.handle), &mut rect);
        front.0 as isize == window.handle && rect == window.rect
    }
}

/// Hides payment card numbers in text: 13 to 19 digits that pass the card checksum.
fn mask(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = chars.clone();
    let mut i = 0;
    while i < chars.len() {
        if !chars[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let mut digits = vec![];
        let mut end = i;
        while end < chars.len() && (chars[end].is_ascii_digit() || (matches!(chars[end], ' ' | '-') && chars.get(end + 1).is_some_and(|c| c.is_ascii_digit()))) {
            if let Some(d) = chars[end].to_digit(10) {
                digits.push(d);
            }
            end += 1;
        }
        let sum: u32 = digits.iter().rev().enumerate().map(|(n, d)| if n % 2 == 0 { *d } else { d * 2 / 10 + d * 2 % 10 }).sum();
        if (13..=19).contains(&digits.len()) && sum % 10 == 0 {
            out[i..end].iter_mut().filter(|c| c.is_ascii_digit()).for_each(|c| *c = '•');
        }
        i = end;
    }
    out.into_iter().collect()
}

fn clean(s: &str, max: usize) -> String {
    let flat: String = s
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .filter(|c| !matches!(*c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        .collect();
    let flat = mask(&flat.split_whitespace().collect::<Vec<_>>().join(" "));
    if flat.chars().count() > max {
        flat.chars().take(max).collect::<String>() + "…"
    } else {
        flat
    }
}

fn string(v: &VARIANT) -> String {
    unsafe {
        let inner = &v.Anonymous.Anonymous;
        if inner.vt == VT_BSTR {
            String::from_utf16_lossy(&inner.Anonymous.bstrVal)
        } else {
            String::new()
        }
    }
}

/// A cheap fingerprint of the screen, used to notice that it changed.
pub struct Glance {
    handle: isize,
    title: String,
    thumb: Vec<u8>,
}

pub fn glance() -> Result<Glance> {
    let w = target();
    let picture = capture(&monitor(&w)?)?;
    let thumb = imageops::grayscale(&imageops::thumbnail(&picture, 96, 54)).into_raw();
    Ok(Glance { handle: w.handle, title: w.title, thumb })
}

impl Glance {
    /// A blinking caret or a clock is not a change. A scroll, a new page or another window is.
    pub fn changed(&self, now: &Glance) -> bool {
        let moved = self.thumb.iter().zip(&now.thumb).filter(|(a, b)| a.abs_diff(**b) > 14).count();
        self.handle != now.handle || self.title != now.title || moved * 25 > self.thumb.len()
    }
}

fn kind(id: UIA_CONTROLTYPE_ID) -> Option<&'static str> {
    #[allow(non_upper_case_globals)]
    Some(match id {
        UIA_ButtonControlTypeId | UIA_SplitButtonControlTypeId => "button",
        UIA_CheckBoxControlTypeId => "checkbox",
        UIA_ComboBoxControlTypeId => "dropdown",
        UIA_EditControlTypeId => "field",
        UIA_DocumentControlTypeId => "document",
        UIA_HyperlinkControlTypeId => "link",
        UIA_ListItemControlTypeId | UIA_DataItemControlTypeId => "item",
        UIA_MenuItemControlTypeId => "menu",
        UIA_RadioButtonControlTypeId => "radio",
        UIA_SliderControlTypeId => "slider",
        UIA_TabItemControlTypeId => "tab",
        UIA_TreeItemControlTypeId => "tree item",
        _ => return None,
    })
}

pub struct Eyes {
    automation: IUIAutomation,
    request: IUIAutomationCacheRequest,
    condition: IUIAutomationCondition,
}

impl Eyes {
    /// Must be created and used on one thread.
    pub fn open() -> Result<Self> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let automation: IUIAutomation =
                CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
            // A hung app must not hang Bhai.
            if let Ok(a) = automation.cast::<IUIAutomation2>() {
                let _ = a.SetConnectionTimeout(1500);
                let _ = a.SetTransactionTimeout(2500);
            }
            let request = automation.CreateCacheRequest()?;
            for p in [
                UIA_NamePropertyId,
                UIA_ControlTypePropertyId,
                UIA_BoundingRectanglePropertyId,
                UIA_IsPasswordPropertyId,
                UIA_HasKeyboardFocusPropertyId,
                UIA_ValueValuePropertyId,
            ] {
                request.AddProperty(p)?;
            }
            let mut condition =
                automation.CreatePropertyCondition(UIA_IsOffscreenPropertyId, &false.into())?;
            for p in [UIA_IsEnabledPropertyId, UIA_IsControlElementPropertyId] {
                let next = automation.CreatePropertyCondition(p, &true.into())?;
                condition = automation.CreateAndCondition(&condition, &next)?;
            }
            Ok(Self { automation, request, condition })
        }
    }

    pub fn look(&self) -> Result<Frame> {
        let window = target();
        let monitor = monitor(&window)?;
        // Some apps expose no accessibility tree. The picture still works.
        let (controls, text) = self.controls(&window, &monitor).unwrap_or_default();
        let picture = capture(&monitor)?;
        let scale = (MAX_WIDTH as f32 / picture.width() as f32).min(1.);
        let (width, height) = (
            (picture.width() as f32 * scale).round() as u32,
            (picture.height() as f32 * scale).round() as u32,
        );
        // Whatever a password field shows, the model never sees it.
        let mut picture = picture;
        for c in controls.iter().filter(|c| c.secret) {
            let (l, t) = ((c.rect.left - monitor.left).max(0), (c.rect.top - monitor.top).max(0));
            let (w, h) = ((c.rect.right - monitor.left - l).max(0), (c.rect.bottom - monitor.top - t).max(0));
            let (w, h) = (w.min(picture.width() as i32 - l).max(0), h.min(picture.height() as i32 - t).max(0));
            let black = RgbImage::new(w as u32, h as u32);
            imageops::replace(&mut picture, &black, l as i64, t as i64);
        }
        let small = if scale < 1. {
            imageops::resize(&picture, width, height, imageops::FilterType::Triangle)
        } else {
            picture
        };
        let mut jpeg = vec![];
        JpegEncoder::new_with_quality(&mut jpeg, 78).encode_image(&small)?;
        let thumb = imageops::grayscale(&imageops::thumbnail(&small, 96, 54)).into_raw();
        Ok(Frame { window, monitor, width, height, jpeg, controls, text, thumb })
    }

    fn controls(&self, window: &Window, monitor: &RECT) -> Result<(Vec<Control>, String)> {
        let mut found = vec![];
        let mut text = String::new();
        unsafe {
            let root = self.automation.ElementFromHandle(hwnd(window.handle))?;
            let all = root.FindAllBuildCache(TreeScope_Descendants, &self.condition, &self.request)?;
            for i in 0..all.Length()? {
                let Ok(e) = all.GetElement(i) else { continue };
                let Ok(id) = e.CachedControlType() else { continue };
                if id == UIA_TextControlTypeId && text.len() < MAX_TEXT {
                    let r = e.CachedBoundingRectangle().unwrap_or_default();
                    let line = clean(&String::from_utf16_lossy(&e.CachedName().unwrap_or_default()), 1200);
                    if r.right > r.left && r.bottom > monitor.top && r.top < monitor.bottom && !line.is_empty() {
                        text += &line;
                        text.push('\n');
                    }
                }
                let Some(kind) = kind(id) else { continue };
                let rect = e.CachedBoundingRectangle().unwrap_or_default();
                let secret = e.CachedIsPassword().is_ok_and(|b| b.as_bool());
                let name = clean(&String::from_utf16_lossy(&e.CachedName().unwrap_or_default()), 90);
                let value = if secret || !matches!(kind, "field" | "dropdown" | "document" | "slider") {
                    String::new()
                } else {
                    e.GetCachedPropertyValue(UIA_ValueValuePropertyId)
                        
                        .map(|v| clean(&string(&v), 160))
                        .unwrap_or_default()
                };
                let c = Control {
                    focused: e.CachedHasKeyboardFocus().is_ok_and(|b| b.as_bool()),
                    name, kind, value, rect, secret,
                };
                let p = c.center();
                let visible = rect.right - rect.left > 2
                    && rect.bottom - rect.top > 2
                    && p.x >= monitor.left && p.x < monitor.right
                    && p.y >= monitor.top && p.y < monitor.bottom;
                let useful = !c.name.is_empty() || matches!(kind, "field" | "document" | "dropdown");
                if visible && useful && found.len() < MAX_CONTROLS {
                    found.push(c);
                }
            }
        }
        Ok((found, text))
    }

    /// Accessible names at a point, nearest first, and whether it is a password field.
    /// Clicking an unlabeled icon inside a Send button must still read as "Send".
    pub fn at(&self, p: POINT) -> (Vec<String>, bool) {
        unsafe {
            self.automation
                .ElementFromPoint(p)
                .map(|e| self.lineage(e))
                .unwrap_or_default()
        }
    }

    pub fn focused(&self) -> (Vec<String>, bool) {
        unsafe {
            self.automation
                .GetFocusedElement()
                .map(|e| self.lineage(e))
                .unwrap_or_default()
        }
    }

    unsafe fn lineage(&self, mut e: IUIAutomationElement) -> (Vec<String>, bool) {
        let mut names = vec![];
        let mut secret = false;
        let walker = self.automation.ControlViewWalker();
        for depth in 0..4 {
            let control = e.CurrentControlType().unwrap_or_default();
            // Stop at containers. A page called "Delete account" does not make its links risky.
            if depth > 0 && kind(control).is_none_or(|k| matches!(k, "document" | "field")) {
                break;
            }
            secret |= e.CurrentIsPassword().is_ok_and(|b| b.as_bool());
            let name = clean(&String::from_utf16_lossy(&e.CurrentName().unwrap_or_default()), 120);
            if !name.is_empty() && !names.contains(&name) {
                names.push(name);
            }
            match walker.as_ref().ok().and_then(|w| w.GetParentElement(&e).ok()) {
                Some(parent) => e = parent,
                None => break,
            }
        }
        (names, secret)
    }
}

fn monitor(window: &Window) -> Result<RECT> {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        let m = MonitorFromWindow(hwnd(window.handle), MONITOR_DEFAULTTOPRIMARY);
        ensure!(GetMonitorInfoW(m, &mut info).as_bool(), "Cannot read the display");
    }
    Ok(info.rcMonitor)
}

fn capture(m: &RECT) -> Result<RgbImage> {
    let (w, h) = (m.right - m.left, m.bottom - m.top);
    ensure!(w > 0 && h > 0, "Empty display");
    let mut bgra = vec![0u8; (w * h * 4) as usize];
    let lines = unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(memory, bitmap.into());
        let copied = BitBlt(memory, 0, 0, w, h, Some(screen), m.left, m.top, SRCCOPY | CAPTUREBLT);
        SelectObject(memory, old);
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let lines = GetDIBits(memory, bitmap, 0, h as u32, Some(bgra.as_mut_ptr() as *mut c_void), &mut info, DIB_RGB_COLORS);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        copied.context("Windows refused a screenshot. The screen may be locked")?;
        lines
    };
    ensure!(lines == h, "Incomplete screenshot");
    let rgb = bgra.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0]]).collect();
    RgbImage::from_raw(w as u32, h as u32, rgb).context("Bad screenshot size")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_numbers_are_hidden_and_other_numbers_are_not() {
        assert_eq!(clean("Card 4111 1111 1111 1111 ok", 90), "Card •••• •••• •••• •••• ok");
        assert_eq!(clean("Call 0300-1234567, total 8,580", 90), "Call 0300-1234567, total 8,580");
    }

    #[test]
    fn a_caret_is_not_a_screen_change_but_a_scroll_is() {
        let g = |thumb: Vec<u8>| Glance { handle: 1, title: "a".into(), thumb };
        let mut caret = vec![0; 5184];
        caret[7] = 255;
        assert!(!g(vec![0; 5184]).changed(&g(caret)));
        assert!(g(vec![0; 5184]).changed(&g([vec![90; 600], vec![0; 4584]].concat())));
    }

    #[test]
    fn positions_map_onto_a_scaled_second_monitor() {
        let m = RECT { left: -1920, top: 100, right: 0, bottom: 1180 };
        let f = Frame::synthetic(m, 1280, 720, vec![]);
        assert_eq!(f.to_screen(0., 0., false).unwrap(), POINT { x: -1920, y: 100 });
        assert_eq!(f.to_screen(1000., 1000., true).unwrap(), POINT { x: -1, y: 1179 });
        assert!(f.to_screen(1281., 5., false).is_err());
        assert!(f.to_screen(f64::NAN, 5., false).is_err());
    }
}
