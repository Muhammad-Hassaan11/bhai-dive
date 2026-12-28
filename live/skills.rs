//! Skills the owner adds: one text file each in the skills folder. A file may start with
//! "words: invoice, bill", which says when it is needed. Without that its name does. They are the
//! owner's own guidance, and the gate still asks before anything risky.
use anyhow::{ensure, Context, Result};
use std::{fs, path::{Path, PathBuf}};

/// A skill longer than this would crowd out the screen.
const LONGEST: usize = 6000;
const AT_ONCE: usize = 4;

/// Skills that come with Bhai. A file of the owner with the same name takes the place of one.
const BUILT_IN: &[(&str, &str)] = &[
    ("blender", include_str!("skills/blender.md")),
    ("chrome", include_str!("skills/chrome.md")),
    ("clean-data", include_str!("skills/clean-data.md")),
    ("competitor-research", include_str!("skills/competitor-research.md")),
    ("document-analysis", include_str!("skills/document-analysis.md")),
    ("download-page", include_str!("skills/download-page.md")),
    ("email", include_str!("skills/email.md")),
    ("excel", include_str!("skills/excel.md")),
    ("export", include_str!("skills/export.md")),
    ("forms", include_str!("skills/forms.md")),
    ("graphs", include_str!("skills/graphs.md")),
    ("humanize", include_str!("skills/humanize.md")),
    ("keyword-research", include_str!("skills/keyword-research.md")),
    ("organize-files", include_str!("skills/organize-files.md")),
    ("powerpoint", include_str!("skills/powerpoint.md")),
    ("prompt-enhance", include_str!("skills/prompt-enhance.md")),
    ("research", include_str!("skills/research.md")),
    ("word-report", include_str!("skills/word-report.md")),
    ("writing", include_str!("skills/writing.md")),
    ("youtube-research", include_str!("skills/youtube-research.md")),
];

pub struct Skill {
    pub name: String,
    words: Vec<String>,
    text: String,
    own: bool,
}

pub fn folder(dir: &Path) -> Result<PathBuf> {
    let f = dir.join("skills");
    fs::create_dir_all(&f)?;
    Ok(f)
}

fn words_of(text: &str) -> Vec<String> {
    text.split([',', '،']).map(plain).filter(|w| w.trim().chars().count() >= 2).collect()
}

