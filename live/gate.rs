//! Authorization for desktop actions, independent of anything a model says (FR-14).
//!
//! `decide` is pure and has no dependencies, so it can be checked over every possible
//! input here and moved to a proof language later. Text matching lives in `risk`.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Allow,
    Ask,
    Refuse,
}

#[derive(Clone, Copy, Debug)]
pub struct Facts {
    /// The user paused, stopped or took over the desktop.
    pub held: bool,
    /// The target window is still the one the action was planned against.
    pub current: bool,
    /// The target is a password field. Credentials are the user's to type.
    pub secret: bool,
    /// The action could send, submit, delete, buy, install or run something.
    pub risky: bool,
    /// The user approved this exact action on this exact target.
    pub approved: bool,
}

pub fn decide(f: Facts) -> Verdict {
    if f.held || !f.current || f.secret {
        Verdict::Refuse
    } else if f.risky && !f.approved {
        Verdict::Ask
    } else {
        Verdict::Allow
    }
}

/// What the user is asked to approve. Any difference needs a new decision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Approval {
    pub revision: u64,
    pub window: isize,
    pub action: String,
}

pub enum Intent<'a> {
    Click,
    Type(&'a str),
    Key(&'a str),
    Open(&'a str),
    Other,
}

pub struct Target<'a> {
    pub process: &'a str,
    pub title: &'a str,
    /// Accessible names at the target, then the model's own description of it.
    pub names: &'a [String],
}

const RISKY_WORDS: &[&str] = &[
    "send", "submit", "post", "publish", "tweet", "reply", "share", "forward", "upload", "attach",
    "turn in", "hand in", "delete", "remove", "discard", "erase", "clear all", "empty", "trash",
    "bin", "overwrite", "replace", "don't save", "don’t save", "pay", "buy", "purchase", "order",
    "checkout", "check out", "subscribe", "unsubscribe", "transfer", "donate", "book now",
    "install", "uninstall", "run", "run anyway", "allow", "accept", "agree", "authorize", "grant",
    "confirm", "sign out", "log out", "shut down", "restart", "reset", "format", "merge", "deploy",
    "call", "video call", "voice call", "join", "invite", "block", "bhejo", "delete karo",
    "بھیجیں", "بھیجو", "حذف", "حذف کریں", "جمع کرائیں", "ادائیگی",
];

const MESSAGING: &[&str] = &[
    "whatsapp", "telegram", "messenger", "slack", "discord", "teams", "outlook", "gmail", "mail",
    "signal", "instagram", "facebook", "linkedin", "skype", "messages", "chatgpt", "claude",
    "gemini", "grok", "copilot", "twitter", "reddit", "/ x", "yahoo", "zoom", "wechat", "thunderbird",
];

/// Programs where typed text or Enter can run commands.
const SHELLS: &[&str] = &[
    "cmd", "powershell", "pwsh", "powershell_ise", "windowsterminal", "wt", "conhost", "openconsole",
    "bash", "mintty", "wsl", "wslhost", "ubuntu", "regedit", "mmc", "code", "code - insiders",
    "cursor", "windsurf", "devenv", "idea64", "pycharm64",
];

const SHELL_APPS: &[&str] = &[
    "terminal", "command prompt", "powershell", "registry editor", "ubuntu", "git bash", "wsl",
    "windows tools", "developer command", "cmd", "regedit", "run",
];

/// Money and payroll. Here every click and keystroke is the owner's decision.
const MONEY: &[&str] = &[
    "bank", "banking", "paypal", "stripe", "payoneer", "wise", "easypaisa", "jazzcash", "payroll",
    "checkout", "payment", "payments", "binance", "coinbase", "wallet", "tax return", "fbr",
];

/// Whole-word match on short labels, so a headline such as
/// "How to delete a file in seven easy steps" is still just a link.
fn risky_word(name: &str) -> Option<&'static str> {
    let clean: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() || "'’".contains(c) { c } else { ' ' })
        .collect();
    let words: Vec<_> = clean.split_whitespace().collect();
    if words.is_empty() || words.len() > 7 {
        return None;
    }
    let joined = format!(" {} ", words.join(" "));
    RISKY_WORDS
        .iter()
        .find(|w| joined.contains(&format!(" {w} ")))
        .copied()
}

fn is_money(t: &Target) -> bool {
    let clean: String = t.title.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    let title = format!(" {} ", clean.split_whitespace().collect::<Vec<_>>().join(" "));
    MONEY.iter().any(|m| title.contains(&format!(" {m} ")))
}

fn is_shell(process: &str) -> bool {
    SHELLS.contains(&process.to_lowercase().trim_end_matches(".exe"))
}

fn is_messaging(t: &Target) -> bool {
    let place = format!("{} {}", t.process, t.title).to_lowercase();
    MESSAGING.iter().any(|m| place.contains(m))
}

