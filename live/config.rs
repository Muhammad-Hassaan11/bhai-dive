//! Model choice lives in live.json. Keys live in Windows Credential Manager or the environment.
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, env, fs, path::Path};
use windows::{
    core::{HSTRING, PWSTR},
    Win32::Security::Credentials::*,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Gemini,
    Grok,
    Groq,
    Local,
    Claude,
}

impl Provider {
    pub const ALL: [Provider; 5] = [Self::Gemini, Self::Grok, Self::Groq, Self::Local, Self::Claude];

    pub fn label(self) -> &'static str {
        match self {
            Self::Gemini => "Gemini",
            Self::Grok => "Grok (xAI)",
            Self::Groq => "Groq",
            Self::Local => "Local (Ollama)",
            Self::Claude => "Claude Code",
        }
    }
    pub fn model(self) -> &'static str {
        match self {
            Self::Gemini => "gemini-helium",
            Self::Grok => "grok-4.7",
            Self::Groq => "qwen/qwen3.8-27b",
            Self::Local => "qwen3-vl:4b",
            Self::Claude => "sonnet",
        }
    }
    fn variables(self) -> &'static [&'static str] {
        match self {
            Self::Gemini => &["GEMINI_API_KEY", "GOOGLE_API_KEY"],
            Self::Grok => &["XAI_API_KEY", "GROK_API_KEY"],
            Self::Groq => &["GROQ_API_KEY"],
            _ => &[],
        }
    }
    pub fn needs_key(self) -> bool {
        !self.variables().is_empty()
    }
    /// Who receives screenshots, or None when nothing leaves the computer.
    pub fn recipient(self) -> Option<&'static str> {
        match self {
            Self::Gemini => Some("Google"),
            Self::Grok => Some("xAI"),
            Self::Groq => Some("Groq"),
            Self::Claude => Some("Anthropic"),
            Self::Local => None,
        }
    }
    pub fn per_mille(self) -> bool {
        matches!(self, Self::Gemini | Self::Groq | Self::Local)
    }
    /// Grok and Groq are easy to mix up. Their keys are not.
    pub fn of_key(self, key: &str) -> Self {
        match self {
            Self::Grok if key.starts_with("gsk_") => Self::Groq,
            Self::Groq if key.starts_with("xai-") => Self::Grok,
            other => other,
        }
    }
    fn slot(self) -> String {
        format!("Bhai/{}", self.label())
    }
    pub fn key(self) -> Option<String> {
        self.variables()
            .iter()
            .find_map(|v| env::var(v).ok().filter(|k| !k.trim().is_empty()))
            .or_else(|| load(&self.slot()))
            .map(|k| k.trim().to_string())
    }
    pub fn save_key(self, key: &str) -> Result<()> {
        store(&self.slot(), key.trim())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Pace {
    /// Balanced, then fast once the work repeats.
    #[default]
    Auto,
    Balanced,
    Fast,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub provider: Provider,
    /// Empty means the provider's default.
    pub model: String,
    pub voice_model: String,
    /// Providers the user agreed may receive screenshots, and "voice" for microphone audio.
    pub consent: BTreeSet<String>,
    /// Show the plan and wait for approval before the first action of each goal.
    pub plan_first: bool,
    /// Words that mark an app or site Bhai must not look at or touch.
    pub blocked: Vec<String>,
    /// Model turns allowed per day. Zero means no limit.
    pub daily_steps: u32,
    pub pace: Pace,
    pub mouse: bool,
    pub keyboard: bool,
    /// Off by default. Bhai then reads live text and controls and never captures the screen.
    pub pictures: bool,
    /// No sound when a goal is finished or Bhai needs the owner.
    pub quiet: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            provider: Provider::Gemini,
            model: String::new(),
            voice_model: "gemini-live-1".into(),
            consent: BTreeSet::new(),
            plan_first: false,
            blocked: vec![],
            daily_steps: 0,
            pace: Pace::Auto,
            mouse: true,
            keyboard: true,
            pictures: false,
            quiet: false,
        }
    }
}

impl Config {
    pub fn load(dir: &Path) -> Result<Self> {
        let path = dir.join("live.json");
        if !path.try_exists()? {
            return Ok(Self::default());
        }
        serde_json::from_slice(&fs::read(&path)?).with_context(|| format!("Unreadable settings in {}", path.display()))
    }
    pub fn save(&self, dir: &Path) -> Result<()> {
        fs::create_dir_all(dir)?;
        Ok(fs::write(dir.join("live.json"), serde_json::to_vec_pretty(self)?)?)
    }
    pub fn model(&self) -> &str {
        if self.model.trim().is_empty() { self.provider.model() } else { self.model.trim() }
    }
    pub fn blocks(&self, place: &str) -> Option<&str> {
        let place = place.to_lowercase();
        self.blocked.iter().map(|b| b.trim()).find(|b| !b.is_empty() && place.contains(&b.to_lowercase()))
    }
    pub fn consented(&self) -> bool {
        self.provider.recipient().is_none() || self.consent.contains(self.provider.label())
    }
}

