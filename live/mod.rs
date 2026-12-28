//! Live mode. Bhai pursues the current goal on the visible desktop while the user watches and steers.
mod apps;
mod brain;
mod config;
mod control;
mod excel;
mod gate;
mod manual;
mod hud;
mod input;
mod overlay;
mod screen;
mod sheet;
mod skills;
mod voice;
mod words;
mod worker;

use crate::agent::{normalize, Engine};
use anyhow::{Context, Result};
use config::Config;
use control::Control;
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        Mutex, MutexGuard,
    },
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Idle,
    Looking,
    Thinking,
    Acting,
    Waiting,
    Yielding,
    Paused,
}

#[derive(Clone, Debug)]
pub struct Request {
    pub what: String,
    pub why: String,
    pub approval: gate::Approval,
    pub answer: Option<bool>,
}

/// A written answer shown beside what it is about.
#[derive(Clone, Debug)]
pub struct Card {
    pub text: String,
    pub x: i32,
    pub y: i32,
}

/// Marks a chat line the owner wrote.
pub const MINE: &str = "↪ ";

#[derive(Default)]
pub struct View {
    pub card: Option<Card>,
    /// Screen area Bhai is drawing in. The bar keeps clear of it but stays in sight.
    pub avoid: Option<[i32; 4]>,
    /// What an app itself reported about the last action.
    pub proof: Option<String>,
    /// How the last goal ended, until the next one starts.
    pub ended: Option<&'static str>,
    /// The goal that just finished and what worked, ready to be saved as a recipe.
    pub last: Option<(String, Vec<String>)>,
    pub phase: Phase,
    pub doing: String,
    pub question: Option<String>,
    pub request: Option<Request>,
    pub log: VecDeque<String>,
    /// Short facts for the voice session to say aloud.
    pub news: VecDeque<String>,
    pub voice: String,
    pub heard: String,
}

pub struct Shared {
    pub control: Control,
    pub engine: Mutex<Engine>,
    pub view: Mutex<View>,
    pub config: Mutex<Config>,
    pub dir: PathBuf,
    pub voice_on: AtomicBool,
    pub muted: AtomicBool,
    /// The goal was left over from last time and nobody has touched it yet.
    restored: AtomicBool,
}

