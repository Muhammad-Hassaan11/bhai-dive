pub mod console;
mod planner;
pub(crate) mod report;
mod store;
#[cfg(test)]
mod tests;
pub use console::{demo, run};

use anyhow::{bail, ensure, Context, Result};
use report::Report;
use serde::{Deserialize, Serialize};
use std::{collections::VecDeque, path::Path};
use store::Store;

/// One thing to do and what will show on screen once it is done.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Step {
    pub(crate) text: String,
    pub(crate) proof: String,
    /// Words that were on screen when it was finished.
    pub(crate) done: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Goal {
    pub(crate) id: u64,
    revision: u64,
    pub(crate) title: String,
    pub(crate) additions: Vec<String>,
    pub(crate) evidence: Vec<String>,
    pub(crate) paused: bool,
    pub(crate) report: Option<Report>,
    #[serde(default)]
    pub(crate) steps: Vec<Step>,
    /// The revision the steps were made for. An added instruction makes them out of date.
    #[serde(default)]
    planned: u64,
}

impl Goal {
    pub(crate) fn needs_steps(&self) -> bool {
        self.steps.is_empty() || self.planned != self.revision
    }
    pub(crate) fn drop_plan(&mut self) {
        self.planned = 0;
    }
    /// Takes a new plan. What is finished stays finished.
    pub(crate) fn adopt(&mut self, new: Vec<Step>) {
        self.steps.retain(|s| s.done.is_some());
        self.steps.extend(new);
        self.planned = self.revision;
    }
    pub(crate) fn open_steps(&self) -> Vec<(usize, &Step)> {
        self.steps.iter().enumerate().filter(|(_, s)| s.done.is_none()).map(|(i, s)| (i + 1, s)).collect()
    }

    pub(crate) fn status(&self) -> String {
        let mut s = format!(
            "#{} v{} | {} | {}",
            self.id,
            self.revision,
            if self.paused { "paused" } else { "active" },
            self.title
        );
        for a in &self.additions {
            s += &format!("\n  Requirement: {a}")
        }
        for e in &self.evidence {
            s += &format!("\n  Note: {e}")
        }
        for (i, step) in self.steps.iter().enumerate() {
            s += &match &step.done {
                Some(seen) => format!("\n  Step {} DONE: {} (seen: {seen})", i + 1, step.text),
                None => format!("\n  Step {} OPEN: {} (done when: {})", i + 1, step.text, step.proof),
            }
        }
        if let Some(r) = &self.report {
            s += &format!("\n  {}", r.status())
        }
        s
    }

    fn amend(&mut self, text: &str) -> Result<()> {
        ensure!(!text.trim().is_empty(), "What should I add?");
        if self.additions.iter().any(|a| a.eq_ignore_ascii_case(text)) {
            return Ok(());
        }
        if let Some(r) = self.report.as_mut() {
            let mut fields = r.fields;
            let lower = normalize(text);
            let mut recognized = false;
            for word in lower.split(|c: char| c.is_whitespace() || c == ',' || c == '،') {
                match word {
                    "tax"|"taxes"|"ٹیکس"=>{fields.tax=true;recognized=true},
                    "date"|"dates"|"تاریخ"=>{fields.date=true;recognized=true},
                    "prices"|"price"|"قیمت"|"excel"=>recognized=true,
                    "also" | "include" | "add" | "now" | "and" | "aur" | "bhi" | "karo"
                    | "please" | "actually" | "use" | "اور" | "بھی" | "شامل" | "کرو" | "" => {},
                    _=>bail!("Only price, tax and date fields are supported for invoices. No change made."),
                }
            }
            ensure!(recognized, "Specify price, tax or date");
            if fields == r.fields {
                return Ok(());
            }
            r.fields = fields;
        }
        self.additions.push(text.into());
        self.revision += 1;
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct State {
    version: u8,
    next: u64,
    pub(crate) stack: Vec<Goal>,
    pub(crate) queue: VecDeque<Goal>,
    pub(crate) history: Vec<String>,
    pub(crate) hold: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            version: 1,
            next: 1,
            stack: vec![],
            queue: VecDeque::new(),
            history: vec![],
            hold: false,
        }
    }
}

#[derive(PartialEq)]
pub(crate) enum Start {
    Main,
    First,
    Later,
}

