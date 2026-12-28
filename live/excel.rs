//! Two things in Excel that take many exact steps by hand: filling a column and placing a chart.
//! Both are done in view, with the real mouse and keyboard.

use super::{
    input::{self, Ticket},
    screen::{self, Control, Eyes},
    sheet,
};
use anyhow::{bail, ensure, Context, Result};
use windows::Win32::Foundation::POINT;
use std::{
    thread::sleep,
    time::{Duration, Instant},
};

fn pause(ms: u64) {
    sleep(Duration::from_millis(ms));
}

/// A plain range on the open sheet, such as A2 or A2:C101.
pub fn is_range(range: &str) -> bool {
    let cell = |c: &str| {
        let letters = c.chars().take_while(char::is_ascii_alphabetic).count();
        (1..=3).contains(&letters) && c.len() > letters && c.len() <= letters + 7 && c[letters..].chars().all(|d| d.is_ascii_digit())
    };
    let parts: Vec<&str> = range.split(':').collect();
    parts.len() <= 2 && parts.iter().all(|p| cell(p))
}

/// The button on the Insert tab, and the picture to choose in the list it opens.
pub fn chart_kind(kind: &str) -> Option<(&'static str, &'static str)> {
    Some(match kind.trim().to_lowercase().as_str() {
        "column" => ("Insert Column or Bar Chart", "Clustered Column"),
        "bar" => ("Insert Column or Bar Chart", "Clustered Bar"),
        "line" => ("Insert Line or Area Chart", "Line"),
        "area" => ("Insert Line or Area Chart", "Area"),
        "pie" => ("Insert Pie or Doughnut Chart", "Pie"),
        "doughnut" => ("Insert Pie or Doughnut Chart", "Doughnut"),
        "scatter" => ("Insert Scatter (X, Y) or Bubble Chart", "Scatter"),
        "histogram" => ("Insert Statistic Chart", "Histogram"),
        _ => return None,
    })
}

/// Selects cells through the Go To box.
fn go(t: Ticket, window: isize, range: &str) -> Result<()> {
    input::press(t, "ctrl+g")?;
    let until = Instant::now() + Duration::from_secs(3);
    while screen::target().handle == window {
        ensure!(Instant::now() < until, "Excel did not open its Go To box. A cell may still be in editing");
        pause(40);
    }
    pause(120);
    let asked = screen::target().handle;
    input::write(t, range, || screen::target().handle == asked)?;
    input::press(t, "enter")?;
    let until = Instant::now() + Duration::from_secs(2);
    while screen::target().handle != window {
        ensure!(Instant::now() < until, "Excel did not accept the range {range}");
        pause(40);
    }
    pause(150);
    Ok(())
}

/// Puts one formula or value in every cell of a range. With `freeze` the results stay as they
/// are, so random sample data does not change under the charts.
pub fn fill(t: Ticket, window: isize, range: &str, text: &str, freeze: bool) -> Result<()> {
    let owner = input::keep_clipboard();
    let result = (|| {
        // Pasted into the first cell and then filled down and right. Pasting while a cell is
        // being edited made Excel see typing mistakes in good formulas.
        let first = range.split(':').next().unwrap_or(range);
        go(t, window, first)?;
        let filled = |cell: &str| -> Result<bool> {
            ensure!(screen::target().handle == window, "Excel refused this formula: {text}");
            Ok(sheet::read(window).is_some_and(|s| !s.cell(cell).is_empty()))
        };
        // Right after a window opens the first paste can get lost, so the cell is read back.
        for last in [false, true] {
            input::paste(t, text)?;
            pause(150);
            if filled(first)? {
                break;
            }
            pause(500);
            if filled(first)? {
                break;
            }
            ensure!(!last, "The cell {first} stayed empty");
        }
        if range.contains(':') {
            go(t, window, range)?;
            input::press(t, "ctrl+d")?;
            // With one column this would copy the column on its left over it.
            let column = |c: &str| c.trim_end_matches(|d: char| d.is_ascii_digit()).to_lowercase();
            if range.split_once(':').is_some_and(|(a, b)| column(a) != column(b)) {
                pause(150);
                input::press(t, "ctrl+r")?;
            }
            pause(250);
            let last = range.split(':').next_back().unwrap_or(first);
            ensure!(filled(last)?, "The cell {last} stayed empty");
        }
        pause(250);
        ensure!(screen::target().handle == window, "Excel refused this formula: {text}");
        if freeze {
            input::press(t, "ctrl+c")?;
            pause(250);
            input::press(t, "ctrl+shift+v")?;
            pause(300);
            input::press(t, "esc")?;
        }
        Ok(())
    })();
    if let Some(owner) = owner {
        input::give_back(&owner)?;
    }
    result
}

