//! Live paged overview. Only the displayed page is painted. Tab and pane
//! geometries remain untouched, so previewing a TUI never sends SIGWINCH.
use super::*;

struct Grid {
    columns: usize,
    count: usize,
    start: usize,
    gap: i32,
    top: i32,
    width: i32,
    height: i32,
}
impl Grid {
    fn new(w: i32, h: i32, cw: i32, bar: i32, n: usize, choice: usize) -> Self {
        let gap = (cw * 2).min(w / 10).min(h / 10);
        let top = bar + gap * 2;
        let max_cols = (w / (cw * 32)).clamp(1, 3) as usize;
        let max_rows = ((h - top - bar) / (bar * 4)).clamp(1, 2) as usize;
        let columns = max_cols.min(match n {
            0 | 1 => 1,
            2 | 4 => 2,
            _ => 3,
        });
        let rows = max_rows.min(n.max(1).div_ceil(columns));
        let count = columns * rows;
        let start = choice.min(n.saturating_sub(1)) / count * count;
        Self {
            columns,
            count,
            start,
            gap,
            top,
            width: (w - gap) / columns as i32 - gap,
            height: (h - top - bar) / rows as i32 - gap,
        }
    }
    fn rect(&self, index: usize) -> Rect {
        let i = index - self.start;
        Rect {
            x: self.gap + (i % self.columns) as i32 * (self.width + self.gap),
            y: self.top + (i / self.columns) as i32 * (self.height + self.gap),
            w: self.width,
            h: self.height,
        }
    }
    fn visible(&self, n: usize) -> std::ops::Range<usize> {
        self.start..(self.start + self.count).min(n)
    }
    fn hit(&self, n: usize, (x, y): (i32, i32)) -> Option<usize> {
        self.visible(n).find(|i| self.rect(*i).contains(x, y))
    }
}
impl Ui {
    fn overview_grid(&self, n: usize) -> Grid {
        Grid::new(
            self.r.width(),
            self.r.height(),
            self.r.cw,
            self.r.bar(),
            n,
            self.choice,
        )
    }
    pub(super) fn overview_items(&self) -> Vec<(usize, usize, Rect)> {
        let items = self.filtered();
        let grid = self.overview_grid(items.len());
        grid.visible(items.len())
            .map(|i| (i, items[i], grid.rect(i)))
            .collect()
    }
    fn filtered(&self) -> Vec<usize> {
        let filter = self.query.to_lowercase();
        self.tabs
            .iter()
            .enumerate()
            .filter_map(|(i, t)| {
                (filter.is_empty()
                    || t.name().to_lowercase().contains(&filter)
                    || t.panes.iter().any(|p| {
                        p.program.to_lowercase().contains(&filter)
                            || p.label.to_lowercase().contains(&filter)
                    })
                    || (i + 1).to_string() == filter)
                    .then_some(i)
            })
            .collect()
    }
    pub(super) fn overview_key(&mut self, e: KeyEvent) {
        if self.field_key(&e.logical_key.as_ref()) {
            return;
        }
        let matches = self.filtered();
        let grid = self.overview_grid(matches.len());
        let max = matches.len().saturating_sub(1);
        let step = |i: usize, d: isize| i.saturating_add_signed(d).min(max);
        #[cfg(target_os = "macos")]
        if self.overlay_command(&e) {
            return;
        }
        match e.logical_key.as_ref() {
            Key::Named(N::Escape) => self.overlay = Overlay::None,
            Key::Character(c)
                if c.eq_ignore_ascii_case("g")
                    && self.mods.control_key()
                    && self.mods.shift_key() =>
            {
                self.overlay = Overlay::None
            }
            Key::Named(N::Enter) => {
                if let Some(&i) = matches.get(self.choice.min(max)) {
                    self.switch(i)
                }
            }
            Key::Named(N::Tab) => {
                self.choice = if self.mods.shift_key() {
                    (self.choice + max) % (max + 1)
                } else {
                    (self.choice + 1) % (max + 1)
                }
            }
            Key::Named(N::ArrowLeft) => self.choice = step(self.choice, -1),
            Key::Named(N::ArrowRight) => self.choice = step(self.choice, 1),
            Key::Named(N::ArrowUp) => self.choice = step(self.choice, -(grid.columns as isize)),
            Key::Named(N::ArrowDown) => self.choice = step(self.choice, grid.columns as isize),
            Key::Named(N::Home) => self.choice = 0,
            Key::Named(N::End) => self.choice = max,
            Key::Named(N::PageUp) => self.choice = step(self.choice, -(grid.count as isize)),
            Key::Named(N::PageDown) => self.choice = step(self.choice, grid.count as isize),
            _ if !self.mods.control_key() && !self.mods.alt_key() => {
                if let Some(text) = e.text {
                    self.edit(&text)
                }
            }
            _ => {}
        }
        self.window.request_redraw()
    }
    pub(super) fn overview_click(&mut self, button: MouseButton) {
        let matches = self.filtered();
        let grid = self.overview_grid(matches.len());
        if let Some(i) = grid.hit(matches.len(), self.pointer) {
            let tab = matches[i];
            match button {
                MouseButton::Left => self.switch(tab),
                MouseButton::Middle => self.user_close(tab, None),
                MouseButton::Right => {
                    self.switch(tab);
                    self.action(Rename)
                }
                _ => {}
            }
        } else {
            self.overlay = Overlay::None
        }
        self.window.request_redraw()
    }
    pub(super) fn overview_scroll(&mut self, delta: MouseScrollDelta) {
        let n = self.filtered().len();
        let grid = self.overview_grid(n);
        self.wheel += match delta {
            MouseScrollDelta::LineDelta(_, lines) => lines as f64,
            MouseScrollDelta::PixelDelta(p) => p.y / self.r.bar() as f64,
        };
        if self.wheel.abs() >= 1. {
            self.choice = if self.wheel > 0. {
                grid.start.saturating_sub(grid.count)
            } else {
                (grid.start + grid.count).min(n.saturating_sub(1))
            };
            self.wheel = 0.;
            self.window.request_redraw();
        }
    }

