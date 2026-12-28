//! What is on the open Excel sheet, asked from Excel itself in a few calls. Reading its cells one
//! by one through the screen reader froze Excel when a zoomed out sheet showed thousands of them.
//! This only reads. Everything that changes a sheet goes through the mouse and keyboard.

use windows::{
    core::{w, Interface, GUID, HSTRING, PCWSTR},
    Win32::{
        Foundation::HWND,
        System::{
            Com::{IDispatch, DISPATCH_FLAGS, DISPPARAMS},
            Ole::{SafeArrayGetElement, SafeArrayGetUBound},
            Variant::{VariantClear, VARIANT, VT_ARRAY, VT_BOOL, VT_BSTR, VT_DISPATCH, VT_I4, VT_R8, VT_VARIANT},
        },
        UI::{Accessibility::AccessibleObjectFromWindow, WindowsAndMessaging::{FindWindowExW, IsHungAppWindow}},
    },
};

/// More cells than this are not read at once.
const MOST: usize = 30_000;

#[derive(Clone, Debug, Default)]
pub struct Sheet {
    pub name: String,
    /// Where the used cells start, counted from 1.
    top: usize,
    left: usize,
    rows: Vec<Vec<String>>,
    /// Kind and the cell under the top left corner of each chart.
    pub charts: Vec<(String, String)>,
    pub chart_selected: bool,
    /// The cell that has the cursor.
    pub active: String,
}

struct Value(VARIANT);

impl Drop for Value {
    fn drop(&mut self) {
        let _ = unsafe { VariantClear(&mut self.0) };
    }
}

impl Value {
    fn object(&self) -> Option<IDispatch> {
        unsafe {
            let v = &self.0.Anonymous.Anonymous;
            if v.vt == VT_DISPATCH { (*v.Anonymous.pdispVal).clone() } else { None }
        }
    }

    fn number(&self) -> Option<f64> {
        unsafe {
            let v = &self.0.Anonymous.Anonymous;
            match v.vt {
                VT_I4 => Some(v.Anonymous.lVal as f64),
                VT_R8 => Some(v.Anonymous.dblVal),
                _ => None,
            }
        }
    }

    fn text(&self) -> String {
        unsafe {
            let v = &self.0.Anonymous.Anonymous;
            if v.vt == VT_BSTR {
                return String::from_utf16_lossy(&v.Anonymous.bstrVal);
            }
            if v.vt == VT_BOOL {
                return if v.Anonymous.boolVal.as_bool() { "TRUE" } else { "FALSE" }.into();
            }
        }
        match self.number() {
            // Value2 gives errors such as #NAME? as large negative whole numbers.
            Some(n) if n < -2_146_826_000. => "#ERROR".into(),
            Some(n) => format!("{}", (n * 1e6).round() / 1e6),
            None => String::new(),
        }
    }
}

/// Reads one property, or calls a method that only gives something back.
fn get(from: &IDispatch, name: &str, index: Option<i32>) -> Option<Value> {
    unsafe {
        let wide = HSTRING::from(name);
        let mut id = 0;
        from.GetIDsOfNames(&GUID::zeroed(), &PCWSTR(wide.as_ptr()), 1, 0, &mut id).ok()?;
        let mut argument = index.map(VARIANT::from);
        let parameters = DISPPARAMS {
            rgvarg: argument.as_mut().map_or(std::ptr::null_mut(), |a| a),
            cArgs: argument.is_some() as u32,
            ..Default::default()
        };
        let mut out = Value(VARIANT::default());
        // 1 is a method and 2 is a property.
        from.Invoke(id, &GUID::zeroed(), 0, DISPATCH_FLAGS(3), &parameters, Some(&mut out.0), None, None).ok()?;
        Some(out)
    }
}

fn object(from: &IDispatch, name: &str) -> Option<IDispatch> {
    get(from, name, None)?.object()
}

fn count(from: &IDispatch, name: &str) -> Option<usize> {
    get(from, name, None)?.number().map(|n| n as usize)
}

/// The view of exactly this Excel window. None while a cell is being edited or a box is open.
fn view(handle: isize) -> Option<IDispatch> {
    unsafe {
        let main = HWND(handle as *mut _);
        if IsHungAppWindow(main).as_bool() {
            return None;
        }
        let desk = FindWindowExW(Some(main), None, w!("XLDESK"), None).ok()?;
        let grid = FindWindowExW(Some(desk), None, w!("EXCEL7"), None).ok()?;
        let mut raw = std::ptr::null_mut();
        // OBJID_NATIVEOM
        AccessibleObjectFromWindow(grid, 0xFFFF_FFF0, &IDispatch::IID, &mut raw).ok()?;
        (!raw.is_null()).then(|| IDispatch::from_raw(raw))
    }
}