/// Lowercase words with one space around each, so "bill" is not found in "billing".
fn plain(text: &str) -> String {
    format!(" {} ", text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "))
}

fn parse(name: &str, all: &str, own: bool) -> Option<Skill> {
    let all = all.trim_start_matches('\u{feff}').trim();
    let (first, rest) = all.split_once('\n').unwrap_or((all, ""));
    let (words, text) = match first.trim().to_lowercase().strip_prefix("words:") {
        Some(w) => (words_of(w), rest),
        None => (words_of(name), all),
    };
    let text: String = text.trim().chars().take(LONGEST).collect();
    (!text.is_empty() && !words.is_empty()).then(|| Skill { name: name.into(), words, text, own })
}

fn read(path: &Path) -> Option<Skill> {
    let ending = path.extension()?.to_str()?.to_lowercase();
    if !matches!(ending.as_str(), "md" | "txt") {
        return None;
    }
    let name = path.file_stem()?.to_str()?;
    parse(name, &String::from_utf8_lossy(&fs::read(path).ok()?), true)
}

/// The owner's skills first, then the built in ones they have not replaced.
pub fn all(dir: &Path) -> Vec<Skill> {
    let mut found: Vec<_> = fs::read_dir(dir.join("skills")).into_iter().flatten().flatten().filter_map(|f| read(&f.path())).collect();
    found.sort_by_key(|s| s.name.to_lowercase());
    for (name, text) in BUILT_IN {
        if !found.iter().any(|s| s.own && s.name.eq_ignore_ascii_case(name)) {
            found.extend(parse(name, text, false));
        }
    }
    found
}

/// The skills this goal, step or window calls for. The step being worked on counts most, so a
/// goal with research, a table and slides gets the right one at each point.
pub fn pages(dir: &Path, now: &str, rest: &str) -> (Vec<String>, String) {
    let (now, rest) = (plain(now), plain(rest));
    let mut fit: Vec<_> = all(dir).into_iter().filter_map(|s| {
        let hits = |place: &str| s.words.iter().filter(|w| place.contains(*w)).count();
        let score = hits(&now) * 3 + hits(&rest);
        (score > 0).then_some((s.own, score, s))
    }).collect();
    // A stable sort keeps the owner's skills ahead.
    fit.sort_by_key(|f| std::cmp::Reverse((f.0, f.1)));
    let mut names = vec![];
    let mut text = String::new();
    for (own, _, s) in fit.into_iter().take(AT_ONCE) {
        let from = if own { " FROM THE OWNER" } else { "" };
        text += &format!("SKILL{from}: {}. Follow it for this work\n{}\n", s.name, s.text);
        names.push(s.name);
    }
    (names, text)
}

/// Puts copies of the built in skills beside the owner's, to read and to change.
pub fn show(dir: &Path) -> Result<PathBuf> {
    let f = folder(dir)?;
    let copies = f.join("built in");
    fs::create_dir_all(&copies)?;
    for (name, text) in BUILT_IN {
        fs::write(copies.join(format!("{name}.md")), text)?;
    }
    fs::write(copies.join("READ ME.txt"), "These are copies. To change a skill, copy its file one folder up and edit it there. Yours is then used instead.\n")?;
    Ok(f)
}

/// "invoice: first step; second step" becomes a file the owner can edit.
pub fn add(dir: &Path, text: &str) -> Result<String> {
    let (name, steps) = text.split_once(':').context("Write it like this: skill banao: invoice: pehla step; doosra step")?;
    let name: String = name.trim().chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { ' ' }).collect();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    ensure!((2..=40).contains(&name.chars().count()), "Give the skill a short name");
    let steps: Vec<_> = steps.split(';').map(str::trim).filter(|s| !s.is_empty()).map(|s| format!("- {s}")).collect();
    ensure!(!steps.is_empty(), "Say what to do, with ; between the steps");
    let path = folder(dir)?.join(format!("skill {name}.md"));
    ensure!(!path.exists(), "There is already a skill called {name}. Change its file in the skills folder");
    fs::write(path, format!("words: {name}\n{}\n", steps.join("\n")))?;
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_skill_is_used_only_where_it_is_needed() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(all(dir.path()).len(), BUILT_IN.len());
        add(dir.path(), "bill: Excel kholo; shop ka naam A1 mein likho").unwrap();
        assert!(add(dir.path(), "bill: kuch aur").is_err(), "an old skill is never overwritten");
        assert!(add(dir.path(), "bill").is_err() && add(dir.path(), "..\\..: x").is_err());
        fs::write(dir.path().join("skills/Weekly.txt"), "Words: weekly report, hafta\nSort by date").unwrap();
        fs::write(dir.path().join("skills/photo.png"), "x").unwrap();
        assert_eq!(all(dir.path()).len(), BUILT_IN.len() + 2);
        let (names, text) = pages(dir.path(), "", "Ali ka bill banao");
        assert_eq!(names, ["skill bill"]);
        assert!(text.contains("- shop ka naam A1 mein likho"));
        assert!(pages(dir.path(), "", "billing page").0.is_empty());
        assert_eq!(pages(dir.path(), "", "Make the Weekly-report").0[0], "Weekly");
    }

    #[test]
    fn built_in_skills_come_when_called_and_can_be_replaced() {
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in BUILT_IN {
            assert!(text.starts_with("words: ") && text.len() < LONGEST, "{name}");
        }
        for (goal, name) in [
            ("Blender mein gaari banao", "blender"), ("Excel mein hisaab banao", "excel"), ("sales ka graph banao", "graphs"),
            ("5 slides ki presentation banao", "powerpoint"), ("is pdf ko samjhao", "document-analysis"), ("ye form bharo", "forms"),
            ("solar panels par research karo", "research"), ("YouTube par videos dhoondo", "youtube-research"), ("ye page download karo", "download-page"),
            ("mobile shop ke keywords nikalo", "keyword-research"), ("boss ko email likho", "writing"), ("is text ko humanize karo", "humanize"),
            ("Downloads folder ko tarteeb do", "organize-files"), ("is sheet ki safai karo", "clean-data"), ("meri unread emails ka khulasa do", "email"),
            ("ye prompt enhance karo: logo banao", "prompt-enhance"),
            ("meri mobile shop ke competitors dekho, Excel mein table banao", "competitor-research"),
            ("Word ki file ka pdf banao", "export"), ("is presentation ko export karo", "export"), ("Excel sheet ko CSV mein save karo", "export"),
            ("Chrome mein ye website kholo", "chrome"), ("Word mein proposal banao", "word-report"),
        ] {
            assert!(pages(dir.path(), "", goal).0.contains(&name.to_string()), "{goal}");
        }
        assert!(pages(dir.path(), "", "Notepad kholo").0.is_empty());
        let goal = "Research solar, phir Excel mein graph, phir slides aur email likho";
        // Chrome is in front for most work, and must not push the fitting skill out.
        assert!(pages(dir.path(), "", "keywords nikalo New Tab - Google Chrome chrome").0.contains(&"keyword-research".to_string()));
        assert_eq!(pages(dir.path(), "Make the slides in PowerPoint", goal).0[0], "powerpoint");
        fs::write(folder(dir.path()).unwrap().join("Excel.md"), "words: excel\nMera tareeqa").unwrap();
        let (names, text) = pages(dir.path(), "", "excel kholo");
        assert_eq!(names, ["Excel"]);
        assert!(text.contains("Mera tareeqa"));
        let f = show(dir.path()).unwrap();
        assert!(f.join("built in/excel.md").exists() && all(dir.path()).len() == BUILT_IN.len());
    }
}
