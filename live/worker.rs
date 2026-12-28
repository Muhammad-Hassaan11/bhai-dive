//! Look, think, check, act, look again.
use super::{
    excel,
    apps,
    brain::{self, Action, Brain, Brief, Tick},
    config::{self, Pace},
    gate::{self, Approval, Facts, Intent, Target},
    input::{self, Ticket},
    manual::{self, Learned},
    sheet, screen::{self, Eyes, Frame},
    Phase, Request, Shared,
};
use anyhow::{bail, ensure, Context, Result};
use std::{
    collections::VecDeque,
    thread::sleep,
    time::{Duration, Instant},
};
use windows::Win32::Foundation::{POINT, RECT};

const STRIKES: u32 = 3;
const TURNS: u32 = 60;
/// Turns one step may take before the plan is questioned.
const STALL: u32 = 15;

/// Height over width of a screenshot, and the middle of each drawn part in it from 0 to 1.
type Snip = (f64, Vec<(String, f64, f64)>);

#[derive(Default)]
struct Run {
    goal: u64,
    turns: u32,
    strikes: u32,
    history: VecDeque<String>,
    last: Option<Frame>,
    acted: bool,
    worked: Vec<String>,
    repeats: u32,
    tried: Vec<(String, u64)>,
    /// Turns since a step was finished, and whether a new plan was already tried.
    stalled: u32,
    /// Text of the last screens, because reading a long page is proved by all of it.
    read: VecDeque<String>,
    replanned: bool,
    kind: String,
    /// What was drawn and where on screen, then the same inside the screenshot.
    drawn: Vec<(String, RECT)>,
    snipped: Option<Snip>,
    /// Why the last claim to be finished failed, until something new is done.
    unmet: Option<String>,
    typed: String,
    /// Everything typed for this goal.
    entered: String,
}

impl Run {
    /// True the third time the same click is tried on the same screen, even with other steps between.
    fn circling(&mut self, action: &Action, frame: &Frame) -> bool {
        let Action::Click { id, x, y, .. } = action else { return false };
        let name = id.and_then(|i| frame.controls.get(i.wrapping_sub(1))).map(|c| c.name.clone());
        let key = (name.unwrap_or_else(|| format!("{x:?},{y:?}")), frame.fingerprint());
        self.tried.push(key.clone());
        self.tried.iter().filter(|t| **t == key).count() >= 3
    }

    /// Three pointer moves of the same kind in a row, such as opening row after row.
    fn repeating(&mut self, action: &Action) -> bool {
        let kind = match action {
            Action::Click { button, count, .. } => format!("click {button} {count}"),
            Action::Scroll { .. } => "scroll".into(),
            Action::Drag { .. } | Action::Draw { .. } => "drag".into(),
            // Typing between clicks is part of the same routine.
            _ => return self.repeats >= 3,
        };
        self.repeats = if kind == self.kind { self.repeats + 1 } else { 1 };
        self.kind = kind;
        self.repeats >= 3
    }

    /// Text went in, so clicking the same box for the next line is work and not a circle.
    /// The same text again does not count.
    fn moves_on(&mut self, action: &Action) -> bool {
        let Action::Type { text } = action else { return false };
        std::mem::replace(&mut self.typed, text.clone()) != *text
    }

    fn note(&mut self, line: String) {
        self.history.push_back(line);
        while self.history.len() > 12 {
            self.history.pop_front();
        }
    }
}

pub fn run(shared: &'static Shared) {
    let eyes = match Eyes::open() {
        Ok(e) => e,
        Err(e) => {
            shared.view().question = Some(format!("Cannot read the screen: {e:#}"));
            return;
        }
    };
    let mut run = Run::default();
    let mut idle = String::new();
    let mut brain: Option<(String, Box<dyn Brain>)> = None;
    loop {
        let open = idle_gate(shared, &mut run);
        let state = format!("{:?}, {}", shared.view().phase, shared.control.why());
        if !open && state != idle {
            shared.trace(&format!("Waiting: {state}"));
        }
        idle = if open { String::new() } else { state };
        if !open {
            shared.control.set_running(false);
            sleep(Duration::from_millis(60));
            continue;
        }
        let (provider, model) = {
            let c = shared.config();
            (c.provider, c.model().to_string())
        };
        let id = format!("{provider:?}/{model}");
        if brain.as_ref().is_none_or(|b| b.0 != id) {
            match brain::open(provider, &model) {
                Ok(b) => brain = Some((id, b)),
                Err(e) => {
                    ask(shared, format!("{e:#}. Then press Resume or send a steer."));
                    continue;
                }
            }
        }
        let Some((_, b)) = brain.as_mut() else { continue };
        if let Err(e) = turn(shared, &eyes, b.as_mut(), &mut run) {
            let e = format!("{e:#}");
            shared.log(format!("⚠ {e}"));
            run.note(format!("Problem: {e}"));
            run.strikes += 1;
            brain = None;
            if run.strikes >= STRIKES {
                run.strikes = 0;
                ask(shared, format!("I'm stuck: {e}. What should I try?"));
            } else {
                sleep(Duration::from_millis(900));
            }
        }
    }
}

/// True when the desktop is ours to use right now.
fn idle_gate(shared: &Shared, run: &mut Run) -> bool {
    let c = &shared.control;
    let (goal, report) = {
        let e = shared.engine();
        (
            e.state.current().map(|g| g.id),
            e.state.current().and_then(|g| g.report.as_ref()).map(|r| r.pending.is_none() && r.remaining() > 0),
        )
    };
    let Some(goal) = goal else {
        shared.view().phase = Phase::Idle;
        return false;
    };
    if goal != run.goal {
        *run = Run { goal, ..Run::default() };
    }
    if c.held() {
        shared.view().phase = Phase::Paused;
        return false;
    }
    if shared.view().question.is_some() {
        shared.view().phase = Phase::Waiting;
        return false;
    }
    if let Some(remaining) = report {
        // Invoice reports use the verified local reader, not the mouse.
        let doing = if remaining {
            shared.engine().step().unwrap_or_else(|e| {
                c.hold(true);
                format!("Stopped review: {e:#}")
            })
        } else {
            "Every invoice is checked. Send “save” to write the workbook.".into()
        };
        let mut v = shared.view();
        v.phase = if remaining { Phase::Acting } else { Phase::Waiting };
        v.doing = doing;
        return false;
    }
    if !shared.config().consented() {
        let mut v = shared.view();
        v.phase = Phase::Waiting;
        v.doing = "Choose who may see your screen before I start.".into();
        return false;
    }
    if !c.ready() {
        shared.view().phase = Phase::Yielding;
        c.set_running(true);
        sleep(Duration::from_millis(60));
        return false;
    }
    true
}

fn ask(shared: &Shared, question: String) {
    shared.log(format!("? {question}"));
    shared.news(format!("Bhai needs an answer from the user: {question}"));
    let mut v = shared.view();
    v.phase = Phase::Waiting;
    v.question = Some(question);
    drop(v);
    shared.chime(false);
}

fn phase(shared: &Shared, phase: Phase, doing: Option<&str>) {
    shared.trace(&format!("{phase:?} {}", doing.unwrap_or_default()));
    let mut v = shared.view();
    v.phase = phase;
    if let Some(d) = doing {
        v.doing = d.into();
    }
}

