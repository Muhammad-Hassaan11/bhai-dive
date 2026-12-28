//! What Bhai knows how to do, and what its owner and its own finished work taught it.
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

/// Sections are `## name | words that call for it`, with `*` for always.
const MANUAL: &str = include_str!("manual.md");
const LESSONS: usize = 30;
const KEPT: usize = 40;

fn calls_for(rule: &str, place: &str) -> bool {
    let has = |w: &str| place.split(|c: char| !c.is_alphanumeric()).any(|p| p == w);
    // Quoted phrases match anywhere, single words match whole words only.
    rule.trim() == "*"
        || rule.split('"').enumerate().any(|(i, part)| {
            if i % 2 == 1 { place.contains(part) } else { part.split_whitespace().any(has) }
        })
}

/// The parts of the manual for this window and this step. A small model reads only what it needs.
pub fn pages(place: &str) -> String {
    let place = place.to_lowercase();
    MANUAL
        .split("## ")
        .filter_map(|s| {
            let (head, body) = s.split_once('\n')?;
            let (name, rule) = head.split_once('|')?;
            calls_for(rule, &place).then(|| format!("{}\n{}\n", name.trim().to_uppercase(), body.trim()))
        })
        .collect()
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Learned {
    /// Written by the owner, word for word.
    pub lessons: Vec<String>,
    /// Finished goals and the steps that worked.
    pub worked: Vec<(String, Vec<String>)>,
    /// What the owner gave for filling forms, such as "phone 0300...". Only used for forms.
    pub details: Vec<String>,
}

impl Learned {
    pub fn load(dir: &Path) -> Result<Self> {
        let path = dir.join("learned.json");
        if !path.try_exists()? {
            return Ok(Self::default());
        }
        serde_json::from_slice(&fs::read(path)?).context("Unreadable learned.json")
    }

    fn save(&self, dir: &Path) -> Result<()> {
        // Written beside and swapped in, so a crash cannot leave half a file.
        let part = dir.join("learned.part");
        fs::write(&part, serde_json::to_vec_pretty(self)?)?;
        Ok(fs::rename(part, dir.join("learned.json"))?)
    }

    pub fn teach(dir: &Path, lesson: &str) -> Result<()> {
        let lesson = lesson.trim();
        ensure!((3..=300).contains(&lesson.chars().count()), "Tell me the lesson in one or two sentences");
        let mut all = Self::load(dir)?;
        all.lessons.retain(|l| !l.eq_ignore_ascii_case(lesson));
        ensure!(all.lessons.len() < LESSONS, "I already hold {LESSONS} lessons. Type “forget” and part of an old one first");
        all.lessons.push(lesson.into());
        all.save(dir)
    }

    pub fn add_detail(dir: &Path, detail: &str) -> Result<()> {
        let detail = detail.trim();
        ensure!((3..=300).contains(&detail.chars().count()), "Give it like this: meri detail: phone 0300 1234567");
        let low = detail.to_lowercase();
        let secret = low.split(|c: char| !c.is_alphanumeric()).any(|w| matches!(w, "password" | "passcode" | "pin" | "otp" | "cvv" | "cvc"));
        // Card numbers have 14 to 19 digits. A CNIC has 13.
        let digits = low.replace([' ', '-'], "").split(|c: char| !c.is_ascii_digit()).map(str::len).max().unwrap_or(0);
        ensure!(!secret && digits < 14, "I do not keep passwords, codes or card numbers");
        let mut all = Self::load(dir)?;
        all.details.retain(|d| !d.eq_ignore_ascii_case(detail));
        ensure!(all.details.len() < LESSONS, "I already hold {LESSONS} details. Type “forget” and part of an old one first");
        all.details.push(detail.into());
        all.save(dir)
    }

    /// The owner's details, but only when this is about a form.
    pub fn details_page(&self, place: &str) -> String {
        const FORMS: &str = "form forms register registration application apply bharo bhar bharna details \"sign up\" \"fill in\" \"fill out\"";
        if self.details.is_empty() || !calls_for(FORMS, &place.to_lowercase()) {
            return String::new();
        }
        format!("THE OWNER'S OWN DETAILS, for forms the goal asks you to fill. Use nothing else about them\n- {}\n", self.details.join("\n- "))
    }

    /// Drops the lessons that contain these words and returns them.
    pub fn forget(dir: &Path, words: &str) -> Result<Vec<String>> {
        let words = words.trim().to_lowercase();
        ensure!(words.chars().count() >= 3, "Which lesson should I forget?");
        let mut all = Self::load(dir)?;
        let (gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut all.lessons).into_iter().partition(|l| l.to_lowercase().contains(&words));
        let (own, details): (Vec<_>, Vec<_>) = std::mem::take(&mut all.details).into_iter().partition(|l| l.to_lowercase().contains(&words));
        let gone = [gone, own].concat();
        all.details = details;
        ensure!(!gone.is_empty(), "No lesson contains “{words}”");
        all.lessons = kept;
        all.save(dir)?;
        Ok(gone)
    }

    pub fn remember(dir: &Path, goal: &str, steps: &[String]) -> Result<()> {
        if steps.is_empty() {
            return Ok(());
        }
        let mut all = Self::load(dir)?;
        all.worked.retain(|w| w.0 != goal);
        // What was typed may be private and belongs to that one time.
        let steps = steps.iter().take(20).map(|s| if s.starts_with("Type “") { "Type the text".into() } else { s.clone() });
        all.worked.push((goal.into(), steps.collect()));
        if all.worked.len() > KEPT {
            all.worked.remove(0);
        }
        all.save(dir)
    }

    /// Steps that worked for the most similar goal, if one is close enough to help.
    fn similar(&self, goal: &str) -> Option<&(String, Vec<String>)> {
        let words = |s: &str| -> std::collections::HashSet<String> {
            s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() > 3).map(String::from).collect()
        };
        let new = words(goal);
        self.worked
            .iter()
            .map(|w| {
                let old = words(&w.0);
                let shared = old.intersection(&new).count() as f32;
                (shared / old.len().max(new.len()).max(1) as f32, w)
            })
            .filter(|(score, _)| *score >= 0.4)
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, w)| w)
    }

    pub fn page(&self, goal: &str) -> String {
        let mut s = String::new();
        if !self.lessons.is_empty() {
            s += "THE OWNER TAUGHT YOU. Follow these\n";
            for l in &self.lessons {
                s += &format!("- {l}\n");
            }
        }
        if let Some((old, steps)) = self.similar(goal) {
            s += &format!("LAST TIME (a hint, not done yet this time). For {old:?} this worked: {}\n", steps.join("; "));
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_pages_for_this_app_are_given() {
        let chrome = pages("New Tab - Google Chrome chrome Search Google for prices");
        assert!(chrome.contains("KEYBOARD") && chrome.contains("BROWSER") && !chrome.contains("EXCEL") && !chrome.contains("FORMS"));
        let excel = pages("Book1 - Excel EXCEL Put the total in B9");
        assert!(excel.contains("EXCEL") && !excel.contains("BROWSER") && !excel.contains("TERMINAL"));
        assert!(pages("Save As notepad").contains("SAVE WINDOW"));
        assert!(!pages("password explained chrome").contains("WORD\n"), "part of a word is not a match");
        for app in ["youtube", "winword", "powerpnt", "explorer", "blender", "whatsapp", "snippingtool", "windowsterminal"] {
            assert!(pages(app).len() > pages("nothing").len(), "{app}");
        }
        assert!(pages("chrome").len() < 5000, "short enough for a small model");
    }

    #[test]
    fn lessons_last_and_can_be_forgotten() {
        let dir = tempfile::tempdir().unwrap();
        Learned::teach(dir.path(), "Hamesha Hassaan profile use karo").unwrap();
        Learned::teach(dir.path(), "Files Desktop par save karo").unwrap();
        assert!(Learned::load(dir.path()).unwrap().page("x").contains("Hassaan profile"));
        assert_eq!(Learned::forget(dir.path(), "hassaan").unwrap().len(), 1);
        assert!(Learned::forget(dir.path(), "hassaan").is_err());
        assert_eq!(Learned::load(dir.path()).unwrap().lessons.len(), 1);
    }

    #[test]
    fn a_similar_goal_gets_the_old_way_and_typed_text_is_not_kept() {
        let dir = tempfile::tempdir().unwrap();
        Learned::remember(dir.path(), "Search Google for cement prices in Karachi", &["Open Google Chrome".into(), "Type “my secret”".into()]).unwrap();
        let l = Learned::load(dir.path()).unwrap();
        let page = l.page("Search Google for steel prices in Karachi");
        assert!(page.contains("Open Google Chrome") && !page.contains("secret"));
        assert!(l.page("Write a letter in Word").is_empty());
    }

    #[test]
    fn details_are_only_used_for_forms_and_never_hold_secrets() {
        let dir = tempfile::tempdir().unwrap();
        Learned::add_detail(dir.path(), "phone 0300 1234567").unwrap();
        Learned::add_detail(dir.path(), "CNIC 12345-1234567-1").unwrap();
        for bad in ["password abc", "card 4111 1111 1111 1111", "PIN: 1234"] {
            assert!(Learned::add_detail(dir.path(), bad).is_err(), "{bad}");
        }
        let l = Learned::load(dir.path()).unwrap();
        assert!(l.details_page("Job application - Chrome").contains("0300") && l.details_page("Sales - Excel").is_empty());
        assert_eq!(Learned::forget(dir.path(), "phone").unwrap(), ["phone 0300 1234567"]);
        assert_eq!(Learned::load(dir.path()).unwrap().details.len(), 1);
    }
}