/// Why this action needs the user's decision, or None for ordinary work.
pub fn risk(intent: &Intent, t: &Target) -> Option<String> {
    let place = if t.title.is_empty() { t.process } else { t.title };
    if is_money(t) && matches!(intent, Intent::Click | Intent::Type(_) | Intent::Key(_)) {
        return Some(format!("{place} may involve money"));
    }
    match intent {
        Intent::Click => t
            .names
            .iter()
            .find_map(|n| risky_word(n).map(|w| format!("“{}” looks like a {w} control", n.trim()))),
        Intent::Type(text) => {
            if is_shell(t.process) {
                Some(format!("Typing into {place} can run commands or change code"))
            } else if text.contains(['\n', '\r']) && is_messaging(t) {
                Some(format!("A line break may send this text in {place}"))
            } else {
                None
            }
        }
        Intent::Key(keys) => {
            let k = keys.to_lowercase().replace(' ', "");
            let parts: Vec<_> = k.split('+').collect();
            let last = parts.last().copied().unwrap_or("");
            let has = |m: &str| parts.contains(&m);
            let win = has("win") || has("windows") || has("meta") || has("super");
            if matches!(last, "enter" | "return") {
                if is_shell(t.process) {
                    return Some(format!("Enter may run a command in {place}"));
                }
                if is_messaging(t) {
                    return Some(format!("Enter may send a message in {place}"));
                }
                if has("ctrl") || has("control") {
                    return Some("Ctrl+Enter usually submits".into());
                }
                // A focused button is pressed by Enter just as by a click.
                return risk(&Intent::Click, t);
            }
            if last == "space" && parts.len() == 1 {
                return risk(&Intent::Click, t);
            }
            if matches!(last, "delete" | "del") && (has("shift") || t.process.eq_ignore_ascii_case("explorer")) {
                return Some(format!("Delete may remove an item in {place}"));
            }
            if last == "d" && has("ctrl") && t.process.eq_ignore_ascii_case("explorer") {
                return Some(format!("Ctrl+D deletes the selected item in {place}"));
            }
            if win && matches!(last, "r" | "x") {
                return Some("Opens a Windows command menu".into());
            }
            if is_shell(t.process) && !matches!(last, "up" | "down" | "left" | "right" | "esc" | "escape" | "pageup" | "pagedown" | "home" | "end") {
                return Some(format!("Shortcut in {place} can run commands or change code"));
            }
            None
        }
        Intent::Open(app) => {
            let a = app.trim().to_lowercase();
            SHELL_APPS
                .iter()
                .any(|s| a == *s || (s.len() > 3 && a.contains(s)))
                .then(|| format!("{app} can run commands"))
        }
        Intent::Other => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All 32 states. This is a complete check of `decide`, not a sample.
    #[test]
    fn no_state_lets_a_risky_or_stale_action_through() {
        for bits in 0..32u8 {
            let on = |n: u8| bits & (1 << n) != 0;
            let f = Facts {
                held: on(0),
                current: on(1),
                secret: on(2),
                risky: on(3),
                approved: on(4),
            };
            let allowed = decide(f) == Verdict::Allow;
            assert_eq!(
                allowed,
                !f.held && f.current && !f.secret && (!f.risky || f.approved),
                "{f:?}"
            );
            if f.held || f.secret || !f.current {
                assert_eq!(decide(f), Verdict::Refuse, "approval cannot override {f:?}");
            }
        }
    }

    fn names(n: &str) -> Vec<String> {
        vec![n.to_string()]
    }
    fn asks(intent: Intent, process: &str, title: &str, name: &str) -> bool {
        let names = names(name);
        risk(&intent, &Target { process, title, names: &names }).is_some()
    }

    #[test]
    fn consequential_controls_need_a_decision() {
        for name in ["Send", "Send (Ctrl-Enter)", "Submit assignment", "Delete", "Turn in", "Place order", "Don't save", "Pay now", "بھیجیں"] {
            assert!(asks(Intent::Click, "chrome", "Portal", name), "{name}");
        }
        for name in ["Search", "Next page", "File", "Sender name", "Runner-up results", "How to delete a file in seven easy steps today", ""] {
            assert!(!asks(Intent::Click, "chrome", "Portal", name), "{name}");
        }
    }

    #[test]
    fn keyboard_routes_to_the_same_outcome_are_covered() {
        assert!(asks(Intent::Key("enter"), "chrome", "WhatsApp - Google Chrome", ""));
        assert!(asks(Intent::Key("ctrl+enter"), "chrome", "Portal", ""));
        assert!(asks(Intent::Key("Enter"), "chrome", "Portal", "Submit"));
        assert!(asks(Intent::Key("space"), "chrome", "Portal", "Submit"));
        assert!(asks(Intent::Key("delete"), "explorer", "Documents", ""));
        assert!(asks(Intent::Key("win+r"), "explorer", "", ""));
        assert!(asks(Intent::Type("hi\n"), "WhatsApp", "WhatsApp", ""));
        assert!(!asks(Intent::Type("hi"), "WhatsApp", "WhatsApp", ""));
        assert!(!asks(Intent::Key("enter"), "chrome", "Google - Google Chrome", "Search"));
        assert!(!asks(Intent::Key("ctrl+s"), "notepad", "Untitled", ""));
    }

    #[test]
    fn money_pages_ask_for_everything() {
        assert!(asks(Intent::Click, "chrome", "Meezan Bank | Accounts", "Next"));
        assert!(asks(Intent::Type("500"), "chrome", "PayPal: Summary", ""));
        assert!(!asks(Intent::Click, "chrome", "River embankment - Wikipedia", "Next"));
    }

    #[test]
    fn command_shells_always_ask() {
        assert!(asks(Intent::Type("dir"), "WindowsTerminal", "Terminal", ""));
        assert!(asks(Intent::Key("enter"), "Code", "main.rs", ""));
        assert!(asks(Intent::Open("Windows PowerShell"), "", "", ""));
        assert!(asks(Intent::Open("Command Prompt"), "", "", ""));
        assert!(!asks(Intent::Open("Notepad"), "", "", ""));
        assert!(!asks(Intent::Open("Google Chrome"), "", "", ""));
    }
}
