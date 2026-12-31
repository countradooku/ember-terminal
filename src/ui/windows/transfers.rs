use super::*;
use anyhow::Context;

impl Ui {
    fn pane_count(&self) -> usize {
        self.tabs.iter().map(|t| t.panes.len()).sum()
    }
    pub(super) fn raise(&self) {
        self.window.set_minimized(false);
        self.window.focus_window();
        if !self.window.has_focus() {
            self.window
                .request_user_attention(Some(UserAttentionType::Informational));
        }
    }
    /// Called only after the receiving surface and capacity checks succeed.
    /// No PTY is closed or reopened. Drain the old renderer's image bindings
    /// so the destination doesn't leave a second GPU copy alive after a move.
    fn extract(&mut self, one_pane: bool) -> Tab {
        self.active().focus(false);
        let source = &mut self.tabs[self.tab];
        let departing = if one_pane && source.panes.len() > 1 {
            let pane = source.panes.remove(source.current);
            source.tree.remove(pane.id);
            source.current = source.current.min(source.panes.len() - 1);
            source.zoom = false;
            Tab {
                tree: Split::Leaf(pane.id),
                panes: vec![pane],
                current: 0,
                label: String::new(),
                zoom: false,
            }
        } else {
            let tab = self.tabs.remove(self.tab);
            if self.s.close_tab_focus == "left" {
                self.tab = self.tab.saturating_sub(1);
            }
            self.tab = self.tab.min(self.tabs.len().saturating_sub(1));
            tab
        };
        self.r.release_pictures();
        if !self.tabs.is_empty() {
            self.changed()
        }
        departing
    }
    fn accept(&mut self, tab: Tab) {
        if !self.tabs.is_empty() {
            self.active().focus(false)
        }
        self.tab = self.s.insertion(self.tab, self.tabs.len());
        self.tabs.insert(self.tab, tab);
        self.changed();
    }
}

impl App {
    fn picker(&mut self, index: usize, kind: Destination) -> Result<()> {
        let menu: Vec<Entry> = self
            .windows
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != index)
            .map(|(i, ui)| {
                let desc = format!(
                    "{}   {}    ·    {} tabs",
                    i + 1,
                    ui.tabs[ui.tab].name(),
                    ui.tabs.len()
                );
                (ChosenWindow(kind, ui.window.id()), desc, "")
            })
            .collect();
        ensure!(!menu.is_empty(), "No other Ember window in this instance");
        let ui = &mut self.windows[index];
        ui.menu = menu;
        ui.menu_name = if kind == Destination::Focus {
            "Windows"
        } else {
            "Move to"
        };
        ui.overlay = Overlay::Commands;
        ui.window.request_redraw();
        Ok(())
    }
    fn transfer(&mut self, from: usize, to: usize, kind: Destination) -> Result<()> {
        ensure!(from != to, "Already in this window");
        if kind != Destination::Focus {
            let src = &self.windows[from];
            let dst = &self.windows[to];
            let count = if kind == Destination::Pane {
                1
            } else {
                src.tabs[src.tab].panes.len()
            };
            ensure!(
                dst.pane_count() + count <= 64,
                "Destination would exceed 64 sessions"
            );
            ensure!(
                dst.editor.is_none() && dst.overlay == Overlay::None,
                "Finish the dialog in the destination window"
            );
            let tab = self.windows[from].extract(kind == Destination::Pane);
            self.windows[to].accept(tab);
            self.dirty()
        }
        self.windows[to].raise();
        if self.windows[from].tabs.is_empty() {
            self.remove(from)
        }
        Ok(())
    }
    fn merge(&mut self, index: usize) -> Result<()> {
        ensure!(self.windows.len() > 1, "Only one window open");
        ensure!(
            self.windows.iter().map(Ui::pane_count).sum::<usize>() <= 64,
            "Merge would exceed 64 sessions"
        );
        ensure!(
            self.windows
                .iter()
                .all(|ui| ui.editor.is_none() && ui.overlay == Overlay::None),
            "Finish other windows’ dialogs before merging"
        );
        let mut dest = self.windows.remove(index);
        if self.quick.id != Some(dest.window.id()) {
            self.quick.id = None;
        }
        for mut src in self.windows.drain(..) {
            src.active().focus(false);
            dest.tabs.append(&mut src.tabs)
        }
        self.active = Some(dest.window.id());
        dest.changed();
        self.windows.push(dest);
        self.dirty();
        Ok(())
    }
    pub(super) fn command(&mut self, el: &ActiveEventLoop, index: usize, a: Action) -> Result<()> {
        match a {
            NewWindow | EditConfig => {
                let mut args = Vec::new();
                if a == EditConfig {
                    let editor = ["VISUAL", "EDITOR"]
                        .into_iter()
                        .filter_map(|name| std::env::var(name).ok())
                        .find(|cmd| !cmd.trim().is_empty())
                        .context("Set VISUAL or EDITOR to a terminal editor")?;
                    args = shlex::split(&editor)
                        .filter(|v| v.first().is_some_and(|program| !program.is_empty()))
                        .context("Invalid editor command")?;
                    args.push(
                        self.windows[index]
                            .config_file()?
                            .into_os_string()
                            .into_string()
                            .map_err(|_| anyhow::anyhow!("Config path requires UTF-8"))?,
                    );
                }
                let cwd = if self.settings.window_inherit_directory {
                    self.windows[index].active().cwd()
                } else {
                    None
                };
                let mut ui = self.create(el, None, None)?;
                if self.settings.window_inherit_font_size {
                    ui.r.set_font(self.windows[index].r.size, ui.r.scale)
                }
                ui.spawn(None, cwd, &args)?;
                self.show(ui);
            }
            Detach(one) => {
                let size = self.windows[index].window.inner_size();
                let zoom = self.windows[index].r.size;
                let mut ui = self.create(el, None, Some(size))?;
                ui.r.set_font(zoom, ui.r.scale);
                let tab = self.windows[index].extract(one);
                ui.accept(tab);
                self.show(ui);
                if self.windows[index].tabs.is_empty() {
                    self.remove(index)
                }
            }
            PopPane => {
                let ui = &mut self.windows[index];
                ensure!(
                    ui.tabs[ui.tab].panes.len() > 1,
                    "This pane already has its own tab"
                );
                let tab = ui.extract(true);
                ui.accept(tab);
            }
            WindowPicker(kind) => self.picker(index, kind)?,
            ChosenWindow(kind, id) => {
                let to = self
                    .windows
                    .iter()
                    .position(|ui| ui.window.id() == id)
                    .context("The other window has closed")?;
                self.transfer(index, to, kind)?;
            }
            NextWindow(forward) => {
                let n = self.windows.len();
                ensure!(n > 1, "Only one window open");
                let to = (index + if forward { 1 } else { n - 1 }) % n;
                self.windows[to].raise()
            }
            MergeWindows => self.merge(index)?,
            SaveGroup => {
                self.snapshot()
                    .save(&path(false)?.with_file_name("windows.toml"))?;
                self.windows[index].alert("All windows saved")
            }
            LoadGroup => {
                let group = Desktop::load(&path(false)?.with_file_name("windows.toml"))?;
                self.open_group(el, group, None)?
            }
            _ => unreachable!(),
        }
        self.dirty();
        Ok(())
    }
}
