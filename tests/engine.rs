use alacritty_terminal::{
    Term,
    event::VoidListener,
    grid::Dimensions,
    term::{Config, test::TermSize},
    vte::{
        Parser, Perform,
        ansi::{Handler, Processor},
    },
};

fn term(cols: usize, lines: usize) -> Term<VoidListener> {
    Term::new(
        Config {
            scrolling_history: 64,
            ..Config::default()
        },
        &TermSize::new(cols, lines),
        VoidListener,
    )
}
#[test]
fn batches_match_scalar_writes() {
    for cols in [2, 3, 7, 17, 80, 137] {
        let mut a = term(cols, 7);
        let mut b = term(cols, 7);
        let mut parser_a: Processor = Processor::new();
        let mut parser_b: Processor = Processor::new();
        let data = [
            "abcdef",
            "Z文x漢δ🤖c",
            "ab中文\u{301}",
            "abcdefgh123456789012345678901",
            "abc\u{7f}",
            "xyz",
            "qω\u{301}",
            "❤\u{fe0f}ᄀᄁ🇷🇴क्‍षक्षि\u{fe0e}",
        ];
        let seq = [
            "\r",
            "\x1b[2;2H",
            "\x1b[3D",
            "\x1b[?7l",
            "\x1b[?7h",
            "\x1b[4h",
            "\x1b[4l",
            "\x1b(0",
            "\x1b(B",
            "\x1b[1;38;5;112m",
            "\r\n",
            "\x1b[0m",
            "\x1b[2K",
        ];
        for i in 0..400 {
            let ctl = seq[(i * 19 + 3) % seq.len()].as_bytes();
            parser_a.advance(&mut a, ctl);
            parser_b.advance(&mut b, ctl);
            let text = data[i % data.len()];
            a.input_str(text);
            for c in text.chars() {
                b.input(c)
            }
            assert_eq!(a.grid().cursor, b.grid().cursor, "step {i}");
            assert!(same_rows(&a, &b), "width {cols}, step {i}");
        }
    }
}
#[derive(Default)]
struct Sink(String);
impl Perform for Sink {
    fn execute(&mut self, c: u8) {
        self.0.push('<');
        self.0.push(c as char);
        self.0.push('>')
    }
    fn print(&mut self, c: char) {
        self.0.push(c)
    }
}
#[test]
fn control_masks_cross_vector_boundaries() {
    for n in 0..96 {
        let text = format!(
            "{}a\r\nλ\u{8f}¢日本語\t\u{9f}\r\n{}",
            "a".repeat(n),
            "z".repeat(90)
        );
        let mut expected = Sink::default();
        for c in text.chars() {
            match c {
                '\0'..='\x1f' | '\u{80}'..='\u{9f}' => expected.execute(c as u8),
                _ => expected.print(c),
            }
        }
        for size in [1, 2, 17, 31, 32, 33, 65, 501] {
            let mut parser = Parser::new();
            let mut got = Sink::default();
            for run in text.as_bytes().chunks(size) {
                parser.advance(&mut got, run)
            }
            assert_eq!(got.0, expected.0);
        }
    }
}
#[test]
fn incomplete_utf8_rep_and_reflow() {
    let mut a = term(30, 8);
    let mut b = term(30, 8);
    let mut pa: Processor = Processor::new();
    let mut pb: Processor = Processor::new();
    let mut bytes = "hello λ\u{301} test文 🌄\x1b[2b\r\n"
        .repeat(500)
        .into_bytes();
    bytes.extend_from_slice(b"\xffab\xc3\x1b[2mrest");
    pa.advance(&mut a, &bytes);
    for one in bytes.chunks(1) {
        pb.advance(&mut b, one)
    }
    for width in [30, 19, 88, 10, 120] {
        a.resize(TermSize::new(width, 9));
        b.resize(TermSize::new(width, 9));
        assert_eq!(a.grid().cursor, b.grid().cursor);
        assert!(same_rows(&a, &b));
        assert!(a.history_size() <= 64);
    }
}
#[test]
fn pathological_sequences_are_bounded() {
    let mut t = term(32, 3);
    let mut parser: Processor = Processor::new();
    parser.advance(&mut t, b"\x1b]2;");
    for _ in 0..1024 {
        parser.advance(&mut t, &[b'x'; 4096])
    }
    parser.advance(&mut t, b"\x07e");
    parser.advance(&mut t, "\u{301}".repeat(65536).as_bytes());
    let cell = &t.grid()[alacritty_terminal::index::Line(0)][alacritty_terminal::index::Column(0)];
    assert_eq!(cell.c, 'e');
    assert_eq!(cell.zerowidth().unwrap().len(), 16);
}
#[test]
#[ignore = "throughput experiment, run in release mode"]
fn parser_rate() {
    let text = "abcd1234".repeat(12) + "\r\n";
    for line in [
        &text,
        "Rust  λ  世界  café  ⟶  日本語    Rust  λ  世界  café  ⟶  日本語    Rust  λ  世界  café  ⟶  日本語    \r\n",
    ] {
        let mut t = term(120, 36);
        let mut p: Processor = Processor::new();
        let bytes = line.repeat(65536 / line.len());
        let start = std::time::Instant::now();
        for _ in 0..1536 {
            p.advance(&mut t, bytes.as_bytes())
        }
        eprintln!(
            "{:.1} MiB/s (simd={})",
            bytes.len() as f64 * 1536. / 1048576. / start.elapsed().as_secs_f64(),
            cfg!(feature = "simd")
        );
        std::hint::black_box(t);
    }
}