/// What follows `word` at the start of `text`, whatever the case.
fn strip<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let rest = text.get(word.len()..)?;
    let whole = text[..word.len()].to_lowercase() == word && !rest.starts_with(char::is_alphanumeric);
    whole.then(|| rest.trim_start_matches([':', ' ', ',']))
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Shared {
    fn open(dir: &Path) -> Result<Self> {
        let shared = Self {
            control: Control::default(),
            engine: Mutex::new(Engine::open(dir)?),
            view: Mutex::default(),
            config: Mutex::new(Config::load(dir)?),
            dir: dir.into(),
            voice_on: AtomicBool::new(false),
            muted: AtomicBool::new(false),
            restored: AtomicBool::new(false),
        };
        // Instructions given before a restart are still part of the chat.
        let earlier: Vec<_> = shared.engine().state.current().map(|g| g.additions.clone()).unwrap_or_default();
        for a in earlier {
            shared.log(format!("{MINE}{a}"));
        }
        shared.sync();
        shared.restored.store(shared.control.held(), SeqCst);
        Ok(shared)
    }

    pub fn view(&self) -> MutexGuard<'_, View> {
        lock(&self.view)
    }
    pub fn engine(&self) -> MutexGuard<'_, Engine> {
        lock(&self.engine)
    }
    pub fn config(&self) -> MutexGuard<'_, Config> {
        lock(&self.config)
    }

    /// A local diary of what Bhai was doing and why it waited, for finding problems.
    pub fn trace(&self, line: &str) {
        use std::io::Write;
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0., |d| d.as_secs_f64());
        if let Ok(mut f) = std::fs::File::options().create(true).append(true).open(self.dir.join("bhai.log")) {
            let _ = writeln!(f, "{at:.1} {line}");
        }
    }

    pub fn log(&self, line: impl Into<String>) {
        let line = line.into();
        // What the owner wrote is already in the saved goal.
        self.trace(if line.starts_with(MINE) { "The owner wrote something" } else { &line });
        let mut v = self.view();
        v.log.push_back(line);
        while v.log.len() > 60 {
            v.log.pop_front();
        }
    }
    /// A plain local record of what Bhai did, for whoever is responsible for the work.
    pub fn audit(&self, window: &str, what: &str, result: &str) {
        use std::io::Write;
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let line = serde_json::json!({"unix_time": at, "window": window, "action": what, "result": result});
        let saved = std::fs::File::options()
            .create(true)
            .append(true)
            .open(self.dir.join("actions.jsonl"))
            .and_then(|mut f| writeln!(f, "{line}"));
        if saved.is_err() {
            self.log("⚠ Could not write the action record");
        }
    }
    /// A short sound for when the owner is not looking at the bar.
    pub fn chime(&self, good: bool) {
        use windows::Win32::{System::Diagnostics::Debug::MessageBeep, UI::WindowsAndMessaging::{MB_ICONASTERISK, MB_ICONEXCLAMATION}};
        // On a voice call Bhai says it instead. Tests stay silent.
        if !cfg!(test) && !self.config().quiet && !self.voice_on.load(SeqCst) {
            let _ = unsafe { MessageBeep(if good { MB_ICONASTERISK } else { MB_ICONEXCLAMATION }) };
        }
    }

    pub fn news(&self, line: impl Into<String>) {
        if self.voice_on.load(SeqCst) {
            self.view().news.push_back(line.into());
        }
    }

    /// The saved goal state decides whether input is held.
    fn sync(&self) {
        let held = {
            let e = self.engine();
            e.state.hold || e.state.current().is_some_and(|g| g.paused)
        };
        self.control.hold(held);
    }

    fn apply(&self, line: &str) -> Result<String> {
        // Stop input before touching the disk, then save.
        if matches!(normalize(line).as_str(), "pause" | "ruko" | "bas" | "stop" | "رکو" | "بس" | "emergency stop") {
            self.control.hold(true);
        }
        let result = self.engine().input(line);
        if result.is_ok() {
            self.sync();
        }
        result
    }

    /// Everything the user types or says ends up here.
    pub fn say(&self, text: &str) -> Result<String> {
        if words::is_help(text) {
            return Ok(words::HELP.into());
        }
        if let Some(goal) = words::new_goal(text) {
            if self.engine().state.current().is_some() {
                self.say("cancel")?;
            }
            return self.say(goal);
        }
        if let Some(name) = words::keep_as(text) {
            return self.say(&format!("save recipe {name}"));
        }
        if let Some(detail) = words::detail(text) {
            manual::Learned::add_detail(&self.dir, detail)?;
            return Ok("Saved for forms.".into());
        }
        if let Some(skill) = words::new_skill(text) {
            return Ok(format!("Skill saved: {}. I use it when a goal has that word.", skills::add(&self.dir, skill)?));
        }
        if words::is_skills(text) {
            let all: Vec<_> = skills::all(&self.dir).into_iter().map(|s| s.name).collect();
            return Ok(if all.is_empty() { "No skills yet. Write: skill banao: name: step; step".into() } else { all.join(", ") });
        }
        if words::is_history(text) {
            let e = self.engine();
            let last: Vec<_> = e.state.history.iter().rev().take(5).cloned().collect();
            return Ok(if last.is_empty() { "Nothing finished yet.".into() } else { last.join("\n") });
        }
        let running = self.engine().state.current().is_some();
        if let Some(goals) = words::several(text) {
            let mut goals = goals.into_iter();
            if !running {
                self.say(goals.next().unwrap_or_default())?;
            }
            let mut waiting = 0;
            for g in goals {
                self.apply(&format!("later {g}"))?;
                waiting += 1;
            }
            return Ok(format!("{waiting} more after this one."));
        }
        if !running && words::is_again(text) {
            return self.say(&format!("run recipe {}", config::LAST)).context("There is no finished goal to repeat");
        }
        if let Some(name) = words::run_saved(text) {
            anyhow::ensure!(!running, "Finish or cancel the running goal first");
            return self.say(&format!("run recipe {name}"));
        }
        if running && words::is_undo(text) {
            return self.say("Undo only the last thing you did, with ctrl+z or by going back. Check that it is undone, then go on with the goal");
        }
        let understood = words::understand(text);
        let text = understood.as_str();
        let plain = normalize(text);
        if plain.is_empty() {
            return Ok(String::new());
        }
        if matches!(plain.as_str(), "status" | "history" | "how far are you" | "kitna kaam hua" | "کتنا کام ہوا") {
            return self.engine().input(text);
        }
        if let Some(name) = plain.strip_prefix("save recipe ") {
            let (goal, steps) = self.view().last.clone().context("Finish a goal first, then save it as a recipe")?;
            config::save_recipe(&self.dir, config::Recipe { name: name.into(), goal, steps })?;
            return Ok(format!("Saved. Type “run recipe {name}” to use it again."));
        }
        for word in ["remember", "yaad rakho", "yaad rakhna", "seekho", "یاد رکھو"] {
            if let Some(lesson) = strip(text, word) {
                manual::Learned::teach(&self.dir, lesson)?;
                self.log(format!("{MINE}{text}"));
                self.log("Yaad rakhunga.");
                return Ok(String::new());
            }
        }
        for word in ["forget", "bhool jao", "بھول جاؤ"] {
            if let Some(words) = strip(text, word) {
                // Without a matching lesson it is an ordinary instruction.
                if let Ok(gone) = manual::Learned::forget(&self.dir, words) {
                    self.log(format!("Bhool gaya: {}", gone.join("; ")));
                    return Ok(String::new());
                }
            }
        }
        let idle = self.engine().state.current().is_none();
        if idle {
            if let Some(name) = plain.strip_prefix("run recipe ") {
                let all = config::recipes(&self.dir)?;
                let r = all.iter().find(|r| r.name.eq_ignore_ascii_case(name)).with_context(|| format!("No recipe called “{name}”"))?;
                self.apply(&format!("goal {}", r.goal))?;
                self.engine().change(|s| {
                    s.goal()?.evidence.push(format!("Steps that worked before, not done yet this time: {}", r.steps.join("; ")));
                    Ok(())
                })?;
                let mut v = self.view();
                v.log.clear();
                v.ended = None;
                return Ok(format!("Goal: {}", r.goal));
            }
            let folder = text.split_once(char::is_whitespace).filter(|(v, a)| {
                v.eq_ignore_ascii_case("report") && Path::new(a.trim().trim_matches('"')).is_dir()
            });
            if matches!(plain.as_str(), "stop" | "ruko" | "bas" | "pause" | "cancel" | "cancel all" | "cancel everything" | "cancel this task" | "resume" | "emergency stop" | "رکو" | "بس") {
                return Ok("Nothing is running.".into());
            }
            if folder.is_some() || plain.starts_with("goal ") || plain == "clear history" {
                return self.apply(text);
            }
            self.apply(&format!("goal {text}"))?;
            {
                let mut v = self.view();
                v.log.clear();
                v.ended = None;
            }
            return Ok(format!("Goal: {text}"));
        }

        let question = self.view().question.take();
        let command = matches!(
            plain.as_str(),
            "stop" | "ruko" | "bas" | "pause" | "رکو" | "بس" | "emergency stop" | "resume" | "continue"
                | "report continue karo" | "جاری رکھو" | "cancel" | "cancel this task" | "cancel all"
                | "cancel everything" | "save" | "reconcile" | "recheck" | "clear history"
        ) || ["first ", "later "].iter().any(|p| plain.starts_with(p));
        let restored = self.restored.swap(false, SeqCst);
        if command {
            let ended = plain.starts_with("cancel");
            if !ended && !plain.starts_with("resume") {
                // Pausing or a side task does not answer the question.
                self.view().question = question;
            }
            let result = self.apply(text);
            if ended && result.is_ok() {
                self.view().ended = Some("Stopped");
            }
            return result;
        }

        // Anything else steers the current goal. It never replaces it.
        let was_override = self.control.taken_over();
        if let Some(q) = question {
            self.engine().change(|s| {
                s.goal()?.evidence.push(format!("Asked “{q}” the owner answered “{text}”"));
                Ok(())
            })?;
            self.sync();
        } else {
            let line = if ["also ", "aur ", "include "].iter().any(|p| plain.starts_with(p)) {
                text.to_string()
            } else {
                format!("add {text}")
            };
            self.apply(&line)?;
        }
        self.log(format!("{MINE}{text}"));
        if restored {
            // Writing to a goal left from last time means go on with it.
            self.apply("resume")?;
        } else if self.control.held() {
            self.log("Added. I am paused, so press Resume when I should go on.");
        }
        Ok(if was_override { "Steered. Carrying on with that." } else { "Steered." }.into())
    }
}

