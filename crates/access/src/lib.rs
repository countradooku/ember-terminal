#![forbid(unsafe_code)]
//! Linux accessibility. Build only on demand, from visible cells, without
//! consulting PTY input, history, clipboard contents or command arguments.
pub use accesskit::{
    Action, ActionData, ActionRequest, Live, Node, NodeId, Role, TreeId, TreeUpdate,
};
use accesskit::{TextDirection, TextPosition, TextSelection, TreeInfo};
pub use accesskit_winit::{Adapter, Event, WindowEvent};
use alacritty_terminal::{
    Term,
    event::EventListener,
    grid::Dimensions,
    index::{Column, Line, Point},
    term::cell::{Flags, LineLength},
    vte::ansi::CursorShape,
};
use ember_layout::{Metrics, Rect};

const ROOT: NodeId = NodeId(1);
pub fn pane_id(id: u64) -> NodeId {
    NodeId((1 << 62) | (id << 24))
}
pub fn tab_id(id: u64) -> NodeId {
    NodeId((1 << 61) | id)
}

pub fn bounds(r: Rect) -> accesskit::Rect {
    accesskit::Rect::new(
        f64::from(r.x),
        f64::from(r.y),
        f64::from(r.x + r.w),
        f64::from(r.y + r.h),
    )
}

const RUN: usize = 240;
fn field_run(i: usize) -> NodeId {
    NodeId((1 << 58) + i as u64)
}
pub fn select_field(value: &mut ember_text::field::Field, selection: TextSelection) -> bool {
    let count = value.chars().count();
    let offset = |pos: TextPosition| {
        let run = pos.node.0.checked_sub(field_run(0).0)? as usize;
        if run > count.saturating_sub(1) / RUN || pos.character_index > RUN {
            return None;
        }
        Some(run * RUN + pos.character_index)
    };
    match (offset(selection.anchor), offset(selection.focus)) {
        (Some(a), Some(b)) => value.select(a, b),
        _ => false,
    }
}

