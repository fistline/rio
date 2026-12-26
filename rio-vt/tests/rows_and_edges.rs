//! What a row keeps when the rows around it move, and what happens at the
//! last column: blank rows, wide characters, wraps, and the two cursors.
use rio_vt::ansi::CursorShape;
use rio_vt::crosswords::grid::Dimensions;
use rio_vt::crosswords::pos::{Column, Line};
use rio_vt::crosswords::square::Wide;
use rio_vt::crosswords::style::Style;
use rio_vt::crosswords::{Crosswords, CrosswordsSize};
use rio_vt::event::{EventListener, RioEvent, VoidListener, WindowId};
use rio_vt::performer::handler::Processor;
use std::sync::{Arc, Mutex};

struct Term<L: EventListener = VoidListener> {
    vt: Crosswords<L>,
    parser: Processor,
}

fn term(cols: usize, rows: usize, input: &str) -> Term {
    let mut t = Term {
        vt: Crosswords::new(
            CrosswordsSize::new(cols, rows),
            CursorShape::Block,
            VoidListener {},
            WindowId::from(0),
            0,
            100,
        ),
        parser: Processor::default(),
    };
    t.feed(input);
    t
}

impl<L: EventListener> Term<L> {
    fn feed(&mut self, input: &str) {
        self.parser.advance(&mut self.vt, input.as_bytes());
    }

    fn size(&mut self, cols: usize, rows: usize) {
        self.vt.resize(CrosswordsSize::new(cols, rows));
    }

    /// The row as it is read: a wide character once, blanks as spaces.
    fn text(&self, line: i32) -> String {
        let cells = self.vt.grid.row(Line(line)).cells();
        let text: String = cells
            .iter()
            .filter(|cell| cell.wide() != Wide::Spacer)
            .map(|cell| if cell.c() == '\0' { ' ' } else { cell.c() })
            .collect();
        text.trim_end().to_string()
    }

    fn screen(&self) -> Vec<String> {
        let rows = self.vt.grid.screen_lines() as i32;
        (0..rows).map(|line| self.text(line)).collect()
    }

    fn style(&self, line: i32, col: usize) -> Style {
        self.vt
            .grid
            .style_of(&self.vt.grid.row(Line(line)).cells()[col])
    }

    fn wraps(&self, line: i32) -> bool {
        let row = self.vt.grid.row(Line(line));
        row.cells().last().is_some_and(|cell| cell.wrapline())
    }

    fn wide(&self, line: i32, col: usize) -> Wide {
        self.vt.grid.row(Line(line)).cells()[col].wide()
    }
}

/// Rows that scroll in, and the rest of an erased screen, take the pen's
/// background and nothing else of it.
#[test]
fn a_blank_row_takes_only_the_background() {
    use rio_vt::config::colors::AnsiColor;
    let pen = "\x1b[7;4;9;31;44m";
    for (what, input) in [
        ("line feed", format!("a\r\nb\r\nc{pen}\n")),
        ("IL", format!("a\r\nb\r\nc\x1b[3;1H{pen}\x1b[L")),
        ("SU", format!("{pen}\x1b[S")),
        ("ED 2", format!("a\r\nb\r\nc\r\nd{pen}\x1b[2J")),
    ] {
        let t = term(4, 3, &input);
        for col in [0, 3] {
            let style = t.style(2, col);
            let blue = Style {
                bg: AnsiColor::Indexed(4),
                ..Style::default()
            };
            assert_eq!(style, blue, "{what}, column {col}");
        }
    }
    // The default background leaves nothing at all.
    let t = term(4, 3, "a\r\nb\r\nc\x1b[7;31m\n");
    assert_eq!(t.style(2, 0), Style::default());
    // The pen itself is as it was.
    let mut t = term(4, 3, "a\r\nb\r\nc\x1b[4m\n");
    t.feed("x");
    let underline = rio_vt::crosswords::style::StyleFlags::UNDERLINE;
    assert!(t.style(2, 1).flags.contains(underline));
}

#[test]
fn erasing_above_takes_the_first_row_too() {
    let t = term(10, 3, "first\r\nsecond\r\nthird\x1b[2;3H\x1b[1J");
    assert_eq!(t.screen(), ["", "   ond", "third"]);
}

