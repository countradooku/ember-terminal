#![forbid(unsafe_code)]
use alacritty_terminal::{
    Term,
    event::{Event, EventListener, OnResize, WindowSize},
    grid::Scroll,
    sync::FairMutex,
    term::{Config, Osc52, TermMode, test::TermSize},
    tty::{self, Shell},
    vte::ansi::{CursorShape, CursorStyle, Processor},
};
use anyhow::Result;
use ember_config::Settings;
use ember_layout::{Metrics, Rect};
use rustix::event::{PollFd, PollFlags, poll};
use std::{
    collections::VecDeque,
    io::{ErrorKind, Read, Write},
    os::unix::net::UnixStream,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    time::Instant,
};
mod hints;
mod process;
pub use hints::Progress;
pub use process::foreground;
pub type Sink = Arc<dyn Fn(Notice) + Send + Sync>;

pub struct Notice(pub u64, pub Event);
#[derive(Clone)]
pub struct Listener {
    id: u64,
    events: Sink,
    pub pending: Arc<AtomicBool>,
    queued: Arc<AtomicUsize>,
    progress: Arc<Mutex<hints::ProgressInbox>>,
    output: Arc<AtomicU64>,
    inbox: Arc<Mutex<Inbox>>,
    reply: Arc<AtomicBool>,
    theme: Arc<Mutex<ember_theme::Theme>>,
}
impl EventListener for Listener {
    fn send_event(&self, e: Event) {
        match &e {
            // Device replies are produced by the parser thread. They share the input
            // FIFO with keystrokes but never wait behind a compositor frame.
            Event::ColorRequest(index, format) => {
                let color = self
                    .theme
                    .lock()
                    .unwrap()
                    .index(&Default::default(), *index);
                self.send_event(Event::PtyWrite(format(ember_theme::rgb(color))));
                return;
            }
            Event::PtyWrite(text) => {
                if self.inbox.lock().unwrap().append(text.as_bytes()) {
                    self.reply.store(true, Ordering::Relaxed);
                }
                return;
            }
            Event::Progress(state, value)
                if !self
                    .progress
                    .lock()
                    .unwrap()
                    .report(*state, *value, Instant::now()) =>
            {
                return;
            }
            Event::Wakeup if self.pending.swap(true, Ordering::Relaxed) => return,
            Event::MouseCursorDirty | Event::CursorBlinkingChange => return,
            _ => {}
        }
        // Bound unsolicited control traffic independently of redraw coalescing.
        if !matches!(
            e,
            Event::Wakeup | Event::Exit | Event::ChildExit(_) | Event::Progress(..)
        ) && self
            .queued
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                (n < 256).then_some(n + 1)
            })
            .is_err()
        {
            return;
        }
        (self.events)(Notice(self.id, e));
    }
}
impl Listener {
    pub fn received(&self, e: &Event) {
        if !matches!(
            e,
            Event::Wakeup | Event::Exit | Event::ChildExit(_) | Event::Progress(..)
        ) {
            self.queued.fetch_sub(1, Ordering::Relaxed);
        }
    }
}
type Shared = Arc<FairMutex<Term<Listener>>>;
pub const MAX_INPUT: usize = 4 * 1024 * 1024;
#[derive(Default)]
struct Inbox {
    bytes: VecDeque<u8>,
    size: Option<WindowSize>,
    stop: bool,
}
impl Inbox {
    fn append(&mut self, bytes: &[u8]) -> bool {
        if bytes.len() > MAX_INPUT - self.bytes.len() {
            return false;
        }
        self.bytes.extend(bytes);
        true
    }
}

mod hooks;

