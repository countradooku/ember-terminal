//! The quick terminal drops its compositor surface and renderer on hide.
//! Keep the actual tabs (including PTYs, scrollback and image data) alive.
use super::*;
use hioke_desktop::quick::Visibility;
use platform::LayerEdge;
use winit::{
    dpi::PhysicalPosition,
    window::{WindowAttributes, WindowLevel},
};

pub(super) struct Parked {
    pub(super) tabs: Vec<Tab>,
    current: usize,
    title: String,
    font_size: f32,
    inspector: bool,
    mouse_reports: bool,
}
pub(super) struct Panel {
    pub enabled: bool,
    pub id: Option<WindowId>,
    pub parked: Option<Parked>,
    pub wayland: bool,
}
impl Panel {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            id: None,
            parked: None,
            wayland: false,
        }
    }
}
fn edge(name: &str) -> LayerEdge {
    match name {
        "bottom" => LayerEdge::Bottom,
        "left" => LayerEdge::Left,
        "right" => LayerEdge::Right,
        "center" => LayerEdge::Center,
        _ => LayerEdge::Top,
    }
}
fn geometry(
    edge: LayerEdge,
    size: PhysicalSize<u32>,
    origin: PhysicalPosition<i32>,
    percent: u8,
) -> (PhysicalSize<u32>, PhysicalPosition<i32>) {
    let (w, h) = (size.width, size.height);
    let scaled = |n: u32| (n.saturating_mul(u32::from(percent)) / 100).max(1);
    let (width, height, x, y) = match edge {
        LayerEdge::Top => (w, scaled(h), 0, 0),
        LayerEdge::Bottom => (w, scaled(h), 0, h - scaled(h)),
        LayerEdge::Left => (scaled(w), h, 0, 0),
        LayerEdge::Right => (scaled(w), h, w - scaled(w), 0),
        LayerEdge::Center => (
            scaled(w),
            scaled(h),
            (w - scaled(w)) / 2,
            (h - scaled(h)) / 2,
        ),
    };
    (
        PhysicalSize::new(width, height),
        PhysicalPosition::new(origin.x + x as i32, origin.y + y as i32),
    )
}

impl App {
    pub(super) fn panel_attributes(
        &mut self,
        el: &ActiveEventLoop,
        attrs: WindowAttributes,
    ) -> Result<WindowAttributes> {
        let edge = edge(&self.settings.quick_terminal_position);
        let percent = self.settings.quick_terminal_size;
        self.quick.wayland = platform::wayland(el);
        if self.quick.wayland {
            Ok(platform::layer(attrs, edge, percent))
        } else {
            let monitor = el
                .primary_monitor()
                .or_else(|| el.available_monitors().next())
                .ok_or_else(|| anyhow::anyhow!("No monitor"))?;
            // Stay clear of the macOS menu bar and Dock.
            let [top, right, bottom, left] = platform::reserved(monitor.scale_factor());
            let (mut size, mut origin) = (monitor.size(), monitor.position());
            size.width = size.width.saturating_sub(left + right).max(1);
            size.height = size.height.saturating_sub(top + bottom).max(1);
            origin.x += left as i32;
            origin.y += top as i32;
            let (size, pos) = geometry(edge, size, origin, percent);
            Ok(attrs
                .with_decorations(false)
                .with_window_level(WindowLevel::AlwaysOnTop)
                .with_position(pos)
                .with_inner_size(size))
        }
    }

    pub(super) fn reveal(&mut self, el: &ActiveEventLoop, initial: Option<Args>) -> Result<()> {
        let mut ui = self.create_role(el, None, None, true, None)?;
        if let Some(parked) = self.quick.parked.take() {
            ui.tabs = parked.tabs;
            ui.tab = parked.current;
            ui.window_label = parked.title;
            ui.inspector.open = parked.inspector;
            ui.mouse_reports = parked.mouse_reports;
            ui.r.set_font(parked.font_size, ui.r.scale);
            for p in ui.tabs.iter_mut().flat_map(|tab| &mut tab.panes) {
                p.apply_settings(&ui.s, &ui.theme);
            }
            ui.changed();
        } else if let Some(args) = initial {
            ui.window_label = args.title;
            ui.spawn(None, args.cwd, &args.command)?;
            ui.tabs[0].panes[0].hold = args.hold;
        } else {
            ui.spawn(None, None, &[])?;
        }
        self.quick.id = Some(ui.window.id());
        let window = ui.window.clone();
        self.show(ui);
        platform::panel_shown(&window);
        Ok(())
    }

