//! What Bhai can see: one window's identity, its accessible controls and a picture of its monitor.
use anyhow::{ensure, Context, Result};
use image::{codecs::jpeg::JpegEncoder, imageops, RgbImage};
use std::{collections::VecDeque, ffi::c_void, time::{Duration, Instant}};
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

    /// The other way round, for telling a model where something is.
    pub fn position_of(&self, p: POINT, per_mille: bool) -> (i32, i32) {
        let (w, h) = if per_mille { (1000., 1000.) } else { (self.width as f64, self.height as f64) };
        let m = &self.monitor;
        let of = |v: i32, start: i32, end: i32, size: f64| (((v - start) as f64 / (end - start - 1).max(1) as f64) * size).round() as i32;
        (of(p.x, m.left, m.right, w), of(p.y, m.top, m.bottom, h))
    }

    /// True when these words can be seen now. With a picture the text may be only in the picture.
    pub fn shows(&self, words: &str) -> bool {
        let known = [&self.window.title, &self.text].into_iter().chain(self.controls.iter().flat_map(|c| [&c.name, &c.value]));
        words.trim().chars().count() >= 3 && (!self.jpeg.is_empty() || known.into_iter().any(|k| same_words(k, words)))
    }

    pub fn fingerprint(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (self.window.handle, &self.window.title, &self.text).hash(&mut h);
        for c in &self.controls {
            (&c.name, &c.value).hash(&mut h);
        }
        h.finish()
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
            && self.text == other.text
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

/// The windows an owner could switch to, front ones first.
pub fn windows_open() -> Vec<Window> {
    let mut all = vec![];
    unsafe {
        let mut next = GetTopWindow(None);
        while let Ok(h) = next {
            let tool = GetWindowLongW(h, GWL_EXSTYLE) as u32 & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0);
            if IsWindowVisible(h).as_bool() && pid(h) != GetCurrentProcessId() && tool == 0 && GetWindowTextLengthW(h) > 0 && !cloaked(h) {
                all.push(describe(h));
            }
            next = GetWindow(h, GW_HWNDNEXT);
        }
    }
    all
}

/// Brings a window to the front. Windows allows it only right after a key, so the caller has
/// to press one first.
/// True when something of another program, such as the taskbar, lies over this window there.
pub fn covered_by_other(window: &Window, p: POINT) -> bool {
    unsafe {
        let there = GetAncestor(WindowFromPoint(p), GA_ROOT);
        if there.is_invalid() || there.0 as isize == window.handle {
            return false;
        }
        let owner = pid(there);
        owner != pid(hwnd(window.handle)) && owner != GetCurrentProcessId()
    }
}

/// Where this window can be clicked. The taskbar lies over the rest, unless it fills the screen.
fn reachable(window: &Window, monitor: &RECT) -> RECT {
    let r = window.rect;
    if r.left <= monitor.left && r.top <= monitor.top && r.right >= monitor.right && r.bottom >= monitor.bottom {
        return *monitor;
    }
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let known = unsafe { GetMonitorInfoW(MonitorFromWindow(hwnd(window.handle), MONITOR_DEFAULTTOPRIMARY), &mut info).as_bool() };
    // The taskbar itself lies outside the work area.
    let work = info.rcWork;
    if known && r.top < work.bottom && r.bottom > work.top && r.left < work.right && r.right > work.left { work } else { *monitor }
}

pub fn to_front(window: &Window) {
    unsafe {
        if IsIconic(hwnd(window.handle)).as_bool() {
            let _ = ShowWindow(hwnd(window.handle), SW_RESTORE);
        }
        let _ = SetForegroundWindow(hwnd(window.handle));
    }
}


/// Bring the planned window back after the user clicked Bhai's panel.
pub fn refocus(window: &Window) {
    unsafe {
        if pid(GetForegroundWindow()) == GetCurrentProcessId() {
            let _ = SetForegroundWindow(hwnd(window.handle));
            std::thread::sleep(Duration::from_millis(120));
        }
    }
}