fn same_rows(a: &Term<VoidListener>, b: &Term<VoidListener>) -> bool {
    a.total_lines() == b.total_lines()
        && (a.topmost_line().0..=a.bottommost_line().0).all(|n| {
            let line = alacritty_terminal::index::Line(n);
            a.grid()[line] == b.grid()[line]
        })
}

#[test]
fn keyboard_protocol_restores_previous_mode() {
    use alacritty_terminal::term::TermMode;
    let mut t = Term::new(
        Config {
            kitty_keyboard: true,
            ..Config::default()
        },
        &TermSize::new(80, 24),
        VoidListener,
    );
    let mut parser: Processor = Processor::new();
    parser.advance(&mut t, b"\x1b[>1u\x1b[>11u");
    assert!(
        t.mode()
            .contains(TermMode::REPORT_ALL_KEYS_AS_ESC | TermMode::REPORT_EVENT_TYPES)
    );
    parser.advance(&mut t, b"\x1b[<u");
    assert!(t.mode().contains(TermMode::DISAMBIGUATE_ESC_CODES));
    assert!(!t.mode().contains(TermMode::REPORT_EVENT_TYPES));
    parser.advance(&mut t, b"\x1b[<u");
    assert!(!t.mode().intersects(TermMode::KITTY_KEYBOARD_PROTOCOL));
}

#[test]
fn images_stream_on_byte_boundaries_and_track_scrollback() {
    let mut t = term(30, 5);
    let mut p: Processor = Processor::new();
    for b in b"\x1b_Ga=T,f=24,s=1,v=1,i=7,q=2,c=6,r=3;/wAA\x1b\\" {
        p.advance(&mut t, &[*b])
    }
    assert_eq!(t.graphics.active.placements.len(), 1);
    assert_eq!(t.grid().cursor.point.line.0, 2);
    assert_eq!(t.grid().cursor.point.column.0, 6);
    p.advance(&mut t, b"\x1b[?1049h\x1bP0;1q#2;2;0;100;0!12~\x1b\\");
    assert_eq!(t.graphics.active.placements[0].image.width, 12);
    p.advance(&mut t, b"\x1b[?1049l\r\n\r\n\r\n");
    assert_eq!(t.graphics.active.placements[0].row, -1);
    assert_eq!(t.graphics.active.placements[0].image.width, 1);
    p.advance(&mut t, b"\x1b[2J");
    assert!(t.graphics.active.placements.is_empty());
}
#[test]
fn images_cancel_disable_and_reset() {
    let mut t = term(30, 5);
    let mut p: Processor = Processor::new();
    p.advance(&mut t, b"\x1bPq~\x18\x1b_Ga=T,f=24,s=1,v=1;/wAA\x18");
    assert!(t.graphics.active.placements.is_empty());
    t.graphics.configure(8, 16, false);
    p.advance(&mut t, b"\x1bPq~\x1b\\\x1b_Ga=T,f=24,s=1,v=1;/wAA\x1b\\");
    assert!(t.graphics.active.placements.is_empty());
    t.graphics.configure(8, 16, true);
    p.advance(&mut t, b"\x1bPq~\x1b\\");
    assert_eq!(t.graphics.active.placements.len(), 1);
    p.advance(&mut t, b"\x1bc");
    assert!(t.graphics.active.placements.is_empty());
}

