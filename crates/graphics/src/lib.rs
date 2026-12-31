#![forbid(unsafe_code)]
//! Bounded graphics with direct uploads by default and opt-in local transports.
use anyhow::{Result, bail, ensure};
use base64_simd::{STANDARD, STANDARD_NO_PAD};
use std::{
    io::{Cursor, Read},
    sync::{
        Arc,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
};
mod animation;
mod erase;
mod local;
use animation::Picture;
mod placeholder;
mod sixel;
use placeholder::Anchor;
pub use placeholder::{Marker, resolve};

const MAX_PIXELS: usize = 4096 * 1024;
const MAX_DATA: usize = MAX_PIXELS * 4;
static RETAINED: AtomicUsize = AtomicUsize::new(0);
static IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);
#[derive(Default, Debug)]
struct Upload {
    data: Vec<u8>,
    charged: usize,
}
impl Drop for Upload {
    fn drop(&mut self) {
        IN_FLIGHT.fetch_sub(self.charged, Ordering::Relaxed);
    }
}
impl Upload {
    fn append(&mut self, payload: &[u8]) -> bool {
        if payload.len() > 8192 {
            return false;
        }
        let decoder = if payload.len().is_multiple_of(4) {
            &STANDARD
        } else {
            &STANDARD_NO_PAD
        };
        let Ok(add) = decoder.decoded_length(payload) else {
            return false;
        };
        let size = self.data.len() + add;
        if size > MAX_DATA {
            return false;
        }
        if size > self.data.capacity() {
            // Charge the next allocation before growing the vector. Bounded
            // geometric growth also avoids reallocating for every APC fragment.
            let capacity = size.next_power_of_two();
            if !self.charge(capacity)
                || self
                    .data
                    .try_reserve_exact(capacity - self.data.len())
                    .is_err()
            {
                return false;
            }
        }
        decoder.decode_append(payload, &mut self.data).is_ok()
    }
    fn charge(&mut self, capacity: usize) -> bool {
        let additional = capacity.saturating_sub(self.charged);
        if IN_FLIGHT
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                (n + additional <= 64 * 1024 * 1024).then_some(n + additional)
            })
            .is_err()
        {
            return false;
        }
        self.charged += additional;
        true
    }
}
static SEQUENCE: AtomicU64 = AtomicU64::new(1);