/// Pastes a table at the selected cell and waits until Excel has really taken it. The caller puts
/// the owner's clipboard back afterwards, and doing that too early made Excel refuse the paste.
pub fn paste_table(t: Ticket, window: isize, text: &str) -> Result<()> {
    let first = text.split(['\t', '\n']).next().unwrap_or("").trim();
    let plain = !first.is_empty() && !first.starts_with('=') && first.parse::<f64>().is_err();
    for _ in 0..2 {
        input::paste(t, text)?;
        let until = Instant::now() + Duration::from_secs(3);
        loop {
            t.check()?;
            pause(150);
            ensure!(screen::target().handle == window, "Excel showed a box instead of taking the table. Read it, close it, select the first cell and type the table again");
            if let Some(s) = sheet::read(window) {
                let is = s.cell(&s.active);
                if if plain { is.trim() == first } else { !is.is_empty() } {
                    pause(300);
                    return Ok(());
                }
            }
            if Instant::now() > until {
                break;
            }
        }
    }
    bail!("Excel did not take the table. Select the first cell and type it again")
}

fn press(t: Ticket, c: &Control) -> Result<()> {
    input::glide(t, c.center())?;
    input::click(t, false, 1)
}

/// Waits until Excel has this many charts and one of them is selected. Cutting too early once
/// took the owner's cells away instead of the chart.
fn chart_ready(t: Ticket, window: isize, many: usize) -> Result<()> {
    let until = Instant::now() + Duration::from_secs(8);
    let mut tries = 0;
    loop {
        t.check()?;
        tries += 1;
        let now = sheet::read(window);
        if now.as_ref().is_some_and(|s| s.charts.len() == many && s.chart_selected) {
            pause(200);
            return Ok(());
        }
        // The first chart of a workbook comes without being selected. It sits in the middle.
        if tries % 8 == 0 && now.as_ref().is_some_and(|s| s.charts.len() == many) {
            let r = screen::target().rect;
            input::glide(t, POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 + 40 })?;
            input::click(t, false, 1)?;
        }
        ensure!(Instant::now() < until, "Excel shows no new selected chart. {}", match now {
            Some(s) => format!("It has {} charts, wanted {many}, one selected: {}", s.charts.len(), s.chart_selected),
            None => "It does not answer".into(),
        });
        pause(200);
    }
}

/// Makes a chart from a range and puts its top left corner on the cell `at`.
pub fn chart(t: Ticket, eyes: &Eyes, window: isize, range: &str, kind: &str, at: &str) -> Result<()> {
    let (button, picture) = chart_kind(kind).context("Unknown kind of chart")?;
    let find = |wanted: &str, tab: bool| -> Result<Control> {
        let until = Instant::now() + Duration::from_secs(3);
        loop {
            t.check()?;
            let f = eyes.look(false)?;
            if let Some(c) = f.controls.into_iter().find(|c| (c.kind == "tab") == tab && c.name.eq_ignore_ascii_case(wanted)) {
                return Ok(c);
            }
            ensure!(Instant::now() < until, "Excel shows no “{wanted}”");
            pause(150);
        }
    };
    let owner = input::keep_clipboard();
    let result = (|| {
        let had = sheet::read(window).context("Excel does not answer. A cell may still be in editing")?.charts.len();
        go(t, window, range)?;
        press(t, &find("Insert", true)?)?;
        press(t, &find(button, false)?)?;
        let until = Instant::now() + Duration::from_secs(3);
        let choice = loop {
            t.check()?;
            let mut seen = vec![];
            if let Some(p) = eyes.in_popup(window, picture, &mut seen) {
                break p;
            }
            if Instant::now() > until {
                input::press(t, "esc")?;
                bail!("The chart list has no “{picture}”. It shows: {}", seen.join(", "));
            }
            pause(150);
        };
        input::glide(t, choice)?;
        input::click(t, false, 1)?;
        // Resting on a picture already shows a preview, so wait until a real chart is selected.
        pause(500);
        chart_ready(t, window, had + 1).with_context(|| format!("No chart appeared for {range}"))?;
        // Cutting the chart and pasting it puts it in place.
        let before = screen::clipboard_count();
        input::press(t, "ctrl+x")?;
        let until = Instant::now() + Duration::from_secs(3);
        while screen::clipboard_count() == before {
            ensure!(Instant::now() < until, "The chart could not be moved");
            pause(60);
        }
        pause(250);
        go(t, window, at)?;
        input::press(t, "ctrl+v")?;
        pause(300);
        chart_ready(t, window, had + 1).context("The chart was cut but did not come back. Press ctrl+v")?;
        input::press(t, "esc")
    })();
    if let Some(owner) = owner {
        input::give_back(&owner)?;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_ranges_are_accepted() {
        for r in ["A2", "A2:A101", "G1:H101", "xfd1048576"] {
            assert!(is_range(r), "{r}");
        }
        for r in ["", "A", "12", "A2:B3:C4", "Sheet1!A2", "=A2", "A2;B3", "[book.xlsx]A1"] {
            assert!(!is_range(r), "{r}");
        }
        assert!(chart_kind("Pie").is_some() && chart_kind("hologram").is_none());
    }
}
