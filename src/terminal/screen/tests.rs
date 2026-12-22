//! What is drawn for what a program prints, through the same filter the real terminal uses.

use std::sync::Arc;

use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::vte::ansi::Processor;

use super::*;
use crate::terminal::colours::{contrast, rgb, sample};
use crate::terminal::filter::Filter;
use crate::terminal::session::{Proxy, SCROLLBACK, Shared, Size, emulator};

struct Emulated {
    term: Term<Proxy>,
    parser: Processor,
    filter: Filter,
    _shared: Arc<Shared>,
}

impl Emulated {
    fn new(cols: usize, rows: usize) -> Self {
        let cell = (8, 16);
        let size = Size { cols, rows, cell };
        let (shared, _) = Shared::new(size, sample());
        Self {
            term: emulator(size, &shared),
            parser: Processor::new(),
            filter: Filter::default(),
            _shared: shared,
        }
    }

    fn print(&mut self, text: &str) -> &mut Self {
        let mut out = Vec::new();
        self.filter.push(text.as_bytes(), &mut out);
        self.parser.advance(&mut self.term, &out);
        self
    }

    fn screen(&self) -> Screen {
        Screen::of(&self.term, &sample())
    }

    fn link(&self, row: i32, col: usize) -> Option<LinkAt> {
        LinkAt::find(&self.term, Point::new(Line(row), Column(col)))
    }
}

fn printed(text: &str) -> Screen {
    Emulated::new(20, 4).print(text).screen()
}

#[test]
fn text_is_drawn_in_pieces_of_one_style() {
    let s = printed("ab \x1b[1;31mred\x1b[0m\x1b[4m_u\x1b[0m\r\n  next");
    let got: Vec<(usize, usize, &str)> = s
        .pieces
        .iter()
        .map(|p| (p.row, p.col, p.text.as_str()))
        .collect();
    assert_eq!(
        got,
        [(0, 0, "ab"), (0, 3, "red"), (0, 6, "_u"), (1, 2, "next")]
    );
    assert!(s.pieces[1].style.bold && s.pieces[2].style.underline);
    assert_eq!(s.pieces[1].style.colour, sample().named[1]);
    let c = s.cursor.unwrap();
    assert_eq!((c.row, c.col, c.cells), (1, 6, 1));
}

#[test]
fn wide_characters_and_accents_take_their_own_cells() {
    let s = printed("a日本e\u{301}b");
    let got: Vec<(usize, usize, &str)> = s
        .pieces
        .iter()
        .map(|p| (p.col, p.cells, p.text.as_str()))
        .collect();
    assert_eq!(
        got,
        [
            (0, 1, "a"),
            (1, 2, "日"),
            (3, 2, "本"),
            (5, 1, "e\u{301}"),
            (6, 1, "b")
        ]
    );
}

#[test]
fn backgrounds_inverse_and_hidden_text() {
    let s = printed("\x1b[48;2;1;2;3mxy\x1b[0m \x1b[7mI\x1b[0m\x1b[8mH");
    let p = sample();
    assert_eq!(s.patches.len(), 2);
    let first = s.patches[0];
    assert_eq!((first.col, first.cells, first.colour), (0, 2, rgb(1, 2, 3)));
    assert_eq!(s.patches[1].colour, p.text);
    let hidden = s.pieces.iter().find(|p| p.text.contains('H'));
    let hidden = hidden.unwrap_or_else(|| panic!("{:?}", s.pieces));
    assert_eq!(hidden.style.colour, p.background);
}

#[test]
fn text_is_kept_readable_but_drawings_keep_their_colours() {
    let dark = "\x1b[38;2;25;25;25m";
    let s = printed(&format!("{dark}t\u{2588}"));
    let bg = sample().background;
    assert!(contrast(s.pieces[0].style.colour, bg) >= 3.);
    assert_eq!(s.pieces[1].style.colour, rgb(25, 25, 25));
}

#[test]
fn a_program_with_the_whole_screen_gives_it_back() {
    let mut e = Emulated::new(20, 4);
    e.print("before\x1b[?1049h\x1b[2J\x1b[Hfull screen\x1b[?25l");
    let s = e.screen();
    assert_eq!(s.text(), "full screen");
    assert!(s.mode.contains(TermMode::ALT_SCREEN));
    assert!(s.cursor.is_none());
    e.print("\x1b[?25h\x1b[?1049l");
    assert_eq!(e.screen().text(), "before");
}

#[test]
fn output_scrolls_up_and_only_so_much_is_kept() {
    let mut e = Emulated::new(20, 4);
    for i in 0..SCROLLBACK + 100 {
        e.print(&format!("line {i}\r\n"));
    }
    let s = e.screen();
    assert_eq!((s.kept, s.scrolled), (SCROLLBACK, 0));
    e.term
        .scroll_display(alacritty_terminal::grid::Scroll::Delta(10));
    let s = e.screen();
    assert_eq!(s.scrolled, 10);
    // The cursor is below what shows.
    assert!(s.cursor.is_none());
}

#[test]
fn a_selection_is_marked_and_copied_as_text() {
    let mut e = Emulated::new(20, 4);
    e.print("hello world\r\nsecond");
    let at = |l, c| Point::new(Line(l), Column(c));
    let side = alacritty_terminal::index::Side::Left;
    let mut s = Selection::new(SelectionType::Simple, at(0, 6), side);
    s.update(at(1, 3), side);
    e.term.selection = Some(s);
    assert_eq!(e.term.selection_to_string().unwrap(), "world\nsec");
    assert_eq!(e.screen().selected, [(0, 6, 14), (1, 0, 3)]);
}

#[test]
fn addresses_are_links_across_a_wrapped_line() {
    let mut e = Emulated::new(20, 4);
    e.print("see https://a.example/long/path now");
    let link = e.link(0, 10).unwrap();
    assert_eq!(link.address, "https://a.example/long/path");
    assert_eq!(e.link(1, 2).unwrap(), link);
    assert!(!link.disguised);
    assert_eq!(e.link(0, 0), None);
    assert_eq!(e.link(1, 15), None);
}

#[test]
fn a_link_that_says_something_else_is_known_as_such() {
    let mut e = Emulated::new(40, 4);
    e.print("\x1b]8;;https://evil.example\x07https://good.example\x1b]8;;\x07 x");
    let link = e.link(0, 3).unwrap();
    assert_eq!(link.address, "https://evil.example");
    assert!(link.disguised);
    e.print("\r\n\x1b]8;;file:///c:/windows/x.exe\x07click\x1b]8;;\x07");
    assert_eq!(e.link(1, 2), None);
}

/// Bytes in no order at all, and sequences with silly numbers, neither panic nor hang.
#[test]
fn nonsense_does_no_harm() {
    let mut e = Emulated::new(20, 4);
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    for _ in 0..200 {
        let bytes: Vec<u8> = (0..2000)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                // Half of it from what sequences are made of.
                let b = (seed >> 24) as u8;
                if seed & 1 == 0 {
                    b"\x1b[]?;0123456789hlmABCDJKHrPX\\^_\x07\x9b\r\n"[b as usize % 35]
                } else {
                    b
                }
            })
            .collect();
        let mut out = Vec::new();
        e.filter.push(&bytes, &mut out);
        e.parser.advance(&mut e.term, &out);
        e.screen();
        e.link(1, 5);
    }
    e.print("\x1b[99999999999;99999999999H\x1b[65535b\x1b[4294967295C\x1b[?9999h");
    e.screen();
}