#[derive(Debug)]
pub struct Image {
    pub key: u64,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    /// For indexed Kitty images the first byte is a live palette index.
    pub indexed: bool,
}
impl Drop for Image {
    fn drop(&mut self) {
        RETAINED.fetch_sub(self.rgba.len(), Ordering::Relaxed);
    }
}
fn pixels(w: u32, h: u32) -> Result<usize> {
    ensure!(
        (1..=4096).contains(&w) && (1..=4096).contains(&h) && w * h <= MAX_PIXELS as u32,
        "image dimensions"
    );
    Ok((w * h) as usize)
}
impl Image {
    fn new(w: u32, h: u32, rgba: Vec<u8>) -> Result<Arc<Self>> {
        Self::with_format(w, h, rgba, false)
    }
    fn with_format(w: u32, h: u32, rgba: Vec<u8>, indexed: bool) -> Result<Arc<Self>> {
        ensure!(pixels(w, h)? * 4 == rgba.len(), "bad image");
        let rgba = rgba.into_boxed_slice().into_vec();
        ensure!(
            RETAINED
                .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| (n + rgba.len()
                    <= 128 * 1024 * 1024)
                    .then_some(n + rgba.len()))
                .is_ok(),
            "image budget"
        );
        Ok(Arc::new(Self {
            key: SEQUENCE.fetch_add(1, Ordering::Relaxed),
            width: w,
            height: h,
            rgba,
            indexed,
        }))
    }
}
#[derive(Clone, Debug)]
pub struct Placement {
    pub image: Arc<Image>,
    pub col: i32,
    pub row: i32,
    pub cols: i32,
    pub rows: i32,
    pub offset: [i32; 2],
    pub source: [u16; 4],
    pub z: i32,
    id: u32,
    placement: u32,
    natural: bool,
    sixel: Option<[u16; 2]>,
    key: u64,
    anchor: Anchor,
    pub clip: Option<[i32; 4]>,
    pub regions: Option<Arc<[[i32; 4]]>>,
}
impl Placement {
    pub fn protocol(&self) -> &'static str {
        if self.sixel.is_some() {
            "Sixel"
        } else {
            "Kitty"
        }
    }
    pub fn natural_size(&self) -> bool {
        self.natural
    }
    pub fn fixed(&self) -> bool {
        matches!(self.anchor, Anchor::Fixed)
    }
    pub fn size(&self, cw: i32, ch: i32) -> (i32, i32) {
        if let Some([w, h]) = self.sixel {
            return (w as i32, h as i32);
        }
        if self.natural {
            (self.source[2] as i32, self.source[3] as i32)
        } else {
            let (w, h) = (
                self.cols * cw - self.offset[0],
                self.rows * ch - self.offset[1],
            );
            let (sw, sh) = (self.source[2] as f64, self.source[3] as f64);
            let scale = (w as f64 / sw).min(h as f64 / sh);
            (
                ((scale * sw).round() as i32).max(1),
                ((scale * sh).round() as i32).max(1),
            )
        }
    }
}
#[derive(Default, Debug)]
pub struct Effect {
    pub reply: Option<String>,
    pub down: usize,
    pub right: usize,
}
#[derive(Debug, Default)]
pub struct Store {
    limit: Option<usize>,
    pub placements: Vec<Placement>,
    images: Vec<Picture>,
    upload: Option<(Params, Upload)>,
    next: u32,
}
#[derive(Debug, Default)]
pub struct Graphics {
    pub active: Store,
    pub inactive: Store,
    pub cell: (u16, u16),
    pub disabled: bool,
    pub background: u32,
    pub background_override: Option<u32>,
    sixel: sixel::Modes,
    local: local::Local,
}
#[derive(Debug, Default)]
struct Params {
    sixel: Option<[u16; 2]>,
    action: u8,
    medium: u8,
    size: u32,
    offset: u32,
    delete: u8,
    id: u32,
    number: u32,
    placement: u32,
    quiet: u32,
    more: bool,
    format: u32,
    w: u32,
    h: u32,
    zip: bool,
    stay: bool,
    cols: u32,
    rows: u32,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    dx: u32,
    dy: u32,
    z: i32,
    virtual_image: bool,
    parent: u32,
    parent_placement: u32,
    horizontal: i32,
    vertical: i32,
    feature: Option<u8>,
    unsupported: bool,
}
impl Params {
    fn packet(raw: &[u8]) -> Option<(Self, &[u8])> {
        let mut parts = raw.strip_prefix(b"G")?.splitn(2, |&c| c == b';');
        Some((
            Self::parse(parts.next()?).ok()?,
            parts.next().unwrap_or_default(),
        ))
    }
    fn parse(header: &[u8]) -> Result<Self> {
        let mut p = Self {
            action: b't',
            medium: b'd',
            delete: b'a',
            format: 32,
            ..Default::default()
        };
        for kv in std::str::from_utf8(header)?
            .split(',')
            .filter(|v| !v.is_empty())
        {
            let (k, v) = kv.split_once('=').ok_or_else(|| anyhow::anyhow!("key"))?;
            ensure!(!v.is_empty(), "empty value");
            let n = || v.parse::<u32>();
            match k {
                "a" => p.action = v.as_bytes()[0],
                "d" => p.delete = v.as_bytes()[0],
                "t" => {
                    p.unsupported |= !matches!(v, "d" | "s" | "f" | "t");
                    p.medium = v.as_bytes()[0]
                }
                "s" => p.w = n()?,
                "v" => p.h = n()?,
                "i" => p.id = n()?,
                "I" => p.number = n()?,
                "p" => p.placement = n()?,
                "m" => p.more = n()? != 0,
                "f" => p.format = n()?,
                "o" => {
                    p.zip = v == "z";
                    p.unsupported |= !p.zip
                }
                "C" => p.stay = n()? != 0,
                "c" => p.cols = n()?,
                "r" => p.rows = n()?,
                "z" => p.z = v.parse()?,
                "x" => p.x = n()?,
                "y" => p.y = n()?,
                "w" => p.width = n()?,
                "h" => p.height = n()?,
                "X" => p.dx = n()?,
                "Y" => p.dy = n()?,
                "q" => p.quiet = n()?,
                "U" => p.virtual_image = n()? == 1,
                "P" => p.parent = n()?,
                "Q" => p.parent_placement = n()?,
                "H" => p.horizontal = v.parse()?,
                "V" => p.vertical = v.parse()?,
                "e" => p.feature = Some(v.as_bytes()[0]),
                "O" => p.offset = n()?,
                "S" => p.size = n()?,
                _ => {}
            }
        }
        Ok(p)
    }
    fn feature_reply(&self, feature: u8, local: &local::Local) -> Effect {
        if self.action != b'q' || self.id == 0 || self.quiet > 0 {
            return Effect::default();
        }
        let mut keys = format!("i={}", self.id);
        if matches!(
            feature,
            b'T' | b'p' | b't' | b'd' | b'q' | b'f' | b'a' | b'c'
        ) {
            keys += &format!(",e={}", feature as char);
            if matches!(feature, b'T' | b'p') {
                if self.stay {
                    keys += ",C=1"
                }
                if self.virtual_image {
                    keys += ",U=1"
                }
                if self.parent != 0 {
                    keys += &format!(",P={}", self.parent)
                }
                if self.parent_placement != 0 {
                    keys += &format!(",Q={}", self.parent_placement)
                }
                if self.horizontal != 0 {
                    keys += &format!(",H={}", self.horizontal)
                }
                if self.vertical != 0 {
                    keys += &format!(",V={}", self.vertical)
                }
            }
            if matches!(feature, b'T' | b't' | b'f' | b'q') {
                if local.allows(self.medium) {
                    keys += &format!(",t={}", self.medium as char);
                    if self.size != 0 {
                        keys += &format!(",S={}", self.size)
                    }
                    if self.offset != 0 {
                        keys += &format!(",O={}", self.offset)
                    }
                }
                if matches!(self.format, 24 | 100)
                    || feature != b'f' && matches!(self.format, 8 | 16)
                {
                    keys += &format!(",f={}", self.format)
                }
                if self.zip {
                    keys += ",o=z"
                }
            }
            // A feature query describes support, never a request to change state.
            let mut add = |k: char, v: i64| {
                if v != 0 {
                    keys += &format!(",{k}={v}")
                }
            };
            if matches!(feature, b'T' | b't' | b'q' | b'f' | b'a') {
                if feature != b'a' || self.w <= 3 {
                    add('s', self.w.into())
                }
                add('v', self.h.into())
            }
            if matches!(feature, b'T' | b'p' | b'd') {
                add('p', self.placement.into())
            }
            if matches!(feature, b'T' | b'p' | b'f' | b'c' | b'd') {
                add('x', self.x.into());
                add('y', self.y.into())
            }
            if matches!(feature, b'T' | b'p' | b'c') {
                add('w', self.width.into());
                add('h', self.height.into())
            }
            if matches!(feature, b'T' | b'p' | b'f' | b'a' | b'c') {
                add('c', self.cols.into());
                add('r', self.rows.into())
            } else if feature == b'd' && self.delete.eq_ignore_ascii_case(&b'f') {
                add('r', self.rows.into())
            }
            if matches!(feature, b'T' | b'p' | b'f' | b'c') {
                if feature != b'f' || self.dx == 1 {
                    add('X', self.dx.into())
                }
                add('Y', self.dy.into())
            }
            if matches!(feature, b'T' | b'p' | b'a' | b'f' | b'd') {
                add('z', self.z.into())
            }
            if feature == b'c' && self.stay {
                keys += ",C=1"
            }
            if feature == b'd'
                && self.delete != b'a'
                && b"AiInNcCpPqQxXyYzZrRfF".contains(&self.delete)
            {
                keys += &format!(",d={}", self.delete as char)
            }
        }
        Effect {
            reply: Some(format!("\x1b_G{keys};OK\x1b\\")),
            ..Effect::default()
        }
    }
    fn reply(&self, status: &str) -> Effect {
        let mut out = Effect::default();
        if self.quiet >= 2
            || self.quiet == 1 && status == "OK"
            || self.id == 0 && self.number == 0
            || self.action == b'd'
        {
            return out;
        }
        let mut keys = format!("i={}", self.id);
        if self.number != 0 {
            keys += &format!(",I={}", self.number)
        }
        if self.placement != 0 {
            keys += &format!(",p={}", self.placement)
        }
        if self.action == b'f' && status == "OK" && self.rows != 0 {
            keys += &format!(",r={}", self.rows)
        }
        out.reply = Some(format!("\x1b_G{keys};{status}\x1b\\"));
        out
    }
    fn decode(&self, mut data: Vec<u8>) -> Result<Arc<Image>> {
        if self.zip {
            let mut buf = Vec::new();
            flate2::read::ZlibDecoder::new(&data[..])
                .take((MAX_DATA + 1) as u64)
                .read_to_end(&mut buf)?;
            ensure!(buf.len() <= MAX_DATA, "oversize");
            data = buf;
        }
        let (w, h, channels) = if self.format == 100 {
            let mut decoder = png::Decoder::new(Cursor::new(data));
            decoder.set_limits(png::Limits {
                bytes: 32 * 1024 * 1024,
            });
            decoder.set_ignore_text_chunk(true);
            decoder.set_ignore_iccp_chunk(true);
            decoder.set_transformations(png::Transformations::normalize_to_color8());
            let mut reader = decoder.read_info()?;
            pixels(reader.info().width, reader.info().height)?;
            let len = reader
                .output_buffer_size()
                .filter(|n| *n <= MAX_DATA)
                .ok_or_else(|| anyhow::anyhow!("png size"))?;
            data = vec![0; len];
            let frame = reader.next_frame(&mut data)?;
            data.truncate(frame.buffer_size());
            (frame.width, frame.height, frame.color_type.samples())
        } else {
            ensure!(
                matches!(self.format, 8 | 16 | 24 | 32),
                "unsupported format"
            );
            (self.w, self.h, (self.format / 8) as usize)
        };
        let n = pixels(w, h)?;
        ensure!(n * channels == data.len(), "pixel count");
        let rgba = if channels == 4 {
            data
        } else {
            let mut out = Vec::with_capacity(n * 4);
            for p in data.chunks_exact(channels) {
                out.extend_from_slice(&match *p {
                    [g] => [g, g, g, 255],
                    [g, a] => [g, g, g, a],
                    [r, g, b] => [r, g, b, 255],
                    _ => bail!("color"),
                })
            }
            out
        };
        Image::with_format(w, h, rgba, matches!(self.format, 8 | 16))
    }
}
impl Store {
    fn continuation(&mut self, p: Params) -> (Params, Upload) {
        if let Some((mut header, body)) = self.upload.take() {
            header.more = p.more;
            header.unsupported |= p.unsupported || p.medium != b'd' || p.offset != 0;
            (header, body)
        } else {
            (p, Upload::default())
        }
    }
    pub fn usage(&self) -> (usize, usize) {
        let mut n = self.images.len();
        let mut bytes = self.images.iter().map(Picture::bytes).sum::<usize>();
        for p in &self.placements {
            if p.sixel.is_some() {
                n += 1;
                bytes += p.image.rgba.len()
            }
        }
        (n, bytes)
    }
    fn prune(&mut self) {
        if !self
            .placements
            .iter()
            .any(|v| matches!(v.anchor, Anchor::Parent(..)))
        {
            return;
        }
        loop {
            let orphan=self.placements.iter().position(|v|matches!(v.anchor,Anchor::Parent(k,..) if !self.placements.iter().any(|p|p.key==k)));
            let Some(i) = orphan else { break };
            let id = self.placements.remove(i).id;
            if !self.placements.iter().any(|p| p.id == id) {
                self.images.retain(|e| e.id != id)
            }
        }
    }
    /// Move only grid anchors. Relative and virtual placements resolve at draw time.
    pub fn remap_fixed(&mut self, mut map: impl FnMut(i32, i32) -> Option<(i32, i32)>) {
        self.placements.retain_mut(|p| {
            if !p.fixed() {
                return true;
            }
            let Some((col, row)) = map(p.col, p.row) else {
                return false;
            };
            p.col = col;
            p.row = row;
            true
        });
        self.prune()
    }
    pub fn scroll(&mut self, top: i32, bottom: i32, delta: i32, history: i32) {
        self.placements.retain_mut(|p| {
            if p.fixed() && p.row < bottom && (p.row >= top || top == 0 && delta < 0) {
                p.row = p.row.saturating_add(delta);
                return p.row < bottom && p.row + p.rows > if top == 0 { -history } else { top };
            }
            true
        });
        self.prune();
    }
    pub fn erase(&mut self, top: i32, bottom: i32) {
        self.placements
            .retain(|p| !p.fixed() || p.row >= bottom || p.row + p.rows <= top);
        self.prune();
    }
    fn free_id(&mut self) -> u32 {
        loop {
            self.next = self.next.wrapping_add(1).max(1);
            if !self.images.iter().any(|e| e.id == self.next) {
                return self.next;
            }
        }
    }
    fn remove(&mut self, p: &Params, at: (i32, i32)) {
        self.upload = None;
        let id = if p.number != 0 {
            self.images
                .iter()
                .rev()
                .find(|e| e.number == p.number)
                .map_or(0, |e| e.id)
        } else {
            p.id
        };
        let kind = p.delete.to_ascii_lowercase();
        if kind == b'f' {
            self.delete_frame(id, p.rows, p.delete == b'F');
            return;
        }
        let (x, y) = if kind == b'c' {
            at
        } else {
            (p.x.saturating_sub(1) as i32, p.y.saturating_sub(1) as i32)
        };
        // Resolve parent coordinates before mutating the store. A deleted
        // ancestor must not change hit tests on another placement.
        let mut origins: Vec<_> = self
            .placements
            .iter()
            .map(|p| p.fixed().then_some((p.col, p.row)))
            .collect();
        if !matches!(kind, b'i' | b'n' | b'r') {
            for i in 0..self.placements.len() {
                placeholder::origin(i, &self.placements, &mut origins, 0);
            }
        }
        let mut origins = origins.into_iter();
        let mut removed = Vec::new();
        self.placements.retain(|v| {
            let pos = origins.next().flatten();
            if v.sixel.is_some() {
                return true;
            }
            if pos.is_none() && !matches!(kind, b'i' | b'n' | b'r') {
                return true;
            }
            let (left, top) = pos.unwrap_or_default();
            let col = x >= left && x < left + v.cols;
            let row = y >= top && y < top + v.rows;
            let delete = match kind {
                b'a' => top + v.rows > 0,
                b'i' | b'n' => v.id == id && (p.placement == 0 || v.placement == p.placement),
                b'c' | b'p' => col && row,
                b'q' => col && row && v.z == p.z,
                b'x' => col,
                b'y' => row,
                b'z' => v.z == p.z,
                b'r' => (p.x..=p.y).contains(&v.id),
                _ => false,
            };
            if delete {
                removed.push(v.id)
            }
            !delete
        });
        self.prune();
        if p.delete.is_ascii_uppercase() {
            self.images.retain(|e| {
                let targeted = kind == b'a'
                    || kind == b'r' && (p.x..=p.y).contains(&e.id)
                    || removed.contains(&e.id)
                    || matches!(kind, b'i' | b'n') && e.id == id;
                !targeted || self.placements.iter().any(|v| v.id == e.id)
            })
        }
    }
    fn place(
        &mut self,
        p: &Params,
        image: Arc<Image>,
        at: (i32, i32),
        cell: (u16, u16),
    ) -> Result<Effect> {
        let (cw, ch) = (cell.0.max(1) as u32, cell.1.max(1) as u32);
        ensure!(
            p.x < image.width && p.y < image.height && p.dx < cw && p.dy < ch,
            "crop"
        );
        let w = if p.width == 0 {
            image.width - p.x
        } else {
            p.width.min(image.width - p.x)
        };
        let h = if p.height == 0 {
            image.height - p.y
        } else {
            p.height.min(image.height - p.y)
        };
        let natural = p.cols == 0 && p.rows == 0;
        ensure!(p.cols <= 4096 && p.rows <= 4096, "cells");
        let [dw, dh] = p.sixel.map(|v| v.map(u32::from)).unwrap_or([w, h]);
        let (cols, rows) = match (p.cols, p.rows) {
            (0, 0) => ((dw + p.dx).div_ceil(cw), (dh + p.dy).div_ceil(ch)),
            (0, r) => (
                ((w as u64 * r as u64 * ch as u64).div_ceil(h as u64 * cw as u64)).min(4097) as u32,
                r,
            ),
            (c, 0) => (
                c,
                ((h as u64 * c as u64 * cw as u64).div_ceil(w as u64 * ch as u64)).min(4097) as u32,
            ),
            pair => pair,
        };
        ensure!(cols <= 4096 && rows <= 4096, "too large");
        let key = self
            .placements
            .iter()
            .find(|v| p.placement != 0 && v.id == p.id && v.placement == p.placement)
            .map_or_else(|| SEQUENCE.fetch_add(1, Ordering::Relaxed), |v| v.key);
        let anchor = if p.parent != 0 {
            if p.virtual_image
                || p.horizontal.unsigned_abs() > 4096
                || p.vertical.unsigned_abs() > 4096
            {
                return Ok(p.reply("EINVAL:invalid relative placement"));
            }
            let Some(parent) = self.placements.iter().rev().find(|v| {
                v.id == p.parent && (p.parent_placement == 0 || p.parent_placement == v.placement)
            }) else {
                return Ok(p.reply("ENOPARENT:missing parent"));
            };
            let mut cursor = parent;
            loop {
                if cursor.key == key {
                    return Ok(p.reply("ECYCLE:placement cycle"));
                }
                let Anchor::Parent(k, ..) = cursor.anchor else {
                    break;
                };
                let Some(next) = self.placements.iter().find(|v| v.key == k) else {
                    return Ok(p.reply("ENOPARENT:missing ancestor"));
                };
                cursor = next;
            }
            Anchor::Parent(parent.key, p.horizontal, p.vertical)
        } else if p.virtual_image {
            Anchor::Virtual
        } else {
            Anchor::Fixed
        };
        if p.placement != 0 {
            self.placements
                .retain(|v| v.id != p.id || v.placement != p.placement)
        }
        if self.placements.len() >= 256 {
            let victim = self.placements.iter().position(|v| {
                !matches!(anchor,Anchor::Parent(k,..) if k==v.key)
                    && !self
                        .placements
                        .iter()
                        .any(|child| matches!(child.anchor,Anchor::Parent(k,..) if k==v.key))
            });
            let Some(i) = victim else {
                return Ok(p.reply("ETOODEEP:placement limit"));
            };
            self.placements.remove(i);
        }
        let index = self
            .placements
            .partition_point(|v| (v.z, v.id) <= (p.z, p.id));
        self.placements.insert(
            index,
            Placement {
                image,
                col: at.0,
                row: at.1,
                cols: cols as _,
                rows: rows as _,
                offset: [p.dx as _, p.dy as _],
                source: [p.x as _, p.y as _, w as _, h as _],
                z: p.z,
                id: p.id,
                placement: p.placement,
                natural,
                sixel: p.sixel,
                key,
                anchor,
                clip: None,
                regions: None,
            },
        );
        let mut effect = p.reply("OK");
        if !p.stay && matches!(anchor, Anchor::Fixed) {
            effect.down = (rows - 1) as usize;
            effect.right = cols as usize
        }
        Ok(effect)
    }
    fn store(&mut self, p: &Params, image: Arc<Image>) {
        self.images.retain(|v| v.id != p.id);
        self.placements.retain(|v| v.id != p.id);
        self.make_room(image.rgba.len());
        self.images.push(Picture::new(p, image))
    }
    fn budget(&self) -> usize {
        self.limit.unwrap_or(32 * 1024 * 1024)
    }
    fn clear_images(&mut self) {
        *self = Self {
            limit: self.limit,
            ..Default::default()
        }
    }
    fn make_room(&mut self, incoming: usize) {
        let (mut count, mut bytes) = self.usage();
        while count + usize::from(incoming != 0) > 128 || bytes + incoming > self.budget() {
            let unplaced = self
                .images
                .iter()
                .position(|e| !self.placements.iter().any(|v| v.id == e.id));
            if unplaced.is_none()
                && let Some(i) = self.placements.iter().position(|v| v.sixel.is_some())
            {
                bytes -= self.placements.remove(i).image.rgba.len()
            } else {
                let old = self.images.remove(unplaced.unwrap_or(0));
                let id = old.id;
                bytes -= old.bytes();
                self.placements.retain(|v| v.id != id);
            }
            count -= 1;
        }
        self.prune()
    }
}

