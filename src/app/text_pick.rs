//! Text picked freely in the diff, from any character to any other across lines, as in an editor
//! (maintainer, 2026-12-28). Positions are bytes of the lines as shown (tabs as spaces); what is
//! copied is the file's own text. Pure: the view turns the pointer into a [`TextAt`].

use std::ops::Range;

use super::diff_rows::TAB;
use crate::git::patch::{FilePatch, LineKind};

/// A place in the diff's text: a line (its hunk, its index there) and a byte of it as shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TextAt {
    pub line: (usize, usize),
    pub byte: usize,
}

/// Text picked from `anchor`, where the press was, to `head`, where the pointer is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextPick {
    pub anchor: TextAt,
    pub head: TextAt,
    /// The split half it was started in (0 the old side, 1 the new): the other is left out.
    pub side: Option<usize>,
}

impl TextPick {
    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    /// Whether lines of `kind` are in the half it was started in.
    pub fn takes(&self, kind: LineKind) -> bool {
        match self.side {
            Some(0) => kind != LineKind::Added,
            Some(_) => kind != LineKind::Removed,
            None => true,
        }
    }

    /// The bytes picked of the line at `line`, `len` bytes long as shown.
    pub fn on_line(
        &self,
        line: (usize, usize),
        len: usize,
        kind: LineKind,
    ) -> Option<Range<usize>> {
        let (from, to) = (self.anchor.min(self.head), self.anchor.max(self.head));
        if self.is_empty() || line < from.line || line > to.line || !self.takes(kind) {
            return None;
        }
        let start = if line == from.line { from.byte } else { 0 };
        let end = if line == to.line { to.byte } else { len };
        Some(start.min(len)..end.min(len))
    }

    /// The picked text as it is in the file, without the diff's `+` and `-`.
    pub fn text(&self, patch: &FilePatch) -> String {
        let mut out: Vec<&str> = Vec::new();
        for (h, hunk) in patch.hunks.iter().enumerate() {
            for (i, l) in hunk.lines.iter().enumerate() {
                let raw = l.text.strip_suffix('\r').unwrap_or(&l.text);
                if let Some(r) = self.on_line((h, i), usize::MAX, l.kind) {
                    out.push(&raw[raw_byte(raw, r.start)..raw_byte(raw, r.end)]);
                }
            }
        }
        out.join("\n")
    }
}

/// The byte of `raw` drawn at byte `shown` of the line as shown.
fn raw_byte(raw: &str, shown: usize) -> usize {
    let mut at = 0;
    for (i, c) in raw.char_indices() {
        if at >= shown {
            return i;
        }
        at += if c == '\t' { TAB.len() } else { c.len_utf8() };
    }
    raw.len()
}

/// The word at `byte` of `text`: letters, digits and `_`, or else the one character there.
pub fn word_at(text: &str, byte: usize) -> Range<usize> {
    let Some((at, here)) = text.char_indices().take_while(|(i, _)| *i <= byte).last() else {
        return 0..0;
    };
    let in_word = |c: char| c.is_alphanumeric() || c == '_';
    if !in_word(here) {
        return at..at + here.len_utf8();
    }
    let start = text[..at]
        .char_indices()
        .rev()
        .take_while(|(_, c)| in_word(*c))
        .last()
        .map_or(at, |(i, _)| i);
    let end = text[at..]
        .find(|c| !in_word(c))
        .map_or(text.len(), |n| at + n);
    start..end
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATCH: &str = "diff --git a/f b/f\n--- a/f\n+++ b/f\n\
        @@ -1,3 +1,3 @@\n ctx\n-let a = price;\n+\tlet b = é;\r\n tail\n";

    fn pick(a: (usize, usize), b: (usize, usize), side: Option<usize>) -> TextPick {
        let at = |(i, byte)| TextAt { line: (0, i), byte };
        TextPick {
            anchor: at(a),
            head: at(b),
            side,
        }
    }

    fn patch() -> FilePatch {
        FilePatch::parse(PATCH).unwrap()
    }

    #[test]
    fn copies_from_any_character_to_any_other_either_way_round() {
        let p = patch();
        assert_eq!(pick((1, 4), (1, 9), None).text(&p), "a = p");
        assert_eq!(pick((1, 9), (1, 4), None).text(&p), "a = p");
        // A tab counts as it is drawn and is copied as a tab; the CRLF's `\r` stays behind.
        let across = pick((1, 8), (3, 2), None);
        assert_eq!(across.text(&p), "price;\n\tlet b = é;\nta");
        assert_eq!(pick((2, TAB.len()), (2, 999), None).text(&p), "let b = é;");
        assert_eq!(pick((1, 4), (1, 4), None).text(&p), "");
    }

    #[test]
    fn a_split_half_keeps_to_its_own_side() {
        let p = patch();
        assert_eq!(
            pick((0, 0), (3, 4), Some(0)).text(&p),
            "ctx\nlet a = price;\ntail"
        );
        assert_eq!(
            pick((0, 0), (3, 4), Some(1)).text(&p),
            "ctx\n\tlet b = é;\ntail"
        );
        let p = pick((0, 1), (3, 4), Some(1));
        assert_eq!(p.on_line((0, 0), 3, LineKind::Context), Some(1..3));
        assert_eq!(p.on_line((0, 1), 14, LineKind::Removed), None);
    }

    #[test]
    fn a_word_is_found_under_the_pointer() {
        assert_eq!(word_at("let my_é2 = 1;", 6), 4..10);
        assert_eq!(word_at("a = b", 2), 2..3);
        assert_eq!(word_at("end", 3), 0..3);
        assert_eq!(word_at("", 0), 0..0);
    }
}
