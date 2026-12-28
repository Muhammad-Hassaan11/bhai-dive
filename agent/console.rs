use super::{report, Engine};
use anyhow::{Context, Result};
use std::{
    env, fs,
    io::{self, BufRead, Write},
    path::PathBuf,
    sync::mpsc::{self, RecvTimeoutError},
    thread,
    time::Duration,
};

pub const HELP: &str = "Bhai | Local goal workspace
  goal <outcome>     Track an assignment (manual execution)
  plan               Ask local Ollama for advice on a manual goal
  add <detail>       Amend it without losing progress
  first <task>       Suspend this task for a side task
  later <task>       Queue a task
  note <progress>    Save a checkpoint on the current task
  done <evidence>    Confirm a manual task and return to the parent
  report <folder>    Review structured .txt invoices for an Excel report
  step / run         Check one file / keep checking until ready
  add tax and dates  Revisit earlier rows for new fields
  recheck            Reset coverage after a source edit
  save / reconcile   Write and verify Excel / inspect an uncertain save
  pause / resume     Hold or reactivate the goal. Use run to restart review.
  emergency stop     Hold the whole workspace
  cancel / cancel all
  status / history / clear history / help / exit

Other modes: bhai live [goal] (desktop control), bhai demo, bhai preview, bhai local, bhai voice.
The local workspace uses no microphone, cloud service or desktop automation.";

pub(crate) fn root() -> Result<PathBuf> {
    if let Some(dir) = env::var_os("BHAI_HOME").filter(|d| !d.is_empty()) {
        return Ok(dir.into());
    }
    Ok(
        PathBuf::from(env::var_os("LOCALAPPDATA").context("Set BHAI_HOME to a private workspace")?)
            .join("Bhai"),
    )
}

pub fn demo() -> Result<()> {
    let dir = root()?.join("demos");
    fs::create_dir_all(&dir)?;
    let folder = tempfile::Builder::new()
        .prefix("run-")
        .tempdir_in(dir)?
        .into_path();
    let invoices = folder.join("invoices");
    report::fixture(&invoices)?;
    let mut app = Engine::open(&folder)?;
    println!("{}", app.input(&format!("report {}", invoices.display()))?);
    for _ in 0..5 {
        println!("{}", app.step()?)
    }
    for command in [
        "also include tax and dates",
        "kitna kaam hua?",
        "ruko",
        "first Check supplier spelling",
        "done Supplier spelling checked in demo",
    ] {
        println!("> {command}\n{}", app.input(command)?)
    }
    drop(app);
    let mut app = Engine::open(&folder)?;
    println!("Session reopened. {}\n> resume", app.state.status());
    app.input("resume")?;
    while app
        .state
        .active()?
        .report
        .as_ref()
        .context("No report")?
        .remaining()
        > 0
    {
        println!("{}", app.step()?)
    }
    println!("{}", app.save_report()?);
    Ok(())
}

pub fn run() -> Result<()> {
    let mut app = Engine::open(&root()?)?;
    println!(
        "{HELP}\nWorkspace: {}\n{}",
        app.store.root.display(),
        app.state.status()
    );
    enum Event {
        Command(io::Result<String>),
        Plan(u64, Result<String>),
        End,
    }
    let (tx, rx) = mpsc::sync_channel(32);
    let keyboard = tx.clone();
    thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            if keyboard.send(Event::Command(line)).is_err() {
                return;
            }
        }
        let _ = keyboard.send(Event::End);
    });
    let mut running = false;
    let mut planning = false;
    loop {
        if !running {
            print!("bhai > ");
            io::stdout().flush()?;
        }
        let event = if running {
            match rx.recv_timeout(Duration::from_millis(250)) {
                Ok(event) => event,
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {
                    match app.step() {
                        Ok(s) => println!("{s}"),
                        Err(e) => {
                            eprintln!("Stopped review: {e:#}");
                            running = false;
                            continue;
                        }
                    }
                    running = can_run(&app);
                    continue;
                }
            }
        } else {
            rx.recv()?
        };
        let line = match event {
            Event::End => break,
            Event::Command(line) => line?,
            Event::Plan(epoch, result) => {
                planning = false;
                if epoch != app.epoch {
                    println!("\nThe task changed. Discarded the outdated suggestion.");
                } else {
                    match result {
                        Ok(s) => println!("\nSuggestion only\n{s}"),
                        Err(e) => eprintln!("\n{e:#}"),
                    }
                }
                continue;
            }
        };
        match line.trim() {
            "exit" | "quit" => break,
            "" => continue,
            "help" => println!("{HELP}"),
            "plan" if planning => println!("A local planning request is still running."),
            "plan" => match super::planner::Request::new(&app.state, app.epoch) {
                Err(e) => eprintln!("{e:#}"),
                Ok(req) => {
                    planning = true;
                    let reply = tx.clone();
                    println!("Asking local Ollama. You can still change or pause this task.");
                    thread::spawn(move || {
                        let _ = reply.send(Event::Plan(req.epoch, req.plan()));
                    });
                }
            },
            "run" if can_run(&app) => {
                running = true;
                println!("Reviewing. Type pause to hold or add a requirement while I work.");
            }
            "run" => {
                println!("Start a report, resume a paused session or save a completed review.")
            }
            _ => {
                match app.input(&line) {
                    Ok(s) => println!("{s}"),
                    Err(e) => {
                        running = false;
                        eprintln!("{e:#}");
                        continue;
                    }
                }
                running = running && can_run(&app);
            }
        }
    }
    Ok(())
}

fn can_run(app: &Engine) -> bool {
    app.state.active().is_ok_and(|g| {
        g.report
            .as_ref()
            .is_some_and(|r| r.pending.is_none() && r.remaining() > 0)
    })
}