impl State {
    pub(crate) fn current(&self) -> Option<&Goal> {
        self.stack.last()
    }
    pub(crate) fn goal(&mut self) -> Result<&mut Goal> {
        self.stack
            .last_mut()
            .context("Start a goal or report first")
    }
    pub(crate) fn active(&self) -> Result<&Goal> {
        let g = self.current().context("No active goal")?;
        ensure!(!self.hold && !g.paused, "Paused. Use resume first");
        Ok(g)
    }
    pub(crate) fn status(&self) -> String {
        let mut s = self
            .current()
            .map(Goal::status)
            .unwrap_or_else(|| "No active goal. Type help to begin.".into());
        if self.hold {
            s = format!("ON HOLD | Review before resume\n{s}")
        }
        for g in self.stack.iter().rev().skip(1) {
            s += &format!("\n  Suspended #{} {}", g.id, g.title)
        }
        for g in &self.queue {
            s += &format!("\n  Queued #{} {}", g.id, g.title)
        }
        s
    }
    pub(crate) fn start(&mut self, mode: Start, title: &str, report: Option<Report>) -> Result<()> {
        ensure!(!title.trim().is_empty(), "Specify a task");
        ensure!(
            self.current().is_none() || mode != Start::Main,
            "Existing goal retained. Use first, later or cancel this task"
        );
        ensure!(!self.hold, "Resume or cancel before starting another goal");
        let g = Goal {
            id: self.next,
            revision: 1,
            title: title.into(),
            additions: vec![],
            evidence: vec![],
            paused: false,
            report,
            steps: vec![],
            planned: 0,
        };
        self.next += 1;
        if mode == Start::Later && self.current().is_some() {
            self.queue.push_back(g)
        } else {
            self.stack.push(g)
        }
        Ok(())
    }
    pub(crate) fn finish(&mut self, result: &str) -> Result<()> {
        let g = self.stack.pop().context("No current task")?;
        self.history
            .push(format!("#{} v{} {} | {result}", g.id, g.revision, g.title));
        if let Some(parent) = self.stack.last_mut() {
            parent
                .evidence
                .push(format!("Side task #{} {} | {result}", g.id, g.title));
        } else {
            if let Some(next) = self.queue.pop_front() {
                self.stack.push(next)
            } else {
                self.hold = false
            }
        }
        Ok(())
    }
    fn pending(&self) -> bool {
        self.current()
            .and_then(|g| g.report.as_ref())
            .is_some_and(|r| r.pending.is_some())
    }
}

