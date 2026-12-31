//! A live view of the active PTY. No transcript or raw key event log.
use super::*;
use alacritty_terminal::term::cell::Flags;
const WIDTH: i32 = 35;
const HEAD: u32 = 0x75d8cb;
const LABEL: u32 = 0xa7b2c5;

#[derive(Default)]
pub(super) struct Inspector {
    pub open: bool,
    pub scroll: i32,
    limit: i32,
}
impl Inspector {
    pub fn width(&self, available: i32, cw: i32) -> i32 {
        if self.open && available >= (WIDTH + 24) * cw {
            WIDTH * cw
        } else {
            0
        }
    }
    pub fn wheel(&mut self, delta: MouseScrollDelta, ch: i32) {
        let by = match delta {
            MouseScrollDelta::LineDelta(_, lines) => (lines * 3. * ch as f32) as i32,
            MouseScrollDelta::PixelDelta(p) => p.y as i32,
        };
        self.scroll = self.scroll.saturating_sub(by).clamp(0, self.limit);
    }
    pub fn draw(
        &mut self,
        r: &mut Renderer,
        area: Rect,
        pane: &Pane,
        theme: &Theme,
        hover: Option<(usize, usize)>,
    ) {
        let (mode, history, offset, cursor, point, cell, fg, bg, count, bytes, placements) = {
            let t = pane.term.lock();
            let offset = t.grid().display_offset();
            let cursor = t.grid().cursor.point;
            let point = hover.map_or(cursor, |(x, y)| {
                Point::new(Line(y as i32 - offset as i32), Column(x))
            });
            let cell = &t.grid()[point];
            let store = &t.graphics.active;
            let (n, b) = store.usage();
            (
                *t.mode(),
                t.history_size(),
                offset,
                cursor,
                point,
                cell.clone(),
                theme.resolve(t.colors(), cell.fg),
                theme.resolve(t.colors(), cell.bg),
                n,
                b,
                store.placements.len(),
            )
        };
        let (cw, ch, bar) = (r.cw, r.ch, r.bar());
        let x = area.x;
        let y = area.y;
        let right = x + area.w;
        let bottom = y + area.h;
        let pitch = ch + (ch / 5).max(1);
        let mut line = y + bar + ch / 2 - self.scroll;
        r.rect(x, y, area.w, area.h, BAR);
        r.rect(x, y, 1, area.h, EDGE);
        let mut row = |label: &str, value: &str, color: u32, swatch: Option<u32>| {
            if line >= y + bar && line + ch <= bottom {
                if value.is_empty() {
                    r.text(x + 2 * cw, line, label, HEAD, right - cw, true);
                } else {
                    r.text(x + 2 * cw, line, label, LABEL, x + 16 * cw, false);
                    if let Some(rgb) = swatch {
                        r.rect(x + 16 * cw, line + ch / 5, cw + 2, 3 * ch / 5, rgb);
                    }
                    r.text(
                        x + if swatch.is_some() { 18 * cw } else { 16 * cw },
                        line,
                        value,
                        color,
                        right - cw,
                        false,
                    )
                }
            }
            line += pitch;
        };
        let position = |pt: Point| format!("{}, {}", pt.column.0 + 1, pt.line.0 + 1);
        row("SESSION", "", HEAD, None);
        row(
            "Program",
            if pane.program.is_empty() {
                "—"
            } else {
                &pane.program
            },
            TEXT,
            None,
        );
        row("PTY child", &pane.pid.to_string(), TEXT, None);
        row(
            "Grid",
            &format!("{} × {}", pane.size.num_cols, pane.size.num_lines),
            TEXT,
            None,
        );
        row("Cell", &format!("{} × {} px", cw, ch), TEXT, None);
        row(
            "History",
            &format!("{history} row{}", if history == 1 { "" } else { "s" }),
            TEXT,
            None,
        );
        row("Offset", &offset.to_string(), TEXT, None);
        row("Cursor", &position(cursor), TEXT, None);
        row("PTY output", &human_bytes(pane.output_bytes()), TEXT, None);
        row(
            if hover.is_some() {
                "POINTER CELL"
            } else {
                "CURSOR CELL"
            },
            "",
            HEAD,
            None,
        );
        row("Column, row", &position(point), TEXT, None);
        let hidden = cell.flags.contains(Flags::HIDDEN);
        let scalar = if hidden {
            "Concealed".into()
        } else {
            format!("U+{:04X}", cell.c as u32)
        };
        row("Code point", &scalar, TEXT, None);
        if !hidden {
            for c in cell.zerowidth().unwrap_or_default() {
                row("Additional", &format!("U+{:04X}", *c as u32), TEXT, None);
            }
        }
        row("Foreground", &format!("#{fg:06X}"), TEXT, Some(fg));
        row("Background", &format!("#{bg:06X}"), TEXT, Some(bg));
        if cell.flags.is_empty() {
            row("Attributes", "Normal", TEXT, None)
        } else {
            for (key, _) in cell.flags.iter_names() {
                row("Attribute", key, TEXT, None)
            }
        }
        row("GRAPHICS", "", HEAD, None);
        row("Images", &count.to_string(), TEXT, None);
        row("Decoded", &human_bytes(bytes as u64), TEXT, None);
        row("Placements", &placements.to_string(), TEXT, None);
        row("MODES", "", HEAD, None);
        for (name, mask) in [
            ("Alt screen", Mode::ALT_SCREEN),
            ("Line wrap", Mode::LINE_WRAP),
            ("Graphemes", Mode::GRAPHEME),
            ("App cursor", Mode::APP_CURSOR),
            ("App keypad", Mode::APP_KEYPAD),
            ("Paste guards", Mode::BRACKETED_PASTE),
            ("Kitty keys", Mode::KITTY_KEYBOARD_PROTOCOL),
            ("Key releases", Mode::REPORT_EVENT_TYPES),
            ("Mouse input", Mode::MOUSE_MODE),
            ("SGR mouse", Mode::SGR_MOUSE),
            ("Focus events", Mode::FOCUS_IN_OUT),
            ("Show cursor", Mode::SHOW_CURSOR),
            ("Insert mode", Mode::INSERT),
        ] {
            let (text, tint) = if mode.intersects(mask) {
                ("On", HEAD)
            } else {
                ("Off", MUTED)
            };
            row(name, text, tint, None)
        }
        self.limit = (line + self.scroll + ch / 2 - bottom).max(0);
        self.scroll = self.scroll.min(self.limit);
        r.rect(x + 1, y, area.w - 1, bar, PANEL);
        r.text(
            x + 2 * cw,
            y + (bar - ch) / 2,
            "Terminal inspector",
            TEXT,
            right - bar,
            true,
        );
        r.text(right - 2 * cw, y + (bar - ch) / 2, "×", MUTED, right, false);
        if self.limit > 0 && area.h > bar {
            let h = area.h - bar;
            let size = ((h as i64 * h as i64) / (h + self.limit) as i64) as i32;
            let start = (h - size) * self.scroll / self.limit;
            r.rect(right - 4, y + bar + start, 3, size, 0x59657a);
        }
    }
}

fn human_bytes(n: u64) -> String {
    match n {
        0..=1023 => format!("{n} B"),
        1024..=1048575 => format!("{:.1} KiB", n as f64 / 1024.),
        _ => format!("{:.2} MiB", n as f64 / 1048576.),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inspector_leaves_space_for_a_terminal() {
        let mut inspector = Inspector {
            open: true,
            ..Default::default()
        };
        assert_eq!(inspector.width(589, 10), 0);
        assert_eq!(inspector.width(590, 10), 350);
        inspector.limit = 75;
        inspector.wheel(MouseScrollDelta::LineDelta(0., -50.), 21);
        assert_eq!(inspector.scroll, 75);
        assert_eq!(human_bytes(1024), "1.0 KiB");
    }
}
