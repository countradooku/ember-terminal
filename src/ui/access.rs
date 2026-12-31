use super::*;
use ember_access as a;
pub(super) fn label(overlay: Overlay, menu_name: &'static str) -> &'static str {
    match overlay {
        Overlay::Commands => menu_name,
        Overlay::Name => "Tab name",
        Overlay::PaneName => "Pane",
        Overlay::WindowName => "Window",
        Overlay::Find => "Regex",
        Overlay::ConfirmLocked(_, true) => "Close tab with read-only pane?  Enter / Esc",
        Overlay::ConfirmLocked(_, false) => "Close read-only pane?  Enter / Esc",
        Overlay::ConfirmPaste => "Paste line breaks? Enter to paste · Esc to cancel",
        Overlay::ConfirmTabs(true, _) => "Close tabs to the right? Enter / Esc",
        Overlay::ConfirmTabs(false, _) => "Close all other tabs? Enter / Esc",
        Overlay::ConfirmAll => "Close ALL windows?  Enter to close · Esc to cancel",
        _ => "Close this window?  Enter to close · Esc to cancel",
    }
}
impl Ui {
    pub(super) fn sync_access(&mut self) {
        let now = Instant::now();
        self.access_pending = now < self.access_next;
        if self.access_pending {
            return;
        }
        self.access_next = now + Duration::from_millis(60);
        self.access
            .borrow_mut()
            .update_if_active(|| self.access_tree());
    }
    fn access_tree(&self) -> a::TreeUpdate {
        let area = Rect {
            x: 0,
            y: 0,
            w: self.r.width(),
            h: self.r.height(),
        };
        let mut tree = a::WindowTree::new(
            if self.window_label.is_empty() {
                "Ember"
            } else {
                &self.window_label
            },
            area,
        );
        if self.hidden || self.tabs.is_empty() {
            return tree.finish();
        }
        if let Some(editor) = &self.editor {
            for (id, rect, name, focused) in editor.controls() {
                let mut node = a::Node::new(a::Role::Button);
                node.set_label(name);
                node.set_bounds(a::bounds(rect));
                node.add_action(a::Action::Click);
                tree.add(a::NodeId(id), node, focused)
            }
            if !editor.error.is_empty() {
                tree.status(&editor.error)
            }
            return tree.finish();
        }
        let bar = self.r.bar();
        if self.overlay == Overlay::Overview {
            tree.field(
                "Filter tabs",
                &self.query,
                Rect { h: bar, ..area },
                self.r.cw,
            );
            for (pos, i, rect) in self.overview_items() {
                let tab = &self.tabs[i];
                tree.tab(
                    a::tab_id(tab.panes[0].id),
                    tab.name(),
                    rect,
                    i == self.tab,
                    pos == self.choice,
                );
            }
        } else if self.overlay != Overlay::None {
            let (x, y, w, lines) = self.popover();
            let input = matches!(
                self.overlay,
                Overlay::Name
                    | Overlay::WindowName
                    | Overlay::PaneName
                    | Overlay::Find
                    | Overlay::Commands
            );
            let name = label(self.overlay, self.menu_name);
            let area = Rect {
                x,
                y,
                w: w.max(1),
                h: bar,
            };
            if input {
                let dx = self.r.cw * 10;
                tree.field(
                    name,
                    &self.query,
                    Rect {
                        x: x + dx,
                        w: (area.w - dx - self.r.cw).max(1),
                        ..area
                    },
                    self.r.cw,
                );
            } else {
                let mut field = a::Node::new(a::Role::AlertDialog);
                field.set_label(name);
                field.set_bounds(a::bounds(area));
                tree.add(a::NodeId(6), field, true);
            }
            if self.overlay == Overlay::Commands {
                let items = matches(&self.menu, &self.query);
                let skip = self.choice.saturating_sub(lines - 1);
                for (i, &j) in items.iter().enumerate().skip(skip).take(lines) {
                    let (_, name, shortcut) = &self.menu[j];
                    let mut node = a::Node::new(a::Role::ListBoxOption);
                    node.set_label(format!("{name} {shortcut}").trim());
                    node.add_action(a::Action::Click);
                    node.set_selected(i == self.choice);
                    node.set_bounds(a::bounds(Rect {
                        x,
                        y: y + bar * (1 + (i - skip) as i32),
                        w: w.max(1),
                        h: bar,
                    }));
                    tree.add(a::NodeId((1 << 59) + j as u64), node, i == self.choice);
                }
                if items.is_empty() {
                    tree.status("No matching command")
                }
            } else if self.overlay == Overlay::Find {
                tree.status(self.find_status)
            }
        } else {
            if self.s.tabs_visible(self.tabs.len()) {
                let side = self.sidebar();
                let (start, w, count) = self.tab_layout();
                for (i, tab) in self.tabs.iter().enumerate().skip(start).take(count) {
                    let j = (i - start) as i32;
                    let (x, y) = if side > 0 {
                        (0, (j + 1) * bar)
                    } else {
                        (j * w, 0)
                    };
                    tree.tab(
                        a::tab_id(tab.panes[0].id),
                        tab.name(),
                        Rect { x, y, w, h: bar },
                        i == self.tab,
                        false,
                    )
                }
                let edge = if side > 0 { side } else { area.w };
                for (i, name) in ["New tab", "Settings", "Command palette"]
                    .into_iter()
                    .enumerate()
                {
                    let x = if i == 0 && side > 0 {
                        0
                    } else {
                        edge - (3 - i as i32) * bar
                    };
                    tree.button(
                        a::NodeId(3 + i as u64),
                        name,
                        Rect {
                            x,
                            y: 0,
                            w: if i == 0 && side > 0 {
                                (side - 2 * bar).max(1)
                            } else {
                                bar
                            },
                            h: bar,
                        },
                    );
                }
            }
            let tab = &self.tabs[self.tab];
            for (i, p) in tab.panes.iter().enumerate() {
                if tab.zoom && i != tab.current {
                    continue;
                }
                let name = [&p.label, &p.title, &p.program]
                    .into_iter()
                    .find(|s| !s.is_empty())
                    .map_or("Terminal", String::as_str);
                tree.terminal(
                    &*p.term.lock(),
                    a::Pane {
                        id: p.id,
                        layout: self.screen.layout(p.id),
                        label: &format!("{name}, pane {}", i + 1),
                        area: p.area,
                        focused: i == tab.current,
                        read_only: p.read_only || p.ended.is_some(),
                    },
                    self.r.metrics(),
                );
            }
            for (i, picture) in self.screen.images.iter().enumerate() {
                let mut image = a::Node::new(a::Role::Image);
                image.set_bounds(a::bounds(picture.area));
                image.set_label(format!(
                    "{} image, {} by {} pixels",
                    picture.protocol, picture.width, picture.height
                ));
                tree.add(a::NodeId((1 << 60) | i as u64), image, false);
            }
            for (id, name, rect) in self
                .inspector
                .controls(self.inspector_bounds(), bar, self.r.cw)
            {
                tree.button(a::NodeId(id), name, rect)
            }
            if let Some((s, _)) = &self.message {
                tree.status(s)
            }
        }
        tree.finish()
    }
    pub(super) fn access_event(&mut self, event: a::WindowEvent) {
        match event {
            a::WindowEvent::InitialTreeRequested => {
                self.access_active = true;
                self.sync_access()
            }
            a::WindowEvent::AccessibilityDeactivated => {
                self.access_active = false;
                self.access_pending = false
            }
            a::WindowEvent::ActionRequested(req)
                if self.access_active
                    && !self.hidden
                    && !self.tabs.is_empty()
                    && req.target_tree == a::TreeId::ROOT =>
            {
                let click = req.action == a::Action::Click;
                let id = req.target_node;
                if matches!(
                    req.action,
                    a::Action::SetValue | a::Action::ReplaceSelectedText
                ) {
                    if self.editor.is_none()
                        && id == a::NodeId(6)
                        && matches!(
                            self.overlay,
                            Overlay::Name
                                | Overlay::WindowName
                                | Overlay::PaneName
                                | Overlay::Commands
                                | Overlay::Find
                                | Overlay::Overview
                        )
                        && let Some(a::ActionData::Value(text)) = req.data
                    {
                        if req.action == a::Action::SetValue {
                            self.query.clear();
                        }
                        self.edit(&text);
                    }
                    return;
                }
                if req.action == a::Action::SetTextSelection {
                    if self.editor.is_some() {
                        return;
                    }
                    let Some(a::ActionData::SetTextSelection(selection)) = req.data else {
                        return;
                    };
                    if id == a::NodeId(6)
                        && matches!(
                            self.overlay,
                            Overlay::Name
                                | Overlay::WindowName
                                | Overlay::PaneName
                                | Overlay::Commands
                                | Overlay::Find
                                | Overlay::Overview
                        )
                    {
                        if a::select_field(&mut self.query, selection) {
                            self.window.request_redraw();
                        }
                    } else if self.overlay == Overlay::None
                        && let Some(pane) = self.tabs[self.tab]
                            .panes
                            .iter()
                            .find(|p| a::pane_id(p.id) == id)
                    {
                        a::select(&mut *pane.term.lock(), pane.id, selection);
                        self.window.request_redraw();
                    }
                    return;
                }
                if !matches!(req.action, a::Action::Click | a::Action::Focus) {
                    return;
                }
                if let Some(editor) = &mut self.editor {
                    if click
                        && let Some(out) = editor.click_control(id.0)
                        && let Err(e) = self.setting_outcome(out)
                    {
                        self.alert(e.to_string())
                    }
                } else if self.overlay == Overlay::Commands && click {
                    let items = matches(&self.menu, &self.query);
                    let (_, _, _, lines) = self.popover();
                    let skip = self.choice.saturating_sub(lines - 1);
                    if let Some(j) = items
                        .into_iter()
                        .skip(skip)
                        .take(lines)
                        .find(|j| id == a::NodeId((1 << 59) + *j as u64))
                    {
                        self.action(self.menu[j].0);
                    }
                } else if self.overlay == Overlay::Overview {
                    if let Some((_, i, _)) = self
                        .overview_items()
                        .into_iter()
                        .find(|(_, i, _)| a::tab_id(self.tabs[*i].panes[0].id) == id)
                    {
                        self.switch(i)
                    }
                } else if self.overlay == Overlay::None {
                    if click && (31..=35).contains(&id.0) {
                        self.inspector_action(id.0);
                        return;
                    }
                    let tab = &self.tabs[self.tab];
                    if let Some(i) = tab.panes.iter().position(|p| a::pane_id(p.id) == id) {
                        if i != tab.current && !tab.zoom {
                            self.active().focus(false);
                            self.tabs[self.tab].current = i;
                            self.changed()
                        }
                    } else if self.s.tabs_visible(self.tabs.len()) {
                        let (start, _, n) = self.tab_layout();
                        if let Some(i) =
                            (start..start + n).find(|i| a::tab_id(self.tabs[*i].panes[0].id) == id)
                        {
                            self.switch(i)
                        } else if click {
                            match id.0 {
                                3 => self.action(Action::New),
                                4 => self.action(Action::Preferences),
                                5 => self.action(Action::Palette),
                                _ => return,
                            }
                        }
                    }
                }
                self.window.request_redraw()
            }
            _ => {}
        }
    }
}