#[test]
fn emoji_clusters_across_reads() {
    for sequence in ["🇷🇴", "👩🏾‍💻", "❤️", "👨‍👩‍👧‍👦"] {
        let mut t = term(30, 5);
        let mut p: Processor = Processor::new();
        for b in sequence.bytes() {
            p.advance(&mut t, &[b])
        }
        assert_eq!(t.grid().cursor.point.column.0, 2, "{sequence}");
        p.advance(&mut t, b"X");
        assert_eq!(t.grid().cursor.point.column.0, 3);
    }
}
#[test]
fn shell_markers_follow_history() {
    let mut t = term(30, 3);
    let mut p: Processor = Processor::new();
    p.advance(
        &mut t,
        b"\x1b]133;A\x07test> ls\r\n\x1b]133;C\x07out\r\n\x1b]133;D;0\x07\x1b]133;A\x07test> \r\n",
    );
    assert_eq!(
        t.prompt_lines().map(|(l, c)| (l.0, c)).collect::<Vec<_>>(),
        [(-1, b'A'), (0, b'C'), (1, b'D'), (1, b'A')]
    );
}

#[test]
fn desktop_hints_are_structured_and_bounded() {
    use alacritty_terminal::event::{Event, EventListener};
    use std::sync::{Arc, Mutex};
    struct Capture(Arc<Mutex<Vec<Event>>>);
    impl EventListener for Capture {
        fn send_event(&self, event: Event) {
            self.0.lock().unwrap().push(event)
        }
    }
    let log = Arc::new(Mutex::new(Vec::new()));
    let mut t = Term::new(
        Default::default(),
        &TermSize::new(80, 24),
        Capture(log.clone()),
    );
    let mut parser: Processor = Processor::new();
    let data = concat!(
        "\x1b]7;file:///tmp/a%20b\x07",
        "\x1b]777;notify;Build;Stage;2\x1b\\",
        "\x1b]9;Task complete\x07",
        "\x1b]9;4;1;71\x07\x1b]9;4;4\x07\x1b]9;4;3;0\x07",
        "\x1b]9;4;2;999\x1b\\\x1b]9;4;0\x07",
        "\x1b]9;4;7;9\x07\x1b]9;4;1;NaN\x07\x1b]777;other;ignored\x07"
    );
    for byte in data.as_bytes() {
        parser.advance(&mut t, std::slice::from_ref(byte))
    }
    parser.advance(
        &mut t,
        format!(
            "\x1b]777;notify;{};{}\x07",
            "a".repeat(900),
            "§".repeat(3000)
        )
        .as_bytes(),
    );
    let events = log.lock().unwrap();
    assert!(matches!(events.as_slice(),[
        Event::Directory(s),
        Event::Notification(a,b),
        Event::Notification(c,d),
        Event::Progress(1,Some(71)),
        Event::Progress(4,None),
        Event::Progress(3,Some(0)),
        Event::Progress(2,Some(100)),
        Event::Progress(0,None),
        Event::Notification(e,f),
    ] if s=="file:///tmp/a%20b" && a=="Build" && b=="Stage;2" && c=="Task complete" && d.is_empty() && e.len()==256 && f.len()==2048));
}
#[test]
fn sixel_aspect_cursor_origin_and_modes() {
    let mut t = term(30, 10);
    t.graphics.configure(8, 16, true);
    let mut p: Processor = Processor::new();
    for byte in b"\x1b[4;6H\x1b[?80h\x1bP2;1q!40~\x1b\\" {
        p.advance(&mut t, &[*byte])
    }
    let img = &t.graphics.active.placements[0];
    assert_eq!((img.row, img.col, img.size(8, 16)), (0, 0, (40, 30)));
    assert_eq!(t.grid().cursor.point.line.0, 3);
    assert_eq!(t.grid().cursor.point.column.0, 5);
    p.advance(&mut t, b"\x1b[?80l\x1b[?8452h\x1bP2;1q!40~\x1b\\");
    assert_eq!(t.grid().cursor.point.line.0, 4);
    assert_eq!(t.grid().cursor.point.column.0, 10);
    p.advance(
        &mut t,
        b"\x1b[?1070l\x1b]11;#112233\x07\x1bP0q\"1;1;8;6#17;2;100;0;0@?\x1b\\",
    );
    let img = t.graphics.active.placements.last().unwrap();
    assert_eq!(img.size(8, 16), (8, 6));
    assert_eq!(&img.image.rgba[..8], &[255, 0, 0, 255, 17, 34, 51, 255]);
    p.advance(&mut t, b"\x1bP7q#17@\x1b\\");
    assert_eq!(
        &t.graphics.active.placements.last().unwrap().image.rgba[..4],
        &[255, 0, 0, 255]
    );
    p.advance(&mut t, b"\x1bc");
    assert_eq!(t.graphics.sixel_mode(80), Some(false));
    assert_eq!(t.graphics.sixel_mode(8452), Some(false));
    assert_eq!(t.graphics.sixel_mode(1070), Some(true));
    assert_eq!(t.graphics.active.usage(), (0, 0));
    assert_eq!(t.graphics.attribute(2, 1, 30, 10), "\x1b[?2;0;240;160S");
    assert_eq!(
        t.graphics.attribute(2, 4, 1024, 1024),
        "\x1b[?2;0;4096;1024S"
    );
}

