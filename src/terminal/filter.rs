//! What a program prints is hostile until shown otherwise: a file shown with `cat`, a commit
//! message or a remote's text can hold any escape sequence. This filter sits between the
//! pseudoterminal and the emulator and drops what no terminal here needs, so it can neither
//! reach outside the terminal nor grow memory without limit:
//!
//! - every "device control", "application" and "privacy" string (`ESC P`, `ESC _`, `ESC ^`, `ESC X`);
//! - every operating-system command (`ESC ]`) except the colours and web links: no window title, no
//!   clipboard, no working-folder or notification messages, and none longer than [`HELD_MAX`];
//! - links that are not `http` or `https`, or beyond the [`LINK_BUDGET`];
//! - marks that sit on another character (accents and the like) past [`MARKS_MAX`] in a row, or
//!   with no character just before them.
//!
//! Pure: bytes in, bytes out, whatever way the reads split them.

use unicode_width::UnicodeWidthChar;

/// The longest operating-system command kept while it arrives; a longer one is dropped whole.
pub const HELD_MAX: usize = 4096;
/// How many zero-width marks one character may carry.
pub const MARKS_MAX: u8 = 16;
/// Bytes of link addresses held at most between line feeds, and what each line feed gives back.
/// A line feed scrolls old text (and its links) away, so what is kept in the scrollback stays bounded.
pub const LINK_BUDGET: usize = 256 * 1024;
const LINK_REFILL: usize = 2048;

const ESC: u8 = 0x1b;
const BEL: u8 = 0x07;

/// Operating-system commands let through as they are: setting and asking for colours.
const COLOURS: [&[u8]; 8] = [b"4", b"10", b"11", b"12", b"104", b"110", b"111", b"112"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Ground,
    /// An ESC was seen; it is held back until the next byte says what it starts.
    Escape,
    /// Inside another escape sequence, up to its last letter; `true` for `ESC [`, whose numbers
    /// come first.
    Sequence(bool),
    /// Inside an operating-system command, collected in `held` until it ends.
    Command,
    /// Inside a string that is dropped, or a command that grew too long.
    Dropping,
}

pub struct Filter {
    state: State,
    held: Vec<u8>,
    /// A character's bytes so far, when a read ended in the middle of it.
    partial: Vec<u8>,
    partial_len: usize,
    /// Marks passed on since the last character; `None` when no character came just before.
    marks: Option<u8>,
    links: usize,
}

impl Default for Filter {
    fn default() -> Self {
        Self {
            state: State::Ground,
            held: Vec::new(),
            partial: Vec::with_capacity(4),
            partial_len: 0,
            marks: None,
            links: LINK_BUDGET,
        }
    }
}

impl Filter {
    /// Appends what may be shown of `bytes` to `out`: never more than was read plus what was held
    /// back ([`HELD_MAX`] and a few bytes).
    pub fn push(&mut self, bytes: &[u8], out: &mut Vec<u8>) {
        for &b in bytes {
            self.byte(b, out);
        }
    }

    fn byte(&mut self, b: u8, out: &mut Vec<u8>) {
        match self.state {
            State::Ground => self.ground(b, out),
            State::Escape => self.after_escape(b, out),
            State::Sequence(long) => self.in_sequence(b, long, out),
            State::Command => self.in_command(b, out),
            State::Dropping => match b {
                ESC => self.state = State::Escape,
                BEL | 0x18 | 0x1a => self.state = State::Ground,
                _ => {}
            },
        }
    }

    fn after_escape(&mut self, b: u8, out: &mut Vec<u8>) {
        match b {
            b']' => {
                self.held.clear();
                self.state = State::Command;
            }
            b'P' | b'X' | b'^' | b'_' => self.state = State::Dropping,
            ESC => {}
            // Cancelled: nothing was started.
            0x18 | 0x1a => self.state = State::Ground,
            // A control character inside a sequence acts at once and the sequence goes on.
            0x00..=0x1f => self.control(b, out),
            0x7f => {}
            _ => {
                out.extend([ESC, b]);
                self.marks = None;
                self.state = match b {
                    b'[' => State::Sequence(true),
                    0x20..=0x2f => State::Sequence(false),
                    _ => State::Ground,
                };
            }
        }
    }

    fn in_sequence(&mut self, b: u8, long: bool, out: &mut Vec<u8>) {
        let last = if long { 0x40 } else { 0x30 };
        match b {
            ESC => {
                // Cancels the one under way, in case what follows is dropped.
                out.push(0x18);
                self.state = State::Escape;
            }
            0x18 | 0x1a => {
                out.push(b);
                self.state = State::Ground;
            }
            0x00..=0x1f => self.control(b, out),
            _ => {
                out.push(b);
                if (last..=0x7e).contains(&b) {
                    self.state = State::Ground;
                }
            }
        }
    }

