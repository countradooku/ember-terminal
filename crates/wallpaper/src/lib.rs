#![forbid(unsafe_code)]
//! Local, user-selected backgrounds. No access from terminal escape sequences.
use anyhow::{Context, Result, bail, ensure};
use hioke_config::{ANCHORS, FITS, Settings};
use std::io::{Cursor, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use zune_jpeg::{
    JpegDecoder,
    zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions},
};

const MAX_FILE: u64 = 32 * 1024 * 1024;
const MAX_PIXELS: usize = 4096 * 2304;
const SIDE: usize = 8192;

pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}
pub fn style(s: &Settings) -> [u16; 4] {
    [
        FITS.iter()
            .position(|v| *v == s.background_image_fit)
            .unwrap_or_default() as u16,
        ANCHORS
            .iter()
            .position(|v| *v == s.background_image_position)
            .unwrap_or(4) as u16,
        s.background_image_repeat.into(),
        s.background_image_opacity,
    ]
}
pub fn read(path: &str) -> Result<Bitmap> {
    let path = if let Some(local) = path.strip_prefix("~/") {
        PathBuf::from(std::env::var_os("HOME").context("No home directory")?).join(local)
    } else {
        PathBuf::from(path)
    };
    ensure!(path.is_absolute(), "Expected an absolute background path");
    let file = std::fs::File::options()
        .read(true)
        .custom_flags(rustix::fs::OFlags::NONBLOCK.bits() as i32)
        .open(&path)
        .context("Cannot open background image")?;
    let meta = file.metadata()?;
    ensure!(
        meta.is_file() && meta.len() <= MAX_FILE,
        "Choose a regular file up to 32 MiB"
    );
    let mut bytes = Vec::new();
    file.take(MAX_FILE + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= MAX_FILE as usize, "Image file too large");
    decode(&bytes)
}
fn size(w: usize, h: usize) -> Result<usize> {
    ensure!(
        (1..=SIDE).contains(&w) && (1..=SIDE).contains(&h) && w * h <= MAX_PIXELS,
        "Background exceeds 9 megapixels or 8192 pixels on one side"
    );
    Ok(w * h)
}
/// Decode a PNG or JPEG as RGBA pixels, including embedded application assets.
pub fn decode(bytes: &[u8]) -> Result<Bitmap> {
    if bytes.starts_with(&[0xff, 0xd8]) {
        let options = DecoderOptions::default()
            .set_max_width(SIDE)
            .set_max_height(SIDE)
            .jpeg_set_max_scans(64)
            .jpeg_set_max_metadata_size(1024 * 1024)
            .jpeg_set_out_colorspace(ColorSpace::RGBA);
        let mut decoder = JpegDecoder::new_with_options(ZCursor::new(bytes), options);
        decoder
            .decode_headers()
            .map_err(|_| anyhow::anyhow!("Invalid JPEG header"))?;
        let (w, h) = decoder.dimensions().context("Missing JPEG size")?;
        let pixels = size(w, h)?;
        let rgba = decoder
            .decode()
            .map_err(|_| anyhow::anyhow!("Cannot decode JPEG"))?;
        ensure!(rgba.len() == pixels * 4, "Unexpected JPEG colors");
        return Ok(Bitmap {
            width: w as u32,
            height: h as u32,
            rgba,
        });
    }
    ensure!(
        bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "Choose a PNG or JPEG image"
    );
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    decoder.set_limits(png::Limits {
        bytes: 48 * 1024 * 1024,
    });
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info()?;
    let pixels = size(reader.info().width as usize, reader.info().height as usize)?;
    let len = reader
        .output_buffer_size()
        .filter(|len| *len <= 4 * pixels)
        .context("PNG too large")?;
    let mut buf = vec![0; len];
    let frame = reader.next_frame(&mut buf)?;
    let n = size(frame.width as usize, frame.height as usize)?;
    buf.truncate(frame.buffer_size());
    let channels = frame.color_type.samples();
    ensure!(buf.len() == n * channels, "Invalid PNG layout");
    if channels != 4 {
        buf.resize(n * 4, 0);
        // Expand in place from the end to avoid a second full-size allocation.
        for i in (0..n).rev() {
            let rgba = match buf[i * channels..(i + 1) * channels] {
                [l] => [l, l, l, 255],
                [l, a] => [l, l, l, a],
                [r, g, b] => [r, g, b, 255],
                _ => bail!("Unsupported PNG colors"),
            };
            buf[4 * i..4 * i + 4].copy_from_slice(&rgba);
        }
    }
    Ok(Bitmap {
        width: frame.width,
        height: frame.height,
        rgba: buf,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn png_alpha_and_limits() {
        let mut data = vec![];
        let mut enc = png::Encoder::new(&mut data, 2, 1);
        enc.set_color(png::ColorType::GrayscaleAlpha);
        enc.write_header()
            .unwrap()
            .write_image_data(&[55, 9, 180, 255])
            .unwrap();
        assert_eq!(
            decode(&data).unwrap().rgba,
            [55, 55, 55, 9, 180, 180, 180, 255]
        );
        for bad in [&data[..12], b"\xff\xd8", b"ignored"] {
            assert!(decode(bad).is_err());
        }
        assert!(size(8192, 8192).is_err());
        assert!(size(3840, 2160).is_ok());
        assert!(read("/dev/null").is_err());
    }
    #[test]
    fn shader_parameters() {
        let mut s = Settings::default();
        assert_eq!(style(&s), [0, 4, 0, 100]);
        s.background_image_fit = "cover".into();
        s.background_image_position = "bottom-right".into();
        s.background_image_repeat = true;
        s.background_image_opacity = 30;
        assert_eq!(style(&s), [1, 8, 1, 30]);
    }
}