    pub(super) fn park(&mut self, index: usize) {
        let mut ui = self.windows.remove(index);
        if ui.focused && ui.editor.is_none() {
            ui.active().focus(false)
        }
        if self.active == self.quick.id {
            self.active = self.windows.last().map(|w| w.window.id());
        }
        self.quick.id = None;
        self.quick.parked = Some(Parked {
            tabs: std::mem::take(&mut ui.tabs),
            current: ui.tab,
            title: ui.window_label,
            font_size: ui.editor.as_ref().map_or(ui.r.size, |e| e.original_zoom),
            inspector: ui.inspector.open,
            mouse_reports: ui.mouse_reports,
        });
        platform::panel_hidden();
    }

    pub(super) fn visibility(&mut self, el: &ActiveEventLoop, request: Visibility) -> Result<()> {
        if let Some(index) = self
            .windows
            .iter()
            .position(|ui| Some(ui.window.id()) == self.quick.id)
        {
            if request != Visibility::Show {
                let ui = &self.windows[index];
                ensure!(
                    ui.editor.is_none()
                        && !matches!(
                            ui.overlay,
                            Overlay::Confirm
                                | Overlay::ConfirmTabs(..)
                                | Overlay::ConfirmAll
                                | Overlay::ConfirmLocked(..)
                                | Overlay::ConfirmPaste
                        ),
                    "Finish the open dialog before hiding"
                );
                self.park(index)
            }
        } else if request != Visibility::Hide {
            self.reveal(el, None)?
        }
        Ok(())
    }

    pub(super) fn toggle_quick(&mut self, el: &ActiveEventLoop, index: usize) -> Result<()> {
        if self.quick.enabled {
            return self.visibility(el, Visibility::Toggle);
        }
        let mut command = std::process::Command::new(std::env::current_exe()?);
        command
            .arg("--quick-terminal")
            .args(["--class", &self.class]);
        if let Some(path) = self.config_path.as_ref().filter(|p| p.exists()) {
            command.arg("--config").arg(path);
        } else {
            command.arg("--no-config");
        }
        let proxy = self.proxy.clone();
        let id = self.windows[index].window.id();
        std::thread::Builder::new()
            .name("hioke-quick-launch".into())
            .spawn(move || {
                if !command.status().is_ok_and(|s| s.success()) {
                    let _ = proxy.send_event(AppEvent::LaunchFailed(id));
                }
            })?;
        Ok(())
    }

    // Do not request frames for hidden panes. Their pending Wakeup flag is
    // cleared by the next real paint. No clipboard access while hidden.
    pub(super) fn parked_notice(
        &mut self,
        el: &ActiveEventLoop,
        Notice(id, event): &Notice,
    ) -> bool {
        let Some(state) = self.quick.parked.as_mut() else {
            return false;
        };
        let Some((i, j)) = state
            .tabs
            .iter()
            .enumerate()
            .find_map(|(i, tab)| tab.panes.iter().position(|p| p.id == *id).map(|j| (i, j)))
        else {
            return false;
        };
        let p = &mut state.tabs[i].panes[j];
        p.receive(event, self.settings.trust_osc7);
        match event {
            Event::Exit | Event::ChildExit(_) if p.hold => {
                p.ended = Some(exit_label(event));
                p.program.clear();
            }
            Event::Exit | Event::ChildExit(_) => {
                remove_pane(
                    &mut state.tabs,
                    &mut state.current,
                    i,
                    Some(j),
                    self.settings.close_tab_focus == "left",
                );
                if state.tabs.is_empty() {
                    self.quick.parked = None;
                    if self.windows.is_empty() {
                        el.exit()
                    }
                }
            }
            Event::Title(s) => p.title = s.chars().filter(|c| !c.is_control()).take(128).collect(),
            Event::ResetTitle => p.title.clear(),
            Event::TextAreaSizeRequest(f) => {
                p.send(f(p.size).as_bytes());
            }
            Event::Bell => p.bell = true,
            Event::CommandFinished(duration, status) => {
                completion::finish(&self.settings, p, false, *duration, *status);
            }
            Event::Notification(title, body) if self.settings.desktop_notifications => {
                hioke_desktop::notify::send(p.id, title, body);
                p.bell = true;
            }
            _ => {}
        }
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edges_account_for_monitor_origin() {
        let place = |e| {
            geometry(
                e,
                PhysicalSize::new(1920, 1080),
                PhysicalPosition::new(-1920, 100),
                40,
            )
        };
        assert_eq!(
            place(LayerEdge::Right),
            (
                PhysicalSize::new(768, 1080),
                PhysicalPosition::new(-768, 100)
            )
        );
        assert_eq!(
            place(LayerEdge::Bottom).1,
            PhysicalPosition::new(-1920, 748)
        );
        assert_eq!(
            place(LayerEdge::Center).1,
            PhysicalPosition::new(-1344, 424)
        );
    }
}