    fn in_command(&mut self, b: u8, out: &mut Vec<u8>) {
        match b {
            BEL => {
                self.finish_command(&[BEL], out);
                self.state = State::Ground;
            }
            ESC => {
                self.finish_command(&[ESC, b'\\'], out);
                self.state = State::Escape;
            }
            0x18 | 0x1a => self.state = State::Ground,
            _ if self.held.len() >= HELD_MAX => {
                self.held.clear();
                self.state = State::Dropping;
            }
            _ => self.held.push(b),
        }
    }

    /// Passes on a finished command that is allowed, ended the way it was (`end`).
    fn finish_command(&mut self, end: &[u8], out: &mut Vec<u8>) {
        self.marks = None;
        let held = std::mem::take(&mut self.held);
        let number = held.split(|b| *b == b';').next().unwrap_or_default();
        if COLOURS.contains(&number) {
            out.extend([ESC, b']']);
            out.extend(&held);
            out.extend(end);
        } else if number == b"8" {
            // `8;parameters;address`; no address ends the link. The parameters are not used.
            let address = held.splitn(3, |b| *b == b';').nth(2).unwrap_or_default();
            out.extend(b"\x1b]8;;");
            if web_address(address) && address.len() <= self.links {
                self.links -= address.len();
                out.extend(address);
            }
            out.extend(end);
        }
        self.held = held;
        self.held.clear();
    }

    fn control(&mut self, b: u8, out: &mut Vec<u8>) {
        if b == b'\n' {
            self.links = (self.links + LINK_REFILL).min(LINK_BUDGET);
        }
        self.marks = None;
        out.push(b);
    }

    fn ground(&mut self, b: u8, out: &mut Vec<u8>) {
        if !self.partial.is_empty() {
            if b & 0xc0 == 0x80 {
                self.partial.push(b);
                if self.partial.len() == self.partial_len {
                    self.character(out);
                }
                return;
            }
            // Not a character after all: passed on for the emulator to show as unreadable.
            out.append(&mut self.partial);
            self.marks = None;
        }
        match b {
            ESC => self.state = State::Escape,
            0x00..=0x1f | 0x7f => self.control(b, out),
            0x20..=0x7e => {
                self.marks = Some(0);
                out.push(b);
            }
            0xc2..=0xf4 => {
                self.partial_len = match b {
                    0xc2..=0xdf => 2,
                    0xe0..=0xef => 3,
                    _ => 4,
                };
                self.partial.push(b);
            }
            _ => {
                self.marks = None;
                out.push(b);
            }
        }
    }

    /// A whole character of several bytes: shown, unless it is one mark too many.
    fn character(&mut self, out: &mut Vec<u8>) {
        let c = std::str::from_utf8(&self.partial)
            .ok()
            .and_then(|s| s.chars().next());
        match c.map(UnicodeWidthChar::width) {
            Some(Some(0)) => match self.marks {
                Some(n) if n < MARKS_MAX => self.marks = Some(n + 1),
                _ => self.partial.clear(),
            },
            Some(Some(_)) => self.marks = Some(0),
            // A control character, or bytes that are not one: the emulator decides.
            Some(None) | None => self.marks = None,
        }
        out.append(&mut self.partial);
    }
}

