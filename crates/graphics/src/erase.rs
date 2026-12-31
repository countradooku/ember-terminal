//! Sixel erasures are cell-aligned scissor cuts. The original bitmap and
//! texture stay shared, including on scroll and reflow.
use super::Store;
type Box2d = [i32; 4];

impl Store {
    pub fn erase_display(&mut self, line: i32, col: i32, above: bool) {
        if self.placements.is_empty() {
            return;
        }
        self.placements.retain(|p| {
            if p.sixel.is_some() || !p.fixed() {
                return true;
            }
            if above {
                p.row > line || p.row + p.rows <= 0
            } else {
                p.row + p.rows <= line
            }
        });
        if above {
            self.erase_sixel([0, 0, i32::MAX, line]);
            self.erase_sixel([0, line, col + 1, line + 1]);
        } else {
            self.erase_sixel([col, line, i32::MAX, line + 1]);
            self.erase_sixel([0, line + 1, i32::MAX, i32::MAX]);
        }
        self.prune()
    }

    pub fn erase_sixel(&mut self, [x, y, r, b]: Box2d) {
        if self.placements.is_empty() || x >= r || y >= b {
            return;
        }
        self.placements.retain_mut(|p| {
            if p.sixel.is_none()
                || p.col >= r
                || p.row >= b
                || p.col + p.cols <= x
                || p.row + p.rows <= y
            {
                return true;
            }
            let full = [[0, 0, p.cols, p.rows]];
            let mut keep = Vec::new();
            for &[left, top, right, bottom] in p.regions.as_deref().unwrap_or(&full) {
                let x0 = left.max(x.saturating_sub(p.col));
                let y0 = top.max(y.saturating_sub(p.row));
                let x1 = right.min(r.saturating_sub(p.col));
                let y1 = bottom.min(b.saturating_sub(p.row));
                if x0 >= x1 || y0 >= y1 {
                    keep.push([left, top, right, bottom]);
                } else {
                    if y0 > top {
                        keep.push([left, top, right, y0]);
                    }
                    if y1 < bottom {
                        keep.push([left, y1, right, bottom]);
                    }
                    if x0 > left {
                        keep.push([left, y0, x0, y1]);
                    }
                    if x1 < right {
                        keep.push([x1, y0, right, y1]);
                    }
                }
                // A checkerboard of arbitrary cuts must not generate an
                // unbounded number of Vulkan scissor changes.
                if keep.len() > 128 {
                    return false;
                }
            }
            if keep.is_empty() {
                return false;
            }
            p.regions = Some(keep.into());
            true
        });
    }
}
#[cfg(test)]
mod tests {
    use crate::Graphics;
    #[test]
    fn cut_uses_one_bitmap_and_clips_only_requested_cells() {
        let mut g = Graphics::default();
        g.configure(8, 12, true);
        g.process(2, br#""1;1;80;60#2!80~"#, (3, 4));
        let before = g.active.usage();
        assert_eq!(before, (1, 80 * 60 * 4));
        g.active.erase_sixel([6, 5, 9, 7]);
        g.active.erase_sixel([7, 6, 11, 8]);
        g.active.scroll(0, 20, -2, 100);
        assert_eq!(g.active.usage(), before);
        let p = &g.active.placements[0];
        assert_eq!((p.col, p.row), (3, 2));
        for y in 0..5 {
            for x in 0..10 {
                let hits = p
                    .regions
                    .as_ref()
                    .unwrap()
                    .iter()
                    .filter(|&&[a, b, c, d]| (a..c).contains(&x) && (b..d).contains(&y))
                    .count();
                let cut = ((3..6).contains(&x) && (1..3).contains(&y))
                    || ((4..8).contains(&x) && (2..4).contains(&y));
                assert_eq!(hits, usize::from(!cut));
            }
        }
        g.active.erase_display(4, 4, true);
        g.active.erase_display(4, 5, false);
        assert_eq!(g.active.usage(), (0, 0));
    }
    #[test]
    fn register_and_geometry_settings_limit_decoding_and_reset() {
        let mut g = Graphics::default();
        g.configure(10, 20, true);
        assert_eq!(g.graphics_attribute(1, 3, [4, 0], 80, 24), "\x1b[?1;0;4S");
        assert_eq!(g.graphics_attribute(1, 3, [1025, 0], 80, 24), "\x1b[?1;3S");
        assert_eq!(g.attribute(1, 1, 80, 24), "\x1b[?1;0;4S");
        g.process(2, b"#4~", (0, 0));
        assert!(g.active.placements.is_empty());
        g.graphics_attribute(1, 2, [0, 0], 80, 24);
        assert_eq!(g.graphics_attribute(2, 3, [8, 6], 80, 24), "\x1b[?2;0;8;6S");
        g.process(2, b"#4!9~", (0, 0));
        assert!(g.active.placements.is_empty());
        g.process(2, b"#4!8~", (0, 0));
        assert_eq!(g.active.placements.len(), 1);
        assert_eq!(
            g.graphics_attribute(2, 2, [0, 0], 80, 24),
            "\x1b[?2;0;800;480S"
        );
        g.process(2, b"#4!9~", (0, 0));
        assert_eq!(g.active.placements.len(), 2);
    }
    #[test]
    fn spatial_delete_follows_parent_after_scrolling() {
        let mut g = Graphics::default();
        let at = (3, 8);
        g.process(0, b"Ga=T,i=1,p=1,s=1,v=1,f=24;AAAA", at);
        g.process(
            0,
            b"Ga=T,i=2,p=1,P=1,H=3,V=-1,c=2,r=2,s=1,v=1,f=24,z=12;AAAA",
            at,
        );
        g.process(0, b"Ga=T,i=3,p=1,P=2,H=3,s=1,v=1,f=24;AAAA", at);
        g.active.scroll(0, 20, -2, 100);
        assert_eq!(g.active.placements.len(), 3);
        g.process(0, b"Ga=d,d=Q,x=7,y=6,z=10", at);
        assert_eq!(g.active.placements.len(), 3);
        g.process(0, b"Ga=d,d=Q,x=7,y=6,z=12", at);
        assert_eq!(g.active.usage(), (1, 4));
        assert_eq!(g.active.placements[0].id, 1);
    }
}
