#![forbid(unsafe_code)]
//! Reconstruct selected text from the grid. Never replay raw output commands.
use alacritty_terminal::{
    Term,
    event::EventListener,
    grid::Dimensions,
    index::{Boundary, Column, Line, Point, Side},
    selection::{Selection, SelectionType},
    term::{
        cell::{Cell, Flags as F, LineLength},
        color::Colors,
    },
};
use anyhow::{Result, ensure};
use ember_config::CopyFormat;
use ember_theme::{Theme, dim};
use std::fmt::Write;

mod adjust;
pub use adjust::{Motion, adjust};

const PLAIN_LIMIT: usize = 32 * 1024 * 1024;
const STYLED_LIMIT: usize = 16 * 1024 * 1024;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Selection,
    Viewport,
    History,
}

#[derive(Default, Debug)]
pub struct Contents {
    pub plain: String,
    pub styled: Option<String>,
}
#[derive(Clone, Copy, PartialEq)]
struct Style {
    fg: u32,
    bg: u32,
    flags: F,
    underline: Option<u32>,
}
impl Style {
    fn new(cell: &Cell, colors: &Colors, theme: &Theme) -> Self {
        let mut fg = theme.resolve(colors, cell.fg);
        let mut bg = theme.resolve(colors, cell.bg);
        if cell.flags.contains(F::DIM) {
            fg = dim(fg)
        }
        if cell.flags.contains(F::INVERSE) {
            std::mem::swap(&mut fg, &mut bg)
        }
        let flags = cell.flags & (F::BOLD | F::ITALIC | F::ALL_UNDERLINES | F::STRIKEOUT);
        let underline = cell.underline_color().map(|c| theme.resolve(colors, c));
        Self {
            fg,
            bg,
            flags,
            underline,
        }
    }
    fn line(self) -> (u8, &'static str) {
        if self.flags.contains(F::DOUBLE_UNDERLINE) {
            (2, "double")
        } else if self.flags.contains(F::UNDERCURL) {
            (3, "wavy")
        } else if self.flags.contains(F::DOTTED_UNDERLINE) {
            (4, "dotted")
        } else if self.flags.contains(F::DASHED_UNDERLINE) {
            (5, "dashed")
        } else {
            (1, "solid")
        }
    }
    fn html(self, out: &mut String) {
        write!(
            out,
            "<span style=\"color:#{:06x};background-color:#{:06x}",
            self.fg, self.bg
        )
        .unwrap();
        if self.flags.contains(F::BOLD) {
            out.push_str(";font-weight:bold")
        }
        if self.flags.contains(F::ITALIC) {
            out.push_str(";font-style:italic")
        }
        if self.flags.intersects(F::ALL_UNDERLINES | F::STRIKEOUT) {
            out.push_str(";text-decoration:");
            if self.flags.contains(F::STRIKEOUT) {
                out.push_str("line-through ")
            }
            if self.flags.intersects(F::ALL_UNDERLINES) {
                out.push_str("underline ");
                out.push_str(self.line().1);
                if let Some(c) = self.underline {
                    write!(out, " #{c:06x}").unwrap()
                }
            }
        }
        out.push_str("\">")
    }
    fn vt(self, out: &mut String) {
        out.push_str("\x1b[0");
        if self.flags.contains(F::BOLD) {
            out.push_str(";1")
        }
        if self.flags.contains(F::ITALIC) {
            out.push_str(";3")
        }
        if self.flags.contains(F::STRIKEOUT) {
            out.push_str(";9")
        }
        if self.flags.intersects(F::ALL_UNDERLINES) {
            write!(out, ";4:{}", self.line().0).unwrap()
        }
        let mut rgb = |prefix: u8, c: u32| {
            let [_, r, g, b] = c.to_be_bytes();
            write!(out, ";{prefix};2;{r};{g};{b}").unwrap()
        };
        rgb(38, self.fg);
        rgb(48, self.bg);
        if let Some(c) = self.underline {
            rgb(58, c)
        }
        out.push('m')
    }
}
struct Writer {
    data: Contents,
    prev: Option<Style>,
    format: CopyFormat,
    styled_limit: usize,
}
impl Writer {
    fn new(format: CopyFormat) -> Self {
        let styled = match format {
            CopyFormat::Plain => None,
            CopyFormat::Vt => Some(String::new()),
            _ => Some("<pre style=\"font-family:monospace;white-space:pre\">".into()),
        };
        Self {
            data: Contents {
                plain: String::new(),
                styled,
            },
            prev: None,
            format,
            styled_limit: STYLED_LIMIT,
        }
    }
    fn cell(&mut self, c: &Cell, colors: &Colors, theme: &Theme) -> Result<()> {
        let start = self.data.plain.len();
        if c.flags.contains(F::HIDDEN) || (c.c.is_control() && c.c != '\t') {
            self.data.plain.push(' ');
            if c.flags.contains(F::WIDE_CHAR) {
                self.data.plain.push(' ')
            }
        } else {
            self.data.plain.push(c.c);
            self.data.plain.extend(
                c.zerowidth()
                    .unwrap_or_default()
                    .iter()
                    .filter(|v| !v.is_control()),
            )
        }
        ensure!(self.data.plain.len() <= PLAIN_LIMIT, "Text exceeds 32 MiB");
        let Some(out) = &mut self.data.styled else {
            return Ok(());
        };
        let style = Style::new(c, colors, theme);
        if self.prev != Some(style) {
            if self.format == CopyFormat::Vt {
                style.vt(out)
            } else {
                if self.prev.is_some() {
                    out.push_str("</span>")
                }
                style.html(out);
            }
            self.prev = Some(style);
        }
        let text = &self.data.plain[start..];
        if self.format == CopyFormat::Vt {
            out.push_str(text)
        } else {
            for ch in text.chars() {
                match ch {
                    '&' => out.push_str("&amp;"),
                    '<' => out.push_str("&lt;"),
                    '>' => out.push_str("&gt;"),
                    _ => out.push(ch),
                }
            }
        }
        self.limit()
    }
    fn limit(&mut self) -> Result<()> {
        if self
            .data
            .styled
            .as_ref()
            .is_some_and(|s| s.len() + 16 > self.styled_limit)
        {
            ensure!(
                self.format == CopyFormat::Mixed,
                "Styled text exceeds 16 MiB"
            );
            self.data.styled = None;
        }
        Ok(())
    }
    fn newline(&mut self) -> Result<()> {
        ensure!(self.data.plain.len() < PLAIN_LIMIT, "Text exceeds 32 MiB");
        self.data.plain.push('\n');
        if let Some(s) = &mut self.data.styled {
            s.push('\n')
        }
        self.limit()
    }
    fn finish(mut self) -> Contents {
        if let Some(out) = &mut self.data.styled {
            if self.format == CopyFormat::Vt {
                out.push_str("\x1b[0m")
            } else {
                if self.prev.is_some() {
                    out.push_str("</span>")
                }
                out.push_str("</pre>")
            }
        }
        self.data
    }
}
pub fn extract<T: EventListener>(
    term: &Term<T>,
    theme: &Theme,
    source: Source,
    format: CopyFormat,
) -> Result<Option<Contents>> {
    let (a, b, block, lines) = if source == Source::Selection {
        let Some(sel) = term.selection.as_ref() else {
            return Ok(None);
        };
        let Some(range) = sel.to_range(term) else {
            return Ok(None);
        };
        (
            range.start,
            range.end,
            range.is_block,
            sel.ty == SelectionType::Lines,
        )
    } else {
        let (top, bottom) = if source == Source::Viewport {
            let top = Line(-(term.grid().display_offset() as i32));
            (top, top + term.screen_lines() - 1)
        } else {
            (term.topmost_line(), term.bottommost_line())
        };
        (
            Point::new(top, Column(0)),
            Point::new(bottom, term.last_column()),
            false,
            false,
        )
    };
    let mut writer = Writer::new(format);
    for y in a.line.0..=b.line.0 {
        let line = Line(y);
        let row = &term.grid()[line];
        let last = term.last_column();
        let mut left = if block || line == a.line {
            a.column.0.min(last.0)
        } else {
            0
        };
        let right = if block || line == b.line {
            b.column.min(last)
        } else {
            last
        };
        if left > 0 && row[Column(left)].flags.contains(F::WIDE_CHAR_SPACER) {
            left -= 1
        }
        let mut end = row.line_length().0.min(right.0 + 1);
        if block {
            while end > left {
                let c = &row[Column(end - 1)];
                if !c.c.is_whitespace() || c.zerowidth().is_some() {
                    break;
                }
                end -= 1
            }
        }
        let mut tab = false;
        for x in left..end {
            let col = Column(x);
            let c = &row[col];
            if tab && !term.is_tab_stop(col) && c.c == ' ' {
                continue;
            }
            tab = c.c == '\t';
            if c.flags
                .intersects(F::WIDE_CHAR_SPACER | F::LEADING_WIDE_CHAR_SPACER)
            {
                continue;
            }
            writer.cell(c, term.colors(), theme)?;
        }
        if right == last
            && (line == b.line || (block && left != 0))
            && line < term.bottommost_line()
            && row[last].flags.contains(F::LEADING_WIDE_CHAR_SPACER)
        {
            let next = &term.grid()[line + 1i32][Column(0)];
            if next.flags.contains(F::WIDE_CHAR) {
                writer.cell(next, term.colors(), theme)?
            }
        }
        if (line != b.line && (block || !row[last].flags.contains(F::WRAPLINE)))
            || (line == b.line && lines)
        {
            writer.newline()?
        }
    }
    Ok(Some(writer.finish()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use alacritty_terminal::{event::VoidListener, term::test::TermSize, vte::ansi::Processor};
    fn make(cols: usize, rows: usize, data: &str) -> Term<VoidListener> {
        let mut term = Term::new(Default::default(), &TermSize::new(cols, rows), VoidListener);
        let mut parser: Processor = Processor::new();
        parser.advance(&mut term, data.as_bytes());
        term
    }
    fn select(term: &mut Term<VoidListener>, a: (i32, usize), b: (i32, usize), ty: SelectionType) {
        let mut s = Selection::new(ty, Point::new(Line(a.0), Column(a.1)), Side::Left);
        s.update(Point::new(Line(b.0), Column(b.1)), Side::Right);
        s.include_all();
        term.selection = Some(s)
    }
    fn get(term: &Term<VoidListener>, format: CopyFormat) -> Contents {
        extract(
            term,
            &Theme::new(&Default::default()),
            Source::Selection,
            format,
        )
        .unwrap()
        .unwrap()
    }
    #[test]
    fn escaped_markup_and_color_runs() {
        let mut t = make(
            60,
            2,
            "<b>&\x1b[1;3;4;38;2;17;34;51mA👩🏽‍💻\x1b[0m\x1b[8msecret\x1b[0m!",
        );
        select(&mut t, (0, 0), (0, 59), SelectionType::Simple);
        let copy = get(&t, CopyFormat::Mixed);
        assert_eq!(copy.plain, "<b>&A👩🏽‍💻      !");
        let html = copy.styled.unwrap();
        assert!(
            html.contains("&lt;b&gt;&amp;")
                && html.contains("color:#112233")
                && html.contains("font-weight:bold")
                && html.contains("underline")
        );
        assert!(!html.contains("<b>") && !html.contains("secret"));
        assert_eq!(html.matches("<span").count(), 3);
        assert!(html.ends_with("</span></pre>"));
    }
    #[test]
    fn vt_only_emits_sgr_and_roundtrips() {
        let mut t = make(
            50,
            1,
            "\x1b]8;;https://example.org\x1b\\\x1b[9;48;2;11;222;33mHi!\x1b]8;;\x1b\\",
        );
        select(&mut t, (0, 0), (0, 2), SelectionType::Simple);
        let vt = get(&t, CopyFormat::Vt).styled.unwrap();
        assert!(vt.ends_with("\x1b[0m") && !vt.contains("example") && !vt.contains(']'));
        let mut parsed = make(50, 1, &vt);
        select(&mut parsed, (0, 0), (0, 2), SelectionType::Simple);
        assert_eq!(get(&parsed, CopyFormat::Plain).plain, "Hi!");
        let p = Point::new(Line(0), Column(0));
        assert_eq!(t.grid()[p].bg, parsed.grid()[p].bg);
        assert!(parsed.grid()[p].flags.contains(F::STRIKEOUT))
    }
    #[test]
    fn selection_parity_tabs_soft_wrap_block_and_lines() {
        for data in [
            "a\tb\r\nhello",
            "first line with wrap 中🙂",
            "é🇷🇴\r\nend",
            "123456789中abc",
        ] {
            let mut t = make(10, 4, data);
            for ty in [
                SelectionType::Simple,
                SelectionType::Lines,
                SelectionType::Block,
                SelectionType::Semantic,
            ] {
                for col in 0..10 {
                    select(&mut t, (0, col), (2, 9), ty);
                    assert_eq!(
                        t.selection_to_string().unwrap(),
                        get(&t, CopyFormat::Mixed).plain,
                        "{data} {ty:?} {col}"
                    );
                }
            }
        }
    }
    #[test]
    fn move_reversed_edge_and_preserve_block() {
        let mut t = make(12, 3, "hello world\r\nsample text");
        adjust(&mut t, Motion::Left);
        assert!(t.selection.is_none());
        select(&mut t, (0, 4), (0, 2), SelectionType::Simple);
        adjust(&mut t, Motion::Left);
        assert_eq!(get(&t, CopyFormat::Plain).plain, "ello");
        adjust(&mut t, Motion::Home);
        assert_eq!(get(&t, CopyFormat::Plain).plain, "hello");
        select(&mut t, (1, 0), (0, 2), SelectionType::Block);
        adjust(&mut t, Motion::Right);
        assert_eq!(get(&t, CopyFormat::Plain).plain, "hell\nsamp");
        select(&mut t, (0, 0), (0, 2), SelectionType::Simple);
        adjust(&mut t, Motion::LineEnd);
        assert_eq!(get(&t, CopyFormat::Plain).plain, "hello world");
    }
    #[test]
    fn mixed_overflow_falls_back_to_plain_html_fails() {
        let t = make(12, 1, "a");
        for format in [CopyFormat::Mixed, CopyFormat::Html] {
            let mut w = Writer::new(format);
            w.styled_limit = 48;
            let result = w.cell(
                &t.grid()[Line(0)][Column(0)],
                t.colors(),
                &Theme::new(&Default::default()),
            );
            if format == CopyFormat::Html {
                assert!(result.is_err())
            } else {
                result.unwrap();
                assert!(w.data.styled.is_none());
                assert_eq!(w.data.plain, "a")
            }
        }
    }
}