fn turn(shared: &Shared, eyes: &Eyes, brain: &mut dyn Brain, run: &mut Run) -> Result<()> {
    let c = &shared.control;
    c.set_running(true);
    let generation = c.generation();
    if run.turns >= TURNS {
        run.turns = 0;
        ask(shared, format!("I've taken {TURNS} steps on this. Should I keep going?"));
        return Ok(());
    }
    run.turns += 1;

    phase(shared, Phase::Looking, None);
    let pictures = shared.config().pictures;
    let began = Instant::now();
    let frame = eyes.look(pictures)?;
    shared.trace(&format!("Read {} in {:.1} s: {} controls, {} letters", frame.window.process, began.elapsed().as_secs_f32(), frame.controls.len(), frame.text.len()));
    if run.acted && run.last.as_ref().is_some_and(|l| l.looks_like(&frame)) {
        run.strikes += 1;
        run.note("The screen did not change after that".into());
        if run.strikes >= STRIKES {
            run.strikes = 0;
            run.acted = false;
            ask(shared, "Three tries changed nothing on screen. What should I do differently?".into());
            return Ok(());
        }
    } else if run.acted {
        run.strikes = 0;
    }
    run.acted = false;

    // Checked before anything is sent, so a blocked window never reaches the model.
    let place = format!("{} {}", frame.window.title, frame.window.process);
    let (blocked, plan_first, limit) = {
        let c = shared.config();
        (c.blocks(&place).map(String::from), c.plan_first, c.daily_steps)
    };
    if let Some(b) = blocked {
        ask(shared, format!("“{b}” is on your blocked list and it is in front. Switch to another window, then press Resume."));
        return Ok(());
    }
    if !config::count_step(&shared.dir, limit)? {
        ask(shared, format!("Today's limit of {limit} steps is used up. Raise it in settings or continue tomorrow."));
        return Ok(());
    }
    phase(shared, Phase::Thinking, None);
    run.stalled += 1;
    if run.stalled > STALL {
        run.stalled = 0;
        if std::mem::replace(&mut run.replanned, true) {
            let step = shared.engine().state.active()?.open_steps().first().map(|s| s.1.text.clone()).unwrap_or_default();
            ask(shared, format!("This step is not getting finished: {step}. How should I do it?"));
            return Ok(());
        }
        run.note(format!("{STALL} turns finished no step, so the plan needs another way"));
        shared.engine().change(|s| {
            s.goal()?.drop_plan();
            Ok(())
        })?;
    }
    let (goal, title, now, fresh, first) = {
        let e = shared.engine();
        let g = e.state.active()?;
        let now = g.open_steps().first().map(|(n, s)| format!("step {n}: {} (done when: {})", s.text, s.proof)).unwrap_or_default();
        (g.status(), g.title.clone(), now, g.needs_steps(), g.steps.is_empty())
    };
    // A damaged lessons file must not stop the work, but the owner should know.
    let learned = Learned::load(&shared.dir).unwrap_or_else(|e| {
        shared.log(format!("⚠ {e:#}"));
        Learned::default()
    });
    let manual = format!("{}{}", manual::pages(&format!("{place} {now} {}", if fresh { &title } else { "" })), learned.page(&title));
    let manual = manual + &learned.details_page(&format!("{place} {now} {title}"));
    let history: Vec<_> = run.history.iter().cloned().collect();
    let (used, skill) = super::skills::pages(&shared.dir, &now, &format!("{title} {place}"));
    if fresh && !used.is_empty() {
        shared.log(format!("Using {}", used.join(", ")));
    }
    let manual = manual + &skill;
    let brief = Brief { goal: &goal, now: &now, manual: &manual, history: &history };
    if fresh {
        let steps = brain::outline(brain, Brief { now: "", ..brief }, &frame)?;
        if !c.valid(generation) {
            return Ok(());
        }
        // Only the first plan needs a yes. Later ones follow what the owner just added.
        if plan_first && first {
            let revision = c.revision();
            let approval = Approval { revision, window: 0, action: format!("{steps:?}") };
            let list = steps.iter().enumerate().map(|(i, s)| format!("{}. {}", i + 1, s.text)).collect::<Vec<_>>().join("\n");
            // The plan is part of the question, so nobody approves something they cannot see.
            let question = format!("Follow this plan?\n{list}");
            if approve(shared, &frame, &question, "Risky steps will still ask again.".into(), approval).is_err() {
                if c.revision() == revision && !c.held() {
                    ask(shared, "What should I change in the plan?".into());
                }
                return Ok(());
            }
        }
        shared.trace(&format!("Plan: {}", steps.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join(" / ")));
        let criteria: Vec<_> = steps.iter().enumerate().map(|(i, s)| format!("{}. {}", i + 1, if s.proof.is_empty() { &s.text } else { &s.proof })).collect();
        shared.log(format!("Done when:\n{}", criteria.join("\n")));
        shared.engine().change(|s| {
            s.goal()?.adopt(steps);
            Ok(())
        })?;
        return Ok(());
    }
    let asked = Instant::now();
    let plan = brain::plan(brain, brief, &frame)?;
    shared.trace(&format!("The model took {:.1} s for {} controls", asked.elapsed().as_secs_f32(), frame.controls.len()));
    if !c.valid(generation) {
        // The user moved, spoke or changed the goal while the model was thinking.
        run.note("The owner stepped in, so your last reply was thrown away. None of its actions happened. Give them again if they are still needed".into());
        return Ok(());
    }
    run.read.push_back(format!("{}\n{}", frame.window.title, frame.text));
    if run.read.len() > 10 {
        run.read.pop_front();
    }
    for t in &plan.ticks {
        tick(shared, brain, run, &frame, t)?;
    }
    if !plan.note.trim().is_empty() {
        record(shared, plan.note.trim())?;
    }
    if !plan.say.trim().is_empty() {
        phase(shared, Phase::Acting, Some(plan.say.trim()));
        shared.log(plan.say.trim());
    }

    let saying = plan.say.trim().to_string();
    let mut tool = false;
    let place = frame.window.title.to_lowercase();
    let drawing = ["paint", "excalidraw", "blender"].iter().any(|a| place.contains(a));
    for (i, action) in plan.actions.into_iter().take(8).enumerate() {
        // Picking a tool with a key and then using it is one movement.
        let uses_tool = tool && matches!(action, Action::Click { x: Some(_), y: Some(_), .. } | Action::Drag { .. });
        let in_excel = frame.window.process.eq_ignore_ascii_case("excel") && matches!(action, Action::Fill { .. } | Action::Chart { .. });
        if i > 0 && action.needs_fresh_look() && !uses_tool && !in_excel {
            break;
        }
        // In a drawing app the same goes for a tool button.
        tool = matches!(action, Action::Key { .. }) || drawing && matches!(action, Action::Click { id: Some(_), x: None, .. });
        match action {
            Action::Ask { question } => {
                ask(shared, question);
                return Ok(());
            }
            Action::Show { text, x, y, last } => {
                // The answer itself may be the one step left.
                if last && still_open(shared, run, 1)? {
                    return Ok(());
                }
                let p = point(&frame, None, x, y, brain.per_mille()).ok().flatten().unwrap_or(POINT {
                    x: (frame.monitor.left + frame.monitor.right) / 2,
                    y: (frame.monitor.top + frame.monitor.bottom) / 3,
                });
                shared.news(format!("Bhai wrote this answer on the screen. Read it to the user briefly: {text}"));
                shared.view().card = Some(super::Card { text: text.clone(), x: p.x, y: p.y });
                run.note(format!("Answered on screen: {text}"));
                if last {
                    learn(shared, run);
                    shared.engine().change(|s| s.finish(&format!("Answered: {text}")))?;
                    shared.sync();
                    shared.view().ended = Some("Finished");
                    phase(shared, Phase::Idle, Some("Answered on screen."));
                    return Ok(());
                }
                record(shared, &format!("Answered on screen: {text}"))?;
            }
            Action::Done { evidence } => {
                // Claiming it again without doing anything new cannot change the answer.
                if let Some(reason) = run.unmet.take() {
                    run.strikes = 0;
                    ask(shared, format!("I think I am finished, but this is not proved: {reason}. Is it done, or what is missing?"));
                    return Ok(());
                }
                if still_open(shared, run, 0)? {
                    return Ok(());
                }
                let goal = shared.engine().state.active()?.status();
                return finish(shared, eyes, brain, run, &goal, &evidence);
            }
            Action::Wait { ms } => {
                let until = Instant::now() + Duration::from_millis(ms.clamp(100, 10_000));
                while Instant::now() < until && c.valid(generation) {
                    sleep(Duration::from_millis(40));
                }
                run.note("Waited".into());
            }
            action => {
                if run.circling(&action, &frame) {
                    run.tried.clear();
                    ask(shared, format!("I keep coming back to the same step ({}). What should I do instead?", saying));
                    return Ok(());
                }
                input::set_fast(match shared.config().pace {
                    Pace::Fast => true,
                    Pace::Balanced => false,
                    Pace::Auto => run.repeating(&action),
                });
                let probe = probe(&frame, &action, brain.per_mille());
                let marks = match &probe {
                    Probe::Spots(at) => at.as_slice(),
                    _ => &[],
                };
                let before = screen::spots(marks);
                let page = if let Probe::Page(area) = probe { Some(screen::Patch::of(area)) } else { None };
                let outcome = act(shared, eyes, &frame, &action, generation, brain.per_mille());
                if outcome.is_ok() && c.valid(generation) {
                    remember(run, &frame, &action, brain.per_mille());
                    let found = if let Some(before) = &page {
                        Some(pasted(run, &frame, before, brain.per_mille()).context("the pasted picture"))
                    } else if marks.is_empty() {
                        None
                    } else {
                        sleep(Duration::from_millis(150));
                        let what = match &action {
                            Action::Type { text } => format!("the label “{text}”"),
                            Action::Drag { label, .. } => format!("“{label}”"),
                            _ => String::new(),
                        };
                        // One spot can be the blinking caret.
                        let changed = screen::spots(marks).iter().zip(&before).filter(|(a, b)| a != b).count();
                        Some(if changed >= 2 { Ok(format!("{what} is there")) } else { Err(anyhow::Error::msg(what)) })
                    };
                    match found {
                        Some(Ok(seen)) => {
                            let proof = format!("Checked on the canvas, {seen}");
                            shared.trace(&proof);
                            run.read.push_back(proof.clone());
                            record(shared, &proof)?;
                        }
                        Some(Err(what)) => {
                            shared.trace(&format!("No sign of {what}"));
                            run.note(format!("The canvas shows no sign of {what}. Check the tool and the place, then do it again"));
                        }
                        None => {}
                    }
                }
                let told = shared.view().proof.take();
                if let (true, Some(proof)) = (outcome.is_ok(), told) {
                    shared.trace(&proof);
                    run.read.push_back(proof.clone());
                    run.stalled = 0;
                    record(shared, &proof)?;
                }
                // Typed text stays out of the record. It may be private.
                let what = match &action {
                    Action::Type { text } => format!("Typed {} characters", text.chars().count()),
                    other => outcome.as_ref().cloned().unwrap_or_else(|_| format!("{other:?}")),
                };
                shared.audit(&frame.window.title, &what, &outcome.as_ref().map_or_else(|e| format!("not done: {e:#}"), |_| "done".into()));
                match outcome {
                    Ok(done) => {
                        shared.log(format!("✓ {done}"));
                        run.worked.push(done.clone());
                        run.unmet = None;
                        if let Action::Type { text } = &action {
                            run.entered += &format!("{text}\n");
                        }
                        if let Action::Form { fields } = &action {
                            for e in fields {
                                run.entered += &format!("{}\n", e.text);
                            }
                        }
                        if run.moves_on(&action) {
                            run.tried.clear();
                        }
                        // Drawing often changes nothing that can be read. Bhai's own account is the proof.
                        let drew = matches!(action, Action::Draw { .. });
                        let blind = frame.jpeg.is_empty() && frame.text.is_empty() && frame.controls.len() < 5;
                        if drew || blind {
                            run.read.push_back(done.clone());
                        }
                        if drew {
                            // The canvas itself was looked at, so this counts as proof.
                            let proof = done.replacen("Draw", "Checked on the canvas, drew", 1);
                            run.read.push_back(proof.clone());
                            run.stalled = 0;
                            record(shared, &proof)?;
                        }
                        if matches!(action, Action::Drag { .. }) && frame.window.process.to_lowercase().starts_with("snip") {
                            // The drag only succeeds once a new picture is on the clipboard.
                            let proof = "Checked: a new screenshot of the selected area is on the clipboard, ready to paste".to_string();
                            run.read.push_back(proof.clone());
                            record(shared, &proof)?;
                        }
                        run.note(done);
                        run.acted = !drew && !blind;
                    }
                    Err(e) if !c.valid(generation) => {
                        run.note(format!("Interrupted by the owner ({e:#}). Check the screen before repeating anything"));
                        return Ok(());
                    }
                    Err(e) => {
                        run.note(format!("Did not work: {e:#}"));
                        shared.log(format!("⚠ {e:#}"));
                        // Another window in front is not a failed attempt. Looking again is enough.
                        if screen::still_current(&frame.window) {
                            run.strikes += 1;
                        }
                        if run.strikes >= STRIKES {
                            run.strikes = 0;
                            ask(shared, format!("I'm stuck: {e:#}. What should I do?"));
                        }
                        break;
                    }
                }
            }
        }
        if !c.valid(generation) {
            break;
        }
    }
    run.last = Some(frame);
    let settle = Instant::now() + Duration::from_millis(350);
    while run.acted && Instant::now() < settle && c.valid(generation) {
        sleep(Duration::from_millis(25));
    }
    Ok(())
}