#[test]
fn clusters_handle_width_changes_byte_by_byte() {
    use alacritty_terminal::index::{Column, Line, Point};
    use alacritty_terminal::term::cell::Flags;
    for (text, width) in [
        ("क्षि", 2),
        ("ᄀᄁ", 2),
        ("한", 2),
        ("☕︎", 1),
        ("🇷", 2),
        ("🇷🇴", 2),
        ("का", 2),
        ("שָׁ", 1),
        ("क्‍ष", 2),
        ("👨🏻‍💻", 2),
        ("a️", 1),
        ("☀️", 2),
        ("⌚︎", 1),
    ] {
        for step in [1, 2, 3, 7, 128] {
            let mut t = term(18, 3);
            let mut p: Processor = Processor::new();
            for bytes in text.as_bytes().chunks(step) {
                p.advance(&mut t, bytes);
            }
            assert_eq!(t.grid().cursor.point.column, Column(width), "{text}");
            let cell = &t.grid()[Line(0)][Column(0)];
            let contents = std::iter::once(cell.c)
                .chain(cell.zerowidth().unwrap_or_default().iter().copied())
                .collect::<String>();
            assert_eq!(contents, text);
            assert_eq!(
                t.grid()[Line(0)][Column(1)]
                    .flags
                    .contains(Flags::WIDE_CHAR_SPACER),
                width == 2
            );
            p.advance(&mut t, b"!");
            assert_eq!(
                t.bounds_to_string(
                    Point::new(Line(0), Column(0)),
                    Point::new(Line(0), Column(width))
                ),
                format!("{text}!")
            );
        }
    }
}

