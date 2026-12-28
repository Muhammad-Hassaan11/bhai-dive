//! Real mouse and keyboard. Every small step rechecks the ticket, so a stop lands mid-gesture.
use super::control::Control;
use anyhow::{bail, ensure, Context, Result};
use std::{
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    thread::sleep,
    time::Duration,
};
use windows::Win32::{
    Foundation::POINT,
    UI::{
        Input::KeyboardAndMouse::*,
        WindowsAndMessaging::{
            GetCursorPos, GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
            SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
        },
    },
};

/// Permission to move, tied to one plan. Any user input or new instruction voids it.
#[derive(Clone, Copy)]
pub struct Ticket<'a> {
    pub control: &'a Control,
    pub generation: u64,
}

impl Ticket<'_> {
    pub fn check(&self) -> Result<()> {
        ensure!(self.control.valid(self.generation), "Interrupted");
        Ok(())
    }
}

fn send(inputs: &[INPUT]) -> Result<()> {
    let sent = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
    ensure!(
        sent as usize == inputs.len(),
        "Windows blocked the input. The app may be running as administrator"
    );
    Ok(())
}

fn mouse(flags: MOUSE_EVENT_FLAGS, dx: i32, dy: i32, data: i32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT { dx, dy, mouseData: data as u32, dwFlags: flags, ..Default::default() },
        },
    }
}

fn key(vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, ..Default::default() },
        },
    }
}

fn place(p: POINT) -> Result<()> {
    let (x, y, w, h) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN) as i64,
            GetSystemMetrics(SM_CYVIRTUALSCREEN) as i64,
        )
    };
    ensure!(w > 0 && h > 0, "No display");
    // Round up so Windows lands on the intended pixel, not the one before it.
    let scale = |v: i64, size: i64| ((v * 65536 + size - 1) / size) as i32;
    send(&[mouse(
        MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
        scale((p.x - x) as i64, w),
        scale((p.y - y) as i64, h),
        0,
    )])
}

pub fn cursor() -> POINT {
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    p
}

static FAST: AtomicBool = AtomicBool::new(false);

pub fn set_fast(on: bool) {
    FAST.store(on, Relaxed);
}

/// Balanced takes up to 0.4 s so it is easy to follow. Fast crosses the screen in 0.15 s.
pub fn glide(t: Ticket, to: POINT) -> Result<()> {
    let from = cursor();
    let distance = (((to.x - from.x) as f64).powi(2) + ((to.y - from.y) as f64).powi(2)).sqrt();
    let steps = (if FAST.load(Relaxed) { (45. + distance * 0.06).min(150.) } else { (110. + distance * 0.2).min(400.) } / 5.) as i32;
    for i in 1..=steps {
        t.check()?;
        let s = i as f64 / steps as f64;
        let e = s * s * s * (s * (s * 6. - 15.) + 10.);
        place(POINT {
            x: from.x + ((to.x - from.x) as f64 * e).round() as i32,
            y: from.y + ((to.y - from.y) as f64 * e).round() as i32,
        })?;
        sleep(Duration::from_millis(5));
    }
    t.check()?;
    place(to)
}

/// Releases the button even if the gesture is abandoned halfway.
struct Held(MOUSE_EVENT_FLAGS);
impl Drop for Held {
    fn drop(&mut self) {
        let _ = send(&[mouse(self.0, 0, 0, 0)]);
    }
}

pub fn click(t: Ticket, right: bool, count: u32) -> Result<()> {
    let (down, up) = if right {
        (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)
    } else {
        (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)
    };
    for i in 0..count.clamp(1, 3) {
        if i > 0 {
            sleep(Duration::from_millis(60));
        }
        t.check()?;
        let held = Held(up);
        send(&[mouse(down, 0, 0, 0)])?;
        sleep(Duration::from_millis(35));
        drop(held);
    }
    Ok(())
}

pub fn drag(t: Ticket, from: POINT, to: POINT) -> Result<()> {
    glide(t, from)?;
    t.check()?;
    let _held = Held(MOUSEEVENTF_LEFTUP);
    send(&[mouse(MOUSEEVENTF_LEFTDOWN, 0, 0, 0)])?;
    sleep(Duration::from_millis(90));
    glide(t, to)?;
    sleep(Duration::from_millis(90));
    Ok(())
}