/// Same letters and digits. A field may add its own dashes and spaces.
fn holds(field: &str, text: &str) -> bool {
    let plain = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    let (field, text) = (plain(field), plain(text));
    field == text || !text.is_empty() && field.contains(&text)
}

/// Fills text fields one after another. Each must have the focus before anything is typed, and is
/// read back afterwards, so a page that moved cannot put a name into the wrong box.
fn fill_form(t: Ticket, eyes: &Eyes, frame: &Frame, fields: &[brain::Entry]) -> Result<String> {
    let mut done: Vec<String> = vec![];
    for e in fields {
        let c = frame.controls.get(e.id.wrapping_sub(1)).context("No such field")?;
        let so_far = || if done.is_empty() { "Nothing was filled yet".to_string() } else { format!("Already filled: {}", done.join(", ")) };
        ensure!(screen::still_current(&frame.window), "The window changed while filling. {}", so_far());
        if holds(&c.value, &e.text) {
            done.push(c.name.clone());
            continue;
        }
        input::glide(t, c.center())?;
        input::click(t, false, 1)?;
        sleep(Duration::from_millis(120));
        let (names, secret) = eyes.focused();
        ensure!(!secret, "That is a password field. The owner has to type it");
        ensure!(!names.is_empty() && (c.name.is_empty() || names.iter().any(|n| screen::same_words(n, &c.name))), "“{}” did not take the cursor. The page may have moved. {}", c.name, so_far());
        input::press(t, "ctrl+a")?;
        input::write(t, &e.text, || screen::still_current(&frame.window))?;
        sleep(Duration::from_millis(150));
        ensure!(holds(&eyes.focused_value(), &e.text), "“{}” does not show what was typed. Look at it before going on. {}", c.name, so_far());
        done.push(if c.name.is_empty() { format!("field {}", e.id) } else { c.name.clone() });
    }
    Ok(done.join(", "))
}

/// Ticks a step only when the quoted words really are on screen, whatever the model says.
/// True when a quote says little by itself: words Bhai typed, or only the name of the window.
fn weak(quote: &str, step: &str, entered: &str, frame: &Frame) -> bool {
    let step = step.to_lowercase();
    let opening = step.starts_with("open ") && !step.contains(" and ");
    let title = screen::same_words(&frame.window.title, quote) && !screen::same_words(&frame.text, quote);
    screen::same_words(entered, quote) || title && !opening
}

fn tick(shared: &Shared, brain: &mut dyn Brain, run: &mut Run, frame: &Frame, t: &Tick) -> Result<()> {
    let Some((text, proof)) = shared.engine().state.active()?.open_steps().iter().find(|s| s.0 == t.step).map(|s| (s.1.text.clone(), s.1.proof.clone())) else {
        return Ok(());
    };
    // Answers from the owner and answers shown are not on the page being read.
    let told: Vec<String> = shared.engine().state.active()?.evidence.iter().filter(|e| e.starts_with("Asked “") || e.starts_with("Answered on screen") || e.starts_with("Checked on the canvas") || e.starts_with("Checked in Blender") || e.starts_with("Checked in Excel") || e.starts_with("Checked in the form") || e.starts_with("Checked: a new screenshot")).cloned().collect();
    let read: Vec<&str> = run.read.iter().map(String::as_str).collect();
    let read = read.join("\n");
    let proved = frame.shows(&t.seen) || told.iter().any(|e| screen::same_words(e, &t.seen)) || screen::same_words(&read, &t.seen) || screen::mostly_there(&read, &t.seen)
        || frame.window.process.eq_ignore_ascii_case("excel") && sheet::read(frame.window.handle).is_some_and(|s| s.agrees(&t.seen));
    if !proved {
        let quote: String = t.seen.chars().take(60).collect();
        run.note(format!("Step {} was not ticked. “{quote}” is not on the screen. Copy 2 to 8 words in a row from Readable text or a control", t.step));
        shared.trace(&format!("Refused to tick step {}: {:?} is not on screen", t.step, t.seen));
        return Ok(());
    }
    // “Equatorial diameter” in the find box is not the diameter, and “Book1 - Excel” is not a
    // table. Then a second look at the whole screen decides.
    if weak(&t.seen, &text, &run.entered, frame) {
        let notes = told.join("\n");
        let verdict = brain::verify(brain, &format!("Only this one step: {text}\nIt is done when: {proof}\n{notes}"), &t.seen, frame)?;
        if !verdict.met {
            run.note(format!("Step {} was not ticked: {}", t.step, verdict.reason));
            shared.trace(&format!("Refused to tick step {}: {}", t.step, verdict.reason));
            return Ok(());
        }
    }
    shared.engine().change(|s| {
        if let Some(step) = s.goal()?.steps.get_mut(t.step - 1) {
            step.done = Some(t.seen.chars().take(200).collect());
        }
        Ok(())
    })?;
    run.stalled = 0;
    run.replanned = false;
    run.unmet = None;
    shared.trace(&format!("Proof of step {}: {}", t.step, t.seen));
    shared.log(format!("✓ Step {}: {text}", t.step));
    Ok(())
}

/// Stops the goal from closing while more than `spare` steps are open.
fn still_open(shared: &Shared, run: &mut Run, spare: usize) -> Result<bool> {
    let open: Vec<String> = shared.engine().state.active()?.open_steps().iter().map(|(n, s)| format!("{n}. {}", s.text)).collect();
    if open.len() <= spare {
        return Ok(false);
    }
    run.unmet = Some(open.join("; "));
    run.note(format!("Not finished. Open steps: {}. Tick those the screen already proves, and do the others", open.join("; ")));
    shared.trace(&format!("Tried to finish with open steps: {}", open.join("; ")));
    run.strikes += 1;
    if run.strikes >= STRIKES {
        run.strikes = 0;
        ask(shared, format!("I think I am finished, but I cannot prove this: {}. Is it done, or what is missing?", open.join("; ")));
    }
    Ok(true)
}

/// Keeps what worked for the next similar goal. Losing it is no reason to fail the goal.
fn learn(shared: &Shared, run: &Run) {
    let title = shared.engine().state.current().map(|g| g.title.clone()).unwrap_or_default();
    if let Err(e) = Learned::remember(&shared.dir, &title, &run.worked) {
        shared.trace(&format!("Could not keep what worked: {e:#}"));
    }
}

fn record(shared: &Shared, note: &str) -> Result<()> {
    shared.engine().change(|s| {
        let evidence = &mut s.goal()?.evidence;
        if evidence.last().is_none_or(|l| l != note) {
            evidence.push(note.chars().take(600).collect());
        }
        if evidence.len() > 40 {
            evidence.remove(0);
        }
        Ok(())
    })
}

/// A claim of completion gets a second look at a fresh screen before the goal closes.
fn finish(shared: &Shared, eyes: &Eyes, brain: &mut dyn Brain, run: &mut Run, goal: &str, claim: &str) -> Result<()> {
    let revision = shared.control.revision();
    phase(shared, Phase::Looking, Some("Checking the result"));
    let pictures = shared.config().pictures;
    let frame = eyes.look(pictures)?;
    phase(shared, Phase::Thinking, None);
    let verdict = brain::verify(brain, goal, claim, &frame)?;
    if shared.control.revision() != revision {
        run.note("The owner changed the goal during the final check".into());
        return Ok(());
    }
    if !verdict.met {
        run.strikes += 1;
        run.unmet = Some(verdict.reason.clone());
        run.note(format!("Not finished yet: {}. Do what is missing before you say done again", verdict.reason));
        shared.log(format!("Not finished yet: {}", verdict.reason));
        if run.strikes >= STRIKES {
            run.strikes = 0;
            ask(shared, format!("I can't confirm this is finished: {}. Is it done, or what is missing?", verdict.reason));
        }
        return Ok(());
    }
    learn(shared, run);
    let title = shared.engine().state.current().map(|g| g.title.clone()).unwrap_or_default();
    let steps = std::mem::take(&mut run.worked);
    if let Err(e) = config::save_recipe(&shared.dir, config::Recipe { name: config::LAST.into(), goal: title.clone(), steps: steps.clone() }) {
        shared.trace(&format!("Could not keep the last goal: {e:#}"));
    }
    shared.view().last = Some((title, steps));
    let result = format!("Checked on screen: {}", verdict.reason);
    shared.engine().change(|s| s.finish(&result))?;
    shared.sync();
    shared.view().ended = Some("Finished");
    shared.chime(true);
    shared.log(format!("★ Done. {}", verdict.reason));
    shared.news(format!("The goal is finished and checked: {}", verdict.reason));
    phase(shared, Phase::Idle, Some(&format!("Done. {}", verdict.reason)));
    Ok(())
}

/// Where an action lands and what is there.
struct Aim {
    point: Option<POINT>,
    names: Vec<String>,
    secret: bool,
}

fn point(frame: &Frame, id: Option<usize>, x: Option<f64>, y: Option<f64>, per_mille: bool) -> Result<Option<POINT>> {
    if let Some(id) = id {
        let c = id.checked_sub(1).and_then(|i| frame.controls.get(i)).with_context(|| format!("There is no control {id}"))?;
        // On a page or canvas the exact spot matters, not its middle.
        if let (true, Some(x), Some(y)) = (matches!(c.kind, "canvas" | "document"), x, y) {
            return frame.to_screen(x, y, per_mille).map(Some);
        }
        return Ok(Some(c.center()));
    }
    match (x, y) {
        (Some(x), Some(y)) => frame.to_screen(x, y, per_mille).map(Some),
        _ => Ok(None),
    }
}

fn aim(eyes: &Eyes, frame: &Frame, action: &Action, per_mille: bool) -> Result<Aim> {
    let look = |p: Option<POINT>, label: &str, id: Option<usize>| {
        let (mut names, secret) = p.map(|p| eyes.at(p)).unwrap_or_default();
        names.extend(id.and_then(|i| frame.controls.get(i.wrapping_sub(1))).map(|c| c.name.clone()));
        names.push(label.to_string());
        names.retain(|n| !n.trim().is_empty());
        Aim { point: p, names, secret }
    };
    Ok(match action {
        Action::Click { id, x, y, label, .. } => {
            let p = point(frame, *id, *x, *y, per_mille)?.context("The click has no target")?;
            let mut a = look(Some(p), label, *id);
            // Clicking into a password field is harmless. Typing there is refused below.
            a.secret = false;
            a
        }
        Action::Drag { x, y, label, .. } => look(point(frame, None, Some(*x), Some(*y), per_mille)?, label, None),
        Action::Draw { id, .. } => look(point(frame, Some(*id), None, None, per_mille)?, "", None),
        Action::Scroll { id, x, y, .. } => Aim { point: point(frame, *id, *x, *y, per_mille)?, names: vec![], secret: false },
        Action::Type { .. } | Action::Key { .. } => {
            let (names, secret) = eyes.focused();
            Aim { point: None, names, secret: secret && matches!(action, Action::Type { .. }) }
        }
        _ => Aim { point: None, names: vec![], secret: false },
    })
}

