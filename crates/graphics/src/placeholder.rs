//! Kitty Unicode placeholders. See https://sw.kovidgoyal.net/kitty/graphics-protocol/#unicode-placeholders
use super::Placement;
use std::collections::HashMap;

// Numeric protocol indices in rowcolumn-diacritics.txt order.
const MARKS: [u32; 297] = [
    0x305, 0x30d, 0x30e, 0x310, 0x312, 0x33d, 0x33e, 0x33f, 0x346, 0x34a, 0x34b, 0x34c, 0x350,
    0x351, 0x352, 0x357, 0x35b, 0x363, 0x364, 0x365, 0x366, 0x367, 0x368, 0x369, 0x36a, 0x36b,
    0x36c, 0x36d, 0x36e, 0x36f, 0x483, 0x484, 0x485, 0x486, 0x487, 0x592, 0x593, 0x594, 0x595,
    0x597, 0x598, 0x599, 0x59c, 0x59d, 0x59e, 0x59f, 0x5a0, 0x5a1, 0x5a8, 0x5a9, 0x5ab, 0x5ac,
    0x5af, 0x5c4, 0x610, 0x611, 0x612, 0x613, 0x614, 0x615, 0x616, 0x617, 0x657, 0x658, 0x659,
    0x65a, 0x65b, 0x65d, 0x65e, 0x6d6, 0x6d7, 0x6d8, 0x6d9, 0x6da, 0x6db, 0x6dc, 0x6df, 0x6e0,
    0x6e1, 0x6e2, 0x6e4, 0x6e7, 0x6e8, 0x6eb, 0x6ec, 0x730, 0x732, 0x733, 0x735, 0x736, 0x73a,
    0x73d, 0x73f, 0x740, 0x741, 0x743, 0x745, 0x747, 0x749, 0x74a, 0x7eb, 0x7ec, 0x7ed, 0x7ee,
    0x7ef, 0x7f0, 0x7f1, 0x7f3, 0x816, 0x817, 0x818, 0x819, 0x81b, 0x81c, 0x81d, 0x81e, 0x81f,
    0x820, 0x821, 0x822, 0x823, 0x825, 0x826, 0x827, 0x829, 0x82a, 0x82b, 0x82c, 0x82d, 0x951,
    0x953, 0x954, 0xf82, 0xf83, 0xf86, 0xf87, 0x135d, 0x135e, 0x135f, 0x17dd, 0x193a, 0x1a17,
    0x1a75, 0x1a76, 0x1a77, 0x1a78, 0x1a79, 0x1a7a, 0x1a7b, 0x1a7c, 0x1b6b, 0x1b6d, 0x1b6e, 0x1b6f,
    0x1b70, 0x1b71, 0x1b72, 0x1b73, 0x1cd0, 0x1cd1, 0x1cd2, 0x1cda, 0x1cdb, 0x1ce0, 0x1dc0, 0x1dc1,
    0x1dc3, 0x1dc4, 0x1dc5, 0x1dc6, 0x1dc7, 0x1dc8, 0x1dc9, 0x1dcb, 0x1dcc, 0x1dd1, 0x1dd2, 0x1dd3,
    0x1dd4, 0x1dd5, 0x1dd6, 0x1dd7, 0x1dd8, 0x1dd9, 0x1dda, 0x1ddb, 0x1ddc, 0x1ddd, 0x1dde, 0x1ddf,
    0x1de0, 0x1de1, 0x1de2, 0x1de3, 0x1de4, 0x1de5, 0x1de6, 0x1dfe, 0x20d0, 0x20d1, 0x20d4, 0x20d5,
    0x20d6, 0x20d7, 0x20db, 0x20dc, 0x20e1, 0x20e7, 0x20e9, 0x20f0, 0x2cef, 0x2cf0, 0x2cf1, 0x2de0,
    0x2de1, 0x2de2, 0x2de3, 0x2de4, 0x2de5, 0x2de6, 0x2de7, 0x2de8, 0x2de9, 0x2dea, 0x2deb, 0x2dec,
    0x2ded, 0x2dee, 0x2def, 0x2df0, 0x2df1, 0x2df2, 0x2df3, 0x2df4, 0x2df5, 0x2df6, 0x2df7, 0x2df8,
    0x2df9, 0x2dfa, 0x2dfb, 0x2dfc, 0x2dfd, 0x2dfe, 0x2dff, 0xa66f, 0xa67c, 0xa67d, 0xa6f0, 0xa6f1,
    0xa8e0, 0xa8e1, 0xa8e2, 0xa8e3, 0xa8e4, 0xa8e5, 0xa8e6, 0xa8e7, 0xa8e8, 0xa8e9, 0xa8ea, 0xa8eb,
    0xa8ec, 0xa8ed, 0xa8ee, 0xa8ef, 0xa8f0, 0xa8f1, 0xaab0, 0xaab2, 0xaab3, 0xaab7, 0xaab8, 0xaabe,
    0xaabf, 0xaac1, 0xfe20, 0xfe21, 0xfe22, 0xfe23, 0xfe24, 0xfe25, 0xfe26, 0x10a0f, 0x10a38,
    0x1d185, 0x1d186, 0x1d187, 0x1d188, 0x1d189, 0x1d1aa, 0x1d1ab, 0x1d1ac, 0x1d1ad, 0x1d242,
    0x1d243, 0x1d244,
];