#[test]
fn presentation_at_margin_preserves_copy_reflow_and_attributes() {
    use alacritty_terminal::index::{Column, Line, Point};
    use alacritty_terminal::term::cell::Flags;
    let mut t = term(4, 3);
    let mut p: Processor = Processor::new();
    p.advance(&mut t, "abc\x1b[1m❤\x1b[m️!".as_bytes());
    assert_eq!(t.grid().cursor.point, Point::new(Line(1), Column(3)));
    assert!(
        t.grid()[Line(1)][Column(0)]
            .flags
            .contains(Flags::WIDE_CHAR | Flags::BOLD)
    );
    let start = Point::new(Line(0), Column(0));
    assert_eq!(
        t.bounds_to_string(start, Point::new(Line(0), Column(3))),
        "abc❤️"
    );
    assert_eq!(
        t.bounds_to_string(start, Point::new(Line(1), Column(2))),
        "abc❤️!"
    );
    t.resize(TermSize::new(14, 3));
    assert_eq!(
        t.bounds_to_string(start, Point::new(Line(0), Column(5))),
        "abc❤️!"
    );
    let mut t = term(2, 1);
    p.advance(&mut t, "a✈️".as_bytes());
    assert_eq!(
        t.bounds_to_string(start, Point::new(Line(0), Column(1))),
        "✈️"
    );
    p.advance(&mut t, "\x1b[?7l\x1b[Ha✈️".as_bytes());
    assert!(t.grid().cursor.input_needs_wrap);
    assert!(
        !t.grid()[Line(0)][Column(1)]
            .flags
            .contains(Flags::WIDE_CHAR)
    );
}

#[test]
fn grapheme_mode_and_reset() {
    use alacritty_terminal::term::TermMode;
    let mut t = term(24, 2);
    let mut p: Processor = Processor::new();
    assert!(t.mode().contains(TermMode::GRAPHEME));
    p.advance(&mut t, "\x1b[?2027l👩🏾‍💻".as_bytes());
    assert_eq!(t.grid().cursor.point.column.0, 6);
    p.advance(&mut t, "\x1b[?2027h👩🏾‍💻".as_bytes());
    assert_eq!(t.grid().cursor.point.column.0, 8);
    t.set_grapheme_default(false);
    p.advance(&mut t, b"\x1b[?2027h\x1bc");
    assert!(!t.mode().contains(TermMode::GRAPHEME));
}

