use super::*;
use calamine::{DataType, Reader, Xlsx};
use std::fs;
use tempfile::{tempdir, TempDir};

fn setup() -> Result<(TempDir, Engine)> {
    let tmp = tempdir()?;
    let folder = tmp.path().join("invoices");
    report::fixture(&folder)?;
    let mut app = Engine::open(tmp.path())?;
    app.input(&format!("report {}", folder.display()))?;
    Ok((tmp, app))
}

fn review(app: &mut Engine) -> Result<()> {
    while app.state.active()?.report.as_ref().unwrap().remaining() > 0 {
        app.input("step")?;
    }
    Ok(())
}

#[test]
fn amended_report_survives_restart_and_reopens_with_right_totals() -> Result<()> {
    let (tmp, mut app) = setup()?;
    for _ in 0..5 {
        app.step()?;
    }
    app.input("also include tax and dates")?;
    let before = app.input("status")?;
    assert!(before.contains("prices 5 | remaining 12"));
    assert!(before.contains("tax checked 0"));
    assert_eq!(before, app.input("kitna kaam hua?")?);
    assert_eq!(before, app.input("کتنا کام ہوا؟")?);
    assert_eq!(before, app.input("add dates and tax")?);
    drop(app);
    let mut app = Engine::open(tmp.path())?;
    assert!(app.step().is_err());
    app.input("resume")?;
    assert_eq!(before, app.input("status")?);
    review(&mut app)?;
    assert!(app.input("done trust me").is_err());
    app.input("save")?;
    let mut book: Xlsx<_> = calamine::open_workbook(tmp.path().join("report-1-v2.xlsx"))?;
    let range = book.worksheet_range("Invoices")?;
    assert_eq!(range.get_size(), (14, 5));
    for n in 1..=12 {
        assert_eq!(range[(n, 0)].get_string().unwrap(), format!("{n:02}.txt"));
        assert_eq!(range[(n, 3)].as_f64(), Some(n as f64 * 110.0));
    }
    assert_eq!(range[(7, 4)].get_string(), Some("Missing"));
    for (c, expected) in [(1, 7800.), (2, 780.), (3, 8580.)] {
        assert_eq!(range[(13, c)].as_f64(), Some(expected));
    }
    assert!(app.input("save").is_err());
    Ok(())
}

#[test]
fn equivalent_phrases_preserve_goal_and_do_not_duplicate_fields() -> Result<()> {
    let (_tmp, mut app) = setup()?;
    for s in [
        "also include prices",
        "include prices",
        "now include prices",
        "aur prices bhi add karo",
        "actually use Excel",
    ] {
        app.input(s)?;
        assert_eq!(app.state.active()?.revision, 1);
    }
    app.input("اور ٹیکس بھی شامل کرو")?;
    app.input("also include tax")?;
    assert_eq!(app.state.active()?.id, 1);
    assert_eq!(app.state.active()?.revision, 2);
    let status = app.input("status")?;
    assert!(app
        .input("also include tax and confidential comments")
        .is_err());
    assert_eq!(status, app.input("status")?);
    Ok(())
}

#[test]
fn nested_tasks_restore_pause_and_queue_order() -> Result<()> {
    let tmp = tempdir()?;
    let mut app = Engine::open(tmp.path())?;
    for s in [
        "goal Write report",
        "note Verified invoice 1",
        "later Send draft",
        "ruko",
        "first Lookup supplier",
        "first Check spelling",
    ] {
        app.input(s)?;
    }
    assert!(app.input("done Checked")?.contains("#3 v1 | active"));
    let result = app.input("done Supplier confirmed")?;
    assert!(result.contains("#1 v1 | paused") && result.contains("Verified invoice 1"));
    assert!(app.input("done premature").is_err());
    app.input("resume")?;
    assert!(app.input("done Reviewed")?.contains("#2 v1 | active"));
    Ok(())
}

