//! Invisible and unusual characters (N2k): the ones a reader cannot see, or could mistake for
//! another, found in a line of text so a view can draw each as a small outlined box. Pure: one
//! classifier, [`classify`], and one finder, [`find`]. The words shown for each kind (its label
//! in the box and its name in the tooltip) live in `ui::strings::unusual_label` / `unusual_name`.
//!
//! What counts, and why:
//! - zero-width characters (space, joiner, non-joiner), the word joiner and the byte order mark:
//!   they draw as nothing and can split a word or a name;
//! - the no-break space and the other Unicode spaces: they look like a space and are not one;
//! - bidirectional controls: they can reorder what is shown against what is compiled ("trojan
//!   source", CVE-2021-42574);
//! - C0 and C1 control characters except tab (and the line ends, which never reach a line);
//! - the soft hyphen: invisible unless a line breaks at it;
//! - a few common look-alikes of ASCII letters (Cyrillic and Greek), but only in a line that is
//!   otherwise plain ASCII, so real Cyrillic or Greek text is never marked.

use std::ops::Range;

/// What kind of unusual character one is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    ZeroWidthSpace,
    ZeroWidthNonJoiner,
    ZeroWidthJoiner,
    WordJoiner,
    ByteOrderMark,
    NoBreakSpace,
    /// Another Unicode space (en, em, thin, ideographic and the rest).
    OtherSpace,
    /// A bidirectional control (embedding, override, isolate, mark).
    Bidi,
    /// A C0 or C1 control character.
    Control,
    SoftHyphen,
    /// A letter that looks like an ASCII one, in otherwise ASCII text.
    Confusable,
}

/// The kind of `c` on its own, or `None` for an ordinary character. Look-alikes are not judged
/// here (they depend on the rest of the line): see [`confusable`] and [`find`].
pub fn classify(c: char) -> Option<Kind> {
    Some(match c {
        '\t' | '\n' | '\r' => return None,
        '\u{200B}' => Kind::ZeroWidthSpace,
        '\u{200C}' => Kind::ZeroWidthNonJoiner,
        '\u{200D}' => Kind::ZeroWidthJoiner,
        '\u{2060}' => Kind::WordJoiner,
        '\u{FEFF}' => Kind::ByteOrderMark,
        '\u{00A0}' | '\u{202F}' => Kind::NoBreakSpace,
        '\u{1680}' | '\u{2000}'..='\u{200A}' | '\u{205F}' | '\u{3000}' => Kind::OtherSpace,
        '\u{200E}'
        | '\u{200F}'
        | '\u{061C}'
        | '\u{202A}'..='\u{202E}'
        | '\u{2066}'..='\u{2069}' => Kind::Bidi,
        '\u{0000}'..='\u{001F}' | '\u{007F}'..='\u{009F}' => Kind::Control,
        '\u{00AD}' => Kind::SoftHyphen,
        _ => return None,
    })
}

/// The ASCII letter `c` is commonly mistaken for, when it is one of the usual look-alikes.
pub fn confusable(c: char) -> Option<char> {
    Some(match c {
        // Cyrillic.
        'а' => 'a',
        'е' => 'e',
        'о' => 'o',
        'р' => 'p',
        'с' => 'c',
        'у' => 'y',
        'х' => 'x',
        'і' => 'i',
        'ј' => 'j',
        'ѕ' => 's',
        'А' => 'A',
        'В' => 'B',
        'Е' => 'E',
        'К' => 'K',
        'М' => 'M',
        'Н' => 'H',
        'О' => 'O',
        'Р' => 'P',
        'С' => 'C',
        'Т' => 'T',
        'Х' => 'X',
        // Greek.
        'ο' => 'o',
        'α' => 'a',
        'ν' => 'v',
        'Α' => 'A',
        'Β' => 'B',
        'Ε' => 'E',
        'Η' => 'H',
        'Ι' => 'I',
        'Κ' => 'K',
        'Μ' => 'M',
        'Ν' => 'N',
        'Ο' => 'O',
        'Ρ' => 'P',
        'Τ' => 'T',
        'Χ' => 'X',
        'Υ' => 'Y',
        'Ζ' => 'Z',
        _ => return None,
    })
}