#[test]
fn prompts_selection_and_graphics_follow_column_reflow() {
    use alacritty_terminal::index::{Column, Line, Point, Side};
    use alacritty_terminal::selection::{Selection, SelectionType};
    let mut t = term(30, 8);
    let mut parser: Processor = Processor::new();
    parser.advance(&mut t,"\x1b]133;A\x07Prompt $ \x1b]133;B\x07cmd\r\n\x1b]133;C\x07out中abcde\x1b_Ga=T,i=8,s=1,v=1,f=24,C=1;AQID\x1b\\Xsample\r\n\x1b]133;D;0\x07\x1b]133;A\x07Prompt $ ".as_bytes());
    let mut sel = Selection::new(
        SelectionType::Simple,
        Point::new(Line(1), Column(3)),
        Side::Left,
    );
    sel.update(Point::new(Line(1), Column(10)), Side::Right);
    t.selection = Some(sel);
    for width in [30, 10, 7, 5, 16, 6, 23, 4, 36] {
        t.resize(TermSize::new(width, 8));
        let marks: Vec<_> = t
            .prompt_points()
            .map(|(p, code)| (code, t.grid()[p].c))
            .collect();
        assert_eq!(
            marks,
            [
                (b'A', 'P'),
                (b'B', 'c'),
                (b'C', 'o'),
                (b'D', 'P'),
                (b'A', 'P')
            ],
            "width {width}"
        );
        let img = &t.graphics.active.placements[0];
        let anchor = Point::new(Line(img.row), Column(img.col as usize));
        assert_eq!(t.grid()[anchor].c, 'X', "image {anchor:?} at width {width}");
        assert_eq!(
            t.selection_to_string().as_deref(),
            Some("中abcdeX"),
            "width {width}"
        );
    }
}
#[test]
fn primary_anchors_survive_alternate_screen_resize_and_history_loss() {
    let mut t = term(18, 6);
    let mut parser: Processor = Processor::new();
    for _ in 0..96 {
        parser.advance(
            &mut t,
            b"\x1b]133;A\x07Prompt > abc\r\n\x1b]133;C\x07output text\r\n",
        )
    }
    parser.advance(&mut t, b"\x1b[?1049h\x1b]133;A\x07alt");
    assert_eq!(t.prompt_lines().count(), 0);
    t.resize(TermSize::new(7, 4));
    t.resize(TermSize::new(9, 8));
    parser.advance(&mut t, b"\x1b[?1049l");
    let anchors: Vec<_> = t.prompt_points().collect();
    assert!(anchors.len() > 8 && anchors.len() < 70);
    for (p, code) in anchors {
        assert_eq!(
            t.grid()[p].c,
            if code == b'A' { 'P' } else { 'o' },
            "point {p:?}"
        )
    }
}
#[test]
fn prompt_regions_scroll_both_directions() {
    let mut t = term(12, 6);
    let mut parser: Processor = Processor::new();
    for x in b"ABCDEF" {
        if *x != b'A' {
            parser.advance(&mut t, b"\r\n")
        }
        parser.advance(&mut t, b"\x1b]133;A\x07");
        parser.advance(&mut t, &[*x]);
    }
    parser.advance(&mut t, b"\x1b[2;5r\x1b[2;1H\x1b[1T");
    assert_eq!(
        t.prompt_points()
            .map(|(p, _)| t.grid()[p].c)
            .collect::<String>(),
        "ABCDF"
    );
    parser.advance(&mut t, b"\x1b[2S");
    assert_eq!(
        t.prompt_points()
            .map(|(p, _)| t.grid()[p].c)
            .collect::<String>(),
        "ACDF"
    );
}

#[test]
fn bounded_control_inspector_excludes_text_and_string_payloads() {
    let mut t = term(30, 3);
    let mut p: Processor = Processor::new();
    let trace = t.subscribe_controls();
    p.advance(
        &mut t,
        b"private text\x1b]52;c;ZGF0YQ==\x07\x1b[?25l\x1b[?25l\x1b[1;3;31;45;9m",
    );
    let rows = trace.newest();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].numbers, [1, 3, 31, 45]);
    assert!(rows[0].more);
    assert_eq!(rows[1].repeat, 2);
    assert_eq!(rows[1].prefix, Some('?'));
    assert_eq!(rows[2].numbers, [52, 0, 0, 0]);
    assert_eq!(rows[2].detail, "Clipboard");
    trace.set_paused(true);
    p.advance(&mut t, b"\x1b[2J\x1b[0m");
    assert_eq!(rows, trace.newest());
    trace.set_paused(false);
    for _ in 0..300 {
        p.advance(&mut t, b"\x1b[0m\x1b[1m")
    }
    assert_eq!(trace.newest().len(), 256);
    trace.clear();
    assert!(trace.newest().is_empty());
    let weak = std::sync::Arc::downgrade(&trace);
    drop(trace);
    assert!(weak.upgrade().is_none());
    p.advance(&mut t, b"\x1b[3m");
    assert!(t.subscribe_controls().newest().is_empty());
}
#[test]
fn paired_shell_markers_status_prompt_cursor_and_reset() {
    use alacritty_terminal::event::{Event, EventListener};
    use alacritty_terminal::vte::ansi::CursorShape;
    use std::sync::{Arc, Mutex};
    struct Capture(Arc<Mutex<Vec<Option<u16>>>>);
    impl EventListener for Capture {
        fn send_event(&self, e: Event) {
            if let Event::CommandFinished(_, status) = e {
                self.0.lock().unwrap().push(status)
            }
        }
    }
    let log = Arc::new(Mutex::new(Vec::new()));
    let mut t = Term::new(
        Default::default(),
        &TermSize::new(80, 24),
        Capture(log.clone()),
    );
    let mut p: Processor = Processor::new();
    t.prompt_cursor = true;
    p.advance(&mut t, b"\x1b]133;D;4\x07\x1b]133;A;click_events=1\x07");
    assert_eq!(t.cursor_style().shape, CursorShape::Beam);
    p.advance(&mut t, b"\x1b]133;C;cmdline_url=omitted\x07");
    assert_ne!(t.cursor_style().shape, CursorShape::Beam);
    for byte in b"\x1b]133;D;127\x1b\\\x1b]133;D;127\x07\x1b]133;C\x07\x1b]133;D;nonnumeric\x07\x1b]133;C\x07\x1bc\x1b]133;D;5\x07"{
        p.advance(&mut t,&[*byte])
    }
    assert_eq!(*log.lock().unwrap(), [Some(127), None]);
}

