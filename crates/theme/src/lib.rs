#![forbid(unsafe_code)]
use alacritty_terminal::{
    term::color::Colors,
    vte::ansi::{Color, Rgb},
};
use ember_config::Settings;
const ANSI: [u32; 16] = [
    0x262b35, 0xf48786, 0x93d6a5, 0xf2c078, 0x82b3ff, 0xcba6ff, 0x74d6d1, 0xd3dbeb, 0x79849b,
    0xffa5a2, 0xb0f0b2, 0xffdba0, 0xaccdff, 0xe1bbff, 0x99f4e3, 0xffffff,
];

fn packed(c: Rgb) -> u32 {
    u32::from_be_bytes([0, c.r, c.g, c.b])
}
pub fn rgb(n: u32) -> Rgb {
    let [_, r, g, b] = n.to_be_bytes();
    Rgb { r, g, b }
}
pub fn dim(c: u32) -> u32 {
    ((c & 0xfefefe) >> 1) + ((c & 0xfcfcfc) >> 2)
}
#[derive(Clone)]
pub struct Theme {
    pub palette: [u32; 269],
    pub fg: u32,
    pub bg: u32,
    pub accent: u32,
    pub selection: u32,
}
impl Theme {
    pub fn new(s: &Settings) -> Self {
        let hex = |s: &str| u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap();
        let (fg, bg, accent, selection) = (
            hex(&s.foreground),
            hex(&s.background),
            hex(&s.accent),
            hex(&s.selection),
        );
        let mut palette = [0; 269];
        palette[..16].copy_from_slice(&ANSI);
        for (i, c) in s.palette.iter().enumerate() {
            palette[i] = hex(c)
        }
        let levels = [0, 95, 135, 175, 215, 255];
        for i in 0..216 {
            palette[16 + i] = (levels[i / 36] << 16) | (levels[i / 6 % 6] << 8) | levels[i % 6]
        }
        for i in 0..24 {
            palette[232 + i] = 0x010101 * (8 + i as u32 * 10)
        }
        palette[256] = fg;
        palette[257] = bg;
        palette[258] = accent;
        for i in 0..8 {
            palette[259 + i] = dim(palette[i])
        }
        palette[267] = fg;
        palette[268] = dim(fg);
        Self {
            palette,
            fg,
            bg,
            accent,
            selection,
        }
    }
    /// Kitty indexed images use the first 248 SGR entries, then live UI colors.
    pub fn image_palette(&self, colors: &Colors) -> [u32; 256] {
        std::array::from_fn(|i| match i {
            248 | 253 => self.index(colors, 257),
            249 | 255 => self.index(colors, 256),
            250 => self.selection,
            251 => self.on_selection(),
            252 => self.index(colors, 258),
            254 => self.accent,
            _ => self.index(colors, i),
        })
    }
    pub fn on_selection(&self) -> u32 {
        let [_, r, g, b] = self.selection.to_be_bytes();
        if 299 * u32::from(r) + 587 * u32::from(g) + 114 * u32::from(b) < 141000 {
            0xffffff
        } else {
            0x101318
        }
    }
    pub fn dark(&self) -> bool {
        let [_, r, g, b] = self.bg.to_be_bytes();
        299 * u32::from(r) + 587 * u32::from(g) + 114 * u32::from(b) < 128000
    }
    pub fn index(&self, colors: &Colors, i: usize) -> u32 {
        if i >= 269 {
            return self.fg;
        }
        colors[i].map_or(self.palette[i], packed)
    }
    pub fn resolve(&self, colors: &Colors, c: Color) -> u32 {
        match c {
            Color::Named(n) => self.index(colors, n as _),
            Color::Indexed(i) => self.index(colors, i as _),
            Color::Spec(rgb) => packed(rgb),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn xterm_cube() {
        let t = Theme::new(&Settings::default());
        assert_eq!(t.palette[196], 0xff0000);
        assert_eq!(t.palette[255], 0xeeeeee);
    }
}