/// Draws connected lines with the button held, one after another, where the owner can watch.
pub fn draw(t: Ticket, lines: &[Vec<POINT>]) -> Result<()> {
    for line in lines {
        let Some((start, rest)) = line.split_first() else { continue };
        glide(t, *start)?;
        t.check()?;
        let _held = Held(MOUSEEVENTF_LEFTUP);
        send(&[mouse(MOUSEEVENTF_LEFTDOWN, 0, 0, 0)])?;
        sleep(Duration::from_millis(40));
        for p in rest {
            glide(t, *p)?;
        }
        sleep(Duration::from_millis(40));
    }
    Ok(())
}

pub fn scroll(t: Ticket, clicks: i32, sideways: bool) -> Result<()> {
    let flags = if sideways { MOUSEEVENTF_HWHEEL } else { MOUSEEVENTF_WHEEL };
    // The wheel counts up as positive, while people ask to scroll down.
    let step = if sideways { 120 } else { -120 } * clicks.signum();
    for _ in 0..clicks.unsigned_abs().min(30) {
        t.check()?;
        send(&[mouse(flags, 0, 0, step)])?;
        sleep(Duration::from_millis(28));
    }
    Ok(())
}

/// The real key for a character on the current layout, with Shift if needed.
fn layout_key(c: char) -> Option<(VIRTUAL_KEY, bool)> {
    let code = unsafe { VkKeyScanW(u16::try_from(c as u32).ok()?) };
    let shift = (code >> 8) & 0xff;
    // -1 means no such key. Ctrl or Alt combinations could trigger shortcuts.
    (code != -1 && shift <= 1).then_some((VIRTUAL_KEY((code & 0xff) as u16), shift == 1))
}

/// Short text is typed at a pace every app keeps up with. Longer text is pasted a sentence at a
/// time, because Windows 11 Notepad drops Shift and repeats letters when keys arrive quickly.
pub fn write(t: Ticket, text: &str, watch: impl Fn() -> bool) -> Result<()> {
    let text = text.replace("\r\n", "\n");
    if text.chars().count() <= 40 {
        return tap(t, &text, watch);
    }
    let Some(before) = clipboard::keep() else {
        // Something is on the clipboard that could not be put back.
        return tap(t, &text, watch);
    };
    let result = sentences(&text).into_iter().try_for_each(|part| {
        t.check()?;
        ensure!(watch(), "Focus moved while typing");
        clipboard::write(part)?;
        press_keys(&[VK_CONTROL, VIRTUAL_KEY(b'V' as u16)])?;
        // The app reads the clipboard a moment after the keys.
        sleep(Duration::from_millis(260));
        Ok(())
    });
    clipboard::give_back(&before)?;
    result
}

fn sentences(text: &str) -> Vec<&str> {
    let mut parts = vec![];
    let mut start = 0;
    let mut count = 0;
    let mut end_of_sentence = false;
    for (i, c) in text.char_indices() {
        // Break after the space, so nothing is lost at the join.
        if end_of_sentence && count >= 60 && !c.is_whitespace() {
            parts.push(&text[start..i]);
            (start, count) = (i, 0);
        }
        end_of_sentence = c == '\n' || c.is_whitespace() && (end_of_sentence || text[..i].ends_with(['.', '!', '?', ':', ';', '۔', '؟']));
        count += 1;
    }
    parts.push(&text[start..]);
    parts
}

fn tap(t: Ticket, text: &str, watch: impl Fn() -> bool) -> Result<()> {
    let gap = || sleep(Duration::from_millis(12));
    for (i, c) in text.chars().enumerate() {
        t.check()?;
        ensure!(i % 8 != 0 || watch(), "Focus moved while typing. {i} characters were entered");
        let caps = unsafe { GetKeyState(VK_CAPITAL.0 as i32) } & 1 == 1;
        match (c, layout_key(c)) {
            ('\n', _) => press_keys(&[VK_RETURN])?,
            ('\t', _) => press_keys(&[VK_TAB])?,
            (_, Some((vk, shift))) if !caps => {
                // Shift is held long enough for the app to see it.
                let _shift = shift.then(|| KeyHeld::down(VK_SHIFT)).transpose()?;
                gap();
                {
                    let _key = KeyHeld::down(vk)?;
                    gap();
                }
                gap();
            }
            _ => {
                let mut buffer = [0u16; 2];
                for unit in c.encode_utf16(&mut buffer) {
                    send(&[key(VIRTUAL_KEY(0), *unit, KEYEVENTF_UNICODE)])?;
                    gap();
                    send(&[key(VIRTUAL_KEY(0), *unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)])?;
                    gap();
                }
            }
        }
        gap();
    }
    Ok(())
}