/// Moves a Bhai window out of the way while Bhai clicks what is underneath it.
pub struct Aside(Option<(HWND, RECT)>);

impl Aside {
    pub fn from(p: Option<POINT>) -> Self {
        let Some(p) = p else { return Self(None) };
        unsafe {
            let h = GetAncestor(WindowFromPoint(p), GA_ROOT);
            if h.is_invalid() || pid(h) != GetCurrentProcessId() {
                return Self(None);
            }
            Self::shift(h)
        }
    }

    fn shift(h: HWND) -> Self {
        unsafe {
            let mut r = RECT::default();
            let _ = GetWindowRect(h, &mut r);
            let _ = SetWindowPos(h, None, -32000, r.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            std::thread::sleep(Duration::from_millis(40));
            Self(Some((h, r)))
        }
    }
}

impl Drop for Aside {
    fn drop(&mut self) {
        if let Some((h, r)) = self.0 {
            let _ = unsafe { SetWindowPos(h, None, r.left, r.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
        }
    }
}

/// The middle of a picture in a list. Its heading can have the same name and lies above it.
fn below_heading(hits: &[POINT]) -> Option<POINT> {
    let top = hits.first()?.y;
    let mut low: Vec<POINT> = hits.iter().filter(|p| p.y > top + 20).copied().collect();
    if low.is_empty() {
        low = hits.to_vec();
    }
    // The box can be as wide as the list, with the picture at its left.
    let left = low.iter().map(|p| p.x).min()?;
    Some(POINT { x: left + 18, y: low[low.len() / 2].y })
}

/// True while one of Bhai's own windows covers part of this area.
pub fn covered(area: RECT) -> bool {
    ["Bhai", "Bhai answer"].iter().any(|title| unsafe {
        let Ok(h) = FindWindowW(None, &windows::core::HSTRING::from(*title)) else { return false };
        let mut r = RECT::default();
        let _ = GetWindowRect(h, &mut r);
        pid(h) == GetCurrentProcessId() && r.left < area.right && r.right > area.left && r.top < area.bottom && r.bottom > area.top
    })
}

/// The last resort when there is no free place for the bar.
pub fn hide_over(area: RECT) -> Option<Aside> {
    if !covered(area) {
        return None;
    }
    let h = unsafe { FindWindowW(None, windows::core::w!("Bhai")) }.ok().filter(|h| pid(*h) == unsafe { GetCurrentProcessId() })?;
    Some(Aside::shift(h))
}

/// The colors of one part of the screen, held in memory just long enough to see what changed.
/// It is never saved and never sent anywhere.
pub struct Patch {
    pub area: RECT,
    colors: Vec<u32>,
}

impl Patch {
    pub fn of(area: RECT) -> Self {
        let (w, h) = ((area.right - area.left).max(1), (area.bottom - area.top).max(1));
        let mut colors = vec![0u32; (w * h) as usize];
        unsafe {
            let screen = GetDC(None);
            let memory = CreateCompatibleDC(Some(screen));
            let bitmap = CreateCompatibleBitmap(screen, w, h);
            let old = SelectObject(memory, bitmap.into());
            let _ = BitBlt(memory, 0, 0, w, h, Some(screen), area.left, area.top, SRCCOPY | CAPTUREBLT);
            SelectObject(memory, old);
            let mut info = BITMAPINFO::default();
            info.bmiHeader.biSize = size_of_val(&info.bmiHeader) as u32;
            info.bmiHeader.biWidth = w;
            info.bmiHeader.biHeight = -h;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            GetDIBits(memory, bitmap, 0, h as u32, Some(colors.as_mut_ptr() as *mut c_void), &mut info, DIB_RGB_COLORS);
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(memory);
            ReleaseDC(None, screen);
        }
        Patch { area: RECT { right: area.left + w, bottom: area.top + h, ..area }, colors }
    }

    /// The box around what is new. A row or column counts only with many new points in it, so
    /// small handles and a blinking caret do not stretch the box.
    pub fn new_box(&self, before: &Patch) -> Option<RECT> {
        const MANY: usize = 40;
        let w = (self.area.right - self.area.left) as usize;
        let (mut columns, mut rows) = (vec![0usize; w], vec![0usize; self.colors.len() / w]);
        for (i, (a, b)) in self.colors.iter().zip(&before.colors).enumerate() {
            if a != b {
                columns[i % w] += 1;
                rows[i / w] += 1;
            }
        }
        let ends = |c: &[usize]| Some((c.iter().position(|n| *n >= MANY)? as i32, c.iter().rposition(|n| *n >= MANY)? as i32 + 1));
        let ((l, r), (t, b)) = (ends(&columns)?, ends(&rows)?);
        Some(RECT { left: self.area.left + l, top: self.area.top + t, right: self.area.left + r, bottom: self.area.top + b })
    }
}

/// The colors in a few small spots.
pub fn spots(at: &[POINT]) -> Vec<Vec<u32>> {
    let Some(first) = at.first() else { return vec![] };
    let mut r = RECT { left: first.x, top: first.y, right: first.x, bottom: first.y };
    for p in at {
        r = RECT { left: r.left.min(p.x), top: r.top.min(p.y), right: r.right.max(p.x), bottom: r.bottom.max(p.y) };
    }
    let patch = Patch::of(RECT { left: r.left - 3, top: r.top - 3, right: r.right + 4, bottom: r.bottom + 4 });
    let w = patch.area.right - patch.area.left;
    let color = |x: i32, y: i32| patch.colors[((y - patch.area.top) * w + x - patch.area.left) as usize];
    at.iter().map(|p| (-3..=3).flat_map(|dx| (-3..=3).map(move |dy| (dx, dy))).map(|(dx, dy)| color(p.x + dx, p.y + dy)).collect()).collect()
}

/// Changes each time anything is copied.
pub fn clipboard_count() -> u32 {
    unsafe { windows::Win32::System::DataExchange::GetClipboardSequenceNumber() }
}

pub fn picture_on_clipboard() -> bool {
    use windows::Win32::System::DataExchange::IsClipboardFormatAvailable;
    // Bitmap and device independent bitmap.
    unsafe { IsClipboardFormatAvailable(2).is_ok() || IsClipboardFormatAvailable(8).is_ok() }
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

/// Longest time spent reading one window.
const READ_TIME: Duration = Duration::from_millis(2500);
const MAX_ELEMENTS: usize = 4000;

/// True for a row or a few rows of a table: at least three long numbers, and every word and number
/// of the quote is there. On a page each cell is a line of its own, so they never stand in a row.
fn same_numbers(all: &str, quote: &str) -> bool {
    let words = |s: &str| -> Vec<String> {
        s.replace(',', "").to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
    };
    let there: std::collections::HashSet<String> = words(all).into_iter().collect();
    let quote = words(quote);
    let numbers = quote.iter().filter(|w| w.len() >= 4 && w.chars().all(|c| c.is_ascii_digit())).count();
    numbers >= 3 && quote.iter().all(|w| there.contains(w))
}

/// True when most pieces of a longer quote are there. Models join what they read with commas.
pub fn mostly_there(all: &str, quote: &str) -> bool {
    if same_numbers(all, quote) {
        return true;
    }
    let pieces: Vec<&str> = quote
        .split(|c: char| ",;:()[]–—•|/\n".contains(c))
        .map(str::trim)
        .filter(|p| p.chars().count() >= 4)
        .collect();
    let found = pieces.iter().filter(|p| same_words(all, p)).count();
    found >= 3 && found * 5 >= pieces.len() * 3
}

/// True when `all` contains `part`, whatever the spacing, case and line breaks.
pub fn same_words(all: &str, part: &str) -> bool {
    let flat = |s: &str| s.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ");
    let part = flat(part);
    part.chars().count() >= 3 && flat(all).contains(&part)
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

fn class(handle: isize) -> String {
    let mut name = [0u16; 64];
    let n = unsafe { GetClassNameW(hwnd(handle), &mut name) }.max(0) as usize;
    String::from_utf16_lossy(&name[..n])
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
                UIA_IsEnabledPropertyId,
                UIA_ToggleToggleStatePropertyId,
                UIA_SelectionItemIsSelectedPropertyId,
                UIA_IsControlElementPropertyId,
                UIA_IsOffscreenPropertyId,
            ] {
                request.AddProperty(p)?;
            }
            // Chrome marks the main box of a scrolled page as off screen while its text is in view,
            // so that mark is only used for single items and never to skip a branch.
            let condition = automation.CreateTrueCondition()?;
            Ok(Self { automation, request, condition })
        }
    }

    /// With `pictures` off nothing is captured. Only live text and controls are read.
    pub fn look(&self, pictures: bool) -> Result<Frame> {
        let window = target();
        let monitor = monitor(&window)?;
        // Some apps expose no accessibility tree. The picture still works.
        let (controls, text) = self.controls(&window, &monitor).unwrap_or_default();
        if !pictures {
            return Ok(Frame {
                window,
                monitor,
                width: (monitor.right - monitor.left) as u32,
                height: (monitor.bottom - monitor.top) as u32,
                jpeg: vec![],
                controls,
                text,
                thumb: vec![],
            });
        }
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

    /// The part of a document that is on screen, as Word, Notepad and browsers report it.
    unsafe fn passage(e: &IUIAutomationElement) -> Option<String> {
        let pattern: IUIAutomationTextPattern = e.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
        let ranges = pattern.GetVisibleRanges().ok()?;
        let mut all = String::new();
        for i in 0..ranges.Length().ok()?.min(200) {
            let raw = ranges.GetElement(i).ok()?.GetText(MAX_TEXT as i32).ok()?;
            for line in String::from_utf16_lossy(&raw).split(['\r', '\n', '\u{b}']) {
                let line = clean(line, 2000);
                if !line.is_empty() {
                    all += &line;
                    all.push('\n');
                }
            }
            if all.len() > MAX_TEXT {
                break;
            }
        }
        (!all.is_empty()).then_some(all)
    }

    /// Every visible element, in reading order. It asks for one branch at a time and gives up at
    /// `until`, because one request for a whole large window can freeze the app being read.
    unsafe fn visible(&self, root: IUIAutomationElement, on: RECT, grids: bool, until: Instant) -> Vec<IUIAutomationElement> {
        // Outer branches first, so toolbars are found even when time runs out.
        let mut found: Vec<(Vec<u32>, IUIAutomationElement)> = vec![];
        let mut next = VecDeque::from([(vec![], root)]);
        while let Some((path, parent)) = next.pop_front() {
            if Instant::now() > until || found.len() > MAX_ELEMENTS {
                break;
            }
            let Ok(all) = parent.FindAllBuildCache(TreeScope_Children, &self.condition, &self.request) else { continue };
            for i in 0..all.Length().unwrap_or(0) {
                let Ok(e) = all.GetElement(i) else { continue };
                let mut path = path.clone();
                path.push(i as u32);
                if !e.CachedIsOffscreen().is_ok_and(|b| b.as_bool()) {
                    found.push((path.clone(), e.clone()));
                }
                // A long page has thousands of pieces that are scrolled away. Going into them
                // used up all the time before the ones on screen were reached. Some boxes have
                // no size of their own but hold things that do.
                let r = e.CachedBoundingRectangle().unwrap_or_default();
                // The one box around a whole web page is as tall as the window, not the page. Once
                // scrolled it lies outside, with everything in view still inside it.
                let only = all.Length().unwrap_or(0) == 1;
                let sized = r.right > r.left && r.bottom > r.top;
                // Never go into a grid of cells. Thousands of them froze Excel.
                if grids && e.CachedControlType().is_ok_and(|t| t == UIA_TableControlTypeId || t == UIA_DataGridControlTypeId) {
                    continue;
                }
                if only || !sized || (r.right > on.left && r.left < on.right && r.bottom > on.top && r.top < on.bottom) {
                    next.push_back((path, e));
                }
            }
        }
        found.sort_by(|a, b| a.0.cmp(&b.0));
        found.into_iter().map(|f| f.1).collect()
    }

    fn controls(&self, window: &Window, monitor: &RECT) -> Result<(Vec<Control>, String)> {
        let until = Instant::now() + READ_TIME;
        let mut found = vec![];
        let mut text = String::new();
        let mut passages = 0;
        unsafe {
            if IsHungAppWindow(hwnd(window.handle)).as_bool() {
                return Ok((found, text));
            }
            // Chrome and apps built on it freeze for seconds when a long page is asked for its
            // visible text in one go. Their text is in the single items anyway.
            let web = class(window.handle).starts_with("Chrome_");
            let reach = reachable(window, monitor);
            if window.process.eq_ignore_ascii_case("excel") {
                text = super::sheet::read(window.handle).map(|s| s.describe().chars().take(MAX_TEXT - 500).collect()).unwrap_or_default();
            }
            let root = self.automation.ElementFromHandle(hwnd(window.handle))?;
            for e in self.visible(root, window.rect, window.process.eq_ignore_ascii_case("excel"), until) {
                if !e.CachedIsEnabled().is_ok_and(|b| b.as_bool()) || !e.CachedIsControlElement().is_ok_and(|b| b.as_bool()) {
                    continue;
                }
                let Ok(id) = e.CachedControlType() else { continue };
                // On a page the words of a link are only in the link.
                if (id == UIA_TextControlTypeId || web && id == UIA_HyperlinkControlTypeId) && text.len() < MAX_TEXT {
                    let r = e.CachedBoundingRectangle().unwrap_or_default();
                    let line = clean(&String::from_utf16_lossy(&e.CachedName().unwrap_or_default()), 1200);
                    if r.right > r.left && r.bottom > monitor.top && r.top < monitor.bottom && !line.is_empty() {
                        text += &line;
                        text.push('\n');
                    }
                }
                let drawing = matches!(id.0, 50025 | 50026 | 50033 | 50006)
                    && String::from_utf16_lossy(&e.CachedName().unwrap_or_default()).to_lowercase().contains("canvas");
                let Some(kind) = kind(id).or(drawing.then_some("canvas")) else { continue };
                let rect = e.CachedBoundingRectangle().unwrap_or_default();
                let secret = e.CachedIsPassword().is_ok_and(|b| b.as_bool());
                if kind == "document" && !web && !secret && passages < 2 && Instant::now() < until {
                    if let Some(p) = Self::passage(&e) {
                        passages += 1;
                        text.insert_str(0, &p);
                    }
                }
                let name = clean(&String::from_utf16_lossy(&e.CachedName().unwrap_or_default()), 90);
                let value = if kind == "checkbox" {
                    match e.GetCachedPropertyValue(UIA_ToggleToggleStatePropertyId).ok().and_then(|v| i32::try_from(&v).ok()) {
                        Some(1) => "ticked".into(),
                        Some(0) => "not ticked".into(),
                        _ => String::new(),
                    }
                } else if kind == "radio" {
                    let on = e.GetCachedPropertyValue(UIA_SelectionItemIsSelectedPropertyId).ok().and_then(|v| bool::try_from(&v).ok());
                    on.map_or("", |on| if on { "chosen" } else { "not chosen" }).into()
                } else if secret || !matches!(kind, "field" | "dropdown" | "document" | "slider") {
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
                    && p.x >= reach.left && p.x < reach.right
                    && p.y >= reach.top && p.y < reach.bottom;
                let useful = !c.name.is_empty() || matches!(kind, "field" | "document" | "dropdown");
                if visible && useful && found.len() < MAX_CONTROLS {
                    found.push(c);
                }
            }
        }
        Ok((found, text))
    }

    /// Finds something by name in the lists an Office window has open. They are windows of their
    /// own and do not list their content, but each point tells what is under it.
    pub fn in_popup(&self, owner: isize, wanted: &str, seen: &mut Vec<String>) -> Option<POINT> {
        const STEP: usize = 18;
        let mut next = unsafe { GetTopWindow(None) };
        while let Ok(h) = next {
            if unsafe { IsWindowVisible(h).as_bool() } && pid(h) == pid(hwnd(owner)) && class(h.0 as isize).starts_with("Net UI Tool") {
                let r = describe(h).rect;
                let mut hits = vec![];
                for y in (r.top + 12..r.bottom).step_by(STEP) {
                    for x in (r.left + 14..r.right).step_by(STEP) {
                        let Some(name) = self.at(POINT { x, y }).0.into_iter().next() else { continue };
                        if name.eq_ignore_ascii_case(wanted) {
                            hits.push(POINT { x, y });
                        } else if !seen.contains(&name) {
                            seen.push(name);
                        }
                    }
                }
                if let Some(p) = below_heading(&hits) {
                    return Some(p);
                }
            }
            next = unsafe { GetWindow(h, GW_HWNDNEXT) };
        }
        None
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

    /// What the focused field holds now.
    pub fn focused_value(&self) -> String {
        unsafe { self.automation.GetFocusedElement().and_then(|e| e.GetCurrentPropertyValue(UIA_ValueValuePropertyId)) }.map(|v| string(&v)).unwrap_or_default()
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
    fn a_new_picture_is_measured_without_its_small_handles() {
        let area = RECT { left: 100, top: 50, right: 400, bottom: 250 };
        let mut now = vec![0u32; 300 * 200];
        for y in 60..160 {
            for x in 50..250 {
                now[y * 300 + x] = 7;
            }
        }
        // A handle above it.
        for y in 40..46 {
            for x in 147..153 {
                now[y * 300 + x] = 7;
            }
        }
        let before = Patch { area, colors: vec![0; 300 * 200] };
        let r = Patch { area, colors: now }.new_box(&before).unwrap();
        assert_eq!((r.left, r.top, r.right, r.bottom), (150, 110, 350, 210));
        assert!(Patch { area, colors: vec![0; 300 * 200] }.new_box(&before).is_none());
    }

    #[test]
    fn card_numbers_are_hidden_and_other_numbers_are_not() {
        assert_eq!(clean("Card 4111 1111 1111 1111 ok", 90), "Card •••• •••• •••• •••• ok");
        assert_eq!(clean("Call 0300-1234567, total 8,580", 90), "Call 0300-1234567, total 8,580");
    }

    /// Reads one open window without touching it: BHAI_READ=<window handle>
    /// cargo test live_reading -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_reading_stays_within_its_time() {
        let handle: isize = std::env::var("BHAI_READ").unwrap().parse().unwrap();
        let window = describe(hwnd(handle));
        let eyes = Eyes::open().unwrap();
        let began = Instant::now();
        let (controls, text) = eyes.controls(&window, &monitor(&window).unwrap()).unwrap();
        println!("{}: {:.2?}, {} controls, {} letters", window.process, began.elapsed(), controls.len(), text.len());
        println!("{}", text.chars().take(1500).collect::<String>());
        println!("{:?}", controls.iter().take(25).map(|c| c.name.chars().take(30).collect::<String>()).collect::<Vec<_>>());
        assert!(began.elapsed() < READ_TIME * 2);
    }

    #[test]
    fn a_heading_with_the_same_name_is_not_clicked() {
        let p = |x, y| POINT { x, y };
        let with_heading = [p(10, 0), p(28, 0), p(46, 0), p(10, 36), p(28, 36), p(10, 54), p(28, 54)];
        assert!(below_heading(&with_heading).unwrap().y >= 36);
        assert_eq!(below_heading(&[p(5, 5)]), Some(p(23, 5)));
        assert_eq!(below_heading(&[]), None);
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
