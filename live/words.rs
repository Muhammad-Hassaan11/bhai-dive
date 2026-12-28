//! The owner's key words in English, Roman Urdu, Urdu and the Hindi script speech sometimes arrives in.
//! Only a whole sentence counts as a command, so "stop at the July invoice" stays an instruction.
use crate::agent::normalize;

pub const HELP: &str = "Key words: ruk jao · aage barho · kahan tak pohancha · cancel karo · naya goal: … · pehle ye karo: … · baad mein ye karo: … · yaad rakho: … · goals: … ; … · phir se karo · wapas karo · kya kya kiya · goal save karo: … · saved goal: … · meri detail: … · skill banao: … · skills In a goal: sirf … · … mat karna · done jab: …";

const STOP: &[&str] = &[
    "stop", "stop it", "stop now", "stop stop", "pause", "pause karo", "wait", "hold on", "bas", "bas bas", "bas karo", "bas kar do",
    "ruko", "ruko ruko", "ruk", "ruk ja", "ruk jao", "ruk jaao", "rukjao", "ruk jaiye", "roko", "rok do", "thehro", "thehr jao", "ek minute ruko",
    "رکو", "رک جاؤ", "روکو", "روک دو", "بس", "بس کرو", "ٹھہرو", "रुको", "रुक जाओ", "रोको", "बस", "बस करो",
];
const RESUME: &[&str] = &[
    "resume", "resume karo", "continue", "continue karo", "carry on", "go on", "keep going", "aage barho", "aage badho", "aage chalo",
    "jari rakho", "jaari rakho", "kaam jari rakho", "dobara chalao", "جاری رکھو", "آگے بڑھو", "आगे बढ़ो", "जारी रखो",
];
const CANCEL: &[&str] = &[
    "cancel", "cancel karo", "cancel kar do", "cancel this task", "cancel the goal", "cancel this goal", "goal cancel karo", "goal cancel kar do",
    "ye goal cancel karo", "yeh goal cancel karo", "goal khatam karo", "goal band karo", "goal chor do", "ye goal chor do", "yeh goal chor do",
    "کینسل کرو", "گول کینسل کرو", "कैंसल करो",
];
const STATUS: &[&str] = &[
    "status", "how far are you", "what are you doing", "kitna kaam hua", "kitna ho gaya", "kitna hogaya", "kitna reh gaya", "kitna baqi hai",
    "kahan tak pohancha", "kahan tak pohanche", "kahan tak hua", "kya kar rahe ho", "kya ho raha hai", "کتنا کام ہوا", "کیا کر رہے ہو", "کہاں تک پہنچے",
];
const HELPS: &[&str] = &["help", "madad", "key words", "keywords", "commands", "kya bolun", "مدد"];
const CALLS: &[&str] = &["hey bhai ", "ok bhai ", "okay bhai ", "acha bhai ", "suno bhai ", "bhai suno ", "bhai please ", "bhai ", "please ", "بھائی ", "भाई "];
const ENDS: &[&str] = &[" bhai", " please", " na", " yaar", " بھائی", " भाई"];

/// The sentence without calling Bhai's name or being polite.
fn bare(text: &str) -> String {
    let clean = normalize(&text.replace([',', '،', '!', '.', '।', '۔'], " "));
    let mut s = clean.as_str();
    while let Some(rest) = CALLS.iter().find_map(|c| s.strip_prefix(c)).or_else(|| ENDS.iter().find_map(|e| s.strip_suffix(e))) {
        s = rest.trim();
    }
    s.into()
}

pub fn is_stop(text: &str) -> bool {
    STOP.contains(&bare(text).as_str())
}

pub fn is_help(text: &str) -> bool {
    HELPS.contains(&bare(text).as_str())
}

/// What follows one of these openings, in the owner's own spelling. The opening needs its colon,
/// a comma or "ye karo", because "pehle wala file" speaks of a file and not of an order.
fn after<'a>(text: &'a str, openings: &[&str]) -> Option<&'a str> {
    let text = text.trim();
    let lower = text.to_lowercase();
    // Lowercasing keeps the length of everything these openings can match.
    let rest = openings.iter().find_map(|o| lower.strip_prefix(o)).and_then(|r| text.get(text.len().checked_sub(r.len())?..))?;
    let rest = rest.trim_start_matches([':', ',', '،', ' ', '-']).trim();
    (!rest.is_empty()).then_some(rest)
}

/// "goal save karo: name" keeps the goal that just finished.
pub fn keep_as(text: &str) -> Option<&str> {
    after(text, &["goal save karo:", "goal save karo ", "kaam save karo:", "save goal:", "save goal as "])
}

/// "meri detail: phone 0300..." is kept for filling forms.
pub fn detail(text: &str) -> Option<&str> {
    after(text, &["meri detail:", "meri details:", "mera detail:", "my detail:", "my details:", "میری تفصیل:"])
}

