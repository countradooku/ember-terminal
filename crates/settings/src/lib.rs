#![forbid(unsafe_code)]
//! In-window settings editor. Only an explicit save commits the draft.
mod access;
use hioke_config::{ANCHORS, CopyFormat, FITS, Settings};
use hioke_gpu::Renderer;
use hioke_layout::Rect;
use hioke_theme::Theme;
use std::time::Instant;
use winit::keyboard::{Key, ModifiersState, NamedKey as N};

pub const BG: u32 = 0x141820;
const CARD: u32 = 0x1d232e;
const FOCUS: u32 = 0x293241;
const LINE: u32 = 0x343e4e;
const INK: u32 = 0xe7edf5;
const DIM: u32 = 0x9caabe;
const GOLD: u32 = 0xffb478;
const PAGES: [&str; 6] = [
    "Appearance",
    "Colors",
    "Terminal",
    "Workspace",
    "Background",
    "Behavior",
];
const PRESETS: [(&str, [u32; 4]); 6] = [
    ("Hioke", [0x101318, 0xdce3ed, 0xffb478, 0x385279]),
    ("Glacier", [0x0c1826, 0xdaeaff, 0x78d5ff, 0x205475]),
    ("Orchid", [0x191522, 0xe9e0f6, 0xdaa5ff, 0x594577]),
    ("Forest", [0x101c19, 0xd2eee1, 0x86deb2, 0x2d594d]),
    ("Graphite", [0x08090a, 0xe6e6e6, 0xf5edbd, 0x424650]),
    ("Daylight", [0xf6f5f1, 0x282e38, 0x9c4614, 0x496794]),
];
const LIGHT: [u32; 16] = [
    0x262b35, 0xa82230, 0x167247, 0x8c5a00, 0x075aab, 0x8138aa, 0x116c71, 0x728194, 0x656972,
    0xb72533, 0x0c7244, 0x905000, 0x2257b8, 0x9248a8, 0x006f77, 0xebedf2,
];
const NAMES: [&[&str]; 6] = [
    &[
        "Theme",
        "Font family",
        "Font size",
        "Line height",
        "Padding",
        "Cursor",
        "Blink cursor",
        "Cursor glide",
        "Ligatures",
        "Shape words",
        "Bidirectional text",
    ],
    &[
        "Background",
        "Foreground",
        "Accent",
        "Selection",
        "ANSI index",
        "ANSI color",
        "Opacity",
        "Light theme",
        "Dark theme",
    ],
    &[
        "Default shell",
        "History lines",
        "Wheel speed",
        "Copy selection",
        "OSC 52 copy",
        "Confirm close",
        "Shell integration",
        "Desktop alerts",
        "Trust OSC 7",
        "Grapheme width",
        "Prompt cursor",
        "Folder title",
        "Command alerts",
        "Alert action",
        "Alert delay",
        #[cfg(target_os = "macos")]
        "Option as Alt",
    ],
    &[
        "Vertical tabs",
        "Restore session",
        "Inline images",
        "Program icons",
        "Quick position",
        "Quick size",
        "Auto-hide quick",
        "Background blur",
        "Image storage",
        "Local transfers",
    ],
    &[
        "Image file",
        "Fit",
        "Position",
        "Repeat",
        "Image opacity",
        "Window opacity",
    ],
    &[
        "Tab bar",
        "New tab position",
        "After closing",
        "Hover to focus",
        "Inherit zoom",
        "Window directory",
        "Tab directory",
        "Split directory",
        "Clear on typing",
        "Clear on copy",
        "Copy format",
    ],
];
#[cfg(target_os = "macos")]
mod text {
    pub const OPACITY_HINT: &str = "Terminal background. Text stays opaque.";
    pub const BLUR_HINT: &str = "Blurs what is behind. Needs opacity < 100%.";
    pub const IMAGE_HINT: &str = "Drop an image or paste a path with Cmd V.";
    pub const WINDOW_HINT: &str = "Shows what is behind the window.";
    pub const COPY_HINT: &str = "Clear selection after Cmd C.";
    pub const IMAGE_HELP: &str =
        "Drop a PNG or JPEG here, paste a path with Cmd V, or press Delete to remove.";
    pub const QUICK_HELP: &str = "Cmd Shift Space   Toggle quick terminal";
    pub const PASTE_HELP: &str = "Cmd V   Paste a local path";
    pub const FOOTER: &str = "Tab  section    ← →  adjust    Cmd S  save";
}
#[cfg(not(target_os = "macos"))]
mod text {
    pub const OPACITY_HINT: &str = "Terminal background. Requires compositor support.";
    pub const BLUR_HINT: &str = "Requires a compatible compositor and opacity < 100%.";
    pub const IMAGE_HINT: &str = "Drop an image or paste a path with Ctrl V.";
    pub const WINDOW_HINT: &str = "Window transparency depends on the compositor.";
    pub const COPY_HINT: &str = "Clear selection after Ctrl Shift C.";
    pub const IMAGE_HELP: &str =
        "Drop a PNG or JPEG here, paste a path with Ctrl V, or press Delete to remove.";
    pub const QUICK_HELP: &str = "Ctrl Shift F12   Toggle quick terminal";
    pub const PASTE_HELP: &str = "Ctrl V   Paste a local path";
    pub const FOOTER: &str = "Tab  section    ← →  adjust    Ctrl S  save";
}
use text::*;
/// Ctrl, or Command on macOS, which never types text.
fn command(mods: ModifiersState) -> bool {
    mods.control_key() || cfg!(target_os = "macos") && mods.super_key()
}
const HINTS: [&[&str]; 6] = [
    &[
        "Type a theme name to filter. Arrows cycle matches.",
        "Available system monospace fonts.",
        "Logical pixels, adjusted for display scale.",
        "Distance between text baselines.",
        "Space around the terminal grid.",
        "Applications can override the default.",
        "Blink when the terminal has focus.",
        "Movement duration. Choose Off for instant jumps.",
        "Combine operators in compatible monospace fonts.",
        "Join adjacent letters in complex scripts.",
        "Reorder mixed text visually. Copy keeps logical order.",
    ],
    &[
        "Type six hexadecimal digits.",
        "Type six hexadecimal digits.",
        "Cursor and active tab indicator.",
        "Background of selected text.",
        "Choose a swatch below to edit it.",
        "Type six hexadecimal digits.",
        OPACITY_HINT,
        "Desktop light mode. Type to filter, Delete resets.",
        "Desktop dark mode. Type to filter, Delete resets.",
    ],
    &[
        "Applies to new tabs and panes.",
        "Reducing history discards older lines on save.",
        "Lines per mouse wheel step.",
        "Also copy mouse selections to the clipboard.",
        "Allow focused programs to write the clipboard.",
        "Ask before closing a multi-session window.",
        "Prompt navigation in new Bash and Zsh panes.",
        "Allow programs to send desktop notifications.",
        "Let programs set the directory for new panes.",
        "New panes only. Legacy counts emoji separately.",
        "Use a beam cursor while editing shell commands.",
        "Show the folder name when the prompt returns.",
        "Requires a shell that sends OSC 133 markers.",
        "Bell marks a tab. Notify sends a desktop alert.",
        "Minimum command duration before alerting.",
        #[cfg(target_os = "macos")]
        "Option keys that act as Alt instead of typing symbols.",
    ],
    &[
        "Show tabs in a sidebar on the left.",
        "Reopen the last layout with fresh shells.",
        "Display inline Kitty and Sixel graphics.",
        "Show the foreground program on each tab.",
        "Screen edge for the quick terminal on next show.",
        "Percentage of the screen on next show.",
        "Hide the quick terminal when focus leaves.",
        BLUR_HINT,
        "MiB per screen. Zero disables images.",
        "Reads and removes Kitty transfers. Trusted sessions only.",
    ],
    &[
        IMAGE_HINT,
        "Contain shows the full image. Cover fills the pane.",
        "Anchor the image within each pane.",
        "Tile the image across unused space.",
        "Relative to the window opacity. Above 100% boosts alpha.",
        WINDOW_HINT,
    ],
    &[
        "Auto hides the bar when there is just one tab.",
        "Current inserts after the active tab.",
        "Choose the next active tab when one closes.",
        "Focus the pane under the pointer.",
        "Share the current zoom with new windows.",
        "Start new windows in the current folder.",
        "Start new tabs in the current folder.",
        "Start splits in the current folder.",
        "Clear selection on typing, paste and IME.",
        COPY_HINT,
        "Mixed offers plain text and formatted HTML.",
    ],
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Edit,
    Save,
    Cancel,
}
#[derive(Clone, Copy)]
enum Hit {
    Page(usize),
    Step(usize, i32),
    Field(usize),
    Swatch(usize),
    Reset,
    Cancel,
    Save,
}
pub struct Editor {
    pub draft: Settings,
    pub original_zoom: f32,
    pub error: String,
    pub opened: Instant,
    fonts: Vec<String>,
    shells: Vec<(String, Vec<String>)>,
    page: usize,
    row: usize,
    ansi: usize,
    hex: Option<String>,
    filter: String,
    targets: Vec<(Rect, Hit)>,
    scroll: i32,
    max_scroll: i32,
    reveal: bool,
    example: hioke_motion::Glide,
    replay: bool,
}
fn hex(n: u32) -> String {
    format!("#{n:06x}")
}
fn cycle(index: usize, delta: i32, len: usize) -> usize {
    (index as i32 + delta).rem_euclid(len as i32) as usize
}
type Scheme = (&'static str, [u32; 20]);
fn schemes() -> &'static [Scheme] {
    static DATA: std::sync::OnceLock<Vec<Scheme>> = std::sync::OnceLock::new();
    DATA.get_or_init(|| {
        include_str!("colors.tsv")
            .lines()
            .filter_map(|line| {
                let (name, values) = line.split_once('\t')?;
                let mut colors = [0; 20];
                let mut parts = values.split_whitespace();
                for n in &mut colors {
                    *n = u32::from_str_radix(parts.next()?, 16).ok()?
                }
                // Disambiguate the imported scheme from the old built-in preset.
                let name = if name == "Ember" {
                    "Ember (community)"
                } else {
                    name
                };
                Some((name, colors))
            })
            .collect()
    })
}
pub fn theme_names() -> impl Iterator<Item = &'static str> {
    (0..PRESETS.len() + schemes().len()).map(scheme_name)
}
fn scheme_name(i: usize) -> &'static str {
    if i < PRESETS.len() {
        PRESETS[i].0
    } else {
        schemes()[i - PRESETS.len()].0
    }
}
fn preset(s: &Settings) -> Option<usize> {
    let t = Theme::new(s);
    let primary = [t.bg, t.fg, t.accent, t.selection];
    PRESETS.iter().position(|p| p.1 == primary).or_else(|| {
        schemes()
            .iter()
            .position(|p| p.1[..4] == primary && p.1[4..] == t.palette[..16])
            .map(|n| n + PRESETS.len())
    })
}
fn apply_preset(s: &mut Settings, i: usize) {
    if i >= PRESETS.len() {
        let [bg, fg, accent, sel, tail @ ..] = schemes()[i - PRESETS.len()].1.map(hex);
        s.background = bg;
        s.foreground = fg;
        s.accent = accent;
        s.selection = sel;
        s.palette = tail.into();
        return;
    }
    let [bg, fg, accent, sel] = PRESETS[i].1.map(hex);
    s.background = bg;
    s.foreground = fg;
    s.accent = accent;
    s.selection = sel;
    s.palette = if i == 5 {
        LIGHT.map(hex).into()
    } else {
        vec![]
    };
}
fn override_name(s: &Settings, dark: bool) -> &str {
    if dark { &s.dark_theme } else { &s.light_theme }
}
fn override_index(s: &Settings, dark: bool) -> Option<usize> {
    let name = override_name(s, dark);
    if name.is_empty() {
        return None;
    }
    if name.eq_ignore_ascii_case("Ember") {
        return Some(0);
    }
    theme_names().position(|v| v.eq_ignore_ascii_case(name))
}
pub fn active_theme(s: &Settings, dark: Option<bool>) -> Theme {
    if let Some(i) = dark.and_then(|dark| override_index(s, dark)) {
        let mut settings = Settings::default();
        apply_preset(&mut settings, i);
        Theme::new(&settings)
    } else {
        Theme::new(s)
    }
}
impl Editor {
    pub fn background_page(&self) -> bool {
        self.page == 4
    }
    pub fn image_path(&mut self, path: &str) {
        let path = path.trim_end_matches(['\r', '\n']);
        if path.len() > 4096
            || path.contains(char::is_control)
            || !(path.starts_with('/') || path.starts_with("~/"))
        {
            self.error = "Use an absolute PNG or JPEG path, or a path starting with ~/".into();
            return;
        }
        self.activate(Hit::Page(4));
        self.draft.background_image = path.into();
        self.error.clear();
    }
    fn preview_mode(&self) -> Option<bool> {
        (self.page == 1 && self.row >= 7).then_some(self.row == 8)
    }
    fn preview_index(&self) -> Option<usize> {
        match self.preview_mode() {
            Some(dark) => override_index(&self.draft, dark),
            None => preset(&self.draft),
        }
    }
    pub fn new(s: &Settings, zoom: f32, mut fonts: Vec<String>) -> Self {
        if !fonts.contains(&s.font) {
            fonts.insert(0, s.font.clone())
        }
        let default = std::env::var("SHELL")
            .ok()
            .and_then(|v| {
                std::path::Path::new(&v)
                    .file_name()?
                    .to_str()
                    .map(|n| format!("System default ({n})"))
            })
            .unwrap_or_else(|| "System default".into());
        let mut shells = vec![(default, vec![])];
        shells.extend(s.launchers());
        if !shells.iter().any(|(_, cmd)| cmd == &s.shell) {
            shells.push((s.shell.join(" "), s.shell.clone()))
        }
        Self {
            draft: s.clone(),
            original_zoom: zoom,
            fonts,
            shells,
            page: 0,
            row: 0,
            ansi: 0,
            hex: None,
            filter: String::new(),
            targets: vec![],
            error: String::new(),
            scroll: 0,
            max_scroll: 0,
            reveal: false,
            example: Default::default(),
            replay: false,
            opened: Instant::now(),
        }
    }
    fn value(&self, n: usize) -> String {
        let s = &self.draft;
        let toggle = |b| {
            if b {
                "On".to_string()
            } else {
                "Off".to_string()
            }
        };
        if self.page == 1
            && self.row == n
            && let Some(text) = &self.hex
        {
            return format!("#{text}▏");
        }
        match (self.page, n) {
            (0, 0) => preset(s).map_or("Custom", scheme_name).to_string(),
            (0, 1) => {
                if s.font.is_empty() {
                    "Monospace".into()
                } else {
                    s.font.clone()
                }
            }
            (0, 2) => format!("{} px", s.font_size),
            (0, 3) => format!("{:.2}×", s.line_height),
            (0, 4) => format!("{} px", s.padding),
            (0, 5) => s.cursor.clone(),
            (0, 6) => toggle(s.blink),
            (0, 8) => toggle(s.ligatures),
            (0, 9) => toggle(s.contextual_shaping),
            (0, 10) => toggle(s.bidi),
            (0, 7) if s.cursor_glide_ms == 0 => "Off".into(),
            (0, 7) => format!("{} ms", s.cursor_glide_ms),
            (1, 0) => s.background.clone(),
            (1, 1) => s.foreground.clone(),
            (1, 2) => s.accent.clone(),
            (1, 3) => s.selection.clone(),
            (1, 4) => self.ansi.to_string(),
            (1, 7 | 8) => {
                let name = override_name(s, n == 8);
                if name.is_empty() {
                    "Use base".into()
                } else {
                    name.into()
                }
            }
            (1, 6) => format!("{}%", s.background_opacity),
            (1, 5) => hex(Theme::new(s).palette[self.ansi]),
            (2, 0) => self
                .shells
                .iter()
                .find(|(_, cmd)| cmd == &s.shell)
                .map(|p| p.0.clone())
                .unwrap_or_default(),
            (2, 1) => s.scrollback.to_string(),
            (2, 2) => format!("{} lines", s.scroll_speed),
            (2, 3) => toggle(s.copy_on_select),
            (2, 4) => toggle(s.osc52_copy),
            (2, 5) => toggle(s.confirm_close),
            (2, 6) => toggle(s.shell_integration),
            (2, 7) => toggle(s.desktop_notifications),
            (2, 8) => toggle(s.trust_osc7),
            (2, 9) => s.grapheme_width_method.clone(),
            (2, 10) => toggle(s.shell_prompt_cursor),
            (2, 11) => toggle(s.shell_prompt_title),
            (2, 12) => s.notify_on_command_finish.clone(),
            (2, 13) => s.notify_on_command_finish_action.clone(),
            (2, 14) => format!("{} ms", s.notify_on_command_finish_after_ms),
            (2, 15) => s.macos_option_as_alt.clone(),
            (3, 0) => toggle(s.vertical_tabs),
            (3, 1) => toggle(s.restore_session),
            (3, 2) => toggle(s.inline_images),
            (3, 3) => toggle(s.tab_icons),
            (3, 4) => s.quick_terminal_position.clone(),
            (3, 5) => format!("{}%", s.quick_terminal_size),
            (3, 6) => toggle(s.quick_terminal_autohide),
            (3, 7) => toggle(s.background_blur),
            (3, 8) => format!("{} MiB", s.image_storage_mib),
            (3, 9) => toggle(s.kitty_local_transfers),
            (4, 0) => {
                if s.background_image.is_empty() {
                    "Drop PNG or JPEG".into()
                } else {
                    s.background_image
                        .rsplit('/')
                        .next()
                        .unwrap_or_default()
                        .into()
                }
            }
            (4, 1) => s.background_image_fit.clone(),
            (4, 2) => s.background_image_position.clone(),
            (4, 3) => toggle(s.background_image_repeat),
            (4, 4) => format!("{}%", s.background_image_opacity),
            (4, 5) => format!("{}%", s.background_opacity),
            (5, 0) => s.tab_bar.clone(),
            (5, 1) => s.new_tab_position.clone(),
            (5, 2) => s.close_tab_focus.clone(),
            (5, 3) => toggle(s.focus_follows_mouse),
            (5, 4) => toggle(s.window_inherit_font_size),
            (5, 5) => toggle(s.window_inherit_directory),
            (5, 6) => toggle(s.tab_inherit_directory),
            (5, 7) => toggle(s.split_inherit_directory),
            (5, 8) => toggle(s.selection_clear_on_typing),
            (5, 9) => toggle(s.selection_clear_on_copy),
            (5, 10) => s.copy_format.name().into(),
            _ => String::new(),
        }
    }
    fn color_field(&self) -> bool {
        self.page == 1 && matches!(self.row, 0..=3 | 5)
    }
    fn type_hex(&mut self, c: char) {
        if !self.color_field() || !c.is_ascii_hexdigit() {
            return;
        }
        let input = self.hex.get_or_insert_with(String::new);
        input.push(c.to_ascii_lowercase());
        if input.len() != 6 {
            return;
        }
        let v = format!("#{input}");
        self.hex = None;
        let s = &mut self.draft;
        match self.row {
            0 => s.background = v,
            1 => s.foreground = v,
            2 => s.accent = v,
            3 => s.selection = v,
            5 => {
                let colors = Theme::new(s);
                s.palette = colors.palette[..16].iter().map(|&n| hex(n)).collect();
                s.palette[self.ansi] = v
            }
            _ => {}
        }
    }
    fn step(&mut self, delta: i32) {
        self.hex = None;
        let s = &mut self.draft;
        match (self.page, self.row) {
            (1, 7 | 8) => {
                let count = PRESETS.len() + schemes().len();
                let mut index = override_index(s, self.row == 8).unwrap_or(count);
                for _ in 0..=count {
                    index = cycle(index, delta, count + 1);
                    let value = if index == count {
                        ""
                    } else {
                        scheme_name(index)
                    };
                    if self.filter.is_empty() || value.to_lowercase().contains(&self.filter) {
                        let slot = if self.row == 8 {
                            &mut s.dark_theme
                        } else {
                            &mut s.light_theme
                        };
                        *slot = value.into();
                        return;
                    }
                }
                self.error = "No theme matches. Backspace edits the filter.".into()
            }
            (0, 0) => {
                let count = PRESETS.len() + schemes().len();
                let mut index = preset(s).unwrap_or(count - 1);
                for _ in 0..count {
                    index = cycle(index, delta, count);
                    if self.filter.is_empty()
                        || scheme_name(index).to_lowercase().contains(&self.filter)
                    {
                        apply_preset(s, index);
                        return;
                    }
                }
                self.error = "No theme matches. Backspace edits the filter.".into()
            }
            (0, 1) => {
                let i = self.fonts.iter().position(|f| f == &s.font).unwrap_or(0);
                s.font = self.fonts[cycle(i, delta, self.fonts.len())].clone()
            }
            (0, 2) => s.font_size = (s.font_size + delta as f32).clamp(8., 48.),
            (0, 3) => {
                s.line_height =
                    ((s.line_height * 100.).round() + delta as f32 * 5.).clamp(100., 200.) / 100.
            }
            (0, 4) => s.padding = (s.padding as i32 + delta).clamp(0, 32) as u16,
            (0, 5) => {
                let styles = ["block", "bar", "underline"];
                let i = styles.iter().position(|&n| n == s.cursor).unwrap_or(0);
                s.cursor = styles[cycle(i, delta, 3)].into()
            }
            (0, 6) => s.blink = !s.blink,
            (0, 8) => s.ligatures = !s.ligatures,
            (0, 9) => s.contextual_shaping = !s.contextual_shaping,
            (0, 10) => s.bidi = !s.bidi,
            (0, 7) => {
                s.cursor_glide_ms = (s.cursor_glide_ms as i32 + delta * 15).clamp(0, 240) as u16;
                self.replay = true;
            }
            (1, 6) => {
                s.background_opacity =
                    (s.background_opacity as i32 + delta * 5).clamp(10, 100) as u8
            }
            (1, 4) => self.ansi = cycle(self.ansi, delta, 16),
            (2, 0) => {
                let i = self
                    .shells
                    .iter()
                    .position(|(_, cmd)| cmd == &s.shell)
                    .unwrap_or(0);
                s.shell = self.shells[cycle(i, delta, self.shells.len())].1.clone()
            }
            (2, 1) => {
                s.scrollback = s
                    .scrollback
                    .saturating_add_signed(delta as isize * 1000)
                    .min(100_000)
            }
            (2, 2) => s.scroll_speed = (s.scroll_speed as i32 + delta).clamp(1, 12) as u16,
            (2, 3) => s.copy_on_select = !s.copy_on_select,
            (2, 4) => s.osc52_copy = !s.osc52_copy,
            (2, 5) => s.confirm_close = !s.confirm_close,
            (2, 6) => s.shell_integration = !s.shell_integration,
            (2, 7) => s.desktop_notifications = !s.desktop_notifications,
            (2, 8) => s.trust_osc7 = !s.trust_osc7,
            (2, 10) => s.shell_prompt_cursor = !s.shell_prompt_cursor,
            (2, 11) => s.shell_prompt_title = !s.shell_prompt_title,
            (2, 12) | (2, 13) => {
                let (names, item) = if self.row == 12 {
                    (
                        ["never", "unfocused", "always"],
                        &mut s.notify_on_command_finish,
                    )
                } else {
                    (
                        ["bell", "notify", "both"],
                        &mut s.notify_on_command_finish_action,
                    )
                };
                let i = names.iter().position(|v| *v == item).unwrap_or_default();
                *item = names[cycle(i, delta, 3)].into()
            }
            (2, 14) => {
                s.notify_on_command_finish_after_ms = s
                    .notify_on_command_finish_after_ms
                    .saturating_add_signed(delta * 1000)
                    .min(86_400_000)
            }
            (2, 9) => {
                s.grapheme_width_method = if s.grapheme_width_method == "unicode" {
                    "legacy"
                } else {
                    "unicode"
                }
                .into()
            }
            (2, 15) => {
                let names = ["none", "left", "right", "both"];
                let i = names
                    .iter()
                    .position(|v| *v == s.macos_option_as_alt)
                    .unwrap_or_default();
                s.macos_option_as_alt = names[cycle(i, delta, 4)].into()
            }
            (3, 0) => s.vertical_tabs = !s.vertical_tabs,
            (3, 1) => s.restore_session = !s.restore_session,
            (3, 2) => s.inline_images = !s.inline_images,
            (3, 3) => s.tab_icons = !s.tab_icons,
            (3, 4) => {
                let edges = ["top", "bottom", "left", "right", "center"];
                let i = edges
                    .iter()
                    .position(|&n| n == s.quick_terminal_position)
                    .unwrap_or(0);
                s.quick_terminal_position = edges[cycle(i, delta, edges.len())].into()
            }
            (3, 5) => {
                s.quick_terminal_size =
                    (i32::from(s.quick_terminal_size) + delta * 5).clamp(15, 100) as u8
            }
            (3, 6) => s.quick_terminal_autohide = !s.quick_terminal_autohide,
            (3, 7) => s.background_blur = !s.background_blur,
            (3, 8) => {
                s.image_storage_mib =
                    (i32::from(s.image_storage_mib) + delta * 4).clamp(0, 96) as u8
            }
            (3, 9) => s.kitty_local_transfers = !s.kitty_local_transfers,
            (4, 0) => self.error = IMAGE_HELP.into(),
            (4, 1) => {
                let i = FITS
                    .iter()
                    .position(|v| *v == s.background_image_fit)
                    .unwrap_or_default();
                s.background_image_fit = FITS[cycle(i, delta, FITS.len())].into()
            }
            (4, 2) => {
                let i = ANCHORS
                    .iter()
                    .position(|v| *v == s.background_image_position)
                    .unwrap_or(4);
                s.background_image_position = ANCHORS[cycle(i, delta, ANCHORS.len())].into()
            }
            (4, 3) => s.background_image_repeat = !s.background_image_repeat,
            (4, 4) => {
                s.background_image_opacity =
                    (i32::from(s.background_image_opacity) + delta * 5).clamp(0, 1000) as u16
            }
            (4, 5) => {
                s.background_opacity =
                    (i32::from(s.background_opacity) + delta * 5).clamp(10, 100) as u8
            }
            (5, 0) => {
                let names = ["always", "auto", "never"];
                let i = names
                    .iter()
                    .position(|v| *v == s.tab_bar)
                    .unwrap_or_default();
                s.tab_bar = names[cycle(i, delta, 3)].into()
            }
            (5, 1) => {
                s.new_tab_position = if s.new_tab_position == "current" {
                    "end"
                } else {
                    "current"
                }
                .into()
            }
            (5, 2) => {
                s.close_tab_focus = if s.close_tab_focus == "left" {
                    "right"
                } else {
                    "left"
                }
                .into()
            }
            (5, 3) => s.focus_follows_mouse = !s.focus_follows_mouse,
            (5, 4) => s.window_inherit_font_size = !s.window_inherit_font_size,
            (5, 5) => s.window_inherit_directory = !s.window_inherit_directory,
            (5, 6) => s.tab_inherit_directory = !s.tab_inherit_directory,
            (5, 7) => s.split_inherit_directory = !s.split_inherit_directory,
            (5, 8) => s.selection_clear_on_typing = !s.selection_clear_on_typing,
            (5, 9) => s.selection_clear_on_copy = !s.selection_clear_on_copy,
            (5, 10) => {
                let formats = CopyFormat::ALL;
                let i = formats
                    .iter()
                    .position(|v| *v == s.copy_format)
                    .unwrap_or_default();
                s.copy_format = formats[cycle(i, delta, formats.len())]
            }
            _ => {}
        }
    }
    fn activate(&mut self, item: Hit) -> Outcome {
        self.error.clear();
        if !matches!(item, Hit::Step(i, _) | Hit::Field(i) if i==self.row) {
            self.filter.clear()
        }
        match item {
            Hit::Cancel => return Outcome::Cancel,
            Hit::Save if self.hex.is_some() => {
                self.error = "Enter six hex digits, or press Esc to cancel the color edit.".into()
            }
            Hit::Save => return Outcome::Save,
            Hit::Reset => {
                let profiles = std::mem::take(&mut self.draft.profiles);
                self.draft = Settings {
                    profiles,
                    key_tables: std::mem::take(&mut self.draft.key_tables),
                    bindings: std::mem::take(&mut self.draft.bindings),
                    ..Default::default()
                };
                self.hex = None
            }
            Hit::Page(i) => {
                self.page = i;
                self.row = 0;
                self.hex = None;
                self.scroll = 0
            }
            Hit::Field(i) => {
                self.row = i;
                self.hex = None;
                if !self.color_field() {
                    self.step(1)
                }
            }
            Hit::Step(i, delta) => {
                self.row = i;
                self.step(delta)
            }
            Hit::Swatch(i) => {
                self.ansi = i;
                self.page = 1;
                self.row = 5;
                self.hex = None
            }
        }
        Outcome::Edit
    }
    pub fn key(&mut self, k: Key<&str>, mods: ModifiersState) -> Outcome {
        self.error.clear();
        let delta = if mods.shift_key() { -1 } else { 1 };
        match k {
            Key::Named(N::Escape | N::Enter) if !self.filter.is_empty() => self.filter.clear(),
            Key::Named(N::Backspace) if !self.filter.is_empty() => {
                self.filter.pop();
                if !self.filter.is_empty() {
                    self.step(1)
                }
            }
            Key::Character(c)
                if ((self.page == 0 && self.row == 0) || self.preview_mode().is_some())
                    && !command(mods)
                    && self.filter.len() < 50 =>
            {
                self.filter.push_str(&c.to_lowercase());
                if !self
                    .preview_index()
                    .is_some_and(|i| scheme_name(i).to_lowercase().contains(&self.filter))
                {
                    self.step(1)
                }
            }
            Key::Named(N::Space) if !self.filter.is_empty() && self.filter.len() < 50 => {
                self.filter.push(' ');
                self.step(1)
            }
            Key::Named(N::Delete) if self.background_page() => self.draft.background_image.clear(),
            Key::Named(N::Delete) if self.preview_mode().is_some() => {
                self.filter.clear();
                if self.row == 7 {
                    self.draft.light_theme.clear()
                } else {
                    self.draft.dark_theme.clear()
                }
            }
            Key::Named(N::Escape) if self.hex.take().is_none() => return Outcome::Cancel,
            Key::Character(c) if command(mods) && c.eq_ignore_ascii_case("s") => {
                return self.activate(Hit::Save);
            }
            Key::Named(N::Tab) => {
                return self.activate(Hit::Page(cycle(self.page, delta, PAGES.len())));
            }
            Key::Named(N::ArrowLeft) => self.step(-1),
            Key::Named(N::ArrowRight | N::Enter | N::Space) => self.step(1),
            Key::Named(n @ (N::ArrowUp | N::ArrowDown)) => {
                self.hex = None;
                self.filter.clear();
                self.reveal = true;
                self.row = cycle(
                    self.row,
                    if n == N::ArrowDown { 1 } else { -1 },
                    NAMES[self.page].len(),
                );
            }
            Key::Named(N::Backspace) => {
                if let Some(h) = &mut self.hex {
                    h.pop();
                }
            }
            Key::Character(c) if !mods.super_key() => {
                for ch in c.chars() {
                    self.type_hex(ch)
                }
            }
            _ => {}
        }
        Outcome::Edit
    }
    pub fn click(&mut self, (x, y): (i32, i32)) -> Outcome {
        let target = self
            .targets
            .iter()
            .rev()
            .find(|(r, _)| r.contains(x, y))
            .map(|(_, h)| *h);
        target.map_or(Outcome::Edit, |h| self.activate(h))
    }
    pub fn wheel(&mut self, dy: i32) {
        self.scroll = (self.scroll - dy).clamp(0, self.max_scroll)
    }
    pub fn animating(&self) -> bool {
        self.example.moving()
    }
    fn render_sample(&mut self, r: &mut Renderer, area: Rect, t: &Theme) {
        let Rect { x, y, w, h } = area;
        r.rect(x - 1, y - 1, w + 2, h + 2, LINE);
        if !r.paint_wallpaper(area, t.bg) {
            r.rect(x, y, w, h, t.bg);
        }
        let pad = (self.draft.padding as f64 * r.scale).round() as i32;
        let x0 = x + pad;
        let end = x + w - pad;
        let (cw, ch) = (r.cw, r.ch);
        let line = |i: i32| y + pad + i * ch;
        let rows = (h - 2 * pad) / ch;
        let text = |r: &mut Renderer, i: i32, col: i32, s: &str, fg, bold| {
            if i < rows {
                r.text(x0 + cw * col, line(i), s, fg, end, bold)
            }
        };
        text(r, 0, 0, "~/projects", t.palette[6], true);
        text(r, 0, 11, "main", t.palette[5], false);
        if self.page == 0 && self.row >= 9 && rows >= 4 && end - x0 >= 20 * cw {
            text(r, 1, 0, "❯", t.accent, true);
            text(r, 1, 2, "echo 'مرحبا 123'", t.fg, false);
            let start = if self.draft.bidi { 4 } else { 0 };
            text(
                r,
                2,
                if self.draft.bidi { 0 } else { 6 },
                "123",
                t.palette[6],
                false,
            );
            if self.draft.contextual_shaping {
                r.word((x0 + start * cw, line(2)), "مرحبا", 5, 0, t.fg);
            } else if self.draft.bidi {
                text(r, 2, start, "ابحرم", t.fg, false);
            } else {
                text(r, 2, start, "مرحبا", t.fg, false);
            }
            return;
        }
        if rows >= 5 {
            text(r, 1, 0, "❯", t.accent, true);
            text(r, 1, 2, "ls -la", t.fg, false);
            text(r, 2, 0, "src/", t.palette[4], true);
            text(r, 2, 6, "Cargo.toml", t.fg, false);
            text(r, 2, 18, "README.md", t.palette[2], false);
        }
        if rows >= 8 {
            text(r, 4, 0, "❯", t.accent, true);
            text(r, 4, 2, "echo 'Hello, world!'", t.fg, false);
            r.rect(x0, line(5), (13 * cw).min(end - x0), ch, t.selection);
            text(r, 5, 0, "Hello, world!", t.on_selection(), false);
        }
        if rows <= 0 {
            self.example.reset()
        }
        if rows > 0 {
            let last = if rows >= 8 {
                7
            } else if rows >= 5 {
                4
            } else {
                rows - 1
            };
            text(r, last, 0, "❯", t.accent, true);
            let now = Instant::now();
            let target = (x0 + 2 * cw, line(last));
            if std::mem::take(&mut self.replay) {
                self.example.update(
                    ((x0 + 21 * cw).min(end - cw), line((last - 3).max(0))),
                    0,
                    now,
                );
            }
            let (px, py) = self.example.update(target, self.draft.cursor_glide_ms, now);
            if x0 + 3 * cw <= end
                && (self.example.moving()
                    || !self.draft.blink
                    || (self.opened.elapsed().as_millis() / 560).is_multiple_of(2))
            {
                let (dy, width, height) = match self.draft.cursor.as_str() {
                    "underline" => (ch - 2, cw, 2),
                    "bar" => (0, 2, ch),
                    _ => (0, cw, ch),
                };
                r.rect(
                    px.clamp(x0, end - width),
                    py.clamp(y + pad, line(last)) + dy,
                    width,
                    height,
                    t.accent,
                )
            }
        }
    }
    fn preview_panel(&self, r: &mut Renderer, area: Rect, t: &Theme) {
        let Rect { x, y, w, h } = area;
        r.rect(x - 1, y - 1, w + 2, h + 2, LINE);
        r.rect(x, y, w, h, FOCUS);
        let unit = (r.ch / 6).max(1);
        for col in 0..2 {
            let tx = x + 3 * unit + col * w / 2;
            let ty = y + 4 * unit;
            r.rect(tx, ty, w / 2 - 6 * unit, h - 10 * unit, LINE);
            r.rect(tx, ty, w / 2 - 6 * unit, 3 * unit, CARD);
            for row in 0..5 {
                r.rect(
                    tx + 4 * unit,
                    ty + (7 + row * 4) * unit,
                    (w / 3 - (row % 3 + col) * 5 * unit).max(unit),
                    unit,
                    0x4c586c,
                );
            }
        }
        let scaled = |v: i32| v * i32::from(self.draft.quick_terminal_size) / 100;
        let (pw, ph, dx, dy) = match self.draft.quick_terminal_position.as_str() {
            "bottom" => (w, scaled(h), 0, h - scaled(h)),
            "left" => (scaled(w), h, 0, 0),
            "right" => (scaled(w), h, w - scaled(w), 0),
            "center" => (
                scaled(w),
                scaled(h),
                (w - scaled(w)) / 2,
                (h - scaled(h)) / 2,
            ),
            _ => (w, scaled(h), 0, 0),
        };
        r.rect(x + dx, y + dy, pw, ph, t.accent);
        r.rect(x + dx + 2, y + dy + 2, pw - 4, ph - 4, t.bg);
        if pw > 5 * r.cw && ph > r.ch + 6 {
            r.text(
                x + dx + r.cw,
                y + dy + unit,
                "❯",
                t.accent,
                x + dx + pw,
                true,
            );
            r.rect(
                x + dx + 3 * r.cw,
                y + dy + 2 * unit,
                r.cw,
                r.ch - unit,
                t.fg,
            )
        }
    }
    pub fn draw(&mut self, r: &mut Renderer, mouse: (i32, i32)) {
        self.targets.clear();
        r.select_wallpaper(&self.draft);
        r.begin();
        let (cw, ch, gap) = (r.cw, r.ch, r.pad());
        let bar = r.bar();
        let margin = (r.width() / 28).min(4 * cw);
        let width = (r.width() - 2 * margin).min(128 * cw);
        let left = (r.width() - width) / 2;
        let right = left + width;
        let wide = width >= 89 * cw;
        let controls = if wide { width * 52 / 100 } else { width };
        let row_h = ch + 3 * gap;
        let row0 = 3 * bar + gap;
        let preview_w = if wide {
            width - controls - 4 * gap
        } else {
            width
        };
        let preview_x = right - preview_w;
        let row_count = NAMES[self.page].len() as i32;
        let preview_y = if wide {
            row0
        } else {
            row0 + row_h * row_count + bar * 2
        };
        let preview_h = ch * 10 + 2 * gap;
        let bottom = (preview_y + preview_h + 4 * bar).max(row0 + row_h * row_count + 2 * bar);
        self.max_scroll = (bottom - r.height() + 2 * bar).max(0);
        if std::mem::take(&mut self.reveal) {
            let top = self.row as i32 * row_h;
            let available = (r.height() - 2 * bar - row0).max(row_h);
            self.scroll = self.scroll.clamp(top + row_h - available, top);
        }
        self.scroll = self.scroll.clamp(0, self.max_scroll);
        let py = preview_y - self.scroll;
        let theme = active_theme(&self.draft, self.preview_mode());
        let area = Rect {
            x: preview_x,
            y: py + bar,
            w: preview_w,
            h: preview_h,
        };
        let base = Theme::new(&self.draft);
        if self.page == 3 && matches!(self.row, 4..=6) {
            self.example.reset();
            r.text(preview_x, py + gap, "QUICK TERMINAL", DIM, right, true);
            let name = format!(
                "{}  ·  {}%",
                self.draft.quick_terminal_position, self.draft.quick_terminal_size
            );
            r.text(
                (right - name.len() as i32 * cw).max(preview_x + 16 * cw),
                py + gap,
                &name,
                GOLD,
                right,
                false,
            );
            self.preview_panel(r, area, &theme);
            r.text(
                preview_x,
                area.y + area.h + gap * 2,
                QUICK_HELP,
                DIM,
                right,
                false,
            );
            r.text(
                preview_x,
                area.y + area.h + gap * 3 + ch,
                "hioke --quick-terminal",
                INK,
                right,
                false,
            );
        } else {
            let preview_font = self.draft.font.clone();
            r.preview(
                &preview_font,
                self.draft.font_size,
                self.draft.line_height,
                |r| self.render_sample(r, area, &theme),
            );
            r.text(preview_x, py + gap, "LIVE PREVIEW", DIM, right, true);
            let style = self.preview_index().map_or(
                if self.preview_mode().is_some() {
                    "Use base"
                } else {
                    "Custom"
                },
                scheme_name,
            );
            r.text(
                (right - cw * style.chars().count() as i32).max(preview_x + 14 * cw),
                py + gap,
                style,
                GOLD,
                right,
                false,
            );

            if self.background_page() {
                let y = area.y + area.h + gap * 2;
                let status = r
                    .image_status(&self.draft.background_image)
                    .err()
                    .map(str::to_owned);
                let label =
                    status
                        .as_deref()
                        .unwrap_or(if self.draft.background_image.is_empty() {
                            "Drop a PNG or JPEG to preview it"
                        } else {
                            "Delete removes the image"
                        });
                r.text(
                    preview_x,
                    y,
                    label,
                    if status.is_some() { GOLD } else { DIM },
                    right,
                    false,
                );
                r.text(preview_x, y + ch + gap, PASTE_HELP, DIM, right, false);
            } else {
                let editable = self.preview_mode().is_none() || self.preview_index().is_none();
                let sw = preview_w / 8;
                let sy = area.y + area.h + 2 * gap;
                for i in 0..16 {
                    let x = preview_x + (i % 8) * sw;
                    let y = sy + (i / 8) * (ch + 4);
                    let b = Rect {
                        x,
                        y,
                        w: sw - 3,
                        h: ch,
                    };
                    if editable
                        && (b.contains(mouse.0, mouse.1)
                            || (self.page == 1 && self.ansi == i as usize))
                    {
                        r.rect(x - 2, y - 2, sw + 1, ch + 4, INK)
                    }
                    r.rect(x, y, b.w, b.h, theme.palette[i as usize]);
                    if editable {
                        self.targets.push((b, Hit::Swatch(i as usize)));
                    }
                }
                r.text(
                    preview_x,
                    sy + 2 * ch + 2 * gap,
                    if editable {
                        "Select a swatch to edit its color"
                    } else {
                        "Desktop override · base colors unchanged"
                    },
                    DIM,
                    right,
                    false,
                );
            }
        }
        let start = row0 - self.scroll;
        for (i, &label) in NAMES[self.page].iter().enumerate() {
            let y = start + i as i32 * row_h;
            let b = Rect {
                x: left,
                y,
                w: controls,
                h: row_h - 2,
            };
            let hover = b.contains(mouse.0, mouse.1);
            let active = i == self.row;
            r.rect(
                left,
                y,
                b.w,
                b.h,
                if active || hover { FOCUS } else { CARD },
            );
            if active {
                r.rect(left, y, 3, b.h, GOLD)
            }
            let ty = y + (b.h - ch) / 2;
            let value = self.value(i);
            let split = left + (controls * 43 / 100);
            let tail = left + controls;
            r.text(
                left + 2 * gap,
                ty,
                label,
                if active { INK } else { DIM },
                split,
                true,
            );
            self.targets.push((b, Hit::Field(i)));
            if self.page == 1 && matches!(i, 0..=3 | 5) {
                let color = match i {
                    0 => base.bg,
                    1 => base.fg,
                    2 => base.accent,
                    3 => base.selection,
                    _ => base.palette[self.ansi],
                };
                r.rect(tail - cw * 14, ty, ch, ch, color);
                r.text(tail - 10 * cw, ty, &value, INK, tail, false)
            } else if self.background_page() && i == 0 {
                r.text(split + cw, ty, &value, GOLD, tail - cw, false);
            } else if matches!(
                (self.page, i),
                (5, 3..=9)
                    | (4, 3)
                    | (0, 6 | 8..=10)
                    | (2, 3..=8 | 10 | 11)
                    | (3, 0..=3 | 6 | 7 | 9)
            ) {
                let on = value == "On";
                let x = tail - 8 * cw;
                r.rect(x, ty, 6 * cw, ch, if on { GOLD } else { LINE });
                r.rect(
                    if on { x + 4 * cw } else { x + 2 },
                    ty + 2,
                    2 * cw - 2,
                    ch - 4,
                    if on { BG } else { DIM },
                );
            } else {
                let arrows = (tail - split - 6 * cw).max(1);
                let vx = split + 3 * cw + (arrows - value.chars().count() as i32 * cw).max(0) / 2;
                r.text(vx, ty, &value, INK, tail - 3 * cw, false);
                for (ax, d, s) in [(split, -1, "‹"), (tail - 3 * cw, 1, "›")] {
                    let a = Rect {
                        x: ax,
                        y,
                        w: 3 * cw,
                        h: b.h,
                    };
                    r.text(
                        ax + cw,
                        ty,
                        s,
                        if a.contains(mouse.0, mouse.1) {
                            INK
                        } else {
                            GOLD
                        },
                        ax + a.w,
                        true,
                    );
                    self.targets.push((a, Hit::Step(i, d)))
                }
            }
        }
        let hint = start + row_h * NAMES[self.page].len() as i32 + gap;
        if !self.filter.is_empty() {
            r.text(
                left,
                hint,
                &format!("Theme filter  {}▏  ·  Enter to finish", self.filter),
                GOLD,
                left + controls,
                false,
            )
        } else if self.page == 1 && self.color_field() {
            r.text(
                left,
                hint,
                "Type a six-digit hex value to replace the color.",
                DIM,
                left + controls,
                false,
            )
        } else {
            r.text(
                left,
                hint,
                HINTS[self.page][self.row],
                DIM,
                left + controls,
                false,
            )
        }
        // Fixed header and footer keep Save and Cancel reachable while scrolling.
        r.rect(0, 0, r.width(), row0 - gap, BG);
        r.text(left, bar / 2, "HIOKE", GOLD, right, true);
        r.text(left + 7 * cw, bar / 2, "/  Settings", INK, right, true);
        let nav = 2 * bar;
        r.rect(left, nav + bar - 1, width, 1, LINE);
        let tab = (width / PAGES.len() as i32).min(16 * cw);
        for (i, label) in PAGES.iter().enumerate() {
            let label = if tab < 11 * cw {
                ["Font", "Color", "Shell", "Tabs", "Image", "Input"][i]
            } else {
                *label
            };
            let b = Rect {
                x: left + i as i32 * tab,
                y: nav,
                w: tab,
                h: bar,
            };
            let active = i == self.page;
            let x = b.x + (tab - cw * label.len() as i32).max(0) / 2;
            r.text(
                x,
                nav + gap,
                label,
                if active || b.contains(mouse.0, mouse.1) {
                    INK
                } else {
                    DIM
                },
                b.x + tab,
                active,
            );
            if active {
                r.rect(b.x, nav + bar - 2, tab, 2, GOLD)
            }
            self.targets.push((b, Hit::Page(i)))
        }
        let footer = r.height() - 2 * bar;
        r.rect(0, footer, r.width(), 2 * bar, BG);
        r.rect(left, footer, width, 1, LINE);
        let by = footer + bar / 2;
        let button = (width / 3).min(12 * cw);
        for (x, label, action) in [
            (left, "Defaults", Hit::Reset),
            (right - 2 * button - gap, "Cancel", Hit::Cancel),
            (right - button, "Save", Hit::Save),
        ] {
            let b = Rect {
                x,
                y: by,
                w: button,
                h: bar,
            };
            let hover = b.contains(mouse.0, mouse.1);
            let save = matches!(action, Hit::Save);
            r.rect(
                x,
                by,
                button,
                bar,
                if save {
                    if hover { 0xffcd9c } else { GOLD }
                } else if hover {
                    FOCUS
                } else {
                    CARD
                },
            );
            r.text(
                x + (button - label.len() as i32 * cw).max(0) / 2,
                by + gap,
                label,
                if save { BG } else { INK },
                x + button,
                true,
            );
            self.targets.push((b, action))
        }
        if !self.error.is_empty() {
            r.text(left, footer - ch, &self.error, 0xff9999, right, true)
        } else if width > 82 * cw {
            r.text(
                left + button + 3 * gap,
                by + gap,
                FOOTER,
                DIM,
                right - 2 * button - gap,
                false,
            )
        }
        if self.max_scroll > 0 {
            let height = (footer - row0).max(10);
            let thumb = height * height / (height + self.max_scroll);
            r.rect(
                r.width() - 6,
                row0 + (height - thumb) * self.scroll / self.max_scroll,
                3,
                thumb,
                DIM,
            );
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_theme_name_still_selects_the_builtin_preset() {
        for name in ["Ember", "hioke"] {
            let settings = Settings {
                dark_theme: name.into(),
                ..Default::default()
            };
            assert_eq!(override_index(&settings, true), Some(0));
        }
        assert!(theme_names().any(|name| name == "Ember (community)"));
    }

    #[test]
    fn each_setting_has_help() {
        for (page, fields) in NAMES.iter().enumerate() {
            assert_eq!(fields.len(), HINTS[page].len(), "{}", PAGES[page]);
        }
    }

    #[test]
    fn background_preview_edits_and_cancellation() {
        let base = Settings::default();
        let mut e = Editor::new(&base, 16., vec![]);
        e.image_path("relative");
        assert!(!e.error.is_empty());
        e.image_path("/tmp/white space.png\n");
        assert_eq!(e.value(0), "white space.png");
        for i in 1..=5 {
            e.activate(Hit::Step(i, if i < 4 { 1 } else { -1 }));
        }
        assert_eq!(e.value(1), "cover");
        assert_eq!(e.value(2), "center-right");
        assert!(e.draft.background_image_repeat);
        assert_eq!(e.draft.background_image_opacity, 95);
        assert_eq!(e.draft.background_opacity, 95);
        e.key(Key::Named(N::Delete), ModifiersState::empty());
        assert!(e.draft.background_image.is_empty());
        assert_eq!(e.activate(Hit::Cancel), Outcome::Cancel);
        assert_eq!(base, Settings::default());
    }
    #[test]
    fn desktop_overrides_leave_base_palette_intact() {
        let base = Settings::default();
        let mut editor = Editor::new(&base, 16., vec![]);
        editor.page = 1;
        editor.row = 7;
        for key in ["d", "a", "y", "l", "i", "g", "h", "t"] {
            editor.key(Key::Character(key), ModifiersState::empty());
        }
        assert_eq!(editor.draft.light_theme, "Daylight");
        assert!(!active_theme(&editor.draft, Some(false)).dark());
        assert!(active_theme(&editor.draft, Some(true)).dark());
        assert_eq!(active_theme(&editor.draft, None).bg, Theme::new(&base).bg);
        editor.key(Key::Named(N::Delete), ModifiersState::empty());
        assert_eq!(editor.draft, base);
    }
    #[test]
    fn search_palettes_and_clear_filter() {
        assert_eq!(schemes().len(), 819);
        let mut editor = Editor::new(&Settings::default(), 16., vec![]);
        for c in ["m", "o", "c", "h", "a"] {
            editor.key(Key::Character(c), ModifiersState::empty());
        }
        assert!(editor.value(0).to_lowercase().contains("mocha"));
        assert_eq!(editor.draft.palette.len(), 16);
        assert_eq!(
            editor.key(Key::Named(N::Escape), ModifiersState::empty()),
            Outcome::Edit
        );
        assert_eq!(
            editor.key(Key::Named(N::Escape), ModifiersState::empty()),
            Outcome::Cancel
        );
    }
    #[test]
    fn changes_remain_in_draft() {
        let s = Settings::default();
        let mut e = Editor::new(&s, 16., vec!["Hack".into()]);
        e.activate(Hit::Step(2, 1));
        assert_eq!(e.draft.font_size, 17.);
        assert_eq!(s.font_size, 16.);
        e.activate(Hit::Swatch(4));
        for c in "deadbe".chars() {
            e.type_hex(c)
        }
        assert_eq!(e.draft.palette[4], "#deadbe");
        assert!(s.palette.is_empty());
        assert_eq!(e.activate(Hit::Cancel), Outcome::Cancel)
    }
    #[test]
    fn partial_color_does_not_save() {
        let mut e = Editor::new(&Settings::default(), 16., vec![]);
        e.activate(Hit::Page(1));
        e.type_hex('a');
        assert_eq!(e.activate(Hit::Save), Outcome::Edit);
        assert!(!e.error.is_empty());
        e.activate(Hit::Reset);
        assert_eq!(e.activate(Hit::Save), Outcome::Save)
    }
}