/// Lets go of the key however the typing ends.
struct KeyHeld(VIRTUAL_KEY);
impl KeyHeld {
    fn down(vk: VIRTUAL_KEY) -> Result<Self> {
        send(&[key(vk, scan(vk), KEYBD_EVENT_FLAGS(0))])?;
        Ok(Self(vk))
    }
}
impl Drop for KeyHeld {
    fn drop(&mut self) {
        let _ = send(&[key(self.0, scan(self.0), KEYEVENTF_KEYUP)]);
    }
}

fn scan(k: VIRTUAL_KEY) -> u16 {
    unsafe { MapVirtualKeyW(k.0 as u32, MAPVK_VK_TO_VSC) as u16 }
}

/// Pastes in one go. The caller keeps the owner's clipboard and gives it back.
pub fn paste(t: Ticket, text: &str) -> Result<()> {
    t.check()?;
    clipboard::write(text)?;
    press_keys(&[VK_CONTROL, VIRTUAL_KEY(b'V' as u16)])?;
    sleep(Duration::from_millis(260));
    Ok(())
}

pub type Kept = Vec<(u32, Vec<u8>)>;

/// The owner's clipboard, to put back with `give_back` after borrowing it.
pub fn keep_clipboard() -> Option<Kept> {
    clipboard::keep()
}

pub fn give_back(kept: &Kept) -> Result<()> {
    clipboard::give_back(kept)
}

/// Text on the clipboard, if any.
pub fn copied_text() -> Option<String> {
    clipboard::read()
}

mod clipboard {
    use super::*;
    use windows::{
        core::w,
        Win32::{
            Foundation::{HANDLE, HGLOBAL},
            System::{DataExchange::*, Memory::*},
        },
    };
    const TEXT: u32 = 13;

    struct Open;
    impl Open {
        fn new() -> Result<Self> {
            for _ in 0..20 {
                if unsafe { OpenClipboard(None) }.is_ok() {
                    return Ok(Self);
                }
                sleep(Duration::from_millis(15));
            }
            bail!("Another program is holding the clipboard")
        }
    }
    impl Drop for Open {
        fn drop(&mut self) {
            let _ = unsafe { CloseClipboard() };
        }
    }

    /// The text on the clipboard, empty if there is nothing, None if it holds something else.
    pub fn read() -> Option<String> {
        let _open = Open::new().ok()?;
        unsafe {
            if CountClipboardFormats() == 0 {
                return Some(String::new());
            }
            // Pictures and files cannot be restored from text, so leave them alone.
            if [2, 8, 15, 17].iter().any(|f| IsClipboardFormatAvailable(*f).is_ok()) {
                return None;
            }
            let memory = HGLOBAL(GetClipboardData(TEXT).ok()?.0);
            let p = GlobalLock(memory) as *const u16;
            if p.is_null() {
                return None;
            }
            let max = GlobalSize(memory) / 2;
            let all = std::slice::from_raw_parts(p, max);
            let text = String::from_utf16_lossy(&all[..all.iter().position(|c| *c == 0).unwrap_or(max)]);
            let _ = GlobalUnlock(memory);
            Some(text)
        }
    }

