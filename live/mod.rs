//! Live mode. Bhai pursues the current goal on the visible desktop while the user watches and steers.
mod apps;
mod brain;
mod config;
mod control;
mod gate;
mod hud;
mod input;
mod overlay;
mod screen;
mod voice;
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

#[derive(Default)]
pub struct View {
    pub card: Option<Card>,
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
        };
        shared.sync();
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

    pub fn log(&self, line: impl Into<String>) {
        let mut v = self.view();
        v.log.push_back(line.into());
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
        let text = text.trim();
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
                return Ok(format!("Running recipe {name}."));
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
            return Ok(format!("Goal: {text}"));
        }

        let question = self.view().question.take();
        let command = matches!(
            plain.as_str(),
            "stop" | "ruko" | "bas" | "pause" | "رکو" | "بس" | "emergency stop" | "resume" | "continue"
                | "report continue karo" | "جاری رکھو" | "cancel" | "cancel this task" | "cancel all"
                | "cancel everything" | "save" | "reconcile" | "recheck" | "clear history"
        ) || ["first ", "later "].iter().any(|p| plain.starts_with(p));
        if command {
            let ended = plain.starts_with("cancel");
            if !ended && !plain.starts_with("resume") {
                // Pausing or a side task does not answer the question.
                self.view().question = question;
            }
            return self.apply(text);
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
        self.log(format!("↪ You steered: {text}"));
        Ok(if was_override { "Steered. Carrying on with that." } else { "Steered." }.into())
    }
}

pub fn run(goal: Option<String>) -> Result<()> {
    unsafe {
        use windows::Win32::UI::HiDpi::*;
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let shared: &'static Shared = Box::leak(Box::new(Shared::open(&crate::agent::console::root()?)?));
    control::watch(&shared.control)?;
    if let Some(goal) = goal {
        shared.say(&goal).context("Could not start that goal")?;
    }
    std::thread::spawn(move || worker::run(shared));
    std::thread::spawn(move || voice::run(shared));
    std::thread::spawn(move || overlay::run(shared));
    hud::run(shared)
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
    fn a_goal_from_last_time_waits_for_resume() {
        let (dir, s) = open();
        s.say("Tidy the notes").unwrap();
        drop(s);
        let s = Shared::open(dir.path()).unwrap();
        assert!(s.control.held());
        assert_eq!(s.engine().state.current().unwrap().title, "Tidy the notes");
    }
}