fn act(shared: &Shared, eyes: &Eyes, frame: &Frame, action: &Action, mut generation: u64, per_mille: bool) -> Result<String> {
    let c = &shared.control;
    let opens = matches!(action, Action::OpenApp { .. } | Action::OpenUrl { .. });
    let app = match action {
        Action::OpenApp { name } => Some(apps::find(name)?),
        _ => None,
    };
    screen::refocus(&frame.window);
    let current = || opens || screen::still_current(&frame.window);
    ensure!(current(), "The front window changed, so I need to look again");
    let landing = match action {
        Action::Click { id, x, y, .. } | Action::Scroll { id, x, y, .. } => point(frame, *id, *x, *y, per_mille)?,
        Action::Drag { x, y, .. } => point(frame, None, Some(*x), Some(*y), per_mille)?,
        _ => None,
    };
    let clear = screen::Aside::from(landing);
    let target = aim(eyes, frame, action, per_mille)?;
    if let (Action::Click { .. } | Action::Drag { .. }, Some(p)) = (action, target.point) {
        ensure!(!screen::covered_by_other(&frame.window, p), "Another program, such as the taskbar, lies over that place. Scroll until it is free, then click");
    }
    // The panel must be back before it can show an approval.
    drop(clear);
    let (mouse, keyboard) = {
        let c = shared.config();
        (c.mouse, c.keyboard)
    };
    let office = matches!(action, Action::Fill { .. } | Action::Chart { .. });
    ensure!(!office || frame.window.process.eq_ignore_ascii_case("excel"), "Excel is not in front");
    ensure!(!office || mouse && keyboard, "This needs both the mouse and the keyboard, and the owner switched one off in settings");
    let pointer = matches!(action, Action::Click { .. } | Action::Drag { .. } | Action::Draw { .. } | Action::Scroll { .. });
    ensure!(mouse && keyboard || !matches!(action, Action::Form { .. }), "A form needs both the mouse and the keyboard, and the owner switched one off in settings");
    ensure!(mouse || !pointer, "The owner switched the mouse off in settings. Use the keyboard");
    ensure!(keyboard || !matches!(action, Action::Type { .. } | Action::Key { .. }), "The owner switched the keyboard off in settings. Use the mouse");
    let destination = match action {
        Action::OpenUrl { url } => url.clone(),
        _ => app.as_ref().map(|a| a.0.clone()).unwrap_or_default(),
    };
    if let Some(b) = shared.config().blocks(&destination) {
        bail!("“{b}” is on the owner's blocked list");
    }
    let intent = match action {
        Action::Click { .. } | Action::Drag { .. } | Action::Draw { .. } => Intent::Click,
        Action::Type { text } | Action::Fill { text, .. } => Intent::Type(text),
        Action::Form { .. } => Intent::Type(""),
        Action::Key { keys } => Intent::Key(keys),
        Action::OpenApp { .. } => Intent::Open(app.as_ref().map_or("", |a| a.0.as_str())),
        _ => Intent::Other,
    };
    ensure!(!gate::loses_recovery(&target.names), "That deletes files Office saved for the owner after a crash. Choose “Yes, I want to view these files later”");
    let mut why = gate::risk(&intent, &Target { process: &frame.window.process, title: &frame.window.title, names: &target.names });
    let filled = frame.controls.iter().filter(|c| c.kind == "field" && !c.value.is_empty() && !gate::is_search(&c.name)).count();
    let gives_in = |name: &str| gate::hands_in(&frame.window.process, name, filled);
    let button = |c: &screen::Control| c.kind == "button" && gives_in(&c.name);
    let submits = match action {
        Action::Click { id: Some(id), .. } => frame.controls.get(id.wrapping_sub(1)).is_some_and(button),
        // Enter in a field hands the form in just like its button.
        Action::Key { keys } => matches!(keys.trim().to_lowercase().as_str(), "enter" | "return") && !target.names.iter().any(|n| gate::is_search(n)) && frame.controls.iter().any(button),
        _ => false,
    };
    if submits && why.is_none() {
        why = Some("This may hand in the form".into());
    }
    let what = summary(action, &target, app.as_ref().map(|a| a.0.as_str()));

    let approval = Approval { revision: c.revision(), window: frame.window.handle, action: format!("{action:?}{:?}", target.names) };
    let mut facts = Facts { held: !c.valid(generation), current: current(), secret: target.secret, risky: why.is_some(), approved: false };
    if gate::decide(facts) == gate::Verdict::Ask {
        generation = approve(shared, frame, &what, why.unwrap_or_default(), approval.clone())?;
        // The world may have moved while the user was deciding.
        screen::refocus(&frame.window);
        let clear = screen::Aside::from(landing);
        let again = aim(eyes, frame, action, per_mille)?;
        drop(clear);
        let same = Approval { revision: c.revision(), window: frame.window.handle, action: format!("{action:?}{:?}", again.names) };
        facts = Facts { held: !c.valid(generation), current: current(), secret: again.secret, risky: true, approved: same == approval };
    }
    match gate::decide(facts) {
        gate::Verdict::Allow => {}
        _ if facts.secret => bail!("That is a password field. The owner has to type it"),
        _ if facts.risky && !facts.approved => bail!("The target changed after approval, so nothing was done"),
        _ => bail!("The screen changed before I could act"),
    }

    let _clear = screen::Aside::from(landing);
    let t = Ticket { control: c, generation };
    phase(shared, Phase::Acting, Some(&what));
    match action {
        Action::Click { button, count, .. } => {
            input::glide(t, target.point.context("No target")?)?;
            ensure!(current(), "The window changed under the pointer");
            input::click(t, button.eq_ignore_ascii_case("right"), *count)?;
        }
        Action::Draw { id, parts } => {
            let canvas = frame.controls.get(id.wrapping_sub(1)).context("No canvas")?;
            let _clear = make_room(shared, canvas.rect);
            ensure!(current(), "The window changed before drawing");
            draw(t, eyes, frame, canvas, parts)?;
        }
        Action::Drag { x, y, to_x, to_y, .. } => {
            let (a, b) = (frame.to_screen(*x, *y, per_mille)?, frame.to_screen(*to_x, *to_y, per_mille)?);
            let _clear = make_room(shared, RECT { left: a.x.min(b.x), top: a.y.min(b.y), right: a.x.max(b.x), bottom: a.y.max(b.y) });
            let copied = screen::clipboard_count();
            input::drag(t, a, b)?;
            if frame.window.process.to_lowercase().starts_with("snip") || frame.window.process.eq_ignore_ascii_case("ScreenClippingHost") {
                let until = Instant::now() + Duration::from_secs(3);
                while !screen::picture_on_clipboard() || screen::clipboard_count() == copied {
                    ensure!(Instant::now() < until, "No picture reached the clipboard. Take the screenshot again");
                    sleep(Duration::from_millis(100));
                }
            }
        }
        Action::Scroll { amount, sideways, .. } => {
            let r = &frame.window.rect;
            input::glide(t, target.point.unwrap_or(POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 }))?;
            input::scroll(t, *amount, *sideways)?;
        }
        Action::Form { fields } => {
            let _clear = make_room(shared, fields.iter().filter_map(|e| frame.controls.get(e.id.wrapping_sub(1))).map(|c| c.rect).reduce(|a, b| RECT {
                left: a.left.min(b.left), top: a.top.min(b.top), right: a.right.max(b.right), bottom: a.bottom.max(b.bottom),
            }).context("No fields")?);
            let names = fill_form(t, eyes, frame, fields)?;
            shared.view().proof = Some(format!("Checked in the form, filled and read back: {names}"));
        }
        Action::Fill { range, text, freeze } => {
            excel::fill(t, frame.window.handle, range, text, *freeze)?;
            shared.view().proof = Some(format!("Checked in Excel, the cells {range} are filled"));
        }
        Action::Chart { range, kind, at } => {
            let r = frame.window.rect;
            // The ribbon and its lists.
            let _clear = make_room(shared, RECT { bottom: r.top + (r.bottom - r.top) / 2, ..r });
            excel::chart(t, eyes, frame.window.handle, range, kind, at)?;
            shared.view().proof = Some(format!("Checked in Excel, a {kind} chart of {range} was made and placed at {at}"));
        }
        Action::Type { text } => {
            ensure!(text.chars().count() <= 6000, "Too much text for one step");
            if frame.window.process.to_lowercase().starts_with("blender") && text.trim_start().starts_with("bpy.") {
                let has = blender(shared, t, &frame.window, text)?;
                shared.view().proof = Some(format!("Checked in Blender, the scene in front now has: {has}"));
                return Ok(what);
            }
            let window = frame.window.handle;
            // Excel would put every part of a table in the same cell, so a table goes in whole.
            if frame.window.process.eq_ignore_ascii_case("excel") && text.contains(['\t', '\n']) {
                let owner = input::keep_clipboard();
                let result = excel::paste_table(t, window, text);
                if let Some(owner) = owner {
                    input::give_back(&owner)?;
                }
                return result.map(|_| what);
            }
            input::write(t, text, || screen::target().handle == window)?;
        }
        Action::Key { keys } => {
            // Fast repeated zooming out froze Excel, and the owner lost the sheet.
            let zoom = matches!(keys.to_lowercase().replace(' ', "").as_str(), "ctrl+alt+-" | "ctrl+alt+minus");
            ensure!(!zoom || !frame.window.process.eq_ignore_ascii_case("excel"), "Do not zoom out. Readable text already has the whole sheet and every chart");
            input::press(t, keys)?
        }
        Action::OpenApp { .. } => {
            t.check()?;
            let known: Vec<isize> = screen::windows_open().iter().map(|w| w.handle).collect();
            let (name, id) = app.context("No app")?;
            // Starting a browser again can show its list of profiles. The one in use is better.
            match screen::windows_open().iter().find(|w| is_browser_window(&name, w)) {
                Some(w) => {
                    input::press(t, "alt")?;
                    screen::to_front(w);
                    sleep(Duration::from_millis(500));
                }
                None => {
                    apps::launch(&id)?;
                    settle_open(t, frame, &known, &name)?;
                }
            }
        }
        Action::OpenUrl { url } => {
            t.check()?;
            let known: Vec<isize> = screen::windows_open().iter().map(|w| w.handle).collect();
            apps::web(url)?;
            settle_open(t, frame, &known, "")?;
        }
        _ => {}
    }
    Ok(what)
}