pub(crate) fn normalize(s: &str) -> String {
    s.trim()
        .trim_end_matches(['.', '!', '?', '؟', '۔'])
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

pub(crate) struct Engine {
    epoch: u64,
    store: Store,
    pub(crate) state: State,
}

impl Engine {
    pub(crate) fn open(dir: &Path) -> Result<Self> {
        let (store, state) = Store::open(dir)?;
        Ok(Self {
            store,
            state,
            epoch: 0,
        })
    }
    // Publish new in-memory state only after the checkpoint succeeds.
    pub(crate) fn change(&mut self, op: impl FnOnce(&mut State) -> Result<()>) -> Result<()> {
        let mut next = self.state.clone();
        op(&mut next)?;
        self.store.save(&next)?;
        self.state = next;
        self.epoch += 1;
        Ok(())
    }

    pub(crate) fn step(&mut self) -> Result<String> {
        self.state.active()?;
        let mut message = String::new();
        self.change(|s| {
            message = s
                .goal()?
                .report
                .as_mut()
                .context("Only invoice reports run automatically")?
                .step()?;
            Ok(())
        })?;
        Ok(message)
    }

    fn save_report(&mut self) -> Result<String> {
        let g = self.state.active()?;
        let r = g.report.as_ref().context("No invoice report")?;
        ensure!(
            r.pending.is_none(),
            "Use reconcile to inspect the last save"
        );
        r.validate()?;
        let path = self
            .store
            .root
            .join(format!("report-{}-v{}.xlsx", g.id, g.revision));
        ensure!(
            !path.try_exists()?,
            "Output already exists. Move it aside before saving"
        );
        self.change(|s| {
            s.goal()?.report.as_mut().context("No report")?.pending = Some(path.clone());
            Ok(())
        })?;
        self.state
            .active()?
            .report
            .as_ref()
            .context("No report")?
            .publish(&path)
            .context("Save interrupted. Run reconcile before retrying")?;
        self.reconcile()
    }

    fn reconcile(&mut self) -> Result<String> {
        let g = self.state.active()?;
        let report = g.report.as_ref().context("No report")?;
        let path = report.pending.as_ref().context("No uncertain save")?;
        if !path.try_exists()? {
            self.change(|s| {
                s.goal()?.report.as_mut().context("No report")?.pending = None;
                Ok(())
            })?;
            return Ok(
                "No workbook found. Check the destination before explicitly saving again.".into(),
            );
        }
        report
            .verify(path)
            .context("Existing workbook differs. Kept on disk for inspection")?;
        let result = format!("Verified {} | {}", path.display(), report.coverage());
        self.change(|s| s.finish(&result))?;
        Ok(result)
    }

    pub(crate) fn input(&mut self, line: &str) -> Result<String> {
        let line = line.trim();
        let text = normalize(line);
        let (verb, arg) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let arg = arg.trim();
        let verb = verb.to_ascii_lowercase();
        match text.as_str() {
            "status" | "how far are you" | "kitna kaam hua" | "کتنا کام ہوا" => {
                return Ok(self.state.status())
            }
            "history" => return Ok(self.state.history.join("\n")),
            "save" => return self.save_report(),
            "reconcile" => return self.reconcile(),
            "step" => return self.step(),
            "pause" | "ruko" | "bas" | "stop" | "رکو" | "بس" => self.change(|s| {
                s.goal()?.paused = true;
                Ok(())
            })?,
            "emergency stop" => self.change(|s| {
                s.hold = true;
                Ok(())
            })?,
            "resume" | "continue" | "report continue karo" | "جاری رکھو" => {
                self.change(|s| {
                    s.hold = false;
                    if let Some(g) = s.stack.last_mut() {
                        g.paused = false;
                    }
                    Ok(())
                })?
            }
            "cancel everything" | "cancel all" => self.change(|s| {
                for g in s.stack.drain(..).chain(s.queue.drain(..)) {
                    let uncertain = g
                        .report
                        .and_then(|r| r.pending)
                        .map(|p| format!(" | check {}", p.display()))
                        .unwrap_or_default();
                    s.history
                        .push(format!("#{} Cancelled: {}{uncertain}", g.id, g.title));
                }
                s.hold = false;
                Ok(())
            })?,
            _ if self.state.pending() => {
                bail!("Use reconcile or cancel everything before changing the task")
            }
            "cancel this task" | "cancel" => self.change(|s| s.finish("Cancelled"))?,
            "recheck" => self.change(|s| {
                s.active()?;
                s.goal()?.report.as_mut().context("No report")?.reset();
                Ok(())
            })?,
            "clear history" => self.change(|s| {
                s.history.clear();
                Ok(())
            })?,
            _ => self.change(|s| s.handle_request(&verb, arg, line, &text))?,
        }
        Ok(self.state.status())
    }
}

impl State {
    fn handle_request(&mut self, verb: &str, arg: &str, line: &str, text: &str) -> Result<()> {
        let amendment = [
            "also ",
            "now include ",
            "include ",
            "aur ",
            "actually use ",
            "اور ",
        ]
        .iter()
        .any(|p| text.starts_with(p));
        match verb {
            "goal" => self.start(Start::Main, arg, None),
            "first" => self.start(Start::First, arg, None),
            "later" => self.start(Start::Later, arg, None),
            "report" => {
                ensure!(!arg.is_empty(), "Use report <folder>");
                ensure!(
                    self.current().is_none(),
                    "Finish or cancel the current task before a new report"
                );
                let report = Report::new(Path::new(arg.trim_matches('"')))?;
                let title = format!("Review invoices in {arg} and create an Excel report");
                self.start(Start::Main, &title, Some(report))
            }
            "note" if !arg.is_empty() => {
                self.goal()?.evidence.push(arg.into());
                Ok(())
            }
            "done" if !arg.is_empty() => {
                ensure!(
                    self.active()?.report.is_none(),
                    "Use save to verify a report"
                );
                self.finish(&format!("User confirmed: {arg}"))
            }
            "add" => self.goal()?.amend(arg),
            _ if amendment => self.goal()?.amend(line),
            _ => bail!(
                "No changes. Use add to amend, first for a side task, later to queue, or help."
            ),
        }
    }
}