    pub(super) fn draw_overview(&mut self) -> Result<()> {
        self.overview_at = None;
        let items = self.filtered();
        let n = items.len();
        self.choice = self.choice.min(n.saturating_sub(1));
        let grid = self.overview_grid(n);
        let hover = grid.hit(n, self.pointer);
        let r = &mut self.r;
        r.begin();
        let (w, h, bar, cw) = (r.width(), r.height(), r.bar(), r.cw);
        let pad = (bar - r.ch) / 2;
        let gap = grid.gap;
        const GOLD: u32 = 0xffb478;
        const MINT: u32 = 0x75dfcf;
        r.rect(0, 0, w, h, BAR);
        r.text(gap, gap + pad, "Tabs", TEXT, w, true);
        let field = gap + 7 * cw;
        let last = if n == 0 { 0 } else { self.choice + 1 };
        let count = format!("{last} / {n}");
        let edge = w - gap - (count.len() as i32 + 2) * cw;
        if edge > field + cw * 6 {
            r.rect(field, gap, edge - field, bar, PANEL);
            if self.query.is_empty() && self.preedit.is_empty() {
                r.text(
                    field + cw,
                    gap + pad,
                    "Filter by title or program",
                    MUTED,
                    edge - cw,
                    false,
                );
            } else {
                field::draw(
                    r,
                    &self.query,
                    &self.preedit,
                    field + cw,
                    gap + pad,
                    edge - cw,
                )
            }
            r.text(edge + 2 * cw, gap + pad, &count, MUTED, w, false);
        }
        if n == 0 {
            r.text(gap, grid.top, "No matching tabs", MUTED, w - gap, false)
        }
        let mut screen = Screen::default();
        screen.ligatures = self.s.ligatures;
        screen.contextual_shaping = self.s.contextual_shaping;
        screen.bidi = self.s.bidi;
        for i in grid.visible(n) {
            let t = &self.tabs[items[i]];
            let active = items[i] == self.tab;
            let a = grid.rect(i);
            let selected = i == self.choice;
            let color = if selected {
                GOLD
            } else if hover == Some(i) {
                MUTED
            } else {
                EDGE
            };
            let border = if selected { 2 } else { 1 };
            r.rect(a.x, a.y, a.w, a.h, color);
            r.rect(
                a.x + border,
                a.y + border,
                a.w - border * 2,
                a.h - border * 2,
                PANEL,
            );
            let mut x = a.x + cw;
            let y = a.y + pad;
            if self.s.tab_icons && a.w > 20 * cw {
                icons::draw(r, &t.active().program, t.active().read_only, x, y);
                x += cw * 3
            }
            let label = if active {
                "Current".into()
            } else if t.panes.len() > 1 {
                format!("{} panes", t.panes.len())
            } else {
                String::new()
            };
            let right = a.x + a.w - cw;
            let end = if a.w >= 25 * cw && !label.is_empty() {
                let pos = right - label.len() as i32 * cw;
                r.text(
                    pos,
                    y,
                    &label,
                    if active { MINT } else { MUTED },
                    right,
                    false,
                );
                pos - cw
            } else {
                right
            };
            r.text(
                x,
                y,
                &format!("{}  {}", items[i] + 1, t.name()),
                TEXT,
                end,
                true,
            );
            let view = Rect {
                x: a.x + border,
                y: a.y + bar,
                w: a.w - 2 * border,
                h: a.h - bar - border,
            };
            r.rect(view.x, view.y, view.w, view.h, self.theme.bg);
            if let Some(task) = t
                .active()
                .progress
                .or_else(|| t.panes.iter().find_map(|p| p.progress))
            {
                progress::draw(r, task, a.x + border, a.y + bar - 4, a.w - border * 2, 4);
            }
            r.thumbnail(view, |r| {
                for (j, p) in t.panes.iter().enumerate() {
                    if t.zoom && j != t.current {
                        continue;
                    }
                    screen.pane(r, p, &self.theme, false, true);
                    let a = p.area;
                    if a.x > 0 {
                        r.rect(a.x, a.y, 3, a.h, EDGE)
                    }
                    if a.y > bar {
                        r.rect(a.x, a.y, a.w, 3, EDGE)
                    }
                }
            });
        }
        r.text(
            gap,
            h - bar + pad,
            "Arrows  navigate    Enter  open    Middle click  close    Esc  return",
            MUTED,
            w - gap,
            false,
        );
        r.present(&self.window, BAR)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overview_grid_pages_are_reachable() {
        for n in 1..=64 {
            for i in 0..n {
                for (w, h) in [(400, 300), (900, 600), (1920, 1080)] {
                    let grid = Grid::new(w, h, 10, 37, n, i);
                    assert!(grid.visible(n).contains(&i));
                    let r = grid.rect(i);
                    assert!(r.x + r.w <= w && r.y + r.h <= h);
                    assert_eq!(grid.hit(n, (r.x + r.w / 2, r.y + r.h / 2)), Some(i));
                }
            }
        }
    }
}
