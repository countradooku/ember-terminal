#![forbid(unsafe_code)]
//! Rasterize a shaped COLR glyph into a single bounded terminal cell sprite.
//! Fonts come from the user's system font database, never from the PTY.
use sk::{FillRule, Mask, Path, PathBuilder, Pixmap, Point, Transform};
use tiny_skia as sk;
use ttf::colr::{self, Painter};
use ttf_parser as ttf;

const MAX_DEPTH: usize = 16;
const MAX_SIDE: u32 = 256;

/// Return straight RGBA for the renderer. If a sequence has no matching glyph,
/// leave fallback and missing-glyph policy to the normal font shaper.
pub fn render(data: &[u8], index: u32, text: &str, w: u32, h: u32) -> Option<Vec<u8>> {
    if text.is_empty()
        || text.len() > 68
        || !(1..=MAX_SIDE).contains(&w)
        || !(1..=MAX_SIDE).contains(&h)
    {
        return None;
    }
    let face = ttf::Face::parse(data, index).ok()?;
    face.tables().colr?;
    let font = rustybuzz::Face::from_slice(data, index)?;
    let mut buffer = rustybuzz::UnicodeBuffer::new();
    buffer.push_str(text);
    buffer.guess_segment_properties();
    let shaped = rustybuzz::shape(&font, &[], buffer);
    let mut glyphs = shaped
        .glyph_infos()
        .iter()
        .zip(shaped.glyph_positions())
        .filter(|(_, pos)| pos.x_advance != 0);
    let (info, _) = glyphs.next()?;
    let id = ttf::GlyphId(info.glyph_id.try_into().ok()?);
    if id.0 == 0 || glyphs.next().is_some() || !face.is_color_glyph(id) {
        return None;
    }
    let advance = face.glyph_hor_advance(id)? as f32;
    let top = face.ascender() as f32;
    let height = top - face.descender() as f32;
    if advance <= 0. || height <= 0. {
        return None;
    }
    let sample = if w.max(h) <= 48 { 2 } else { 1 };
    let (width, height_px) = (w * sample, h * sample);
    let (pw, ph) = (width as f32, height_px as f32);
    let scale = (pw / advance).min(ph / height);
    let mut painter = Canvas {
        face: &face,
        pixels: Pixmap::new(width, height_px)?,
        transform: Transform::from_row(
            scale,
            0.,
            0.,
            -scale,
            (pw - advance * scale) * 0.5,
            (ph - height * scale) * 0.5 + top * scale,
        ),
        outline: None,
        clips: vec![],
        transforms: vec![],
        layers: vec![],
        limit: 2048,
        failed: false,
    };
    face.paint_color_glyph(id, 0, ttf::RgbaColor::new(255, 255, 255, 255), &mut painter)?;
    if painter.failed
        || !painter.layers.is_empty()
        || !painter.clips.is_empty()
        || !painter.transforms.is_empty()
        || !painter.pixels.pixels().iter().any(|p| p.alpha() > 0)
    {
        return None;
    }
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    let src = painter.pixels.data();
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0_u32; 4];
            for dy in 0..sample {
                for dx in 0..sample {
                    let i = (((y * sample + dy) * width + x * sample + dx) * 4) as usize;
                    for k in 0..4 {
                        sum[k] += u32::from(src[i + k])
                    }
                }
            }
            let a = sum[3];
            for &v in &sum[..3] {
                out.push(((v * 255 + a / 2) / a.max(1)).min(255) as u8)
            }
            out.push(((a + sample * sample / 2) / (sample * sample)) as u8);
        }
    }
    Some(out)
}

