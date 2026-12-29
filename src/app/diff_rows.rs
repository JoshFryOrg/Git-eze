//! The rows the diff view draws, built from one file's parsed patch ([`FilePatch`]): a divider
//! row before each hunk and a row per line, as one column (unified) or as old and new side by side
//! (split). Removed and added lines in a hunk are paired, and a pair that is alike enough gets its
//! changed words marked ([`word_diff`]). Pure, so it is built off the UI thread and tested here.

use std::ops::Range;

use std::collections::HashMap;

use crate::app::syntax::{self, LineSpans};
use crate::app::word_diff::{self, Unit};
use crate::git::patch::{FilePatch, LineKind, PatchLine};

/// Spaces a tab is shown as.
pub const TAB: &str = "    ";

/// One line of the patch as drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cell {
    pub kind: LineKind,
    /// The line number on the side this cell stands for (old for a removal, new otherwise).
    pub no: usize,
    /// The other number of a context line (its old number), for the unified gutter.
    pub old_no: Option<usize>,
    /// The text shown: tabs as spaces, no trailing `\r`.
    pub text: String,
    /// Changed words in `text`, as byte ranges.
    pub words: Box<[Range<usize>]>,
    /// Syntax colours in `text`: byte ranges and the theme's colour name (a boxed slice, so a
    /// split row of two cells stays small).
    pub syntax: Box<[(Range<usize>, &'static str)]>,
    /// The hunk and the line's index in it, to find its original text.
    pub at: (usize, usize),
}

/// A row of the unified view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    /// The divider before hunk `n`.
    Hunk(usize),
    Line(Cell),
}

/// A row of the split view: old on the left, new on the right.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SplitRow {
    Hunk(usize),
    Pair(Option<Cell>, Option<Cell>),
}

/// Everything the diff view needs to draw one file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiffRows {
    pub unified: Vec<Row>,
    pub split: Vec<SplitRow>,
    /// Characters in the longest shown line, to size the rows for sideways scrolling.
    pub longest: usize,
    /// The largest line number, to size the gutters.
    pub max_no: usize,
    /// Set when the change only touches line endings: the view says so instead of rows.
    pub line_endings: Option<crate::git::patch::LineEndings>,
}

impl DiffRows {
    /// How many rows the unified or split view has.
    pub fn count(&self, split: bool) -> usize {
        if split {
            self.split.len()
        } else {
            self.unified.len()
        }
    }

    /// The rows for `patch`, word changes found at `unit` (`None`: whole lines only).
    pub fn build(patch: &FilePatch, unit: Option<Unit>, colours: Option<&Colours>) -> Self {
        let mut out = Self {
            line_endings: patch.only_line_endings(),
            ..Self::default()
        };
        for (h, hunk) in patch.hunks.iter().enumerate() {
            out.unified.push(Row::Hunk(h));
            out.split.push(SplitRow::Hunk(h));
            let mut cells: Vec<Cell> = hunk
                .lines
                .iter()
                .enumerate()
                .map(|(i, l)| {
                    let no = match l.kind {
                        LineKind::Removed => l.old_no.unwrap_or(0),
                        _ => l.new_no.unwrap_or(0),
                    };
                    Cell {
                        kind: l.kind,
                        no,
                        old_no: l.old_no,
                        text: shown(&l.text),
                        words: Box::default(),
                        syntax: colours
                            .and_then(|c| c.for_line(l, (h, i)))
                            .map(|s| {
                                let raw = l.text.strip_suffix('\r').unwrap_or(&l.text);
                                syntax::expand_tabs(raw, s, TAB.len()).into_boxed_slice()
                            })
                            .unwrap_or_default(),
                        at: (h, i),
                    }
                })
                .collect();
            for c in &cells {
                out.longest = out.longest.max(c.text.chars().count());
                out.max_no = out.max_no.max(c.no).max(c.old_no.unwrap_or(0));
            }
            // Runs of removals followed by runs of additions, paired line by line.
            let mut i = 0;
            while i < cells.len() {
                if cells[i].kind == LineKind::Context {
                    let c = cells[i].clone();
                    out.unified.push(Row::Line(c.clone()));
                    out.split.push(SplitRow::Pair(Some(c.clone()), Some(c)));
                    i += 1;
                    continue;
                }
                let del_start = i;
                while i < cells.len() && cells[i].kind == LineKind::Removed {
                    i += 1;
                }
                let add_start = i;
                while i < cells.len() && cells[i].kind == LineKind::Added {
                    i += 1;
                }
                let (dels, adds) = (add_start - del_start, i - add_start);
                if let Some(unit) = unit {
                    for k in 0..dels.min(adds) {
                        let (d, a) = (del_start + k, add_start + k);
                        if let Some((wd, wa)) =
                            word_diff::changed(&cells[d].text, &cells[a].text, unit)
                        {
                            cells[d].words = wd.into_boxed_slice();
                            cells[a].words = wa.into_boxed_slice();
                        }
                    }
                }
                for c in &cells[del_start..i] {
                    out.unified.push(Row::Line(c.clone()));
                }
                for k in 0..dels.max(adds) {
                    let left = (k < dels).then(|| cells[del_start + k].clone());
                    let right = (k < adds).then(|| cells[add_start + k].clone());
                    out.split.push(SplitRow::Pair(left, right));
                }
            }
        }
        out
    }

