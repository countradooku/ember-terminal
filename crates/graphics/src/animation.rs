//! Materialize frames once at upload time. A tick swaps references, never pixel buffers.
use super::*;
use std::time::{Duration, Instant};
const MISSING: &str = "ENOENT:image or frame not found";
const BAD: &str = "EINVAL:invalid frame operation";
const FULL: &str = "ENOSPC:animation limit";
const MAX_FRAMES: usize = 256;
type Status = std::result::Result<(), &'static str>;

#[derive(Debug)]
struct Frame {
    image: Arc<Image>,
    gap: u32,
}
#[derive(Debug)]
pub(super) struct Picture {
    pub id: u32,
    pub number: u32,
    frames: Vec<Frame>,
    index: usize,
    state: u32,
    loops: u32,
    completed: u32,
    shown: Option<Instant>,
}
impl Picture {
    pub(super) fn new(p: &Params, image: Arc<Image>) -> Self {
        Self {
            id: p.id,
            number: p.number,
            frames: vec![Frame { image, gap: 0 }],
            index: 0,
            state: 1,
            loops: 0,
            completed: 0,
            shown: None,
        }
    }
    pub(super) fn current(&self) -> &Arc<Image> {
        &self.frames[self.index].image
    }
    pub(super) fn bytes(&self) -> usize {
        self.current().rgba.len() * self.frames.len()
    }
    fn frame(&self, n: u32) -> std::result::Result<usize, &'static str> {
        if n == 0 || n as usize > self.frames.len() {
            Err(MISSING)
        } else {
            Ok(n as usize - 1)
        }
    }
    fn control(&mut self, p: &Params) -> Status {
        if p.w > 3 {
            return Err(BAD);
        }
        let gap = if p.z != 0 {
            Some(self.frame(p.rows)?)
        } else {
            None
        };
        if p.cols != 0 {
            self.index = self.frame(p.cols)?;
            self.shown = None
        }
        if let Some(i) = gap {
            self.frames[i].gap = p.z.max(0) as u32;
        }
        if p.h != 0 {
            self.loops = p.h - 1
        }
        if p.w != 0 {
            if p.w == 1 || self.state == 1 {
                self.shown = None;
                self.completed = 0
            }
            self.state = p.w
        }
        Ok(())
    }
    fn advance(&mut self, now: Instant) -> Option<Instant> {
        if self.state == 1 || self.frames.len() < 2 {
            return None;
        }
        // Never spin on zero-duration cycles or try to catch up a hidden tab.
        for _ in 0..=self.frames.len() {
            let gap = self.frames[self.index].gap;
            if gap != 0 {
                let due = *self.shown.get_or_insert(now) + Duration::from_millis(gap as u64);
                if due > now {
                    return Some(due);
                }
            }
            if self.index + 1 == self.frames.len() {
                if self.state == 2 {
                    return None;
                }
                if self.loops != 0 {
                    self.completed += 1;
                    if self.completed >= self.loops {
                        self.state = 1;
                        return None;
                    }
                }
                self.index = 0;
            } else {
                self.index += 1
            }
            self.shown = Some(now)
        }
        None
    }
    fn upload(&mut self, p: &Params, src: Arc<Image>, space: usize) -> Status {
        let root = self.current();
        let (w, h) = (root.width, root.height);
        if p.dx > 1 || !fits(p.x, p.y, src.width, src.height, root) {
            return Err(BAD);
        }
        let edit = if p.rows != 0 {
            Some(self.frame(p.rows)?)
        } else {
            None
        };
        if edit.is_none() && (self.frames.len() >= MAX_FRAMES || space < root.rgba.len()) {
            return Err(FULL);
        }
        let base = if edit.is_some() || p.cols == 0 {
            edit
        } else {
            Some(self.frame(p.cols)?)
        };
        let image =
            if src.width == w && src.height == h && (p.dx == 1 || (base.is_none() && p.dy == 0)) {
                src
            } else {
                let mut canvas = match base {
                    Some(i) => self.frames[i].image.rgba.clone(),
                    None => p.dy.to_be_bytes().repeat(w as usize * h as usize),
                };
                blit(
                    &mut canvas,
                    w,
                    (p.x, p.y),
                    &src,
                    (0, 0),
                    (src.width, src.height),
                    p.dx == 1,
                );
                Image::new(w, h, canvas).map_err(|_| FULL)?
            };
        if let Some(i) = edit {
            self.frames[i].image = image;
            if p.z != 0 {
                self.frames[i].gap = p.z.max(0) as u32
            }
        } else {
            let gap = if p.z == 0 { 40 } else { p.z.max(0) as u32 };
            self.frames.push(Frame { image, gap });
        }
        Ok(())
    }
    fn compose(&mut self, p: &Params) -> Status {
        let from = self.frame(p.rows)?;
        let to = self.frame(p.cols)?;
        let src = &self.frames[from].image;
        let (w, h) = (
            if p.width == 0 { src.width } else { p.width },
            if p.height == 0 { src.height } else { p.height },
        );
        if !fits(p.dx, p.dy, w, h, src)
            || !fits(p.x, p.y, w, h, src)
            || (from == to && p.x.abs_diff(p.dx) < w && p.y.abs_diff(p.dy) < h)
        {
            return Err(BAD);
        }
        let mut dst = self.frames[to].image.rgba.clone();
        blit(
            &mut dst,
            src.width,
            (p.x, p.y),
            src,
            (p.dx, p.dy),
            (w, h),
            p.stay,
        );
        self.frames[to].image = Image::new(src.width, src.height, dst).map_err(|_| FULL)?;
        Ok(())
    }
    fn refresh(&self, placements: &mut [Placement]) {
        for v in placements.iter_mut().filter(|v| v.id == self.id) {
            v.image = self.current().clone()
        }
    }
}
fn fits(x: u32, y: u32, w: u32, h: u32, im: &Image) -> bool {
    w <= im.width && h <= im.height && x <= im.width - w && y <= im.height - h
}
fn blit(
    dst: &mut [u8],
    stride: u32,
    (x, y): (u32, u32),
    src: &Image,
    (sx, sy): (u32, u32),
    (w, h): (u32, u32),
    replace: bool,
) {
    let n = w as usize * 4;
    for row in 0..h {
        let d = (((y + row) * stride + x) * 4) as usize;
        let s = (((sy + row) * src.width + sx) * 4) as usize;
        let line = &mut dst[d..d + n];
        let data = &src.rgba[s..s + n];
        if replace {
            line.copy_from_slice(data);
            continue;
        }
        for (d, s) in line
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(data.as_chunks::<4>().0)
        {
            match s[3] {
                0 => continue,
                255 => d.copy_from_slice(s),
                a => {
                    // Source-over, with unassociated RGBA on both sides.
                    let fg = u32::from(a) * 255;
                    let bg = u32::from(d[3]) * (255 - u32::from(a));
                    let alpha = fg + bg;
                    for k in 0..3 {
                        d[k] = ((u32::from(s[k]) * fg + u32::from(d[k]) * bg + alpha / 2) / alpha)
                            as u8;
                    }
                    d[3] = ((alpha + 127) / 255) as u8;
                }
            }
        }
    }
}
impl Store {
    pub fn advance(&mut self, now: Instant) -> Option<Instant> {
        if self.placements.is_empty() {
            return None;
        }
        let mut next = None;
        for pic in &mut self.images {
            if pic.state == 1 || !self.placements.iter().any(|v| v.id == pic.id) {
                continue;
            }
            let before = pic.index;
            if let Some(at) = pic.advance(now) {
                next = Some(next.map_or(at, |n: Instant| n.min(at)));
            }
            if pic.index != before {
                pic.refresh(&mut self.placements)
            }
        }
        next
    }
    pub(super) fn animate(&mut self, p: &mut Params, data: Option<Arc<Image>>) -> Effect {
        let space = self.budget().saturating_sub(self.usage().1);
        let Some(pic) = self.images.iter_mut().rev().find(|pic| {
            if p.number != 0 {
                pic.number == p.number
            } else {
                pic.id == p.id
            }
        }) else {
            return p.reply(MISSING);
        };
        p.id = pic.id;
        if pic.current().indexed || data.as_ref().is_some_and(|im| im.indexed) {
            return p.reply("ENOTSUP:indexed animation");
        }
        let key = pic.current().key;
        let result = match data {
            Some(image) => pic.upload(p, image, space),
            None if p.action == b'c' => pic.compose(p),
            None => pic.control(p),
        };
        if key != pic.current().key {
            pic.refresh(&mut self.placements)
        }
        if let Err(error) = result {
            return p.reply(error);
        }
        // Successful playback controls are silent. Frame uploads and edits
        // identify the resulting frame so clients can address it later.
        if p.action == b'a' {
            return Effect::default();
        }
        if p.action == b'f' && p.rows == 0 {
            p.rows = pic.frames.len() as u32;
        }
        p.reply("OK")
    }
    pub(super) fn delete_frame(&mut self, id: u32, n: u32, free: bool) {
        let Some(i) = self.images.iter().position(|v| v.id == id) else {
            return;
        };
        let pic = &mut self.images[i];
        let pos = if n == 0 {
            pic.index
        } else if let Ok(index) = pic.frame(n) {
            index
        } else {
            return;
        };
        if pic.frames.len() == 1 {
            if free {
                self.images.remove(i);
                self.placements.retain(|v| v.id != id);
                self.prune()
            }
            return;
        }
        pic.frames.remove(pos);
        if pos < pic.index || pic.index == pic.frames.len() {
            pic.index -= 1
        }
        pic.shown = None;
        pic.refresh(&mut self.placements);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cmd(g: &mut Graphics, s: &str) -> String {
        g.process(0, s.as_bytes(), (0, 0)).reply.unwrap_or_default()
    }
    fn setup() -> Graphics {
        let mut g = Graphics::default();
        assert!(cmd(&mut g, "Ga=T,I=12,s=2,v=1,f=24;/wAAAP8A").contains("OK"));
        g
    }
    fn pixels(g: &Graphics) -> &[u8] {
        &g.active.placements[0].image.rgba
    }
    #[test]
    fn delta_alpha_chunks_and_edit() {
        let mut g = setup();
        assert_eq!(cmd(&mut g, "Ga=f,I=12,c=1,x=1,s=1,v=1,m=1;AAD/"), "");
        assert!(cmd(&mut g, "Ga=f,m=0;gA==").contains("i=1,I=12,r=2;OK"));
        assert_eq!(g.active.usage(), (1, 16));
        assert_eq!(cmd(&mut g, "Ga=a,i=1,c=2"), "");
        assert_eq!(pixels(&g), [255, 0, 0, 255, 0, 127, 128, 255]);
        assert!(cmd(&mut g, "Ga=f,i=1,r=2,s=1,v=1,X=1;AAAAAA==").contains("i=1,r=2;OK"));
        assert_eq!(&pixels(&g)[..4], [0; 4]);
        cmd(&mut g, "Ga=a,i=1,c=1");
        assert_eq!(&pixels(&g)[..4], [255, 0, 0, 255]);
        cmd(&mut g, "Ga=f,i=1,s=1,v=1,Y=4294967295;AAAAAA==");
        cmd(&mut g, "Ga=a,i=1,c=3");
        assert_eq!(pixels(&g), [255; 8]);
    }
    #[test]
    fn compose_errors_do_not_modify_frames() {
        let mut g = setup();
        let before = pixels(&g).to_vec();
        for arg in [
            "a=c,r=1,c=1",
            "a=c,r=1,c=1,X=4294967295,w=1",
            "a=a,s=99",
            "a=f,x=2,s=1,v=1;AAAAAA==",
        ] {
            assert!(cmd(&mut g, &format!("Gi=1,{arg}")).contains("EINVAL"));
        }
        assert!(cmd(&mut g, "Ga=c,i=1,r=8,c=1").contains("ENOENT"));
        assert_eq!(pixels(&g), before);
        assert!(cmd(&mut g, "Ga=c,i=1,r=1,c=1,x=1,w=1").contains("OK"));
        assert_eq!(&pixels(&g)[4..], &before[..4]);
    }
    #[test]
    fn loop_timing_stopping_and_deletion() {
        let mut g = setup();
        let t = Instant::now();
        let after = |ms| t + Duration::from_millis(ms);
        cmd(&mut g, "Ga=f,i=1,s=2,v=1,f=24,z=60;AAAAAAAA");
        cmd(&mut g, "Ga=a,i=1,s=3,v=3,r=1,z=20");
        for (now, due, red) in [
            (0, 20, 255),
            (19, 20, 255),
            (20, 80, 0),
            (80, 100, 255),
            (100, 160, 0),
        ] {
            assert_eq!(g.active.advance(after(now)), Some(after(due)));
            assert_eq!(pixels(&g)[0], red);
        }
        assert_eq!(g.active.advance(after(160)), None);
        cmd(&mut g, "Ga=a,i=1,s=1,c=1");
        assert_eq!(g.active.advance(after(800)), None);
        cmd(&mut g, "Ga=d,i=1,d=f,r=1");
        assert_eq!(g.active.usage(), (1, 8));
        assert_eq!(pixels(&g)[0], 0);
        cmd(&mut g, "Ga=d,i=1,d=F,r=1");
        assert_eq!(g.active.usage(), (0, 0));
        assert!(g.active.placements.is_empty());
    }
    #[test]
    fn load_wait_resume_gapless_and_frame_cap() {
        let mut g = setup();
        let now = Instant::now();
        cmd(&mut g, "Ga=a,i=1,s=2");
        cmd(&mut g, "Ga=f,i=1,s=1,v=1,z=-1;AAAAAA==");
        assert_eq!(g.active.advance(now), None);
        assert_eq!(pixels(&g), [0; 8]);
        cmd(&mut g, "Ga=f,i=1,s=1,v=1;/////w==");
        assert_eq!(g.active.advance(now), Some(now + Duration::from_millis(40)));
        assert_eq!(&pixels(&g)[..4], [255; 4]);
        cmd(&mut g, "Ga=a,i=1,s=3,r=3,z=-1");
        assert_eq!(g.active.advance(now), None);
        for _ in 3..MAX_FRAMES {
            assert!(cmd(&mut g, "Ga=f,i=1,s=1,v=1;AAAAAA==").contains("OK"))
        }
        assert!(cmd(&mut g, "Ga=f,i=1,s=1,v=1;AAAAAA==").contains("ENOSPC"));
        cmd(&mut g, "Ga=T,i=1,s=1,v=1;AAAAAA==");
        assert_eq!(g.active.usage(), (1, 4));
    }
}
