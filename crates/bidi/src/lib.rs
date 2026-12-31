#![forbid(unsafe_code)]
//! A reversible display transform. The terminal, PTY and copy buffer stay in
//! logical order. Build from the sparse snapshot after releasing the PTY lock.
use alacritty_terminal::{
    index::Point,
    term::cell::{Cell, Flags},
};
use unicode_bidi::{BidiClass, ParagraphBidiInfo, bidi_class};

#[derive(Default)]
pub struct Layout {
    offset: i32,
    rows: Vec<Row>,
}

#[derive(Default)]
pub struct Row {
    // All coordinates are bounded by the terminal's 2048-column limit.
    visual: Vec<u16>,
    logical: Vec<u16>,
    levels: Vec<u8>,
}
impl Row {
    #[inline]
    pub fn visual(&self, logical: usize) -> usize {
        self.visual.get(logical).map_or(logical, |&x| x as usize)
    }
    #[inline]
    pub fn logical(&self, visual: usize) -> usize {
        self.logical.get(visual).map_or(visual, |&x| x as usize)
    }
    #[inline]
    pub fn level(&self, logical: usize) -> u8 {
        self.levels.get(logical).copied().unwrap_or(0)
    }
    #[inline]
    pub fn rtl(&self, logical: usize) -> bool {
        self.level(logical) & 1 != 0
    }
    #[inline]
    pub fn mirror(&self, col: usize, c: char) -> char {
        if self.rtl(col) {
            unicode_bidi_mirroring::get_mirrored(c).unwrap_or(c)
        } else {
            c
        }
    }
}

fn directional(c: char) -> bool {
    use BidiClass::*;
    c >= '\u{590}'
        && matches!(
            bidi_class(c),
            R | AL | AN | RLE | RLO | RLI | FSI | LRE | LRO | LRI
        )
}

fn relevant(cell: &Cell) -> bool {
    !cell.flags.contains(Flags::HIDDEN)
        && (directional(cell.c)
            || cell
                .zerowidth()
                .is_some_and(|s| s.iter().copied().any(directional)))
}

impl Layout {
    #[inline]
    pub fn row(&self, line: i32) -> &Row {
        static IDENTITY: Row = Row {
            visual: Vec::new(),
            logical: Vec::new(),
            levels: Vec::new(),
        };
        self.rows
            .get(line.saturating_add(self.offset) as usize)
            .unwrap_or(&IDENTITY)
    }
    #[inline]
    pub fn hit(&self, row: usize, col: usize) -> (usize, bool) {
        let Some(row) = self.rows.get(row) else {
            return (col, false);
        };
        let logical = row.logical(col);
        (logical, row.rtl(logical))
    }
    #[inline]
    pub fn empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn build(cells: &[(Point, Cell)], offset: usize, height: usize, cols: usize) -> Self {
        if height > 1024 || cols > 2048 || !cells.iter().any(|(_, c)| relevant(c)) {
            return Self::default();
        }
        let mut layout = Self {
            offset: offset as i32,
            rows: (0..height).map(|_| Row::default()).collect(),
        };
        let mut remaining = cells;
        while let Some((origin, _)) = remaining.first() {
            let start = (origin.line.0 + layout.offset) as usize;
            if start >= height {
                break;
            }
            let mut end = start;
            let mut n = 0;
            // Keep per-paragraph analysis bounded even for megabytes of output
            // without newlines. A hard newline always starts a new paragraph.
            for (point, cell) in remaining {
                let row = (point.line.0 + layout.offset) as usize;
                if row != end || row >= height || row - start >= 16 {
                    break;
                }
                n += 1;
                if cell.flags.contains(Flags::WRAPLINE) {
                    if n >= 16384 || row + 1 == height || row - start == 15 {
                        break;
                    }
                    end += 1;
                }
            }
            if n == 0 {
                break;
            }
            let (block, tail) = remaining.split_at(n);
            remaining = tail;
            if !block.iter().any(|(_, c)| relevant(c))
                || block.iter().any(|(_, c)| c.c == '\u{10eeee}')
            {
                continue;
            }
            layout.paragraph(block, start, end, cols);
        }
        layout
    }