/// Turns used today, kept on disk so a restart does not reset the limit.
pub fn count_step(dir: &Path, limit: u32) -> Result<bool> {
    let day = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs() / 86_400;
    let path = dir.join("usage.json");
    let (last, used): (u64, u32) = fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or((day, 0));
    let used = if last == day { used } else { 0 };
    if limit > 0 && used >= limit {
        return Ok(false);
    }
    fs::write(path, serde_json::to_vec(&(day, used + 1))?)?;
    Ok(true)
}

/// A finished goal and the steps that worked. Replayed as guidance on a fresh screen, never blindly.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Recipe {
    pub name: String,
    pub goal: String,
    pub steps: Vec<String>,
}

/// The recipe every finished goal is kept under, for "phir se karo".
pub const LAST: &str = "last";

/// Goals to start from. A click puts one in the box, so the owner can change it before Enter.
pub const READY: &[(&str, &str)] = &[
    ("Sales sheet", "Excel mein dummy sales ki sheet banao: 30 rows, sirf date, product, quantity, price aur total. Phir products ka column chart. Save mat karna. Done jab: 30 rows aur 1 chart ho"),
    ("Letter", "Word mein ek chhota sa letter likho: [kis ke naam], [kis baare mein]. Save ya send mat karna. Done jab: poora letter screen par ho"),
    ("Fill a form", "Chrome mein jo form samne khula hai use meri details se bharo. Jo maloom na ho mujh se poocho. Submit mat karna. Done jab: sab zaroori khane bhare hon"),
    ("Compare prices", "Chrome mein [product] ki price 3 alag websites par dekho. Kuch khareedna mat. Done jab: teeno prices website ke naam ke saath answer card mein hon"),
    ("Explain a page", "Jo page samne khula hai use parh kar asaan lafzon mein samjhao. Kuch click ya type mat karna. Done jab: answer card screen par ho"),
    ("YouTube research", "YouTube par [topic] ki 3 videos dekho aur captions se khaas baatein nikalo. Done jab: teeno ka khulasa answer card mein ho"),
];

pub fn recipes(dir: &Path) -> Result<Vec<Recipe>> {
    let path = dir.join("recipes.json");
    if !path.try_exists()? {
        return Ok(vec![]);
    }
    serde_json::from_slice(&fs::read(path)?).context("Unreadable recipes.json")
}

pub fn save_recipe(dir: &Path, recipe: Recipe) -> Result<()> {
    let mut all = recipes(dir)?;
    all.retain(|r| !r.name.eq_ignore_ascii_case(&recipe.name));
    all.push(recipe);
    Ok(fs::write(dir.join("recipes.json"), serde_json::to_vec_pretty(&all)?)?)
}

fn load(slot: &str) -> Option<String> {
    unsafe {
        let mut found = std::ptr::null_mut();
        CredReadW(&HSTRING::from(slot), CRED_TYPE_GENERIC, None, &mut found).ok()?;
        let c = &*found;
        let bytes = std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec();
        CredFree(found as *const _);
        String::from_utf8(bytes).ok().filter(|k| !k.is_empty())
    }
}

fn store(slot: &str, key: &str) -> Result<()> {
    ensure!(!key.is_empty() && key.len() < 2000 && key.is_ascii(), "That does not look like an API key");
    let mut name: Vec<u16> = slot.encode_utf16().chain([0]).collect();
    let mut user: Vec<u16> = "Bhai\0".encode_utf16().collect();
    let mut blob = key.as_bytes().to_vec();
    let c = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(name.as_mut_ptr()),
        UserName: PWSTR(user.as_mut_ptr()),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    unsafe { CredWriteW(&c, 0) }.context("Windows Credential Manager refused the key")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_prefix_picks_the_right_service() {
        assert_eq!(Provider::Grok.of_key("gsk_abc"), Provider::Groq);
        assert_eq!(Provider::Groq.of_key("xai-abc"), Provider::Grok);
        assert_eq!(Provider::Gemini.of_key("gsk_abc"), Provider::Gemini);
    }

    #[test]
    fn limits_hold_across_restarts() {
        let dir = tempfile::tempdir().unwrap();
        assert!(count_step(dir.path(), 2).unwrap() && count_step(dir.path(), 2).unwrap());
        assert!(!count_step(dir.path(), 2).unwrap());
        let c = Config { blocked: vec![" WhatsApp ".into(), "".into()], ..Config::default() };
        assert!(c.blocks("(3) WhatsApp - Google Chrome").is_some() && c.blocks("Notepad").is_none());
    }

    #[test]
    fn cloud_needs_consent_and_local_does_not() {
        let mut c = Config::default();
        assert!(!c.consented());
        c.consent.insert("Gemini".into());
        assert!(c.consented());
        c.provider = Provider::Grok;
        assert!(!c.consented(), "agreeing to one company is not agreeing to another");
        c.provider = Provider::Local;
        assert!(c.consented());
    }
}
