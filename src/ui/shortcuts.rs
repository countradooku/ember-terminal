use super::*;
use std::collections::BTreeMap;
type Table = BTreeMap<String, String>;
const MAX_DEPTH: usize = 16;

#[derive(Debug, PartialEq)]
enum Parameter<'a> {
    Send(&'static str, &'a str),
    Cursor(N),
    CursorPair(&'a str, &'a str),
    TerminalTitle,
    Font(f32),
    FontDelta(f32),
    Invoke(Action),
    Prompt(i32),
    Adjust(hioke_copy::Motion),
    Navigate(bool),
    EndSearch,
    Inspector(bool),
    MoveTab(i32),
    FocusSplit(i32, i32),
    ResizeSplit(bool, i32),
    Write(Action, AfterExport),
    Tab(usize),
    Lines(i32),
    Pages(f32),
    Row(usize),
    Search(&'a str),
    Title(&'a str, &'a str),
}
impl<'a> Parameter<'a> {
    fn parse(value: &'a str) -> Option<Self> {
        match value {
            "copy_title_to_clipboard" => return Some(Self::TerminalTitle),
            "toggle_command_palette" => return Some(Self::Invoke(Action::Palette)),
            "inspector:show" => return Some(Self::Inspector(true)),
            "inspector:hide" => return Some(Self::Inspector(false)),
            "inspector:toggle" => return Some(Self::Invoke(Action::Inspect)),
            "open_config:os_open" => return Some(Self::Invoke(Action::OpenConfig)),
            "open_config:new_window" => return Some(Self::Invoke(Action::EditConfig)),
            "show_on_screen_keyboard" => return Some(Self::Invoke(Action::Keyboard)),
            "close_tab:this" => return Some(Self::Invoke(Action::CloseTab)),
            "close_tab:right" => return Some(Self::Invoke(Action::CloseOthers(true))),
            "close_tab:other" => return Some(Self::Invoke(Action::CloseOthers(false))),
            "start_search" => return Some(Self::Invoke(Action::Search)),
            "search_selection" => return Some(Self::Invoke(Action::FindSelection)),
            "end_search" => return Some(Self::EndSearch),
            "clear_screen" => return Some(Self::Invoke(Action::ClearScreen)),
            _ => {}
        }
        let (kind, arg) = value.split_once(':')?;
        let direction = |arg: &str| {
            Some(match arg {
                "left" => (-1, 0),
                "right" => (1, 0),
                "up" => (0, -1),
                "down" => (0, 1),
                _ => return None,
            })
        };
        if arg.len() > 4096 {
            return None;
        }
        Some(match kind {
            "increase_font_size" | "decrease_font_size" => {
                let delta = arg
                    .parse::<f32>()
                    .ok()
                    .filter(|n| (0.1..=48.).contains(n))?;
                Self::FontDelta(if kind == "increase_font_size" {
                    delta
                } else {
                    -delta
                })
            }
            "navigate_search" => Self::Navigate(match arg {
                "next" => true,
                "previous" => false,
                _ => return None,
            }),
            "copy_to_clipboard" => Self::Invoke(Action::CopyAs(CopyFormat::parse(arg)?)),
            "adjust_selection" => Self::Adjust(hioke_copy::Motion::parse(arg)?),
            "jump_to_prompt" => Self::Prompt(
                arg.parse::<i32>()
                    .ok()
                    .filter(|v| *v != 0 && v.unsigned_abs() <= 65535)?,
            ),
            "move_tab" => Self::MoveTab(arg.parse().ok()?),
            "goto_window" => Self::Invoke(Action::NextWindow(match arg {
                "next" => true,
                "previous" => false,
                _ => return None,
            })),
            "goto_split" => match arg {
                "previous" => Self::Invoke(Action::PreviousPane),
                "next" => Self::Invoke(Action::Focus),
                _ => {
                    let (x, y) = direction(arg)?;
                    Self::FocusSplit(x, y)
                }
            },
            "new_split" => Self::Invoke(match arg {
                "auto" => Action::SplitAuto,
                "right" => Action::Vertical,
                "down" => Action::Horizontal,
                "left" => Action::SplitLeft,
                "up" => Action::SplitAbove,
                _ => return None,
            }),
            "resize_split" => {
                let (dir, px) = arg.split_once(',')?;
                let (x, y) = direction(dir)?;
                let px = px.parse::<i32>().ok().filter(|v| (1..=65535).contains(v))?;
                Self::ResizeSplit(y != 0, (x + y) * px)
            }
            "write_screen_file" | "write_selection_file" | "write_scrollback_file" => {
                let target = match kind {
                    "write_screen_file" => Action::ExportScreen,
                    "write_selection_file" => Action::ExportSelection,
                    _ => Action::Export,
                };
                let after = match arg {
                    "copy" => AfterExport::Copy,
                    "paste" => AfterExport::Paste,
                    "open" => AfterExport::Open,
                    "save" => AfterExport::Save,
                    _ => return None,
                };
                Self::Write(target, after)
            }
            "cursor_key" if arg.contains(',') => {
                let (normal, app) = arg.split_once(',')?;
                Self::CursorPair(normal, app)
            }
            "cursor_key" => Self::Cursor(match arg {
                "up" => N::ArrowUp,
                "down" => N::ArrowDown,
                "left" => N::ArrowLeft,
                "right" => N::ArrowRight,
                "home" => N::Home,
                "end" => N::End,
                _ => return None,
            }),
            "text" => Self::Send("", arg),
            "esc" => Self::Send("\x1b", arg),
            "csi" => Self::Send("\x1b[", arg),
            "set_font_size" => Self::Font(arg.parse().ok().filter(|v| (8.0..=48.).contains(v))?),
            "goto_tab" => Self::Tab(arg.parse().ok().filter(|v| (1..=64).contains(v))?),
            "scroll_page_lines" => Self::Lines(
                arg.parse()
                    .ok()
                    .filter(|v| (-2000000..=2000000).contains(v))?,
            ),
            "scroll_page_fractional" => {
                Self::Pages(arg.parse().ok().filter(|v| (-100.0..=100.0).contains(v))?)
            }
            "scroll_to_row" => Self::Row(arg.parse().ok().filter(|v| *v <= 2000000)?),
            "search" if !arg.is_empty() && !arg.contains(char::is_control) => Self::Search(arg),
            "set_window_title" | "set_surface_title" | "set_tab_title"
                if !arg.contains(char::is_control) =>
            {
                Self::Title(kind, arg)
            }
            _ => return None,
        })
    }
}
impl Ui {
    // A search overlay accepts only search commands. Do not consume a table
    // entry or replay a terminal key sequence into the underlying program.
    pub(super) fn search_shortcut(&mut self, e: &KeyEvent) -> bool {
        if self.s.bindings.is_empty() {
            return false;
        }
        let mut state = State::default();
        let Some(name) = state.lookup(
            &self.s,
            &e.logical_key.as_ref(),
            Some(e.physical_key),
            self.mods,
            Instant::now(),
        ) else {
            return false;
        };
        if matches!(
            Parameter::parse(&name),
            Some(
                Parameter::EndSearch
                    | Parameter::Navigate(_)
                    | Parameter::Invoke(Action::Search | Action::FindSelection)
                    | Parameter::Search(_)
            )
        ) {
            return self.parameter(&name);
        }
        false
    }
    pub(super) fn focus_split(&mut self, x: i32, y: i32, swap: bool) {
        let body = self.body();
        let t = &mut self.tabs[self.tab];
        let id = t.active().id;
        if let Some(to) = t.tree.neighbor(body, id, x, y) {
            t.zoom = false;
            if swap {
                t.tree.swap(id, to);
                self.layout()
            } else if let Some(j) = t.panes.iter().position(|p| p.id == to) {
                t.active().focus(false);
                t.current = j;
                self.changed()
            }
        }
    }
    pub(super) fn resize_split(&mut self, axis: bool, delta: i32) {
        let body = self.body();
        let t = &mut self.tabs[self.tab];
        if t.tree.resize(body, t.active().id, axis, delta) {
            t.zoom = false;
            self.layout()
        } else {
            self.alert("No divider on this axis")
        }
    }
    pub(super) fn offset_tab(&mut self, offset: i32) {
        let n = self.tabs.len() as i32;
        let to = (self.tab as i32 + offset.rem_euclid(n)) % n;
        if to as usize != self.tab {
            let tab = self.tabs.remove(self.tab);
            self.tab = to as usize;
            self.tabs.insert(self.tab, tab);
            self.schedule_save()
        }
    }
    pub(super) fn parameter(&mut self, value: &str) -> bool {
        use Parameter::*;
        let Some(command) = Parameter::parse(value) else {
            return false;
        };
        match command {
            Send(prefix, data) => self.send(format!("{prefix}{data}").as_bytes()),
            TerminalTitle => {
                let title = &self.active().title;
                if !title.is_empty() {
                    self.store(Kind::Clipboard, title.clone())
                }
            }
            CursorPair(normal, app) => {
                let data = if self.active().mode().contains(Mode::APP_CURSOR) {
                    app
                } else {
                    normal
                };
                self.send(data.as_bytes())
            }
            Cursor(key) => {
                let data =
                    input::encode(&Key::Named(key), None, Mods::empty(), self.active().mode());
                self.send(&data)
            }
            Font(size) => {
                self.r.set_font(size, self.r.scale);
                self.layout()
            }
            FontDelta(n) => {
                self.r
                    .set_font((self.r.size + n).clamp(8., 48.), self.r.scale);
                self.layout()
            }
            Invoke(Action::Search) if self.overlay == Overlay::Find => {}
            Inspector(show) => {
                if self.inspector.open != show {
                    self.action(Action::Inspect)
                }
            }
            Invoke(a) => self.action(a),
            Prompt(n) => self.prompt(n),
            Adjust(motion) => hioke_copy::adjust(&mut *self.active().term.lock(), motion),
            Navigate(forward) => {
                if self.overlay == Overlay::Find {
                    self.find(true, forward, false)
                }
            }
            EndSearch => {
                if self.overlay == Overlay::Find {
                    self.overlay = Overlay::None;
                    self.search_at = None
                }
            }
            Tab(n) => self.switch(n.min(self.tabs.len()) - 1),
            MoveTab(n) => self.offset_tab(n),
            ResizeSplit(axis, px) => self.resize_split(axis, px),
            FocusSplit(x, y) => self.focus_split(x, y, false),
            Write(target, after) => {
                if let Err(e) = self.export(target, after) {
                    self.alert(e.to_string())
                }
            }
            Lines(n) => self.active().term.lock().scroll_display(Scroll::Delta(n)),
            Pages(n) => {
                let mut t = self.active().term.lock();
                let delta = (t.screen_lines() as f32 * n).round() as i32;
                t.scroll_display(Scroll::Delta(delta));
            }
            Row(row) => {
                let mut t = self.active().term.lock();
                let delta =
                    t.history_size().saturating_sub(row) as i32 - t.grid().display_offset() as i32;
                t.scroll_display(Scroll::Delta(delta));
            }
            Search(pattern) => {
                self.action(Action::Search);
                self.edit(pattern)
            }
            Title(kind, label) => {
                let tab = &mut self.tabs[self.tab];
                match kind {
                    "set_window_title" => self.window_label = label.into(),
                    "set_tab_title" => tab.label = label.into(),
                    _ => tab.panes[tab.current].label = label.into(),
                }
                self.title();
                self.schedule_save()
            }
        }
        true
    }
}

