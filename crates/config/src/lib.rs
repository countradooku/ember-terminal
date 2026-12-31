#![forbid(unsafe_code)]
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::path::PathBuf;
#[derive(Deserialize, serde::Serialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum CopyFormat {
    Plain,
    Vt,
    Html,
    #[default]
    Mixed,
}
impl CopyFormat {
    pub const ALL: [Self; 4] = [Self::Mixed, Self::Plain, Self::Html, Self::Vt];
    pub fn name(self) -> &'static str {
        match self {
            Self::Mixed => "mixed",
            Self::Plain => "plain",
            Self::Html => "html",
            Self::Vt => "vt",
        }
    }
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.name() == name)
    }
}
#[derive(Deserialize, serde::Serialize, Clone, PartialEq, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub key_sequence_timeout_ms: u16,
    pub tab_bar: String,
    pub new_tab_position: String,
    pub close_tab_focus: String,
    pub focus_follows_mouse: bool,
    pub window_inherit_font_size: bool,
    pub window_inherit_directory: bool,
    pub tab_inherit_directory: bool,
    pub split_inherit_directory: bool,
    pub selection_clear_on_typing: bool,
    pub selection_clear_on_copy: bool,

    pub background_image: String,
    pub background_image_fit: String,
    pub background_image_position: String,
    pub background_image_repeat: bool,
    pub background_image_opacity: u16,
    pub font: String,
    pub font_features: std::collections::BTreeMap<String, u32>,
    pub light_theme: String,
    pub dark_theme: String,
    pub background_opacity: u8,
    pub font_size: f32,
    pub line_height: f32,
    pub padding: u16,
    pub scroll_speed: u16,
    pub copy_format: CopyFormat,
    pub copy_on_select: bool,
    pub vertical_tabs: bool,
    pub quick_terminal_position: String,
    pub quick_terminal_size: u8,
    pub quick_terminal_autohide: bool,
    pub background_blur: bool,
    pub desktop_notifications: bool,
    pub trust_osc7: bool,
    pub tab_icons: bool,
    pub ligatures: bool,
    pub contextual_shaping: bool,
    pub bidi: bool,
    pub grapheme_width_method: String,
    pub restore_session: bool,
    pub inline_images: bool,
    pub image_storage_mib: u8,
    pub kitty_local_transfers: bool,
    pub kitty_image_directory: String,
    pub confirm_close: bool,
    pub scrollback: usize,
    pub shell_integration: bool,
    pub shell_prompt_cursor: bool,
    pub shell_prompt_title: bool,
    pub notify_on_command_finish: String,
    pub notify_on_command_finish_action: String,
    pub notify_on_command_finish_after_ms: u32,
    pub shell: Vec<String>,
    pub bindings: std::collections::BTreeMap<String, String>,
    pub global_shortcuts: std::collections::BTreeMap<String, String>,
    pub key_tables: std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>>,
    pub profiles: std::collections::BTreeMap<String, Vec<String>>,
    pub cursor: String,
    pub blink: bool,
    pub cursor_glide_ms: u16,
    pub osc52_copy: bool,
    pub background: String,
    pub foreground: String,
    pub accent: String,
    pub selection: String,
    pub palette: Vec<String>,
    /// Which Option keys act as Alt on macOS. The others type symbols.
    pub macos_option_as_alt: String,
}
pub const DEFAULT_FONT: &str = if cfg!(target_os = "macos") {
    "Menlo"
} else {
    "Hack"
};
impl Default for Settings {
    fn default() -> Self {
        Self {
            font: DEFAULT_FONT.into(),
            key_sequence_timeout_ms: 2000,
            tab_bar: "always".into(),
            new_tab_position: "end".into(),
            close_tab_focus: "right".into(),
            focus_follows_mouse: false,
            window_inherit_font_size: false,
            window_inherit_directory: true,
            tab_inherit_directory: true,
            split_inherit_directory: true,
            selection_clear_on_typing: true,
            selection_clear_on_copy: false,

            background_image: String::new(),
            background_image_fit: "contain".into(),
            background_image_position: "center".into(),
            background_image_repeat: false,
            background_image_opacity: 100,
            light_theme: String::new(),
            dark_theme: String::new(),
            background_opacity: 100,
            font_features: Default::default(),
            font_size: 16.,
            line_height: 1.32,
            padding: 8,
            scroll_speed: 3,
            copy_format: CopyFormat::default(),
            copy_on_select: false,
            vertical_tabs: false,
            quick_terminal_position: "top".into(),
            quick_terminal_size: 40,
            quick_terminal_autohide: true,
            background_blur: false,
            desktop_notifications: false,
            trust_osc7: false,
            tab_icons: true,
            ligatures: true,
            contextual_shaping: true,
            bidi: false,
            grapheme_width_method: "unicode".into(),
            restore_session: false,
            inline_images: true,
            image_storage_mib: 32,
            kitty_local_transfers: false,
            kitty_image_directory: String::new(),
            confirm_close: true,
            scrollback: 10000,
            shell_integration: false,
            shell_prompt_cursor: false,
            shell_prompt_title: false,
            notify_on_command_finish: "never".into(),
            notify_on_command_finish_action: "bell".into(),
            notify_on_command_finish_after_ms: 5000,
            shell: vec![],
            key_tables: Default::default(),
            bindings: Default::default(),
            global_shortcuts: Default::default(),
            profiles: Default::default(),
            cursor: "block".into(),
            blink: false,
            cursor_glide_ms: 90,
            osc52_copy: false,
            background: "#101318".into(),
            foreground: "#dce3ed".into(),
            accent: "#ffb478".into(),
            selection: "#385279".into(),
            palette: vec![],
            macos_option_as_alt: "none".into(),
        }
    }
}
pub const FITS: [&str; 4] = ["contain", "cover", "stretch", "none"];
pub const ANCHORS: [&str; 9] = [
    "top-left",
    "top-center",
    "top-right",
    "center-left",
    "center",
    "center-right",
    "bottom-left",
    "bottom-center",
    "bottom-right",
];
impl Settings {
    pub fn load(path: Option<PathBuf>) -> Result<Self> {
        let Some(p) = path else {
            return Ok(Self::default());
        };
        let s: Self = toml::from_str(
            &std::fs::read_to_string(&p).with_context(|| format!("read {}", p.display()))?,
        )
        .context("invalid Hioke configuration")?;
        ensure!(
            (1.0..=2.0).contains(&s.line_height),
            "line_height must be 1–2"
        );
        ensure!(
            s.padding <= 32 && (1..=12).contains(&s.scroll_speed),
            "padding or scroll speed out of range"
        );
        ensure!((8.0..=48.).contains(&s.font_size), "font_size must be 8–48");
        ensure!(
            matches!(s.cursor.as_str(), "block" | "bar" | "underline"),
            "invalid cursor"
        );
        ensure!(
            matches!(
                s.notify_on_command_finish.as_str(),
                "never" | "unfocused" | "always"
            ),
            "notify_on_command_finish must be never, unfocused or always"
        );
        ensure!(
            matches!(
                s.notify_on_command_finish_action.as_str(),
                "bell" | "notify" | "both"
            ),
            "notify_on_command_finish_action must be bell, notify or both"
        );
        ensure!(
            s.notify_on_command_finish_after_ms <= 86_400_000,
            "Command delay must be at most one day"
        );
        ensure!(
            matches!(
                s.macos_option_as_alt.as_str(),
                "none" | "left" | "right" | "both"
            ),
            "macos_option_as_alt must be none, left, right or both"
        );
        ensure!(s.image_storage_mib <= 96, "image_storage_mib must be 0–96");
        if !s.kitty_image_directory.is_empty() {
            let path = std::path::Path::new(&s.kitty_image_directory);
            ensure!(
                path.is_absolute()
                    && path.components().count() >= 3
                    && !path
                        .components()
                        .any(|c| matches!(c, std::path::Component::ParentDir))
                    && ![
                        "/dev",
                        "/proc",
                        "/sys",
                        "/etc",
                        "/run/user",
                        "/private/etc",
                        "/System",
                        "/Library"
                    ]
                    .iter()
                    .any(|p| path.starts_with(p))
                    && std::env::var_os("HOME")
                        .is_none_or(|home| path != std::path::Path::new(&home))
                    && s.kitty_image_directory.len() <= 4096
                    && !s.kitty_image_directory.contains(char::is_control),
                "kitty_image_directory requires an absolute path to a dedicated image folder"
            );
        }
        ensure!(s.cursor_glide_ms <= 240, "cursor_glide_ms must be 0–240");
        ensure!(
            (10..=100).contains(&s.background_opacity),
            "background_opacity must be 10–100"
        );
        ensure!(
            s.font_features.len() <= 64
                && s.font_features
                    .keys()
                    .all(|tag| tag.len() == 4
                        && tag.bytes().all(|c| c.is_ascii_graphic() || c == b' ')),
            "Use up to 64 four-byte OpenType feature tags"
        );
        ensure!(
            matches!(
                s.quick_terminal_position.as_str(),
                "top" | "bottom" | "left" | "right" | "center"
            ),
            "quick_terminal_position must be top, bottom, left, right or center"
        );
        ensure!(
            (15..=100).contains(&s.quick_terminal_size),
            "quick_terminal_size must be 15–100"
        );
        ensure!(
            s.background_image.is_empty()
                || ((s.background_image.starts_with("~/") || s.background_image.starts_with('/'))
                    && s.background_image.len() <= 4096
                    && !s.background_image.contains(char::is_control)),
            "Use an absolute path or ~/ for background_image"
        );
        ensure!(
            FITS.contains(&s.background_image_fit.as_str()),
            "Invalid background_image_fit"
        );
        ensure!(
            ANCHORS.contains(&s.background_image_position.as_str()),
            "Invalid background_image_position"
        );
        ensure!(
            s.background_image_opacity <= 1000,
            "background_image_opacity must be 0–1000 percent"
        );
        ensure!(
            matches!(s.grapheme_width_method.as_str(), "unicode" | "legacy"),
            "grapheme_width_method must be unicode or legacy"
        );
        ensure!(
            matches!(s.tab_bar.as_str(), "always" | "never" | "auto"),
            "tab_bar must be always, auto or never"
        );
        ensure!(
            matches!(s.new_tab_position.as_str(), "current" | "end"),
            "new_tab_position must be current or end"
        );
        ensure!(
            matches!(s.close_tab_focus.as_str(), "left" | "right"),
            "close_tab_focus must be left or right"
        );
        ensure!(s.palette.len() <= 16, "palette accepts at most 16 colors");
        for value in [&s.background, &s.foreground, &s.accent, &s.selection]
            .into_iter()
            .chain(&s.palette)
        {
            let h = value.strip_prefix('#').unwrap_or(value);
            ensure!(
                h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()),
                "invalid RGB color {value}"
            );
        }
        for (name, cmd) in &s.profiles {
            ensure!(
                !name.trim().is_empty() && cmd.first().is_some_and(|c| !c.trim().is_empty()),
                "profile requires a name and a command"
            );
        }
        Ok(s)
    }
}