impl Graphics {
    fn viewport(&self, cols: usize, lines: usize) -> (u16, u16) {
        let (cw, ch) = self.cell;
        let width = cols.saturating_mul(usize::from(cw)).clamp(1, 4096);
        let height = lines
            .saturating_mul(usize::from(ch))
            .clamp(1, 4096.min(MAX_PIXELS / width));
        (width as u16, height as u16)
    }
    pub fn attribute(&self, item: u16, action: u16, cols: usize, lines: usize) -> String {
        let prefix = format!("\x1b[?{item};");
        match (item, action) {
            _ if self.disabled => format!("{prefix}3S"),
            (1, 1 | 4) => {
                let count = if action == 4 {
                    1024
                } else {
                    self.sixel.registers.unwrap_or(1024)
                };
                format!("{prefix}0;{count}S")
            }
            (2, 1 | 4) => {
                let max = self.viewport(cols, lines);
                let (w, h) = if action == 4 {
                    max
                } else {
                    self.sixel.geometry.unwrap_or(max)
                };
                format!("{prefix}0;{w};{h}S")
            }
            (1 | 2, 2 | 3) => format!("{prefix}3S"),
            (1 | 2, _) => format!("{prefix}2S"),
            _ => format!("{prefix}1S"),
        }
    }
    pub fn graphics_attribute(
        &mut self,
        item: u16,
        action: u16,
        values: [u16; 2],
        cols: usize,
        lines: usize,
    ) -> String {
        if self.disabled {
            return self.attribute(item, action, cols, lines);
        }
        let [x, y] = values;
        let max = self.viewport(cols, lines);
        match (item, action) {
            (1, 2) => self.sixel.registers = None,
            (1, 3) if (1..=1024).contains(&x) && y == 0 => self.sixel.registers = Some(x),
            (2, 2) => self.sixel.geometry = None,
            (2, 3) if (1..=max.0).contains(&x) && (1..=max.1).contains(&y) => {
                self.sixel.geometry = Some((x, y))
            }
            _ => return self.attribute(item, action, cols, lines),
        }
        self.attribute(item, 1, cols, lines)
    }
    pub fn sixel_mode(&self, code: u16) -> Option<bool> {
        if self.disabled {
            return None;
        }
        match code {
            80 => Some(self.sixel.display),
            1070 => Some(!self.sixel.shared),
            8452 => Some(self.sixel.right),
            _ => None,
        }
    }
    pub fn set_sixel_mode(&mut self, code: u16, on: bool) -> bool {
        if self.disabled {
            return false;
        }
        match code {
            80 => self.sixel.display = on,
            1070 => self.sixel.private(on),
            8452 => self.sixel.right = on,
            _ => return false,
        }
        true
    }
    pub fn configure_images(
        &mut self,
        cw: u16,
        ch: u16,
        enabled: bool,
        mib: u8,
        temporary: bool,
        directory: &str,
    ) {
        self.configure(cw, ch, enabled && mib != 0);
        self.local.temporary = temporary;
        if self.local.directory != std::path::Path::new(directory) {
            self.local.directory = directory.into();
        }
        let limit = usize::from(mib.min(96)) * 1024 * 1024;
        for store in [&mut self.active, &mut self.inactive] {
            if store.limit != Some(limit) {
                store.limit = Some(limit);
                store.make_room(0);
            }
        }
    }
    pub fn configure(&mut self, cw: u16, ch: u16, enabled: bool) {
        self.cell = (cw, ch);
        self.disabled = !enabled;
        if !enabled {
            self.reset()
        }
    }
    pub fn reset(&mut self) {
        self.sixel = Default::default();
        self.background_override = None;
        self.active.clear_images();
        self.inactive.clear_images()
    }
    pub fn swap(&mut self, entering: bool) {
        std::mem::swap(&mut self.active, &mut self.inactive);
        if entering {
            self.active.clear_images()
        } else {
            self.inactive.clear_images()
        }
    }
    pub fn abort_kitty(&mut self) {
        self.active.upload = None;
    }
    pub fn kitty_part(&mut self, first: bool, raw: &[u8]) -> bool {
        if self.disabled {
            return false;
        }
        let s = &mut self.active;
        let payload = if first {
            let Some((p, data)) = Params::packet(raw) else {
                return false;
            };
            let (p, body) = s.continuation(p);
            if p.unsupported
                || p.medium != b'd'
                || p.offset != 0
                || p.feature.is_some()
                || !matches!(p.action, b'q' | b'T' | b't' | b'f')
            {
                return false;
            }
            s.upload = Some((p, body));
            data
        } else {
            raw
        };
        !payload.ends_with(b"=")
            && s.upload
                .as_mut()
                .is_some_and(|(_, body)| body.append(payload))
    }
    pub fn process(&mut self, kind: u8, raw: &[u8], at: (i32, i32)) -> Effect {
        if self.disabled {
            return Effect::default();
        }
        let cell = if self.cell == (0, 0) {
            (8, 16)
        } else {
            self.cell
        };
        let s = &mut self.active;
        if !matches!(kind, 0 | 3) {
            let bg = self.background_override.unwrap_or(self.background);
            let Ok((image, display)) = self.sixel.decode(raw, kind, bg) else {
                return Effect::default();
            };
            // Sixel has no reusable image ID. Its last placement owns its lifetime.
            let p = Params {
                sixel: Some(display),
                quiet: 2,
                stay: self.sixel.display,
                ..Default::default()
            };
            let at = if self.sixel.display { (0, 0) } else { at };
            if image.rgba.len() > s.budget() {
                return Effect::default();
            }
            s.make_room(image.rgba.len());
            let mut effect = s.place(&p, image, at, cell).unwrap_or_default();
            if !self.sixel.right {
                effect.right = 0
            }
            return effect;
        }
        let (mut p, mut bytes, payload) = if kind == 3 {
            let Some((p, bytes)) = s.upload.take() else {
                return Effect::default();
            };
            (p, bytes, raw)
        } else {
            let Some((p, payload)) = Params::packet(raw) else {
                s.upload = None;
                return Effect::default();
            };
            if p.id != 0 && p.number != 0 {
                return p.reply("EINVAL:use either i or I");
            }
            if let Some(feature) = p.feature {
                return p.feature_reply(feature, &self.local);
            }
            if p.action == b'd' {
                s.remove(&p, at);
                return Effect::default();
            }
            let (p, bytes) = s.continuation(p);
            (p, bytes, payload)
        };
        if p.id != 0 && p.number != 0 {
            return p.reply("EINVAL:use either i or I");
        }
        if p.medium != b'd' && (p.more || !matches!(p.action, b'q' | b'T' | b't' | b'f'))
            || p.medium == b'd' && p.offset != 0
        {
            p.unsupported = true;
        }
        if p.unsupported || !matches!(p.action, b'q' | b'p' | b'T' | b't' | b'f' | b'a' | b'c') {
            return p.reply("ENOTSUP:unsupported graphics option");
        }
        if matches!(p.action, b'a' | b'c') {
            return s.animate(&mut p, None);
        }
        if p.action == b'p' {
            let Some(pic) = s.images.iter().rev().find(|e| {
                if p.number != 0 {
                    e.number == p.number
                } else {
                    e.id == p.id
                }
            }) else {
                return p.reply("ENOENT:image not found");
            };
            p.id = pic.id;
            return s
                .place(&p, pic.current().clone(), at, cell)
                .unwrap_or_else(|_| p.reply("EINVAL:invalid placement"));
        }
        if !bytes.append(payload) {
            return p.reply("EINVAL:invalid data");
        }
        if p.more {
            s.upload = Some((p, bytes));
            return Effect::default();
        }
        let image = if p.medium != b'd' {
            let Ok(image) = self.local.decode(&p, &mut bytes) else {
                return p.reply(local::ERROR);
            };
            image
        } else {
            let Ok(image) = p.decode(std::mem::take(&mut bytes.data)) else {
                return p.reply("EINVAL:invalid or oversized image");
            };
            image
        };
        if image.rgba.len() > s.budget() {
            return p.reply("ENOSPC:image storage limit");
        }
        if p.action == b'f' {
            return s.animate(&mut p, Some(image));
        }
        if p.action == b'q' {
            return p.reply("OK");
        }
        if p.id == 0 {
            if p.number == 0 {
                p.quiet = 2
            }
            p.id = s.free_id()
        }
        s.store(&p, image.clone());
        if p.action == b'T' {
            s.place(&p, image, at, cell)
                .unwrap_or_else(|_| p.reply("EINVAL:invalid placement"))
        } else {
            p.reply("OK")
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sixel_and_kitty_have_independent_lifetimes() {
        let mut g = Graphics::default();
        g.process(1, b"~", (0, 0));
        g.process(0, b"Ga=T,i=1,f=24,s=1,v=1;/wAA", (6, 0));
        assert_eq!(g.active.usage(), (2, 28));
        g.process(0, b"Ga=d,d=A", (0, 0));
        assert_eq!(g.active.usage(), (1, 24));
        g.active.erase(0, 1);
        assert_eq!(g.active.usage(), (0, 0));
        for _ in 0..200 {
            g.process(2, b"~", (0, 0));
        }
        assert_eq!(g.active.usage(), (128, 128 * 24));
        g.active.scroll(0, 10, -2, 0);
        assert_eq!(g.active.usage(), (0, 0));
    }
    #[test]
    fn chunks_crop_and_delete() {
        let mut g = Graphics::default();
        let at = (4, 3);
        g.process(0, b"Ga=T,i=4,s=2,v=1,f=24,m=1,c=2,r=2,p=7;/wAA", at);
        assert!(g.active.placements.is_empty());
        let e = g.process(0, b"Gm=0;AP8A", at);
        assert_eq!(e.reply.unwrap(), "\x1b_Gi=4,p=7;OK\x1b\\");
        assert_eq!((e.right, e.down), (2, 1));
        assert_eq!(
            g.active.placements[0].image.rgba,
            [255, 0, 0, 255, 0, 255, 0, 255]
        );
        g.process(0, b"Ga=p,i=4,p=7,x=1,w=1,C=1", at);
        assert_eq!(g.active.placements.len(), 1);
        assert_eq!(g.active.placements[0].source, [1, 0, 1, 1]);
        g.process(0, b"Ga=d,d=I,i=4", at);
        assert!(g.active.images.is_empty() && g.active.placements.is_empty())
    }
    #[test]
    fn repeated_uploads_evict_old_images() {
        let mut g = Graphics::default();
        for i in 1..=600 {
            let seq = format!("Ga=T,f=24,s=1,v=1,i={i},q=2;AQID");
            g.process(0, seq.as_bytes(), (0, 0));
        }
        assert_eq!(g.active.images.len(), 128);
        assert_eq!(g.active.placements.len(), 128);
        g.process(0, b"Ga=t,m=1,i=9;AAAA", (0, 0));
        assert!(g.active.upload.is_some());
        g.process(0, b"Ga=d,d=A", (0, 0));
        assert!(g.active.upload.is_none() && g.active.images.is_empty());
    }
    #[test]
    fn invalid_data_and_query() {
        let mut g = Graphics::default();
        for raw in [
            b"Ga=q,t=f,i=1;YWJj".as_slice(),
            b"Ga=T,i=1,s=4294967295,v=1;AAAA",
            b"Ga=T,f=100,i=1;AAAA",
        ] {
            assert!(g.process(0, raw, (0, 0)).reply.unwrap().contains(";E"));
        }
        assert!(
            g.process(0, b"Ga=q,i=9,s=1,v=1,f=24;AAAA", (0, 0))
                .reply
                .unwrap()
                .contains(";OK")
        );
        assert!(g.active.images.is_empty())
    }
    #[test]
    fn png_and_compressed_rgb() {
        use std::io::Write;
        let mut g = Graphics::default();
        let mut png = Vec::new();
        let mut enc = png::Encoder::new(&mut png, 1, 1);
        enc.set_color(png::ColorType::Rgb);
        enc.write_header()
            .unwrap()
            .write_image_data(&[40, 50, 60])
            .unwrap();
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), Default::default());
        z.write_all(&[40, 50, 60]).unwrap();
        for (header, bytes) in [("f=100", png), ("f=24,s=1,v=1,o=z", z.finish().unwrap())] {
            let seq = format!("Ga=T,i=4,{header};{}", STANDARD.encode_to_string(bytes));
            assert!(
                g.process(0, seq.as_bytes(), (0, 0))
                    .reply
                    .unwrap()
                    .contains(";OK")
            );
            assert_eq!(g.active.placements[0].image.rgba, [40, 50, 60, 255]);
        }
    }
}

