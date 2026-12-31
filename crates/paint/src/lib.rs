#![forbid(unsafe_code)]
mod shaping;
use alacritty_terminal::{
    grid::Dimensions,
    index::Point,
    term::cell::{Cell, Flags as F},
    vte::ansi::{Color, CursorShape, NamedColor as Named},
};
use ember_gpu::Renderer;
use ember_session::Pane;
use ember_theme::{Theme, dim};
use std::sync::atomic::Ordering;
pub const BAR: u32 = 0x141820;
pub const MUTED: u32 = 0x9ca9be;
pub const TEXT: u32 = 0xe6ecf5;
pub const EDGE: u32 = 0x303743;
pub const PANEL: u32 = 0x222936;
#[derive(Default)]
pub struct Screen {
    cells: Vec<(Point, Cell)>,
    pub ime: (i32, i32),
    pub animation: Option<std::time::Instant>,
    pub blinking: bool,
    pub vi: bool,
    glide: ember_motion::Glide,
    pub glide_ms: u16,
    pub ligatures: bool,
    pub contextual_shaping: bool,
    word: String,
}
const PLACEHOLDER: char = '\u{10eeee}';
fn encoded_id(color: Color) -> u32 {
    match color {
        Color::Spec(rgb) => u32::from_be_bytes([0, rgb.r, rgb.g, rgb.b]),
        Color::Indexed(i) => i as u32,
        Color::Named(n) if (n as u32) < 16 => n as u32,
        _ => 0,
    }
}
impl Screen {
    pub fn reset_motion(&mut self) {
        self.glide.reset();
    }
    pub fn moving(&self) -> bool {
        self.glide.moving()
    }