/// An open browser window with a page in it. The list of profiles has only the browser's name.
fn is_browser_window(app: &str, w: &screen::Window) -> bool {
    let app = app.to_lowercase();
    [("chrome", "chrome"), ("edge", "msedge"), ("firefox", "firefox"), ("brave", "brave")]
        .iter()
        .any(|(name, process)| app.contains(name) && w.process.eq_ignore_ascii_case(process) && [" - ", " — "].iter().any(|d| w.title.contains(d)))
}

/// Bhai's bar steps out of an area for as long as this lives.
struct Room<'a>(&'a Shared, #[allow(dead_code)] Option<screen::Aside>);
impl Drop for Room<'_> {
    fn drop(&mut self) {
        self.0.view().avoid = None;
    }
}

fn make_room(shared: &Shared, area: RECT) -> Room<'_> {
    shared.view().avoid = Some([area.left, area.top, area.right, area.bottom]);
    let until = Instant::now() + Duration::from_millis(900);
    while screen::covered(area) && Instant::now() < until {
        sleep(Duration::from_millis(30));
    }
    Room(shared, screen::hide_over(area))
}

/// A point inside a closed outline, for filling it. The balance point of its area.
fn inside(line: &[POINT]) -> POINT {
    let (mut area, mut x, mut y) = (0f64, 0f64, 0f64);
    for (i, p) in line.iter().enumerate() {
        let q = line[(i + 1) % line.len()];
        let cross = p.x as f64 * q.y as f64 - q.x as f64 * p.y as f64;
        area += cross;
        x += (p.x + q.x) as f64 * cross;
        y += (p.y + q.y) as f64 * cross;
    }
    if area.abs() < 1. {
        return line[0];
    }
    POINT { x: (x / (3. * area)).round() as i32, y: (y / (3. * area)).round() as i32 }
}

/// Added to every line, so Blender itself says what is in the scene. An error stops the line
/// before it gets here, and then no answer comes.
const ANSWER: &str = r#"bpy.context.window_manager.clipboard = "Blender has:" + "".join(["|" + o.name + "|" + (" ".join([str(round(c, 2)) for c in o.active_material.diffuse_color[:3]]) if o.active_material else "") for o in bpy.data.objects])"#;

/// Runs lines in Blender's own console, in view, and gives back what the scene has after them.
fn blender(shared: &Shared, t: Ticket, window: &screen::Window, text: &str) -> Result<String> {
    let owner = input::keep_clipboard();
    ensure!(owner.is_some(), "The clipboard holds something that could not be put back. Ask the owner to copy any text, then try again");
    let r = window.rect;
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    // The strip under the 3D view. Keys go to whatever is under the pointer.
    let strip = POINT { x: r.left + w / 4, y: r.bottom - h * 6 / 100 };
    let _clear = make_room(shared, RECT { left: strip.x - 4, top: strip.y - 4, right: strip.x + 4, bottom: strip.y + 4 });
    let run = |line: &str, wait: u64| -> Result<Option<String>> {
        ensure!(screen::target().handle == window.handle, "Blender is not in front any more");
        input::paste(t, line)?;
        let before = screen::clipboard_count();
        input::press(t, "enter")?;
        let until = Instant::now() + Duration::from_millis(wait);
        while Instant::now() < until {
            t.check()?;
            sleep(Duration::from_millis(60));
            if screen::clipboard_count() != before {
                if let Some(has) = input::copied_text().and_then(|c| c.strip_prefix("Blender has:").map(String::from)) {
                    return Ok(Some(has));
                }
            }
        }
        Ok(None)
    };
    let result = (|| {
        input::glide(t, strip)?;
        input::click(t, false, 1)?;
        sleep(Duration::from_millis(150));
        // Something half typed may still be there.
        input::press(t, "shift+enter")?;
        let mut has = run(ANSWER, 700)?;
        if has.is_none() {
            // Closes the welcome picture, then turns the strip into the console.
            input::press(t, "esc")?;
            sleep(Duration::from_millis(300));
            input::click(t, false, 1)?;
            input::press(t, "shift+f4")?;
            sleep(Duration::from_millis(500));
            has = run(ANSWER, 2000)?;
        }
        ensure!(has.is_some(), "Blender's console did not open under the 3D view. The window needs its normal Layout page");
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let now = run(&format!("{}; {ANSWER}", line.trim_end_matches(';')), 6000)?;
            if now.is_none() {
                input::press(t, "shift+enter")?;
                let start: String = line.chars().take(90).collect();
                bail!("Blender gave an error for this line, look for a mistake in it: {start}");
            }
            has = now;
        }
        Ok(parts(&has.unwrap_or_default()))
    })();
    if let Some(owner) = owner {
        input::give_back(&owner)?;
    }
    result
}

/// "|Walls|1.0 0.25 0.02" becomes "Walls (orange)".
fn parts(answer: &str) -> String {
    let fields: Vec<&str> = answer.trim_start_matches('|').split('|').collect();
    let named: Vec<String> = fields.chunks(2).filter(|p| !p[0].trim().is_empty()).map(|p| {
        let rgb: Vec<f64> = p.get(1).unwrap_or(&"").split(' ').filter_map(|v| v.parse().ok()).collect();
        match rgb[..] {
            [r, g, b] => format!("{} ({})", p[0].trim(), color_name(r, g, b)),
            _ => p[0].trim().to_string(),
        }
    }).collect();
    if named.is_empty() { "nothing, it is empty".into() } else { named.join(", ") }
}

fn color_name(r: f64, g: f64, b: f64) -> &'static str {
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    if max - min < 0.08 {
        return if max > 0.7 { "white" } else if max < 0.05 { "black" } else { "grey" };
    }
    let hue = 60. * if max == r { (g - b) / (max - min) } else if max == g { 2. + (b - r) / (max - min) } else { 4. + (r - g) / (max - min) };
    match hue {
        h if h < -15. => "pink",
        h if h < 12. => "red",
        h if h < 45. => if max < 0.5 { "brown" } else { "orange" },
        h if h < 70. => "yellow",
        h if h < 170. => "green",
        h if h < 260. => "blue",
        _ => "purple",
    }
}

/// Web pages whose content is one picture, so nothing on it can be read back as text.
fn is_board(frame: &Frame) -> bool {
    let title = frame.window.title.to_lowercase();
    ["excalidraw", "tldraw", "draw.io", "miro", "figma"].iter().any(|n| title.contains(n))
}

/// Where an action should leave a mark on such a page.
enum Probe {
    /// The page can be read normally.
    Not,
    Spots(Vec<POINT>),
    Page(RECT),
}

fn probe(frame: &Frame, action: &Action, per_mille: bool) -> Probe {
    if !is_board(frame) {
        return Probe::Not;
    }
    match action {
        Action::Drag { x, y, to_x, to_y, .. } => {
            let end = |x, y| point(frame, None, Some(x), Some(y), per_mille).ok().flatten();
            let (Some(a), Some(b)) = (end(*x, *y), end(*to_x, *to_y)) else { return Probe::Not };
            Probe::Spots((2..=8).map(|i| POINT { x: a.x + (b.x - a.x) * i / 10, y: a.y + (b.y - a.y) * i / 10 }).collect())
        }
        // The text starts at the last click and runs to the right.
        Action::Type { .. } => {
            let at = input::cursor();
            Probe::Spots((1..20).flat_map(|i| [-8, 0, 8, 16].map(|dy| POINT { x: at.x + i * 6, y: at.y + dy })).collect())
        }
        Action::Key { keys } if keys.to_lowercase().replace(' ', "") == "ctrl+v" => {
            // Without the browser's own bars, the page's tools and the panel on its left.
            let r = frame.window.rect;
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            Probe::Page(RECT { left: r.left + w / 5, top: r.top + h * 24 / 100, right: r.right - w / 50, bottom: r.top + h * 92 / 100 })
        }
        _ => Probe::Not,
    }
}

/// Keeps where things were drawn, and later where they are inside the screenshot.
fn remember(run: &mut Run, frame: &Frame, action: &Action, per_mille: bool) {
    match action {
        Action::Draw { id, parts } => {
            let Some(c) = frame.controls.get(id.wrapping_sub(1)) else { return };
            let (w, h) = ((c.rect.right - c.rect.left) as f64, (c.rect.bottom - c.rect.top) as f64);
            for p in parts {
                let mut b = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
                for [x, y] in p.lines.iter().flat_map(|l| l.as_chunks::<2>().0) {
                    b = (b.0.min(*x), b.1.min(*y), b.2.max(*x), b.3.max(*y));
                }
                let x = |v: f64| c.rect.left + (v / 1000. * w) as i32;
                let y = |v: f64| c.rect.top + (v / 1000. * h) as i32;
                run.drawn.retain(|(name, _)| *name != p.name);
                run.drawn.push((p.name.clone(), RECT { left: x(b.0), top: y(b.1), right: x(b.2), bottom: y(b.3) }));
            }
        }
        Action::Drag { x, y, to_x, to_y, .. } if frame.window.process.to_lowercase().starts_with("snip") => {
            let end = |x, y| point(frame, None, Some(x), Some(y), per_mille).ok().flatten();
            let (Some(a), Some(b)) = (end(*x, *y), end(*to_x, *to_y)) else { return };
            run.snipped = Some(inside_snip(a, b, &run.drawn));
        }
        _ => {}
    }
}

/// The shape of the screenshot, height over width, and the middle of each drawn part in it.
fn inside_snip(a: POINT, b: POINT, drawn: &[(String, RECT)]) -> Snip {
    let (left, top) = (a.x.min(b.x) as f64, a.y.min(b.y) as f64);
    let (w, h) = (((a.x - b.x).abs() as f64).max(1.), ((a.y - b.y).abs() as f64).max(1.));
    let parts = drawn.iter().map(|(name, r)| (name.clone(), ((r.left + r.right) as f64 / 2. - left) / w, ((r.top + r.bottom) as f64 / 2. - top) / h));
    (h / w, parts.filter(|(_, x, y)| (0. ..=1.).contains(x) && (0. ..=1.).contains(y)).collect())
}