#[cfg(test)]
mod transport_tests {
    use super::*;
    fn send(g: &mut Graphics, s: &str) -> String {
        g.process(0, s.as_bytes(), (0, 0)).reply.unwrap_or_default()
    }

    #[test]
    fn feature_probes_for_transport_animation_and_indexed_colors() {
        let mut g = Graphics::default();
        assert_eq!(
            send(&mut g, "Ga=q,i=1,e=T,t=s,f=8,C=1,U=1"),
            "\x1b_Gi=1,e=T,C=1,U=1,f=8;OK\x1b\\"
        );
        g.configure_images(8, 16, true, 32, true, "");
        assert_eq!(
            send(&mut g, "Ga=q,i=2,e=f,t=s,r=1,X=1"),
            "\x1b_Gi=2,e=f,t=s,r=1,X=1;OK\x1b\\"
        );
        assert_eq!(
            send(&mut g, "Ga=q,i=3,e=c,c=2,r=1,C=1"),
            "\x1b_Gi=3,e=c,c=2,r=1,C=1;OK\x1b\\"
        );
        assert!(send(&mut g, "Ga=q,i=4,e=T,t=f").contains("e=T;OK"));
        assert!(send(&mut g, "Ga=q,i=4,e=a,s=3,v=1").contains("e=a,s=3,v=1"));
        assert!(g.active.images.is_empty());
    }
    #[test]
    fn indexed_formats_preserve_indices_and_alpha() {
        let mut g = Graphics::default();
        for (f, data, a) in [(8, "+A", 255), (16, "+IA", 128)] {
            assert!(send(&mut g, &format!("Ga=T,i=1,f={f},s=1,v=1;{data}")).contains("OK"));
            let img = &g.active.placements[0].image;
            assert!(img.indexed);
            assert_eq!((img.rgba[0], img.rgba[3]), (248, a));
            assert!(send(&mut g, "Ga=f,i=1,s=1,v=1;AAAAAA==").contains("ENOTSUP"));
        }
        assert!(send(&mut g, "Ga=T,i=1,I=12,s=1,v=1;AAAAAA==").contains("EINVAL"));
        assert_eq!(g.active.usage(), (1, 4));
    }
    #[test]
    fn both_screens_release_old_images_on_budget_change() {
        let mut g = Graphics::default();
        g.configure_images(8, 16, true, 2, false, "");
        let p = Params {
            id: 17,
            ..Default::default()
        };
        for _ in 0..2 {
            g.active
                .store(&p, Image::new(768, 512, vec![0; 768 * 512 * 4]).unwrap());
            std::mem::swap(&mut g.active, &mut g.inactive);
        }
        assert_eq!(g.active.usage().0, 1);
        assert_eq!(g.inactive.usage().0, 1);
        g.configure_images(8, 16, true, 1, false, "");
        assert_eq!(g.active.usage(), (0, 0));
        assert_eq!(g.inactive.usage(), (0, 0));
        g.reset();
        g.swap(true);
        assert_eq!(g.active.budget(), 1024 * 1024);
        g.active
            .store(&p, Image::new(512, 512, vec![0; 512 * 512 * 4]).unwrap());
        assert!(send(&mut g, "Ga=f,i=17,s=1,v=1;AAAAAA==").contains("ENOSPC"));
        g.configure_images(8, 16, true, 0, false, "");
        assert!(g.disabled);
        assert_eq!(g.active.usage(), (0, 0));
        assert!(send(&mut g, "Ga=T,i=1,s=1,v=1;AAAAAA==").is_empty());
    }
    #[test]
    fn upload_size_is_charged_before_growth() {
        let mut u = Upload::default();
        let data = [b'A'; 8192];
        for _ in 0..MAX_DATA / 6144 {
            assert!(u.append(&data));
            assert!(u.charged >= u.data.capacity());
        }
        assert!(!u.append(&data));
        assert!(u.charged <= MAX_DATA);
    }
}