pub struct Pane {
    _hooks: Option<hooks::Hooks>,
    pub id: u64,
    pub title: String,
    pub label: String,
    pub hold: bool,
    pub ended: Option<String>,
    pub program: String,
    pub notify_once: bool,
    pub bell: bool,
    pub progress: Option<Progress>,
    reported_dir: Option<PathBuf>,
    trust_osc7: bool,
    pub read_only: bool,
    pub pid: u32,
    last_dir: std::cell::RefCell<Option<PathBuf>>,
    pub area: Rect,
    pub size: WindowSize,
    pub term: Shared,
    pub listener: Listener,
    inbox: Arc<Mutex<Inbox>>,
    wake: UnixStream,
}
pub fn geometry(r: Metrics, area: Rect) -> WindowSize {
    WindowSize {
        num_cols: ((area.w - 2 * r.pad) / r.cw).clamp(2, 2048) as u16,
        num_lines: ((area.h - 2 * r.pad) / r.ch).clamp(1, 1024) as u16,
        cell_width: r.cw as u16,
        cell_height: r.ch as u16,
    }
}
pub fn config(settings: &Settings, cols: usize) -> Config {
    Config {
        kitty_keyboard: true,
        scrolling_history: settings.scrollback.min(2_000_000 / cols.max(1)),
        default_cursor_style: CursorStyle {
            shape: match settings.cursor.as_str() {
                "bar" => CursorShape::Beam,
                "underline" => CursorShape::Underline,
                _ => CursorShape::Block,
            },
            blinking: settings.blink,
        },
        osc52: if settings.osc52_copy {
            Osc52::OnlyCopy
        } else {
            Osc52::Disabled
        },
        ..Default::default()
    }
}
impl Pane {
    pub fn spawn(
        id: u64,
        proxy: Sink,
        size: WindowSize,
        settings: &Settings,
        theme: &ember_theme::Theme,
        cwd: Option<PathBuf>,
        args: &[String],
    ) -> Result<Self> {
        let inbox = Arc::new(Mutex::new(Inbox::default()));
        let listener = Listener {
            inbox: inbox.clone(),
            reply: Default::default(),
            theme: Arc::new(Mutex::new(theme.clone())),
            id,
            events: proxy,
            pending: Default::default(),
            queued: Default::default(),
            progress: Default::default(),
            output: Default::default(),
        };
        let mut options = tty::Options {
            working_directory: cwd,
            ..Default::default()
        };
        let cmd = if args.is_empty() {
            &settings.shell[..]
        } else {
            args
        };
        if let Some((exe, argv)) = cmd.split_first() {
            let mut argv = argv.to_vec();
            if args.is_empty() && argv.is_empty() && process::login_shell(exe) {
                argv.push("-l".into())
            }
            options.shell = Some(Shell::new(exe.clone(), argv))
        }
        for (k, v) in [
            ("TERM", "xterm-256color"),
            ("COLORTERM", "truecolor"),
            ("TERM_PROGRAM", "Ember"),
            ("TERM_PROGRAM_VERSION", env!("CARGO_PKG_VERSION")),
        ] {
            options.env.insert(k.into(), v.into());
        }
        process::prepare(&mut options);
        let hooks = if args.is_empty() && settings.shell_integration {
            hooks::Hooks::setup(&mut options, cmd).unwrap_or_else(|e| {
                eprintln!("Ember · shell hooks unavailable: {e}");
                None
            })
        } else {
            None
        };
        let (wake, recv) = UnixStream::pair()?;
        wake.set_nonblocking(true)?;
        recv.set_nonblocking(true)?;
        let pty = tty::new(&options, size, id)?;
        let pid = pty.child().id();
        let term = Arc::new(FairMutex::new(Term::new(
            config(settings, size.num_cols as usize),
            &TermSize::new(size.num_cols as _, size.num_lines as _),
            listener.clone(),
        )));

        term.lock()
            .set_grapheme_default(settings.grapheme_width_method == "unicode");
        term.lock().dark = theme.dark();
        term.lock().prompt_cursor = settings.shell_prompt_cursor;
        term.lock().prompt_title = settings.shell_prompt_title;
        term.lock().graphics.background = theme.bg;
        term.lock().graphics.configure_images(
            size.cell_width,
            size.cell_height,
            settings.inline_images,
            settings.image_storage_mib,
            settings.kitty_local_transfers,
            &settings.kitty_image_directory,
        );
        let pane = Self {
            _hooks: hooks,
            id,
            title: String::new(),
            label: String::new(),
            hold: false,
            ended: None,
            program: String::new(),
            pid,
            last_dir: std::cell::RefCell::new(options.working_directory),
            notify_once: false,
            bell: false,
            progress: None,
            reported_dir: None,
            trust_osc7: settings.trust_osc7,
            read_only: false,
            area: Default::default(),
            size,
            term: term.clone(),
            listener: listener.clone(),
            inbox: inbox.clone(),
            wake,
        };
        std::thread::Builder::new()
            .name(format!("pty-{id}"))
            .spawn(move || {
                run(pty, recv, inbox, term, listener);
            })?;
        Ok(pane)
    }
    pub fn receive(&mut self, e: &Event, trust_osc7: bool) {
        self.listener.received(e);
        match e {
            Event::Progress(..) => {
                let mut inbox = self.listener.progress.lock().unwrap();
                self.progress = inbox.latest;
                inbox.pending = false
            }
            Event::ShellPrompt => {
                if let Some(path) = process::cwd(self.pid) {
                    self.title = path
                        .file_name()
                        .unwrap_or_else(|| path.as_os_str())
                        .to_string_lossy()
                        .chars()
                        .filter(|c| !c.is_control())
                        .take(128)
                        .collect();
                }
            }
            Event::Directory(uri) => {
                self.reported_dir = if trust_osc7 {
                    hints::directory(uri)
                } else {
                    None
                }
            }
            Event::Exit | Event::ChildExit(_) => self.progress = None,
            _ => {}
        }
    }
    pub fn output_bytes(&self) -> u64 {
        self.listener.output.load(Ordering::Relaxed)
    }
    pub fn snapshot_dir(&self) -> Option<PathBuf> {
        if let Some(path) = self.cwd() {
            self.last_dir.replace(Some(path.clone()));
            Some(path)
        } else {
            self.last_dir.borrow().clone()
        }
    }
    pub fn cwd(&self) -> Option<PathBuf> {
        if self.trust_osc7
            && let Some(path) = &self.reported_dir
            && path.is_dir()
        {
            return Some(path.clone());
        }
        if self.ended.is_some() {
            return self.last_dir.borrow().clone();
        }
        // The macOS login process hides its directory until the shell starts.
        process::cwd(self.pid)
            .or_else(|| self.last_dir.borrow().clone())
            .filter(|p| p.is_dir())
    }
    fn notify(&self) {
        let _ = (&self.wake).write(&[1]);
    }
    pub fn apply_settings(&mut self, s: &Settings, theme: &ember_theme::Theme) {
        self.trust_osc7 = s.trust_osc7;
        if !self.trust_osc7 {
            self.reported_dir = None
        }
        let mut t = self.term.lock();
        t.graphics.configure_images(
            self.size.cell_width,
            self.size.cell_height,
            s.inline_images,
            s.image_storage_mib,
            s.kitty_local_transfers,
            &s.kitty_image_directory,
        );
        t.prompt_cursor = s.shell_prompt_cursor;
        t.prompt_title = s.shell_prompt_title;
        t.set_options(config(s, self.size.num_cols as usize));
        drop(t);
        self.apply_theme(theme);
    }
    pub fn apply_theme(&self, theme: &ember_theme::Theme) {
        let dark = theme.dark();
        let mut t = self.term.lock();
        *self.listener.theme.lock().unwrap() = theme.clone();
        if t.dark != dark && t.report_dark {
            let reply = if dark {
                b"\x1b[?997;1n"
            } else {
                b"\x1b[?997;2n"
            };
            if self.inbox.lock().unwrap().append(reply) {
                self.notify()
            }
        }
        t.dark = dark;
        t.graphics.background = theme.bg;
    }
    pub fn resize(&mut self, r: Metrics, area: Rect, settings: &Settings) {
        self.area = area;
        let s = geometry(r, area);
        if (s.num_cols, s.num_lines, s.cell_width, s.cell_height)
            == (
                self.size.num_cols,
                self.size.num_lines,
                self.size.cell_width,
                self.size.cell_height,
            )
        {
            return;
        }
        let mut t = self.term.lock();
        if config(settings, s.num_cols as usize).scrolling_history
            != config(settings, self.size.num_cols as usize).scrolling_history
        {
            t.set_options(config(settings, s.num_cols as usize));
        }
        t.graphics.configure_images(
            s.cell_width,
            s.cell_height,
            settings.inline_images,
            settings.image_storage_mib,
            settings.kitty_local_transfers,
            &settings.kitty_image_directory,
        );
        t.resize(TermSize::new(s.num_cols as _, s.num_lines as _));
        drop(t);
        self.size = s;
        self.inbox.lock().unwrap().size = Some(s);
        self.notify();
    }
    pub fn mode(&self) -> TermMode {
        *self.term.lock().mode()
    }
    pub fn send(&self, data: &[u8]) -> bool {
        if self.read_only || self.ended.is_some() {
            return false;
        }
        let sent = self.inbox.lock().unwrap().append(data);
        if sent {
            self.notify()
        }
        sent
    }
    pub fn input(&self, data: &[u8], clear: bool) -> bool {
        let mut t = self.term.lock();
        if t.grid().display_offset() != 0 {
            t.scroll_display(Scroll::Bottom)
        }
        if clear {
            t.selection = None;
        }
        drop(t);
        self.send(data)
    }
    pub fn focus(&self, on: bool) {
        let mut t = self.term.lock();
        t.is_focused = on;
        if t.mode().contains(TermMode::FOCUS_IN_OUT) {
            self.send(if on { b"\x1b[I" } else { b"\x1b[O" });
        }
    }
}
impl Drop for Pane {
    fn drop(&mut self) {
        self.inbox.lock().unwrap().stop = true;
        self.notify()
    }
}

