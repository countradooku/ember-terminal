//! Remap sparse anchors during the grid's real wrap operations. The cost is
//! proportional to the number of anchors plus one check per reflowed row.
//! No permanent fields are added to the hot cell or row types.
use crate::grid::Dimensions;
use crate::index::{Column, Line, Point};

#[derive(Default)]
pub(super) struct Tracker {
    pins: Vec<Pin>,
    next: usize,
}

struct Pin {
    input: Point,
    output: Point,
    index: usize,
}

impl Tracker {
    pub fn new(points: &[Option<Point>]) -> Self {
        let mut pins: Vec<_> = points
            .iter()
            .enumerate()
            .filter_map(|(index, point)| {
                point.map(|input| Pin {
                    input,
                    output: input,
                    index,
                })
            })
            .collect();
        pins.sort_unstable_by_key(|pin| pin.input);
        Self { pins, next: 0 }
    }

    pub fn row(&mut self, line: Line, prefix: usize) -> RowPins<'_> {
        let start = self.next;
        while self.next < self.pins.len() && self.pins[self.next].input.line == line {
            self.pins[self.next].output.column += prefix;
            self.next += 1;
        }
        RowPins(&mut self.pins[start..self.next])
    }

    pub fn finish(self, points: &mut [Option<Point>], total: usize, grid: &impl Dimensions) {
        debug_assert_eq!(self.next, self.pins.len());
        // Destinations were numbered from the oldest row, before history truncation.
        let top = grid.screen_lines() as i32 - total as i32;
        for pin in self.pins {
            let line = pin.output.line + top;
            points[pin.index] = (line >= grid.topmost_line() && line <= grid.bottommost_line())
                .then(|| Point::new(line, pin.output.column.min(grid.last_column())));
        }
    }
}

pub(super) struct RowPins<'a>(&'a mut [Pin]);

impl RowPins<'_> {
    /// A prefix moves to the previous row. Empty trailing cells may be discarded.
    pub fn join(self, next: usize, left: usize, consumed: usize, clear: bool) {
        for pin in self.0 {
            let x = pin.output.column.0;
            pin.output = if x < consumed || clear {
                Point::new(Line(next as i32 - 1), Column(left + x))
            } else {
                Point::new(Line(next as i32), Column(x - consumed))
            }
        }
    }

    /// The split can be one column early when a double-width glyph wraps.
    pub fn split(&mut self, row: usize, width: usize) {
        let n = self.0.partition_point(|p| p.output.column.0 < width);
        let (here, rest) = std::mem::take(&mut self.0).split_at_mut(n);
        for pin in here {
            pin.output.line = Line(row as i32);
        }
        for pin in rest.iter_mut() {
            pin.output.column -= width;
        }
        self.0 = rest;
    }

    pub fn place(&mut self, row: usize) {
        for pin in self.0.iter_mut() {
            pin.output.line = Line(row as i32);
        }
    }
}