    fn paragraph(&mut self, mut cells: &[(Point, Cell)], start: usize, end: usize, cols: usize) {
        let mut text = String::new();
        let mut offsets = Vec::new();
        let mut lines = Vec::new();
        for row in start..=end {
            let line = row as i32 - self.offset;
            let count = cells.partition_point(|(p, _)| p.line.0 <= line);
            let (line_cells, rest) = cells.split_at(count);
            cells = rest;
            // Padding beyond the last glyph stays in its terminal columns.
            let Some(last) = line_cells
                .iter()
                .rposition(|(_, c)| c.c != ' ' || c.extra.is_some() || !c.flags.is_empty())
            else {
                continue;
            };
            let first = offsets.len();
            let from = text.len();
            let mut col = 0;
            for (p, c) in &line_cells[..=last] {
                if p.column.0 < col || p.column.0 >= cols {
                    continue;
                }
                while col < p.column.0 {
                    offsets.push((text.len(), 1));
                    text.push(' ');
                    col += 1;
                }
                let width = if c.flags.contains(Flags::WIDE_CHAR) && col + 1 < cols {
                    2
                } else {
                    1
                };
                offsets.push((text.len(), width));
                if c.flags.intersects(
                    Flags::HIDDEN | Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER,
                ) || c.c.is_control()
                    || matches!(bidi_class(c.c), BidiClass::B | BidiClass::S)
                {
                    text.push(' ');
                } else {
                    text.push(c.c);
                    if let Some(marks) = c.zerowidth() {
                        text.extend(marks)
                    }
                }
                col += width;
            }
            if col > 0 {
                lines.push((row, first..offsets.len(), from..text.len(), col));
            }
        }
        if text.is_empty() {
            return;
        }
        let info = ParagraphBidiInfo::new(&text, None);
        for (row, range, bytes, cols) in lines {
            let resolved = info.reordered_levels(bytes);
            // Reorder complete terminal graphemes, never individual UTF-8 bytes,
            // combining marks, emoji modifiers or the halves of a wide glyph.
            let records = &offsets[range];
            let levels: Vec<_> = records.iter().map(|(byte, _)| resolved[*byte]).collect();
            let order = ParagraphBidiInfo::reorder_visual(&levels);
            let mut dest = vec![0; records.len()];
            let mut x = 0;
            for index in order {
                dest[index] = x;
                x += records[index].1;
            }
            let line = &mut self.rows[row];
            line.logical.resize(cols, 0);
            for (i, &(_, width)) in records.iter().enumerate() {
                for step in 0..width {
                    let visual = dest[i] + step;
                    line.logical[visual] = line.visual.len() as u16;
                    line.visual.push(visual as u16);
                    line.levels.push(levels[i].number());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alacritty_terminal::{
        Term, event::VoidListener, term::test::TermSize, vte::ansi::Processor,
    };
    fn build(text: &str, w: usize) -> (Layout, Vec<(Point, Cell)>) {
        let mut t = Term::new(Default::default(), &TermSize::new(w, 6), VoidListener);
        let mut parser: Processor = Processor::new();
        parser.advance(&mut t, text.as_bytes());
        let cells: Vec<_> = t
            .renderable_content()
            .display_iter
            .filter(|v| v.cell.c != ' ' || v.cell.extra.is_some() || !v.cell.flags.is_empty())
            .map(|v| (v.point, v.cell.clone()))
            .collect();
        let layout = Layout::build(&cells, 0, 6, w);
        for line in 0..6 {
            let r = layout.row(line);
            for x in 0..w {
                assert!(r.visual(x) < w);
                assert_eq!(r.logical(r.visual(x)), x);
            }
        }
        (layout, cells)
    }
    fn visual(text: &str, w: usize) -> Vec<String> {
        let (layout, cells) = build(text, w);
        let mut lines = vec![vec![' '; w]; 6];
        for (p, c) in cells {
            let row = layout.row(p.line.0);
            let col = p.column.0;
            lines[p.line.0 as usize][row.visual(col)] = row.mirror(col, c.c);
        }
        lines
            .into_iter()
            .map(|s| s.iter().collect::<String>().trim_end().to_owned())
            .collect()
    }
    #[test]
    fn mixed_numbers_brackets_and_trailing_padding() {
        assert_eq!(visual("left אבג 123 end", 40)[0], "left 123 גבא end");
        assert_eq!(visual("שלום (abc) עולם", 40)[0], "םלוע (abc) םולש");
        let (layout, _) = build("אבג", 80);
        let row = layout.row(0);
        assert!(row.rtl(0));
        assert_eq!(row.logical(0), 2);
        assert_eq!(row.visual(3), 3);
        assert_eq!(row.visual(79), 79);
    }
    #[test]
    fn wide_and_marked_cells_remain_atomic() {
        let (layout, _) = build("א\u{5b0}ב中ג", 23);
        let row = layout.row(0);
        assert_eq!(row.visual(0), 4);
        assert_eq!(row.visual(2) + 1, row.visual(3));
        assert_eq!(row.visual(4), 0);
        assert!(build("ASCII 日本語", 20).0.empty());
        assert_eq!(visual("אב\u{10eeee}ג", 40)[0], "אב\u{10eeee}ג");
        assert!(build("\x1b[8mאבג", 20).0.empty());
    }
    #[test]
    fn retain_paragraph_direction_across_wrap_only() {
        let soft = visual("אבגדהabc ד", 5);
        let hard = visual("אבגדה\r\nabc ד", 5);
        assert_eq!(soft[0], "הדגבא");
        assert_eq!(soft[1], "ד abc");
        assert_eq!(hard[1], "abc ד");
    }
}
