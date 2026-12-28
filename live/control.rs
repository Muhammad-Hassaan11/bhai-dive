//! Stop, pause and takeover state. Lock-free, so it works while a model call is stalled (NFR-01).
use std::sync::{
    atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering::SeqCst},
    OnceLock,
};
use windows::Win32::{
    Foundation::{LPARAM, LRESULT, POINT, WPARAM},
    System::{LibraryLoader::GetModuleHandleW, SystemInformation::GetTickCount64, Threading::GetCurrentProcessId},
    UI::{
        Input::KeyboardAndMouse::VK_ESCAPE,
        WindowsAndMessaging::{
            CallNextHookEx, DispatchMessageW, GetForegroundWindow, GetMessageW,
            GetWindowThreadProcessId, SetWindowsHookExW, WindowFromPoint, KBDLLHOOKSTRUCT,
            LLKHF_INJECTED, LLMHF_INJECTED, MSG, MSLLHOOKSTRUCT, WH_KEYBOARD_LL, WH_MOUSE_LL,
            WM_KEYDOWN, WM_MOUSEMOVE, WM_SYSKEYDOWN,
        },
    },
};

/// Quiet time after the user touches the mouse before Bhai looks again.
const YIELD_MS: u64 = 1500;
const MOVE_PIXELS: i64 = 24;

#[derive(Default)]
pub struct Control {
    /// Changes whenever a plan made earlier may no longer apply.
    generation: AtomicU64,
    /// Changes when the user's instructions change. Approvals are bound to it.
    revision: AtomicU64,
    held: AtomicBool,
    takeover: AtomicBool,
    composing: AtomicBool,
    emergency: AtomicBool,
    running: AtomicBool,
    quiet_after: AtomicU64,
    grace_until: AtomicU64,
    last_escape: AtomicU64,
    travel_since: AtomicU64,
    travel: AtomicI64,
    last_x: AtomicI64,
    last_y: AtomicI64,
}

pub fn now() -> u64 {
    unsafe { GetTickCount64() }
}

impl Control {
    pub fn generation(&self) -> u64 {
        self.generation.load(SeqCst)
    }
    pub fn revision(&self) -> u64 {
        self.revision.load(SeqCst)
    }
    /// The user changed what they want.
    pub fn revise(&self) {
        self.revision.fetch_add(1, SeqCst);
        self.generation.fetch_add(1, SeqCst);
    }
    pub fn hold(&self, on: bool) {
        self.held.store(on, SeqCst);
        if !on {
            self.takeover.store(false, SeqCst);
            self.emergency.store(false, SeqCst);
        }
        self.revise();
    }
    pub fn held(&self) -> bool {
        self.held.load(SeqCst) || self.takeover.load(SeqCst)
    }
    pub fn taken_over(&self) -> bool {
        self.takeover.load(SeqCst)
    }
    pub fn ready(&self) -> bool {
        !self.held() && !self.composing.load(SeqCst) && now() >= self.quiet_after.load(SeqCst)
    }
    /// Why Bhai is not working, for the diary.
    pub fn why(&self) -> &'static str {
        if self.takeover.load(SeqCst) {
            "the owner took over"
        } else if self.held.load(SeqCst) {
            "paused"
        } else if self.composing.load(SeqCst) {
            "the owner is writing"
        } else if now() < self.quiet_after.load(SeqCst) {
            "the owner moved the mouse"
        } else {
            "free"
        }
    }
    pub fn valid(&self, generation: u64) -> bool {
        self.generation() == generation && !self.held()
    }
    pub fn set_composing(&self, on: bool) {
        if self.composing.swap(on, SeqCst) != on && on {
            self.generation.fetch_add(1, SeqCst);
        }
    }
    pub fn set_running(&self, on: bool) {
        self.running.store(on, SeqCst);
    }
    /// True once after a double Escape, so the hold can be saved to disk.
    pub fn take_emergency(&self) -> bool {
        self.emergency.swap(false, SeqCst)
    }

    pub fn emergency_stop(&self) {
        self.held.store(true, SeqCst);
        self.emergency.store(true, SeqCst);
        self.revise();
    }
    pub fn yield_to_user(&self) {
        self.quiet_after.store(now() + YIELD_MS, SeqCst);
        self.generation.fetch_add(1, SeqCst);
    }
    /// The hand that just pressed Allow is still on the mouse. For a moment its drift does not
    /// count as stepping in. A click elsewhere, a key press or double Escape still does.
    pub fn grace(&self) {
        self.quiet_after.store(0, SeqCst);
        self.grace_until.store(now() + 2500, SeqCst);
    }
    pub fn take_over(&self) {
        self.takeover.store(true, SeqCst);
        self.revise();
    }

    /// Returns true when an Escape press was the second within half a second.
    pub fn escape(&self, at: u64) -> bool {
        let previous = self.last_escape.swap(at, SeqCst);
        if previous != 0 && at.saturating_sub(previous) <= 500 {
            self.last_escape.store(0, SeqCst);
            self.emergency_stop();
            return true;
        }
        false
    }

    /// Ignores sensor jitter. Deliberate movement makes Bhai give way.
    pub fn moved(&self, x: i64, y: i64, at: u64) {
        if at < self.grace_until.load(SeqCst) {
            return;
        }
        let dx = x - self.last_x.swap(x, SeqCst);
        let dy = y - self.last_y.swap(y, SeqCst);
        if at.saturating_sub(self.travel_since.load(SeqCst)) > 400 {
            self.travel_since.store(at, SeqCst);
            self.travel.store(0, SeqCst);
            return;
        }
        if self.travel.fetch_add(dx.abs() + dy.abs(), SeqCst) + dx.abs() + dy.abs() > MOVE_PIXELS {
            self.yield_to_user();
        }
    }
}