pub struct WindowTree {
    root: Node,
    nodes: Vec<(NodeId, Node)>,
    focus: NodeId,
    remaining: usize,
}
impl WindowTree {
    pub fn new(name: &str, area: Rect) -> Self {
        let mut root = Node::new(Role::Window);
        root.set_label(name);
        root.set_bounds(bounds(area));
        Self {
            root,
            nodes: vec![],
            focus: ROOT,
            remaining: 512 * 1024,
        }
    }
    pub fn add(&mut self, id: NodeId, node: Node, focus: bool) {
        if focus {
            self.focus = id;
        }
        self.root.push_child(id);
        self.nodes.push((id, node));
    }
    pub fn button(&mut self, id: NodeId, label: &str, area: Rect) {
        let mut button = Node::new(Role::Button);
        button.set_label(label);
        button.set_bounds(bounds(area));
        button.add_action(Action::Click);
        self.add(id, button, false);
    }
    pub fn tab(&mut self, id: NodeId, label: &str, area: Rect, active: bool, focus: bool) {
        let mut button = Node::new(Role::Tab);
        button.set_label(label);
        button.set_bounds(bounds(area));
        button.set_selected(active);
        button.add_action(Action::Click);
        button.add_action(Action::Focus);
        self.add(id, button, focus);
    }
    pub fn status(&mut self, label: &str) {
        let mut node = Node::new(Role::Status);
        node.set_label(label);
        node.set_live(Live::Polite);
        self.add(NodeId(2), node, false);
    }
    pub fn finish(mut self) -> TreeUpdate {
        self.nodes.push((ROOT, self.root));
        let mut info = TreeInfo::new(ROOT);
        info.toolkit_name = Some("Ember".into());
        info.toolkit_version = Some(env!("CARGO_PKG_VERSION").into());
        TreeUpdate {
            nodes: self.nodes,
            tree: Some(info),
            tree_id: TreeId::ROOT,
            focus: self.focus,
        }
    }
    pub fn field(&mut self, label: &str, value: &ember_text::field::Field, area: Rect, cw: i32) {
        use ember_text::{UnicodeSegmentation, cluster_width};
        let mut field = Node::new(Role::TextInput);
        field.set_label(label);
        field.add_action(Action::SetValue);
        field.add_action(Action::SetTextSelection);
        field.add_action(Action::ReplaceSelectedText);
        field.set_bounds(bounds(area));
        field.set_value(&**value);
        let mut space = true;
        let mut cells = value
            .graphemes(true)
            .flat_map(|g| {
                let w = cluster_width(g) as i32 * cw;
                g.chars()
                    .enumerate()
                    .map(move |(i, c)| (c, if i == 0 { w } else { 0 }))
            })
            .peekable();
        let scroll = value.view((area.w / cw.max(1)).max(0) as usize).start as i32 * cw;
        let mut x = area.x - scroll;
        let mut base = 0;
        loop {
            let id = field_run(base);
            let mut run = Run::default();
            let start = x;
            for _ in 0..RUN {
                let Some((c, w)) = cells.next() else { break };
                run.push(c, &[], x - start, w, &mut space);
                x += w;
            }
            let mut text = run.node(Rect {
                x: start,
                w: (x - start).max(1),
                ..area
            });
            if base > 0 {
                text.set_previous_on_line(field_run(base - 1));
            }
            let more = cells.peek().is_some();
            if more {
                text.set_next_on_line(field_run(base + 1));
            }
            self.nodes.push((id, text));
            field.push_child(id);
            if !more {
                break;
            }
            base += 1;
        }
        let position = |pos: usize| {
            let row = (pos / RUN).min(base);
            TextPosition {
                node: field_run(row),
                character_index: pos - row * RUN,
            }
        };
        let (a, b) = value.offsets();
        field.set_text_selection(TextSelection {
            anchor: position(a),
            focus: position(b),
        });
        self.add(NodeId(6), field, true);
    }
    pub fn terminal<T: EventListener>(&mut self, term: &Term<T>, pane: Pane<'_>, metrics: Metrics) {
        let mut node = Node::new(Role::Terminal);
        node.set_label(pane.label);
        node.set_bounds(bounds(pane.area));
        node.add_action(Action::Focus);
        node.add_action(Action::SetTextSelection);
        if pane.read_only {
            node.set_read_only()
        }
        let parent = pane_id(pane.id);
        let cursor = term.renderable_content().cursor;
        let selection = term
            .selection
            .as_ref()
            .and_then(|v| v.to_range(term))
            .filter(|r| !r.is_block);
        let mut caret = None;
        let mut selected: Option<TextSelection> = None;
        let identity = ember_bidi::Layout::default();
        let layout = pane.layout.unwrap_or(&identity);
        let mut whitespace = true;
        let Metrics { cw, ch, pad } = metrics;
        let max_cols = term
            .columns()
            .min(((pane.area.w - 2 * pad) / cw).max(0) as usize);
        let rows = term
            .screen_lines()
            .min(((pane.area.h - 2 * pad) / ch).max(0) as usize);
        let offset = term.grid().display_offset() as i32;
        for row in 0..rows {
            // Reserve enough room for the largest possible cell before reading it.
            if self.remaining < 72 * max_cols || self.nodes.len() + max_cols > 16384 {
                node.set_description("Large viewport, text truncated");
                break;
            }
            let line = Line(row as i32 - offset);
            let cells = &term.grid()[line];
            let has_cursor = cursor.point.line == line && cursor.shape != CursorShape::Hidden;
            let col_end = cells
                .line_length()
                .0
                .max(if has_cursor { cursor.point.column.0 } else { 0 })
                .min(max_cols);
            let y = pane.area.y + pad + row as i32 * ch;
            let map = layout.row(line.0);
            let mut start = 0;
            let mut previous = None;
            let run_id = |col: usize| NodeId(parent.0 + ((row as u64) << 12) + col as u64 + 1);
            loop {
                // A text run has one direction. Keep it in logical reading order,
                // position it in the visual row and never bisect a wide glyph.
                let level = map.level(start);
                let rtl = level & 1 != 0;
                let limit = (start + 240).min(col_end);
                let mut end = if layout.empty() {
                    limit
                } else {
                    (start + 1..limit)
                        .find(|&col| map.level(col) != level)
                        .unwrap_or(limit)
                };
                if end < col_end
                    && end > start + 1
                    && cells[Column(end)].flags.contains(Flags::WIDE_CHAR_SPACER)
                {
                    end -= 1;
                }
                let mut run = Run::default();
                let id = run_id(start);
                for col in start..end {
                    let point = Point::new(line, Column(col));
                    let cell = &cells[Column(col)];
                    if cell
                        .flags
                        .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
                    {
                        continue;
                    }
                    let wide = usize::from(cell.flags.contains(Flags::WIDE_CHAR));
                    let position = TextPosition {
                        node: id,
                        character_index: run.lengths.len(),
                    };
                    if has_cursor && (col..=col + wide).contains(&cursor.point.column.0) {
                        caret = Some(position)
                    }
                    if selection.is_some_and(|s| {
                        s.contains(point)
                            || (wide > 0 && s.contains(Point::new(line, Column(col + 1))))
                    }) {
                        let range = selected.get_or_insert(TextSelection {
                            anchor: position,
                            focus: position,
                        });
                        range.focus = TextPosition {
                            node: id,
                            character_index: position.character_index + 1,
                        };
                    }
                    let (c, marks) = if cell.flags.contains(Flags::HIDDEN) || cell.c.is_control() {
                        (' ', &[][..])
                    } else if cell.c == '\u{10eeee}' {
                        ('\u{fffc}', &[][..])
                    } else {
                        (cell.c, cell.zerowidth().unwrap_or_default())
                    };
                    run.push(
                        c,
                        marks,
                        (col - start) as i32 * cw,
                        (wide + 1) as i32 * cw,
                        &mut whitespace,
                    );
                }
                if end == col_end {
                    if has_cursor && cursor.point.column.0 >= col_end {
                        caret = Some(TextPosition {
                            node: id,
                            character_index: run.lengths.len(),
                        });
                    }
                    if row + 1 < rows && !cells[term.last_column()].flags.contains(Flags::WRAPLINE)
                    {
                        run.push('\n', &[], (end - start) as i32 * cw, 0, &mut whitespace)
                    }
                }
                let rect = Rect {
                    x: pane.area.x
                        + pad
                        + if rtl && end > start {
                            let last = end - 1;
                            let leader = last
                                - usize::from(
                                    last > start
                                        && cells[Column(last)]
                                            .flags
                                            .contains(Flags::WIDE_CHAR_SPACER),
                                );
                            map.visual(leader) as i32 * cw
                        } else {
                            map.visual(start) as i32 * cw
                        },
                    y,
                    w: ((end - start) as i32 * cw).max(1),
                    h: ch,
                };
                self.remaining = self.remaining.saturating_sub(run.value.len());
                let mut text = run.node(rect);
                if rtl {
                    text.set_text_direction(TextDirection::RightToLeft);
                }
                if let Some(prev) = previous {
                    text.set_previous_on_line(prev)
                }
                if end < col_end {
                    text.set_next_on_line(run_id(end))
                }
                node.push_child(id);
                self.nodes.push((id, text));
                if end == col_end {
                    break;
                }
                previous = Some(id);
                start = end;
            }
        }
        if let Some(range) = selected.or_else(|| {
            caret.map(|pos| TextSelection {
                anchor: pos,
                focus: pos,
            })
        }) {
            node.set_text_selection(range);
        }
        self.add(parent, node, pane.focused);
    }
}
/// Resolve an AT-SPI selection against visible logical cells. Text positions
/// include the run's originating row/column and count graphemes, not bytes.
pub fn select<T: EventListener>(term: &mut Term<T>, pane: u64, range: TextSelection) {
    use alacritty_terminal::{
        index::Side,
        selection::{Selection, SelectionType},
    };
    let at = |pos: TextPosition| {
        let n = pos.node.0.checked_sub(pane_id(pane).0 + 1)?;
        let row = (n >> 12) as usize;
        let mut col = (n & 4095) as usize;
        if row >= term.screen_lines() || col >= term.columns() || pos.character_index > 241 {
            return None;
        }
        let line = Line(row as i32 - term.grid().display_offset() as i32);
        let cells = &term.grid()[line];
        let mut left = pos.character_index;
        while col < term.columns() && left > 0 {
            if !cells[Column(col)]
                .flags
                .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
            {
                left -= 1;
            }
            col += 1;
        }
        while col < term.columns()
            && cells[Column(col)]
                .flags
                .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
        {
            col += 1;
        }
        Some(if col >= term.columns() {
            (Point::new(line, term.last_column()), Side::Right)
        } else {
            (Point::new(line, Column(col)), Side::Left)
        })
    };
    let (Some(a), Some(b)) = (at(range.anchor), at(range.focus)) else {
        return;
    };
    if a == b {
        term.selection = None;
        return;
    }
    let mut selection = Selection::new(SelectionType::Simple, a.0, a.1);
    selection.update(b.0, b.1);
    term.selection = Some(selection);
}