    /// The row index of each hunk's divider in the unified or split list.
    pub fn hunk_rows(&self, split: bool) -> Vec<usize> {
        if split {
            self.split
                .iter()
                .enumerate()
                .filter_map(|(i, r)| matches!(r, SplitRow::Hunk(_)).then_some(i))
                .collect()
        } else {
            self.unified
                .iter()
                .enumerate()
                .filter_map(|(i, r)| matches!(r, Row::Hunk(_)).then_some(i))
                .collect()
        }
    }

    /// The row showing the line at `at` (hunk, index), in the unified or split list.
    pub fn row_of(&self, at: (usize, usize), split: bool) -> Option<usize> {
        if split {
            self.split.iter().position(|r| match r {
                SplitRow::Pair(l, r) => {
                    l.as_ref().is_some_and(|c| c.at == at) || r.as_ref().is_some_and(|c| c.at == at)
                }
                SplitRow::Hunk(_) => false,
            })
        } else {
            self.unified
                .iter()
                .position(|r| matches!(r, Row::Line(c) if c.at == at))
        }
    }

    /// How many characters row `ix` shows on its longer side.
    fn chars(&self, ix: usize, split: bool) -> usize {
        let len = |c: &Cell| c.text.chars().count();
        if split {
            match &self.split[ix] {
                SplitRow::Pair(l, r) => {
                    let len = |c: &Option<Cell>| c.as_ref().map_or(0, len);
                    len(l).max(len(r))
                }
                SplitRow::Hunk(_) => 0,
            }
        } else {
            match &self.unified[ix] {
                Row::Line(c) => len(c),
                Row::Hunk(_) => 0,
            }
        }
    }

    /// Where each row lands when lines wrap after `columns` characters.
    pub fn wrapped(&self, split: bool, columns: usize) -> WrappedLines {
        let count = self.count(split);
        let mut above = Vec::with_capacity(count + 1);
        let mut total = 0;
        above.push(0);
        for ix in 0..count {
            total += self.chars(ix, split).div_ceil(columns.max(1)).max(1);
            above.push(total);
        }
        WrappedLines(above)
    }

    /// Every shown line once, in order, for finding text in the diff.
    pub fn lines(&self) -> impl Iterator<Item = &Cell> {
        self.unified.iter().filter_map(|r| match r {
            Row::Line(c) => Some(c),
            Row::Hunk(_) => None,
        })
    }

    /// The next (`forward`) or previous hunk divider from row `from`, wrapping.
    pub fn step_hunk(&self, from: usize, forward: bool, split: bool) -> Option<usize> {
        let rows = self.hunk_rows(split);
        if rows.is_empty() {
            return None;
        }
        Some(if forward {
            rows.iter().copied().find(|&r| r > from).unwrap_or(rows[0])
        } else {
            rows.iter()
                .rev()
                .copied()
                .find(|&r| r < from)
                .unwrap_or(*rows.last().expect("not empty"))
        })
    }
}

