mod access;
mod clipboard;
mod commands;
mod completion;
mod field;
use clipboard::AfterExport;
use hioke_config::CopyFormat;
mod icons;
mod inspect;
#[cfg(target_os = "macos")]
mod macos;
mod overview;
mod platform;
mod progress;
mod shortcuts;
pub(crate) mod windows;
mod workspace;
use crate::{AppEvent, Args, Settings};
use alacritty_terminal::{
    event::Event,
    grid::{Dimensions, Scroll},
    index::{Boundary, Column, Direction, Line, Point, Side},
    selection::{Selection, SelectionType},
    term::{ClipboardType, TermMode as Mode, search::RegexSearch},
};
use anyhow::{Result, ensure};
use arboard::Clipboard;
use hioke_gpu::Renderer;
use hioke_input as input;
use hioke_layout::{Rect, Split};
use hioke_paint::*;
use hioke_session::*;
use hioke_settings::{Editor, Outcome};
use hioke_theme::Theme;
use platform::Kind;
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use windows::{Destination, Request, next_id};
use winit::{
    dpi::{PhysicalPosition, PhysicalSize},
    event::{ElementState, Ime, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent as W},
    event_loop::EventLoopProxy,
    keyboard::{Key, ModifiersState as Mods, NamedKey as N},
    window::{CursorIcon, Fullscreen, Window},
};
struct Tab {
    panes: Vec<Pane>,
    current: usize,
    tree: Split,
    label: String,
    zoom: bool,
}
impl Tab {
    fn active(&self) -> &Pane {
        &self.panes[self.current]
    }
    fn name(&self) -> &str {
        if !self.label.is_empty() {
            &self.label
        } else if !self.active().label.is_empty() {
            &self.active().label
        } else if let Some(status) = &self.active().ended {
            status
        } else if !self.active().title.is_empty() {
            &self.active().title
        } else if !self.active().program.is_empty() {
            &self.active().program
        } else {
            "Terminal"
        }
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Action {
    New,
    Close,
    CloseTab,
    Next,
    Prev,
    Left,
    Right,
    SplitLeft,
    SplitAbove,
    Resize(bool, i32),
    Vertical,
    Horizontal,
    Focus,
    PreviousPane,
    SplitAuto,
    Zoom,
    Search,
    Rename,
    RenameWindow,
    RenamePane,
    Copy,
    CopyAs(CopyFormat),
    ClearScreen,
    Paste,
    All,
    Clear,
    Larger,
    Smaller,
    Reset,
    Full,
    Palette,
    Preferences,
    OpenConfig,
    EditConfig,
    Keyboard,
    CloseOthers(bool),
    Profiles,
    Run(usize),
    ToTab(usize),
    NotifyOnce,
    PreviousPrompt,
    NextPrompt,
    Output,
    ListTabs,
    ReadOnly,
    Equalize,
    Reload,
    FindSelection,
    CopyTitle,
    CopyPath,
    PastePrimary,
    ExportScreen,
    Export,
    Top,
    Bottom,
    ResetTerminal,
    Maximize,
    Decorations,
    WindowClose,
    LastTab,
    CopyLink,
    ScrollSelection,
    ExportSelection,
    MouseReports,
    ToggleOpacity,
    ResetSize,
    Inspect,
    TraceControls,
    Page(bool),

    Vi,
    NewWindow,
    QuickTerminal,
    TabOverview,
    Detach(bool),
    WindowPicker(Destination),
    ChosenWindow(Destination, winit::window::WindowId),
    NextWindow(bool),
    MergeWindows,
    CloseAll,
    SaveGroup,
    LoadGroup,
    PopPane,
    SaveSession,
    LoadSession,
}
use Action::*;
const COMMANDS: &[(Action, &str, &str)] = &[
    (New, "New tab", "Ctrl Shift T"),
    (Preferences, "Settings", "Ctrl ,"),
    (EditConfig, "Edit configuration in new window", ""),
    (Keyboard, "Show on-screen keyboard", ""),
    (CloseOthers(false), "Close other tabs", ""),
    (CloseOthers(true), "Close tabs to the right", ""),
    (OpenConfig, "Open configuration file", ""),
    (Profiles, "Open shell profile", "Ctrl Shift O"),
    (NewWindow, "New window", "Ctrl Shift N"),
    (QuickTerminal, "Toggle quick terminal", "Ctrl Shift F12"),
    (Detach(false), "Move tab to new window", "Ctrl Shift M"),
    (Detach(true), "Move pane to new window", ""),
    (PopPane, "Move pane to new tab", ""),
    (WindowPicker(Destination::Tab), "Move tab to window", ""),
    (WindowPicker(Destination::Pane), "Move pane to window", ""),
    (WindowPicker(Destination::Focus), "Switch window", ""),
    (NextWindow(true), "Next window", ""),
    (NextWindow(false), "Previous window", ""),
    (MergeWindows, "Merge all windows", ""),
    (SaveGroup, "Save all windows", ""),
    (LoadGroup, "Restore saved windows", ""),
    (CloseAll, "Close all windows", ""),
    (SaveSession, "Save session", "Ctrl Shift S"),
    (LoadSession, "Restore saved session", "Ctrl Shift Y"),
    (Vertical, "Split right", "Ctrl Shift D"),
    (Horizontal, "Split below", "Ctrl Shift E"),
    (SplitLeft, "Split left", ""),
    (SplitAbove, "Split above", ""),
    (Resize(false, -1), "Resize split left", ""),
    (Resize(false, 1), "Resize split right", ""),
    (Resize(true, -1), "Resize split up", ""),
    (Resize(true, 1), "Resize split down", ""),
    (SplitAuto, "Split along longer side", ""),
    (PreviousPane, "Focus previous pane", ""),
    (Focus, "Focus next pane", "Ctrl Shift ]"),
    (Zoom, "Toggle pane zoom", "Ctrl Shift Z"),
    (Rename, "Rename tab", "Ctrl Shift R"),
    (RenameWindow, "Rename window", ""),
    (RenamePane, "Rename pane", ""),
    (Vi, "Keyboard selection mode", "Ctrl Shift Space"),
    (Search, "Find in scrollback", "Ctrl Shift F"),
    (CopyAs(CopyFormat::Plain), "Copy as plain text", ""),
    (CopyAs(CopyFormat::Html), "Copy as HTML", ""),
    (CopyAs(CopyFormat::Vt), "Copy with ANSI styles", ""),
    (ClearScreen, "Clear screen and scrollback", ""),
    (Copy, "Copy selection", "Ctrl Shift C"),
    (Paste, "Paste", "Ctrl Shift V"),
    (All, "Select all", "Ctrl Shift A"),
    (Clear, "Clear scrollback", "Ctrl Shift K"),
    (Next, "Next tab", "Ctrl Tab"),
    (Prev, "Previous tab", "Ctrl Shift Tab"),
    (Left, "Move tab left", "Ctrl Shift PgUp"),
    (Right, "Move tab right", "Ctrl Shift PgDown"),
    (Larger, "Increase font size", "Ctrl +"),
    (Smaller, "Decrease font size", "Ctrl -"),
    (Reset, "Reset font size", "Ctrl 0"),
    (Full, "Toggle fullscreen", "F11"),
    (NotifyOnce, "Toggle alert on next command finish", ""),
    (PreviousPrompt, "Previous prompt", "Ctrl Shift ↑"),
    (NextPrompt, "Next prompt", "Ctrl Shift ↓"),
    (Output, "Select last command output", ""),
    (TabOverview, "Toggle tab overview", "Ctrl Shift G"),
    (ListTabs, "Switch to tab", "Ctrl Shift B"),
    (ReadOnly, "Toggle read-only pane", ""),
    (Equalize, "Equalize splits", ""),
    (Reload, "Reload configuration", "Ctrl Shift L"),
    (FindSelection, "Search selection", ""),
    (CopyTitle, "Copy tab title", ""),
    (CopyPath, "Copy working directory", ""),
    (PastePrimary, "Paste primary selection", ""),
    (ExportScreen, "Export visible text", ""),
    (Export, "Export scrollback", ""),
    (Top, "Scroll to top", "Shift Home"),
    (Bottom, "Scroll to bottom", "Shift End"),
    (ResetTerminal, "Reset terminal", ""),
    (LastTab, "Last tab", ""),
    (Page(true), "Scroll page up", "Shift PgUp"),
    (Page(false), "Scroll page down", "Shift PgDown"),
    (ScrollSelection, "Scroll to selection", ""),
    (CopyLink, "Copy link under pointer", ""),
    (ExportSelection, "Export selection", ""),
    (MouseReports, "Toggle mouse reporting", ""),
    (ToggleOpacity, "Toggle background opacity", ""),
    (Maximize, "Toggle maximize", ""),
    (Decorations, "Toggle window decorations", ""),
    (ResetSize, "Reset window size", ""),
    (TraceControls, "Inspect VT events", ""),
    (Inspect, "Toggle terminal inspector", "Ctrl Shift I"),
    (WindowClose, "Close window", ""),
    (Close, "Close pane", "Ctrl Shift W"),
    (CloseTab, "Close tab", "Ctrl Shift Q"),
];
pub(crate) fn actions() -> impl Iterator<Item = &'static str> {
    COMMANDS
        .iter()
        .map(|(_, label, _)| *label)
        .chain(["Command palette"])
}
pub(crate) use shortcuts::validate_bindings;
type Entry = (Action, String, &'static str);
fn matches(menu: &[Entry], q: &str) -> Vec<usize> {
    let s = q.to_lowercase();
    menu.iter()
        .enumerate()
        .filter_map(|(i, (_, name, _))| name.to_lowercase().contains(&s).then_some(i))
        .collect()
}
#[derive(PartialEq, Clone, Copy)]
enum Overlay {
    Overview,
    None,
    Find,
    Name,
    WindowName,
    PaneName,
    Commands,
    Confirm,
    ConfirmAll,
    ConfirmTabs(bool, u64),
    ConfirmLocked(u64, bool),
    ConfirmPaste,
}
#[derive(Clone, Copy)]
enum Drag {
    None,
    Selecting,
    Divider,
    Tab,
    Mouse(u8),
}
pub struct Ui {
    access: std::cell::RefCell<hioke_access::Adapter>,
    access_active: bool,
    access_pending: bool,
    access_next: Instant,
    window: Arc<Window>,
    window_label: String,
    r: Renderer,
    proxy: EventLoopProxy<AppEvent>,
    s: Settings,
    config_path: Option<PathBuf>,
    editor: Option<Editor>,
    theme: Theme,
    scheme: Option<bool>,
    screen: Screen,
    tabs: Vec<Tab>,
    tab: usize,
    request: Option<Request>,
    dirty: bool,
    inspector: inspect::Inspector,
    shortcuts: shortcuts::State,
    mods: Mods,
    #[cfg(target_os = "macos")]
    option_alt: bool,
    clipboard: Option<Clipboard>,
    mouse_reports: bool,
    toggle_opacity: bool,
    initial_size: PhysicalSize<u32>,
    normal_size: [u32; 2],
    normal_position: Option<[i32; 2]>,
    restore_position: Option<PhysicalPosition<i32>>,
    mode_on_map: Option<(bool, bool)>,
    focused: bool,
    overlay: Overlay,
    query: hioke_text::field::Field,
    pending_paste: Option<(u64, Vec<u8>)>,
    choice: usize,
    menu: Vec<Entry>,
    launchers: Vec<(String, Vec<String>)>,
    menu_name: &'static str,
    find_status: &'static str,
    preedit: String,
    ime_area: Option<(i32, i32, i32, i32)>,
    pointer: (i32, i32),
    drag: Drag,
    last_click: Option<(Instant, (i32, i32), u8)>,
    wheel: f64,
    horizontal: f64,
    search_at: Option<Instant>,
    scroll_at: Instant,
    held: std::collections::HashSet<winit::keyboard::PhysicalKey>,
    blinking: bool,
    deadline: Instant,
    message: Option<(String, Instant)>,
    hidden: bool,
    icons_at: Option<Instant>,
    overview_at: Option<Instant>,
    progress_at: Instant,
}
impl Ui {
    fn empty(
        access: hioke_access::Adapter,
        window: Arc<Window>,
        mut r: Renderer,
        settings: Settings,
        config_path: Option<PathBuf>,
        grid: Option<(u32, u32, usize)>,
        proxy: EventLoopProxy<AppEvent>,
    ) -> Self {
        r.appearance(&settings.font_features, settings.background_opacity);
        r.configure(
            &settings.font,
            settings.font_size,
            settings.line_height,
            settings.padding,
        );
        if let Some((cols, rows, tab_count)) = grid {
            let show_tabs = settings.tabs_visible(tab_count);
            let sidebar = show_tabs && settings.vertical_tabs && cols >= 18 && rows >= 5;
            let size = PhysicalSize::new(
                (cols as i32 * r.cw + r.pad() * 2 + if sidebar { 20 * r.cw } else { 0 }) as u32,
                (rows as i32 * r.ch + if sidebar || !show_tabs { 0 } else { r.bar() } + r.pad() * 2)
                    as u32,
            );
            let actual = window.request_inner_size(size).unwrap_or(size);
            r.resize(actual.width, actual.height);
        }
        let theme = Theme::new(&settings);
        window.set_ime_allowed(true);
        let window_focused = window.has_focus();
        Self {
            mouse_reports: true,
            toggle_opacity: false,
            window_label: String::new(),
            normal_size: [r.width(), r.height()]
                .map(|n| (f64::from(n) / r.scale).round().clamp(1., 16384.) as u32),
            normal_position: None,
            restore_position: None,
            mode_on_map: None,
            initial_size: PhysicalSize::new(r.width() as u32, r.height() as u32),
            access: std::cell::RefCell::new(access),
            access_active: false,
            access_pending: false,
            access_next: Instant::now(),
            window,
            r,
            proxy,
            s: settings,
            config_path,
            editor: None,
            theme,
            scheme: None,
            screen: Default::default(),
            tabs: vec![],
            tab: 0,
            request: None,
            dirty: false,
            mods: Mods::empty(),
            #[cfg(target_os = "macos")]
            option_alt: false,
            clipboard: None,
            focused: window_focused,
            overlay: Overlay::None,
            query: Default::default(),
            pending_paste: None,
            choice: 0,
            menu: vec![],
            launchers: vec![],
            menu_name: "Command",
            find_status: "",
            preedit: String::new(),
            ime_area: None,
            pointer: (0, 0),
            drag: Drag::None,
            last_click: None,
            wheel: 0.,
            horizontal: 0.,
            search_at: None,
            scroll_at: Instant::now(),
            held: Default::default(),
            blinking: true,
            deadline: Instant::now(),
            inspector: Default::default(),
            shortcuts: Default::default(),
            message: None,
            hidden: false,
            icons_at: Some(Instant::now()),
            overview_at: None,
            progress_at: Instant::now(),
        }
    }
    fn set_scheme(&mut self, scheme: Option<bool>) {
        if self.scheme == scheme {
            return;
        }
        self.scheme = scheme;
        self.theme = hioke_settings::active_theme(&self.s, scheme);
        for tab in &self.tabs {
            for p in &tab.panes {
                p.apply_theme(&self.theme)
            }
        }
        self.window.request_redraw()
    }
    fn active(&self) -> &Pane {
        self.tabs[self.tab].active()
    }
    fn sidebar(&self) -> i32 {
        self.sidebar_for(self.tabs.len())
    }
    fn sidebar_for(&self, count: usize) -> i32 {
        if self.s.tabs_visible(count)
            && self.s.vertical_tabs
            && self.r.width() >= 38 * self.r.cw
            && self.r.height() >= 2 * self.r.bar()
        {
            20 * self.r.cw
        } else {
            0
        }
    }
    fn on_tabs(&self, (x, y): (i32, i32)) -> bool {
        if !self.s.tabs_visible(self.tabs.len()) {
            return false;
        }
        let side = self.sidebar();
        if side > 0 { x < side } else { y < self.r.bar() }
    }
    fn body(&self) -> Rect {
        self.body_for(self.tabs.len())
    }
    fn body_for(&self, count: usize) -> Rect {
        let x = self.sidebar_for(count);
        let y = if x > 0 || !self.s.tabs_visible(count) {
            0
        } else {
            self.r.bar()
        };
        Rect {
            x,
            y,
            w: self.r.width() - x - self.inspector.width(self.r.width() - x, self.r.cw),
            h: (self.r.height() - y).max(0),
        }
    }
    fn spawn(&mut self, rows: Option<bool>, cwd: Option<PathBuf>, cmd: &[String]) -> Result<()> {
        ensure!(
            self.tabs.iter().map(|t| t.panes.len()).sum::<usize>() < 64,
            "64 sessions already open"
        );
        let id = next_id();
        let p = Pane::spawn(
            id,
            {
                let proxy = self.proxy.clone();
                Arc::new(move |notice| {
                    let _ = proxy.send_event(AppEvent::Terminal(notice));
                })
            },
            geometry(
                self.r.metrics(),
                self.body_for(self.tabs.len() + usize::from(rows.is_none())),
            ),
            &self.s,
            &self.theme,
            cwd,
            cmd,
        )?;
        if !self.tabs.is_empty() {
            self.active().focus(false)
        }
        if let Some(rows) = rows {
            let t = &mut self.tabs[self.tab];
            t.zoom = false;
            t.tree.split(t.active().id, id, rows);
            t.current = t.panes.len();
            t.panes.push(p);
        } else {
            self.tab = self.s.insertion(self.tab, self.tabs.len());
            self.tabs.insert(
                self.tab,
                Tab {
                    panes: vec![p],
                    current: 0,
                    tree: Split::Leaf(id),
                    label: String::new(),
                    zoom: false,
                },
            );
        }
        self.changed();
        Ok(())
    }
    fn changed(&mut self) {
        self.shortcuts.cancel_prefix();
        self.pending_paste = None;
        self.overlay = Overlay::None;
        self.drag = Drag::None;
        self.preedit.clear();
        self.wheel = 0.;
        self.horizontal = 0.;
        self.held.clear();
        self.search_at = None;
        let t = &mut self.tabs[self.tab];
        t.panes[t.current].bell = false;
        self.active().focus(self.focused);
        self.layout();
        self.title();
    }
    fn title(&self) {
        if self.editor.is_some() {
            return;
        }
        if self.window_label.is_empty() {
            self.window
                .set_title(&format!("{}  ·  Hioke", self.tabs[self.tab].name()))
        } else {
            self.window.set_title(&self.window_label)
        }
    }
    fn refresh_icons(&mut self) {
        self.icons_at = None;
        if !self.s.tab_icons {
            return;
        }
        let mut changed = false;
        for t in &mut self.tabs {
            let p = &mut t.panes[t.current];
            if p.ended.is_some() {
                continue;
            }
            let name = foreground(p.pid);
            if name != p.program {
                p.program = name;
                changed = true
            }
        }
        if changed {
            self.title();
            self.window.request_redraw()
        }
    }
    fn schedule_save(&mut self) {
        self.dirty = true
    }
    fn layout(&mut self) {
        if self.inspector.trace.as_ref().is_some_and(|(id, _)| {
            self.tabs.is_empty() || self.active().id != *id || self.inspector_bounds().w == 0
        }) {
            self.inspector.trace = None;
            self.inspector.scroll = 0
        }
        self.icons_at = Some(Instant::now());
        self.schedule_save();
        self.screen.reset_motion();
        if self.editor.is_some() {
            self.window.request_redraw();
            return;
        }
        let body = self.body();
        let t = &mut self.tabs[self.tab];
        if t.zoom {
            t.panes[t.current].resize(self.r.metrics(), body, &self.s)
        } else {
            t.tree.layout(body, &mut |id, area| {
                if let Some(p) = t.panes.iter_mut().find(|p| p.id == id) {
                    p.resize(self.r.metrics(), area, &self.s)
                }
            })
        }
        self.window.request_redraw();
    }
    fn switch(&mut self, i: usize) {
        if i >= self.tabs.len() {
            return;
        }
        self.active().focus(false);
        self.tab = i;
        self.changed();
    }
    fn user_close(&mut self, tab: usize, pane: Option<usize>) {
        let t = &self.tabs[tab];
        let protected = match pane {
            Some(i) => t.panes.get(i).filter(|p| p.read_only),
            None => t.panes.iter().find(|p| p.read_only),
        };
        if let Some(p) = protected {
            self.overlay = Overlay::ConfirmLocked(p.id, pane.is_none());
            self.window.request_redraw()
        } else {
            self.close(tab, pane)
        }
    }
    fn close(&mut self, tab: usize, pane: Option<usize>) {
        self.schedule_save();
        if self.tabs.len() == 1 && (pane.is_none() || self.tabs[tab].panes.len() == 1) {
            self.request = Some(Request::Close);
            return;
        }
        let current = tab == self.tab;
        let shown = self.s.tabs_visible(self.tabs.len());
        remove_pane(
            &mut self.tabs,
            &mut self.tab,
            tab,
            pane,
            self.s.close_tab_focus == "left",
        );
        if !current && shown != self.s.tabs_visible(self.tabs.len()) {
            self.layout();
        }
        if current {
            self.changed()
        } else {
            self.window.request_redraw()
        }
    }
    fn alert(&mut self, msg: impl Into<String>) {
        self.message = Some((msg.into(), Instant::now() + Duration::from_secs(2)));
        self.window.request_redraw();
    }
    fn clipboard(&mut self) -> Option<&mut Clipboard> {
        if self.clipboard.is_none() {
            self.clipboard = Clipboard::new().ok()
        }
        self.clipboard.as_mut()
    }
    fn store(&mut self, kind: Kind, s: String) {
        let _ = self.try_store(kind, s);
    }
    fn try_store(&mut self, kind: Kind, s: String) -> bool {
        if s.is_empty() {
            return false;
        }
        if self.clipboard().is_none_or(|c| !platform::copy(c, kind, s)) {
            self.alert("Clipboard unavailable");
            return false;
        }
        true
    }
    fn paste(&mut self, kind: Kind) {
        if let Some(s) = self.clipboard().and_then(|c| platform::paste(c, kind)) {
            if self.overlay != Overlay::None {
                self.edit(&s);
                return;
            }
            if s.len() > MAX_INPUT {
                self.alert("Paste exceeds 4 MiB");
                return;
            }
            let bracketed = self.active().mode().contains(Mode::BRACKETED_PASTE);
            let b = input::paste(&s, bracketed);
            if !bracketed && s.contains(['\n', '\r']) {
                self.pending_paste = Some((self.active().id, b));
                self.overlay = Overlay::ConfirmPaste;
                self.window.request_redraw();
                return;
            }
            self.send(&b);
        } else {
            self.alert("No clipboard text")
        }
    }
    fn send(&mut self, b: &[u8]) {
        if self.active().ended.is_some() {
            self.alert("Command finished   ·   Enter closes this pane");
            return;
        }
        if self.active().read_only {
            self.alert("Pane is read-only");
            return;
        }
        if self.s.tab_icons && b.contains(&b'\r') {
            self.icons_at = Some(Instant::now() + Duration::from_millis(150))
        }
        if !b.is_empty() && !self.active().input(b, self.s.selection_clear_on_typing) {
            self.alert("Input queue full")
        }
        self.blinking = true;
        self.deadline = Instant::now() + Duration::from_millis(560);
        self.window.request_redraw();
    }
    fn notice(&mut self, i: usize, j: usize, e: Event) {
        let active = i == self.tab && j == self.tabs[i].current;
        let p = &mut self.tabs[i].panes[j];
        p.receive(&e, self.s.trust_osc7);
        match e {
            Event::Wakeup => {
                if self.s.tab_icons && self.icons_at.is_none() {
                    self.icons_at = Some(Instant::now() + Duration::from_millis(450))
                }
                if self.overlay == Overlay::Overview {
                    self.overview_at
                        .get_or_insert_with(|| Instant::now() + Duration::from_millis(66));
                } else if i == self.tab {
                    self.window.request_redraw()
                }
                return;
            }
            Event::Exit | Event::ChildExit(_) => {
                if !p.hold {
                    self.close(i, Some(j));
                    return;
                }
                let status = exit_label(&e);
                p.ended = Some(status.clone());
                p.program.clear();
                if active {
                    self.title();
                    self.alert(format!("{status}   ·   Enter closes this pane"))
                }
            }
            Event::Title(s) => {
                p.title = s.chars().filter(|c| !c.is_control()).take(128).collect();
                if active {
                    self.title()
                }
            }
            Event::ResetTitle => {
                p.title.clear();
                if active {
                    self.title()
                }
            }
            Event::TextAreaSizeRequest(f) => {
                p.send(f(p.size).as_bytes());
                return;
            }
            Event::ClipboardStore(ty, s) if active && self.focused && s.len() <= MAX_INPUT => self
                .store(
                    match ty {
                        ClipboardType::Clipboard => Kind::Clipboard,
                        ClipboardType::Selection => Kind::Primary,
                    },
                    s,
                ),
            Event::ShellPrompt => {
                if active {
                    self.title()
                }
            }
            Event::CommandFinished(duration, status) => {
                let focused = active && self.focused && !self.hidden && self.editor.is_none();
                if let Some(message) = completion::finish(&self.s, p, focused, duration, status) {
                    self.alert(message)
                }
            }
            Event::Progress(..) => {}
            Event::Notification(title, body) if self.s.desktop_notifications => {
                hioke_desktop::notify::send(p.id, &title, &body);
                p.bell = !active || !self.focused;
            }
            Event::Bell => {
                p.bell = !active || !self.focused;
                if active {
                    self.alert("Bell")
                }
            }
            _ => return,
        }
        self.window.request_redraw();
    }
    fn action(&mut self, a: Action) {
        self.shortcuts.cancel_prefix();
        self.overlay = Overlay::None;
        self.query.clear();
        self.choice = 0;
        let n = self.tabs.len();
        match a {
            Resize(axis, direction) => {
                let delta = if axis { self.r.ch } else { self.r.cw * 2 };
                self.resize_split(axis, direction * delta)
            }
            SplitAuto => {
                let area = self.active().area;
                self.action(if area.w >= area.h {
                    Vertical
                } else {
                    Horizontal
                })
            }
            New | Vertical | Horizontal | SplitAbove | SplitLeft => {
                let old = self.active().id;
                let split = match a {
                    New => None,
                    _ => Some(matches!(a, Horizontal | SplitAbove)),
                };
                let inherit = if split.is_some() {
                    self.s.split_inherit_directory
                } else {
                    self.s.tab_inherit_directory
                };
                let cwd = if inherit { self.active().cwd() } else { None };
                if let Err(e) = self.spawn(split, cwd, &[]) {
                    self.alert(e.to_string())
                } else if matches!(a, SplitLeft | SplitAbove) {
                    let t = &mut self.tabs[self.tab];
                    t.tree.swap(old, t.active().id);
                    self.layout()
                }
            }
            ToTab(_) | PreviousPrompt | NextPrompt | Output | ListTabs | ReadOnly | Equalize
            | Reload | FindSelection | CopyTitle | CopyPath | PastePrimary | ExportScreen
            | Export | Top | Bottom | ResetTerminal => self.extra(a),
            SaveSession | LoadSession => self.manual(a == SaveSession),
            NewWindow
            | EditConfig
            | QuickTerminal
            | Detach(_)
            | WindowPicker(_)
            | NextWindow(_)
            | ChosenWindow(_, _)
            | MergeWindows
            | SaveGroup
            | LoadGroup
            | PopPane => self.request = Some(Request::Action(a)),
            CloseAll => self.overlay = Overlay::ConfirmAll,
            Close => self.user_close(self.tab, Some(self.tabs[self.tab].current)),
            Vi => {
                self.active().term.lock().toggle_vi_mode();
                if self.active().mode().contains(Mode::VI) {
                    self.alert("Selection mode   h j k l move   v select   y copy   Esc exit")
                }
            }
            CloseOthers(right) => {
                if self.tabs.len() > if right { self.tab + 1 } else { 1 } {
                    self.overlay = Overlay::ConfirmTabs(right, self.active().id);
                }
            }
            CloseTab => self.user_close(self.tab, None),
            Next | Prev => self.switch((self.tab + if a == Next { 1 } else { n - 1 }) % n),
            Left | Right => self.offset_tab(if a == Left { -1 } else { 1 }),
            Focus | PreviousPane => {
                self.active().focus(false);
                let t = &mut self.tabs[self.tab];
                let len = t.panes.len();
                t.current = (t.current + if a == Focus { 1 } else { len - 1 }) % len;
                self.changed()
            }
            Zoom => {
                let t = &mut self.tabs[self.tab];
                if t.panes.len() > 1 {
                    t.zoom = !t.zoom;
                    self.layout()
                }
            }
            Search => {
                self.overlay = Overlay::Find;
                self.find_status = "";
                self.active().term.lock().selection = None
            }
            RenameWindow => {
                self.overlay = Overlay::WindowName;
                self.query = self.window_label.clone().into()
            }
            RenamePane => {
                self.overlay = Overlay::PaneName;
                self.query = self.active().label.clone().into()
            }
            Rename => {
                self.overlay = Overlay::Name;
                self.query = self.tabs[self.tab].label.clone().into()
            }
            Keyboard => {
                self.window.set_ime_allowed(false);
                self.window.set_ime_allowed(true);
                if let Err(e) = hioke_desktop::request_keyboard() {
                    self.alert(e.to_string())
                }
            }
            OpenConfig => {
                if let Err(e) = self.open_config() {
                    self.alert(format!("Open config: {e}"))
                }
            }
            Preferences => {
                self.inspector.trace = None;
                self.active().focus(false);
                self.editor = Some(Editor::new(&self.s, self.r.size, self.r.families()));
                self.r.configure(hioke_config::DEFAULT_FONT, 14., 1.4, 8);
                self.held.clear();
                self.drag = Drag::None;
                self.window.set_ime_allowed(false);
                self.window.set_cursor(CursorIcon::Default);
                self.window.set_title("Settings  ·  Hioke");
            }
            Palette => {
                self.menu_name = "Command";
                self.menu = COMMANDS
                    .iter()
                    .map(|&(a, n, k)| {
                        #[cfg(target_os = "macos")]
                        let k = macos::label(a, k);
                        (a, n.to_owned(), k)
                    })
                    .collect();
                self.overlay = Overlay::Commands;
            }
            Profiles => {
                self.menu_name = "Profile";
                self.launchers = self.s.launchers();
                self.menu = vec![(New, "Default shell".to_owned(), "")];
                self.menu.extend(
                    self.launchers
                        .iter()
                        .enumerate()
                        .map(|(i, (name, _))| (Run(i), name.clone(), "")),
                );
                self.overlay = Overlay::Commands;
            }
            Run(i) => {
                let (name, args) = self.launchers[i].clone();
                let cwd = if self.s.tab_inherit_directory {
                    self.active().cwd()
                } else {
                    None
                };
                match self.spawn(None, cwd, &args) {
                    Ok(()) => {
                        self.tabs[self.tab].label = name;
                        self.title()
                    }
                    Err(err) => self.alert(err.to_string()),
                }
            }
            NotifyOnce => {
                let t = &mut self.tabs[self.tab];
                let p = &mut t.panes[t.current];
                p.notify_once = !p.notify_once;
                let armed = p.notify_once;
                self.alert(if armed {
                    "Next command alert enabled · requires OSC 133"
                } else {
                    "Next command alert canceled"
                })
            }
            Copy | CopyAs(_) => {
                let format = if let CopyAs(f) = a {
                    f
                } else {
                    self.s.copy_format
                };
                if self.copy_selection(format, false, true) && self.s.selection_clear_on_copy {
                    self.active().term.lock().selection = None
                }
            }
            Paste => self.paste(Kind::Clipboard),
            All => {
                let mut t = self.active().term.lock();
                let mut sel = Selection::new(
                    SelectionType::Simple,
                    Point::new(t.topmost_line(), Column(0)),
                    Side::Left,
                );
                sel.update(
                    Point::new(t.bottommost_line(), t.last_column()),
                    Side::Right,
                );
                t.selection = Some(sel);
            }
            Clear | ClearScreen => {
                use alacritty_terminal::vte::ansi::{ClearMode, Handler};
                let mut t = self.active().term.lock();
                if a == ClearScreen {
                    t.clear_screen(ClearMode::All);
                    t.goto(0, 0);
                }
                t.selection = None;
                t.clear_screen(ClearMode::Saved);
            }
            Larger | Smaller | Reset => {
                let px = match a {
                    Larger => self.r.size + 1.,
                    Smaller => self.r.size - 1.,
                    _ => self.s.font_size,
                };
                self.r.set_font(px, self.r.scale);
                self.layout();
            }
            WindowClose => self.request_close(),
            TabOverview => {
                self.choice = self.tab;
                self.overlay = Overlay::Overview;
                self.wheel = 0.;
                self.held.clear();
                self.drag = Drag::None;
                self.window.set_cursor(CursorIcon::Default);
            }
            TraceControls => {
                if !self.inspector.open {
                    self.action(Inspect)
                }
                if self.inspector_bounds().w > 0 {
                    self.inspector_action(32)
                }
            }
            Inspect => {
                self.inspector.trace = None;
                self.inspector.open = !self.inspector.open;
                self.inspector.scroll = 0;
                if self.inspector.open && self.inspector_bounds().w == 0 {
                    self.alert("Widen the window to show the inspector")
                }
                self.layout()
            }
            Maximize => self.window.set_maximized(!self.window.is_maximized()),
            Decorations => {
                self.window.set_decorations(!self.window.is_decorated());
                platform::titlebar(&self.window);
            }
            ResetSize => {
                self.window.set_fullscreen(None);
                self.window.set_maximized(false);
                let _ = self.window.request_inner_size(self.initial_size);
            }
            LastTab => self.switch(n - 1),
            MouseReports => {
                self.mouse_reports = !self.mouse_reports;
                self.alert(if self.mouse_reports {
                    "Application mouse reporting enabled"
                } else {
                    "Local mouse selection enabled"
                })
            }
            ToggleOpacity => {
                self.toggle_opacity = !self.toggle_opacity;
                self.apply_appearance()
            }
            ScrollSelection | CopyLink | ExportSelection | Page(_) => self.extra(a),
            Full => self.window.set_fullscreen(
                self.window
                    .fullscreen()
                    .is_none()
                    .then_some(Fullscreen::Borderless(None)),
            ),
        }
        self.window.request_redraw();
    }
    fn launch(&mut self, mut cmd: std::process::Command) {
        match cmd.spawn() {
            Ok(mut child) => {
                std::thread::spawn(move || child.wait());
            }
            Err(e) => self.alert(e.to_string()),
        }
    }
    fn find(&mut self, next: bool, forward: bool, limited: bool) {
        self.search_at = None;
        let mut t = self.tabs[self.tab].active().term.lock();
        let old = t.selection.take().and_then(|s| s.to_range(&*t));
        if self.query.is_empty() {
            self.find_status = "";
            return;
        }
        let Ok(mut re) = RegexSearch::new(&self.query) else {
            self.find_status = "Invalid regex";
            return;
        };
        let dir = if forward {
            Direction::Right
        } else {
            Direction::Left
        };
        let origin = if next && let Some(s) = old {
            if forward {
                s.end.add(&*t, Boundary::None, 1)
            } else {
                s.start.sub(&*t, Boundary::None, 1)
            }
        } else {
            Point::new(
                t.bottommost_line() - t.grid().display_offset(),
                t.last_column(),
            )
        };
        let limit = (limited && t.total_lines() > 1000).then_some(1000);
        if let Some(m) = t.search_next(&mut re, origin, dir, dir, limit) {
            t.scroll_to_point(*m.start());
            let mut s = Selection::new(SelectionType::Simple, *m.start(), Side::Left);
            s.update(*m.end(), Side::Right);
            t.selection = Some(s);
            self.find_status = "Enter ↑  Shift Enter ↓";
        } else {
            if limit.is_some() {
                self.find_status = "Searching…";
                self.search_at = Some(Instant::now() + Duration::from_millis(250));
            } else {
                self.find_status = "No match"
            }
        }
    }
    fn edit(&mut self, s: &str) {
        self.query.replace(s);
        self.choice = 0;
        if self.overlay == Overlay::Find {
            self.find(false, false, true)
        }
        self.window.request_redraw();
    }
    fn vi(&mut self, key: Key<&str>, c: &str, shift: bool) {
        use alacritty_terminal::vi_mode::ViMotion as V;
        self.window.request_redraw();
        let mut t = self.active().term.lock();
        match (&key, c) {
            (Key::Named(N::Escape), _) | (_, "q" | "i") => {
                t.selection = None;
                t.toggle_vi_mode()
            }
            (_, "y") | (Key::Named(N::Enter), _) => {
                drop(t);
                self.copy_selection(self.s.copy_format, false, true);
                let mut t = self.active().term.lock();
                t.selection = None;
                t.toggle_vi_mode()
            }
            (_, "g") => {
                let line = if shift {
                    t.bottommost_line()
                } else {
                    t.topmost_line()
                };
                t.vi_goto_point(Point::new(line, Column(0)))
            }
            (_, "v") => {
                t.selection = if t.selection.is_some() {
                    None
                } else {
                    let mut sel = Selection::new(
                        if shift {
                            SelectionType::Lines
                        } else {
                            SelectionType::Simple
                        },
                        t.vi_mode_cursor.point,
                        Side::Left,
                    );
                    sel.include_all();
                    Some(sel)
                };
            }
            _ => {
                let motion = match (key, c) {
                    (Key::Named(N::ArrowUp), _) | (_, "k") => V::Up,
                    (Key::Named(N::ArrowDown), _) | (_, "j") => V::Down,
                    (Key::Named(N::ArrowLeft), _) | (_, "h") => V::Left,
                    (Key::Named(N::ArrowRight), _) | (_, "l") => V::Right,
                    (_, "b") => V::WordLeft,
                    (_, "w") => V::WordRight,
                    (_, "e") => V::WordRightEnd,
                    (_, "0") => V::First,
                    (_, "$") => V::Last,
                    (_, "^") => V::FirstOccupied,
                    (_, "%") => V::Bracket,
                    _ => return,
                };
                t.vi_motion(motion)
            }
        }
    }
    fn key(&mut self, e: KeyEvent) {
        if e.state == ElementState::Released {
            if self.sequence_release(&e) {
                return;
            }
            if self.held.remove(&e.physical_key) {
                let mode = self.active().mode();
                if mode.contains(Mode::REPORT_EVENT_TYPES) {
                    let b = input::keyboard::encode(e, self.mods, mode);
                    if !b.is_empty() {
                        self.active().send(&b);
                    }
                }
            }
            return;
        }
        if !self.preedit.is_empty() {
            return;
        }
        if self.overlay == Overlay::Overview {
            self.overview_key(e);
            return;
        }
        let key = e.logical_key.as_ref();
        let (ctrl, shift, alt) = (
            self.mods.control_key(),
            self.mods.shift_key(),
            self.mods.alt_key(),
        );
        let c = match key {
            Key::Character(s) => s.to_ascii_lowercase(),
            _ => String::new(),
        };
        if self.palette_key(&e) {
            self.overlay = Overlay::None;
            self.window.request_redraw();
            return;
        }
        if self.overlay == Overlay::Find && self.search_shortcut(&e) {
            self.window.request_redraw();
            return;
        }
        if self.overlay != Overlay::None {
            match key {
                Key::Named(N::Escape) => {
                    self.pending_paste = None;
                    self.overlay = Overlay::None
                }
                Key::Named(N::Enter) => match self.overlay {
                    Overlay::Confirm => self.request = Some(Request::Close),
                    Overlay::ConfirmTabs(right, id) => {
                        self.overlay = Overlay::None;
                        if self.active().id == id {
                            self.tabs.truncate(self.tab + 1);
                            if !right {
                                self.tabs.drain(..self.tab);
                                self.tab = 0;
                            }
                            self.changed()
                        }
                    }
                    Overlay::ConfirmAll => self.request = Some(Request::CloseAll),
                    Overlay::ConfirmLocked(id, whole) => {
                        self.overlay = Overlay::None;
                        if let Some((i, j)) = self.tabs.iter().enumerate().find_map(|(i, t)| {
                            t.panes.iter().position(|p| p.id == id).map(|j| (i, j))
                        }) {
                            self.close(i, (!whole).then_some(j))
                        }
                    }
                    Overlay::ConfirmPaste => {
                        self.overlay = Overlay::None;
                        if let Some((id, data)) = self.pending_paste.take()
                            && self.active().id == id
                        {
                            self.send(&data)
                        }
                    }
                    Overlay::Name | Overlay::WindowName | Overlay::PaneName => {
                        let label = self.query.trim().to_owned();
                        self.schedule_save();
                        match self.overlay {
                            Overlay::Name => self.tabs[self.tab].label = label,
                            Overlay::PaneName => {
                                let tab = &mut self.tabs[self.tab];
                                tab.panes[tab.current].label = label
                            }
                            _ => self.window_label = label,
                        }
                        self.title();
                        self.overlay = Overlay::None
                    }
                    Overlay::Find => self.find(true, shift, false),
                    Overlay::Commands => {
                        if let Some(i) = matches(&self.menu, &self.query).get(self.choice) {
                            self.action(self.menu[*i].0)
                        }
                    }
                    _ => {}
                },
                _ if matches!(
                    self.overlay,
                    Overlay::Confirm
                        | Overlay::ConfirmAll
                        | Overlay::ConfirmTabs(..)
                        | Overlay::ConfirmLocked(..)
                        | Overlay::ConfirmPaste
                ) => {}
                _ if self.field_key(&key) => {}
                #[cfg(target_os = "macos")]
                _ if self.overlay_command(&e) => {}
                Key::Named(N::ArrowUp) => self.choice = self.choice.saturating_sub(1),
                Key::Named(N::ArrowDown) => {
                    self.choice = (self.choice + 1)
                        .min(matches(&self.menu, &self.query).len().saturating_sub(1))
                }

                _ if ctrl && c == "c" && self.overlay == Overlay::Find => self.action(Copy),
                _ if !ctrl && !alt => {
                    if let Some(s) = e.text {
                        self.edit(&s)
                    }
                }
                _ => {}
            }
            self.window.request_redraw();
            return;
        }
        let binding = self.binding(&e);
        if self.shortcuts.active() || binding.is_some() {
            self.window.request_redraw()
        }
        if let Some(name) = binding.as_ref().filter(|s| *s != "unbound") {
            self.dispatch_binding(name, &e);
            return;
        }
        if binding.is_none() {
            #[cfg(target_os = "macos")]
            if self.command_key(&e) {
                return;
            }
            #[cfg(target_os = "macos")]
            let alt = alt && self.digit_mods(&e);
            if alt
                && !ctrl
                && let Ok(i @ 1..=9) = c.parse::<usize>()
            {
                self.switch(i - 1);
                return;
            }
            if ctrl && alt {
                let arrow = match key {
                    Key::Named(N::ArrowLeft) => Some((-1, 0)),
                    Key::Named(N::ArrowRight) => Some((1, 0)),
                    Key::Named(N::ArrowUp) => Some((0, -1)),
                    Key::Named(N::ArrowDown) => Some((0, 1)),
                    _ => None,
                };
                if let Some((x, y)) = arrow
                    && self.tabs[self.tab].panes.len() > 1
                {
                    self.focus_split(x, y, shift);
                    return;
                }
            }
            let action = match key {
                Key::Named(N::Space) if ctrl && shift => Some(Vi),
                Key::Named(N::ArrowUp) if ctrl && shift => Some(PreviousPrompt),
                Key::Named(N::ArrowDown) if ctrl && shift => Some(NextPrompt),
                Key::Named(N::F12) if ctrl && shift => Some(QuickTerminal),
                Key::Named(N::F11)
                    if !ctrl
                        && !shift
                        && !alt
                        && !self
                            .active()
                            .mode()
                            .intersects(Mode::KITTY_KEYBOARD_PROTOCOL) =>
                {
                    Some(Full)
                }
                Key::Named(N::Tab) if ctrl => Some(if shift { Prev } else { Next }),
                Key::Named(N::PageUp) if ctrl => Some(if shift { Left } else { Prev }),
                Key::Named(N::PageDown) if ctrl => Some(if shift { Right } else { Next }),
                Key::Named(N::Insert) if shift => Some(Paste),
                _ if ctrl && !alt => match c.as_str() {
                    "," => Some(Preferences),
                    "+" | "=" => Some(Larger),
                    "-" | "_" => Some(Smaller),
                    "0" => Some(Reset),
                    _ if shift => match c.as_str() {
                        "o" => Some(Profiles),
                        "t" => Some(New),
                        "w" => Some(Close),
                        "q" => Some(CloseTab),
                        "n" => Some(NewWindow),
                        "m" => Some(Detach(false)),
                        "g" => Some(TabOverview),
                        "i" => Some(Inspect),
                        "b" => Some(ListTabs),
                        "l" => Some(Reload),
                        "s" => Some(SaveSession),
                        "y" => Some(LoadSession),
                        "c" => Some(Copy),
                        "v" => Some(Paste),
                        "a" => Some(All),
                        "r" => Some(Rename),
                        "p" => Some(Palette),
                        "k" => Some(Clear),
                        "f" => Some(Search),
                        "d" => Some(Vertical),
                        "e" => Some(Horizontal),
                        "]" | "}" => Some(Focus),
                        "z" => Some(Zoom),
                        _ => None,
                    },
                    _ => None,
                },
                _ => None,
            };
            if let Some(a) = action {
                if !e.repeat || matches!(a, Larger | Smaller | Next | Prev) {
                    self.action(a)
                }
                return;
            }
            if shift && !ctrl && !alt {
                let scroll = match key {
                    Key::Named(N::PageUp) => Some(Scroll::PageUp),
                    Key::Named(N::PageDown) => Some(Scroll::PageDown),
                    Key::Named(N::Home) => Some(Scroll::Top),
                    Key::Named(N::End) => Some(Scroll::Bottom),
                    _ => None,
                };
                if let Some(s) = scroll {
                    self.active().term.lock().scroll_display(s);
                    self.window.request_redraw();
                    return;
                }
            }
        }
        if self.active().mode().contains(Mode::VI) {
            self.vi(key, &c, shift);
            return;
        }
        if self.active().ended.is_some() {
            if !e.repeat && key == Key::Named(N::Enter) {
                self.action(Close)
            }
            return;
        }
        self.forward_key(e);
    }
    fn forward_key(&mut self, e: KeyEvent) {
        let key = e.logical_key.as_ref();
        let mode = self.active().mode();
        let physical = e.physical_key;
        let modifier = matches!(key, Key::Named(N::Control | N::Alt | N::Super | N::Shift));
        #[cfg(target_os = "macos")]
        let mods = self.typed_mods(&e);
        #[cfg(not(target_os = "macos"))]
        let mods = self.mods;
        let b = input::keyboard::encode(e, mods, mode);
        if b.is_empty() {
            return;
        }
        if self.active().read_only {
            self.alert("Pane is read-only");
            return;
        }
        if mode.contains(Mode::REPORT_EVENT_TYPES) {
            self.held.insert(physical);
        }
        if modifier {
            self.active().send(&b);
            return;
        }
        self.send(&b);
    }
}

impl Ui {
    fn tab_layout(&self) -> (usize, i32, usize) {
        let side = self.sidebar();
        if side > 0 {
            let visible = ((self.r.height() / self.r.bar() - 1).max(1)) as usize;
            let start = self.tab / visible * visible;
            return (start, side, (self.tabs.len() - start).min(visible));
        }
        let max = (self.r.width() - 3 * self.r.bar()).max(1);
        let visible = self.tabs.len().min((max / (self.r.cw * 9)).max(1) as usize);
        let width = (max / visible as i32).min(self.r.cw * 23).max(1);
        let start = (self.tab / visible) * visible;
        (start, width, (self.tabs.len() - start).min(visible))
    }
    fn cell_at(&self, (x, y): (i32, i32)) -> (usize, usize, Side) {
        let p = self.active();
        let u = x - p.area.x - self.r.pad();
        let v = y - p.area.y - self.r.pad();
        let visual = (u / self.r.cw).clamp(0, p.size.num_cols as i32 - 1) as usize;
        let row = (v / self.r.ch).clamp(0, p.size.num_lines as i32 - 1) as usize;
        let (col, rtl) = self
            .screen
            .layout(p.id)
            .map_or((visual, false), |m| m.hit(row, visual));
        let left = (u % self.r.cw < self.r.cw / 2) ^ rtl;
        (
            col.min(p.size.num_cols as usize - 1),
            row,
            if left { Side::Left } else { Side::Right },
        )
    }
    fn inspector_bounds(&self) -> Rect {
        let body = self.body();
        let x = body.x + body.w;
        Rect {
            x,
            y: body.y,
            w: self.r.width() - x,
            h: body.h,
        }
    }
    fn motion(&mut self, pos: (i32, i32)) {
        let prev = self.pointer;
        self.pointer = pos;
        if self.overlay == Overlay::Overview {
            self.window.request_redraw();
            return;
        }
        let (x, y) = pos;
        if self.inspector.open {
            if self.cell_at(prev) != self.cell_at(pos)
                || self.active().area.contains(prev.0, prev.1) != self.active().area.contains(x, y)
            {
                self.window.request_redraw()
            }
            if self.inspector_bounds().contains(x, y) && matches!(self.drag, Drag::None) {
                self.window.set_cursor(CursorIcon::Default);
                return;
            }
        }
        if self.s.focus_follows_mouse
            && self.focused
            && matches!(self.drag, Drag::None)
            && !self.shortcuts.active()
            && self.overlay == Overlay::None
            && self.preedit.is_empty()
            && self.held.is_empty()
            && self.mods.is_empty()
            && pos != prev
        {
            let t = &mut self.tabs[self.tab];
            if !t.zoom
                && !t.active().area.contains(x, y)
                && let Some(i) = t.panes.iter().position(|p| p.area.contains(x, y))
            {
                t.active().focus(false);
                t.current = i;
                self.changed();
            }
        }
        match self.drag {
            Drag::Tab => {
                let (start, width, n) = self.tab_layout();
                let i = start
                    + if self.sidebar() > 0 {
                        (y / self.r.bar() - 1).max(0) as usize
                    } else {
                        (x.max(0) / width) as usize
                    };
                if i < start + n && i != self.tab {
                    self.schedule_save();
                    self.tabs.swap(i, self.tab);
                    self.tab = i;
                    self.window.request_redraw()
                }
            }
            Drag::Divider => {
                let body = self.body();
                if self.tabs[self.tab].tree.drag(body, prev, pos) {
                    self.layout()
                }
            }
            Drag::Selecting => {
                let p = self.active();
                let (col, row, side) = self.cell_at(pos);
                let mut t = p.term.lock();
                let pt = Point::new(
                    Line(row as i32 - t.grid().display_offset() as i32),
                    Column(col),
                );
                if let Some(s) = &mut t.selection {
                    s.update(pt, side)
                }
                self.window.request_redraw();
            }
            drag => {
                self.window
                    .set_cursor(if self.on_tabs(pos) || platform::primary(self.mods) {
                        CursorIcon::Pointer
                    } else {
                        CursorIcon::Text
                    });
                let p = self.active();
                if !p.area.contains(x, y) || !self.mouse_reports || self.mods.shift_key() {
                    return;
                }
                let (col, row, _) = self.cell_at(pos);
                let old = self.cell_at(prev);
                if (col, row) == (old.0, old.1) {
                    return;
                }
                let mode = p.mode();
                let code = if let Drag::Mouse(b) = drag { b } else { 3 };
                if mode.contains(Mode::MOUSE_MOTION)
                    || (code != 3 && mode.contains(Mode::MOUSE_DRAG))
                {
                    p.send(&input::mouse(32 + code, col, row, false, mode, self.mods));
                }
            }
        }
    }
    fn link(&self, point: Point) -> Option<String> {
        let t = self.active().term.lock();
        let grid = t.grid();
        if point.line < t.topmost_line()
            || point.column > t.last_column()
            || point.line > t.bottommost_line()
        {
            return None;
        }
        let url = if let Some(link) = grid[point].hyperlink() {
            link.uri().to_string()
        } else {
            let mut s = String::new();
            let mut offset = 0;
            for x in 0..t.columns() {
                if x == point.column.0 {
                    offset = s.len()
                }
                s.push(grid[Point::new(point.line, Column(x))].c);
            }
            static RE: std::sync::LazyLock<regex::Regex> =
                std::sync::LazyLock::new(|| regex::Regex::new(r#"https?://[^\s<>"']+"#).unwrap());
            RE.find_iter(&s)
                .find(|m| m.range().contains(&offset))?
                .as_str()
                .trim_end_matches(['.', ',', ')', ']'])
                .into()
        };
        (url.starts_with("https://") || url.starts_with("http://")).then_some(url)
    }
    fn click(&mut self, button: MouseButton, down: bool) {
        if self.overlay == Overlay::Overview {
            if down {
                self.overview_click(button)
            }
            return;
        }
        let (x, y) = self.pointer;
        let code = match button {
            MouseButton::Left => 0,
            MouseButton::Middle => 1,
            MouseButton::Right => 2,
            _ => return,
        };
        if !down {
            match std::mem::replace(&mut self.drag, Drag::None) {
                Drag::Selecting => {
                    let format = if self.s.copy_on_select {
                        self.s.copy_format
                    } else {
                        CopyFormat::Plain
                    };
                    self.copy_selection(format, true, self.s.copy_on_select);
                }
                Drag::Mouse(b) => {
                    let (c, r, _) = self.cell_at(self.pointer);
                    let p = self.active();
                    p.send(&input::mouse(b, c, r, true, p.mode(), self.mods));
                }
                _ => {}
            }
            return;
        }
        if self.overlay != Overlay::None {
            if self.overlay == Overlay::Commands && code == 0 {
                let (left, top, w, lines) = self.popover();
                let items = matches(&self.menu, &self.query);
                let row = (y - top) / self.r.bar() - 1;
                if x >= left
                    && x <= left + w
                    && row >= 0
                    && row < lines as i32
                    && let Some(i) = items.get(self.choice.saturating_sub(lines - 1) + row as usize)
                {
                    self.action(self.menu[*i].0);
                    return;
                }
            }
            self.overlay = Overlay::None;
            self.pending_paste = None;
            self.window.request_redraw();
            return;
        }
        if self.on_tabs(self.pointer) {
            let (start, width, count) = self.tab_layout();
            let side = self.sidebar();
            let bar = self.r.bar();
            let edge = if side > 0 { side } else { self.r.width() };
            let header = y < bar;
            let i = if side > 0 {
                (y / bar - 1).max(0) as usize
            } else {
                (x.max(0) / width) as usize
            };
            if header && x >= edge - bar {
                self.action(Palette)
            } else if header && x >= edge - 2 * bar {
                self.action(Preferences)
            } else if side > 0 && header {
                self.action(if code == 2 { Profiles } else { New })
            } else if i < count {
                if code == 1 || (code == 0 && x % width > width - 3 * self.r.cw) {
                    self.user_close(start + i, None)
                } else {
                    self.switch(start + i);
                    if code == 2 {
                        self.action(Rename)
                    } else {
                        self.drag = Drag::Tab
                    }
                }
            } else if side == 0 && x < width * count as i32 + bar {
                self.action(if code == 2 { Profiles } else { New })
            }
            return;
        }
        let inspector = self.inspector_bounds();
        if inspector.contains(x, y) {
            if code == 0
                && let Some((id, _, _)) = self
                    .inspector
                    .controls(inspector, self.r.bar(), self.r.cw)
                    .into_iter()
                    .find(|(_, _, area)| area.contains(x, y))
            {
                self.inspector_action(id)
            }
            return;
        }
        let body = self.body();
        let t = &mut self.tabs[self.tab];
        if !t.zoom {
            if code == 0 && t.tree.drag(body, self.pointer, self.pointer) {
                self.drag = Drag::Divider;
                return;
            }
            if let Some(i) = t.panes.iter().position(|p| p.area.contains(x, y))
                && i != t.current
            {
                t.active().focus(false);
                t.current = i;
                self.changed()
            }
        }
        let (col, row, side) = self.cell_at(self.pointer);
        let p = self.active();
        let mode = p.mode();
        if self.mouse_reports && mode.intersects(Mode::MOUSE_MODE) && !self.mods.shift_key() {
            p.send(&input::mouse(code, col, row, false, mode, self.mods));
            self.drag = Drag::Mouse(code);
            return;
        }
        if code == 1 {
            self.paste(Kind::Primary);
            return;
        }
        if code == 2 {
            self.action(Paste);
            return;
        }
        let pt = Point::new(
            Line(row as i32 - p.term.lock().grid().display_offset() as i32),
            Column(col),
        );
        if platform::primary(self.mods)
            && let Some(url) = self.link(pt)
        {
            let mut cmd = platform::opener(false);
            cmd.arg(url);
            self.launch(cmd);
            return;
        }
        let now = Instant::now();
        let count = match self.last_click {
            Some((time, (a, b), c))
                if time.elapsed() < Duration::from_millis(350)
                    && (a - x).abs() <= 4
                    && (b - y).abs() <= 4 =>
            {
                c % 3 + 1
            }
            _ => 1,
        };
        self.last_click = Some((now, self.pointer, count));
        if count == 3 && platform::primary(self.mods) {
            self.select_output(Some(pt.line));
            self.window.request_redraw();
            return;
        }
        let ty = if self.mods.alt_key() {
            SelectionType::Block
        } else {
            match count {
                2 => SelectionType::Semantic,
                3 => SelectionType::Lines,
                _ => SelectionType::Simple,
            }
        };
        self.active().term.lock().selection = Some(Selection::new(ty, pt, side));
        self.drag = Drag::Selecting;
        self.window.request_redraw();
    }
    fn scroll(&mut self, delta: MouseScrollDelta) {
        if self.overlay == Overlay::Overview {
            self.overview_scroll(delta);
            return;
        }
        if self.inspector.open
            && self
                .inspector_bounds()
                .contains(self.pointer.0, self.pointer.1)
        {
            self.inspector.wheel(delta, self.r.ch);
            self.window.request_redraw();
            return;
        }
        let mode = self.active().mode();
        let app = self.mouse_reports && mode.intersects(Mode::MOUSE_MODE) && !self.mods.shift_key();
        let multiplier = if app { 1.0 } else { self.s.scroll_speed as f64 };
        let (x, y) = match delta {
            MouseScrollDelta::LineDelta(x, y) => (x as f64 * multiplier, y as f64 * multiplier),
            MouseScrollDelta::PixelDelta(p) => (p.x / self.r.cw as f64, p.y / self.r.ch as f64),
        };
        self.wheel += y;
        self.horizontal += x;
        let lines = self.wheel.trunc().clamp(-100., 100.) as i32;
        let cols = self.horizontal.trunc().clamp(-100., 100.) as i32;
        self.wheel = self.wheel.fract();
        self.horizontal = self.horizontal.fract();
        if cols != 0 && !self.on_tabs(self.pointer) && !self.mods.shift_key() {
            let (c, r, _) = self.cell_at(self.pointer);
            let bytes = if app {
                input::mouse(if cols > 0 { 66 } else { 67 }, c, r, false, mode, self.mods)
            } else if mode.contains(Mode::ALT_SCREEN | Mode::ALTERNATE_SCROLL) {
                input::encode(
                    &Key::Named(if cols > 0 {
                        N::ArrowLeft
                    } else {
                        N::ArrowRight
                    }),
                    None,
                    Mods::empty(),
                    mode,
                )
            } else {
                vec![]
            };
            if !bytes.is_empty() {
                self.active()
                    .send(&bytes.repeat(cols.unsigned_abs() as usize));
            }
        }
        if lines == 0 {
            return;
        }
        if platform::primary(self.mods) {
            self.action(if lines > 0 { Larger } else { Smaller });
            return;
        }
        if self.on_tabs(self.pointer) {
            self.action(if lines > 0 { Prev } else { Next });
            return;
        }
        let p = self.active();
        let mode = p.mode();
        if self.mouse_reports && mode.intersects(Mode::MOUSE_MODE) && !self.mods.shift_key() {
            let (c, r, _) = self.cell_at(self.pointer);
            let b = input::mouse(
                if lines > 0 { 64 } else { 65 },
                c,
                r,
                false,
                mode,
                self.mods,
            );
            p.send(&b.repeat(lines.unsigned_abs() as usize));
        } else if mode.contains(Mode::ALT_SCREEN | Mode::ALTERNATE_SCROLL) && !self.mods.shift_key()
        {
            let key = Key::Named(if lines > 0 { N::ArrowUp } else { N::ArrowDown });
            p.send(
                &input::encode(&key, None, Mods::empty(), mode)
                    .repeat(lines.unsigned_abs() as usize),
            );
        } else {
            p.term.lock().scroll_display(Scroll::Delta(lines));
            self.window.request_redraw()
        }
    }
    fn setting_event(&mut self, e: &W) -> Result<bool> {
        let Some(editor) = &mut self.editor else {
            return Ok(false);
        };
        let outcome = match e {
            W::DroppedFile(path) => {
                editor.image_path(path.to_str().unwrap_or_default());
                Outcome::Edit
            }
            W::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } if event.state.is_pressed()
                && editor.background_page()
                && platform::primary(self.mods)
                && matches!(event.logical_key.as_ref(),Key::Character(c) if c.eq_ignore_ascii_case("v")) =>
            {
                self.paste_image_path();
                return Ok(true);
            }
            W::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } if event.state.is_pressed() => editor.key(event.logical_key.as_ref(), self.mods),
            W::KeyboardInput { .. } | W::Ime(_) => return Ok(true),
            W::CursorMoved { position, .. } => {
                self.pointer = (position.x as i32, position.y as i32);
                Outcome::Edit
            }
            W::MouseInput {
                button: MouseButton::Left,
                state: ElementState::Pressed,
                ..
            } => editor.click(self.pointer),
            W::MouseInput { .. } => return Ok(true),
            W::MouseWheel { delta, .. } => {
                editor.wheel(match delta {
                    MouseScrollDelta::LineDelta(_, y) => (*y * self.r.bar() as f32) as i32,
                    MouseScrollDelta::PixelDelta(p) => p.y as i32,
                });
                Outcome::Edit
            }
            W::CloseRequested => Outcome::Cancel,
            W::RedrawRequested => {
                if !self.hidden {
                    self.r
                        .appearance(&editor.draft.font_features, editor.draft.background_opacity);
                    editor.draw(&mut self.r, self.pointer);
                    self.r.present(&self.window, hioke_settings::BG)?;
                    if editor.animating() {
                        self.window.request_redraw()
                    }
                }
                return Ok(true);
            }
            _ => return Ok(false),
        };
        self.setting_outcome(outcome)
    }
    fn paste_image_path(&mut self) {
        let text = self.clipboard().and_then(|c| c.get_text().ok());
        if let Some(editor) = self.editor.as_mut().filter(|e| e.background_page()) {
            editor.image_path(text.as_deref().unwrap_or_default());
            self.window.request_redraw()
        }
    }
    fn setting_outcome(&mut self, outcome: Outcome) -> Result<bool> {
        let Some(editor) = &mut self.editor else {
            return Ok(false);
        };
        self.window.request_redraw();
        if outcome == Outcome::Edit {
            return Ok(true);
        }
        if outcome == Outcome::Save {
            if editor.draft.background_image != self.s.background_image
                && let Err(e) = self.r.image_status(&editor.draft.background_image)
            {
                editor.error = e.to_string();
                return Ok(true);
            }
            let result = self
                .config_path
                .as_deref()
                .ok_or_else(|| anyhow::anyhow!("No configuration directory"))
                .and_then(|path| editor.draft.save(path, &self.s));
            if let Err(e) = result {
                editor.error = format!("Save failed — {e}");
                return Ok(true);
            }
        }
        let editor = self.editor.take().unwrap();
        let size = if outcome == Outcome::Save {
            self.toggle_opacity = false;
            self.s = editor.draft;
            self.theme = hioke_settings::active_theme(&self.s, self.scheme);
            for t in &mut self.tabs {
                for p in &mut t.panes {
                    p.apply_settings(&self.s, &self.theme)
                }
            }
            self.alert("Settings saved");
            self.request = Some(Request::Preferences);
            self.s.font_size
        } else {
            editor.original_zoom
        };
        self.apply_appearance();
        self.r
            .configure(&self.s.font, size, self.s.line_height, self.s.padding);
        self.window.set_cursor(CursorIcon::Text);
        self.window.set_ime_allowed(true);
        self.active().focus(self.focused);
        self.blinking = true;
        self.deadline = Instant::now() + Duration::from_millis(560);
        self.title();
        self.layout();
        Ok(true)
    }
    fn request_close(&mut self) {
        if self
            .tabs
            .iter()
            .any(|t| t.panes.iter().any(|p| p.read_only))
            || self.s.confirm_close && (self.tabs.len() > 1 || self.tabs[0].panes.len() > 1)
        {
            self.overlay = Overlay::Confirm;
            self.window.request_redraw()
        } else {
            self.request = Some(Request::Close)
        }
    }
    fn apply_appearance(&mut self) {
        let opacity = match (self.s.background_opacity, self.toggle_opacity) {
            (100, true) => 85,
            (_, true) => 100,
            (n, false) => n,
        };
        platform::settings(&self.window, &self.s);
        self.window
            .set_blur(self.s.background_blur && opacity < 100);
        self.r.appearance(&self.s.font_features, opacity)
    }
    pub fn event(&mut self, e: W) -> Result<()> {
        if self.tabs.is_empty() {
            return Ok(());
        }
        if self.setting_event(&e)? {
            return Ok(());
        }
        match e {
            W::CloseRequested => self.request_close(),
            W::Moved(pos) if !self.window.is_maximized() && self.window.fullscreen().is_none() => {
                self.normal_position = Some([pos.x, pos.y]);
                self.schedule_save();
            }
            W::Resized(s) => {
                if s.width > 0 && s.height > 0 {
                    if !self.window.is_maximized() && self.window.fullscreen().is_none() {
                        self.normal_size = [s.width, s.height].map(|n| {
                            (f64::from(n) / self.window.scale_factor())
                                .round()
                                .clamp(1., 16384.) as u32
                        });
                    }
                    self.r.resize(s.width, s.height);
                    self.layout()
                }
            }
            W::ScaleFactorChanged { scale_factor, .. } => {
                self.r.set_font(self.r.size, scale_factor);
                self.layout()
            }
            W::Focused(on) => {
                self.screen.reset_motion();
                self.ime_area = None;
                self.focused = on;
                self.active().focus(on && self.editor.is_none());
                self.drag = Drag::None;
                if !on {
                    self.shortcuts = Default::default();
                    self.held.clear();
                    self.mods = Mods::empty()
                }
                self.window.request_redraw()
            }
            W::Occluded(hidden) => {
                self.hidden = hidden;
                if !hidden {
                    self.window.request_redraw()
                }
            }
            W::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } => self.key(event),
            W::ModifiersChanged(m) => {
                #[cfg(target_os = "macos")]
                {
                    self.option_alt = macos::option_is_alt(&self.s, &m);
                }
                self.mods = m.state()
            }
            W::Ime(Ime::Commit(s)) => {
                self.preedit.clear();
                if self.overlay != Overlay::None {
                    self.edit(&s)
                } else {
                    self.send(s.as_bytes())
                }
            }
            W::Ime(Ime::Preedit(s, _)) if s != self.preedit => {
                if self.s.selection_clear_on_typing
                    && !s.is_empty()
                    && self.overlay == Overlay::None
                    && !self.active().read_only
                {
                    self.active().term.lock().selection = None;
                }
                self.preedit = s;
                self.window.request_redraw()
            }
            W::Ime(Ime::Enabled) => {
                self.ime_area = None;
                self.window.request_redraw()
            }
            W::Ime(Ime::Disabled) if !self.preedit.is_empty() => {
                self.preedit.clear();
                self.window.request_redraw()
            }
            W::CursorMoved { position, .. } => self.motion((position.x as i32, position.y as i32)),
            W::MouseInput { button, state, .. } => {
                self.click(button, state == ElementState::Pressed)
            }
            W::MouseWheel { delta, .. } => self.scroll(delta),
            W::DroppedFile(path) if self.overlay == Overlay::None => {
                let text = format!("'{}' ", path.to_string_lossy().replace('\'', "'\\''"));
                if !text.contains(['\n', '\r', '\x1b']) {
                    self.send(text.as_bytes())
                }
            }
            W::RedrawRequested if !self.hidden => {
                self.draw()?;
                // Reapply outer coordinates once the X11 decorations exist.
                if let Some(pos) = self.restore_position.take() {
                    self.window.set_outer_position(pos);
                }
                // X11 window managers ignore NET_WM_STATE requests before mapping.
                if let Some((maximized, fullscreen)) = self.mode_on_map.take() {
                    if maximized {
                        self.window.set_maximized(true);
                    }
                    if fullscreen {
                        self.window
                            .set_fullscreen(Some(Fullscreen::Borderless(None)));
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
    fn wait(&mut self) -> Option<Instant> {
        let now = Instant::now();
        if self.message.as_ref().is_some_and(|(_, d)| *d <= now) {
            self.message = None;
            self.window.request_redraw()
        }
        let mut next = self.message.as_ref().map(|(_, d)| *d);
        if self.access_pending {
            if now >= self.access_next {
                self.sync_access()
            } else {
                next = Some(next.map_or(self.access_next, |v| v.min(self.access_next)))
            }
        }
        if !self.hidden
            && self.editor.is_none()
            && self.overlay != Overlay::Overview
            && let Some(at) = self.screen.animation
        {
            if now >= at {
                self.screen.animation = None;
                self.window.request_redraw()
            } else {
                next = Some(next.map_or(at, |n| n.min(at)))
            }
        }
        self.progress_timer(now, &mut next);
        if let Some(at) = self.shortcuts.deadline {
            if now >= at {
                self.expire_sequence()
            } else {
                next = Some(next.map_or(at, |n| n.min(at)))
            }
        }

        if self.overlay == Overlay::Find
            && let Some(at) = self.search_at
        {
            if at <= now {
                self.find(false, false, false);
                self.window.request_redraw()
            } else {
                next = Some(next.map_or(at, |n| n.min(at)))
            }
        }
        if matches!(self.drag, Drag::Selecting) && self.focused {
            let a = self.active().area;
            let y = self.pointer.1;
            let delta = if y < a.y + self.r.pad() {
                1 + (a.y + self.r.pad() - y) / self.r.ch
            } else if y >= a.y + a.h - self.r.pad() {
                -1 - (y - a.y - a.h + self.r.pad()) / self.r.ch
            } else {
                0
            };
            if delta != 0 {
                if now >= self.scroll_at {
                    self.active()
                        .term
                        .lock()
                        .scroll_display(Scroll::Delta(delta.clamp(-20, 20)));
                    self.motion(self.pointer);
                    self.scroll_at = now + Duration::from_millis(25);
                }
                next = Some(next.map_or(self.scroll_at, |n| n.min(self.scroll_at)));
            }
        }
        let blink = self
            .editor
            .as_ref()
            .map_or(self.screen.blinking, |e| e.draft.blink);
        if self.focused && !self.hidden && blink {
            if self.deadline <= now {
                self.blinking = !self.blinking;
                self.deadline = now + Duration::from_millis(560);
                self.window.request_redraw()
            }
            next = Some(next.map_or(self.deadline, |d| d.min(self.deadline)));
        }
        if let Some(at) = self.overview_at {
            if at <= now || self.overlay != Overlay::Overview {
                self.overview_at = None;
                self.window.request_redraw();
            } else {
                next = Some(next.map_or(at, |n| n.min(at)))
            }
        }
        if let Some(at) = self.icons_at {
            if at <= now {
                self.refresh_icons()
            } else {
                next = Some(next.map_or(at, |n| n.min(at)))
            }
        }
        next
    }
    fn popover(&self) -> (i32, i32, i32, usize) {
        let width = (self.r.width() - 2 * self.r.pad()).min(60 * self.r.cw);
        let lines = ((self.r.height() / self.r.bar()) - 3).clamp(1, 8) as usize;
        (
            (self.r.width() - width) / 2,
            self.r.bar() + self.r.pad(),
            width,
            lines,
        )
    }
    fn draw(&mut self) -> Result<()> {
        self.r.select_wallpaper(&self.s);
        if self.overlay == Overlay::Overview {
            return self.draw_overview();
        }
        self.screen.animation = None;
        self.screen.ligatures = self.s.ligatures;
        self.screen.contextual_shaping = self.s.contextual_shaping;
        self.screen.glide_ms = if self.preedit.is_empty() {
            self.s.cursor_glide_ms
        } else {
            0
        };
        let show_tabs = self.s.tabs_visible(self.tabs.len());
        let (start, width, count) = self.tab_layout();
        let (left, top, pw, lines) = self.popover();
        let side = self.sidebar();
        let inspector = self.inspector_bounds();
        let hover = (inspector.w > 0
            && self.active().area.contains(self.pointer.0, self.pointer.1))
        .then(|| {
            let (col, row, _) = self.cell_at(self.pointer);
            (col, row)
        });
        self.screen.begin_frame(self.s.bidi);
        let r = &mut self.r;
        r.begin();
        let (cw, ch, bar, pad) = (r.cw, r.ch, r.bar(), (r.bar() - r.ch) / 2);
        let accent = self.theme.accent;
        let tab = &self.tabs[self.tab];
        for (i, p) in tab.panes.iter().enumerate() {
            if tab.zoom && i != tab.current {
                continue;
            }
            self.screen.pane(
                r,
                p,
                &self.theme,
                self.focused && i == tab.current,
                self.blinking,
            );
            let a = p.area;
            if a.x > 0 {
                r.rect(a.x, a.y, 1, a.h, EDGE)
            }
            if a.y > (if side > 0 || !show_tabs { 0 } else { bar }) {
                r.rect(a.x, a.y, a.w, 1, EDGE)
            }
            if let Some(task) = p.progress {
                progress::draw(r, task, a.x, a.y, a.w, 4);
            } else if !tab.zoom && tab.panes.len() > 1 && i == tab.current {
                r.rect(a.x + pad, a.y + 2, a.w - 2 * pad, 2, accent)
            }
        }
        if self.screen.vi {
            let right = inspector.x - pad;
            r.rect(right - 12 * cw, r.height() - ch, 12 * cw, ch, accent);
            r.text(
                right - 11 * cw,
                r.height() - ch,
                "VI  SELECT",
                BAR,
                right,
                true,
            );
        }
        let (x, y) = self.screen.ime;
        // An unchanged cursor rectangle can still generate a Wayland
        // text-input commit and another preedit event on every frame.
        let area = (x, y, cw, ch);
        if self.focused && self.ime_area != Some(area) {
            self.ime_area = Some(area);
            self.window.set_ime_cursor_area(
                PhysicalPosition::new(x, y),
                PhysicalSize::new(cw as u32, ch as u32),
            );
        }
        if !self.preedit.is_empty() {
            r.rect(x, y, r.width() - x, ch, PANEL);
            r.text(x, y, &self.preedit, accent, r.width(), false)
        }
        if inspector.w > 0 {
            self.inspector
                .draw(r, inspector, tab.active(), &self.theme, hover)
        }
        if show_tabs {
            let edge = if side > 0 { side } else { r.width() };
            if side > 0 {
                r.rect(0, 0, edge, r.height(), BAR);
                r.rect(edge - 1, 0, 1, r.height(), EDGE);
            } else {
                r.rect(0, 0, edge, bar, BAR)
            }
            r.rect(0, bar - 1, edge, 1, EDGE);
            for (k, t) in self.tabs.iter().enumerate().skip(start).take(count) {
                let j = (k - start) as i32;
                let (x, y) = if side > 0 {
                    (0, (j + 1) * bar)
                } else {
                    (j * width, 0)
                };
                let active = k == self.tab;
                if active {
                    r.rect(x, y, width, bar, PANEL);
                    if side > 0 {
                        r.rect(x, y, 3, bar, accent)
                    } else {
                        r.rect(x, y + bar - 2, width, 2, accent)
                    }
                }
                if let Some(task) = t
                    .active()
                    .progress
                    .or_else(|| t.panes.iter().find_map(|p| p.progress))
                {
                    progress::draw(r, task, x, y + bar - 4, width, 4);
                }
                let mark = if t.panes.iter().any(|p| p.bell) {
                    "•".to_string()
                } else {
                    format!("{}", k + 1)
                };
                r.text(
                    x + cw,
                    y + pad,
                    &mark,
                    if active { accent } else { MUTED },
                    x + 3 * cw,
                    true,
                );
                let icon = (self.s.tab_icons || t.active().read_only) && width >= 12 * cw;
                if icon {
                    icons::draw(
                        r,
                        &t.active().program,
                        t.active().read_only,
                        x + 3 * cw,
                        y + pad,
                    )
                }
                r.text(
                    x + if icon { 6 * cw } else { 3 * cw },
                    y + pad,
                    t.name(),
                    if active { TEXT } else { MUTED },
                    x + width - 3 * cw,
                    active,
                );
                r.text(x + width - 2 * cw, y + pad, "×", MUTED, x + width, false);
                if side == 0 {
                    r.rect(x + width - 1, pad, 1, ch, EDGE)
                }
            }
            if side > 0 {
                r.text(cw, pad, "+ New tab", accent, edge - 2 * bar, true)
            } else {
                r.text(
                    count as i32 * width + (bar - cw) / 2,
                    pad,
                    "+",
                    TEXT,
                    edge,
                    true,
                )
            }
            r.text(
                edge - bar - (bar + cw) / 2,
                pad,
                "⚙",
                MUTED,
                edge - bar,
                false,
            );
            r.text(edge - (bar + cw) / 2, pad, "≡", MUTED, edge, true);
        }
        if self.overlay != Overlay::None {
            let items = matches(&self.menu, &self.query);
            let h = if self.overlay == Overlay::Commands {
                bar * (1 + lines.min(items.len()).max(1) as i32)
            } else {
                bar
            };
            r.rect(left - 1, top - 1, pw + 2, h + 2, EDGE);
            r.rect(left, top, pw, h, BAR);
            r.rect(left, top, pw, bar, PANEL);
            let label = access::label(self.overlay, self.menu_name);
            r.text(left + cw, top + pad, label, accent, left + pw - cw, true);
            if !matches!(
                self.overlay,
                Overlay::Confirm
                    | Overlay::ConfirmAll
                    | Overlay::ConfirmTabs(..)
                    | Overlay::ConfirmLocked(..)
                    | Overlay::ConfirmPaste
            ) {
                let status = if self.overlay == Overlay::Find && pw > 40 * cw {
                    self.find_status
                } else {
                    ""
                };
                let right = left + pw - (status.chars().count() as i32 + 1) * cw;
                field::draw(
                    r,
                    &self.query,
                    &self.preedit,
                    left + 10 * cw,
                    top + pad,
                    right,
                );
                r.text(right, top + pad, status, MUTED, left + pw, false);
            }
            if self.overlay == Overlay::Commands {
                if items.is_empty() {
                    r.text(
                        left + cw,
                        top + bar + pad,
                        "No matching command",
                        MUTED,
                        left + pw,
                        false,
                    )
                }
                let skip = self.choice.saturating_sub(lines - 1);
                for (i, &j) in items.iter().enumerate().skip(skip).take(lines) {
                    let (_, name, shortcut) = &self.menu[j];
                    let y = top + bar * (1 + (i - skip) as i32);
                    let active = i == self.choice;
                    if active {
                        r.rect(left, y, pw, bar, EDGE);
                        r.rect(left, y, 3, bar, accent)
                    }
                    let right = left + pw - (shortcut.chars().count() as i32 + 1) * cw;
                    r.text(left + cw, y + pad, name, TEXT, right - cw, active);
                    r.text(
                        right,
                        y + pad,
                        shortcut,
                        if active { accent } else { MUTED },
                        left + pw,
                        false,
                    );
                }
            }
        }
        let banner = self.shortcuts.banner();
        if let Some(s) = self.message.as_ref().map(|(s, _)| s).or(banner.as_ref()) {
            let w = ((s.chars().count() as i32 + 2) * cw).min(r.width());
            r.rect(r.width() - w, r.height() - bar, w, bar, PANEL);
            r.text(
                r.width() - w + cw,
                r.height() - bar + pad,
                s,
                accent,
                r.width(),
                false,
            );
        }
        r.present(&self.window, self.theme.bg)?;
        if self.focused && self.screen.moving() {
            self.window.request_redraw()
        }
        Ok(())
    }
}

fn remove_pane(
    tabs: &mut Vec<Tab>,
    current: &mut usize,
    tab: usize,
    pane: Option<usize>,
    left: bool,
) {
    let t = &mut tabs[tab];
    if let Some(i) = pane
        && t.panes.len() > 1
    {
        t.tree.remove(t.panes.remove(i).id);
        if t.current > i || t.current == t.panes.len() {
            t.current -= 1
        }
        if t.panes.len() == 1 {
            t.zoom = false
        }
    } else {
        tabs.remove(tab);
        if *current > tab || (*current > 0 && *current == tab && (left || *current == tabs.len())) {
            *current -= 1
        }
    }
}
fn exit_label(e: &Event) -> String {
    match e {
        Event::ChildExit(s) => s
            .code()
            .map_or_else(|| s.to_string(), |n| format!("Exit {n}")),
        _ => "Command finished".into(),
    }
}