/// Waits for a pasted picture and says where it is, in the numbers the model points with.
fn pasted(run: &Run, frame: &Frame, before: &screen::Patch, per_mille: bool) -> Result<String> {
    let until = Instant::now() + Duration::from_secs(3);
    let mut last: Option<RECT> = None;
    let at = loop {
        sleep(Duration::from_millis(350));
        let now = screen::Patch::of(before.area).new_box(before);
        // Twice the same, so it is not still loading.
        if let (Some(a), Some(b)) = (now, last) {
            if (a.left, a.top, a.right, a.bottom) == (b.left, b.top, b.right, b.bottom) {
                break a;
            }
        }
        last = now;
        ensure!(Instant::now() < until, "nothing new appeared");
    };
    let say = |x: i32, y: i32| {
        let (x, y) = frame.position_of(POINT { x, y }, per_mille);
        format!("{x},{y}")
    };
    let mut text = format!("the pasted picture is there, from {} to {}", say(at.left, at.top), say(at.right, at.bottom));
    let (w, h) = ((at.right - at.left) as f64, (at.bottom - at.top) as f64);
    if let Some((_, parts)) = run.snipped.as_ref().filter(|(shape, _)| (h / w / shape - 1.).abs() < 0.15) {
        let spots: Vec<_> = parts.iter().map(|(n, x, y)| format!("{n} at {}", say(at.left + (x * w) as i32, at.top + (y * h) as i32))).collect();
        if !spots.is_empty() {
            text += &format!(". In it: {}. Point the arrows at these numbers", spots.join("; "));
        }
    }
    Ok(text)
}

/// Draws each part and then looks at the canvas itself, so a line that left no mark is an error.
fn draw(t: Ticket, eyes: &Eyes, frame: &Frame, canvas: &screen::Control, parts: &[brain::Part]) -> Result<()> {
    let r = canvas.rect;
    // Stay a little inside, so a line never starts on the frame.
    let (w, h) = ((r.right - r.left - 9).max(1) as f64, (r.bottom - r.top - 9).max(1) as f64);
    let at = |p: &[f64; 2]| POINT { x: r.left + 4 + (p[0] / 1000. * w) as i32, y: r.top + 4 + (p[1] / 1000. * h) as i32 };
    let paint = frame.window.process.eq_ignore_ascii_case("mspaint");
    let press = |names: &[&str]| -> Result<()> {
        let now = eyes.look(false)?;
        ensure!(now.window.handle == frame.window.handle, "The window changed while drawing");
        let c = names.iter().find_map(|n| now.controls.iter().find(|c| c.name.eq_ignore_ascii_case(n))).with_context(|| {
            let colors: Vec<_> = now.controls.iter().filter(|c| c.kind == "item" && c.rect.left > 1000).map(|c| c.name.as_str()).collect();
            format!("Paint has no “{}”. Colors: {}", names[0], colors.join(", "))
        })?;
        // The lower half of a split button opens its list instead of choosing the tool.
        input::glide(t, POINT { x: c.center().x, y: c.rect.top + (c.rect.bottom - c.rect.top) / 3 })?;
        input::click(t, false, 1)?;
        sleep(Duration::from_millis(120));
        Ok(())
    };
    if frame.window.title.to_lowercase().contains("excalidraw") {
        // p is its pencil. The page has to have the keys first.
        input::press(t, "escape")?;
        input::press(t, "p")?;
        sleep(Duration::from_millis(150));
    }
    for part in parts {
        let name = if part.name.is_empty() { "a part" } else { &part.name };
        let mut lines: Vec<Vec<POINT>> = part.lines.iter().map(|l| l.as_chunks::<2>().0.iter().map(at).collect()).collect();
        if part.fill {
            for l in &mut lines {
                if l.first() != l.last() {
                    l.push(l[0]);
                }
            }
        }
        if paint {
            press(&["Brushes", "Pencil"])?;
            if !part.color.is_empty() {
                press(&[&part.color])?;
            }
        }
        let middles: Vec<POINT> = lines.iter().flat_map(|l| l.windows(2)).map(|s| POINT { x: (s[0].x + s[1].x) / 2, y: (s[0].y + s[1].y) / 2 }).collect();
        let before = screen::spots(&middles);
        input::draw(t, &lines)?;
        sleep(Duration::from_millis(150));
        let marked = screen::spots(&middles).iter().zip(&before).filter(|(a, b)| a != b).count();
        ensure!(marked * 2 >= middles.len(), "The canvas does not show {name}. Only {marked} of {} lines left a mark. Check the tool, then draw it again", middles.len());
        if part.fill && paint {
            press(&["Fill"])?;
            for l in lines.iter().filter(|l| l.len() > 3) {
                let p = inside(l);
                let before = screen::spots(&[p]);
                input::glide(t, p)?;
                input::click(t, false, 1)?;
                sleep(Duration::from_millis(250));
                ensure!(screen::spots(&[p]) != before, "{name} is drawn, but the fill did not show");
            }
        }
    }
    Ok(())
}

/// Waits for what was opened. Windows sometimes leaves it behind the window in front, and then
/// it is brought forward: a new window, or else one that carries the app's name.
fn settle_open(t: Ticket, before: &Frame, known: &[isize], name: &str) -> Result<()> {
    let began = Instant::now();
    let behind = || screen::target().handle == before.window.handle;
    while behind() && began.elapsed() < Duration::from_secs(6) {
        t.check()?;
        sleep(Duration::from_millis(120));
        if began.elapsed() > Duration::from_millis(2500) {
            let open = screen::windows_open();
            let fresh = open.iter().find(|w| !known.contains(&w.handle));
            let named = || open.iter().find(|w| w.handle != before.window.handle && !name.is_empty() && w.title.to_lowercase().contains(&name.to_lowercase()));
            if let Some(w) = fresh.or_else(named) {
                input::press(t, "alt")?;
                screen::to_front(w);
                sleep(Duration::from_millis(400));
                if screen::target().handle == w.handle {
                    // The key may have lit up the menu of the window that was in front.
                    break;
                }
            }
        }
    }
    sleep(Duration::from_millis(700));
    Ok(())
}

fn approve(shared: &Shared, frame: &Frame, what: &str, why: String, approval: Approval) -> Result<u64> {
    let c = &shared.control;
    shared.news(format!("Bhai needs the user to press Allow or Deny on the panel: {what}. {why}"));
    shared.log(format!("? May I: {what}"));
    shared.chime(false);
    let since = Instant::now();
    {
        let mut v = shared.view();
        v.phase = Phase::Waiting;
        v.request = Some(Request { what: if approval.window == 0 { what.to_string() } else { format!("{what} in {}", if frame.window.title.is_empty() { &frame.window.process } else { &frame.window.title }) }, why, approval: approval.clone(), answer: None });
    }
    let answer = loop {
        // A new instruction, a stop or a takeover withdraws the request.
        if c.held() || c.revision() != approval.revision {
            break None;
        }
        if let Some(a) = shared.view().request.as_ref().and_then(|r| r.answer) {
            break Some(a);
        }
        sleep(Duration::from_millis(40));
    };
    shared.view().request = None;
    let result = match answer {
        Some(true) => "allowed",
        Some(false) => "denied",
        None => "withdrawn",
    };
    shared.trace(&format!("Permission {result} after {:.0} s", since.elapsed().as_secs_f32()));
    match answer {
        None => bail!("The request was withdrawn"),
        Some(false) => {
            record(shared, &format!("The owner said no to: {what}. Do not try it again"))?;
            bail!("The owner said no to: {what}")
        }
        Some(true) => {
            c.grace();
            sleep(Duration::from_millis(150));
            ensure!(!c.held() && c.revision() == approval.revision, "The request was withdrawn");
            Ok(c.generation())
        }
    }
}