impl Settings {
    /// Read profiles only on demand. No shell is started during discovery.
    pub fn launchers(&self) -> Vec<(String, Vec<String>)> {
        use std::{os::unix::fs::PermissionsExt, path::Path};
        let mut result: Vec<_> = self.profiles.clone().into_iter().collect();
        let mut found = std::collections::HashSet::new();
        let mut paths = Vec::new();
        if let Some(shell) = std::env::var_os("SHELL") {
            paths.push(PathBuf::from(shell));
        }
        let mut dirs = std::env::var_os("PATH")
            .map(|v| std::env::split_paths(&v).collect::<Vec<_>>())
            .unwrap_or_default();
        if let Some(home) = std::env::var_os("HOME") {
            dirs.push(Path::new(&home).join(".local/bin"));
            dirs.push(Path::new(&home).join("bin"));
            dirs.push(Path::new(&home).join(".nix-profile/bin"));
        }
        for dir in dirs.iter().filter(|d| d.is_absolute()) {
            for name in [
                "zsh", "bash", "fish", "nu", "sh", "dash", "ksh", "tcsh", "csh", "xonsh", "elvish",
                "pwsh", "yash", "mksh",
            ] {
                paths.push(dir.join(name));
            }
        }
        if let Ok(text) = std::fs::read_to_string("/etc/shells") {
            paths.extend(text.lines().map(|line| PathBuf::from(line.trim())));
        }
        for path in paths {
            if !path.is_absolute() {
                continue;
            }
            let (Some(entry), Some(name), Ok(full), Ok(meta)) = (
                path.to_str(),
                path.file_name().and_then(|n| n.to_str()),
                path.canonicalize(),
                path.metadata(),
            ) else {
                continue;
            };
            if !meta.is_file()
                || meta.permissions().mode() & 0o111 == 0
                || !found.insert((full, name.to_owned()))
            {
                continue;
            }
            let label = if let Some(home) = std::env::var_os("HOME").filter(|h| !h.is_empty())
                && let Ok(local) = path.strip_prefix(home)
            {
                format!("{name}  ~/{}", local.display())
            } else {
                entry.to_owned()
            };
            result.push((label, vec![entry.to_owned()]));
        }
        result
    }
}