#[test]
fn command_end_preserves_the_final_cell_at_wrap_boundaries() {
    use alacritty_terminal::index::Boundary;
    for initial in [8, 24] {
        let mut t = term(initial, 8);
        let mut parser: Processor = Processor::new();
        parser.advance(&mut t, b"\x1b]133;C\x07abcdefgh\x1b]133;D;0\x07");
        for width in [initial, 4, 9, 8, 3, 16] {
            t.resize(TermSize::new(width, 8));
            let (edge, code) = t.shell_boundaries().next_back().unwrap();
            assert_eq!(code, b'D');
            assert_eq!(
                t.grid()[edge.sub(&t, Boundary::Grid, 1)].c,
                'h',
                "width {width}"
            );
            assert!(t.prompt_points().all(|(p, _)| p.column.0 < width));
        }
    }
}

#[test]
fn large_kitty_packets_stream_cancel_and_resume() {
    for step in [1, 3, 7, 8191, 8192, 8193, 65536] {
        let mut t = term(30, 5);
        let mut p: Processor = Processor::new();
        let data = "AQID".repeat(64 * 128);
        let header = "\x1b_Ga=T,i=31,s=64,v=128,f=24,C=1;";
        let aborted = format!("{header}{data}\x18");
        for part in aborted.as_bytes().chunks(step) {
            p.advance(&mut t, part);
        }
        assert_eq!(t.graphics.active.usage(), (0, 0));
        let packet = format!("{header}{data}\x1b\\");
        for part in packet.as_bytes().chunks(step) {
            p.advance(&mut t, part);
        }
        let img = &t.graphics.active.placements[0].image;
        assert_eq!(img.rgba, [1, 2, 3, 255].repeat(64 * 128));
        let packet =
            format!("\x1b_Ga=T,i=32,s=128,v=128,f=24,C=1,m=1;{data}\x1b\\\x1b_Gm=0;{data}\x1b\\");
        for part in packet.as_bytes().chunks(step) {
            p.advance(&mut t, part);
        }
        assert_eq!(t.graphics.active.usage(), (2, 3 * 64 * 128 * 4));
        p.advance(&mut t, b"\x1b_Ga=T,i=33,s=1,v=1,f=32,C=1;AQIDBA\x1b\\");
        assert_eq!(
            t.graphics.active.placements.last().unwrap().image.rgba,
            [1, 2, 3, 4]
        );
    }
}

#[test]
#[ignore = "throughput experiment"]
fn kitty_throughput() {
    let mut t = term(80, 24);
    let mut p: Processor = Processor::new();
    let data = "AQIDBAUGBwgJCgsM".repeat(65536);
    let packet = format!("\x1b_Ga=T,i=21,f=32,s=512,v=384,C=1,q=2;{data}\x1b\\");
    p.advance(&mut t, packet.as_bytes());
    assert_eq!(t.graphics.active.usage(), (1, 786432));
    for _ in 0..3 {
        let now = std::time::Instant::now();
        for _ in 0..96 {
            p.advance(&mut t, std::hint::black_box(packet.as_bytes()));
        }
        println!(
            "Kitty Base64 parser {:.2} MiB/s",
            96. / now.elapsed().as_secs_f64()
        );
    }
}
