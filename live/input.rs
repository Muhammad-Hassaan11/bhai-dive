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

/// Unicode input, so Urdu and emoji work whatever the keyboard layout.
pub fn write(t: Ticket, text: &str, watch: impl Fn() -> bool) -> Result<()> {
    for (i, c) in text.replace("\r\n", "\n").chars().enumerate() {
        t.check()?;
        ensure!(i % 8 != 0 || watch(), "Focus moved while typing. {i} characters were entered");
        match c {
            '\n' => press_keys(&[VK_RETURN])?,
            '\t' => press_keys(&[VK_TAB])?,
            _ => {
                let mut buffer = [0u16; 2];
                for unit in c.encode_utf16(&mut buffer) {
                    send(&[
                        key(VIRTUAL_KEY(0), *unit, KEYEVENTF_UNICODE),
                        key(VIRTUAL_KEY(0), *unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP),
                    ])?;
                }
            }
        }
        sleep(Duration::from_millis(4));
    }
    Ok(())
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
    let mut batch: Vec<_> = keys.iter().map(|k| key(*k, 0, extended(*k))).collect();
    batch.extend(keys.iter().rev().map(|k| key(*k, 0, extended(*k) | KEYEVENTF_KEYUP)));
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

    #[test]
    fn key_names() {
        assert_eq!(parse("Ctrl+Shift+S").unwrap(), [VK_CONTROL, VK_SHIFT, VIRTUAL_KEY(b'S' as u16)]);
        assert_eq!(parse("f5").unwrap(), [VK_F5]);
        assert_eq!(parse("f").unwrap(), [VIRTUAL_KEY(b'F' as u16)]);
        assert!(parse("hyper").is_err() && parse("").is_err() && parse("f13").is_err());
    }
}
