use super::*;
use hioke_restore::{SavedTab, Workspace, encode, path};

impl Ui {
    pub(super) fn snapshot(&self) -> Workspace {
        let tabs = self
            .tabs
            .iter()
            .map(|tab| {
                let ids = tab.panes.iter().map(|p| p.id).collect::<Vec<_>>();
                SavedTab {
                    pane_labels: if tab.panes.iter().any(|p| !p.label.is_empty()) {
                        tab.panes.iter().map(|p| p.label.clone()).collect()
                    } else {
                        Vec::new()
                    },
                    label: tab.label.clone(),
                    current: tab.current,
                    zoom: tab.zoom,
                    layout: encode(&tab.tree, &ids),
                    dirs: tab
                        .panes
                        .iter()
                        .map(|p| {
                            p.snapshot_dir()
                                .and_then(|d| d.into_os_string().into_string().ok())
                                .unwrap_or_default()
                        })
                        .collect(),
                }
            })
            .collect();
        let font = self
            .editor
            .as_ref()
            .map_or(self.r.size, |e| e.original_zoom);
        let maximized = self.window.is_maximized();
        let fullscreen = self.window.fullscreen().is_some();
        let position = if maximized || fullscreen {
            self.normal_position
        } else {
            self.window.outer_position().ok().map(|pos| [pos.x, pos.y])
        };
        Workspace {
            window: Some(hioke_restore::WindowState {
                size: self.normal_size,
                font_size: (font != self.s.font_size).then_some(font),
                maximized,
                fullscreen,
                position,
            }),
            window_label: self.window_label.clone(),
            version: 1,
            active: self.tab,
            tabs,
        }
    }
    pub(super) fn restore(&mut self, workspace: Workspace) -> Result<()> {
        let existing = self.tabs.iter().map(|t| t.panes.len()).sum::<usize>();
        ensure!(
            existing + workspace.tabs.iter().map(|t| t.dirs.len()).sum::<usize>() <= 64,
            "Restoring would exceed 64 sessions"
        );
        let body = self.body_for(self.tabs.len() + workspace.tabs.len());
        let mut pending = Vec::new();
        let mut missing = 0;
        // Never replay PTY input, shell history, -e arguments or per-pane profiles.
        for saved in workspace.tabs {
            let ids: Vec<_> = saved.dirs.iter().map(|_| next_id()).collect();
            let tree = saved.tree(&ids)?;
            // Give background panes their split geometry at spawn. They may
            // produce output long before their tab is first selected.
            let mut areas = vec![body; ids.len()];
            tree.layout(body, &mut |id, area| {
                if let Some(index) = ids.iter().position(|v| *v == id) {
                    areas[index] = area
                }
            });
            if saved.zoom {
                areas[saved.current] = body
            }
            let mut panes = Vec::new();
            for (id, dir) in ids.into_iter().zip(saved.dirs) {
                let cwd = if dir.is_empty() {
                    None
                } else if std::path::Path::new(&dir).is_dir() {
                    Some(dir.into())
                } else {
                    missing += 1;
                    None
                };
                let proxy = self.proxy.clone();
                let mut pane = Pane::spawn(
                    id,
                    Arc::new(move |notice| {
                        let _ = proxy.send_event(AppEvent::Terminal(notice));
                    }),
                    geometry(self.r.metrics(), areas[panes.len()]),
                    &self.s,
                    &self.theme,
                    cwd,
                    &[],
                )?;
                if let Some(label) = saved.pane_labels.get(panes.len()) {
                    pane.label.clone_from(label);
                }
                pane.area = areas[panes.len()];
                panes.push(pane)
            }
            pending.push(Tab {
                panes,
                current: saved.current,
                tree,
                label: saved.label,
                zoom: saved.zoom,
            });
        }
        if !self.tabs.is_empty() {
            self.active().focus(false)
        } else {
            self.window_label = workspace.window_label;
        }
        self.tab = self.tabs.len() + workspace.active;
        self.tabs.extend(pending);
        self.changed();
        if missing > 0 {
            self.alert(format!(
                "{missing} missing directories used the launch folder"
            ))
        }
        Ok(())
    }
    pub(super) fn manual(&mut self, save: bool) {
        let res = path(false).and_then(|p| {
            if save {
                self.snapshot().save(&p)
            } else {
                self.restore(Workspace::load(&p)?)
            }
        });
        if let Err(e) = res {
            self.alert(format!("Session error: {e}"))
        } else if save {
            self.alert("Session saved")
        }
    }
}
