#![forbid(unsafe_code)]
#[derive(Clone, Copy, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Rect {
    pub fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
}

#[derive(Clone, Copy)]
pub struct Metrics {
    pub cw: i32,
    pub ch: i32,
    pub pad: i32,
}

pub enum Split {
    Leaf(u64),
    Pair {
        rows: bool,
        ratio: f32,
        a: Box<Split>,
        b: Box<Split>,
    },
}
impl Split {
    fn spans(&self, axis: bool) -> usize {
        match self {
            Self::Leaf(_) => 1,
            Self::Pair { rows, a, b, .. } if *rows == axis => a.spans(axis) + b.spans(axis),
            Self::Pair { a, b, .. } => a.spans(axis).max(b.spans(axis)),
        }
    }
    pub fn equalize(&mut self) {
        if let Self::Pair { ratio, a, b, rows } = self {
            let left = a.spans(*rows);
            *ratio = (left as f32 / (left + b.spans(*rows)) as f32).clamp(0.1, 0.9);
            a.equalize();
            b.equalize();
        }
    }
    /// Shift the nearest divider on the requested axis, measured in pixels.
    pub fn resize(&mut self, body: Rect, id: u64, axis: bool, delta: i32) -> bool {
        fn visit(node: &mut Split, r: Rect, id: u64, axis: bool, delta: i32) -> Option<bool> {
            match node {
                Split::Leaf(n) => (*n == id).then_some(false),
                Split::Pair { rows, ratio, a, b } => {
                    let (ra, rb) = Split::parts(r, *rows, *ratio);
                    let moved =
                        visit(a, ra, id, axis, delta).or_else(|| visit(b, rb, id, axis, delta))?;
                    let dim = if axis { r.h } else { r.w };
                    if !moved && axis == *rows && dim > 0 {
                        *ratio = (*ratio + delta as f32 / dim as f32).clamp(0.1, 0.9);
                        return Some(true);
                    }
                    Some(moved)
                }
            }
        }
        visit(self, body, id, axis, delta) == Some(true)
    }
    pub fn swap(&mut self, one: u64, two: u64) {
        match self {
            Self::Leaf(id) if *id == one => *id = two,
            Self::Leaf(id) if *id == two => *id = one,
            Self::Pair { a, b, .. } => {
                a.swap(one, two);
                b.swap(one, two)
            }
            _ => {}
        }
    }

    /// Find a neighbor across the shared edge, preferring maximum overlap.
    pub fn neighbor(&self, body: Rect, origin: u64, dx: i32, dy: i32) -> Option<u64> {
        let mut source = None;
        self.layout(body, &mut |id, r| {
            if id == origin {
                source = Some(r)
            }
        });
        let s = source?;
        let mut best = None;
        let mut score = 0;
        self.layout(body, &mut |id, r| {
            if id == origin {
                return;
            }
            let overlap = if (dx < 0 && r.x + r.w == s.x) || (dx > 0 && s.x + s.w == r.x) {
                (s.y + s.h).min(r.y + r.h) - s.y.max(r.y)
            } else if (dy < 0 && r.y + r.h == s.y) || (dy > 0 && s.y + s.h == r.y) {
                (s.x + s.w).min(r.x + r.w) - s.x.max(r.x)
            } else {
                0
            };
            if overlap > score {
                score = overlap;
                best = Some(id)
            }
        });
        best
    }