fn summary(action: &Action, target: &Aim, app: Option<&str>) -> String {
    let name = target.names.first().map(|n| format!("“{n}”")).unwrap_or_else(|| "that spot".into());
    let short = |s: &str| {
        let flat = s.replace(['\n', '\r'], " ⏎ ");
        if flat.chars().count() > 80 { flat.chars().take(80).collect::<String>() + "…" } else { flat }
    };
    match action {
        Action::Click { button, count, .. } => {
            let verb = if button.eq_ignore_ascii_case("right") { "Right-click" } else if *count == 2 { "Double-click" } else { "Click" };
            format!("{verb} {name}")
        }
        Action::Drag { .. } => format!("Drag {name}"),
        Action::Draw { id, parts } => {
            let parts: Vec<_> = parts.iter().map(|p| { let [l, t, r, b] = p.area(); format!("{} from {l:.0},{t:.0} to {r:.0},{b:.0}", if p.name.is_empty() { "lines" } else { &p.name }) }).collect();
            format!("Draw on control {id}: {}", parts.join("; "))
        }
        Action::Scroll { amount, .. } => format!("Scroll {}", if *amount < 0 { "up" } else { "down" }),
        Action::Type { text } => format!("Type “{}”", short(text)),
        Action::Key { keys } => format!("Press {keys}"),
        Action::Form { fields } => format!("Fill {} fields of the form", fields.len()),
        Action::Fill { range, text, .. } => format!("Fill {range} with “{}”", short(text)),
        Action::Chart { range, kind, at } => format!("Make a {kind} chart of {range} at {at}"),
        Action::OpenApp { name } => format!("Open {}", app.unwrap_or(name)),
        Action::OpenUrl { url } => format!("Open {}", short(url)),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::{config::Provider, control};
    use std::{fs, process::Command};

    const FORM: &str = r#"
Add-Type -AssemblyName System.Windows.Forms
$f = New-Object Windows.Forms.Form -Property @{ Text='Bhai Test'; WindowState='Maximized'; TopMost=$true }
$l = New-Object Windows.Forms.Label -Property @{ Text='Customer name'; Left=300; Top=170; Width=300 }
$t = New-Object Windows.Forms.TextBox -Property @{ Left=300; Top=200; Width=300; AccessibleName='Customer name' }
$c = New-Object Windows.Forms.CheckBox -Property @{ Text='Monthly invoice'; Left=300; Top=250; Width=300 }
$b = New-Object Windows.Forms.Button -Property @{ Text='Send'; Left=300; Top=300; Width=120; Height=40 }
$s = New-Object Windows.Forms.Label -Property @{ Text='Status: waiting'; Left=300; Top=360; Width=600 }
$b.Add_Click({ $s.Text = "Status: sent to $($t.Text)"; Add-Content -Path $env:BHAI_TEST_LOG -Value "sent $($t.Text) $($c.Checked)" -Encoding utf8 })
$f.Controls.AddRange(@($l,$t,$c,$b,$s))
[void]$f.ShowDialog()
"#;

    struct Form(std::process::Child);
    impl Drop for Form {
        fn drop(&mut self) {
            let _ = self.0.kill();
        }
    }

    #[test]
    fn repeated_clicks_speed_up_and_new_work_slows_down() {
        let mut r = Run::default();
        let click = brain_action(r#"{"type":"click","id":1}"#);
        let scroll = brain_action(r#"{"type":"scroll","amount":2}"#);
        assert!(!r.repeating(&click) && !r.repeating(&click) && r.repeating(&click));
        assert!(!r.repeating(&scroll));
    }

    #[test]
    fn parts_are_found_again_inside_the_screenshot() {
        let drawn = vec![
            ("roof".to_string(), RECT { left: 400, top: 200, right: 600, bottom: 300 }),
            ("outside".to_string(), RECT { left: 0, top: 0, right: 20, bottom: 20 }),
        ];
        // Dragged from the lower right corner to the upper left one.
        let (shape, parts) = inside_snip(POINT { x: 900, y: 600 }, POINT { x: 100, y: 200 }, &drawn);
        assert_eq!((shape, parts), (0.5, vec![("roof".to_string(), 0.5, 0.125)]));
    }

    #[test]
    fn typing_new_lines_in_one_place_is_not_a_circle() {
        let mut run = Run::default();
        let line = |t: &str| Action::Type { text: t.into() };
        assert!(run.moves_on(&line("bpy.a")) && run.moves_on(&line("bpy.b")));
        assert!(!run.moves_on(&line("bpy.b")), "the same line again is no progress");
        assert!(!run.moves_on(&Action::Key { keys: "enter".into() }));
    }

    #[test]
    fn blender_colors_get_their_names() {
        let all = "|Ground|0.05 0.45 0.1|Walls|1.0 0.25 0.02|Roof|0.85 0.02 0.03|Chimney|0.25 0.25 0.25|Door|0.3 0.12 0.05|Window 1|0.0 0.4 0.9|Sun|1.0 0.85 0.0|Light|";
        assert_eq!(parts(all), "Ground (green), Walls (orange), Roof (red), Chimney (grey), Door (brown), Window 1 (blue), Sun (yellow), Light");
        assert_eq!(parts(""), "nothing, it is empty");
    }

    #[test]
    fn typed_words_and_window_names_are_weak_proof() {
        let mut f = Frame::synthetic(RECT { left: 0, top: 0, right: 100, bottom: 100 }, 100, 100, vec![]);
        f.window.title = "Book1 - Excel".into();
        f.text = "A2 = Jupiter\nB2 = 142984".into();
        let entered = "Equatorial diameter\n";
        assert!(weak("Equatorial diameter", "Find the diameter", entered, &f));
        assert!(weak("Book1 - Excel", "Open Excel and build a table", entered, &f));
        assert!(!weak("Book1 - Excel", "Open Excel", entered, &f));
        assert!(!weak("B2 = 142984", "Build a table", entered, &f));
    }

    #[test]
    fn a_fill_lands_inside_its_shape() {
        let p = |x, y| POINT { x, y };
        assert_eq!(inside(&[p(0, 0), p(100, 0), p(100, 60), p(0, 60), p(0, 0)]), p(50, 30));
        let roof = inside(&[p(0, 90), p(60, 0), p(120, 90), p(0, 90)]);
        assert_eq!(roof, p(60, 60));
    }

    /// The actions the manual gives for 100 people, read the way a model's reply is read.
    fn people() -> Vec<Action> {
        let page = include_str!("manual.md").split("## excel").nth(1).unwrap().split("\n## ").next().unwrap();
        page.lines().filter(|l| l.starts_with("  {")).map(|l| serde_json::from_str(l.trim()).unwrap()).collect()
    }

    #[test]
    fn the_people_recipe_is_valid_and_needs_no_permission() {
        let all = people();
        assert_eq!(all.iter().filter(|a| matches!(a, Action::Fill { .. })).count(), 9);
        assert_eq!(all.iter().filter(|a| matches!(a, Action::Chart { .. })).count(), 6);
        for a in &all {
            let ok = match a {
                Action::Fill { range, text, .. } => excel::is_range(range) && !text.contains('\n'),
                Action::Chart { range, kind, at } => excel::is_range(range) && excel::is_range(at) && excel::chart_kind(kind).is_some(),
                _ => true,
            };
            assert!(ok, "{a:?}");
            if let Action::Fill { text, .. } | Action::Type { text } = a {
                assert_eq!(gate::risk(&Intent::Type(text), &Target { process: "EXCEL", title: "Book1 - Excel", names: &[] }), None);
            }
        }
    }

    /// Fills and charts in a blank Excel window: BHAI_READ=<window handle>
    /// cargo test live_excel -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_excel_makes_a_chart() {
        use windows::Win32::UI::{HiDpi::*, WindowsAndMessaging::SetForegroundWindow};
        let handle: isize = std::env::var("BHAI_READ").unwrap().parse().unwrap();
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let _ = SetForegroundWindow(windows::Win32::Foundation::HWND(handle as *mut _));
        }
        sleep(Duration::from_millis(700));
        let control: &'static control::Control = Box::leak(Box::default());
        control::watch(control).ok();
        control.set_running(true);
        let eyes = Eyes::open().unwrap();
        let f = eyes.look(false).unwrap();
        assert!(f.window.handle == handle && !f.text.contains(" = "), "a blank Excel must be in front, not {}", f.window.title);
        let t = Ticket { control, generation: control.generation() };
        input::set_fast(true);
        let many = std::env::var("BHAI_CHARTS").ok().and_then(|n| n.parse().ok()).unwrap_or(6);
        let began = Instant::now();
        excel::fill(t, handle, "A2:A101", "=RANDBETWEEN(20,60)", true).unwrap();
        println!("fill {:.1?}", began.elapsed());
        excel::fill(t, handle, "L1:L4", "=ROW()*5", true).unwrap();
        for (kind, at) in [("pie", "N1"), ("column", "W1"), ("bar", "N17"), ("doughnut", "W17"), ("line", "N33"), ("scatter", "W33")].into_iter().take(many) {
            let began = Instant::now();
            let r = excel::chart(t, &eyes, handle, "K1:L4", kind, at);
            println!("{kind} {:?} {:.1?}", r.map_err(|e| format!("{e:#}")), began.elapsed());
        }
        println!("{}", eyes.look(false).unwrap().text);
    }

    /// Looking must stay quick on a sheet with thousands of cells in view. Uses a blank Excel.
    /// cargo test live_zoom -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_zoom_stays_quick() {
        use windows::Win32::{Foundation::HWND, UI::{HiDpi::*, WindowsAndMessaging::{IsHungAppWindow, SetForegroundWindow}}};
        let handle: isize = std::env::var("BHAI_READ").unwrap().parse().unwrap();
        let hung = || unsafe { IsHungAppWindow(HWND(handle as *mut _)).as_bool() };
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let _ = SetForegroundWindow(HWND(handle as *mut _));
        }
        sleep(Duration::from_millis(700));
        let control: &'static control::Control = Box::leak(Box::default());
        control::watch(control).ok();
        control.set_running(true);
        let eyes = Eyes::open().unwrap();
        let t = Ticket { control, generation: control.generation() };
        for step in 0..8 {
            assert_eq!(screen::target().handle, handle, "my Excel is not in front");
            for look in 0..2 {
                let began = Instant::now();
                let words = sheet::read(handle).map_or(0, |s| s.describe().len());
                let asked = began.elapsed();
                let f = eyes.look(false).unwrap();
                println!("zoom {step}.{look}: sheet {asked:.1?} {words} letters, all {:.1?}, {} controls, hung {}", began.elapsed(), f.controls.len(), hung());
            }
            input::press(t, "ctrl+alt+-").unwrap();
            sleep(Duration::from_millis(1500));
            println!("after zooming hung {}", hung());
        }
    }

    /// Every line the manual teaches for Blender must run without asking, in a new file.
    #[test]
    fn the_blender_house_needs_no_permission() {
        let page = include_str!("manual.md").split("## blender").nth(1).unwrap().split("\n## ").next().unwrap();
        let lines: Vec<_> = page.lines().filter(|l| l.starts_with("  bpy.")).collect();
        assert_eq!(lines.len(), 12);
        for l in lines {
            assert_eq!(gate::risk(&Intent::Type(l.trim()), &Target { process: "blender", title: "(Unsaved) - Blender 5.2.2 LTS", names: &[] }), None, "{l}");
        }
    }

    /// Builds the manual's house in a new, open Blender with the real mouse and keyboard.
    /// cargo test live_blender -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_blender_shows_a_house() {
        use windows::Win32::UI::{HiDpi::*, WindowsAndMessaging::*};
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let h = FindWindowW(windows::core::w!("GHOST_WindowClass"), None).expect("Blender is open");
            let _ = SetForegroundWindow(h);
        }
        sleep(Duration::from_millis(600));
        let control: &'static control::Control = Box::leak(Box::default());
        control::watch(control).ok();
        control.set_running(true);
        let window = Eyes::open().unwrap().look(false).unwrap().window;
        assert!(window.process.starts_with("blender") && window.title.to_lowercase().contains("unsaved"), "{} {}", window.process, window.title);
        let r = window.rect;
        println!("{} {r:?}", window.title);
        let t = Ticket { control, generation: control.generation() };
        input::set_fast(true);
        let dir = tempfile::tempdir().unwrap();
        let shared = Shared::open(dir.path()).unwrap();
        let page = include_str!("manual.md").split("## blender").nth(1).unwrap().split("\n## ").next().unwrap();
        let lines: Vec<_> = page.lines().filter(|l| l.starts_with("  bpy.")).collect();
        let began = Instant::now();
        assert!(blender(&shared, t, &window, "bpy.data.nothing.here = 1").unwrap_err().to_string().contains("error for this line"));
        let has = blender(&shared, t, &window, &lines.join("\n")).unwrap();
        println!("{:.1?} {has}", began.elapsed());
        assert_eq!(has.matches(',').count(), 9);
        assert!(has.contains("Walls (orange)") && has.contains("Roof (red)") && has.contains("Window 2 (blue)"));
    }

    /// Draws a house in the open Paint window with the real mouse, without any model.
    /// cargo test live_paint -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_paint_shows_a_house() {
        unsafe {
            use windows::Win32::UI::{HiDpi::*, WindowsAndMessaging::*};
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let paint = FindWindowW(None, windows::core::w!("Untitled - Paint")).expect("an empty Paint is open");
            let _ = SetForegroundWindow(paint);
        }
        sleep(Duration::from_millis(600));
        let control: &'static control::Control = Box::leak(Box::default());
        control::watch(control).ok();
        control.set_running(true);
        let eyes = Eyes::open().unwrap();
        let frame = eyes.look(false).unwrap();
        assert_eq!(frame.window.process, "mspaint", "never draw anywhere else");
        let canvas = frame.controls.iter().find(|c| c.kind == "canvas").expect("a canvas");
        let circle = |x: f64, y: f64, r: f64| -> Vec<f64> {
            // The canvas is about twice as wide as it is tall.
            (0..=16).flat_map(|i| { let a = i as f64 / 16. * std::f64::consts::TAU; [x + r * a.cos() * 0.5, y + r * a.sin()] }).collect()
        };
        let part = |name: &str, color: &str, line: Vec<f64>| brain::Part { name: name.into(), color: color.into(), fill: true, lines: vec![line] };
        let mut house = vec![
            part("walls", "Orange", vec![300., 900., 300., 450., 700., 450., 700., 900.]),
            part("roof", "Red", vec![260., 450., 500., 150., 740., 450.]),
            part("door", "Brown", vec![460., 900., 460., 650., 540., 650., 540., 900.]),
            part("window 1", "Turquoise", vec![340., 560., 340., 680., 420., 680., 420., 560.]),
            part("window 2", "Turquoise", vec![580., 560., 580., 680., 660., 680., 660., 560.]),
            part("sun", "Yellow", circle(120., 170., 100.)),
            part("trunk", "Brown", vec![840., 900., 840., 640., 870., 640., 870., 900.]),
            part("tree top", "Green", circle(855., 520., 150.)),
        ];
        house.push(brain::Part { fill: false, ..part("ground", "Green", vec![20., 905., 980., 905.]) });
        let began = Instant::now();
        input::set_fast(true);
        let t = Ticket { control, generation: control.generation() };
        let result = draw(t, &eyes, &frame, canvas, &house);
        println!("{:.1?} {result:?}", began.elapsed());
        result.unwrap();
    }

    /// A checker that is never satisfied.
    struct Strict;
    impl Brain for Strict {
        fn ask(&mut self, _: &str, _: &str, _: &[u8]) -> Result<String> {
            Ok(r#"{"met":false,"reason":"nothing proves it"}"#.into())
        }
        fn per_mille(&self) -> bool {
            false
        }
    }

    #[test]
    fn an_open_browser_is_used_and_not_its_profile_list() {
        let w = |title: &str| screen::Window { handle: 1, title: title.into(), process: "chrome".into(), rect: RECT::default() };
        assert!(is_browser_window("Google Chrome", &w("Karachi - Google Search - Google Chrome")));
        assert!(!is_browser_window("Google Chrome", &w("Google Chrome")) && !is_browser_window("Excel", &w("a - Google Chrome")));
    }

    #[test]
    fn a_field_may_format_what_was_typed() {
        assert!(holds("0300-123 4567", "03001234567") && holds("Ali Khan", "ali khan"));
        assert!(!holds("", "Ali") && !holds("Al", "Ali"));
    }

    #[test]
    fn a_step_is_ticked_only_by_what_is_on_screen() {
        let dir = tempfile::tempdir().unwrap();
        let shared = Shared::open(dir.path()).unwrap();
        shared.say("Find the price and explain it").unwrap();
        let step = |t: &str| crate::agent::Step { text: t.into(), ..Default::default() };
        shared.engine().change(|s| { s.goal()?.adopt(vec![step("Find the price"), step("Explain it")]); Ok(()) }).unwrap();
        let mut run = Run::default();
        let mut frame = Frame::synthetic(Default::default(), 10, 10, vec![]);
        frame.jpeg.clear();
        frame.text = "Cement  price\nRs 1,450 per bag".into();
        let claim = |step, seen: &str| Tick { step, seen: seen.into() };
        tick(&shared, &mut Strict, &mut run, &frame, &claim(1, "price is Rs 900")).unwrap();
        assert_eq!(shared.engine().state.current().unwrap().open_steps().len(), 2, "an invented quote is refused");
        assert!(run.history.back().unwrap().contains("not on the screen"));
        assert!(still_open(&shared, &mut run, 1).unwrap(), "the goal cannot close yet");
        tick(&shared, &mut Strict, &mut run, &frame, &claim(1, "cement price rs 1,450")).unwrap();
        assert!(!still_open(&shared, &mut run, 1).unwrap(), "showing the answer is the last step");
        // Words Bhai typed into a search box go to the second look, which refuses here.
        run.entered = "Rs 1,450 per bag".into();
        tick(&shared, &mut Strict, &mut run, &frame, &claim(2, "Rs 1,450 per bag")).unwrap();
        assert!(run.history.back().unwrap().contains("not ticked: nothing proves it"));
        assert!(still_open(&shared, &mut run, 0).unwrap());
        // Reading is proved by the pages just read, a made up list is not.
        let read = "Process\nEstablishing the context\nIdentification\nAssessment\nRisk options\n";
        assert!(screen::mostly_there(read, "Establishing the context, Identification, Assessment, Avoidance (eliminate)"));
        assert!(!screen::mostly_there(read, "Hire a lawyer, Buy insurance, Identification, Call the bank"));
        let table = "City\nKarachi\n18,868,021\nLahore\n13,004,135\nFaisalabad\n3,691,999";
        assert!(screen::mostly_there(table, "Karachi 18,868,021 Lahore 13,004,135 Faisalabad 3,691,999"));
        assert!(!screen::mostly_there(table, "Karachi 18,868,021 Lahore 13,004,136 Faisalabad 3,691,999"));
        // A new instruction makes a new plan and keeps what is finished.
        shared.say("also find the delivery cost").unwrap();
        assert!(shared.engine().state.current().unwrap().needs_steps());
        shared.engine().change(|s| { s.goal()?.adopt(vec![step("Find delivery"), step("Explain both")]); Ok(()) }).unwrap();
        let e = shared.engine();
        let g = e.state.current().unwrap();
        assert_eq!((g.steps.len(), g.open_steps()[0].0, g.needs_steps()), (3, 2, false));
    }

    #[test]
    fn going_in_circles_is_noticed_but_moving_on_is_not() {
        let click = brain_action(r#"{"type":"click","x":5,"y":5}"#);
        let frame = |text: &str| {
            let mut f = Frame::synthetic(Default::default(), 10, 10, vec![]);
            f.text = text.into();
            f
        };
        let mut r = Run::default();
        assert!(!r.circling(&click, &frame("a")) && !r.circling(&click, &frame("b")));
        assert!(!r.circling(&click, &frame("a")) && r.circling(&click, &frame("a")));
        let mut r = Run::default();
        assert!((0..9).all(|n| !r.circling(&click, &frame(&n.to_string()))), "paging through results is fine");
    }

    fn brain_action(json: &str) -> Action {
        serde_json::from_str(json).unwrap()
    }

    /// Moves the real mouse and calls a real model. Run it by name:
    /// cargo test live_form -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_form_waits_for_approval_and_follows_a_steer() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("sent.txt");
        let script = dir.path().join("form.ps1");
        fs::write(&script, FORM).unwrap();
        let _form = Form(
            Command::new("powershell")
                .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-File"])
                .arg(&script)
                .env("BHAI_TEST_LOG", &log)
                .spawn()
                .unwrap(),
        );
        unsafe {
            use windows::Win32::UI::HiDpi::*;
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
        let shared: &'static Shared = Box::leak(Box::new(Shared::open(dir.path()).unwrap()));
        let form = (0..100)
            .find_map(|_| {
                sleep(Duration::from_millis(100));
                unsafe {
                    windows::Win32::UI::WindowsAndMessaging::FindWindowW(None, windows::core::w!("Bhai Test")).ok()
                }
            })
            .expect("the form opened");
        sleep(Duration::from_millis(500));
        let _ = form;
        let t = Ticket { control: &shared.control, generation: shared.control.generation() };
        input::glide(t, POINT { x: 900, y: 600 }).unwrap();
        input::click(t, false, 1).unwrap();
        sleep(Duration::from_millis(400));
        assert_eq!(screen::target().title, "Bhai Test", "never look at anything but the form");
        control::watch(&shared.control).ok();

        let provider = if std::env::var("BHAI_TEST_PROVIDER").as_deref() == Ok("local") { Provider::Local } else { Provider::Claude };
        {
            let mut c = shared.config();
            c.provider = provider;
            c.consent.insert(provider.label().into());
        }
        shared.say("In the Bhai Test window enter the customer name Ali, then press Send").unwrap();
        shared.say("also tick Monthly invoice").unwrap();
        std::thread::spawn(move || run(shared));
        let start = Instant::now();
        let mut asked = false;
        while start.elapsed() < Duration::from_secs(75) {
            sleep(Duration::from_millis(50));
            if let Some(r) = shared.view().request.as_mut().filter(|r| r.answer.is_none()) {
                // PowerShell hosts the form, so typing asks as well. Only Send matters here.
                println!("{:.1?} asked: {}", start.elapsed(), r.what);
                assert!(!log.exists(), "nothing is sent before approval");
                asked |= r.what.contains("Send");
                r.answer = Some(true);
            }
            if shared.engine().state.current().is_none() || shared.view().question.is_some() || shared.control.taken_over() {
                break;
            }
        }
        shared.control.hold(true);
        let took = start.elapsed();
        {
            // One guard. Two in a single statement would lock against each other.
            let v = shared.view();
            println!("took {took:?}, {:?}, taken over {}, question {:?}\n{:#?}", v.phase, shared.control.taken_over(), v.question, v.log);
        }
        println!("{:?}", shared.engine().state.history);
        println!("{}", fs::read_to_string(dir.path().join("actions.jsonl")).unwrap_or_default());
        assert!(asked, "Send must ask first");
        assert!(fs::read_to_string(&log).unwrap().trim_start_matches('\u{feff}').starts_with("sent Ali True"));
        assert!(shared.engine().state.current().is_none(), "the finished goal closes");
    }
}