    /// Everything on the clipboard that can be put back: text, pictures, files, web content.
    /// None if it holds something else, or something very large.
    pub fn keep() -> Option<Kept> {
        const LARGE: usize = 80_000_000;
        let _open = Open::new().ok()?;
        unsafe {
            if CountClipboardFormats() == 0 {
                return Some(vec![]);
            }
            let named = [w!("PNG"), w!("HTML Format"), w!("Rich Text Format")].map(|n| RegisterClipboardFormatW(n));
            // Text, two kinds of picture, and files. Windows makes the other kinds from these.
            let kinds = [TEXT, 8, 17, 15].into_iter().chain(named).filter(|f| IsClipboardFormatAvailable(*f).is_ok());
            let mut kept = vec![];
            for f in kinds {
                let Ok(h) = GetClipboardData(f) else { continue };
                let memory = HGLOBAL(h.0);
                let size = GlobalSize(memory);
                let p = GlobalLock(memory) as *const u8;
                if p.is_null() || size > LARGE {
                    return None;
                }
                kept.push((f, std::slice::from_raw_parts(p, size).to_vec()));
                let _ = GlobalUnlock(memory);
            }
            (!kept.is_empty()).then_some(kept)
        }
    }

    pub fn give_back(kept: &[(u32, Vec<u8>)]) -> Result<()> {
        let _open = Open::new()?;
        unsafe {
            EmptyClipboard()?;
            for (format, data) in kept {
                put(*format, data)?;
            }
            if !kept.is_empty() {
                put(RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing")), &[0; 4])?;
            }
        }
        Ok(())
    }

    unsafe fn put(format: u32, data: &[u8]) -> Result<()> {
        let memory = GlobalAlloc(GMEM_MOVEABLE, data.len())?;
        let p = GlobalLock(memory) as *mut u8;
        ensure!(!p.is_null(), "Out of memory");
        std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
        let _ = GlobalUnlock(memory);
        // Windows owns the memory from here.
        SetClipboardData(format, Some(HANDLE(memory.0)))?;
        Ok(())
    }

    pub fn write(text: &str) -> Result<()> {
        let _open = Open::new()?;
        unsafe {
            EmptyClipboard()?;
            if text.is_empty() {
                return Ok(());
            }
            let wide: Vec<u8> = text.replace('\n', "\r\n").encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
            put(TEXT, &wide)?;
            // Keeps Bhai's sentences out of the Win+V history.
            let private = RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"));
            put(private, &[0; 4])
        }
    }
}

fn press_keys(keys: &[VIRTUAL_KEY]) -> Result<()> {
    let extended = |k: VIRTUAL_KEY| {
        if matches!(k, VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_HOME | VK_END | VK_PRIOR | VK_NEXT | VK_INSERT | VK_DELETE | VK_LWIN) {
            KEYEVENTF_EXTENDEDKEY
        } else {
            KEYBD_EVENT_FLAGS(0)
        }
    };
    // One batch, so an interruption can never leave Ctrl held down.
    let mut batch: Vec<_> = keys.iter().map(|k| key(*k, scan(*k), extended(*k))).collect();
    batch.extend(keys.iter().rev().map(|k| key(*k, scan(*k), extended(*k) | KEYEVENTF_KEYUP)));
    send(&batch)
}

pub fn press(t: Ticket, combo: &str) -> Result<()> {
    let keys = parse(combo)?;
    t.check()?;
    press_keys(&keys)
}

pub fn parse(combo: &str) -> Result<Vec<VIRTUAL_KEY>> {
    let combo = combo.trim().to_lowercase();
    let keys = combo
        .split('+')
        .map(|part| {
            let part = part.trim();
            Ok(match part {
                "ctrl" | "control" => VK_CONTROL,
                "shift" => VK_SHIFT,
                "alt" => VK_MENU,
                "win" | "windows" | "meta" | "super" => VK_LWIN,
                "enter" | "return" => VK_RETURN,
                "tab" => VK_TAB,
                "esc" | "escape" => VK_ESCAPE,
                "space" => VK_SPACE,
                "backspace" => VK_BACK,
                "delete" | "del" => VK_DELETE,
                "insert" => VK_INSERT,
                "home" => VK_HOME,
                "end" => VK_END,
                "pageup" | "pgup" => VK_PRIOR,
                "pagedown" | "pgdn" => VK_NEXT,
                "up" => VK_UP,
                "down" => VK_DOWN,
                "left" => VK_LEFT,
                "right" => VK_RIGHT,
                "=" | "plus" => VK_OEM_PLUS,
                "-" | "minus" => VK_OEM_MINUS,
                "," => VK_OEM_COMMA,
                "." => VK_OEM_PERIOD,
                "/" => VK_OEM_2,
                _ => {
                    let c = part.chars().next().context("Empty key")?.to_ascii_uppercase();
                    if part.len() == 1 && c.is_ascii_alphanumeric() {
                        VIRTUAL_KEY(c as u16)
                    } else if let Some(n) = part.strip_prefix('f').and_then(|n| n.parse::<u16>().ok()).filter(|n| (1..=12).contains(n)) {
                        VIRTUAL_KEY(VK_F1.0 + n - 1)
                    } else {
                        bail!("Unknown key “{part}”")
                    }
                }
            })
        })
        .collect::<Result<Vec<_>>>()?;
    ensure!((1..=4).contains(&keys.len()), "Use one to four keys");
    Ok(keys)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Uses the real clipboard and leaves it as it was.
    /// cargo test live_clipboard -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_clipboard_keeps_a_picture() {
        let owner = clipboard::keep().expect("something that can be kept");
        println!("{:?}", owner.iter().map(|(f, d)| (*f, d.len())).collect::<Vec<_>>());
        clipboard::write("Bhai").unwrap();
        assert_eq!(clipboard::read().as_deref(), Some("Bhai"));
        clipboard::give_back(&owner).unwrap();
        let after = clipboard::keep().unwrap();
        for (format, data) in &owner {
            assert!(after.iter().any(|(f, d)| f == format && d.starts_with(data)), "format {format}");
        }
    }