fn cells(range: &IDispatch, height: usize, width: usize) -> Option<Vec<Vec<String>>> {
    let all = get(range, "Value2", None)?;
    unsafe {
        let v = &all.0.Anonymous.Anonymous;
        if v.vt.0 != VT_ARRAY.0 | VT_VARIANT.0 {
            return Some(vec![vec![all.text()]]);
        }
        let array = v.Anonymous.parray;
        let (h, w) = (SafeArrayGetUBound(array, 1).ok()? as usize, SafeArrayGetUBound(array, 2).ok()? as usize);
        (1..=h.min(height)).map(|r| {
            (1..=w.min(width)).map(|c| {
                let mut one = Value(VARIANT::default());
                SafeArrayGetElement(array, [r as i32, c as i32].as_ptr(), &mut one.0 as *mut _ as *mut _).ok()?;
                Some(one.text())
            }).collect()
        }).collect()
    }
}

pub fn read(handle: isize) -> Option<Sheet> {
    let window = view(handle)?;
    let app = object(&window, "Application")?;
    let sheet = object(&window, "ActiveSheet")?;
    let active = object(&window, "ActiveCell").and_then(|c| Some(get(&c, "Address", None)?.text().replace('$', ""))).unwrap_or_default();
    let mut s = Sheet { active, name: get(&sheet, "Name", None)?.text(), chart_selected: object(&app, "ActiveChart").is_some(), ..Default::default() };
    if let Some(charts) = object(&sheet, "ChartObjects") {
        for i in 1..=count(&charts, "Count").unwrap_or(0).min(40) {
            let Some(one) = get(&charts, "Item", Some(i as i32)).and_then(|c| c.object()) else { continue };
            let kind = object(&one, "Chart").and_then(|c| get(&c, "ChartType", None)?.number()).unwrap_or(0.);
            let at = object(&one, "TopLeftCell").and_then(|c| Some(get(&c, "Address", None)?.text())).unwrap_or_default();
            s.charts.push((kind_name(kind as i32).into(), at.replace('$', "")));
        }
    }
    // A chart sheet has no cells.
    let Some(mut range) = object(&sheet, "UsedRange") else { return Some(s) };
    let size = |r: &IDispatch| Some((count(&object(r, "Rows")?, "Count")?, count(&object(r, "Columns")?, "Count")?));
    let (mut h, mut w) = size(&range)?;
    if h * w > MOST {
        range = object(&window, "VisibleRange")?;
        (h, w) = size(&range)?;
        if h * w > MOST {
            return Some(s);
        }
    }
    (s.top, s.left) = (count(&range, "Row")?, count(&range, "Column")?);
    s.rows = cells(&range, h, w)?;
    Some(s)
}

fn kind_name(kind: i32) -> &'static str {
    match kind {
        5 | 69 | -4102 => "pie",
        -4120 | 80 => "doughnut",
        51..=56 | -4100 => "column",
        57..=62 => "bar",
        4 | 63..=67 | -4101 => "line",
        1 | 76..=79 | -4098 => "area",
        -4169 | 72..=75 => "scatter",
        118 => "histogram",
        _ => "other",
    }
}

fn letters(mut column: usize) -> String {
    let mut name = String::new();
    while column > 0 {
        column -= 1;
        name.insert(0, (b'A' + (column % 26) as u8) as char);
        column /= 26;
    }
    name
}

/// Column and row of a cell such as B7, counted from 1.
fn place(cell: &str) -> Option<(usize, usize)> {
    let split = cell.find(|c: char| c.is_ascii_digit())?;
    let column = cell[..split].bytes().try_fold(0usize, |n, b| b.is_ascii_alphabetic().then(|| n * 26 + (b.to_ascii_uppercase() - b'A') as usize + 1))?;
    Some((column, cell[split..].parse().ok()?))
}

impl Sheet {
    pub fn cell(&self, cell: &str) -> &str {
        place(cell)
            .and_then(|(c, r)| self.rows.get(r.checked_sub(self.top)?)?.get(c.checked_sub(self.left)?))
            .map_or("", String::as_str)
    }

