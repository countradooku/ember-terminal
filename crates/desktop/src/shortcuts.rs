//! Global shortcut names and XDG chords, shared by every platform.
use anyhow::{Result, ensure};
use std::collections::{BTreeMap, BTreeSet};

pub use crate::system::shortcuts::start;
pub type Config = BTreeMap<String, String>;
pub(crate) fn description(id: &str) -> Option<&'static str> {
    Some(match id {
        "toggle_quick_terminal" => "Toggle Hioke quick terminal",
        "activate" => "Show Hioke",
        "new_window" => "Open a new Hioke window",
        "new_tab" => "Open a new Hioke tab",
        "next_tab" => "Show the next Hioke tab",
        "previous_tab" => "Show the previous Hioke tab",
        "command_palette" => "Open the Hioke command palette",
        "settings" => "Open Hioke settings",
        _ => return None,
    })
}
pub fn validate(map: &Config) -> Result<()> {
    let mut seen = BTreeSet::new();
    for (id, trigger) in map {
        ensure!(description(id).is_some(), "Unknown global shortcut {id}");
        #[cfg(target_os = "macos")]
        ensure!(
            crate::system::shortcuts::chord(trigger).is_some(),
            "Unknown key in global shortcut {trigger}"
        );
        let mut mods = BTreeSet::new();
        let mut parts = trigger.rsplit('+');
        let key = parts.next().unwrap();
        ensure!(
            trigger.len() <= 100
                && !key.is_empty()
                && key.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
                && parts
                    .all(|m| matches!(m, "CTRL" | "SHIFT" | "ALT" | "LOGO" | "NUM")
                        && mods.insert(m)),
            "Invalid XDG shortcut for {id}"
        );
        ensure!(
            seen.insert((key, mods)),
            "Duplicate global shortcut {trigger}"
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn valid_xdg_chords_only() {
        let mut map = Config::new();
        for bad in ["CTRL+", "ctrl+t", "CTRL+CTRL+t", "LOGO+bad key", "a+b"] {
            map.insert("new_tab".into(), bad.into());
            assert!(validate(&map).is_err());
        }
        map.insert("new_tab".into(), "CTRL+ALT+Return".into());
        map.insert("activate".into(), "LOGO+XF86Launch1".into());
        // Macs have no equivalent of the extra XF86 keys.
        assert_eq!(validate(&map).is_ok(), !cfg!(target_os = "macos"));
        map.insert("activate".into(), "LOGO+F10".into());
        assert!(validate(&map).is_ok());
        map.insert("activate".into(), "ALT+CTRL+Return".into());
        assert!(validate(&map).is_err());
        map.clear();
        map.insert("exec".into(), "F8".into());
        assert!(validate(&map).is_err());
    }
}