#[derive(Default, Debug, Clone, Copy)]
pub(super) enum Anchor {
    #[default]
    Fixed,
    Virtual,
    Parent(u64, i32, i32),
}
#[derive(Debug)]
pub struct Marker<'a> {
    pub col: i32,
    pub row: i32,
    pub color: u32,
    pub underline: u32,
    pub marks: &'a [char],
}

#[derive(Default, Clone, Copy)]
struct Position {
    x: i32,
    y: i32,
    id: u32,
    placement: u32,
    col: i32,
    row: i32,
}
impl Marker<'_> {
    fn decode(&self, prev: Option<Position>) -> Option<Position> {
        let mut v = [0; 3];
        for (c, n) in self.marks.iter().zip(&mut v) {
            *n = MARKS.binary_search(&(*c as u32)).ok()? as i32;
        }
        let [mut y, mut x, mut high] = v;
        if high > 255 {
            return None;
        }
        if let Some(p) = prev.filter(|p| {
            p.row == self.row
                && p.col + 1 == self.col
                && p.id & 0x00ff_ffff == self.color
                && p.placement == self.underline
        }) {
            if self.marks.is_empty() {
                y = p.y
            }
            if y == p.y {
                if self.marks.len() < 2 {
                    x = p.x + 1
                }
                if x == p.x + 1 && self.marks.len() < 3 {
                    high = (p.id >> 24) as i32
                }
            }
        }
        Some(Position {
            x,
            y,
            id: self.color | ((high as u32) << 24),
            placement: self.underline,
            col: self.col,
            row: self.row,
        })
    }
}

pub(super) fn origin(
    index: usize,
    items: &[Placement],
    origins: &mut [Option<(i32, i32)>],
    depth: usize,
) -> Option<(i32, i32)> {
    if depth > items.len() {
        return None;
    }
    if let Some(found) = origins[index] {
        return Some(found);
    }
    let Anchor::Parent(key, x, y) = items[index].anchor else {
        return None;
    };
    let parent = items.iter().position(|p| p.key == key)?;
    let (a, b) = origin(parent, items, origins, depth + 1)?;
    let at = (a.checked_add(x)?, b.checked_add(y)?);
    origins[index] = Some(at);
    Some(at)
}