fn label_action(name: &str) -> Option<Action> {
    if name.eq_ignore_ascii_case("Command palette") {
        return Some(Action::Palette);
    }
    COMMANDS
        .iter()
        .find(|(_, label, _)| label.eq_ignore_ascii_case(name))
        .map(|entry| entry.0)
}

#[derive(Default)]
struct Options {
    performable: bool,
    unconsumed: bool,
}
fn options(mut value: &str) -> (Options, &str) {
    let mut flags = Options::default();
    while let Some((flag, rest)) = value.split_once(':') {
        match flag {
            "performable" if !flags.performable => flags.performable = true,
            "unconsumed" if !flags.unconsumed => flags.unconsumed = true,
            _ => break,
        }
        value = rest;
    }
    (flags, value)
}
enum Needs {
    Selection,
    Title,
    Tab,
    Split,
    Path,
}
fn condition(value: &str) -> Option<Needs> {
    let action = match Parameter::parse(value) {
        Some(Parameter::TerminalTitle) => return Some(Needs::Title),
        Some(Parameter::Adjust(_) | Parameter::Write(ExportSelection, _)) => {
            return Some(Needs::Selection);
        }
        Some(Parameter::Invoke(action)) => action,
        _ => label_action(value)?,
    };
    Some(match action {
        Copy | CopyAs(_) | FindSelection | ScrollSelection | ExportSelection => Needs::Selection,
        CopyPath => Needs::Path,
        Prev | Next | Left | Right | LastTab => Needs::Tab,
        Focus | PreviousPane | Zoom | Equalize => Needs::Split,
        _ => return None,
    })
}
impl Ui {
    pub(super) fn palette_key(&self, e: &KeyEvent) -> bool {
        if self.overlay != Overlay::Commands || self.menu_name != "Command" {
            return false;
        }
        let mut state = State::default();
        match state.lookup(
            &self.s,
            &e.logical_key.as_ref(),
            Some(e.physical_key),
            self.mods,
            Instant::now(),
        ) {
            Some(value) => {
                value == "toggle_command_palette" || value.eq_ignore_ascii_case("Command palette")
            }
            None => {
                (self.mods == Mods::CONTROL | Mods::SHIFT
                    || cfg!(target_os = "macos") && self.mods == Mods::SUPER | Mods::SHIFT)
                    && matches!(e.logical_key.as_ref(),Key::Character(c) if c.eq_ignore_ascii_case("p"))
            }
        }
    }
    pub(super) fn dispatch_binding(&mut self, raw: &str, e: &KeyEvent) {
        let (flags, name) = options(raw);
        let allowed = !flags.performable
            || match condition(name) {
                Some(Needs::Selection) => {
                    let t = self.active().term.lock();
                    t.selection.as_ref().and_then(|s| s.to_range(&*t)).is_some()
                }
                Some(Needs::Title) => !self.active().title.is_empty(),
                Some(Needs::Tab) => self.tabs.len() > 1,
                Some(Needs::Split) => self.tabs[self.tab].panes.len() > 1,
                Some(Needs::Path) => self.active().cwd().is_some(),
                None => false,
            };
        // Always forward to the original pane, before an action changes focus.
        if (!allowed || flags.unconsumed)
            && !self.active().mode().contains(Mode::VI)
            && self.active().ended.is_none()
        {
            self.forward_key(e.clone())
        }
        if allowed {
            if let Some(action) = label_action(name) {
                self.action(action)
            } else if name != "ignore" && !self.parameter(name) {
                self.alert(format!("Unknown binding: {name}"))
            }
        }
    }
}