    pub fn split(&mut self, old: u64, new: u64, rows: bool) {
        match self {
            Self::Leaf(id) if *id == old => {
                *self = Self::Pair {
                    rows,
                    ratio: 0.5,
                    a: Box::new(Self::Leaf(old)),
                    b: Box::new(Self::Leaf(new)),
                }
            }
            Self::Pair { a, b, .. } => {
                a.split(old, new, rows);
                b.split(old, new, rows)
            }
            _ => {}
        }
    }
    pub fn remove(&mut self, target: u64) -> bool {
        match self {
            Self::Leaf(id) => return *id == target,
            Self::Pair { a, b, .. } => {
                if a.remove(target) {
                    *self = *std::mem::replace(b, Box::new(Self::Leaf(0)))
                } else if b.remove(target) {
                    *self = *std::mem::replace(a, Box::new(Self::Leaf(0)))
                }
            }
        }
        false
    }
    fn parts(r: Rect, rows: bool, ratio: f32) -> (Rect, Rect) {
        let s = if rows { r.h } else { r.w };
        let n = (s as f32 * ratio).round() as i32;
        if rows {
            (
                Rect { h: n, ..r },
                Rect {
                    y: r.y + n,
                    h: r.h - n,
                    ..r
                },
            )
        } else {
            (
                Rect { w: n, ..r },
                Rect {
                    x: r.x + n,
                    w: r.w - n,
                    ..r
                },
            )
        }
    }
    pub fn layout(&self, r: Rect, visit: &mut impl FnMut(u64, Rect)) {
        match self {
            Self::Leaf(id) => visit(*id, r),
            Self::Pair { rows, ratio, a, b } => {
                let (ra, rb) = Self::parts(r, *rows, *ratio);
                a.layout(ra, visit);
                b.layout(rb, visit);
            }
        }
    }
    pub fn drag(&mut self, r: Rect, (x, y): (i32, i32), to: (i32, i32)) -> bool {
        if let Self::Pair { rows, ratio, a, b } = self {
            let (ra, rb) = Self::parts(r, *rows, *ratio);
            let (dist, pos, len) = if *rows {
                (rb.y - y, to.1 - r.y, r.h)
            } else {
                (rb.x - x, to.0 - r.x, r.w)
            };
            if dist.abs() < 5 && len > 0 {
                *ratio = (pos as f32 / len as f32).clamp(0.1, 0.9);
                return true;
            }
            if ra.contains(x, y) {
                return a.drag(ra, (x, y), to);
            }
            if rb.contains(x, y) {
                return b.drag(rb, (x, y), to);
            }
        }
        false
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn neighboring_panes_keep_identity_when_swapped() {
        let mut t = Split::Leaf(7);
        t.split(7, 8, false);
        t.split(8, 9, true);
        let r = Rect {
            x: 0,
            y: 30,
            w: 745,
            h: 405,
        };
        assert_eq!(t.neighbor(r, 9, -1, 0), Some(7));
        assert_eq!(t.neighbor(r, 8, 0, 1), Some(9));
        t.swap(7, 9);
        assert_eq!(t.neighbor(r, 8, 0, 1), Some(7));
        assert_eq!(t.neighbor(r, 7, 1, 0), None);
    }
    #[test]
    fn resize_and_even_thirds() {
        let mut tree = Split::Leaf(1);
        tree.split(1, 2, false);
        tree.split(2, 3, false);
        let r = Rect {
            w: 900,
            h: 600,
            ..Rect::default()
        };
        tree.equalize();
        tree.layout(r, &mut |_, v| assert_eq!(v.w, 300));
        assert!(tree.resize(r, 3, false, -20));
        assert!(!tree.resize(r, 3, true, -20));
        tree.layout(r, &mut |id, v| {
            assert_eq!(v.w, [300, 280, 320][id as usize - 1])
        });
    }
    #[test]
    fn nested_split_closes_cleanly() {
        let mut tree = Split::Leaf(1);
        tree.split(1, 2, false);
        tree.split(2, 3, true);
        let r = Rect {
            x: 0,
            y: 0,
            w: 800,
            h: 600,
        };
        assert!(tree.drag(r, (400, 50), (560, 50)));
        let mut areas = vec![];
        tree.layout(r, &mut |i, r| areas.push((i, r.w, r.h)));
        assert_eq!(areas, [(1, 560, 600), (2, 240, 300), (3, 240, 300)]);
        tree.remove(2);
        tree.remove(1);
        tree.layout(r, &mut |i, r| assert_eq!((i, r.w, r.h), (3, 800, 600)));
    }
}
