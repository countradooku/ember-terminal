//! Form word-sized shaping runs without rewriting grid data, selection
//! boundaries, hyperlinks or terminal coordinates.
use super::{Cell, F, Point};
use unicode_script::{Script, UnicodeScript};
pub(super) const MAX_COLUMNS: usize = 31;
fn script(c: char) -> Option<Script> {
    use Script::*;
    if c < '\u{590}' || matches!(c,'\u{3400}'..='\u{9fff}'|'\u{ac00}'..='\u{d7a3}') {
        return None;
    }
    let script = c.script();
    if matches!(
        script,
        Arabic
            | Hebrew
            | Thaana
            | Syriac
            | Bengali
            | Devanagari
            | Gujarati
            | Gurmukhi
            | Khmer
            | Kannada
            | Lao
            | Malayalam
            | Myanmar
            | Oriya
            | Sinhala
            | Tamil
            | Telugu
            | Thai
            | Tibetan
            | Mongolian
    ) && c.is_alphabetic()
    {
        Some(script)
    } else {
        None
    }
}
pub(super) fn word(
    cells: &[(Point, Cell)],
    cursor: Option<Point>,
    limit: usize,
    text: &mut String,
) -> Option<(usize, u8)> {
    let (origin, first) = cells.first()?;
    let script_id = script(first.c)?;
    let mut columns = 0;
    let mut leaders = 0usize;
    text.clear();
    for (point, cell) in cells.iter().take(MAX_COLUMNS) {
        if point.line != origin.line {
            break;
        }
        if cell.flags.contains(F::WIDE_CHAR_SPACER) {
            continue;
        }
        let width = 1 + usize::from(cell.flags.contains(F::WIDE_CHAR));
        if point.column.0 != origin.column.0 + columns
            || columns + width > limit.min(MAX_COLUMNS)
            || (cell.flags ^ first.flags).intersects(!F::WIDE_CHAR)
            || cell.bg != first.bg
            || cell.fg != first.fg
            || cell.hyperlink().is_some()
            || script(cell.c) != Some(script_id)
        {
            break;
        }
        if let Some(at) = cursor
            && at.line == point.line
            && (point.column.0..point.column.0 + width).contains(&at.column.0)
        {
            break;
        }
        let marks = cell.zerowidth().unwrap_or_default();
        if text.len() + cell.c.len_utf8() + marks.len() * 4 > 256 {
            break;
        }
        text.push(cell.c);
        text.extend(marks);
        columns += width;
        leaders += 1;
    }
    (leaders > 1).then_some((leaders.saturating_sub(1), columns as u8))
}
#[cfg(test)]
mod tests {
    use super::*;
    use alacritty_terminal::index::{Column, Line};
    fn cells(s: &str) -> Vec<(Point, Cell)> {
        s.chars()
            .enumerate()
            .map(|(i, c)| {
                (
                    Point::new(Line(1), Column(i)),
                    Cell {
                        c,
                        ..Default::default()
                    },
                )
            })
            .collect()
    }
    #[test]
    fn word_stops_at_cursor_styles_script_changes_and_grid_edges() {
        let mut line = cells("مرحبا123");
        let mut text = String::new();
        assert_eq!(word(&line, None, 80, &mut text), Some((4, 5)));
        assert_eq!(text, "مرحبا");
        assert_eq!(word(&line, Some(line[2].0), 80, &mut text), Some((1, 2)));
        assert_eq!(word(&line, None, 1, &mut text), None);
        line[3].1.flags |= F::BOLD;
        assert_eq!(word(&line, None, 80, &mut text), Some((2, 3)));
        line[1].0.column = Column(2);
        assert!(word(&line, None, 80, &mut text).is_none());
        let long = cells(&"م".repeat(300));
        assert_eq!(word(&long, None, 1000, &mut text), Some((30, 31)));
        assert!(word(&cells("ascii"), None, 8, &mut text).is_none());
    }
    #[test]
    fn includes_marks_and_excludes_spacers() {
        let mut line = cells("क ष");
        line[0].1.flags |= F::WIDE_CHAR;
        line[0].1.push_zerowidth('ा');
        line[1].1.flags |= F::WIDE_CHAR_SPACER;
        let mut text = String::new();
        assert_eq!(word(&line, None, 3, &mut text), Some((1, 3)));
        assert_eq!(text, "काष");
    }
}