/// Text typed where the alternate screen lost half of a wide character
/// loses nothing of its own.
#[test]
fn half_a_wide_char_at_the_new_edge_is_blank() {
    let mut t = term(6, 2, "\x1b[?1049h\x1b[Haaaa한");
    t.size(5, 2);
    assert_eq!(t.wide(0, 4), Wide::Narrow);
    t.feed("\x1b[Habcde");
    assert_eq!(t.screen()[0], "abcde");
}

/// ⚠️ and ❤️ take a second column after they are written: at the edge they
/// move to the next row, over whatever is there.
#[test]
fn a_char_widened_at_the_edge_moves_over_a_wide_one() {
    for (what, char) in [("widened", "\u{26a0}\u{fe0f}"), ("wide", "\u{2705}")] {
        for under in ["한글", " 한글", "ab"] {
            let t = term(6, 2, &format!("\x1b[2;1H{under}\x1b[1;1Hxxxxx{char}!"));
            let first = char.chars().next().unwrap();
            let row: Vec<char> = t.text(1).chars().take(2).collect();
            assert_eq!(row, [first, '!'], "{what} over {under:?}");
            assert_eq!(t.wide(1, 0), Wide::Wide, "{what} over {under:?}");
            // The hole it left is no space of the text.
            assert_eq!(t.wide(0, 5), Wide::LeadingSpacer, "{what} over {under:?}");
            assert!(t.wraps(0));
        }
    }
}

/// Outside the margins the last row does not scroll: the wrap goes back to
/// the left margin of the same row, and there may be none above it.
#[test]
fn a_wide_char_that_wraps_outside_the_margins_stays_on_the_row() {
    for char in ["\u{26a0}\u{fe0f}", "\u{2705}"] {
        for rows in [1, 3] {
            let input = format!("\x1b[?69h\x1b[;2s\x1b[{rows};1H한\x1b[{rows};6Hx{char}");
            let t = term(7, rows, &input);
            let last = rows as i32 - 1;
            assert_eq!(t.wide(last, 0), Wide::Wide, "{char} on {rows}");
            assert!(t.text(last).starts_with(char.chars().next().unwrap()));
            assert_eq!(t.wide(last, 6), Wide::Narrow, "{char} on {rows}");
            assert!(!t.wraps(last), "{char} on {rows}");
        }
    }
    // Nor below the region.
    let t = term(4, 3, "\x1b[1;2r\x1b[3;1Habcdef");
    assert_eq!(t.text(2), "efcd");
    assert!(!t.wraps(2));
}

/// Set for the screen as it was before it got shorter.
#[test]
fn a_region_below_the_screen_is_none() {
    for region in ["3;9", "4;9"] {
        let t = term(6, 3, &format!("\x1b[{region}r1\r\n2\r\n3\r\n4"));
        assert_eq!(t.screen(), ["2", "3", "4"], "{region}");
    }
    let mut t = term(6, 3, "2\r\n3\r\n4");
    t.feed("\x1b[2;9r\x1b[3;1Hx\r\ny");
    assert_eq!(t.screen(), ["2", "x", "y"]);
}

/// The rest of the line is cut with the rows below the cursor.
#[test]
fn a_shorter_screen_ends_the_line_it_cuts() {
    let mut t = term(4, 4, "abcdefghij\x1b[H");
    t.size(4, 2);
    assert_eq!(t.screen(), ["abcd", "efgh"]);
    assert!(t.wraps(0) && !t.wraps(1));
}

/// A deletion shifts the end of a wrapped row inwards: cut there by a
/// narrower screen, the row does not go on in the next line.
#[test]
fn a_deletion_takes_the_end_of_the_wrap_with_it() {
    for edit in ["\x1b[P", "\x1b['~"] {
        let mut t = term(6, 3, "abcdefgh\r\nxyz");
        t.feed(&format!("\x1b[1;1H{edit}"));
        assert!(!t.wraps(0), "{edit:?}");
        t.size(5, 3);
        assert_eq!(t.text(0), "bcdef");
        assert!(!t.wraps(0), "{edit:?}");
    }
}

