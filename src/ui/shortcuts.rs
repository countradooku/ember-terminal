use super::*;
use std::collections::BTreeMap;
type Table = BTreeMap<String, String>;
const MAX_DEPTH: usize = 16;

#[derive(Debug, PartialEq)]
enum Parameter<'a> {
    Send(&'static str, &'a str),
    Cursor(N),
    Font(f32),
    Tab(usize),
    Lines(i32),
    Pages(f32),
    Row(usize),
    Search(&'a str),
    Title(&'a str, &'a str),
}
impl<'a> Parameter<'a> {
    fn parse(value: &'a str) -> Option<Self> {
        let (kind, arg) = value.split_once(':')?;
        if arg.len() > 4096 {
            return None;
        }
        Some(match kind {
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
    pub(super) fn parameter(&mut self, value: &str) -> bool {
        use Parameter::*;
        let Some(command) = Parameter::parse(value) else {
            return false;
        };
        match command {
            Send(prefix, data) => self.send(format!("{prefix}{data}").as_bytes()),
            Cursor(key) => {
                let data =
                    input::encode(&Key::Named(key), None, Mods::empty(), self.active().mode());
                self.send(&data)
            }
            Font(size) => {
                self.r.set_font(size, self.r.scale);
                self.layout()
            }
            Tab(n) => self.switch(n - 1),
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

fn has_prefix(map: &Table, prefix: &str) -> bool {
    map.range(prefix.to_owned()..)
        .next()
        .is_some_and(|(k, _)| k.starts_with(prefix))
}
pub(crate) fn validate_bindings(s: &Settings) -> Result<()> {
    for theme in [&s.light_theme, &s.dark_theme] {
        ensure!(
            theme.is_empty()
                || ember_settings::theme_names().any(|name| name.eq_ignore_ascii_case(theme)),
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
        for (key, value) in map {
            ensure!(
                key.len() <= 256
                    && key
                        .split(' ')
                        .all(|k| !k.is_empty() && !k.contains(char::is_control))
                    && key == &key.to_ascii_lowercase()
                    && (actions().any(|label| label.eq_ignore_ascii_case(value))
                        || Parameter::parse(value).is_some()
                        || matches!(value.as_str(), "ignore" | "unbound" | "leave" | "leave_all")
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
        if self.active() && *key == Key::Named(N::Escape) {
            if !self.prefix.is_empty() {
                self.cancel_prefix()
            } else {
                self.stack.pop();
            }
            return Some("ignore".into());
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