fn has_prefix(map: &Table, prefix: &str) -> bool {
    map.range(prefix.to_owned()..)
        .next()
        .is_some_and(|(k, _)| k.starts_with(prefix))
}
pub(crate) fn validate_bindings(s: &Settings) -> Result<()> {
    hioke_desktop::shortcuts::validate(&s.global_shortcuts)?;
    for theme in [&s.light_theme, &s.dark_theme] {
        ensure!(
            theme.is_empty()
                || hioke_settings::theme_names().any(|name| name.eq_ignore_ascii_case(theme)),
            "Unknown desktop theme {theme}"
        );
    }
    for name in s.key_tables.keys() {
        ensure!(
            !name.trim().is_empty() && name.len() < 64 && !name.contains(char::is_control),
            "Invalid key table name"
        );
    }
    for map in std::iter::once(&s.bindings).chain(s.key_tables.values()) {
        for (key, raw) in map {
            let (flags, value) = options(raw);
            if flags.performable || flags.unconsumed {
                ensure!(
                    !key.contains(' ')
                        && (label_action(value).is_some() || Parameter::parse(value).is_some())
                        && (!flags.performable || condition(value).is_some()),
                    "Invalid binding options for {key} = {raw}"
                );
            }
            ensure!(
                key.len() <= 256
                    && key
                        .split(' ')
                        .all(|k| !k.is_empty() && !k.contains(char::is_control))
                    && key == &key.to_ascii_lowercase()
                    && (actions().any(|label| label.eq_ignore_ascii_case(value))
                        || Parameter::parse(value).is_some()
                        || matches!(
                            value,
                            "ignore" | "unbound" | "end_key_sequence" | "leave" | "leave_all"
                        )
                        || value
                            .strip_prefix("table:")
                            .or_else(|| value.strip_prefix("once:"))
                            .is_some_and(|name| s.key_tables.contains_key(name))),
                "Invalid key binding {key} = {value}"
            );
            ensure!(
                !has_prefix(map, &format!("{key} ")),
                "Binding {key} conflicts with a longer sequence"
            );
        }
    }
    Ok(())
}