/// "skill banao: name: step; step" writes a skill file.
pub fn new_skill(text: &str) -> Option<&str> {
    after(text, &["skill banao:", "skill add karo:", "naya skill:", "new skill:", "add skill:"])
}

pub fn is_skills(text: &str) -> bool {
    ["skills", "skills dikhao", "show skills", "my skills"].contains(&bare(text).as_str())
}

/// "saved goal: name" runs one of them.
pub fn run_saved(text: &str) -> Option<&str> {
    after(text, &["saved goal:", "saved goal ", "saved kaam:", "saved kaam "])
}

/// "goals: one; two; three", done in this order.
pub fn several(text: &str) -> Option<Vec<&str>> {
    let all: Vec<&str> = after(text, &["goals:", "sab goals:", "kaam ki list:"])?.split([';', '\n', '؛']).map(str::trim).filter(|g| !g.is_empty()).collect();
    (!all.is_empty()).then_some(all)
}

pub fn is_again(text: &str) -> bool {
    ["phir se karo", "phir se kar do", "dobara karo", "dobara kar do", "wohi kaam phir se karo", "do it again", "repeat", "پھر سے کرو", "دوبارہ کرو"].contains(&bare(text).as_str())
}

pub fn is_undo(text: &str) -> bool {
    ["wapas karo", "wapis karo", "undo", "undo karo", "undo that", "واپس کرو"].contains(&bare(text).as_str())
}

pub fn is_history(text: &str) -> bool {
    ["kya kya kiya", "kya kya kiya hai", "aaj kya kiya", "what did you do", "کیا کیا کیا"].contains(&bare(text).as_str())
}

/// "naya goal: ..." gives up the running goal and starts this one.
pub fn new_goal(text: &str) -> Option<&str> {
    after(text, &["naya goal ", "naya goal:", "naya goal,", "nya goal ", "nya goal:", "new goal ", "new goal:", "new goal,", "نیا گول "])
}

/// Turns what was typed or said into the form the engine knows. Anything else comes back as it was.
pub fn understand(text: &str) -> String {
    let words = bare(text);
    let is = |list: &[&str]| list.contains(&words.as_str());
    if is(STOP) {
        return "pause".into();
    }
    if is(RESUME) {
        return "resume".into();
    }
    if is(CANCEL) {
        return "cancel".into();
    }
    if is(STATUS) {
        return "status".into();
    }
    if let Some(rest) = after(text, &["pehle ye karo", "pehle yeh karo", "pehle ye kaam karo", "pehle:", "do this first", "پہلے یہ کرو"]) {
        return format!("first {rest}");
    }
    if let Some(rest) = after(text, &["baad mein ye karo", "baad me ye karo", "baad mein yeh karo", "baad me yeh karo", "baad mein:", "baad me:", "do this later", "بعد میں یہ کرو"]) {
        return format!("later {rest}");
    }
    text.trim().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_sentences_are_commands_and_parts_are_not() {
        for (said, meant) in [
            ("Bhai, ruk jao!", "pause"), ("bas karo yaar", "pause"), ("رک جاؤ۔", "pause"), ("रुक जाओ", "pause"),
            ("aage barho bhai", "resume"), ("Hey Bhai, continue karo please", "resume"), ("yeh goal cancel karo", "cancel"),
            ("Kahan tak pohancha?", "status"), ("Pehle ye karo: Notepad kholo", "first Notepad kholo"), ("baad mein ye karo, Mail dekho", "later Mail dekho"),
        ] {
            assert_eq!(understand(said), meant, "{said}");
        }
        for same in ["stop at the July invoice", "bus stop", "pehle wala file use karo", "baad mein save karna", "order cancel karo website par", "bhai-dive repo kholo", "bas 3 rows banao", "pehle ye karo"] {
            assert_eq!(understand(same), same);
        }
        assert_eq!(new_goal("Naya goal: Excel kholo"), Some("Excel kholo"));
        assert!(new_goal("naya goal").is_none() && new_goal("new goalkeeper list").is_none() && is_help("Bhai madad") && is_stop("bas, bas"));
    }

    #[test]
    fn saved_goals_and_lists_are_understood() {
        assert_eq!(new_skill("Skill banao: bill: Excel kholo"), Some("bill: Excel kholo"));
        assert!(is_skills("skills dikhao") && !is_skills("skills ki list Word mein likho"));
        assert_eq!(detail("Meri detail: naam Ali"), Some("naam Ali"));
        assert_eq!(keep_as("Goal save karo: Sales"), Some("Sales"));
        assert_eq!(run_saved("saved goal: Sales"), Some("Sales"));
        assert_eq!(several("goals: Notepad kholo; hello likho ;"), Some(vec!["Notepad kholo", "hello likho"]));
        assert!(several("goals of the team likho").is_none() && several("goals:").is_none());
        assert!(is_again("phir se karo bhai") && !is_again("phir se karo page 2") && is_undo("Wapas karo!") && !is_undo("paise wapas karo") && is_history("bhai kya kya kiya?"));
    }
}
