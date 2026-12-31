//! Window ownership lives on the event-loop thread. A queued Notice refers to a
//! pane, never to its original window, so migration needs no worker rendezvous.
use super::*;
use crate::gpu::Gpu;
use hioke_restore::{Desktop, MAX_WINDOWS, claim, path};
use std::sync::atomic::{AtomicU64, Ordering};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event_loop::{ActiveEventLoop, ControlFlow},
    window::{UserAttentionType, WindowId},
};
mod desktop;
mod quick;
mod transfers;

pub(super) fn next_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Destination {
    Tab,
    Pane,
    Focus,
}

pub(super) enum Request {
    Close,
    CloseAll,
    Preferences,
    Action(Action),
}
struct Autosave {
    _lock: std::fs::File,
    path: PathBuf,
    previous: Option<Desktop>,
    deadline: Instant,
}

pub(crate) struct App {
    args: Option<Args>,
    quick: quick::Panel,
    class: String,
    proxy: EventLoopProxy<AppEvent>,
    windows: Vec<Ui>,
    gpu: Option<Gpu>,
    portal: Option<(u64, hioke_desktop::Watch)>,
    global: Option<desktop::Registration>,
    scheme: Option<bool>,
    config_path: Option<PathBuf>,
    settings: Settings,
    active: Option<WindowId>,
    fresh: bool,
    auto: Option<Autosave>,
    error: Option<anyhow::Error>,
}
impl App {
    pub(crate) fn new(args: Args, proxy: EventLoopProxy<AppEvent>) -> Self {
        Self {
            proxy,
            windows: Vec::new(),
            gpu: None,
            portal: None,
            global: None,
            scheme: None,
            config_path: args.config_path.clone(),
            settings: args.settings.clone(),
            active: None,
            quick: quick::Panel::new(args.quick.is_some()),
            fresh: args.quick.is_some()
                || args.fresh
                || args.hold
                || !args.command.is_empty()
                || args.cwd.is_some(),
            class: args.class.clone(),
            args: Some(args),
            auto: None,
            error: None,
        }
    }
    #[cfg(target_os = "macos")]
    pub(super) fn front(&self) -> Option<usize> {
        self.windows
            .iter()
            .position(|ui| Some(ui.window.id()) == self.active)
            .or_else(|| self.windows.len().checked_sub(1))
    }
    #[cfg(target_os = "macos")]
    pub(super) fn window(&mut self, index: usize) -> &mut Ui {
        &mut self.windows[index]
    }
    #[cfg(target_os = "macos")]
    pub(super) fn sessions(&self) -> usize {
        let tabs = self.windows.iter().flat_map(|ui| &ui.tabs);
        tabs.map(|t| t.panes.len()).sum()
    }
    #[cfg(target_os = "macos")]
    pub(super) fn confirm_quit(&self) -> bool {
        self.settings.confirm_close
    }
    pub(crate) fn result(self) -> Result<()> {
        self.error.map_or(Ok(()), Err)
    }
    fn create(
        &mut self,
        el: &ActiveEventLoop,
        grid: Option<(u32, u32)>,
        size: Option<PhysicalSize<u32>>,
    ) -> Result<Ui> {
        self.create_role(el, grid, size, false, None)
    }
    fn create_role(
        &mut self,
        el: &ActiveEventLoop,
        grid: Option<(u32, u32)>,
        size: Option<PhysicalSize<u32>>,
        panel: bool,
        workspace: Option<&hioke_restore::Workspace>,
    ) -> Result<Ui> {
        ensure!(
            self.windows.len() + usize::from(!panel && self.quick.parked.is_some()) < MAX_WINDOWS,
            "At most {MAX_WINDOWS} windows per instance"
        );
        let mut attrs = Window::default_attributes()
            .with_title("Hioke")
            .with_transparent(true)
            .with_blur(self.settings.background_blur && self.settings.background_opacity < 100)
            .with_visible(false)
            .with_inner_size(LogicalSize::new(1080., 710.))
            .with_min_inner_size(LogicalSize::new(250., 140.));
        attrs = platform::attributes(attrs, &self.class, &self.settings);
        #[cfg(not(target_os = "macos"))]
        if !platform::wayland(el) {
            attrs = attrs.with_window_icon(platform::x11_icon());
        }
        if let Some(size) = size {
            attrs = attrs.with_inner_size(size)
        }
        let saved = workspace
            .and_then(|ws| ws.window)
            .filter(|_| grid.is_none());
        let mut normal = None;
        let mut position = None;
        if let Some(state) = saved {
            let monitors: Vec<_> = el.available_monitors().collect();
            let target = monitors.iter().find(|m| {
                let p = m.position();
                let s = m.size();
                state.visible_on(p.x, p.y, s.width, s.height)
            });
            if !platform::wayland(el)
                && target.is_some()
                && let Some([x, y]) = state.position
            {
                if !state.fullscreen && !state.maximized {
                    position = Some(PhysicalPosition::new(x, y));
                }
                attrs = attrs.with_position(PhysicalPosition::new(x, y));
            }
            let fallback = el.primary_monitor();
            let monitor = target.or(fallback.as_ref()).or(monitors.first());
            let bounds = monitor
                .map(|m| m.size().to_logical::<u32>(m.scale_factor()))
                .unwrap_or(LogicalSize::new(4096, 2160));
            let [w, h] = state.size;
            let size = [w.min(bounds.width).max(250), h.min(bounds.height).max(140)];
            normal = Some(size);
            attrs = attrs
                .with_inner_size(LogicalSize::new(size[0], size[1]))
                .with_maximized(platform::wayland(el) && state.maximized)
                .with_fullscreen(
                    (platform::wayland(el) && state.fullscreen)
                        .then_some(Fullscreen::Borderless(None)),
                );
        }
        if panel {
            attrs = self.panel_attributes(el, attrs)?;
        }
        let w = Arc::new(el.create_window(attrs).map_err(|e| {
            if panel {
                #[cfg(not(target_os = "macos"))]
                let e = format!("{e} (Wayland requires layer-shell v4)");
                anyhow::anyhow!("Quick terminal window failed: {e}")
            } else {
                e.into()
            }
        })?);
        platform::titlebar(&w);
        let r = pollster::block_on(Renderer::new(
            w.clone(),
            self.settings.font.clone(),
            self.settings.font_size,
            &mut self.gpu,
        ))?;
        let access = hioke_access::Adapter::with_event_loop_proxy(el, &w, self.proxy.clone());
        let mut ui = Ui::empty(
            access,
            w,
            r,
            self.settings.clone(),
            self.config_path.clone(),
            grid.map(|(w, h)| (w, h, workspace.map_or(1, |ws| ws.tabs.len()))),
            self.proxy.clone(),
        );
        if let Some(size) = normal {
            ui.normal_size = size;
            ui.restore_position = position;
            if !platform::wayland(el) {
                ui.normal_position = saved.and_then(|w| w.position);
                ui.mode_on_map = saved.map(|s| (s.maximized, s.fullscreen));
            }
            if let Some(px) = saved.and_then(|w| w.font_size) {
                ui.r.set_font(px, ui.r.scale);
            }
        }
        ui.set_scheme(self.scheme);
        Ok(ui)
    }
    fn show(&mut self, ui: Ui) {
        self.active = Some(ui.window.id());
        ui.window.set_visible(true);
        ui.window.request_redraw();
        self.windows.push(ui);
    }
    fn sync_portal(&mut self) {
        self.sync_shortcuts();
        if self.settings.light_theme.is_empty() && self.settings.dark_theme.is_empty() {
            self.portal = None;
            self.scheme = None;
            for ui in &mut self.windows {
                ui.set_scheme(None)
            }
        } else if self.portal.is_none() {
            let proxy = self.proxy.clone();
            let id = next_id();
            match hioke_desktop::Watch::start(move |dark| {
                let _ = proxy.send_event(AppEvent::Scheme(id, dark));
            }) {
                Ok(watch) => self.portal = Some((id, watch)),
                Err(e) => eprintln!("Hioke · desktop theme watch: {e}"),
            }
        }
    }
    fn start(&mut self, el: &ActiveEventLoop, args: Args) -> Result<()> {
        #[cfg(target_os = "macos")]
        {
            use winit::platform::macos::ActiveEventLoopExtMacOS;
            el.set_allows_automatic_window_tabbing(false);
            macos::install_menu(self.proxy.clone());
        }
        let proxy = self.proxy.clone();
        hioke_desktop::notify::on_click(move |pane, token| {
            let _ = proxy.send_event(AppEvent::Notification(pane, token));
        });
        self.sync_portal();
        if self.quick.enabled {
            return self.reveal(el, Some(args));
        }
        let error = self
            .enable_autosave(true)
            .and_then(|saved| {
                if let Some(saved) = saved {
                    self.open_group(el, saved, args.grid)?;
                }
                Ok(())
            })
            .err();
        if self.windows.is_empty() {
            let mut first = self.create(el, args.grid, None)?;
            first.window_label = args.title.clone();
            first.spawn(None, args.cwd, &args.command)?;
            first.tabs[0].panes[0].hold = args.hold;
            if let Some(e) = error {
                // Preserve unopenable snapshots until a deliberate settings change.
                self.auto = None;
                first.alert(format!("Session restore skipped: {e}"));
            }
            self.show(first)
        } else if !args.title.is_empty()
            && let Some(ui) = self
                .windows
                .iter_mut()
                .find(|ui| Some(ui.window.id()) == self.active)
        {
            ui.window_label = args.title;
            ui.title();
        }
        Ok(())
    }
    fn snapshot(&self) -> Desktop {
        let active_window = self
            .windows
            .iter()
            .position(|ui| Some(ui.window.id()) == self.active)
            .unwrap_or_default();
        Desktop {
            version: 2,
            active_window,
            windows: self.windows.iter().map(Ui::snapshot).collect(),
        }
    }
    fn open_group(
        &mut self,
        el: &ActiveEventLoop,
        desktop: Desktop,
        grid: Option<(u32, u32)>,
    ) -> Result<()> {
        desktop.validate()?;
        ensure!(
            self.windows.len() + desktop.windows.len() + usize::from(self.quick.parked.is_some())
                <= MAX_WINDOWS,
            "Restore exceeds {MAX_WINDOWS} windows"
        );
        let mut pending = Vec::new();
        for state in desktop.windows {
            // An explicit --grid takes precedence over saved geometry and zoom.
            let mut ui = self.create_role(el, grid, None, false, Some(&state))?;
            ui.restore(state)?;
            pending.push(ui);
        }
        let active = pending[desktop.active_window].window.id();
        // Keep stable window order when restoring. Reveal the active one last.
        for ui in &pending {
            if ui.window.id() != active {
                ui.window.set_visible(true);
                ui.window.request_redraw()
            }
        }
        pending[desktop.active_window].window.set_visible(true);
        pending[desktop.active_window].window.request_redraw();
        self.active = Some(active);
        self.windows.extend(pending);
        Ok(())
    }
    fn enable_autosave(&mut self, load: bool) -> Result<Option<Desktop>> {
        if self.fresh || !self.settings.restore_session {
            self.auto = None;
            return Ok(None);
        }
        if self.auto.is_some() {
            return Ok(None);
        }
        let path = path(true)?;
        let lock = claim(&path)?;
        let saved = if load && path.try_exists()? {
            Some(Desktop::load(&path)?)
        } else {
            None
        };
        self.auto = Some(Autosave {
            _lock: lock,
            path,
            previous: None,
            deadline: Instant::now() + Duration::from_secs(2),
        });
        Ok(saved)
    }
    fn dirty(&mut self) {
        if let Some(a) = &mut self.auto {
            a.deadline = a.deadline.min(Instant::now() + Duration::from_millis(650));
        }
    }
    fn checkpoint(&mut self) {
        if self.auto.is_none() || self.windows.is_empty() {
            return;
        }
        let current = self.snapshot();
        let a = self.auto.as_mut().unwrap();
        a.deadline = Instant::now() + Duration::from_secs(10);
        if a.previous.as_ref() == Some(&current) {
            return;
        }
        if let Err(e) = current.save(&a.path) {
            eprintln!("Hioke autosave: {e}");
            self.windows[current.active_window].alert(format!("Autosave failed: {e}"))
        } else {
            a.previous = Some(current)
        }
    }
    fn apply_preferences(&mut self, index: usize) -> Result<()> {
        self.settings = self.windows[index].s.clone();
        for (i, ui) in self.windows.iter_mut().enumerate() {
            // An open editor retains its original snapshot for the conflict check.
            if i != index && ui.editor.is_none() {
                ui.configure(self.settings.clone())
            }
        }
        self.sync_portal();
        self.enable_autosave(false)?;
        Ok(())
    }
    fn remove(&mut self, i: usize) {
        let old = self.windows.remove(i);
        if self.quick.id == Some(old.window.id()) {
            self.quick.id = None;
        }
        if Some(old.window.id()) == self.active {
            self.active = self.windows.last().map(|ui| ui.window.id());
        }
        self.dirty()
    }
    fn finish(&mut self, el: &ActiveEventLoop, index: usize) {
        if std::mem::take(&mut self.windows[index].dirty) {
            self.dirty()
        }
        let Some(request) = self.windows[index].request.take() else {
            return;
        };
        let result = match request {
            Request::CloseAll => {
                self.checkpoint();
                self.windows.clear();
                el.exit();
                return;
            }
            Request::Close => {
                if self.windows.len() == 1 {
                    self.checkpoint()
                }
                self.remove(index);
                if self.windows.is_empty() && self.quick.parked.is_none() {
                    el.exit()
                }
                return;
            }
            Request::Preferences => self.apply_preferences(index),
            Request::Action(QuickTerminal) => self.toggle_quick(el, index),
            Request::Action(action) => self.command(el, index, action),
        };
        if let Err(e) = result {
            self.windows[index].alert(e.to_string())
        }
    }
}
impl ApplicationHandler<AppEvent> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if let Some(args) = self.args.take()
            && let Err(e) = self.start(el, args)
        {
            self.error = Some(e);
            el.exit()
        }
    }
    fn user_event(&mut self, el: &ActiveEventLoop, event: AppEvent) {
        let event = match event {
            AppEvent::Access(event) => {
                if let Some(index) = self
                    .windows
                    .iter()
                    .position(|u| u.window.id() == event.window_id)
                {
                    let ui = &mut self.windows[index];
                    let editing = ui.editor.is_some();
                    ui.access_event(event.window_event);
                    if editing
                        && ui.editor.is_none()
                        && ui.request.is_none()
                        && ui.s != self.settings
                    {
                        ui.configure(self.settings.clone())
                    }
                    self.finish(el, index);
                }
                return;
            }
            AppEvent::Terminal(event) => event,
            #[cfg(target_os = "macos")]
            AppEvent::Menu(index) => {
                if let Some(window) = self.menu_choice(index) {
                    self.finish(el, window)
                }
                return;
            }
            AppEvent::Global(generation, id, token) => {
                self.global_action(el, generation, &id, token);
                return;
            }
            AppEvent::Notification(pane, token) => {
                self.notification(el, pane, token);
                return;
            }
            AppEvent::LaunchFailed(id) => {
                if let Some(ui) = self.windows.iter_mut().find(|ui| ui.window.id() == id) {
                    ui.alert(if cfg!(target_os = "macos") {
                        "Quick terminal failed to start"
                    } else {
                        "Quick terminal failed · check layer-shell v4 and XDG_RUNTIME_DIR"
                    })
                }
                return;
            }
            AppEvent::Quick(v) => {
                if let Err(e) = self.visibility(el, v) {
                    eprintln!("Hioke · quick terminal: {e}");
                    if let Some(ui) = self
                        .windows
                        .iter_mut()
                        .find(|ui| Some(ui.window.id()) == self.quick.id)
                    {
                        ui.alert(e.to_string())
                    }
                }
                return;
            }
            AppEvent::Scheme(id, scheme) => {
                if self.portal.as_ref().is_some_and(|p| p.0 == id) {
                    self.scheme = scheme;
                    for ui in &mut self.windows {
                        ui.set_scheme(scheme)
                    }
                }
                return;
            }
        };
        if self.parked_notice(el, &event) {
            return;
        }
        for (index, ui) in self.windows.iter_mut().enumerate() {
            if let Some((tab, pane)) = ui
                .tabs
                .iter()
                .enumerate()
                .find_map(|(i, t)| t.panes.iter().position(|p| p.id == event.0).map(|j| (i, j)))
            {
                ui.notice(tab, pane, event.1);
                self.finish(el, index);
                break;
            }
        }
    }
    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, event: W) {
        let Some(index) = self.windows.iter().position(|ui| ui.window.id() == id) else {
            return;
        };
        let ui = &self.windows[index];
        ui.access.borrow_mut().process_event(&ui.window, &event);
        let redraw = matches!(event, W::RedrawRequested);
        if matches!(event, W::Focused(true)) {
            self.active = Some(id);
            self.dirty();
        }
        let editing = self.windows[index].editor.is_some();
        let panel = self.quick.id == Some(id);
        if panel && matches!(event, W::CloseRequested) && self.quick.wayland {
            // The compositor retired this layer, e.g. after unplugging a monitor.
            self.park(index);
            return;
        }
        let hide = panel
            && self.settings.quick_terminal_autohide
            && matches!(event, W::Focused(false))
            && self.windows[index].focused
            && !editing
            && self.windows[index].overlay == Overlay::None;
        if let Err(e) = self.windows[index].event(event) {
            eprintln!("Hioke window: {e}");
            if self.windows.len() == 1 {
                self.error = Some(e);
                self.checkpoint();
                el.exit();
            } else {
                self.remove(index);
                self.windows[0].alert(format!("A window closed: {e}"))
            }
            return;
        }
        if redraw && self.windows[index].access_active {
            self.windows[index].sync_access();
        }
        if editing
            && self.windows[index].editor.is_none()
            && self.windows[index].request.is_none()
            && self.windows[index].s != self.settings
        {
            self.windows[index].configure(self.settings.clone())
        }
        if hide {
            self.park(index);
        } else {
            self.finish(el, index)
        }
    }
    // Quitting from the Dock, or logging out, ends the process right after
    // this. Save the layout and let every pane clean up.
    fn exiting(&mut self, _: &ActiveEventLoop) {
        self.checkpoint();
        self.windows.clear();
        self.quick.parked = None;
    }
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if self
            .auto
            .as_ref()
            .is_some_and(|a| Instant::now() >= a.deadline)
        {
            self.checkpoint()
        }
        let next = self
            .windows
            .iter_mut()
            .filter_map(Ui::wait)
            .chain(self.auto.as_ref().map(|a| a.deadline))
            .min();
        el.set_control_flow(next.map_or(ControlFlow::Wait, ControlFlow::WaitUntil))
    }
}
