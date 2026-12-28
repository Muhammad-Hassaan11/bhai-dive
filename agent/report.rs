use anyhow::{bail, ensure, Context, Result};
use calamine::{Data, Reader, Xlsx};
use rust_xlsxwriter::{Color, Format, Workbook};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

#[derive(Default, Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct Fields {
    pub tax: bool,
    pub date: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct Row {
    price: i64,
    tax: Option<i64>,
    date: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Invoice {
    file: String,
    row: Option<Row>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Report {
    folder: PathBuf,
    files: Vec<Invoice>,
    pub fields: Fields,
    pub pending: Option<PathBuf>,
}

fn cents(value: &str) -> Result<i64> {
    let (whole, fraction) = value.split_once('.').unwrap_or((value, ""));
    ensure!(
        !whole.is_empty()
            && whole.bytes().all(|b| b.is_ascii_digit())
            && fraction.len() <= 2
            && fraction.bytes().all(|b| b.is_ascii_digit()),
        "Expected a nonnegative decimal amount"
    );
    let units: i64 = whole.parse()?;
    ensure!(units <= 999_999_999, "Amount exceeds supported range");
    Ok(units * 100 + format!("{fraction:0<2}").parse::<i64>()?)
}

fn check_date(date: &str) -> Result<()> {
    let parts: Vec<&str> = date.split('-').collect();
    ensure!(
        parts.len() == 3
            && parts[0].len() == 4
            && parts[1].len() == 2
            && parts[2].len() == 2
            && parts.iter().all(|s| s.bytes().all(|b| b.is_ascii_digit())),
        "Expected YYYY-MM-DD"
    );
    let y: u32 = parts[0].parse()?;
    let m: u32 = parts[1].parse()?;
    let d: u32 = parts[2].parse()?;
    let days = match m {
        2 if y % 400 == 0 || (y % 4 == 0 && y % 100 != 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => 0,
    };
    ensure!(y > 0 && d > 0 && d <= days, "Invalid calendar date");
    Ok(())
}

fn read(path: &Path, fields: Fields) -> Result<Row> {
    ensure!(
        path.symlink_metadata()?.is_file(),
        "Expected a regular file"
    );
    let mut s = String::new();
    fs::File::open(path)?.take(65537).read_to_string(&mut s)?;
    ensure!(s.len() <= 65536, "Invoice exceeds 64 KiB");
    let mut price = None;
    let mut tax = None;
    let mut date = None;
    for line in s
        .trim_start_matches('\u{feff}')
        .lines()
        .filter(|l| !l.trim().is_empty())
    {
        let (k, v) = line.split_once(':').context("Expected field: value")?;
        let v = v.trim();
        match k.trim().to_ascii_lowercase().as_str() {
            "price" if price.is_none() => price = Some(cents(v)?),
            "tax" if tax.is_none() => tax = Some(cents(v)?),
            "date" if date.is_none() => {
                check_date(v)?;
                date = Some(v.to_string())
            }
            _ => bail!("Unknown or duplicate field {k}"),
        }
    }
    Ok(Row {
        price: price.context("Missing price")?,
        tax: if fields.tax {
            Some(tax.context("Missing tax")?)
        } else {
            None
        },
        date: fields
            .date
            .then(|| date.unwrap_or_else(|| "Missing".into())),
    })
}

impl Report {
    pub fn new(folder: &Path) -> Result<Self> {
        let folder = folder.canonicalize()?;
        let mut files = vec![];
        for entry in fs::read_dir(&folder)? {
            let entry = entry?;
            let path = entry.path();
            if !path
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("txt"))
            {
                continue;
            }
            ensure!(
                entry.file_type()?.is_file(),
                "Expected a regular file: {}",
                path.display()
            );
            let file = entry
                .file_name()
                .into_string()
                .map_err(|_| anyhow::anyhow!("Non-Unicode filename"))?;
            files.push(Invoice { file, row: None });
            ensure!(files.len() <= 1000, "Maximum 1000 invoices per report");
        }
        files.sort_by(|a, b| a.file.cmp(&b.file));
        ensure!(
            !files.is_empty(),
            "No .txt invoices found in {}",
            folder.display()
        );
        Ok(Self {
            folder,
            files,
            fields: Fields::default(),
            pending: None,
        })
    }

    fn covered(&self, row: &Row) -> bool {
        (!self.fields.tax || row.tax.is_some()) && (!self.fields.date || row.date.is_some())
    }

    pub fn remaining(&self) -> usize {
        self.files
            .iter()
            .filter(|i| !i.row.as_ref().is_some_and(|r| self.covered(r)))
            .count()
    }

    pub fn coverage(&self) -> String {
        let rows: Vec<_> = self.files.iter().filter_map(|i| i.row.as_ref()).collect();
        let mut s = format!(
            "{} invoices | prices {} | remaining {}",
            self.files.len(),
            rows.len(),
            self.remaining()
        );
        if self.fields.tax {
            s += &format!(
                " | tax checked {}",
                rows.iter().filter(|r| r.tax.is_some()).count()
            )
        }
        if self.fields.date {
            s += &format!(
                " | dates checked {} ({} missing)",
                rows.iter().filter(|r| r.date.is_some()).count(),
                rows.iter()
                    .filter(|r| r.date.as_deref() == Some("Missing"))
                    .count()
            )
        }
        s
    }

    pub fn status(&self) -> String {
        let mut s = self.coverage();
        if let Some(p) = &self.pending {
            s += &format!(" | uncertain save {}. Use reconcile", p.display())
        } else if self.remaining() == 0 {
            s += " | ready to save"
        }
        s
    }

    pub fn step(&mut self) -> Result<String> {
        ensure!(self.pending.is_none(), "Resolve the uncertain save first");
        let n = self
            .files
            .iter()
            .position(|i| !i.row.as_ref().is_some_and(|r| self.covered(r)))
            .context("Review complete. Use save")?;
        let item = &mut self.files[n];
        let row = read(&self.folder.join(&item.file), self.fields)
            .with_context(|| format!("Check {}", item.file))?;
        item.row = Some(row);
        Ok(format!(
            "Checked {} | {}",
            self.files[n].file,
            self.status()
        ))
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(self.remaining() == 0, "Review incomplete. Use run");
        let current = Self::new(&self.folder)?;
        ensure!(
            current
                .files
                .iter()
                .map(|i| &i.file)
                .eq(self.files.iter().map(|i| &i.file)),
            "Input list changed. Start a new report to confirm scope"
        );
        for i in &self.files {
            let now = read(&self.folder.join(&i.file), self.fields)
                .with_context(|| format!("Check {}", i.file))?;
            ensure!(
                Some(&now) == i.row.as_ref(),
                "{} changed. Use recheck",
                i.file
            );
        }
        Ok(())
    }

    pub fn reset(&mut self) {
        for i in &mut self.files {
            i.row = None
        }
    }

    fn table(&self) -> Result<Vec<Vec<Data>>> {
        let mut head = vec![label("Invoice"), label("Price")];
        if self.fields.tax {
            head.extend([label("Tax"), label("Total")])
        }
        if self.fields.date {
            head.push(label("Date"))
        }
        let mut table = vec![head];
        let (mut base, mut taxes) = (0, 0);
        for i in &self.files {
            let r = i.row.as_ref().context("Incomplete invoice")?;
            let mut cells = vec![label(&i.file), amount(r.price)];
            base += r.price;
            if self.fields.tax {
                let tax = r.tax.context("Tax not checked")?;
                taxes += tax;
                cells.extend([amount(tax), amount(tax + r.price)]);
            }
            if self.fields.date {
                cells.push(label(r.date.as_deref().context("Date not checked")?))
            }
            table.push(cells);
        }
        let mut totals = vec![label("Totals"), amount(base)];
        if self.fields.tax {
            totals.extend([amount(taxes), amount(base + taxes)])
        }
        if self.fields.date {
            totals.push(Data::Empty)
        }
        table.push(totals);
        Ok(table)
    }

    pub fn publish(&self, path: &Path) -> Result<()> {
        let table = self.table()?;
        let mut book = Workbook::new();
        let sheet = book.add_worksheet();
        sheet.set_name("Invoices")?.set_freeze_panes(1, 1)?;
        let header = Format::new()
            .set_bold()
            .set_background_color(Color::RGB(0x14364B))
            .set_font_color(Color::White);
        let money = Format::new().set_num_format("#,##0.00");
        let total = money
            .clone()
            .set_bold()
            .set_background_color(Color::RGB(0xD6F2E9));
        for (r, row) in table.iter().enumerate() {
            for (c, cell) in row.iter().enumerate() {
                let fmt = if r == 0 {
                    &header
                } else if r == table.len() - 1 {
                    &total
                } else {
                    &money
                };
                match cell {
                    Data::String(s) => {
                        sheet.write_string_with_format(r as u32, c as u16, s, fmt)?;
                    }
                    Data::Float(v) => {
                        sheet.write_number_with_format(r as u32, c as u16, *v, fmt)?;
                    }
                    _ => {}
                }
            }
        }
        sheet.autofit();
        for c in 1..table[0].len() {
            sheet.set_column_width(c as u16, 19)?;
        }
        let mut tmp = NamedTempFile::new_in(path.parent().context("Output folder missing")?)?;
        tmp.write_all(&book.save_to_buffer()?)?;
        tmp.as_file().sync_all()?;
        self.verify(tmp.path())?;
        self.validate()?;
        tmp.persist_noclobber(path)?;
        Ok(())
    }

    pub fn verify(&self, path: &Path) -> Result<()> {
        let mut book: Xlsx<_> = calamine::open_workbook(path)?;
        ensure!(
            book.sheet_names() == ["Invoices"],
            "Unexpected workbook sheets"
        );
        let sheet = book.worksheet_range("Invoices")?;
        let expected = self.table()?;
        ensure!(
            sheet.start() == Some((0, 0))
                && sheet.height() == expected.len()
                && sheet.width() == expected[0].len(),
            "Wrong workbook dimensions"
        );
        for (r, (actual, wanted)) in sheet.rows().zip(expected).enumerate() {
            for (a, b) in actual.iter().zip(wanted) {
                let matches = match (a, &b) {
                    (Data::Float(x), Data::Float(y)) => (x - y).abs() < 0.001,
                    (Data::Int(x), Data::Float(y)) => (*x as f64 - y).abs() < 0.001,
                    _ => a == &b,
                };
                ensure!(matches, "Workbook mismatch on row {}", r + 1);
            }
        }
        Ok(())
    }
}
fn label(s: &str) -> Data {
    Data::String(s.to_owned())
}
fn amount(n: i64) -> Data {
    Data::Float(n as f64 / 100.0)
}

pub fn fixture(folder: &Path) -> Result<()> {
    fs::create_dir(folder)?;
    for n in 1..=12 {
        let date = if n == 7 {
            String::new()
        } else {
            format!("Date: 2026-01-{n:02}\n")
        };
        fs::write(
            folder.join(format!("{n:02}.txt")),
            format!("Price: {}\nTax: {}\n{date}", n * 100, n * 10),
        )?;
    }
    Ok(())
}