    #[test]
    fn splitting_loses_nothing() {
        let text = "First sentence is reasonably long, so it goes alone here. Second one.  \n\nThird: بھائی کام کرو۔ آخری جملہ یہاں ختم ہوتا ہے اور یہ کافی لمبا ہے۔ End";
        let parts = sentences(text);
        assert!(parts.len() > 1);
        assert_eq!(parts.concat(), text);
    }

    #[test]
    fn key_names() {
        assert_eq!(parse("Ctrl+Shift+S").unwrap(), [VK_CONTROL, VK_SHIFT, VIRTUAL_KEY(b'S' as u16)]);
        assert_eq!(parse("f5").unwrap(), [VK_F5]);
        assert_eq!(parse("f").unwrap(), [VIRTUAL_KEY(b'F' as u16)]);
        assert!(parse("hyper").is_err() && parse("").is_err() && parse("f13").is_err());
    }

    /// Types into the real Notepad, only ever in its own temporary file.
    #[test]
    #[ignore]
    fn live_notepad_typing_is_exact() {
        use crate::live::screen;
        let dir = tempfile::tempdir().unwrap();
        let name = format!("bhai-typing-{}.txt", std::process::id());
        let path = dir.path().join(&name);
        std::fs::write(&path, "").unwrap();
        let mut notepad = std::process::Command::new("notepad")
            .arg(&path)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn().unwrap();
        let mine = || screen::target().title.contains(name.trim_end_matches(".txt"));
        assert!((0..80).any(|_| { sleep(Duration::from_millis(100)); mine() }), "my file is in front");
        sleep(Duration::from_millis(700));
        let c: &'static Control = Box::leak(Box::default());
        crate::live::control::watch(c).unwrap();
        c.set_running(true);
        let t = Ticket { control: c, generation: c.generation() };
        let text = "Bhai pursues a goal: \"live\", 100% visibly & (safely)! Off the coffee committee; 3 + 4 = 7? بھائی کام کرو 😀 ";
        let long = text.repeat(4);
        let started = std::time::Instant::now();
        tap(t, text, mine).unwrap();
        println!("typed {} characters in {:?}", text.chars().count(), started.elapsed());
        let started = std::time::Instant::now();
        write(t, &long, mine).unwrap();
        println!("pasted {} characters in {:?}", long.chars().count(), started.elapsed());
        assert!(mine() && !c.taken_over(), "someone used the keyboard during the test");
        press(t, "ctrl+s").unwrap();
        sleep(Duration::from_millis(900));
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(mine());
        press(t, "ctrl+w").unwrap();
        // This helper only handed the file to the main Notepad window.
        let _ = notepad.kill();
        let _ = notepad.wait();
        assert_eq!(saved.trim_start_matches('\u{feff}'), format!("{text}{long}"));
    }
}
