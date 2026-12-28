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
    "send", "submit", "post", "publish", "tweet", "reply", "share", "upload",
    "turn in", "hand in", "delete", "remove", "discard", "erase", "clear all", "empty recycle bin", "empty bin", "trash",
    "overwrite", "replace", "don't save", "don’t save", "pay", "buy", "purchase", "order",
    "checkout", "check out", "subscribe", "unsubscribe", "transfer", "donate", "book now",
    "install", "uninstall", "run", "run anyway", "allow", "accept", "agree", "authorize", "grant",
    "confirm", "sign out", "log out", "shut down", "restart", "reset", "merge pull request", "deploy",
    "call", "video call", "voice call", "join", "invite", "block", "bhejo", "delete karo",
    "بھیجیں", "بھیجو", "حذف", "حذف کریں", "جمع کرائیں", "ادائیگی",
];

/// Ordinary words in Word, Excel and Chrome. They only matter in a mail or chat app, or among files.
const RISKY_THERE: &[&str] = &["forward", "attach", "bin", "format", "merge"];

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
fn risky_word(name: &str, there: bool) -> Option<&'static str> {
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
        .chain(RISKY_THERE.iter().filter(|_| there))
        .find(|w| joined.contains(&format!(" {w} ")))
        .copied()
}

const BROWSERS: &[&str] = &["chrome", "msedge", "firefox", "brave", "opera", "vivaldi"];

/// Words on the button that hands in a form. "Submit" is always asked about already.
const HANDS_IN: &[&str] = &["submit", "register", "apply", "sign up", "create account", "enroll", "enrol", "finish", "complete", "daakhil", "جمع"];

/// True when this button would hand in a web form that has something written in it.
pub fn hands_in(process: &str, button: &str, filled: usize) -> bool {
    let words = format!(" {} ", button.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "));
    BROWSERS.contains(&process.to_lowercase().trim_end_matches(".exe")) && filled > 0 && HANDS_IN.iter().any(|w| words.contains(&format!(" {w} ")))
}

/// A search box or the address bar. Enter there only looks something up.
pub fn is_search(name: &str) -> bool {
    let n = name.to_lowercase();
    n.contains("search") || n.contains("address and") || n.contains("تلاش")
}

/// The button that throws away what Office rescued after a crash. Never pressed, not even with Allow.
pub fn loses_recovery(names: &[String]) -> bool {
    names.iter().any(|n| {
        let n = n.to_lowercase();
        n.contains("remove the files") || n.contains("remove these files")
    })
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
            .find_map(|n| risky_word(n, is_messaging(t) || t.process.eq_ignore_ascii_case("explorer")).map(|w| format!("“{}” looks like a {w} control", n.trim()))),
        Intent::Type(text) => {
            let low = text.to_lowercase();
            let script = ["import", "export", "save", "exec", "eval", "open(", "__", "subprocess", "os.", "getattr", ".wm.", "handlers", "script", "compile", "text."];
            // “context.” is everywhere in modelling and is not the text editor.
            let plain = low.replace("context.", "");
            let foreign = || low.split([';', '\n']).any(|s| !s.trim().is_empty() && !s.trim().starts_with("bpy."));
            let theirs = low.contains("delete") && !t.title.to_lowercase().contains("unsaved");
            if t.process.to_lowercase().starts_with("blender") && low.contains('(') && (theirs || script.iter().any(|w| plain.contains(w)) || foreign()) {
                // Its console runs any Python. Plain modelling commands are what it is for.
                Some(format!("This runs a program in {place}"))
            } else if is_shell(t.process) {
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
            // Only changes which window is in front. What happens there is judged there.
            if k == "alt+tab" {
                return None;
            }
            if matches!(last, "enter" | "return") {
                if is_shell(t.process) {
                    return Some(format!("Enter may run a command in {place}"));
                }
                if is_messaging(t) {
                    return Some(format!("Enter may send a message in {place}"));
                }
                // There it starts a new page or goes to the next box of a slide.
                if (has("ctrl") || has("control")) && matches!(t.process.to_lowercase().trim_end_matches(".exe"), "winword" | "powerpnt") {
                    return None;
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

    #[test]
    fn handing_in_a_filled_form_is_noticed() {
        assert!(hands_in("chrome", "Register now", 2) && hands_in("msedge", "Create account", 1));
        assert!(!hands_in("chrome", "Register", 0), "an empty page is only a link to a form");
        assert!(!hands_in("chrome", "Next", 3) && !hands_in("EXCEL", "Apply", 3));
        assert!(is_search("Address and search bar") && !is_search("Email address"));
    }

    #[test]
    fn rescued_files_are_never_thrown_away() {
        assert!(loses_recovery(&["No, remove the files. I have saved the files I need.".into()]));
        assert!(!loses_recovery(&["Yes, I want to view these files later (recommended)".into()]));
    }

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
    fn everyday_buttons_do_not_ask() {
        for name in ["Format", "Merge & Center", "Forward", "Format Painter", "empty page for roof label", "Empty cell"] {
            assert!(!asks(Intent::Click, "excel", "Book1 - Excel", name), "{name}");
        }
        assert!(asks(Intent::Click, "explorer", "This PC", "Format"));
        assert!(asks(Intent::Click, "explorer", "Recycle Bin", "Empty Recycle Bin"));
        assert!(asks(Intent::Click, "chrome", "Inbox - Gmail", "Forward"));
        assert!(asks(Intent::Click, "chrome", "GitHub", "Merge pull request"));
    }

    #[test]
    fn keyboard_routes_to_the_same_outcome_are_covered() {
        assert!(asks(Intent::Key("enter"), "chrome", "WhatsApp - Google Chrome", ""));
        assert!(asks(Intent::Key("ctrl+enter"), "chrome", "Portal", ""));
        assert!(!asks(Intent::Key("ctrl+enter"), "POWERPNT", "Presentation1 - PowerPoint", ""));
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
        assert!(!asks(Intent::Key("Alt+Tab"), "Code", "main.rs", "") && asks(Intent::Key("ctrl+shift+b"), "Code", "main.rs", ""));
        assert!(asks(Intent::Open("Windows PowerShell"), "", "", ""));
        assert!(asks(Intent::Open("Command Prompt"), "", "", ""));
        assert!(!asks(Intent::Open("Notepad"), "", "", ""));
        assert!(!asks(Intent::Open("Google Chrome"), "", "", ""));
    }

    #[test]
    fn blender_models_freely_but_programs_ask() {
        let t = Target { process: "blender", title: "Blender 5.2", names: &[] };
        let ask = |s: &str| risk(&Intent::Type(s), &t).is_some();
        assert!(!ask("bpy.ops.mesh.primitive_cube_add(size=2, location=(0, 0, 1))") && !ask("2.5"));
        assert!(ask("import os") || ask("import os; os.remove('x')"));
        assert!(ask("bpy.ops.wm.save_mainfile()") && ask("print(open('c:/x').read())") && ask("bpy.app.handlers.x.append(f)"));
        assert!(ask("bpy.context.object.name = 'a'; print(1)") && ask("bpy.data.texts['a'].text.as_module()"));
        assert!(ask("bpy.ops.object.delete()"), "the owner's own file");
        assert!(ask("bpy.ops.mesh.primitive_cube_add(); __import__('os').system('x')"));
    }
}