// A single owner of the master fd keeps resize and input ordered. Poll sleeps indefinitely
// when idle. A full nonblocking master cannot stall the window thread or grow the queue.
fn run(
    mut pty: tty::Pty,
    mut recv: UnixStream,
    inbox: Arc<Mutex<Inbox>>,
    term: Shared,
    listener: Listener,
) {
    let child = process::exit_watch(pty.child().id());
    let mut parser: Processor = Processor::new();
    let mut buf = vec![0u8; 128 * 1024];
    let mut total = 0u64;
    let mut writing = false;
    loop {
        let flags = if writing {
            PollFlags::IN | PollFlags::OUT
        } else {
            PollFlags::IN
        };
        let mut fds = [
            PollFd::new(pty.file(), flags),
            PollFd::new(&recv, PollFlags::IN),
            PollFd::new(&recv, PollFlags::IN),
        ];
        if let Some(pid) = &child {
            fds[2] = PollFd::new(pid, PollFlags::IN)
        }
        let timeout = parser.sync_timeout().sync_timeout().map(|d| {
            d.saturating_duration_since(Instant::now())
                .try_into()
                .unwrap()
        });
        let n = if child.is_some() { 3 } else { 2 };
        match poll(&mut fds[..n], timeout.as_ref()) {
            Err(rustix::io::Errno::INTR) => continue,
            Err(_) => break,
            Ok(0) => {
                parser.stop_sync(&mut *term.lock());
                listener.send_event(Event::Wakeup);
                continue;
            }
            _ => {}
        }
        let state = fds[0].revents();
        let mail = fds[1].revents();
        let done = state.intersects(PollFlags::HUP | PollFlags::ERR)
            || (n == 3 && !fds[2].revents().is_empty());
        if !mail.is_empty() || state.contains(PollFlags::OUT) {
            if !mail.is_empty() {
                let _ = recv.read(&mut buf);
            }
            let mut q = inbox.lock().unwrap();
            if q.stop || mail.contains(PollFlags::HUP) {
                break;
            }
            if let Some(size) = q.size.take() {
                pty.on_resize(size)
            }
            if !q.bytes.is_empty() {
                match pty.file().write(q.bytes.as_slices().0) {
                    Ok(written) => {
                        q.bytes.drain(..written);
                    }
                    Err(e)
                        if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {}
                    Err(_) => break,
                }
            }
            writing = !q.bytes.is_empty();
        }
        if state.contains(PollFlags::IN) || done {
            let mut used = 0;
            while used < buf.len() {
                match pty.file().read(&mut buf[used..]) {
                    Ok(0) => break,
                    Ok(count) => used += count,
                    Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
            if used > 0 {
                total = total.saturating_add(used as u64);
                listener.output.store(total, Ordering::Relaxed);
                parser.advance(&mut *term.lock(), &buf[..used]);
                if listener.reply.swap(false, Ordering::Relaxed) {
                    writing = true
                }
                if parser.sync_bytes_count() < used {
                    listener.send_event(Event::Wakeup)
                }
            }
            if done && used < buf.len() {
                break;
            }
        }
    }
    parser.stop_sync(&mut *term.lock());
    if listener.reply.load(Ordering::Relaxed) {
        let q = inbox.lock().unwrap();
        let _ = pty.file().write(q.bytes.as_slices().0);
    }
    // The kernel can hang up the PTY a little before the exit status is
    // waitable. Allow the exit watch to catch up, never wait on a live process
    // that just closed its stdio or delay a user-requested shutdown.
    if !inbox.lock().unwrap().stop
        && let Some(pid) = &child
    {
        let timeout = std::time::Duration::from_millis(50).try_into().unwrap();
        let _ = poll(&mut [PollFd::new(pid, PollFlags::IN)], Some(&timeout));
    }
    if let Ok(Some(status)) = pty.try_wait() {
        listener.send_event(Event::ChildExit(status));
    } else {
        listener.send_event(Event::Exit);
    }
    // Release terminal storage before Pty::drop waits for the child.
    drop((parser, term, listener, inbox, buf, recv));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn input_backpressure_is_atomic() {
        let mut q = Inbox::default();
        assert!(q.append(&vec![1; MAX_INPUT - 1]));
        assert!(!q.append(b"xx"));
        assert_eq!(q.bytes.len(), MAX_INPUT - 1);
    }
    #[test]
    fn history_capped_by_cell_count() {
        let s = Settings {
            scrollback: usize::MAX,
            ..Default::default()
        };
        assert_eq!(config(&s, 1000).scrolling_history, 2000);
    }
}
