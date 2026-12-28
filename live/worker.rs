//! Look, think, check, act, look again.
use super::{
    apps,
    brain::{self, Action, Brain},
    config::{self, Pace},
    gate::{self, Approval, Facts, Intent, Target},
    input::{self, Ticket},
    screen::{self, Eyes, Frame},
    Phase, Request, Shared,
};
use anyhow::{bail, ensure, Context, Result};
use std::{
    collections::VecDeque,
    thread::sleep,
    time::{Duration, Instant},
};
use windows::Win32::Foundation::POINT;

const STRIKES: u32 = 3;
const TURNS: u32 = 60;

#[derive(Default)]
struct Run {
    goal: u64,
    turns: u32,
    strikes: u32,
    history: VecDeque<String>,
    last: Option<Frame>,
    acted: bool,
    planned: bool,
    worked: Vec<String>,
    repeats: u32,
    kind: String,
}

impl Run {
    /// Three pointer moves of the same kind in a row, such as opening row after row.
    fn repeating(&mut self, action: &Action) -> bool {
        let kind = match action {
            Action::Click { button, count, .. } => format!("click {button} {count}"),
            Action::Scroll { .. } => "scroll".into(),
            Action::Drag { .. } => "drag".into(),
            // Typing between clicks is part of the same routine.
            _ => return self.repeats >= 3,
        };
        self.repeats = if kind == self.kind { self.repeats + 1 } else { 1 };
        self.kind = kind;
        self.repeats >= 3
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
    let mut card: Option<screen::Glance> = None;
    let mut brain: Option<(String, Box<dyn Brain>)> = None;
    loop {
        if !idle_gate(shared, &mut run) {
            shared.control.set_running(false);
            watch_card(shared, &mut card);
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

/// The answer goes away once the screen it describes does.
fn watch_card(shared: &Shared, seen: &mut Option<screen::Glance>) {
    if shared.view().card.is_none() {
        *seen = None;
        return;
    }
    sleep(Duration::from_millis(300));
    let Ok(now) = screen::glance() else { return };
    match seen {
        Some(before) if before.changed(&now) => {
            shared.view().card = None;
            *seen = None;
        }
        Some(_) => {}
        None => *seen = Some(now),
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
}

fn phase(shared: &Shared, phase: Phase, doing: Option<&str>) {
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
    let frame = eyes.look()?;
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
    let goal = shared.engine().state.active()?.status();
    if plan_first && !run.planned {
        let steps = brain::outline(brain, &goal, &frame)?;
        if !c.valid(generation) {
            return Ok(());
        }
        let revision = c.revision();
        let approval = Approval { revision, window: 0, action: format!("{steps:?}") };
        let list = steps.iter().enumerate().map(|(i, s)| format!("{}. {s}", i + 1)).collect::<Vec<_>>().join("\n");
        shared.view().doing = list;
        if approve(shared, &frame, "Follow the plan above", "You asked to approve plans first. Risky steps will still ask again.".into(), approval).is_err() {
            if c.revision() == revision && !c.held() {
                ask(shared, "What should I change in the plan?".into());
            }
            return Ok(());
        }
        run.planned = true;
        return Ok(());
    }
    let history: Vec<_> = run.history.iter().cloned().collect();
    let plan = brain::plan(brain, &goal, &history, &frame)?;
    if !c.valid(generation) {
        // The user moved, spoke or changed the goal while the model was thinking.
        run.note("The owner stepped in, so that plan was dropped".into());
        return Ok(());
    }
    if !plan.note.trim().is_empty() {
        record(shared, plan.note.trim())?;
    }
    if !plan.say.trim().is_empty() {
        phase(shared, Phase::Acting, Some(plan.say.trim()));
        shared.log(plan.say.trim());
    }

    for (i, action) in plan.actions.into_iter().take(4).enumerate() {
        if i > 0 && action.needs_fresh_look() {
            break;
        }
        match action {
            Action::Ask { question } => {
                ask(shared, question);
                return Ok(());
            }
            Action::Show { text, x, y, last } => {
                let p = point(&frame, None, x, y, brain.per_mille()).ok().flatten().unwrap_or(POINT {
                    x: (frame.monitor.left + frame.monitor.right) / 2,
                    y: (frame.monitor.top + frame.monitor.bottom) / 3,
                });
                shared.news(format!("Bhai wrote this answer on the screen. Read it to the user briefly: {text}"));
                shared.view().card = Some(super::Card { text: text.clone(), x: p.x, y: p.y });
                run.note(format!("Answered on screen: {text}"));
                if last {
                    shared.engine().change(|s| s.finish(&format!("Answered: {text}")))?;
                    shared.sync();
                    phase(shared, Phase::Idle, Some("Answered on screen."));
                    return Ok(());
                }
                record(shared, &format!("Answered on screen: {text}"))?;
            }
            Action::Done { evidence } => return finish(shared, eyes, brain, run, &goal, &evidence),
            Action::Wait { ms } => {
                let until = Instant::now() + Duration::from_millis(ms.clamp(100, 10_000));
                while Instant::now() < until && c.valid(generation) {
                    sleep(Duration::from_millis(40));
                }
                run.note("Waited".into());
            }
            action => {
                shared.view().card = None;
                input::set_fast(match shared.config().pace {
                    Pace::Fast => true,
                    Pace::Balanced => false,
                    Pace::Auto => run.repeating(&action),
                });
                let outcome = act(shared, eyes, &frame, &action, generation, brain.per_mille());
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
                        run.note(done);
                        run.acted = true;
                    }
                    Err(e) if !c.valid(generation) => {
                        run.note(format!("Interrupted by the owner ({e:#}). Check the screen before repeating anything"));
                        return Ok(());
                    }
                    Err(e) => {
                        run.note(format!("Did not work: {e:#}"));
                        shared.log(format!("⚠ {e:#}"));
                        run.strikes += 1;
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
    let frame = eyes.look()?;
    phase(shared, Phase::Thinking, None);
    let verdict = brain::verify(brain, goal, claim, &frame)?;
    if shared.control.revision() != revision {
        run.note("The owner changed the goal during the final check".into());
        return Ok(());
    }
    if !verdict.met {
        run.strikes += 1;
        run.note(format!("Not finished yet: {}", verdict.reason));
        shared.log(format!("Not finished yet: {}", verdict.reason));
        if run.strikes >= STRIKES {
            run.strikes = 0;
            ask(shared, format!("I can't confirm this is finished: {}. Is it done, or what is missing?", verdict.reason));
        }
        return Ok(());
    }
    let title = shared.engine().state.current().map(|g| g.title.clone()).unwrap_or_default();
    shared.view().last = Some((title, std::mem::take(&mut run.worked)));
    let result = format!("Checked on screen: {}", verdict.reason);
    shared.engine().change(|s| s.finish(&result))?;
    shared.sync();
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
    let target = aim(eyes, frame, action, per_mille)?;
    let (mouse, keyboard) = {
        let c = shared.config();
        (c.mouse, c.keyboard)
    };
    let pointer = matches!(action, Action::Click { .. } | Action::Drag { .. } | Action::Scroll { .. });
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
        Action::Click { .. } | Action::Drag { .. } => Intent::Click,
        Action::Type { text } => Intent::Type(text),
        Action::Key { keys } => Intent::Key(keys),
        Action::OpenApp { .. } => Intent::Open(app.as_ref().map_or("", |a| a.0.as_str())),
        _ => Intent::Other,
    };
    let why = gate::risk(&intent, &Target { process: &frame.window.process, title: &frame.window.title, names: &target.names });
    let what = summary(action, &target, app.as_ref().map(|a| a.0.as_str()));

    let approval = Approval { revision: c.revision(), window: frame.window.handle, action: format!("{action:?}{:?}", target.names) };
    let mut facts = Facts { held: !c.valid(generation), current: current(), secret: target.secret, risky: why.is_some(), approved: false };
    if gate::decide(facts) == gate::Verdict::Ask {
        generation = approve(shared, frame, &what, why.unwrap_or_default(), approval.clone())?;
        // The world may have moved while the user was deciding.
        screen::refocus(&frame.window);
        let again = aim(eyes, frame, action, per_mille)?;
        let same = Approval { revision: c.revision(), window: frame.window.handle, action: format!("{action:?}{:?}", again.names) };
        facts = Facts { held: !c.valid(generation), current: current(), secret: again.secret, risky: true, approved: same == approval };
    }
    match gate::decide(facts) {
        gate::Verdict::Allow => {}
        _ if facts.secret => bail!("That is a password field. The owner has to type it"),
        _ if facts.risky && !facts.approved => bail!("The target changed after approval, so nothing was done"),
        _ => bail!("The screen changed before I could act"),
    }

    let t = Ticket { control: c, generation };
    phase(shared, Phase::Acting, Some(&what));
    match action {
        Action::Click { button, count, .. } => {
            input::glide(t, target.point.context("No target")?)?;
            ensure!(current(), "The window changed under the pointer");
            input::click(t, button.eq_ignore_ascii_case("right"), *count)?;
        }
        Action::Drag { x, y, to_x, to_y, .. } => {
            input::drag(t, frame.to_screen(*x, *y, per_mille)?, frame.to_screen(*to_x, *to_y, per_mille)?)?;
        }
        Action::Scroll { amount, sideways, .. } => {
            let r = &frame.window.rect;
            input::glide(t, target.point.unwrap_or(POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 }))?;
            input::scroll(t, *amount, *sideways)?;
        }
        Action::Type { text } => {
            ensure!(text.chars().count() <= 6000, "Too much text for one step");
            let window = frame.window.handle;
            input::write(t, text, || screen::target().handle == window)?;
        }
        Action::Key { keys } => input::press(t, keys)?,
        Action::OpenApp { .. } => {
            t.check()?;
            apps::launch(&app.context("No app")?.1)?;
            settle_open(frame);
        }
        Action::OpenUrl { url } => {
            t.check()?;
            apps::web(url)?;
            settle_open(frame);
        }
        _ => {}
    }
    Ok(what)
}

fn settle_open(before: &Frame) {
    let until = Instant::now() + Duration::from_secs(6);
    while Instant::now() < until && screen::target().handle == before.window.handle {
        sleep(Duration::from_millis(120));
    }
    sleep(Duration::from_millis(700));
}

fn approve(shared: &Shared, frame: &Frame, what: &str, why: String, approval: Approval) -> Result<u64> {
    let c = &shared.control;
    shared.news(format!("Bhai needs the user to press Allow or Deny on the panel: {what}. {why}"));
    shared.log(format!("? May I: {what}"));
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
    match answer {
        None => bail!("The request was withdrawn"),
        Some(false) => {
            record(shared, &format!("The owner said no to: {what}. Do not try it again"))?;
            bail!("The owner said no to: {what}")
        }
        Some(true) => {
            while !c.ready() {
                ensure!(!c.held() && c.revision() == approval.revision, "The request was withdrawn");
                sleep(Duration::from_millis(40));
            }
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
        Action::Scroll { amount, .. } => format!("Scroll {}", if *amount < 0 { "up" } else { "down" }),
        Action::Type { text } => format!("Type “{}”", short(text)),
        Action::Key { keys } => format!("Press {keys}"),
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