#[derive(Default)]
pub(super) struct State {
    stack: Vec<(String, bool)>,
    prefix: String,
    buffered: Vec<u8>,
    held: std::collections::HashSet<winit::keyboard::PhysicalKey>,
    pub deadline: Option<Instant>,
}
impl State {
    pub fn active(&self) -> bool {
        !self.stack.is_empty() || !self.prefix.is_empty()
    }
    pub fn cancel_prefix(&mut self) {
        self.buffered.clear();
        self.held.clear();
        self.reset_prefix();
    }
    fn reset_prefix(&mut self) {
        self.prefix.clear();
        self.deadline = None
    }
    pub fn banner(&self) -> Option<String> {
        self.active().then(|| {
            format!(
                "{}  {}  Esc to cancel",
                self.stack.last().map_or("Shortcut", |v| v.0.as_str()),
                self.prefix.trim_end()
            )
        })
    }
    #[cfg(test)]
    pub fn input(
        &mut self,
        s: &Settings,
        key: &Key<&str>,
        mods: Mods,
        now: Instant,
    ) -> Option<String> {
        self.lookup(s, key, None, mods, now)
    }
    fn lookup(
        &mut self,
        s: &Settings,
        key: &Key<&str>,
        physical: Option<winit::keyboard::PhysicalKey>,
        mods: Mods,
        now: Instant,
    ) -> Option<String> {
        if self.deadline.is_some_and(|at| at <= now) {
            self.cancel_prefix()
        }
        if s.bindings.is_empty() && !self.active() {
            return None;
        }
        let mut chord = self.prefix.clone();
        for (pressed, tag) in [
            (mods.control_key(), "ctrl+"),
            (mods.alt_key(), "alt+"),
            (mods.shift_key(), "shift+"),
            (mods.super_key(), "super+"),
        ] {
            if pressed {
                chord += tag
            }
        }
        let base = chord.len();
        match key {
            Key::Character(c) => chord += &c.to_ascii_lowercase(),
            Key::Named(N::Shift | N::Control | N::Alt | N::Super | N::AltGraph | N::Meta) => {
                return self.active().then(|| "ignore".into());
            }
            Key::Named(n) => chord += &format!("{n:?}").to_ascii_lowercase(),
            _ => return self.active().then(|| "ignore".into()),
        }
        let map = self
            .stack
            .last()
            .and_then(|(n, _)| s.key_tables.get(n))
            .unwrap_or(&s.bindings);
        if let Some(winit::keyboard::PhysicalKey::Code(code)) = physical {
            let alternative = format!("{}code:{code:?}", &chord[..base]).to_ascii_lowercase();
            if map.contains_key(&alternative) || has_prefix(map, &format!("{alternative} ")) {
                chord = alternative;
            }
        }
        if self.active() && *key == Key::Named(N::Escape) && !map.contains_key(&chord) {
            if !self.prefix.is_empty() {
                self.cancel_prefix()
            } else {
                self.stack.pop();
            }
            return Some("ignore".into());
        }
        let active = self.active();
        let fallback = self.stack.is_empty() && !self.prefix.is_empty();
        self.reset_prefix();
        if let Some(command) = map.get(&chord) {
            let once = self.stack.last().is_some_and(|v| v.1);
            if once || command == "leave" {
                self.stack.pop();
            }
            if let Some(name) = command
                .strip_prefix("once:")
                .or_else(|| command.strip_prefix("table:"))
            {
                if self.stack.len() < MAX_DEPTH {
                    self.stack
                        .push((name.to_owned(), command.starts_with("once:")))
                }
            } else if command == "leave_all" {
                self.stack.clear();
            } else if command != "leave" {
                return Some(command.clone());
            }
            return Some("ignore".into());
        }
        chord.push(' ');
        if has_prefix(map, &chord) {
            self.prefix = chord;
            self.deadline = (s.key_sequence_timeout_ms != 0)
                .then(|| now + Duration::from_millis(u64::from(s.key_sequence_timeout_ms)));
            return Some("ignore".into());
        }
        if self.stack.last().is_some_and(|v| v.1) {
            self.stack.pop();
        }
        if fallback {
            Some("unbound".into())
        } else {
            active.then(|| "ignore".into())
        }
    }
}
impl Ui {
    pub(super) fn expire_sequence(&mut self) {
        self.shortcuts.reset_prefix();
        self.flush_sequence();
        self.window.request_redraw()
    }
    fn flush_sequence(&mut self) {
        if !self.shortcuts.buffered.is_empty() {
            let bytes = std::mem::take(&mut self.shortcuts.buffered);
            if !self.active().read_only
                && self.active().ended.is_none()
                && !self.active().mode().contains(Mode::VI)
            {
                self.held.extend(self.shortcuts.held.drain());
                self.send(&bytes);
            }
        }
        self.shortcuts.held.clear();
    }
    pub(super) fn sequence_release(&mut self, e: &KeyEvent) -> bool {
        if !self.shortcuts.held.remove(&e.physical_key) {
            return false;
        }
        let bytes = input::keyboard::encode(e.clone(), self.mods, self.active().mode());
        self.shortcuts.buffered.extend(bytes);
        true
    }
    pub(super) fn binding(&mut self, e: &KeyEvent) -> Option<String> {
        let now = Instant::now();
        if self.shortcuts.deadline.is_some_and(|at| at <= now) {
            self.expire_sequence()
        }
        let result = self.shortcuts.lookup(
            &self.s,
            &e.logical_key.as_ref(),
            Some(e.physical_key),
            self.mods,
            now,
        );
        if !self.shortcuts.prefix.is_empty() && self.shortcuts.stack.is_empty() {
            if !self.active().read_only && self.active().ended.is_none() {
                let mode = self.active().mode();
                let bytes = input::keyboard::encode(e.clone(), self.mods, mode);
                if self.shortcuts.buffered.len() + bytes.len() > 16384 {
                    self.expire_sequence();
                    return Some("unbound".into());
                }
                if !bytes.is_empty() && mode.contains(Mode::REPORT_EVENT_TYPES) {
                    self.shortcuts.held.insert(e.physical_key);
                }
                self.shortcuts.buffered.extend(bytes);
            }
        } else if result.as_deref() == Some("end_key_sequence") {
            self.flush_sequence();
            return Some("ignore".into());
        } else if result.as_deref() == Some("unbound") {
            self.flush_sequence()
        } else if !self.shortcuts.buffered.is_empty() {
            self.shortcuts.buffered.clear();
            self.shortcuts.held.clear();
        }
        result
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nonmatching_sequences_and_physical_keys() {
        use winit::keyboard::{KeyCode, PhysicalKey};
        let now = Instant::now();
        let mut s = Settings {
            key_sequence_timeout_ms: 0,
            ..Default::default()
        };
        s.bindings.insert("a b".into(), "ignore".into());
        s.bindings
            .insert("code:keyz".into(), "cursor_key:home".into());
        validate_bindings(&s).unwrap();
        let mut st = State::default();
        st.input(&s, &Key::Character("a"), Mods::empty(), now);
        assert!(st.active() && st.deadline.is_none());
        assert_eq!(
            st.input(
                &s,
                &Key::Character("c"),
                Mods::empty(),
                now + Duration::from_secs(60)
            )
            .as_deref(),
            Some("unbound")
        );
        assert!(!st.active());
        assert_eq!(
            st.lookup(
                &s,
                &Key::Character("y"),
                Some(PhysicalKey::Code(KeyCode::KeyZ)),
                Mods::empty(),
                now
            )
            .as_deref(),
            Some("cursor_key:home")
        );
    }
    #[test]
    fn tables_sequences_and_expiration() {
        let mut s = Settings::default();
        s.bindings.insert("ctrl+g r".into(), "table:resize".into());
        assert!(validate_bindings(&s).is_err());
        s.key_tables.insert(
            "resize".into(),
            Table::from([
                ("h".into(), "Resize split left".into()),
                ("enter".into(), "leave".into()),
            ]),
        );
        validate_bindings(&s).unwrap();
        let now = Instant::now();
        let mut state = State::default();
        let none = Mods::empty();
        for _ in 0..2 {
            state.input(&s, &Key::Character("g"), Mods::CONTROL, now);
            state.input(&s, &Key::Named(N::Shift), none, now);
            state.input(&s, &Key::Character("r"), none, now);
            assert!(state.active());
            for _ in 0..3 {
                assert_eq!(
                    state.input(&s, &Key::Character("h"), none, now).as_deref(),
                    Some("Resize split left")
                )
            }
            state.input(&s, &Key::Named(N::Escape), none, now);
            assert!(!state.active());
        }
        state.input(&s, &Key::Character("g"), Mods::CONTROL, now);
        assert!(
            state
                .input(&s, &Key::Character("r"), none, now + Duration::from_secs(3))
                .is_none()
        );
        s.bindings.insert("f9".into(), "once:resize".into());
        validate_bindings(&s).unwrap();
        state.input(&s, &Key::Named(N::F9), none, now);
        assert!(state.active());
        state.input(&s, &Key::Character("h"), none, now);
        assert!(!state.active());
        s.bindings.insert("ctrl+g".into(), "New tab".into());
        assert!(validate_bindings(&s).is_err())
    }
}

#[cfg(test)]
mod extended {
    use super::*;
    #[test]
    fn bounded_stack_and_one_shot_return() {
        let mut s = Settings::default();
        s.bindings.insert("a".into(), "table:outer".into());
        s.key_tables.insert(
            "outer".into(),
            Table::from([
                ("b".into(), "once:inner".into()),
                ("c".into(), "table:outer".into()),
                ("d".into(), "leave_all".into()),
            ]),
        );
        s.key_tables
            .insert("inner".into(), Table::from([("e".into(), "csi:A".into())]));
        validate_bindings(&s).unwrap();
        let mut state = State::default();
        let key = |state: &mut State, k: &str| {
            state.input(&s, &Key::Character(k), Mods::empty(), Instant::now())
        };
        key(&mut state, "a");
        key(&mut state, "b");
        assert_eq!(key(&mut state, "e").as_deref(), Some("csi:A"));
        assert_eq!(state.stack.len(), 1);
        for _ in 0..100 {
            key(&mut state, "c");
        }
        assert_eq!(state.stack.len(), MAX_DEPTH);
        state.input(&s, &Key::Named(N::Escape), Mods::empty(), Instant::now());
        assert_eq!(state.stack.len(), MAX_DEPTH - 1);
        key(&mut state, "d");
        assert!(!state.active())
    }
    #[test]
    fn extended_actions() {
        for value in [
            "navigate_search:next",
            "jump_to_prompt:-3",
            "new_split:auto",
            "move_tab:3",
            "copy_to_clipboard:vt",
            "write_selection_file:paste",
            "clear_screen",
            "increase_font_size:1.5",
            "resize_split:up,20",
            "adjust_selection:beginning_of_line",
            "goto_window:previous",
            "goto_split:down",
        ] {
            assert!(Parameter::parse(value).is_some(), "{value}")
        }
        for value in [
            "navigate_search:down",
            "jump_to_prompt:0",
            "resize_split:up,-3",
            "write_screen_file:run",
            "adjust_selection:home123",
            "copy_to_clipboard:script",
            "decrease_font_size:NaN",
        ] {
            assert!(Parameter::parse(value).is_none(), "{value}")
        }
    }
    #[test]
    fn parameter_bounds() {
        for value in [
            "set_font_size:NaN",
            "goto_tab:0",
            "set_surface_title:\x07",
            "scroll_page_lines:-2147483648",
            "scroll_page_fractional:inf",
            "scroll_to_row:-1",
        ] {
            assert!(Parameter::parse(value).is_none());
        }
        assert_eq!(
            Parameter::parse("text:a:b"),
            Some(Parameter::Send("", "a:b"))
        );
        assert_eq!(
            Parameter::parse("csi:1~"),
            Some(Parameter::Send("\x1b[", "1~"))
        );
        assert_eq!(
            Parameter::parse("scroll_page_fractional:0.5"),
            Some(Parameter::Pages(0.5))
        );
    }
}