#[derive(Default)]
struct Outline(PathBuilder);
impl ttf::OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, y)
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, y)
    }
    fn quad_to(&mut self, x: f32, y: f32, a: f32, b: f32) {
        self.0.quad_to(x, y, a, b)
    }
    fn curve_to(&mut self, x: f32, y: f32, a: f32, b: f32, c: f32, d: f32) {
        self.0.cubic_to(x, y, a, b, c, d)
    }
    fn close(&mut self) {
        self.0.close()
    }
}
struct Canvas<'a, 'b> {
    face: &'b ttf::Face<'a>,
    pixels: Pixmap,
    transform: Transform,
    outline: Option<Path>,
    clips: Vec<Mask>,
    transforms: Vec<Transform>,
    layers: Vec<(Pixmap, sk::BlendMode)>,
    limit: usize,
    failed: bool,
}
fn color(c: ttf::RgbaColor) -> sk::Color {
    sk::Color::from_rgba8(c.red, c.green, c.blue, c.alpha)
}
fn spread(e: colr::GradientExtend) -> sk::SpreadMode {
    match e {
        colr::GradientExtend::Pad => sk::SpreadMode::Pad,
        colr::GradientExtend::Repeat => sk::SpreadMode::Repeat,
        colr::GradientExtend::Reflect => sk::SpreadMode::Reflect,
    }
}
fn stops(it: impl Iterator<Item = colr::ColorStop>, start: f32) -> Vec<sk::GradientStop> {
    it.take(128)
        .map(|s| sk::GradientStop::new(start + (1. - start) * s.stop_offset, color(s.color)))
        .collect()
}
fn shader(p: colr::Paint<'_>, transform: Transform) -> Option<sk::Shader<'static>> {
    match p {
        colr::Paint::Solid(c) => Some(sk::Shader::SolidColor(color(c))),
        colr::Paint::LinearGradient(g) => {
            // Project the color line onto the normal of the rotation axis.
            let (dx, dy) = (g.x1 - g.x0, g.y1 - g.y0);
            let (a, b) = (g.x2 - g.x0, g.y2 - g.y0);
            let projection = (dx * a + dy * b) / (a * a + b * b).max(f32::EPSILON);
            sk::LinearGradient::new(
                Point::from_xy(g.x0, g.y0),
                Point::from_xy(g.x1 - a * projection, g.y1 - b * projection),
                stops(g.stops(0, &[]), 0.),
                spread(g.extend),
                transform,
            )
        }
        colr::Paint::RadialGradient(g) if g.r1 > g.r0 => {
            let t = g.r0 / g.r1;
            let focus = Point::from_xy((g.x0 - t * g.x1) / (1. - t), (g.y0 - t * g.y1) / (1. - t));
            sk::RadialGradient::new(
                focus,
                Point::from_xy(g.x1, g.y1),
                g.r1,
                stops(g.stops(0, &[]), t),
                spread(g.extend),
                transform,
            )
        }
        // Preserve the silhouette for unsupported gradient geometries.
        colr::Paint::RadialGradient(g) => g
            .stops(0, &[])
            .next()
            .map(|s| sk::Shader::SolidColor(color(s.color))),
        colr::Paint::SweepGradient(g) => g
            .stops(0, &[])
            .next()
            .map(|s| sk::Shader::SolidColor(color(s.color))),
    }
}
fn blend(mode: colr::CompositeMode) -> sk::BlendMode {
    use colr::CompositeMode as C;
    use sk::BlendMode as B;
    macro_rules! convert {
        ($($name:ident),*)=>{match mode {$(C::$name=>B::$name,)*}}
    }
    convert!(
        Clear,
        Source,
        Destination,
        SourceOver,
        DestinationOver,
        SourceIn,
        DestinationIn,
        SourceOut,
        DestinationOut,
        SourceAtop,
        DestinationAtop,
        Xor,
        Plus,
        Screen,
        Overlay,
        Darken,
        Lighten,
        ColorDodge,
        ColorBurn,
        HardLight,
        SoftLight,
        Difference,
        Exclusion,
        Multiply,
        Hue,
        Saturation,
        Color,
        Luminosity
    )
}
impl Canvas<'_, '_> {
    fn allow(&mut self, depth: usize) -> bool {
        if self.failed || self.limit == 0 || depth >= MAX_DEPTH {
            self.failed = true;
            return false;
        }
        self.limit -= 1;
        true
    }
    fn clip(&mut self, path: Option<Path>) {
        if !self.allow(self.clips.len()) {
            return;
        }
        let Some(mut mask) = Mask::new(self.pixels.width(), self.pixels.height()) else {
            self.failed = true;
            return;
        };
        if let Some(path) = path {
            mask.fill_path(&path, FillRule::Winding, true, self.transform);
            if let Some(last) = self.clips.last() {
                for (v, prev) in mask.data_mut().iter_mut().zip(last.data()) {
                    *v = ((u16::from(*v) * u16::from(*prev) + 127) / 255) as u8;
                }
            }
        }
        self.clips.push(mask)
    }
}
impl<'a> Painter<'a> for Canvas<'a, '_> {
    fn outline_glyph(&mut self, id: ttf::GlyphId) {
        if !self.allow(0) {
            return;
        }
        let mut b = Outline::default();
        self.face.outline_glyph(id, &mut b);
        self.outline = b.0.finish();
    }
    fn paint(&mut self, p: colr::Paint<'a>) {
        if !self.allow(0) {
            return;
        }
        let Some(shader) = shader(p, self.transform) else {
            return;
        };
        let paint = sk::Paint {
            shader,
            ..Default::default()
        };
        if let Some(path) = self.outline.take() {
            // COLRv0 supplies an outline followed directly by its color.
            if let Some(path) = path.transform(self.transform) {
                self.pixels.fill_path(
                    &path,
                    &paint,
                    FillRule::Winding,
                    Transform::identity(),
                    self.clips.last(),
                );
            }
        } else if let Some(bounds) = sk::Rect::from_xywh(
            0.,
            0.,
            self.pixels.width() as f32,
            self.pixels.height() as f32,
        ) {
            self.pixels
                .fill_rect(bounds, &paint, Transform::identity(), self.clips.last());
        }
    }
    fn push_clip(&mut self) {
        let path = self.outline.take();
        self.clip(path);
    }
    fn push_clip_box(&mut self, b: colr::ClipBox) {
        self.clip(
            sk::Rect::from_ltrb(b.x_min, b.y_min, b.x_max, b.y_max).map(PathBuilder::from_rect),
        );
    }
    fn pop_clip(&mut self) {
        self.clips.pop();
    }
    fn push_layer(&mut self, mode: colr::CompositeMode) {
        if !self.allow(self.layers.len()) {
            return;
        }
        let Some(layer) = Pixmap::new(self.pixels.width(), self.pixels.height()) else {
            self.failed = true;
            return;
        };
        self.layers
            .push((std::mem::replace(&mut self.pixels, layer), blend(mode)))
    }
    fn pop_layer(&mut self) {
        let Some((mut dest, blend_mode)) = self.layers.pop() else {
            self.failed = true;
            return;
        };
        dest.draw_pixmap(
            0,
            0,
            self.pixels.as_ref(),
            &sk::PixmapPaint {
                blend_mode,
                ..Default::default()
            },
            Transform::identity(),
            None,
        );
        self.pixels = dest;
    }
    fn push_transform(&mut self, t: ttf::Transform) {
        if !self.allow(self.transforms.len()) {
            return;
        }
        self.transforms.push(self.transform);
        self.transform = self
            .transform
            .pre_concat(Transform::from_row(t.a, t.b, t.c, t.d, t.e, t.f));
    }
    fn pop_transform(&mut self) {
        if let Some(t) = self.transforms.pop() {
            self.transform = t
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_missing_or_oversized_data() {
        assert!(render(&[], 0, "🙃", 20, 21).is_none());
        assert!(render(&[0; 512], 0, "🙃", 32768, 32768).is_none());
    }
    #[test]
    #[ignore = "requires a COLRv1 Noto Color Emoji font at EMBER_TEST_EMOJI"]
    fn installed_color_font() {
        let data = std::fs::read(std::env::var("EMBER_TEST_EMOJI").unwrap()).unwrap();
        for word in ["😃", "🚀", "🍎", "👩🏾‍💻", "🇷🇴", "🌈", "❤️", "1️⃣", "👨‍👩‍👧‍👦"]
        {
            let pixels = render(&data, 0, word, 32, 34).unwrap_or_else(|| panic!("{word}"));
            assert_eq!(pixels.len(), 32 * 34 * 4);
            let colors: std::collections::BTreeSet<_> = pixels
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[3] > 160)
                .map(|p| [p[0], p[1], p[2]])
                .collect();
            assert!(colors.len() > 3, "{word} {:?}", colors.len());
            assert!(pixels.as_chunks::<4>().0.iter().any(|p| p[3] == 0));
        }
    }
}