/// For a wrapped diff, the lines drawn above each row, then the total: counted from characters
/// (the font is monospaced), so off by a little where a line breaks early between words. Rows are
/// measured as they are drawn; this places the ones that are not.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WrappedLines(Vec<usize>);

impl WrappedLines {
    pub fn above(&self, row: usize) -> usize {
        self.0.get(row).copied().unwrap_or_else(|| self.total())
    }

    pub fn total(&self) -> usize {
        self.0.last().copied().unwrap_or(0)
    }

    /// The row drawn at `line`.
    pub fn row_of(&self, line: usize) -> usize {
        let past = self.0.partition_point(|&above| above <= line);
        past.saturating_sub(1).min(self.0.len().saturating_sub(2))
    }

    /// The row at the share `f` (0 to 1) of the whole height.
    pub fn row_at(&self, f: f32) -> usize {
        self.row_of((f * self.total() as f32) as usize)
    }
}

/// A patch line as shown: tabs as spaces, a CRLF file's `\r` dropped.
fn shown(text: &str) -> String {
    text.strip_suffix('\r').unwrap_or(text).replace('\t', TAB)
}

/// Syntax colours for one diff (decisions/syntax-colours.md): each side's whole file coloured when
/// it could be read (D2), else the patch's own lines for that side, coloured in order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Colours {
    old: Option<Vec<LineSpans>>,
    new: Option<Vec<LineSpans>>,
    /// Lines of a side with no whole file, by (hunk, line index).
    patch: HashMap<(usize, usize), LineSpans>,
}

impl Colours {
    /// Colours for `patch` of the file at `path`; `old` and `new` are the whole file's sides when
    /// read. `None` when the file's kind has no grammar.
    pub fn build(
        path: &str,
        patch: &FilePatch,
        old: Option<&str>,
        new: Option<&str>,
    ) -> Option<Self> {
        if !syntax::known(path) {
            return None;
        }
        let mut out = Self {
            old: old.and_then(|t| syntax::lines(path, t)),
            new: new.and_then(|t| syntax::lines(path, t)),
            patch: HashMap::new(),
        };
        for removed_side in [true, false] {
            if (removed_side && out.old.is_some()) || (!removed_side && out.new.is_some()) {
                continue;
            }
            let wanted = |k: LineKind| match k {
                LineKind::Context => true,
                LineKind::Removed => removed_side,
                LineKind::Added => !removed_side,
            };
            let mut at = Vec::new();
            let mut text = String::new();
            for (h, hunk) in patch.hunks.iter().enumerate() {
                for (i, l) in hunk.lines.iter().enumerate() {
                    if wanted(l.kind) {
                        at.push((h, i, l.kind));
                        text.push_str(l.text.strip_suffix('\r').unwrap_or(&l.text));
                        text.push('\n');
                    }
                }
            }
            if let Some(lines) = syntax::lines(path, &text) {
                for ((h, i, kind), spans) in at.into_iter().zip(lines) {
                    // A context line is coloured once, from the new side.
                    if kind != LineKind::Context || !removed_side {
                        out.patch.insert((h, i), spans);
                    }
                }
            }
        }
        Some(out)
    }

    /// The colours of one patch line at `at` (hunk, index).
    fn for_line(&self, l: &PatchLine, at: (usize, usize)) -> Option<&LineSpans> {
        let (side, no) = match l.kind {
            LineKind::Removed => (&self.old, l.old_no),
            _ => (&self.new, l.new_no),
        };
        match side {
            Some(lines) => no.and_then(|n| lines.get(n.checked_sub(1)?)),
            None => self.patch.get(&at),
        }
    }
}

/// The text of the lines between two positions (inclusive, in patch order) for copying: each
/// line's original text, without its `+`, `-` or space prefix.
pub fn copy_text(patch: &FilePatch, lines: &[(usize, usize)]) -> String {
    let mut out = String::new();
    for &(h, i) in lines {
        if let Some(l) = patch.hunks.get(h).and_then(|h| h.lines.get(i)) {
            out.push_str(l.text.strip_suffix('\r').unwrap_or(&l.text));
            out.push('\n');
        }
    }
    out
}