/// Whether `address` is one the terminal offers to open: `http` or `https`, with nothing in it
/// that is not plain printable text.
pub fn web_address(address: &[u8]) -> bool {
    let lower = address[..address.len().min(8)].to_ascii_lowercase();
    (lower.starts_with(b"http://") || lower.starts_with(b"https://"))
        && address.iter().all(|b| (0x21..=0x7e).contains(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(bytes: &[u8]) -> Vec<u8> {
        let mut whole = Vec::new();
        Filter::default().push(bytes, &mut whole);
        // Split anywhere, the result is the same.
        for size in [1, 2, 3, 7] {
            let (mut f, mut out) = (Filter::default(), Vec::new());
            for part in bytes.chunks(size) {
                f.push(part, &mut out);
            }
            assert_eq!(out, whole, "split every {size} bytes");
        }
        whole
    }

    fn same(bytes: &[u8]) {
        assert_eq!(run(bytes), bytes);
    }

    #[test]
    fn ordinary_output_passes_untouched() {
        same(b"plain\r\n\ttext\x08");
        same(b"\x1b[31mred\x1b[0m \x1b[2J\x1b[1;1H\x1b[?1049h\x1b(B\x1b7\x1b8\x1bM");
        same("naïve 日本語 e\u{301} 🦀".as_bytes());
        same(b"broken \xff\xfe \xe3\x81 end");
    }

    #[test]
    fn colours_pass_and_titles_clipboard_and_the_rest_do_not() {
        same(b"\x1b]11;?\x07\x1b]4;1;rgb:ff/00/00\x07\x1b]104\x07");
        for hostile in [
            &b"\x1b]0;title\x07"[..],
            b"\x1b]2;title\x1b\\",
            b"\x1b]52;c;ZXZpbA==\x07",
            b"\x1b]52;c;?\x07",
            b"\x1b]7;file://host/tmp\x07",
            b"\x1b]9;notify\x07",
            b"\x1b]50;font\x07",
            b"\x1b]777;notify;a;b\x07",
            b"\x1b]1337;File=name=eA==;inline=0:AAAA\x07",
            b"\x1bP$q q\x1b\\",
            b"\x1bP1000p\x1b\\",
            b"\x1b_Gf=24;AAAA\x1b\\",
            b"\x1b^private\x1b\\",
            b"\x1bXstring\x1b\\",
        ] {
            let mut text = b"a".to_vec();
            text.extend(hostile);
            text.push(b'b');
            let out = run(&text);
            let shown: Vec<u8> = out
                .iter()
                .copied()
                .filter(|b| !matches!(b, 0x1b | b'\\'))
                .collect();
            assert_eq!(shown, b"ab", "{}", String::from_utf8_lossy(hostile));
        }
    }

    #[test]
    fn a_control_character_inside_an_escape_does_not_hide_a_command() {
        assert_eq!(run(b"\x1b\n]52;c;AAAA\x07x"), b"\nx");
        assert_eq!(run(b"\x1b\x7f]0;t\x07x"), b"x");
        assert_eq!(run(b"\x1b\x1b]0;t\x07x"), b"x");
        assert_eq!(run(b"\x1b]0;t\x18x"), b"x");
    }

    #[test]
    fn a_command_that_never_ends_is_dropped_not_kept() {
        let mut f = Filter::default();
        let mut out = Vec::new();
        f.push(b"\x1b]4;", &mut out);
        for _ in 0..1000 {
            f.push(&[b'x'; 1024], &mut out);
        }
        assert!(out.is_empty());
        assert!(f.held.capacity() <= HELD_MAX * 2);
        f.push(b"\x07after", &mut out);
        assert_eq!(out, b"after");
    }

    #[test]
    fn only_web_links_are_kept() {
        assert_eq!(
            run(b"\x1b]8;id=1;https://a.example/x;y\x07t\x1b]8;;\x07"),
            b"\x1b]8;;https://a.example/x;y\x07t\x1b]8;;\x07"
        );
        for bad in [
            "file:///etc/passwd",
            "javascript:x",
            "ms-settings:",
            "ssh://h",
        ] {
            assert_eq!(
                run(format!("\x1b]8;;{bad}\x07t").as_bytes()),
                b"\x1b]8;;\x07t",
                "{bad}"
            );
        }
        assert!(!web_address("https://a.example/\u{202e}x".as_bytes()));
        assert!(!web_address(b"https"));
    }

    #[test]
    fn links_run_out_of_budget_and_line_feeds_give_it_back() {
        let mut f = Filter::default();
        let link = format!("\x1b]8;;https://a.example/{}\x07x", "p".repeat(4000));
        let mut out = Vec::new();
        for _ in 0..1000 {
            f.push(link.as_bytes(), &mut out);
        }
        assert!(out.len() < LINK_BUDGET + 1000 * 16, "{}", out.len());
        out.clear();
        f.push(b"\n\n\n", &mut out);
        f.push(link.as_bytes(), &mut out);
        assert!(out.len() > 4000);
    }

    #[test]
    fn marks_stay_with_their_character_and_do_not_pile_up() {
        let marks = "\u{301}".repeat(500);
        let kept = |s: &[u8]| String::from_utf8_lossy(s).matches('\u{301}').count();
        let out = run(format!("e{marks}").as_bytes());
        assert_eq!(kept(&out), MARKS_MAX as usize);
        // Moving the cursor back to pile more on the same place gets none.
        assert_eq!(kept(&run(format!("e\x1b[1G\x1b[1C{marks}").as_bytes())), 0);
        assert_eq!(kept(&run(format!("e\x08{marks}").as_bytes())), 0);
    }
}
