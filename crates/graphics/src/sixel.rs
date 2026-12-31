//! Two passes avoid a sparse raster growing by repeated reallocation.
use super::*;
fn color(mode: u32, a: u32, b: u32, c: u32) -> Result<[u8; 4]> {
    ensure!(b <= 100 && c <= 100, "percent");
    let pct = |n: u32| ((n * 255 + 50) / 100) as u8;
    if mode == 2 {
        ensure!(a <= 100, "red");
        return Ok([pct(a), pct(b), pct(c), 255]);
    }
    ensure!(mode == 1 && a <= 360, "hls");
    let hue = ((a + 240) % 360) as f32 / 60.;
    let light = b as f32 / 100.;
    let chroma = (1. - (2. * light - 1.).abs()) * c as f32 / 100.;
    let x = chroma * (1. - (hue % 2. - 1.).abs());
    let rgb = match hue as u32 {
        0 => [chroma, x, 0.],
        1 => [x, chroma, 0.],
        2 => [0., chroma, x],
        3 => [0., x, chroma],
        4 => [x, 0., chroma],
        _ => [chroma, 0., x],
    };
    let [r, g, b] = rgb.map(|v| ((v + light - chroma / 2.) * 255.).round() as u8);
    Ok([r, g, b, 255])
}
fn fields(raw: &[u8], i: &mut usize) -> Result<[u32; 5]> {
    let mut params = [0; 5];
    let mut k = 0;
    while let Some(&v) = raw.get(*i) {
        match v {
            b'0'..=b'9' => {
                params[k] = params[k] * 10 + u32::from(v - b'0');
                ensure!(params[k] <= 65535, "parameter")
            }
            b';' => {
                k += 1;
                ensure!(k < 5, "field count")
            }
            _ => break,
        }
        *i += 1
    }
    Ok(params)
}
pub(super) type Registers = [[u8; 4]; 1024];
fn defaults() -> Registers {
    let mut palette = [[0, 0, 0, 255]; 1024];
    for (slot, col) in palette.iter_mut().zip([
        0x000000u32,
        0x3333cc,
        0xcc3333,
        0x33cc33,
        0xcc33cc,
        0x33cccc,
        0xcccc33,
        0x888888,
        0x444444,
        0x5555ff,
        0xff5555,
        0x55ff55,
        0xff55ff,
        0x55ffff,
        0xffff55,
        0xffffff,
    ]) {
        *slot = [(col >> 16) as u8, (col >> 8) as u8, col as u8, 255]
    }
    palette
}
#[derive(Debug, Default)]
pub(super) struct Modes {
    pub display: bool,
    pub right: bool,
    pub shared: bool,
    palette: Option<Box<Registers>>,
    pub registers: Option<u16>,
    pub geometry: Option<(u16, u16)>,
}
struct Raster {
    width: u32,
    height: u32,
    aspect: Option<(u32, u32)>,
}
struct Target<'a> {
    buf: &'a mut [u8],
    width: usize,
    height: usize,
    palette: &'a mut Registers,
}
fn pass(raw: &[u8], registers: usize, mut target: Option<Target<'_>>) -> Result<Raster> {
    let mut aspect = None;
    let (mut i, mut x, mut y, mut width, mut height, mut index) =
        (0, 0usize, 0usize, 0, 0, 15.min(registers - 1));
    let mut budget = MAX_PIXELS * 4;
    while let Some(&v) = raw.get(i) {
        i += 1;
        let (mut n, mut code) = (1, v);
        if v == b'!' {
            n = fields(raw, &mut i)?[0].max(1) as usize;
            code = *raw.get(i).ok_or_else(|| anyhow::anyhow!("repeat"))?;
            ensure!((63..=126).contains(&code), "repeat data");
            i += 1
        }
        match code {
            b'#' => {
                let [id, mode, a, b, c] = fields(raw, &mut i)?;
                index = id as usize;
                ensure!(index < registers, "palette");
                if mode != 0 {
                    let value = color(mode, a, b, c)?;
                    if let Some(t) = target.as_mut() {
                        t.palette[index] = value
                    }
                }
            }
            b'"' => {
                let [pan, pad, w, h, _] = fields(raw, &mut i)?;
                if pan > 0 && pad > 0 {
                    aspect = Some((pan, pad))
                }
                width = width.max(w as usize);
                height = height.max(h as usize)
            }
            b'$' => x = 0,
            b'-' => {
                x = 0;
                y += 6;
                ensure!(y <= 4101, "row")
            }
            63..=126 => {
                ensure!(x + n <= 4096 && n <= budget, "sixel expansion");
                budget -= n;
                let bits = code - 63;
                width = width.max(x + n);
                height = height.max(y + (8 - bits.leading_zeros() as usize).max(1));
                if let Some(Target {
                    buf,
                    width: w,
                    height: h,
                    palette,
                }) = target.as_mut()
                {
                    for bit in 0..6 {
                        if bits & (1 << bit) != 0 && y + bit < *h {
                            let start = 4 * ((y + bit) * *w + x);
                            for p in buf[start..start + 4 * n].as_chunks_mut::<4>().0 {
                                p.copy_from_slice(&palette[index])
                            }
                        }
                    }
                }
                x += n;
            }
            0..=32 => {}
            _ => bail!("unexpected sixel command"),
        }
    }
    Ok(Raster {
        width: width as u32,
        height: height as u32,
        aspect,
    })
}
impl Modes {
    pub fn decode(&mut self, raw: &[u8], kind: u8, bg: u32) -> Result<(Arc<Image>, [u16; 2])> {
        let registers = usize::from(self.registers.unwrap_or(1024));
        let Raster {
            width: w,
            height: h,
            aspect,
        } = pass(raw, registers, None)?;
        let n = pixels(w, h)?;
        let (pan, pad) = aspect.unwrap_or((u32::from(kind >> 2).max(1), 1));
        // Retain original samples. Let the GPU stretch the displayed rectangle.
        let (dw, dh) = if pan > pad {
            (w, (h * pan).div_ceil(pad))
        } else {
            ((w * pad).div_ceil(pan), h)
        };
        ensure!(dw <= 32767 && dh <= 32767, "sixel display size");
        if let Some((x, y)) = self.geometry {
            ensure!(
                dw <= u32::from(x) && dh <= u32::from(y),
                "configured sixel geometry"
            );
        }
        let mut rgba = vec![0; 4 * n];
        if kind & 3 != 2 {
            let [_, r, g, b] = bg.to_be_bytes();
            rgba.as_chunks_mut::<4>().0.fill([r, g, b, 255]);
        }
        let mut palette = self.palette.as_deref().copied().unwrap_or_else(defaults);
        pass(
            raw,
            registers,
            Some(Target {
                buf: &mut rgba,
                width: w as usize,
                height: h as usize,
                palette: &mut palette,
            }),
        )?;
        let image = Image::new(w, h, rgba)?;
        if self.shared {
            self.palette = Some(Box::new(palette));
        }
        Ok((image, [dw as u16, dh as u16]))
    }
    pub fn private(&mut self, enabled: bool) {
        self.shared = !enabled;
        self.palette = None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn raster_aspect_and_registers() {
        let mut m = Modes::default();
        m.private(false);
        let (img, display) = m
            .decode(br#""3;2;4;6#123;2;100;0;0@?"#, 1, 0x114488)
            .unwrap();
        assert_eq!(display, [4, 9]);
        assert_eq!(&img.rgba[..8], &[255, 0, 0, 255, 17, 68, 136, 255]);
        let (img, display) = m.decode(br#""1;2;1;2#123@"#, 2, 0).unwrap();
        assert_eq!(display, [2, 2]);
        assert_eq!(&img.rgba[..4], &[255, 0, 0, 255]);
        m.private(true);
        assert_eq!(
            &m.decode(b"#123@", 2, 0).unwrap().0.rgba[..4],
            &[0, 0, 0, 255]
        );
        assert!(m.decode(br#""65535;1;1;1@"#, 1, 0).is_err());
    }
    #[test]
    fn layers_and_limits() {
        let decode = |raw: &[u8], transparent: bool| {
            Modes::default()
                .decode(raw, if transparent { 2 } else { 1 }, 0)
                .map(|p| p.0)
        };
        let img = decode(br#""1;1;8;12#2;2;100;0;0!8~$#3;2;0;0;100@-@ "#, true).unwrap();
        assert_eq!((img.width, img.height), (8, 12));
        assert_eq!(&img.rgba[..8], &[0, 0, 255, 255, 255, 0, 0, 255]);
        assert_eq!(&img.rgba[192..200], &[0, 0, 255, 255, 0, 0, 0, 0]);
        for bad in [
            b"!999999~".as_slice(),
            b"#1024~",
            b"!4097~",
            b"\"1;1;4096;4096~",
            b"!3",
        ] {
            assert!(decode(bad, false).is_err())
        }
    }
}