static CONTROL: OnceLock<&'static Control> = OnceLock::new();

fn ours(hwnd: windows::Win32::Foundation::HWND) -> bool {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        pid == GetCurrentProcessId()
    }
}

unsafe extern "system" fn mouse(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 {
        if let Some(c) = CONTROL.get() {
            let e = &*(l.0 as *const MSLLHOOKSTRUCT);
            if e.flags & LLMHF_INJECTED == 0 && c.running.load(SeqCst) {
                if w.0 as u32 == WM_MOUSEMOVE {
                    c.moved(e.pt.x as i64, e.pt.y as i64, now());
                } else if ours(WindowFromPoint(POINT { x: e.pt.x, y: e.pt.y })) {
                    c.yield_to_user();
                } else {
                    c.take_over();
                }
            }
        }
    }
    CallNextHookEx(None, code, w, l)
}

unsafe extern "system" fn keyboard(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 && matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN) {
        if let Some(c) = CONTROL.get() {
            let e = &*(l.0 as *const KBDLLHOOKSTRUCT);
            if (e.flags & LLKHF_INJECTED).0 == 0 {
                if e.vkCode == VK_ESCAPE.0 as u32 {
                    c.escape(now());
                }
                if c.running.load(SeqCst) {
                    if e.vkCode == VK_ESCAPE.0 as u32 || ours(GetForegroundWindow()) {
                        c.yield_to_user();
                    } else {
                        c.take_over();
                    }
                }
            }
        }
    }
    CallNextHookEx(None, code, w, l)
}

/// Installs the input hooks on their own thread. Fails loudly, because running
/// without them would leave the user no way to interrupt.
pub fn watch(control: &'static Control) -> anyhow::Result<()> {
    let _ = CONTROL.set(control);
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || unsafe {
        let hooks = GetModuleHandleW(None).and_then(|module| {
            SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), Some(module.into()), 0)?;
            SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), Some(module.into()), 0)
        });
        let ok = hooks.is_ok();
        let _ = tx.send(hooks.map(|_| ()));
        let mut msg = MSG::default();
        while ok && GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
    });
    rx.recv()?
        .map_err(|e| anyhow::anyhow!("Cannot watch for takeover, so live control is off: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn double_escape_holds_and_invalidates_the_plan() {
        let c = Control::default();
        let plan = c.generation();
        assert!(!c.escape(1000));
        assert!(c.valid(plan));
        assert!(!c.escape(2000), "slow presses are not an emergency");
        assert!(c.escape(2300));
        assert!(!c.valid(plan) && c.held() && !c.ready());
        assert!(c.take_emergency() && !c.take_emergency());
        assert!(c.held(), "saving the hold does not release it");
        c.hold(false);
        assert!(c.ready());
        assert!(!c.valid(plan), "resuming never revives an old plan");
    }

    #[test]
    fn a_hand_leaving_the_allow_button_does_not_cancel_the_action() {
        let c = Control::default();
        c.yield_to_user();
        assert!(!c.ready());
        c.grace();
        assert!(c.ready());
        let plan = c.generation();
        for i in 0..20 {
            c.moved(i * 40, 0, now());
        }
        assert!(c.valid(plan));
        c.emergency_stop();
        assert!(!c.valid(plan), "stopping always works");
    }

    #[test]
    fn takeover_waits_for_resume_but_a_nudge_does_not() {
        let c = Control::default();
        c.moved(100, 100, 5000);
        let plan = c.generation();
        c.moved(103, 101, 5010);
        assert!(c.valid(plan), "jitter is ignored");
        c.moved(160, 120, 5020);
        assert!(!c.valid(plan) && !c.held());
        c.take_over();
        assert!(c.held() && c.taken_over());
        c.hold(false);
        assert!(!c.held());
    }
}