impl Settings {
    pub fn tabs_visible(&self, n: usize) -> bool {
        match self.tab_bar.as_str() {
            "never" => false,
            "auto" => n >= 2,
            _ => true,
        }
    }
    pub fn insertion(&self, current: usize, len: usize) -> usize {
        if self.new_tab_position == "current" {
            (current + 1).min(len)
        } else {
            len
        }
    }
    pub fn path() -> Option<PathBuf> {
        std::env::var_os("XDG_CONFIG_HOME")
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .map(|root| {
                let current = root.join("hioke/config.toml");
                let previous = root.join("ember/config.toml");
                // Keep the original file and its comments on upgrade. Never shadow
                // an inaccessible Hioke configuration with another shell command.
                if matches!(current.try_exists(), Ok(false)) && previous.is_file() {
                    previous
                } else {
                    current
                }
            })
    }
    /// Update only changed keys, leaving comments and profiles intact.
    pub fn save(&self, path: &std::path::Path, original: &Settings) -> Result<()> {
        use std::{fs, io::Write, os::unix::fs::OpenOptionsExt};
        use toml_edit::DocumentMut;
        let existing = path.try_exists()?;
        let path = if existing {
            path.canonicalize()?
        } else {
            path.to_owned()
        };
        let mut doc = if existing {
            let text = fs::read_to_string(&path)?;
            ensure!(
                toml::from_str::<Self>(&text)? == *original,
                "Config changed on disk. Reopen Hioke to load it."
            );
            text.parse::<DocumentMut>()?
        } else {
            DocumentMut::new()
        };
        let before = toml::to_string(original)?.parse::<DocumentMut>()?;
        let new = toml::to_string(self)?.parse::<DocumentMut>()?;
        for (k, item) in new.iter() {
            if existing
                && before
                    .get(k)
                    .is_some_and(|v| v.to_string() == item.to_string())
            {
                continue;
            }
            let mut item = item.clone();
            if let Some(old) = doc.get(k).and_then(|i| i.as_value())
                && let Some(v) = item.as_value_mut()
            {
                *v.decor_mut() = old.decor().clone();
            }
            doc[k] = item;
        }
        let output = doc.to_string();
        ensure!(
            toml::from_str::<Self>(&output)? == *self,
            "Settings could not be serialized"
        );
        let parent = path.parent().context("missing config directory")?;
        fs::create_dir_all(parent)?;
        let tmp = parent.join(format!(
            ".hioke-{}-{}.tmp",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)?;
        let result = (|| -> Result<()> {
            f.write_all(output.as_bytes())?;
            f.sync_all()?;
            fs::rename(&tmp, &path)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn atomic_save_preserves_profiles_and_detects_conflicts() {
        let dir = std::env::temp_dir().join(format!(
            "hioke-save-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let p = dir.join("config.toml");
        let mut s = Settings::default();
        s.save(&p, &s).unwrap();
        assert_eq!(Settings::load(Some(p.clone())).unwrap(), s);
        std::fs::write(
            &p,
            "font_size = 16.0 # retain\n[profiles]\nBash = ['/bin/bash']\n",
        )
        .unwrap();
        s = Settings::load(Some(p.clone())).unwrap();
        let mut next = s.clone();
        next.font_size = 21.;
        next.blink = true;
        next.shell = vec!["/bin/bash".into()];
        next.save(&p, &s).unwrap();
        assert!(std::fs::read_to_string(&p).unwrap().contains("# retain"));
        assert_eq!(Settings::load(Some(p.clone())).unwrap(), next);
        assert!(s.save(&p, &s).is_err());
        std::fs::remove_file(p).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn example_loads_and_preserves_args() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../config.example.toml");
        let s = Settings::load(Some(path)).unwrap();
        assert_eq!(s.profiles["Clean Bash"][2], "--norc");
        assert!(
            s.launchers()
                .iter()
                .any(|(name, cmd)| name == "Process monitor" && cmd == &["top"])
        );
    }
}