#[test]
fn a_wide_char_pushed_over_the_edge_by_an_insert_goes() {
    let t = term(6, 2, "aaaa한\x1b[1;1H\x1b[4hb");
    assert_eq!(t.text(0), "baaaa");
    assert_eq!(t.wide(0, 5), Wide::Narrow);
}

/// A row wraps into the row after it, not into whatever comes there.
#[test]
fn moving_the_rest_of_a_line_away_ends_it() {
    let wrapped = "0123456789wrapped\r\nnext";
    for (what, edit, row, still) in [
        ("DL of the rest", "\x1b[2;1H\x1b[M", 0, false),
        ("IL before the rest", "\x1b[2;1H\x1b[L", 0, false),
        ("SU below it", "\x1b[2;4r\x1b[S", 0, false),
        ("SD below it", "\x1b[2;4r\x1b[T", 0, false),
        (
            "LF at the end of a region",
            "\x1b[2;3r\x1b[3;1H\n",
            0,
            false,
        ),
        ("RI at the top", "\x1b[H\x1bM", 1, true),
        ("DL after it", "\x1b[3;1H\x1b[M", 0, true),
    ] {
        let mut t = term(10, 4, wrapped);
        assert!(t.wraps(0));
        t.feed(edit);
        assert_eq!(t.wraps(row), still, "{what}");
    }
    // The bottom row of a region whose next row stays outside.
    for scroll in ["\x1b[S", "\x1b[2;1H\n", "\x1b[2;1H\x1bD", "\x1b[2;1H\x1bE"] {
        let mut t = term(10, 4, "\x1b[2;1H0123456789wrapped");
        t.feed(&format!("\x1b[1;2r{scroll}"));
        assert_eq!(t.text(0), "0123456789");
        assert!(!t.wraps(0), "{scroll:?}");
    }
    // A character that wraps on the last row scrolls the screen, and its line goes on.
    let t = term(10, 2, "a\r\n0123456789wrapped");
    assert_eq!(t.screen(), ["0123456789", "wrapped"]);
    assert!(t.wraps(0));
}

/// The saved cursor is on the character it was saved on.
#[test]
fn the_saved_cursor_stays_with_its_text() {
    // Saved on the `Z` of the second line.
    let input = "0123456789abcdefg\r\nxxxxxxxxxxxxxxZ\x08\x1b7\r\nlast";
    for sizes in [
        &[(12, 6)][..],
        &[(7, 6), (20, 6)],
        &[(40, 6)],
        &[(9, 6), (33, 6), (20, 6)],
        &[(20, 3)],
    ] {
        let mut t = term(20, 6, input);
        for &(cols, rows) in sizes {
            t.size(cols, rows);
            t.feed("\x1b8");
            let at = t.vt.grid.cursor.pos;
            let cell = t.vt.grid.row(at.row).cells()[at.col.0];
            assert_eq!(cell.c(), 'Z', "{sizes:?} at {cols}x{rows}");
        }
    }
}

/// The cursor's row was counted, not known, and came out below the screen:
/// the resize itself then read a row that is not there.
#[test]
fn a_narrow_screen_keeps_the_cursor_on_it() {
    let programs: [(_, _, &str, &[(usize, usize)]); 3] = [
        (
            24,
            3,
            "ewhkchh egaotjctlr 한글exnyneqoftx한글hetcwmn한글\n\x1b8",
            &[(30, 1), (3, 7)],
        ),
        (
            14,
            3,
            "\n skqrrxki日 adiuec jficrzadqa\n\x1b[r",
            &[(20, 1), (5, 8)],
        ),
        (18, 8, "\n\n\x1b[11Isa\x1b[3H\n", &[(28, 3), (4, 7)]),
    ];
    for (cols, rows, input, sizes) in programs {
        let mut t = term(cols, rows, input);
        for &(cols, rows) in sizes {
            t.size(cols, rows);
            let pos = t.vt.grid.cursor.pos;
            assert!((0..rows as i32).contains(&pos.row.0), "{cols}x{rows}");
            assert!(pos.col < Column(cols), "{cols}x{rows}");
        }
    }
}

