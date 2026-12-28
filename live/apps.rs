//! Opens installed apps by their Start menu name, and web pages. Never a path or a command line.
use anyhow::{bail, ensure, Context, Result};
use windows::{
    core::{w, HSTRING},
    Win32::{
        System::Com::CoTaskMemFree,
        UI::{
            Shell::{
                BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem,
                SHGetKnownFolderItem, ShellExecuteW, KF_FLAG_DEFAULT, SIGDN,
                SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
            },
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    },
};

unsafe fn label(item: &IShellItem, form: SIGDN) -> Result<String> {
    let raw = item.GetDisplayName(form)?;
    let text = raw.to_string();
    CoTaskMemFree(Some(raw.0 as *const _));
    Ok(text?)
}

/// Exact name, then prefix, then substring. The shortest match wins, so "Word" is not "WordPad Help".
fn best<'a>(wanted: &str, names: impl Iterator<Item = &'a str>) -> Option<usize> {
    let wanted = wanted.trim().to_lowercase();
    names
        .enumerate()
        .filter_map(|(i, n)| {
            let n = n.to_lowercase();
            let rank = if n == wanted {
                0
            } else if n.starts_with(&wanted) {
                1
            } else if n.split_whitespace().any(|w| w == wanted) || n.contains(&wanted) || (n.len() > 3 && wanted.contains(&n)) {
                2
            } else {
                return None;
            };
            Some((rank, n.len(), i))
        })
        .min()
        .map(|(_, _, i)| i)
}

/// Resolve before asking for approval, so the user approves the real app name.
pub fn find(name: &str) -> Result<(String, String)> {
    ensure!(!name.trim().is_empty(), "Which app?");
    let mut apps = vec![];
    unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        loop {
            let mut next = [None];
            let mut got = 0;
            if items.Next(&mut next, Some(&mut got)).is_err() || got == 0 {
                break;
            }
            let Some(item) = next[0].take() else { break };
            if let (Ok(n), Ok(id)) = (label(&item, SIGDN_NORMALDISPLAY), label(&item, SIGDN_PARENTRELATIVEPARSING)) {
                apps.push((n, id));
            }
        }
    }
    let i = best(name, apps.iter().map(|a| a.0.as_str()))
        .with_context(|| format!("No installed app is called “{name}”"))?;
    Ok(apps.swap_remove(i))
}

fn execute(what: &str) -> Result<()> {
    let code = unsafe {
        ShellExecuteW(None, w!("open"), &HSTRING::from(what), None, None, SW_SHOWNORMAL).0 as isize
    };
    ensure!(code > 32, "Windows could not open it (code {code})");
    Ok(())
}

pub fn launch(id: &str) -> Result<()> {
    execute(&format!("shell:AppsFolder\\{id}"))
}

/// Opens a folder of Bhai's own in File Explorer.
pub fn folder(path: &std::path::Path) -> Result<()> {
    ensure!(path.is_dir(), "There is no such folder");
    execute(&path.to_string_lossy())
}

pub fn web(url: &str) -> Result<()> {
    execute(&address(url)?)
}

pub fn address(url: &str) -> Result<String> {
    let url = url.trim();
    let full = if url.contains("://") { url.to_string() } else { format!("https://{url}") };
    let lower = full.to_lowercase();
    // A colon in the host may only introduce a port, which rules out other schemes.
    let host = lower.split("://").nth(1).unwrap_or("").split(['/', '?', '#']).next().unwrap_or("");
    let port_ok = host.split_once(':').is_none_or(|(_, p)| p.parse::<u16>().is_ok());
    if !(lower.starts_with("https://") || lower.starts_with("http://"))
        || full.chars().any(|c| c.is_whitespace() || c.is_control() || c == '"')
        || full.len() > 2000
        || host.is_empty()
        || !port_ok
    {
        bail!("Only ordinary web addresses can be opened");
    }
    Ok(full)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_names_and_addresses() {
        let names = ["WordPad", "Word", "Google Chrome", "Chrome Remote Desktop"];
        let pick = |n| best(n, names.iter().copied()).map(|i| names[i]);
        assert_eq!(pick("word"), Some("Word"));
        assert_eq!(pick("google chrome"), Some("Google Chrome"));
        assert_eq!(pick("photoshop"), None);
        assert_eq!(address("youtube.com").unwrap(), "https://youtube.com");
        for bad in ["file:///C:/Windows/system32/cmd.exe", "ms-settings://x", "javascript:alert(1)", "a b.com"] {
            assert!(address(bad).is_err(), "{bad}");
        }
    }
}
