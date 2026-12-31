//! Hioke's incremental grapheme mode. The preceding cell owns the cluster,
//! so parser reads and escape sequences need no separate pending string.
use super::*;

impl<T> Term<T> {
    pub fn set_grapheme_default(&mut self, enabled: bool) {
        self.grapheme_default = enabled;
        self.mode.set(TermMode::GRAPHEME, enabled);
    }
}

impl<T: EventListener> Term<T> {
    pub(super) fn extend_grapheme(&mut self, c: char) -> bool {
        let pos = self.grid.cursor.point;
        let end = pos.column.0 + usize::from(self.grid.cursor.input_needs_wrap);
        let Some(mut col) = end.checked_sub(1) else {
            return false;
        };
        let cols = self.columns();
        let row = &mut self.grid[pos.line];
        if row[Column(col)].flags.contains(Flags::WIDE_CHAR_SPACER) {
            col = col.saturating_sub(1);
        }
        let base = &mut row[Column(col)];
        let old_wide = base.flags.contains(Flags::WIDE_CHAR);
        let extra = base.zerowidth().unwrap_or_default();
        let Some(width) = hioke_text::joined_width(base.c, extra, c) else {
            return false;
        };
        if extra.len() >= hioke_text::MARKS {
            return true;
        }
        base.push_zerowidth(c);
        if (width == 2) == old_wide || end != col + 1 + usize::from(old_wide) {
            return true;
        }
        if old_wide {
            // VS15 requested text presentation. Reclaim the trailing spacer.
            base.flags.remove(Flags::WIDE_CHAR);
            row[Column(col + 1)] = Cell::default();
        } else {
            // VS16 and spacing marks can widen the leader after it was written.
            if col + 1 >= cols && !self.mode.contains(TermMode::LINE_WRAP) {
                return true;
            }
            let mut leader = std::mem::take(base);
            if col + 1 >= cols {
                base.flags.insert(Flags::LEADING_WIDE_CHAR_SPACER);
                self.wrapline();
                col = 0;
            }
            leader.flags.insert(Flags::WIDE_CHAR);
            let mut spacer = Cell {
                c: ' ',
                fg: leader.fg,
                bg: leader.bg,
                flags: leader.flags,
                extra: None,
            };
            spacer.flags.remove(Flags::WIDE_CHAR);
            spacer.flags.insert(Flags::WIDE_CHAR_SPACER);
            // Use the ordinary overwrite path to detach any previously wide
            // character that the new leader or spacer would partially cover.
            self.grid.cursor.point.column = Column(col);
            self.write_at_cursor(' ');
            *self.grid.cursor_cell() = leader;
            self.grid.cursor.point.column = Column(col + 1);
            self.write_at_cursor(' ');
            *self.grid.cursor_cell() = spacer;
        }
        self.grid.cursor.point.column = Column((col + width).min(cols - 1));
        self.grid.cursor.input_needs_wrap = col + width == cols;
        self.damage_cursor();
        true
    }
}
