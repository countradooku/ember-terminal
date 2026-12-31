//! Cell positions attached to the primary grid, including while a fullscreen
//! program is using the alternate grid.
use super::*;

impl<T> Term<T> {
    pub fn prompt_points(&self) -> impl DoubleEndedIterator<Item = (Point, u8)> + '_ {
        self.shell_boundaries().map(|(mut p, code)| {
            p.column = p.column.min(self.grid.last_column());
            (p, code)
        })
    }

    /// D is exclusive and can point one past the right edge. Subtract one
    /// cell before using that marker to index the grid.
    pub fn shell_boundaries(&self) -> impl DoubleEndedIterator<Item = (Point, u8)> + '_ {
        let start = -(self.history_size() as i64);
        let end = self.screen_lines() as i64;
        self.marks.iter().filter_map(move |&(line, col, code)| {
            let row = line - self.prompt_base;
            if row >= start && row < end && !self.mode.contains(TermMode::ALT_SCREEN) {
                Some((Point::new(Line(row as i32), col), code))
            } else {
                None
            }
        })
    }

    pub fn prompt_lines(&self) -> impl DoubleEndedIterator<Item = (Line, u8)> + '_ {
        self.prompt_points().map(|(p, code)| (p.line, code))
    }

    pub fn clear_marks(&mut self) {
        self.marks.clear();
        self.prompt_base = 0;
    }

    pub(super) fn scroll_marks(&mut self, top: Line, bottom: Line, delta: i32) {
        if self.marks.is_empty() || self.mode.contains(TermMode::ALT_SCREEN) {
            return;
        }
        let history = top.0 == 0 && delta < 0;
        if history && bottom.0 == self.screen_lines() as i32 {
            // Normal output must remain constant time regardless of history size.
            self.prompt_base -= i64::from(delta);
            return;
        }
        let min = if history {
            -(self.history_size() as i64)
        } else {
            i64::from(top.0)
        };
        let end = i64::from(bottom.0);
        let base = self.prompt_base;
        self.marks.retain_mut(|(line, _, _)| {
            let row = *line - base;
            if row < min || row >= end {
                return !history || row >= min;
            }
            *line += i64::from(delta);
            (min..end).contains(&(*line - base))
        });
    }

    pub(super) fn resize_anchors(&mut self, lines: usize, columns: usize) {
        let alt = self.mode.contains(TermMode::ALT_SCREEN);
        let changed = columns != self.columns();
        let selection = if !alt && changed {
            self.selection.as_ref().and_then(|sel| {
                let r = sel.to_range(self)?;
                let (a, b) = sel.endpoints();
                (!r.is_block).then_some((r, a > b))
            })
        } else {
            None
        };
        let (main, store, other, secondary) = if alt {
            (
                &mut self.inactive_grid,
                &mut self.graphics.inactive,
                &mut self.grid,
                &mut self.graphics.active,
            )
        } else {
            (
                &mut self.grid,
                &mut self.graphics.active,
                &mut self.inactive_grid,
                &mut self.graphics.inactive,
            )
        };
        let mut points = Vec::new();
        let base = self.prompt_base;
        let old_top = main.topmost_line();
        for &(line, col, code) in &self.marks {
            // Pin a nonzero output end to its preceding cell. Empty cells
            // beyond the final glyph are often discarded during reflow.
            let col = col - usize::from(code == b'D' && col.0 > 0);
            let row = line - base;
            points.push((row >= i64::from(old_top.0)).then(|| Point::new(Line(row as i32), col)));
        }
        if let Some((range, _)) = selection {
            points.push(Some(range.start));
            points.push(Some(range.end));
        }
        // A partially clipped image may start before retained history.
        for p in store.placements.iter().filter(|p| p.fixed()) {
            points.push(Some(Point::new(
                Line(p.row.max(old_top.0)),
                Column(p.col.max(0) as usize),
            )));
        }
        main.resize_tracked(true, lines, columns, &mut points);
        let mut mapped = points.into_iter();
        self.prompt_base = 0;
        self.marks.retain_mut(|(line, col, code)| {
            if let Some(p) = mapped.next().flatten() {
                *line = i64::from(p.line.0);
                *col = p.column + usize::from(*code == b'D' && col.0 > 0);
                true
            } else {
                false
            }
        });
        if changed {
            self.selection = selection.and_then(|(_, reverse)| {
                let a = mapped.next().flatten();
                let b = mapped.next().flatten();
                let (start, end) = if reverse { (b?, a?) } else { (a?, b?) };
                let mut s = Selection::new(SelectionType::Simple, start, Side::Left);
                s.update(end, Side::Right);
                s.include_all();
                Some(s)
            });
        }
        store.remap_fixed(|_, row| {
            let offset = (row - old_top.0).min(0);
            mapped
                .next()
                .flatten()
                .map(|p| (p.column.0 as i32, p.line.0 + offset))
        });
        let old_line = other.cursor.point.line;
        other.resize(false, lines, columns);
        let shift = (other.cursor.point.line - old_line).0;
        secondary.remap_fixed(|col, row| {
            let row = row + shift;
            (row < lines as i32).then_some((col.min(columns as i32 - 1), row))
        });
    }
}