pub struct Pane<'a> {
    pub layout: Option<&'a ember_bidi::Layout>,
    pub label: &'a str,
    pub id: u64,
    pub area: Rect,
    pub focused: bool,
    pub read_only: bool,
}
#[derive(Default)]
struct Run {
    value: String,
    lengths: Vec<u8>,
    positions: Vec<f32>,
    widths: Vec<f32>,
    words: Vec<u8>,
}
impl Run {
    fn push(&mut self, c: char, marks: &[char], pos: i32, width: i32, space: &mut bool) {
        if *space && !c.is_whitespace() {
            self.words.push(self.lengths.len() as u8)
        }
        *space = c.is_whitespace();
        let n = self.value.len();
        self.value.push(c);
        self.value.extend(marks);
        self.lengths.push((self.value.len() - n) as u8);
        self.positions.push(pos as f32);
        self.widths.push(width as f32);
    }
    fn node(self, rect: Rect) -> Node {
        let mut node = Node::new(Role::TextRun);
        node.set_bounds(bounds(rect));
        node.set_text_direction(TextDirection::LeftToRight);
        node.set_value(self.value);
        node.set_character_lengths(self.lengths);
        node.set_character_positions(self.positions);
        node.set_character_widths(self.widths);
        node.set_word_starts(self.words);
        node
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use alacritty_terminal::{event::VoidListener, term::test::TermSize, vte::ansi::Processor};
    fn build(cols: usize, lines: usize, s: &str) -> TreeUpdate {
        let mut term = Term::new(
            Default::default(),
            &TermSize::new(cols, lines),
            VoidListener,
        );
        let mut p: Processor = Processor::new();
        p.advance(&mut term, s.as_bytes());
        let area = Rect {
            x: 0,
            y: 0,
            w: cols as i32 * 10,
            h: lines as i32 * 20,
        };
        let mut tree = WindowTree::new("Ember", area);
        tree.terminal(
            &term,
            Pane {
                layout: None,
                label: "Shell",
                area,
                id: 7,
                focused: true,
                read_only: false,
            },
            Metrics {
                cw: 10,
                ch: 20,
                pad: 0,
            },
        );
        tree.finish()
    }
    #[test]
    fn selection_uses_cluster_boundaries_and_validates_node_ids() {
        let mut term = Term::new(Default::default(), &TermSize::new(12, 3), VoidListener);
        let mut parser: Processor = Processor::new();
        parser.advance(&mut term, "a中e\u{301}abc".as_bytes());
        let mut range = TextSelection {
            anchor: TextPosition {
                node: NodeId(pane_id(7).0 + 1),
                character_index: 1,
            },
            focus: TextPosition {
                node: NodeId(pane_id(7).0 + 1),
                character_index: 3,
            },
        };
        select(&mut term, 7, range);
        assert_eq!(term.selection_to_string().as_deref(), Some("中e\u{301}"));
        term.selection = None;
        select(&mut term, 8, range);
        assert!(term.selection.is_none());
        range.focus.character_index = usize::MAX;
        select(&mut term, 7, range);
        assert!(term.selection.is_none());
    }
    #[test]
    fn long_fields_have_distinct_linked_text_runs() {
        let mut tree = WindowTree::new(
            "Ember",
            Rect {
                x: 0,
                y: 0,
                w: 800,
                h: 600,
            },
        );
        tree.field(
            "Command",
            &"β".repeat(256).into(),
            Rect {
                x: 0,
                y: 0,
                w: 700,
                h: 30,
            },
            10,
        );
        let tree = tree.finish();
        let runs: Vec<_> = tree
            .nodes
            .iter()
            .filter(|(_, node)| node.role() == Role::TextRun)
            .collect();
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0].1.next_on_line(), Some(runs[1].0));
        assert_eq!(runs[1].1.previous_on_line(), Some(runs[0].0));
        assert_eq!(runs[1].1.character_lengths().len(), 16);
    }
    #[test]
    fn text_metrics_caret_and_conceal() {
        let tree = build(80, 2, "A👩🏾‍💻é \x1b[8msecret\x1b[0m!");
        assert_eq!(tree.focus, pane_id(7));
        let row = &tree.nodes[0].1;
        assert_eq!(row.value(), Some("A👩🏾‍💻é       !\n"));
        assert_eq!(&row.character_widths().unwrap()[..3], &[10., 20., 10.]);
        assert_eq!(
            row.character_lengths()
                .iter()
                .map(|n| *n as usize)
                .sum::<usize>(),
            row.value().unwrap().len()
        );
        assert_eq!(
            tree.nodes[2]
                .1
                .text_selection()
                .unwrap()
                .focus
                .character_index,
            11
        );
    }
    #[test]
    fn no_hidden_scrollback_or_soft_newlines() {
        let tree = build(6, 2, "hidden\r\nabcdefghi");
        let text = tree
            .nodes
            .iter()
            .filter_map(|(_, n)| n.value())
            .collect::<String>();
        assert_eq!(text, "abcdefghi");
        let tree = build(1024, 1, &"a ".repeat(500));
        assert!(tree.nodes.len() > 5);
        for (_, n) in tree.nodes.iter().filter(|(_, n)| n.role() == Role::TextRun) {
            assert!(n.character_lengths().len() <= 241);
        }
    }
}