    /// True when every part of a quote such as "A1 = Name ... M1 = Grade" is really on the sheet.
    pub fn agrees(&self, quote: &str) -> bool {
        let quote = quote.replace("...", "\n").replace(['…', ';', ','], "\n");
        let pieces: Vec<&str> = quote.lines().map(|p| p.trim().trim_matches(['"', '“', '”', '.'])).filter(|p| !p.is_empty()).collect();
        !pieces.is_empty() && pieces.iter().all(|p| {
            p.split_once('=').is_some_and(|(cell, value)| {
                let is = self.cell(cell.trim());
                !is.is_empty() && is.trim().eq_ignore_ascii_case(value.trim())
            })
        })
    }

    /// The sheet in words. Long tables show their first and last rows and how full they are.
    pub fn describe(&self) -> String {
        let mut s = format!("Sheet {}\n", self.name);
        if !self.charts.is_empty() {
            let list: Vec<_> = self.charts.iter().map(|(k, at)| format!("{k} chart at {at}")).collect();
            s += &format!("Charts on this sheet: {}. {}\n", list.len(), list.join(", "));
        }
        let width = self.rows.first().map_or(0, Vec::len);
        let used = |c: usize| self.rows.iter().any(|r| r.get(c).is_some_and(|v| !v.is_empty()));
        let mut c = 0;
        while c < width {
            if !used(c) {
                c += 1;
                continue;
            }
            let end = (c..width).find(|c| !used(*c)).unwrap_or(width);
            s += &self.block(c, end);
            c = end;
        }
        s
    }

    fn block(&self, from: usize, to: usize) -> String {
        let filled: Vec<usize> = (0..self.rows.len()).filter(|r| self.rows[*r][from..to].iter().any(|v| !v.is_empty())).collect();
        let line = |r: usize| {
            let cells: Vec<_> = (from..to).filter(|c| !self.rows[r][*c].is_empty()).map(|c| {
                let value: String = self.rows[r][c].chars().take(60).collect();
                format!("{}{} = {value}", letters(self.left + c), self.top + r)
            }).collect();
            cells.join(", ") + "\n"
        };
        if filled.len() <= 45 {
            let all: String = filled.iter().map(|r| line(*r)).collect();
            if all.len() < 3000 || filled.len() < 9 {
                return all;
            }
        }
        let (first, last) = (filled[1], filled[filled.len() - 1]);
        let full = (first..=last).flat_map(|r| &self.rows[r][from..to]).filter(|v| !v.is_empty()).count();
        let mut s: String = filled[..5].iter().map(|r| line(*r)).collect();
        s += &format!(
            "Columns {} to {}, rows {} to {}: {} rows, {full} of {} cells filled\n",
            letters(self.left + from), letters(self.left + to - 1), self.top + first, self.top + last,
            last - first + 1, (last - first + 1) * (to - from)
        );
        s + &filled[filled.len() - 2..].iter().map(|r| line(*r)).collect::<String>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_table_is_told_in_a_few_lines() {
        let mut rows = vec![vec!["Roll No".to_string(), "Name".into(), String::new(), "Total".into(), "100".into()]];
        rows.extend((1..=100).map(|i| vec![i.to_string(), format!("Ali {i}"), String::new(), String::new(), String::new()]));
        rows[50][1].clear();
        let s = Sheet { name: "Sheet1".into(), top: 1, left: 1, rows, charts: vec![("pie".into(), "N1".into())], chart_selected: false, active: "A1".into() };
        let text = s.describe();
        assert!(text.contains("Charts on this sheet: 1. pie chart at N1") && text.contains("A1 = Roll No, B1 = Name\n"), "{text}");
        assert!(text.contains("rows 2 to 101: 100 rows, 199 of 200 cells filled"), "{text}");
        assert!(text.contains("B101 = Ali 100") && text.contains("D1 = Total, E1 = 100") && text.len() < 600, "{text}");
        assert_eq!((s.cell("B3"), s.cell("b51"), s.cell("Z9"), s.cell("A0")), ("Ali 2", "", "", ""));
        assert!(s.agrees("A1 = Roll No ... D1 = Total") && s.agrees("D1 = Total, E1 = 100, B50 = ali 49"));
        assert!(!s.agrees("A1 = Roll No ... D1 = Grade") && !s.agrees("") && !s.agrees("all done") && !s.agrees("Z9 = ") && !s.agrees("A1 = Roll No, all charts made"));
        assert_eq!((letters(1), letters(27), letters(702), place("AA10")), ("A".into(), "AA".into(), "ZZ".into(), Some((27, 10))));
    }
}
