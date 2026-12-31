//! Command shortcuts, the menu bar and Option-key text. One table supplies
//! the shortcuts, their labels in the palette and those in the menus.
use super::*;
use ember_macos::menu::{self, Item, Menu, System};
use winit::{
    event::Modifiers,
    keyboard::{KeyLocation, ModifiersKeyState},
    platform::modifier_supplement::KeyEventExtModifierSupplement,
};

const KEYS: &[(Action, &str)] = &[
    (New, "Cmd T"),
    (NewWindow, "Cmd N"),
    (Close, "Cmd W"),
    (CloseTab, "Cmd Option W"),
    (WindowClose, "Cmd Shift W"),
    (Vertical, "Cmd D"),
    (Horizontal, "Cmd Shift D"),
    (Copy, "Cmd C"),
    (Paste, "Cmd V"),
    (All, "Cmd A"),
    (ClearScreen, "Cmd K"),
    (Search, "Cmd F"),
    (FindSelection, "Cmd E"),
    (Preferences, "Cmd ,"),
    (Reload, "Cmd Shift ,"),
    (Palette, "Cmd Shift P"),
    (Larger, "Cmd +"),
    (Smaller, "Cmd -"),
    (Reset, "Cmd 0"),
    (Next, "Cmd Shift ]"),
    (Prev, "Cmd Shift ["),
    (Right, "Cmd Shift →"),
    (Left, "Cmd Shift ←"),
    (Focus, "Cmd ]"),
    (PreviousPane, "Cmd ["),
    (Zoom, "Cmd Shift Enter"),
    (Full, "Ctrl Cmd F"),
    (Inspect, "Cmd Option I"),
    (TabOverview, "Cmd Shift \\"),
    (ListTabs, "Cmd Shift B"),
    (Profiles, "Cmd Shift O"),
    (SaveSession, "Cmd S"),
    (LoadSession, "Cmd Shift Y"),
    (Detach(false), "Cmd Shift M"),
    (Rename, "Cmd Shift R"),
    (QuickTerminal, "Cmd Shift Space"),
    (PreviousPrompt, "Cmd ↑"),
    (NextPrompt, "Cmd ↓"),
    (Top, "Cmd Home"),
    (Bottom, "Cmd End"),
    (Page(true), "Cmd PgUp"),
    (Page(false), "Cmd PgDown"),
];
pub(super) fn label(action: Action, other: &'static str) -> &'static str {
    KEYS.iter()
        .find(|(a, _)| *a == action)
        .map_or(other, |(_, keys)| keys)
}

#[derive(Debug, PartialEq)]
enum Command {
    Run(Action),
    Pane(i32, i32, bool),
    Tab(usize),
    Find(bool),
    Send(&'static [u8]),
}
// The base key keeps shortcuts independent of Shift and Option characters.
fn base(e: &KeyEvent) -> Key {
    match e.key_without_modifiers() {
        // Command switches Cyrillic and similar layouts to Latin letters.
        Key::Character(c) if !c.is_ascii() => e.logical_key.clone(),
        key => key,
    }
}
fn chord(key: &Key<&str>, mods: Mods) -> Option<String> {
    let name = match key {
        Key::Character(c) => c.to_uppercase(),
        Key::Named(n) => match n {
            N::Enter => "Enter",
            N::Space => "Space",
            N::Home => "Home",
            N::End => "End",
            N::PageUp => "PgUp",
            N::PageDown => "PgDown",
            N::ArrowUp => "↑",
            N::ArrowDown => "↓",
            N::ArrowLeft => "←",
            N::ArrowRight => "→",
            _ => return None,
        }
        .into(),
        _ => return None,
    };
    let mut chord = String::new();
    for (on, tag) in [
        (mods.control_key(), "Ctrl "),
        (mods.super_key(), "Cmd "),
        (mods.alt_key(), "Option "),
        (mods.shift_key(), "Shift "),
    ] {
        if on {
            chord += tag
        }
    }
    Some(chord + &name)
}
fn command(key: &Key<&str>, mods: Mods) -> Option<Command> {
    if !mods.super_key() {
        return None;
    }
    let (shift, plain) = (mods.shift_key(), mods == Mods::SUPER);
    if (mods - Mods::SHIFT) == Mods::SUPER | Mods::ALT {
        let direction = match key {
            Key::Named(N::ArrowLeft) => Some((-1, 0)),
            Key::Named(N::ArrowRight) => Some((1, 0)),
            Key::Named(N::ArrowUp) => Some((0, -1)),
            Key::Named(N::ArrowDown) => Some((0, 1)),
            _ => None,
        };
        if let Some((x, y)) = direction {
            return Some(Command::Pane(x, y, shift));
        }
    }
    if plain {
        // The usual text-editing keys, as the bytes that shells bind.
        match key {
            Key::Named(N::ArrowLeft) => return Some(Command::Send(b"\x01")),
            Key::Named(N::ArrowRight) => return Some(Command::Send(b"\x05")),
            Key::Named(N::Backspace) => return Some(Command::Send(b"\x15")),
            Key::Named(N::Enter) => return Some(Command::Run(Full)),
            Key::Character(c) => {
                if let Ok(n @ 1..=9) = c.parse::<usize>() {
                    return Some(Command::Tab(n));
                }
            }
            _ => {}
        }
    }
    let chord = chord(key, mods)?;
    let chord = match chord.as_str() {
        "Cmd G" | "Cmd Shift G" => return Some(Command::Find(shift)),
        // Plus is a shifted key on many layouts.
        "Cmd =" | "Cmd Shift =" | "Cmd Shift +" => "Cmd +",
        other => other,
    };
    KEYS.iter()
        .find(|(_, keys)| *keys == chord)
        .map(|(action, _)| Command::Run(*action))
}

/// Whether the held Option key means Alt rather than typing a symbol.
pub(super) fn option_is_alt(s: &Settings, mods: &Modifiers) -> bool {
    let held = |state| state == ModifiersKeyState::Pressed;
    match s.macos_option_as_alt.as_str() {
        "both" => true,
        "left" => held(mods.lalt_state()),
        "right" => held(mods.ralt_state()),
        _ => false,
    }
}
impl Ui {
    /// Command never types text. Returns true when the key is used up.
    pub(super) fn command_key(&mut self, e: &KeyEvent) -> bool {
        let mode = self.active().mode();
        if !self.mods.super_key() {
            // Word movement, unless an application asks for the exact key.
            if self.mods == Mods::ALT
                && !mode.intersects(Mode::KITTY_KEYBOARD_PROTOCOL | Mode::ALT_SCREEN | Mode::VI)
                && self.active().ended.is_none()
            {
                let bytes: &[u8] = match e.logical_key {
                    Key::Named(N::ArrowLeft) => b"\x1bb",
                    Key::Named(N::ArrowRight) => b"\x1bf",
                    _ => return false,
                };
                self.type_bytes(bytes);
                return true;
            }
            return false;
        }
        match command(&base(e).as_ref(), self.mods) {
            Some(Command::Run(a)) => {
                if !e.repeat || matches!(a, Larger | Smaller | Next | Prev | Focus | Page(_)) {
                    self.action(a)
                }
            }
            Some(Command::Pane(x, y, swap)) => {
                if self.tabs[self.tab].panes.len() > 1 {
                    self.focus_split(x, y, swap)
                }
            }
            // Command 9 is the last tab, as in browsers.
            Some(Command::Tab(9)) => self.switch(self.tabs.len() - 1),
            Some(Command::Tab(n)) => self.switch(n - 1),
            Some(Command::Find(_)) => self.action(Search),
            Some(Command::Send(bytes)) => {
                if self.active().ended.is_none() && !mode.contains(Mode::VI) {
                    self.type_bytes(bytes)
                }
            }
            // Applications with the Kitty protocol can bind other Command keys.
            None => return !mode.intersects(Mode::KITTY_KEYBOARD_PROTOCOL),
        }
        self.window.request_redraw();
        true
    }
    fn type_bytes(&mut self, bytes: &[u8]) {
        if self.active().read_only {
            self.alert("Pane is read-only")
        } else {
            self.send(bytes)
        }
    }
    /// Command keys inside a search or name field. Editing keys were handled.
    pub(super) fn overlay_command(&mut self, e: &KeyEvent) -> bool {
        if !self.mods.super_key() {
            return false;
        }
        match command(&base(e).as_ref(), self.mods) {
            Some(Command::Find(newer)) if self.overlay == Overlay::Find => {
                self.find(true, newer, false)
            }
            Some(Command::Run(Copy)) if self.overlay == Overlay::Find => self.action(Copy),
            Some(Command::Run(a @ (TabOverview | Palette)))
                if (self.overlay == Overlay::Overview) == (a == TabOverview)
                    && matches!(self.overlay, Overlay::Overview | Overlay::Commands) =>
            {
                self.overlay = Overlay::None
            }
            Some(Command::Run(WindowClose | Close)) => self.overlay = Overlay::None,
            _ => {}
        }
        self.window.request_redraw();
        true
    }
    /// Modifiers for the encoder. Option that typed a symbol is used up.
    pub(super) fn typed_mods(&self, e: &KeyEvent) -> Mods {
        if self.option_alt || !matches!(e.logical_key, Key::Character(_) | Key::Dead(_)) {
            self.mods
        } else {
            self.mods - Mods::ALT
        }
    }
    /// Option and a digit switches tabs only while Option means Alt.
    pub(super) fn digit_mods(&self, e: &KeyEvent) -> bool {
        self.option_alt && e.location != KeyLocation::Numpad
    }
}

#[derive(Clone, Copy)]
enum Choice {
    Run(Action),
    Guide,
    Quit,
}
const GUIDE: &str = "https://github.com/countradooku/ember-terminal/blob/main/GUIDE.md";
const BAR: &[(&str, &[Entry])] = &[
    (
        "Ember",
        &[
            Entry::System("About Ember", System::About),
            Entry::Line,
            Entry::Run("Settings…", Preferences),
            Entry::Run("Open Configuration File", OpenConfig),
            Entry::Run("Reload Configuration", Reload),
            Entry::Line,
            Entry::System("Services", System::Services),
            Entry::Line,
            Entry::System("Hide Ember", System::Hide),
            Entry::System("Hide Others", System::HideOthers),
            Entry::System("Show All", System::ShowAll),
            Entry::Line,
            Entry::Other("Quit Ember", "Cmd Q", Choice::Quit),
        ],
    ),
    (
        "Shell",
        &[
            Entry::Run("New Tab", New),
            Entry::Run("New Window", NewWindow),
            Entry::Run("Open Shell Profile…", Profiles),
            Entry::Line,
            Entry::Run("Split Right", Vertical),
            Entry::Run("Split Below", Horizontal),
            Entry::Run("Split Left", SplitLeft),
            Entry::Run("Split Above", SplitAbove),
            Entry::Line,
            Entry::Run("Save Session", SaveSession),
            Entry::Run("Restore Saved Session", LoadSession),
            Entry::Run("Export Scrollback", Export),
            Entry::Line,
            Entry::Run("Close Pane", Close),
            Entry::Run("Close Tab", CloseTab),
            Entry::Run("Close Window", WindowClose),
        ],
    ),
    (
        "Edit",
        &[
            Entry::Run("Copy", Copy),
            Entry::Run("Paste", Paste),
            Entry::Run("Select All", All),
            Entry::Run("Select Last Command Output", Output),
            Entry::Line,
            Entry::Run("Find…", Search),
            Entry::Run("Find Selection", FindSelection),
            Entry::Line,
            Entry::Run("Clear Screen and Scrollback", ClearScreen),
        ],
    ),
    (
        "View",
        &[
            Entry::Run("Command Palette", Palette),
            Entry::Run("Tab Overview", TabOverview),
            Entry::Run("Terminal Inspector", Inspect),
            Entry::Line,
            Entry::Run("Bigger", Larger),
            Entry::Run("Smaller", Smaller),
            Entry::Run("Default Size", Reset),
            Entry::Line,
            Entry::Run("Previous Prompt", PreviousPrompt),
            Entry::Run("Next Prompt", NextPrompt),
            Entry::Line,
            Entry::Run("Toggle Full Screen", Full),
        ],
    ),
    (
        "Window",
        &[
            Entry::System("Minimize", System::Minimize),
            Entry::System("Zoom", System::Zoom),
            Entry::Line,
            Entry::Run("Quick Terminal", QuickTerminal),
            Entry::Line,
            Entry::Run("Next Tab", Next),
            Entry::Run("Previous Tab", Prev),
            Entry::Run("Rename Tab…", Rename),
            Entry::Run("Move Tab to New Window", Detach(false)),
            Entry::Run("Merge All Windows", MergeWindows),
            Entry::Line,
            Entry::Run("Next Pane", Focus),
            Entry::Run("Previous Pane", PreviousPane),
            Entry::Run("Zoom Pane", Zoom),
            Entry::Line,
            Entry::System("Bring All to Front", System::ToFront),
        ],
    ),
    (
        "Help",
        &[Entry::Other("Ember User Guide", "", Choice::Guide)],
    ),
];
enum Entry {
    Line,
    System(&'static str, System),
    Run(&'static str, Action),
    Other(&'static str, &'static str, Choice),
}
fn choices() -> impl Iterator<Item = Choice> {
    BAR.iter()
        .flat_map(|(_, rows)| *rows)
        .filter_map(|e| match e {
            Entry::Run(_, a) => Some(Choice::Run(*a)),
            Entry::Other(_, _, c) => Some(*c),
            _ => None,
        })
}
pub(super) fn install_menu(proxy: EventLoopProxy<AppEvent>) {
    let mut next = 0..;
    let menus = BAR
        .iter()
        .map(|(title, rows)| Menu {
            title,
            items: rows
                .iter()
                .map(|row| match row {
                    Entry::Line => Item::Separator,
                    Entry::System(name, action) => Item::System(name, *action),
                    Entry::Run(name, a) => Item::Action(name, label(*a, ""), next.next().unwrap()),
                    Entry::Other(name, keys, _) => Item::Action(name, keys, next.next().unwrap()),
                })
                .collect(),
        })
        .collect();
    menu::install(menus, move |index| {
        let _ = proxy.send_event(AppEvent::Menu(index));
    });
}
impl windows::App {
    pub(super) fn menu_choice(&mut self, index: usize) -> Option<usize> {
        let choice = choices().nth(index)?;
        if matches!(choice, Choice::Guide) {
            let mut cmd = platform::opener(false);
            cmd.arg(GUIDE);
            if let Ok(mut child) = cmd.spawn() {
                std::thread::spawn(move || child.wait());
            }
            return None;
        }
        let window = self.front()?;
        let sessions = self.sessions();
        let confirm = self.confirm_quit();
        let ui = self.window(window);
        let modal = matches!(
            ui.overlay,
            Overlay::Confirm
                | Overlay::ConfirmAll
                | Overlay::ConfirmTabs(..)
                | Overlay::ConfirmLocked(..)
                | Overlay::ConfirmPaste
        );
        match choice {
            Choice::Quit => {
                let locked = ui.tabs.iter().any(|t| t.panes.iter().any(|p| p.read_only));
                // A second Command Q confirms.
                if (locked || confirm && sessions > 1) && ui.overlay != Overlay::ConfirmAll {
                    if ui.editor.is_some() {
                        let _ = ui.setting_outcome(Outcome::Cancel);
                    }
                    ui.action(CloseAll);
                } else {
                    ui.request = Some(Request::CloseAll)
                }
            }
            Choice::Run(Paste) if ui.editor.is_some() => ui.paste_image_path(),
            Choice::Run(Paste) => ui.paste(Kind::Clipboard),
            Choice::Run(a) if ui.editor.is_none() && !modal => ui.action(a),
            _ => {}
        }
        ui.window.request_redraw();
        Some(window)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn command_table() {
        let run = |k: Key<&str>, mods| command(&k, mods);
        let cmd = Mods::SUPER;
        assert_eq!(run(Key::Character("t"), cmd), Some(Command::Run(New)));
        assert_eq!(run(Key::Character("t"), Mods::CONTROL), None);
        assert_eq!(run(Key::Character("="), cmd), Some(Command::Run(Larger)));
        assert_eq!(
            run(Key::Character("d"), cmd | Mods::SHIFT),
            Some(Command::Run(Horizontal))
        );
        assert_eq!(run(Key::Character("3"), cmd), Some(Command::Tab(3)));
        assert_eq!(
            run(Key::Named(N::ArrowLeft), cmd | Mods::ALT | Mods::SHIFT),
            Some(Command::Pane(-1, 0, true))
        );
        assert_eq!(
            run(Key::Named(N::ArrowLeft), cmd),
            Some(Command::Send(b"\x01"))
        );
        assert_eq!(
            run(Key::Character("f"), cmd | Mods::CONTROL),
            Some(Command::Run(Full))
        );
        assert_eq!(run(Key::Character("j"), cmd), None);
    }
    #[test]
    fn every_shortcut_is_reachable_and_unique() {
        let mut seen = std::collections::HashSet::new();
        for (action, keys) in KEYS {
            assert!(seen.insert(keys), "{keys}");
            let mut mods = Mods::empty();
            let mut key = Key::Character("");
            for part in keys.split(' ') {
                match part {
                    "Cmd" => mods |= Mods::SUPER,
                    "Ctrl" => mods |= Mods::CONTROL,
                    "Option" => mods |= Mods::ALT,
                    "Shift" => mods |= Mods::SHIFT,
                    "Enter" => key = Key::Named(N::Enter),
                    "Space" => key = Key::Named(N::Space),
                    "Home" => key = Key::Named(N::Home),
                    "End" => key = Key::Named(N::End),
                    "PgUp" => key = Key::Named(N::PageUp),
                    "PgDown" => key = Key::Named(N::PageDown),
                    "↑" => key = Key::Named(N::ArrowUp),
                    "↓" => key = Key::Named(N::ArrowDown),
                    "←" => key = Key::Named(N::ArrowLeft),
                    "→" => key = Key::Named(N::ArrowRight),
                    c => key = Key::Character(c),
                }
            }
            assert_eq!(command(&key, mods), Some(Command::Run(*action)), "{keys}");
        }
    }
    #[test]
    fn menu_rows_map_to_choices() {
        let rows = BAR
            .iter()
            .flat_map(|(_, rows)| *rows)
            .filter(|e| matches!(e, Entry::Run(..) | Entry::Other(..)))
            .count();
        assert_eq!(choices().count(), rows);
        assert!(matches!(choices().next(), Some(Choice::Run(Preferences))));
    }
}