#[derive(Clone, Default)]
struct Replies(Arc<Mutex<Vec<String>>>);
impl EventListener for Replies {
    fn send_event(&self, event: RioEvent, _: WindowId) {
        if let RioEvent::PtyWrite(_, text) = event {
            self.0.lock().unwrap().push(text);
        }
    }
}

/// `CSI ? 996 n` asks whether the colors are dark, and mode 2031 asks to be
/// told when they change.
#[test]
fn programs_hear_of_the_color_scheme() {
    use rio_vt::config::colors::{term::List, NamedColor};
    let replies = Replies::default();
    let mut t = Term {
        vt: Crosswords::new(
            CrosswordsSize::new(10, 2),
            CursorShape::Block,
            replies.clone(),
            WindowId::from(0),
            0,
            100,
        ),
        parser: Processor::default(),
    };
    let said = || std::mem::take(&mut *replies.0.lock().unwrap());
    let theme = |background: f32| {
        let mut colors = List::default();
        colors[NamedColor::Background as usize] =
            [background, background, background, 1.];
        colors
    };
    // Nobody said what it looks like: no answer rather than a wrong one.
    t.feed("\x1b[?996n");
    assert_eq!(said(), [""; 0]);
    t.vt.set_default_colors(theme(0.1));
    t.feed("\x1b[?996n");
    assert_eq!(said(), ["\x1b[?997;1n"]);
    t.vt.set_default_colors(theme(0.9));
    assert_eq!(said(), [""; 0], "not asked to be told");
    t.feed("\x1b[?2031h\x1b[?2031$p");
    assert_eq!(said(), ["\x1b[?2031;1$y"]);
    t.vt.set_default_colors(theme(0.1));
    assert_eq!(said(), ["\x1b[?997;1n"]);
    t.vt.set_default_colors(theme(0.1));
    assert_eq!(said(), [""; 0], "nothing changed");
    t.vt.set_default_colors(theme(0.2));
    assert_eq!(said(), [""; 0], "still a dark one");
    // The program's own background is not the user's theme.
    t.feed("\x1b]11;#ffffff\x07\x1b[?996n");
    assert_eq!(said(), ["\x1b[?997;1n"]);
    t.feed("\x1b[?2031l");
    t.vt.set_default_colors(theme(0.9));
    assert_eq!(said(), [""; 0]);
}

/// A reset takes a program's colors back, and a cursor color is something to
/// draw like the others.
#[test]
fn a_reset_takes_the_colors_back() {
    use rio_vt::config::colors::NamedColor;
    let mut t = term(10, 2, "");
    t.vt.reset_damage();
    t.feed("\x1b]12;#ff0000\x07");
    assert!(t.vt.peek_damage_event().is_some());
    t.feed("\x1b]4;1;#00ff00\x07\x1b]11;#0000ff\x07");
    let set = |t: &Term| {
        let colors = t.vt.colors();
        [
            1,
            NamedColor::Background as usize,
            NamedColor::Cursor as usize,
        ]
        .map(|i| colors[i].is_some())
    };
    assert_eq!(set(&t), [true; 3]);
    t.feed("\x1bc");
    assert_eq!(set(&t), [false; 3]);
}

/// Rows that scrolled out leave their cells where the storage gives places to
/// new rows. A wider screen joins rows, and the places freed that way are
/// used again: none may show what was there.
#[test]
fn a_new_row_after_a_wider_screen_is_blank() {
    for more in (0..256).step_by(8) {
        let mut t = term(120, 4, "");
        t.vt.set_scrollback_limit(20);
        t.feed(&"\r\n".repeat(40));
        // The rows kept are now as many as there is room for.
        t.size(80, 4);
        // Every other line takes a row less on the wider screen.
        for i in 0..40 + more {
            t.feed(&format!("{}\r\n", "x".repeat([150, 83][i % 2])));
        }
        t.size(84, 4);
        for i in 0..70 {
            t.feed(&format!("{i}\r\n"));
            assert_eq!(t.text(2), i.to_string(), "{more} lines more");
        }
    }
}
