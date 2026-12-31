use super::*;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    Left,
    Right,
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
    LineStart,
    LineEnd,
}
impl Motion {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "left" => Self::Left,
            "right" => Self::Right,
            "up" => Self::Up,
            "down" => Self::Down,
            "page_up" => Self::PageUp,
            "page_down" => Self::PageDown,
            "home" => Self::Home,
            "end" => Self::End,
            "beginning_of_line" => Self::LineStart,
            "end_of_line" => Self::LineEnd,
            _ => return None,
        })
    }
}
/// Start from the inclusive range, keeping the anchor fixed for reversed drags.
pub fn adjust<T: EventListener>(term: &mut Term<T>, motion: Motion) {
    let Some(sel) = term.selection.as_ref() else {
        return;
    };
    let Some(range) = sel.to_range(term) else {
        return;
    };
    let (a, b) = sel.endpoints();
    let (mut anchor, mut edge) = if a > b {
        (range.end, range.start)
    } else {
        (range.start, range.end)
    };
    if range.is_block && (anchor.column > edge.column) != (a.column > b.column) {
        std::mem::swap(&mut anchor.column, &mut edge.column)
    }
    let top = Line(-(term.grid().display_offset() as i32));
    let height = term.screen_lines() as i32;
    use Motion::*;
    match motion {
        Left | Right => {
            if motion == Right {
                if term.grid()[edge].flags.contains(F::WIDE_CHAR) {
                    edge = edge.add(term, Boundary::Grid, 1)
                }
                edge = edge.add(term, Boundary::Grid, 1)
            } else {
                edge = edge.sub(term, Boundary::Grid, 1);
                if term.grid()[edge].flags.contains(F::WIDE_CHAR_SPACER) {
                    edge = edge.sub(term, Boundary::Grid, 1)
                }
            }
        }
        Up => edge.line -= 1,
        Down => edge.line += 1,
        PageUp => edge.line -= height,
        PageDown => edge.line += height,
        Home => edge = Point::new(top, Column(0)),
        End => edge = Point::new(top + height - 1, term.last_column()),
        LineStart => edge.column = Column(0),
        LineEnd => edge.column = term.last_column(),
    }
    edge = edge.grid_clamp(term, Boundary::Grid);
    let kind = if range.is_block {
        SelectionType::Block
    } else {
        SelectionType::Simple
    };
    let mut result = Selection::new(kind, anchor, Side::Left);
    result.update(edge, Side::Right);
    result.include_all();
    term.selection = Some(result);
    term.scroll_to_point(edge)
}
