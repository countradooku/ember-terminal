use super::*;
use std::collections::BTreeMap;
use winit::platform::wayland::WindowExtWayland;

pub(super) struct Registration {
    generation: u64,
    bindings: BTreeMap<String, String>,
    _worker: ember_desktop::Watch,
}

impl Ui {
    fn present(&self, token: Option<String>) {
        if token.is_some_and(|t| self.window.activate_with_token(t)) {
            self.window.set_minimized(false);
        } else {
            self.raise();
        }
        self.window.request_redraw();
    }
    fn can_switch(&self) -> bool {
        self.editor.is_none() && self.overlay == Overlay::None
    }
}
impl App {
    pub(super) fn sync_shortcuts(&mut self) {
        let map = &self.settings.global_shortcuts;
        // The separate panel process is controlled by its normal owner.
        if self.quick.enabled || map.is_empty() {
            self.global = None;
            return;
        }
        if self.global.as_ref().is_some_and(|reg| &reg.bindings == map) {
            return;
        }
        self.global = None;
        let generation = next_id();
        let proxy = self.proxy.clone();
        match ember_desktop::shortcuts::start(map.clone(), move |id, token| {
            let _ = proxy.send_event(AppEvent::Global(generation, id, token));
        }) {
            Ok(worker) => {
                self.global = Some(Registration {
                    generation,
                    bindings: map.clone(),
                    _worker: worker,
                })
            }
            Err(e) => eprintln!("Ember · shortcut worker unavailable: {e}"),
        }
    }

    pub(super) fn global_action(
        &mut self,
        el: &ActiveEventLoop,
        generation: u64,
        id: &str,
        token: Option<String>,
    ) {
        if !self
            .global
            .as_ref()
            .is_some_and(|reg| reg.generation == generation && reg.bindings.contains_key(id))
        {
            return;
        }
        let Some(index) = self
            .windows
            .iter()
            .position(|ui| Some(ui.window.id()) == self.active)
            .or_else(|| self.windows.len().checked_sub(1))
        else {
            return;
        };
        if id == "toggle_quick_terminal" {
            if let Err(e) = self.toggle_quick(el, index) {
                self.windows[index].alert(e.to_string())
            }
            return;
        }
        if id == "new_window" {
            match self.command(el, index, NewWindow) {
                Ok(()) => self.windows.last().unwrap().present(token),
                Err(e) => self.windows[index].alert(e.to_string()),
            }
            return;
        }
        let ui = &mut self.windows[index];
        ui.present(token);
        if !ui.can_switch() {
            return;
        }
        let action = match id {
            "new_tab" => New,
            "next_tab" => Next,
            "previous_tab" => Prev,
            "command_palette" => Palette,
            "settings" => Preferences,
            _ => return,
        };
        ui.action(action);
        self.finish(el, index);
    }

    pub(super) fn notification(&mut self, el: &ActiveEventLoop, id: u64, token: Option<String>) {
        if self
            .quick
            .parked
            .as_ref()
            .is_some_and(|state| state.tabs.iter().flat_map(|t| &t.panes).any(|p| p.id == id))
            && let Err(e) = self.reveal(el, None)
        {
            eprintln!("Ember · cannot show quick terminal: {e}");
            return;
        }
        for ui in &mut self.windows {
            if let Some((tab, pane)) = ui
                .tabs
                .iter()
                .enumerate()
                .find_map(|(i, t)| t.panes.iter().position(|p| p.id == id).map(|j| (i, j)))
            {
                ui.present(token);
                if ui.can_switch() {
                    ui.active().focus(false);
                    ui.tab = tab;
                    ui.tabs[tab].current = pane;
                    ui.changed();
                    ui.schedule_save();
                }
                return;
            }
        }
    }
}