#[test]
fn stop_and_cancel_never_restart_old_work() -> Result<()> {
    let (tmp, mut app) = setup()?;
    for s in ["stop", "bas", "pause", "رکو"] {
        app.input(s)?;
        assert!(app.step().is_err());
        app.input("resume")?;
    }
    app.input("later follow up")?;
    app.input("first lookup")?;
    app.input("emergency stop")?;
    assert!(app.input("first bypass").is_err());
    app.input("cancel everything")?;
    drop(app);
    let mut app = Engine::open(tmp.path())?;
    app.input("resume")?;
    assert!(app.state.stack.is_empty() && app.state.queue.is_empty());
    assert_eq!(app.state.history.len(), 3);
    Ok(())
}

#[test]
fn pending_save_after_crash_is_verified_without_replay() -> Result<()> {
    let (tmp, mut app) = setup()?;
    review(&mut app)?;
    let path = tmp.path().join("report-1-v1.xlsx");
    app.change(|s| {
        s.goal()?.report.as_mut().unwrap().pending = Some(path.clone());
        Ok(())
    })?;
    app.state
        .active()?
        .report
        .as_ref()
        .unwrap()
        .publish(&path)?;
    let bytes = fs::read(&path)?;
    drop(app);
    let mut app = Engine::open(tmp.path())?;
    app.input("resume")?;
    assert!(app.input("save").is_err());
    assert!(app.input("add tax").is_err());
    assert!(app.input("reconcile")?.contains("Verified"));
    assert_eq!(fs::read(path)?, bytes);
    assert!(app.state.current().is_none());
    Ok(())
}

#[test]
fn changes_to_source_block_export_and_existing_files_are_preserved() -> Result<()> {
    let (tmp, mut app) = setup()?;
    review(&mut app)?;
    let invoice = tmp.path().join("invoices/01.txt");
    fs::write(&invoice, "Price: 1.23\n")?;
    assert!(app.save_report().is_err());
    app.input("recheck")?;
    review(&mut app)?;
    let dest = tmp.path().join("report-1-v1.xlsx");
    fs::write(&dest, "user data")?;
    assert!(app.save_report().is_err());
    assert_eq!(fs::read_to_string(&dest)?, "user data");
    Ok(())
}

#[test]
fn invalid_invoice_never_counts_as_verified() -> Result<()> {
    let (tmp, mut app) = setup()?;
    for s in [
        "Price: 2.345",
        "Price: 4\nDate: 2026-02-29",
        "Price: 5\nPrice: 6",
        "Tax: 10",
        "Price: =1+2",
        "cancel everything",
    ] {
        fs::write(tmp.path().join("invoices/01.txt"), s)?;
        assert!(app.step().is_err());
        assert!(app.input("status")?.contains("prices 0 | remaining 12"));
    }
    Ok(())
}

#[test]
fn lock_and_corrupt_checkpoint_fail_closed() -> Result<()> {
    let (tmp, app) = setup()?;
    assert!(Engine::open(tmp.path()).is_err());
    drop(app);
    let file = tmp.path().join("session.json");
    fs::write(&file, "truncated")?;
    assert!(Engine::open(tmp.path()).is_err());
    assert_eq!(fs::read_to_string(file)?, "truncated");
    Ok(())
}

#[test]
fn late_plans_are_invalidated_by_changes_but_not_status() -> Result<()> {
    let tmp = tempdir()?;
    let mut app = Engine::open(tmp.path())?;
    app.input("goal Research taxes")?;
    let request = planner::Request::new(&app.state, app.epoch)?;
    app.input("status")?;
    assert_eq!(request.epoch, app.epoch);
    app.input("also include dates")?;
    assert_ne!(request.epoch, app.epoch);
    let revised = planner::Request::new(&app.state, app.epoch)?;
    assert!(
        revised.prompt.contains("Research taxes") && revised.prompt.contains("also include dates")
    );
    app.input("pause")?;
    assert!(planner::Request::new(&app.state, app.epoch).is_err());
    app.input("resume")?;
    assert_ne!(revised.epoch, app.epoch);
    Ok(())
}