/// One unusual character in a line: its bytes, the character and its kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub range: Range<usize>,
    pub ch: char,
    pub kind: Kind,
}

/// Every unusual character in `line`, in order. Look-alikes count only when every other
/// character of the line is ASCII or itself unusual.
pub fn find(line: &str) -> Vec<Found> {
    if line.is_ascii() && !line.bytes().any(|b| b < 0x20 && b != b'\t' || b == 0x7F) {
        return Vec::new();
    }
    let ascii_looking = line
        .chars()
        .all(|c| c.is_ascii() || classify(c).is_some() || confusable(c).is_some());
    line.char_indices()
        .filter_map(|(i, ch)| {
            let kind = classify(ch).or_else(|| {
                (ascii_looking && confusable(ch).is_some()).then_some(Kind::Confusable)
            })?;
            Some(Found {
                range: i..i + ch.len_utf8(),
                ch,
                kind,
            })
        })
        .collect()
}

/// Every unusual character in a whole text, as byte ranges into it (the editor's boxes, N2l).
/// Lines are judged one at a time, as [`find`] does.
pub fn find_all(text: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut start = 0;
    for line in text.split('\n') {
        out.extend(
            find(line)
                .into_iter()
                .map(|f| start + f.range.start..start + f.range.end),
        );
        start += line.len() + 1;
    }
    out
}

/// `U+200B` for a character.
pub fn code_point(c: char) -> String {
    format!("U+{:04X}", c as u32)
}

/// `text` on one line with every character a reader cannot see written out (`[U+202E]`), for
/// words someone else wrote: a CI file, a flow in a repository. Ordinary and no-break spaces
/// stay; a tab or line end becomes a space.
pub fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.trim().chars() {
        match c {
            '\t' | '\n' | '\r' => out.push(' '),
            '\u{a0}' => out.push(c),
            _ if classify(c).is_some() => out.push_str(&format!("[{}]", code_point(c))),
            _ => out.push(c),
        }
    }
    out
}

/// Splits `0..len` at each found character: `(range, Some(found index))` for a character to box,
/// `(range, None)` for the plain text between. Empty pieces are left out.
pub fn pieces(len: usize, found: &[Found]) -> Vec<(Range<usize>, Option<usize>)> {
    let mut out = Vec::new();
    let mut at = 0;
    for (i, f) in found.iter().enumerate() {
        if f.range.start > at {
            out.push((at..f.range.start, None));
        }
        out.push((f.range.clone(), Some(i)));
        at = f.range.end;
    }
    if at < len {
        out.push((at..len, None));
    }
    out
}

/// `pieces` of `text` with its plain ones cut into words, each keeping the spaces after it.
pub fn words(
    text: &str,
    pieces: Vec<(Range<usize>, Option<usize>)>,
) -> Vec<(Range<usize>, Option<usize>)> {
    let mut out = Vec::new();
    for (range, which) in pieces {
        if which.is_some() {
            out.push((range, which));
            continue;
        }
        let mut at = range.start;
        let mut spaced = false;
        for (i, c) in text[range.clone()].char_indices() {
            if spaced && c != ' ' {
                out.push((at..range.start + i, None));
                at = range.start + i;
            }
            spaced = c == ' ';
        }
        if at < range.end {
            out.push((at..range.end, None));
        }
    }
    out
}

/// A whole-text layout difference a conflict view points out (N2k), since the boxes above
/// only see one line at a time and a conflict's two sides are shown with line ends dropped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// One side mixes CRLF and LF line ends.
    MixedEndings,
    /// One side ends its lines with CRLF and the other with LF.
    EndingsDiffer,
    /// One side indents some lines with tabs and others with spaces.
    MixedIndent,
    /// One side indents with tabs and the other with spaces.
    IndentDiffers,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Style {
    None,
    A,
    B,
    Mixed,
}