    pub fn pane(&mut self, r: &mut Renderer, p: &Pane, theme: &Theme, active: bool, blink: bool) {
        p.listener.pending.store(false, Ordering::Relaxed);
        let area = p.area;
        let x0 = area.x + r.pad();
        let y0 = area.y + r.pad();
        let (cw, ch) = (r.cw, r.ch);
        self.cells.clear();
        // Keep shaping, texture uploads and Vulkan waits outside of the PTY critical section.
        let (cursor, offset, colors, selection, history, blinking, pictures) = {
            let mut t = p.term.lock();
            if let Some(at) = t.graphics.active.advance(std::time::Instant::now()) {
                self.animation = Some(self.animation.map_or(at, |n| n.min(at)));
            }
            let content = t.renderable_content();
            if active {
                self.vi = content
                    .mode
                    .contains(alacritty_terminal::term::TermMode::VI)
            }
            for entry in content.display_iter {
                let c = entry.cell;
                if c.c == ' '
                    && c.extra.is_none()
                    && c.bg == Color::Named(Named::Background)
                    && c.flags.is_empty()
                    && content.selection.is_none()
                    && entry.point != content.cursor.point
                {
                    continue;
                }
                self.cells.push((entry.point, c.clone()));
            }
            (
                content.cursor,
                content.display_offset,
                *content.colors,
                content.selection,
                t.history_size(),
                t.cursor_style().blinking,
                t.graphics.active.placements.clone(),
            )
        };
        let pictures = ember_graphics::resolve(
            pictures,
            self.cells
                .iter()
                .filter(|(_, c)| c.c == PLACEHOLDER && !c.flags.contains(F::HIDDEN))
                .map(|(point, c)| ember_graphics::Marker {
                    col: point.column.0 as i32,
                    row: point.line.0,
                    color: encoded_id(c.fg),
                    underline: c.underline_color().map_or(0, encoded_id),
                    marks: c.zerowidth().unwrap_or_default(),
                }),
        );
        let bg = theme.index(&colors, 257);
        let has_image = r.paint_wallpaper(area, bg);
        if !has_image && bg != theme.bg {
            r.rect(area.x, area.y, area.w, area.h, bg)
        }
        let viewport = ember_layout::Rect {
            x: x0,
            y: y0,
            w: area.w - 2 * r.pad(),
            h: area.h - 2 * r.pad(),
        };
        let front = pictures.partition_point(|p| p.z < 0);
        for picture in &pictures[..front] {
            r.picture(picture, viewport, offset as i32)
        }
        let cursor_color = theme.index(&colors, 258);
        let cx = x0 + cursor.point.column.0 as i32 * cw;
        let cy = y0 + (cursor.point.line.0 + offset as i32) * ch;
        let visible = cy >= y0 && cy + ch <= area.y + area.h;
        if active {
            self.ime = (cx, cy);
            self.blinking =
                p.ended.is_none() && blinking && visible && cursor.shape != CursorShape::Hidden
        }
        let shape = if p.ended.is_some()
            || !visible
            || cursor.shape == CursorShape::Hidden
            || (active && blinking && !blink)
        {
            CursorShape::Hidden
        } else if !active {
            CursorShape::HollowBlock
        } else {
            cursor.shape
        };
        let mut moving = false;
        let (cx, cy) = if active && shape != CursorShape::Hidden && offset == 0 {
            let at = self
                .glide
                .update((cx, cy), self.glide_ms, std::time::Instant::now());
            moving = self.glide.moving();
            at
        } else {
            if active {
                self.glide.reset()
            }
            (cx, cy)
        };
        let mut width = cw;
        let mut skip = 0;
        for (idx, (point, c)) in self.cells.iter().enumerate() {
            let f = c.flags;
            if f.intersects(F::WIDE_CHAR_SPACER | F::LEADING_WIDE_CHAR_SPACER) {
                continue;
            }
            let x = x0 + point.column.0 as i32 * cw;
            let y = y0 + (point.line.0 + offset as i32) * ch;
            let w = if f.contains(F::WIDE_CHAR) { 2 * cw } else { cw };
            if x + w > area.x + area.w || y + ch > area.y + area.h {
                continue;
            }
            let mut fg = theme.resolve(&colors, c.fg);
            let mut back = theme.resolve(&colors, c.bg);
            if f.contains(F::DIM) {
                fg = dim(fg)
            }
            if f.contains(F::INVERSE) {
                std::mem::swap(&mut fg, &mut back)
            }
            if selection.is_some_and(|s| s.contains(*point)) {
                back = theme.selection;
                fg = theme.on_selection()
            }
            if *point == cursor.point {
                width = w;
                if shape == CursorShape::Block && !moving {
                    fg = bg;
                    back = cursor_color
                }
            }
            if back != bg
                || (has_image
                    && (c.bg != Color::Named(Named::Background) || f.contains(F::INVERSE)))
            {
                r.background(x, y, w, ch, back)
            }
            if f.contains(F::HIDDEN) || c.c == PLACEHOLDER {
                continue;
            }
            let style = u8::from(f.contains(F::BOLD)) + 2 * u8::from(f.contains(F::ITALIC));
            if skip > 0 {
                skip -= 1
            } else if self.contextual_shaping
                && !c.c.is_ascii()
                && selection.is_none()
                && back == bg
                && c.bg == Color::Named(Named::Background)
                && !f.contains(F::INVERSE)
                && let Some((following, columns)) = shaping::word(
                    &self.cells[idx..],
                    (shape != CursorShape::Hidden).then_some(cursor.point),
                    ((area.x + area.w - x) / cw) as usize,
                    &mut self.word,
                )
            {
                skip = following;
                r.word((x, y), &self.word, columns, style, fg)
            } else if self.ligatures
                && operator(c.c)
                && c.extra.is_none()
                && !f.intersects(F::ALL_UNDERLINES | F::STRIKEOUT | F::INVERSE | F::WIDE_CHAR)
                && back == bg
                && selection.is_none()
                && *point != cursor.point
            {
                let mut tail = [' '; 7];
                for (j, (next, cell)) in self.cells[idx + 1..].iter().take(7).enumerate() {
                    if next.line != point.line
                        || next.column.0 != point.column.0 + j + 1
                        || *next == cursor.point
                        || !operator(cell.c)
                        || cell.flags != f
                        || cell.bg != c.bg
                        || cell.fg != c.fg
                        || cell.extra.is_some()
                    {
                        break;
                    }
                    tail[j] = cell.c;
                    skip += 1
                }
                r.glyph((x, y), c.c, &tail[..skip], (1 + skip) as u8, style, fg)
            } else if !matches!(c.c, '─'..='▟') || !box_glyph(r, x, y, c.c, fg) {
                r.glyph(
                    (x, y),
                    c.c,
                    c.zerowidth().unwrap_or_default(),
                    (w / cw) as u8,
                    style,
                    fg,
                )
            }
            if f.intersects(F::ALL_UNDERLINES) || c.hyperlink().is_some() {
                let u = c
                    .underline_color()
                    .map_or(fg, |c| theme.resolve(&colors, c));
                if f.intersects(F::DOTTED_UNDERLINE | F::DASHED_UNDERLINE | F::UNDERCURL) {
                    let d = if f.contains(F::DASHED_UNDERLINE) {
                        4
                    } else {
                        2
                    };
                    for i in (0..w).step_by(d) {
                        r.rect(
                            x + i,
                            y + ch
                                - 2
                                - if f.contains(F::UNDERCURL) {
                                    (i / 2) % 2
                                } else {
                                    0
                                },
                            d as i32 - 1,
                            1,
                            u,
                        )
                    }
                } else {
                    r.rect(x, y + ch - 2, w, 1, u)
                }
                if f.contains(F::DOUBLE_UNDERLINE) {
                    r.rect(x, y + ch - 4, w, 1, u)
                }
            }
            if f.contains(F::STRIKEOUT) {
                r.rect(x, y + ch / 2, w, 1, fg)
            }
        }
        let edge = |r: &mut Renderer, x, y, w, h| r.rect(x, y, w, h, cursor_color);
        let cx = cx.min(area.x + area.w - width);
        match shape {
            CursorShape::Block if moving => edge(r, cx, cy, width, ch),
            CursorShape::HollowBlock => {
                edge(r, cx, cy, width, 1);
                edge(r, cx, cy + ch - 1, width, 1);
                edge(r, cx, cy, 1, ch);
                edge(r, cx + width - 1, cy, 1, ch)
            }
            CursorShape::Beam => edge(r, cx, cy, 2, ch),
            CursorShape::Underline => edge(r, cx, cy + ch - 2, width, 2),
            _ => {}
        }
        for picture in &pictures[front..] {
            r.picture(picture, viewport, offset as i32)
        }
        if offset > 0 && history > 0 {
            let h = (area.h * p.size.num_lines as i32 / (history as i32 + p.size.num_lines as i32))
                .max(12);
            let start = ((area.h - h) as i64 * (history - offset) as i64 / history as i64) as i32;
            r.rect(area.x + area.w - 5, area.y + start, 3, h, theme.accent);
        }
    }
}
// Cell-aligned strokes avoid seams at fractional font metrics in TUI borders.
fn box_glyph(r: &mut Renderer, x: i32, y: i32, c: char, fg: u32) -> bool {
    let (w, h) = (r.cw, r.ch);
    let edges = match c {
        '─' | '━' => 3,
        '│' | '┃' => 12,
        '┌' | '┏' => 10,
        '┐' | '┓' => 9,
        '└' | '┗' => 6,
        '┘' | '┛' => 5,
        '├' | '┣' => 14,
        '┤' | '┫' => 13,
        '┬' | '┳' => 11,
        '┴' | '┻' => 7,
        '┼' | '╋' => 15,
        '▀' => {
            r.rect(x, y, w, h / 2, fg);
            return true;
        }
        '▁'..='█' => {
            let height = (h * (c as i32 - 0x2580) + 4) / 8;
            r.rect(x, y + h - height, w, height, fg);
            return true;
        }
        '▉'..='▏' => {
            let width = (w * (0x2590 - c as i32) + 4) / 8;
            r.rect(x, y, width, h, fg);
            return true;
        }
        '▐' => {
            let a = w - w / 2;
            r.rect(x + a, y, w - a, h, fg);
            return true;
        }
        '▔' => {
            r.rect(x, y, w, (h + 4) / 8, fg);
            return true;
        }
        '▕' => {
            let a = (w + 4) / 8;
            r.rect(x + w - a, y, a, h, fg);
            return true;
        }
        _ => return false,
    };
    let heavy = matches!(
        c,
        '━' | '┃' | '┏' | '┓' | '┗' | '┛' | '┣' | '┫' | '┳' | '┻' | '╋'
    );
    let t = (h / 16).max(1) * if heavy { 2 } else { 1 };
    let (a, b) = ((w - t) / 2, (h - t) / 2);
    if edges & 1 != 0 {
        r.rect(x, y + b, a + t, t, fg)
    }
    if edges & 2 != 0 {
        r.rect(x + a, y + b, w - a, t, fg)
    }
    if edges & 4 != 0 {
        r.rect(x + a, y, t, b + t, fg)
    }
    if edges & 8 != 0 {
        r.rect(x + a, y + b, t, h - b, fg)
    }
    true
}

fn operator(c: char) -> bool {
    matches!(
        c,
        '=' | '<'
            | '>'
            | '!'
            | '~'
            | '+'
            | '-'
            | '|'
            | '&'
            | '/'
            | '*'
            | ':'
            | '.'
            | '?'
            | '^'
            | '#'
    )
}