// Build a frame outside the PTY lock. Merge adjacent placeholder cells horizontally,
// then join equal spans vertically. A complete image normally needs one draw.
pub fn resolve<'a>(
    items: Vec<Placement>,
    markers: impl Iterator<Item = Marker<'a>>,
) -> Vec<Placement> {
    if items.iter().all(Placement::fixed) {
        return items;
    }
    let mut virtuals = HashMap::new();
    let mut origins = vec![None; items.len()];
    for (i, p) in items.iter().enumerate() {
        match p.anchor {
            Anchor::Virtual => {
                virtuals.insert((p.id, p.placement), i);
                virtuals.insert((p.id, 0), i);
            }
            Anchor::Fixed => origins[i] = Some((p.col, p.row)),
            _ => {}
        }
    }
    let mut output: Vec<Placement> = Vec::new();
    if !virtuals.is_empty() {
        let mut prev = None;
        let mut spans: Vec<(usize, i32, i32, [i32; 4])> = Vec::new();
        for marker in markers {
            prev = marker.decode(prev);
            let Some(pos) = prev else { continue };
            let Some(&i) = virtuals.get(&(pos.id, pos.placement)) else {
                continue;
            };
            if pos.x >= items[i].cols || pos.y >= items[i].rows {
                continue;
            }
            let (left, top) = (pos.col - pos.x, pos.row - pos.y);
            let at = origins[i].get_or_insert((pos.col, pos.row));
            at.0 = at.0.min(pos.col);
            at.1 = at.1.min(pos.row);
            if let Some((j, l, t, clip)) = spans.last_mut()
                && (*j, *l, *t) == (i, left, top)
                && clip[1] == pos.row
                && clip[2] == pos.col
            {
                clip[2] += 1;
                continue;
            }
            // Bound pathological checkerboards without limiting image pixel dimensions.
            if spans.len() == 2048 {
                break;
            }
            spans.push((i, left, top, [pos.col, pos.row, pos.col + 1, pos.row + 1]));
        }
        let mut runs: HashMap<_, usize> = HashMap::new();
        for (i, col, row, clip) in spans {
            let key = (i, col, row, clip[0], clip[2]);
            if let Some(p) = runs.get(&key).and_then(|&idx| output.get_mut(idx))
                && let Some(bounds) = &mut p.clip
                && bounds[3] == clip[1]
            {
                bounds[3] = clip[3];
                continue;
            }
            runs.insert(key, output.len());
            output.push(Placement {
                col,
                row,
                clip: Some(clip),
                ..items[i].clone()
            })
        }
    }
    for (i, p) in items.iter().enumerate() {
        if !matches!(p.anchor, Anchor::Virtual)
            && let Some((col, row)) = origin(i, &items, &mut origins, 0)
        {
            output.push(Placement {
                col,
                row,
                ..p.clone()
            })
        }
    }
    output.sort_by_key(|p| (p.z, p.id));
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Graphics;
    #[test]
    fn inherit_and_merge_high_id() {
        let mut g = Graphics::default();
        let e = g.process(
            0,
            b"Ga=T,U=1,i=33554474,p=3,c=3,r=2,s=1,v=1,f=24;AAAA",
            (9, 9),
        );
        assert_eq!((e.right, e.down), (0, 0));
        assert!(resolve(g.active.placements.clone(), std::iter::empty()).is_empty());
        g.active.scroll(0, 20, -20, 0);
        g.active.erase(0, 99);
        g.process(0, b"Ga=d,d=A", (0, 0));
        g.swap(true);
        assert!(g.active.placements.is_empty());
        g.swap(false);
        let grid = [
            &['\u{305}', '\u{305}', '\u{30e}'][..],
            &[],
            &['\u{305}'],
            &['\u{30d}', '\u{305}', '\u{30e}'],
            &['\u{30d}', '\u{30d}'],
            &[],
        ];
        let visible = resolve(
            g.active.placements.clone(),
            grid.into_iter().enumerate().map(|(i, marks)| Marker {
                row: -2 + i as i32 / 3,
                col: 5 + i as i32 % 3,
                color: 42,
                underline: 3,
                marks,
            }),
        );
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].clip, Some([5, -2, 8, 0]));
        assert_eq!(visible[0].size(8, 16), (24, 24));
        g.process(0, b"Ga=d,d=I,i=33554474,p=3", (0, 0));
        assert!(g.active.placements.is_empty());
    }
    #[test]
    fn parent_chain_moves_and_drops_together() {
        let mut g = Graphics::default();
        let at = (4, 6);
        g.process(0, b"Ga=T,i=1,p=1,s=1,v=1,f=24;AAAA", at);
        for i in 2..12 {
            let command = format!(
                "Ga=T,i={i},p=1,P={},Q=1,H=-1,V=1,c=2,r=2,s=1,v=1,f=24;AAAA",
                i - 1
            );
            let e = g.process(0, command.as_bytes(), at);
            assert_eq!((e.right, e.down), (0, 0));
            assert!(e.reply.unwrap().contains(";OK"));
        }
        for (command, error) in [
            ("Ga=p,i=1,p=1,P=11", "ECYCLE"),
            ("Ga=p,i=1,p=1,P=34", "ENOPARENT"),
            ("Ga=p,i=1,p=1,P=2,U=1", "EINVAL"),
        ] {
            assert!(
                g.process(0, command.as_bytes(), at)
                    .reply
                    .unwrap()
                    .contains(error)
            );
        }
        g.active.scroll(0, 30, -1, 50);
        let frame = resolve(g.active.placements.clone(), std::iter::empty());
        assert_eq!((frame[10].col, frame[10].row), (-6, 15));
        g.process(0, b"Ga=d,d=I,i=1", at);
        assert!(g.active.placements.is_empty() && g.active.images.is_empty());
    }
    #[test]
    fn feature_probes_preserve_incomplete_upload() {
        let mut g = Graphics::default();
        let at = (0, 0);
        g.process(0, b"Ga=T,i=2,s=2,v=1,f=24,m=1;AQID", at);
        assert_eq!(
            g.process(0, b"Ga=q,i=31,e=T,C=1,U=1", at).reply.unwrap(),
            "\x1b_Gi=31,e=T,C=1,U=1;OK\x1b\\"
        );
        assert_eq!(
            g.process(0, b"Ga=q,i=32,e=f", at).reply.unwrap(),
            "\x1b_Gi=32,e=f;OK\x1b\\"
        );
        g.process(0, b"Gm=0;BAUG", at);
        assert_eq!(
            g.active.placements[0].image.rgba,
            [1, 2, 3, 255, 4, 5, 6, 255]
        );
    }
}