fn add(st: Style, next: Style) -> Style {
    match (st, next) {
        (s, Style::None) => s,
        (Style::None, n) => n,
        (s, n) if s == n => s,
        _ => Style::Mixed,
    }
}

/// (line ends: A = LF, B = CRLF; indentation: A = tabs, B = spaces) of one text.
fn styles(text: &[u8]) -> (Style, Style) {
    let (mut ends, mut indent) = (Style::None, Style::None);
    for line in text.split_inclusive(|b| *b == b'\n') {
        if line.ends_with(b"\r\n") {
            ends = add(ends, Style::B);
        } else if line.ends_with(b"\n") {
            ends = add(ends, Style::A);
        }
        indent = add(
            indent,
            match line.first() {
                Some(b'\t') => Style::A,
                Some(b' ') => Style::B,
                _ => Style::None,
            },
        );
    }
    (ends, indent)
}

/// What to point out about the layout of a conflict's two sides, mixed first. Pure.
pub fn layout(ours: &[u8], theirs: &[u8]) -> Vec<Layout> {
    let (oe, oi) = styles(ours);
    let (te, ti) = styles(theirs);
    let mut out = Vec::new();
    if oe == Style::Mixed || te == Style::Mixed {
        out.push(Layout::MixedEndings);
    } else if oe != Style::None && te != Style::None && oe != te {
        out.push(Layout::EndingsDiffer);
    }
    if oi == Style::Mixed || ti == Style::Mixed {
        out.push(Layout::MixedIndent);
    } else if oi != Style::None && ti != Style::None && oi != ti {
        out.push(Layout::IndentDiffers);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_differences_between_two_sides() {
        assert!(layout(b"a\nb\n", b"c\n").is_empty());
        assert_eq!(layout(b"a\r\nb\n", b"c\n"), [Layout::MixedEndings]);
        assert_eq!(layout(b"a\r\n", b"c\n"), [Layout::EndingsDiffer]);
        assert_eq!(layout(b"\ta\n  b\n", b"c\n"), [Layout::MixedIndent]);
        assert_eq!(
            layout(b"\ta\r\n", b"    a\n"),
            [Layout::EndingsDiffer, Layout::IndentDiffers]
        );
        // A side with no line end or no indentation says nothing about it.
        assert!(layout(b"a", b"\tb\r\n").is_empty());
    }

    fn kinds(s: &str) -> Vec<Kind> {
        find(s).into_iter().map(|f| f.kind).collect()
    }

    #[test]
    fn zero_width_and_joiners() {
        assert_eq!(classify('\u{200B}'), Some(Kind::ZeroWidthSpace));
        assert_eq!(classify('\u{200C}'), Some(Kind::ZeroWidthNonJoiner));
        assert_eq!(classify('\u{200D}'), Some(Kind::ZeroWidthJoiner));
        assert_eq!(classify('\u{2060}'), Some(Kind::WordJoiner));
        assert_eq!(classify('\u{FEFF}'), Some(Kind::ByteOrderMark));
    }

    #[test]
    fn spaces() {
        assert_eq!(classify('\u{00A0}'), Some(Kind::NoBreakSpace));
        assert_eq!(classify('\u{202F}'), Some(Kind::NoBreakSpace));
        for c in [
            '\u{2002}', '\u{2003}', '\u{2009}', '\u{200A}', '\u{3000}', '\u{1680}',
        ] {
            assert_eq!(classify(c), Some(Kind::OtherSpace), "{c:?}");
        }
        assert_eq!(classify(' '), None);
    }

    #[test]
    fn bidi_controls() {
        for c in [
            '\u{202A}', '\u{202B}', '\u{202C}', '\u{202D}', '\u{202E}', '\u{2066}', '\u{2067}',
            '\u{2068}', '\u{2069}', '\u{200E}', '\u{200F}', '\u{061C}',
        ] {
            assert_eq!(classify(c), Some(Kind::Bidi), "{c:?}");
        }
    }

    #[test]
    fn controls_except_tab() {
        assert_eq!(classify('\u{0000}'), Some(Kind::Control));
        assert_eq!(classify('\u{001B}'), Some(Kind::Control));
        assert_eq!(classify('\u{007F}'), Some(Kind::Control));
        assert_eq!(classify('\u{0085}'), Some(Kind::Control));
        assert_eq!(classify('\u{009F}'), Some(Kind::Control));
        assert_eq!(classify('\t'), None);
        assert!(find("a\tb").is_empty());
        assert_eq!(kinds("a\u{1b}[0m"), vec![Kind::Control]);
    }

    #[test]
    fn soft_hyphen() {
        assert_eq!(classify('\u{00AD}'), Some(Kind::SoftHyphen));
    }

    #[test]
    fn ordinary_text_has_nothing() {
        assert!(find("fn main() { println!(\"hi\"); }").is_empty());
        assert!(find("café naïve 日本語 emoji 🎉").is_empty());
    }

    #[test]
    fn confusables_only_in_ascii_looking_lines() {
        // A Cyrillic "а" in an English word.
        let f = find("let pаssword = 1;");
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].kind, Kind::Confusable);
        assert_eq!(f[0].ch, 'а');
        assert_eq!(f[0].range, 5..7);
        // Real Russian or Greek text is left alone.
        assert!(find("привет, мир").is_empty());
        assert!(find("// καλημέρα κόσμε").is_empty());
        // Another unusual character does not stop a look-alike being marked.
        assert_eq!(
            kinds("x\u{200B}о"),
            vec![Kind::ZeroWidthSpace, Kind::Confusable]
        );
    }

    #[test]
    fn ranges_are_byte_offsets() {
        let s = "a\u{FEFF}b\u{00A0}c";
        let f = find(s);
        assert_eq!(f.len(), 2);
        assert_eq!(&s[f[0].range.clone()], "\u{FEFF}");
        assert_eq!(&s[f[1].range.clone()], "\u{00A0}");
    }

    #[test]
    fn code_points() {
        assert_eq!(code_point('\u{200B}'), "U+200B");
        assert_eq!(code_point('\u{0}'), "U+0000");
        assert_eq!(code_point('\u{1F600}'), "U+1F600");
    }

    #[test]
    fn pieces_split_around_each_character() {
        let s = "ab\u{200B}c\u{00A0}";
        let f = find(s);
        let p = pieces(s.len(), &f);
        assert_eq!(
            p,
            vec![(0..2, None), (2..5, Some(0)), (5..6, None), (6..8, Some(1))]
        );
        assert_eq!(pieces(3, &[]), vec![(0..3, None)]);
        assert!(pieces(0, &[]).is_empty());
    }

    #[test]
    fn words_keep_the_spaces_after_them_and_leave_boxes_whole() {
        let s = "  one two\u{200B} three";
        let p = words(s, pieces(s.len(), &find(s)));
        let got: Vec<(&str, bool)> = p
            .iter()
            .map(|(r, w)| (&s[r.clone()], w.is_some()))
            .collect();
        assert_eq!(
            got,
            [
                ("  ", false),
                ("one ", false),
                ("two", false),
                ("\u{200B}", true),
                (" ", false),
                ("three", false)
            ]
        );
    }

    #[test]
    fn find_all_gives_ranges_in_the_whole_text() {
        let text = "plain\na\u{200B}b\nx\u{00A0}y";
        let found = find_all(text);
        assert_eq!(found.len(), 2);
        assert_eq!(&text[found[0].clone()], "\u{200B}");
        assert_eq!(&text[found[1].clone()], "\u{00A0}");
        assert!(find_all("all ascii\nlines").is_empty());
    }
}