/// How a stretch of a shown line is painted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paint {
    /// A changed word.
    Word,
    /// A Find match.
    Found,
    /// The current Find match.
    Current,
}

/// Sorted, non-overlapping stretches of a `len`-byte line to paint: Find matches over changed
/// words. `found` holds a match's range and whether it is the current one.
pub fn paint_runs(
    len: usize,
    words: &[Range<usize>],
    found: &[(Range<usize>, bool)],
) -> Vec<(Range<usize>, Paint)> {
    let mut level = vec![None::<Paint>; len];
    for r in words {
        for l in &mut level[r.start.min(len)..r.end.min(len)] {
            *l = Some(Paint::Word);
        }
    }
    for (r, current) in found {
        let p = if *current {
            Paint::Current
        } else {
            Paint::Found
        };
        for l in &mut level[r.start.min(len)..r.end.min(len)] {
            *l = Some(p);
        }
    }
    let mut out: Vec<(Range<usize>, Paint)> = Vec::new();
    for (i, l) in level.into_iter().enumerate() {
        let Some(p) = l else { continue };
        match out.last_mut() {
            Some((r, q)) if r.end == i && *q == p => r.end = i + 1,
            _ => out.push((i..i + 1, p)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATCH: &str = "diff --git a/f b/f\n--- a/f\n+++ b/f\n\
        @@ -1,4 +1,4 @@ fn top\n ctx\n-let a = price;\n-gone\n+let a = cost;\n tail\n\
        @@ -10,2 +10,3 @@\n x\n+\tnew line\r\n+more\n";

    fn rows() -> DiffRows {
        DiffRows::build(&FilePatch::parse(PATCH).unwrap(), Some(Unit::Words), None)
    }

    #[test]
    fn unified_rows_are_dividers_then_lines_in_patch_order() {
        let r = rows();
        let kinds: Vec<String> = r
            .unified
            .iter()
            .map(|row| match row {
                Row::Hunk(h) => format!("@{h}"),
                Row::Line(c) => format!("{:?}{}", c.kind, c.no),
            })
            .collect();
        assert_eq!(
            kinds,
            [
                "@0",
                "Context1",
                "Removed2",
                "Removed3",
                "Added2",
                "Context3",
                "@1",
                "Context10",
                "Added11",
                "Added12"
            ]
        );
        assert_eq!(r.hunk_rows(false), [0, 6]);
    }

    #[test]
    fn split_pairs_removals_with_additions() {
        let r = rows();
        let SplitRow::Pair(Some(l), Some(rt)) = &r.split[2] else {
            panic!("{:?}", r.split[2]);
        };
        assert_eq!(
            (l.text.as_str(), rt.text.as_str()),
            ("let a = price;", "let a = cost;")
        );
        // The second removal has no partner.
        assert!(matches!(&r.split[3], SplitRow::Pair(Some(c), None) if c.text == "gone"));
        // Additions after a context line stand alone on the right.
        assert!(matches!(&r.split[7], SplitRow::Pair(None, Some(c)) if c.no == 11));
    }

    #[test]
    fn paired_lines_get_their_changed_words() {
        let r = rows();
        let SplitRow::Pair(Some(l), Some(rt)) = &r.split[2] else {
            panic!();
        };
        assert_eq!(&l.text[l.words[0].clone()], "price");
        assert_eq!(&rt.text[rt.words[0].clone()], "cost");
        // Without a unit, no word marks.
        let plain = DiffRows::build(&FilePatch::parse(PATCH).unwrap(), None, None);
        assert!(plain.lines().all(|c| c.words.is_empty()));
    }

    #[test]
    fn tabs_and_carriage_returns_are_shown_plainly() {
        let r = rows();
        let c = r.lines().find(|c| c.no == 11).unwrap();
        assert_eq!(c.text, "    new line");
        assert_eq!(r.longest, "let a = price;".len());
        assert_eq!(r.max_no, 12);
    }

    #[test]
    fn rows_are_found_by_line_and_hunks_step_round() {
        let r = rows();
        assert_eq!(r.row_of((1, 1), false), Some(8));
        assert_eq!(r.row_of((0, 3), true), Some(2));
        assert_eq!(r.step_hunk(0, true, false), Some(6));
        assert_eq!(r.step_hunk(6, true, false), Some(0));
        assert_eq!(r.step_hunk(3, false, false), Some(0));
        assert_eq!(r.step_hunk(0, false, false), Some(6));
    }

    #[test]
    fn copies_the_original_text_of_lines() {
        let p = FilePatch::parse(PATCH).unwrap();
        assert_eq!(
            copy_text(&p, &[(0, 1), (1, 1)]),
            "let a = price;\n\tnew line\n"
        );
    }

    #[test]
    fn find_matches_paint_over_changed_words() {
        let runs = paint_runs(10, &[0..6, 6..6], &[(4..8, true)]);
        assert_eq!(runs, [(0..4, Paint::Word), (4..8, Paint::Current)]);
        assert_eq!(paint_runs(3, &[1..9, 9..9], &[]), [(1..3, Paint::Word)]);
        assert!(paint_runs(0, &[], &[]).is_empty());
    }

    #[test]
    fn a_thousand_line_file_builds_quickly() {
        let mut text = String::from("--- a/f\n+++ b/f\n@@ -1,1000 +1,1000 @@\n");
        for i in 0..1000 {
            text.push_str(&format!("-let value_{i} = compute({i}, alpha);\n"));
        }
        for i in 0..1000 {
            text.push_str(&format!("+let value_{i} = compute({i}, beta);\n"));
        }
        let p = FilePatch::parse(&text).unwrap();
        let started = std::time::Instant::now();
        let r = DiffRows::build(&p, Some(Unit::Words), None);
        assert_eq!(r.unified.len(), 2001);
        assert_eq!(r.split.len(), 1001);
        assert!(started.elapsed().as_secs() < 5);
    }
}

/// A mark on the diff's overview strip, beside the scrollbar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Added,
    Removed,
    /// A Find match; `true` for the one shown now.
    Found(bool),
}

/// The overview strip's marks: `(row, mark)` for every changed line and Find match, in row
/// order. `split` reads the split rows; `side` picks one half (0 old, 1 new) or both. `found`
/// says whether a line (by its `at`) holds a Find match, and whether that is the current one.
pub fn overview(
    rows: &DiffRows,
    split: bool,
    side: Option<usize>,
    found: impl Fn((usize, usize)) -> Option<bool>,
) -> Vec<(usize, Mark)> {
    let mark = |c: &Cell| {
        found(c.at).map(Mark::Found).or(match c.kind {
            LineKind::Added => Some(Mark::Added),
            LineKind::Removed => Some(Mark::Removed),
            _ => None,
        })
    };
    let mut out = Vec::new();
    if split {
        for (i, r) in rows.split.iter().enumerate() {
            if let SplitRow::Pair(l, r) = r {
                let cells = [(0, l), (1, r)];
                let m = cells
                    .iter()
                    .filter(|(s, _)| side.is_none_or(|w| w == *s))
                    .filter_map(|(_, c)| c.as_ref().and_then(mark))
                    // A match outranks a change on the same row.
                    .max_by_key(|m| matches!(m, Mark::Found(_)));
                if let Some(m) = m {
                    out.push((i, m));
                }
            }
        }
    } else {
        for (i, r) in rows.unified.iter().enumerate() {
            if let Row::Line(c) = r
                && let Some(m) = mark(c)
            {
                out.push((i, m));
            }
        }
    }
    out
}

#[cfg(test)]
mod overview_tests {
    use super::*;

    fn cell(kind: LineKind, at: (usize, usize)) -> Cell {
        Cell {
            kind,
            no: 1,
            old_no: None,
            text: String::new(),
            words: Box::default(),
            syntax: Box::default(),
            at,
        }
    }

    #[test]
    fn marks_changes_and_matches_per_side() {
        let rows = DiffRows {
            unified: vec![
                Row::Hunk(0),
                Row::Line(cell(LineKind::Context, (0, 0))),
                Row::Line(cell(LineKind::Removed, (0, 1))),
                Row::Line(cell(LineKind::Added, (0, 2))),
            ],
            split: vec![
                SplitRow::Hunk(0),
                SplitRow::Pair(
                    Some(cell(LineKind::Context, (0, 0))),
                    Some(cell(LineKind::Context, (0, 0))),
                ),
                SplitRow::Pair(
                    Some(cell(LineKind::Removed, (0, 1))),
                    Some(cell(LineKind::Added, (0, 2))),
                ),
            ],
            ..Default::default()
        };
        let none = |_| None;
        assert_eq!(
            overview(&rows, false, None, none),
            vec![(2, Mark::Removed), (3, Mark::Added)]
        );
        assert_eq!(
            overview(&rows, true, Some(0), none),
            vec![(2, Mark::Removed)]
        );
        assert_eq!(overview(&rows, true, Some(1), none), vec![(2, Mark::Added)]);
        let hit = |at: (usize, usize)| (at == (0, 0)).then_some(true);
        assert_eq!(
            overview(&rows, false, None, hit),
            vec![(1, Mark::Found(true)), (2, Mark::Removed), (3, Mark::Added)]
        );
    }

    #[test]
    fn colours_come_from_the_whole_file_or_else_the_patch() {
        let patch = "diff --git a/a.rs b/a.rs\n--- a/a.rs\n+++ b/a.rs\n\
            @@ -2,2 +2,2 @@\n let a = 1;\n-let b = 2;\n+\tlet b = 3;\n";
        let fp = FilePatch::parse(patch).unwrap();
        let old = "/*\nlet a = 1;\nlet b = 2;\n";
        let new = "/*\nlet a = 1;\n\tlet b = 3;\n";
        // Whole files: line 2 sits inside an open block comment, so it is all comment.
        let whole = Colours::build("a.rs", &fp, Some(old), Some(new)).unwrap();
        let r = DiffRows::build(&fp, None, Some(&whole));
        let Row::Line(ctx) = &r.unified[1] else {
            panic!()
        };
        assert_eq!(*ctx.syntax, [(0..10, "comment")]);
        // Without the files, the patch's own lines: `let` is a keyword, and the tab moved it.
        let lines = Colours::build("a.rs", &fp, None, None).unwrap();
        let r = DiffRows::build(&fp, None, Some(&lines));
        let Row::Line(ctx) = &r.unified[1] else {
            panic!()
        };
        assert_eq!(ctx.syntax.first(), Some(&(0..3, "keyword")));
        let Row::Line(added) = &r.unified[3] else {
            panic!()
        };
        assert_eq!(added.syntax.first(), Some(&(4..7, "keyword")));
        // No grammar, no colours.
        assert!(Colours::build("a.unknownext", &fp, None, None).is_none());
    }

    #[test]
    fn wrapped_rows_are_placed_by_their_lines() {
        let line = |n: usize| {
            Row::Line(Cell {
                kind: LineKind::Context,
                no: 1,
                old_no: None,
                text: "x".repeat(n),
                words: Box::default(),
                syntax: Box::default(),
                at: (0, 0),
            })
        };
        let rows = DiffRows {
            unified: vec![Row::Hunk(0), line(0), line(25), line(10)],
            ..Default::default()
        };
        let w = rows.wrapped(false, 10);
        assert_eq!(w, WrappedLines(vec![0, 1, 2, 5, 6]));
        assert_eq!((w.above(2), w.above(9), w.total()), (2, 6, 6));
        // Every line of a wrapped row is that row; past the end is the last one.
        let at: Vec<usize> = [0, 2, 3, 4, 5, 99].map(|l| w.row_of(l)).into();
        assert_eq!(at, [0, 2, 2, 2, 3, 3]);
        assert_eq!((w.row_at(0.), w.row_at(0.5), w.row_at(1.)), (0, 2, 3));
        assert_eq!(WrappedLines::default().row_of(4), 0);
    }
}