pub fn run(goal: Option<String>) -> Result<()> {
    unsafe {
        use windows::Win32::UI::HiDpi::*;
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let shared: &'static Shared = Box::leak(Box::new(Shared::open(&crate::agent::console::root()?)?));
    let diary = shared.dir.join("bhai.log");
    if std::fs::metadata(&diary).is_ok_and(|m| m.len() > 1_000_000) {
        let _ = std::fs::rename(&diary, shared.dir.join("bhai.old.log"));
    }
    shared.trace("== Bhai opened");
    std::panic::set_hook(Box::new(|p| shared.trace(&format!("CRASH {p}"))));
    control::watch(&shared.control)?;
    if let Some(goal) = goal {
        shared.say(&goal).context("Could not start that goal")?;
    }
    std::thread::spawn(move || worker::run(shared));
    std::thread::spawn(move || voice::run(shared));
    std::thread::spawn(move || overlay::run(shared));
    let result = hud::run(shared);
    shared.trace("== Bhai closed");
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open() -> (tempfile::TempDir, Shared) {
        let dir = tempfile::tempdir().unwrap();
        let s = Shared::open(dir.path()).unwrap();
        (dir, s)
    }

    #[test]
    fn steering_keeps_the_goal_and_adds_the_instruction() {
        let (_dir, s) = open();
        s.say("Find three suppliers in Chrome").unwrap();
        let plan = s.control.generation();
        s.say("only ones in Karachi").unwrap();
        s.say("aur prices bhi add karo").unwrap();
        let e = s.engine();
        let g = e.state.current().unwrap();
        assert_eq!((g.id, g.title.as_str()), (1, "Find three suppliers in Chrome"));
        assert_eq!(g.additions, ["only ones in Karachi", "aur prices bhi add karo"]);
        assert_eq!(e.state.stack.len(), 1);
        assert!(!s.control.valid(plan), "the plan made before steering is void");
    }

    #[test]
    fn key_words_control_the_goal() {
        let (_dir, s) = open();
        assert!(s.say("madad").unwrap().contains("ruk jao"));
        s.say("Write a letter").unwrap();
        s.say("Bhai, ruk jao").unwrap();
        assert!(s.control.held());
        s.say("aage barho").unwrap();
        assert!(!s.control.held());
        s.say("Naya goal: sirf teen rows banao, save mat karna").unwrap();
        let e = s.engine();
        assert_eq!((e.state.stack.len(), e.state.current().unwrap().title.as_str()), (1, "sirf teen rows banao, save mat karna"));
    }

    #[test]
    fn a_list_runs_in_order_and_a_goal_can_be_repeated() {
        let (dir, s) = open();
        assert!(s.say("phir se karo").is_err() && s.engine().state.current().is_none());
        s.say("goals: Open Word; Open Excel; Open Paint").unwrap();
        {
            let e = s.engine();
            assert_eq!((e.state.current().unwrap().title.as_str(), e.state.queue.len()), ("Open Word", 2));
        }
        s.say("wapas karo").unwrap();
        assert!(s.engine().state.current().unwrap().additions[0].starts_with("Undo only the last thing"));
        s.say("cancel").unwrap();
        assert_eq!(s.engine().state.current().unwrap().title, "Open Excel");
        s.say("cancel everything").unwrap();
        config::save_recipe(dir.path(), config::Recipe { name: config::LAST.into(), goal: "Open Word".into(), steps: vec![] }).unwrap();
        s.say("phir se karo").unwrap();
        assert_eq!(s.engine().state.current().unwrap().title, "Open Word");
        assert!(s.say("saved goal: last").is_err(), "it never disturbs a running goal");
    }

    #[test]
    fn steering_after_an_override_continues_but_a_pause_stays() {
        let (_dir, s) = open();
        s.say("Write a letter").unwrap();
        s.control.take_over();
        assert!(s.control.held());
        s.say("use my name").unwrap();
        assert!(!s.control.held());
        s.say("ruko").unwrap();
        s.say("make it shorter").unwrap();
        assert!(s.control.held(), "only resume releases an explicit pause");
        s.say("resume").unwrap();
        assert!(!s.control.held());
    }

    #[test]
    fn status_changes_nothing_and_answers_stay_on_the_goal() {
        let (_dir, s) = open();
        assert_eq!(s.say("stop").unwrap(), "Nothing is running.");
        s.say("Open the report").unwrap();
        let (generation, revision) = (s.control.generation(), s.control.revision());
        assert!(s.say("kitna kaam hua?").unwrap().contains("Open the report"));
        assert_eq!((generation, revision), (s.control.generation(), s.control.revision()));
        s.view().question = Some("Which folder?".into());
        s.say("the second one").unwrap();
        assert!(s.view().question.is_none());
        assert!(s.engine().state.status().contains("the second one"));
        s.say("cancel").unwrap();
        assert!(s.engine().state.current().is_none());
    }

    #[test]
    fn recipes_start_the_same_goal_with_guidance() {
        let (_dir, s) = open();
        assert!(s.say("save recipe weekly").is_err());
        s.view().last = Some(("Fill the weekly sheet".into(), vec!["Open Excel".into()]));
        s.say("save recipe Weekly").unwrap();
        s.say("run recipe weekly").unwrap();
        let status = s.engine().state.status();
        assert!(status.contains("Fill the weekly sheet") && status.contains("not done yet this time: Open Excel"));
    }

    #[test]
    fn lessons_are_kept_apart_from_the_goal() {
        let (dir, s) = open();
        s.say("Yaad rakho: files Desktop par save karo").unwrap();
        assert!(s.engine().state.current().is_none(), "a lesson is not a goal");
        assert_eq!(manual::Learned::load(dir.path()).unwrap().lessons, ["files Desktop par save karo"]);
        s.say("Open the price list").unwrap();
        s.say("forget the second page").unwrap();
        assert_eq!(s.engine().state.current().unwrap().additions, ["forget the second page"]);
        s.say("bhool jao desktop").unwrap();
        assert!(manual::Learned::load(dir.path()).unwrap().lessons.is_empty());
    }

    #[test]
    fn a_goal_from_last_time_waits_for_resume() {
        let (dir, s) = open();
        s.say("Tidy the notes").unwrap();
        drop(s);
        let s = Shared::open(dir.path()).unwrap();
        assert!(s.control.held());
        assert_eq!(s.engine().state.current().unwrap().title, "Tidy the notes");
        s.say("start with today").unwrap();
        assert!(!s.control.held(), "writing to it carries on");
        s.say("pause").unwrap();
        s.say("and yesterday").unwrap();
        assert!(s.control.held(), "a pause the owner asked for stays");
        assert!(s.view().log.back().unwrap().contains("Resume"), "and says so");
    }
}
