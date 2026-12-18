//! Builds patches for `git apply` from one file's unified diff: a whole hunk, or a selection of
//! lines with recomputed hunk headers. Pure: text in, text out.
//!
//! Direction matters for a partial selection. A patch applied forwards (`git apply --cached`, to
//! stage) keeps an unselected removal as context and drops an unselected addition; a patch applied
//! in reverse (`-R`, to unstage or discard) does the opposite, because the side it is applied to is
//! the new one.

use std::fmt::Write as _;

/// Which way a change that touches only line endings went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineEndings {
    /// Windows endings (CRLF) became Unix ones (LF).
    ToLf,
    /// Unix endings became Windows ones.
    ToCrlf,
    /// Some lines each way.
    Mixed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    Context,
    Added,
    Removed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PatchLine {
    pub kind: LineKind,
    /// The line without its prefix or `\n` (a CRLF file keeps its `\r`).
    pub text: String,
    /// Followed by `\ No newline at end of file`.
    pub no_newline: bool,
    /// Line number on the old side (context and removals).
    pub old_no: Option<usize>,
    /// Line number on the new side (context and additions).
    pub new_no: Option<usize>,
}

impl PatchLine {
    pub fn is_change(&self) -> bool {
        self.kind != LineKind::Context
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hunk {
    pub old_start: usize,
    pub old_count: usize,
    pub new_start: usize,
    pub new_count: usize,
    /// Text after the closing `@@` (the function name git found), with its leading space.
    pub section: String,
    pub lines: Vec<PatchLine>,
}

/// One file's patch: the `diff --git` header lines and its hunks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilePatch {
    pub header: Vec<String>,
    pub hunks: Vec<Hunk>,
}

/// Which way the built patch will be applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// As is: `git apply --cached` (stage).
    Forward,
    /// With `-R`: `git apply --cached -R` (unstage) or `git apply -R` (discard).
    Reverse,
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum PatchError {
    #[error("there is no patch text")]
    Empty,
    #[error("binary files cannot be staged by hunk or line")]
    Binary,
    #[error("unreadable hunk header: {0}")]
    BadHeader(String),
    #[error("the selection contains no changed lines")]
    NothingSelected,
    #[error("only the whole change can be applied here")]
    WholeOnly,
}

impl FilePatch {
    /// `Some` when every change only adds or drops a line's `\r`: each hunk removes and adds
    /// the same lines in the same order, differing only in their endings. Pure.
    pub fn only_line_endings(&self) -> Option<LineEndings> {
        let (mut to_lf, mut to_crlf) = (0usize, 0usize);
        for hunk in &self.hunks {
            let of = |kind| hunk.lines.iter().filter(move |l| l.kind == kind);
            let (gone, came): (Vec<_>, Vec<_>) = (
                of(LineKind::Removed).collect(),
                of(LineKind::Added).collect(),
            );
            if gone.len() != came.len() {
                return None;
            }
            for (a, b) in gone.iter().zip(&came) {
                let (ta, tb) = (a.text.strip_suffix('\r'), b.text.strip_suffix('\r'));
                match (ta, tb) {
                    (Some(x), None) if x == b.text => to_lf += 1,
                    (None, Some(y)) if y == a.text => to_crlf += 1,
                    _ => return None,
                }
            }
        }
        match (to_lf, to_crlf) {
            (0, 0) => None,
            (_, 0) => Some(LineEndings::ToLf),
            (0, _) => Some(LineEndings::ToCrlf),
            _ => Some(LineEndings::Mixed),
        }
    }

    pub fn parse(text: &str) -> Result<Self, PatchError> {
        let mut lines: Vec<&str> = text.split('\n').collect();
        if lines.last() == Some(&"") {
            lines.pop();
        }
        if lines.is_empty() {
            return Err(PatchError::Empty);
        }
        let mut header = Vec::new();
        let mut hunks: Vec<Hunk> = Vec::new();
        // Lines still expected on each side of the current hunk.
        let (mut old_left, mut new_left) = (0usize, 0usize);
        let (mut old_no, mut new_no) = (0usize, 0usize);
        for line in lines {
            if line.starts_with("@@") {
                let h = parse_hunk_header(line)?;
                (old_left, new_left) = (h.old_count, h.new_count);
                (old_no, new_no) = (h.old_start, h.new_start);
                hunks.push(h);
                continue;
            }
            let Some(hunk) = hunks.last_mut() else {
                if line.starts_with("Binary files ") || line == "GIT binary patch" {
                    return Err(PatchError::Binary);
                }
                header.push(line.to_string());
                continue;
            };
            if line.starts_with('\\') {
                if let Some(last) = hunk.lines.last_mut() {
                    last.no_newline = true;
                }
                continue;
            }
            if old_left == 0 && new_left == 0 {
                continue; // Trailing text after the last hunk.
            }
            let (kind, text) = match line.as_bytes().first() {
                Some(b'+') => (LineKind::Added, &line[1..]),
                Some(b'-') => (LineKind::Removed, &line[1..]),
                Some(b' ') => (LineKind::Context, &line[1..]),
                // Some tools strip the space of an empty context line.
                None => (LineKind::Context, ""),
                _ => return Err(PatchError::BadHeader(line.chars().take(80).collect())),
            };
            let (o, n) = match kind {
                LineKind::Context => {
                    old_left = old_left.saturating_sub(1);
                    new_left = new_left.saturating_sub(1);
                    old_no += 1;
                    new_no += 1;
                    (Some(old_no - 1), Some(new_no - 1))
                }
                LineKind::Removed => {
                    old_left = old_left.saturating_sub(1);
                    old_no += 1;
                    (Some(old_no - 1), None)
                }
                LineKind::Added => {
                    new_left = new_left.saturating_sub(1);
                    new_no += 1;
                    (None, Some(new_no - 1))
                }
            };
            hunk.lines.push(PatchLine {
                kind,
                text: text.to_string(),
                no_newline: false,
                old_no: o,
                new_no: n,
            });
        }
        if hunks.is_empty() {
            return Err(PatchError::Empty);
        }
        Ok(Self { header, hunks })
    }

    fn header_has(&self, prefix: &str) -> bool {
        self.header.iter().any(|h| h.starts_with(prefix))
    }

    /// The patch for one whole hunk, valid in either direction.
    pub fn hunk_patch(&self, ix: usize) -> Option<String> {
        let h = self.hunks.get(ix)?;
        let mut out = self.header_text();
        render_hunk(&mut out, h.old_start, h.new_start, &h.section, &h.lines);
        Some(out)
    }

    /// A patch holding only the selected change lines, for applying in `dir`. Refused when it
    /// would be empty or could not apply cleanly (see [`PatchError`]).
    pub fn select(
        &self,
        selected: &[(usize, usize)],
        dir: Direction,
    ) -> Result<String, PatchError> {
        let is_selected = |h: usize, l: usize| selected.contains(&(h, l));
        let mut any = false;
        let mut partial = false;
        for (hi, h) in self.hunks.iter().enumerate() {
            let mut hunk_partial = false;
            for (li, l) in h.lines.iter().enumerate() {
                if !l.is_change() {
                    continue;
                }
                if is_selected(hi, li) {
                    any = true;
                } else {
                    partial = true;
                    hunk_partial = true;
                }
            }
            // Splitting a change next to a missing final newline cannot be expressed safely.
            let touched = h
                .lines
                .iter()
                .enumerate()
                .any(|(li, l)| l.is_change() && is_selected(hi, li));
            if touched && hunk_partial && h.lines.iter().any(|l| l.no_newline) {
                return Err(PatchError::WholeOnly);
            }
        }
        if !any {
            return Err(PatchError::NothingSelected);
        }
        // Part of a file creation cannot be undone, nor part of a deletion done.
        if partial
            && ((dir == Direction::Reverse && self.header_has("new file mode"))
                || (dir == Direction::Forward && self.header_has("deleted file mode")))
        {
            return Err(PatchError::WholeOnly);
        }
        let mut out = self.header_text();
        // How far the side being built has moved from the side being applied to.
        let mut delta: isize = 0;
        for (hi, h) in self.hunks.iter().enumerate() {
            let mut lines = Vec::new();
            for (li, l) in h.lines.iter().enumerate() {
                let keep = !l.is_change() || is_selected(hi, li);
                let as_context = PatchLine {
                    kind: LineKind::Context,
                    ..l.clone()
                };
                match (l.kind, keep, dir) {
                    (_, true, _) => lines.push(l.clone()),
                    (LineKind::Removed, false, Direction::Forward)
                    | (LineKind::Added, false, Direction::Reverse) => lines.push(as_context),
                    _ => {} // Dropped.
                }
            }
            if !lines.iter().any(PatchLine::is_change) {
                continue;
            }
            let old_count = lines.iter().filter(|l| l.kind != LineKind::Added).count();
            let new_count = lines.iter().filter(|l| l.kind != LineKind::Removed).count();
            let grow = new_count as isize - old_count as isize;
            let (old_start, new_start) = match dir {
                Direction::Forward => {
                    (h.old_start, shift(h.old_start, old_count, new_count, delta))
                }
                Direction::Reverse => (
                    shift(h.new_start, new_count, old_count, -delta),
                    h.new_start,
                ),
            };
            render_hunk(&mut out, old_start, new_start, &h.section, &lines);
            delta += grow;
        }
        Ok(out)
    }

    /// The changed lines numbered `from..=to` in the file: an addition by its new number, a
    /// removal by its old one (N2c, the command line's `--lines`). Patch order.
    pub fn changes_numbered(&self, from: usize, to: usize) -> Vec<(usize, usize)> {
        let within = |n: Option<usize>| n.is_some_and(|n| n >= from && n <= to);
        let mut out = Vec::new();
        for (hi, h) in self.hunks.iter().enumerate() {
            for (li, l) in h.lines.iter().enumerate() {
                let hit = match l.kind {
                    LineKind::Added => within(l.new_no),
                    LineKind::Removed => within(l.old_no),
                    LineKind::Context => false,
                };
                if hit {
                    out.push((hi, li));
                }
            }
        }
        out
    }

    fn header_text(&self) -> String {
        let mut out = String::new();
        for h in &self.header {
            out.push_str(h);
            out.push('\n');
        }
        out
    }
}

/// The start line of the side being built, from the start of the side applied to. A side with no
/// lines names the line before the change, so moving between empty and non-empty shifts by one.
fn shift(start: usize, from_count: usize, to_count: usize, delta: isize) -> usize {
    let base = match (from_count, to_count) {
        (0, n) if n > 0 => start as isize + 1,
        (n, 0) if n > 0 => start as isize - 1,
        _ => start as isize,
    };
    (base + delta).max(0) as usize
}

fn render_hunk(
    out: &mut String,
    old_start: usize,
    new_start: usize,
    section: &str,
    lines: &[PatchLine],
) {
    let old_count = lines.iter().filter(|l| l.kind != LineKind::Added).count();
    let new_count = lines.iter().filter(|l| l.kind != LineKind::Removed).count();
    let _ = writeln!(
        out,
        "@@ -{} +{} @@{section}",
        range(old_start, old_count),
        range(new_start, new_count)
    );
    for l in lines {
        out.push(match l.kind {
            LineKind::Context => ' ',
            LineKind::Added => '+',
            LineKind::Removed => '-',
        });
        out.push_str(&l.text);
        out.push('\n');
        if l.no_newline {
            out.push_str("\\ No newline at end of file\n");
        }
    }
}

fn range(start: usize, count: usize) -> String {
    if count == 1 {
        start.to_string()
    } else {
        format!("{start},{count}")
    }
}

/// Reads `@@ -a[,b] +c[,d] @@ section`.
fn parse_hunk_header(line: &str) -> Result<Hunk, PatchError> {
    let bad = || PatchError::BadHeader(line.chars().take(80).collect());
    let rest = line.strip_prefix("@@ -").ok_or_else(bad)?;
    let (ranges, section) = rest.split_once(" @@").ok_or_else(bad)?;
    let (old, new) = ranges.split_once(" +").ok_or_else(bad)?;
    let nums = |r: &str| -> Option<(usize, usize)> {
        match r.split_once(',') {
            Some((s, c)) => Some((s.parse().ok()?, c.parse().ok()?)),
            None => Some((r.parse().ok()?, 1)),
        }
    };
    let (old_start, old_count) = nums(old).ok_or_else(bad)?;
    let (new_start, new_count) = nums(new).ok_or_else(bad)?;
    Ok(Hunk {
        old_start,
        old_count,
        new_start,
        new_count,
        section: section.to_string(),
        lines: Vec::new(),
    })
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_change_of_line_endings_only_is_named() {
        let patch = |body: &str| {
            FilePatch::parse(&format!(
                "diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1,2 +1,2 @@\n{body}"
            ))
            .unwrap()
        };
        let lf = patch("-one\r\n-two\r\n+one\n+two\n");
        assert_eq!(lf.only_line_endings(), Some(LineEndings::ToLf));
        let crlf = patch("-one\n-two\n+one\r\n+two\r\n");
        assert_eq!(crlf.only_line_endings(), Some(LineEndings::ToCrlf));
        let mixed = patch("-one\r\n-two\n+one\n+two\r\n");
        assert_eq!(mixed.only_line_endings(), Some(LineEndings::Mixed));
        // A real edit anywhere is a real change.
        let edit = patch("-one\r\n-two\r\n+one\n+TWO\n");
        assert_eq!(edit.only_line_endings(), None);
        let added = patch(" one\n+two\n");
        assert_eq!(added.only_line_endings(), None);
    }

    use super::*;

    const TWO_HUNKS: &str = "diff --git a/f.txt b/f.txt
index 1111111..2222222 100644
--- a/f.txt
+++ b/f.txt
@@ -1,4 +1,4 @@ fn top
 a
-b
+B
 c
 d
@@ -8,3 +8,4 @@
 h
 i
+j2
 j
";

    #[test]
    fn parses_hunks_and_numbers_lines() {
        let p = FilePatch::parse(TWO_HUNKS).unwrap();
        assert_eq!(p.header.len(), 4);
        assert_eq!(p.hunks.len(), 2);
        assert_eq!(p.hunks[0].section, " fn top");
        let b = &p.hunks[0].lines[1];
        assert_eq!(
            (b.kind, b.old_no, b.new_no),
            (LineKind::Removed, Some(2), None)
        );
        let j2 = &p.hunks[1].lines[2];
        assert_eq!((j2.kind, j2.new_no), (LineKind::Added, Some(10)));
    }

    #[test]
    fn changes_are_found_by_their_line_numbers() {
        let p = FilePatch::parse(TWO_HUNKS).unwrap();
        // Line 2: the removal (old 2) and the addition (new 2).
        assert_eq!(p.changes_numbered(2, 2), vec![(0, 1), (0, 2)]);
        assert_eq!(p.changes_numbered(10, 10), vec![(1, 2)]);
        assert!(p.changes_numbered(5, 7).is_empty());
        assert_eq!(p.changes_numbered(1, 100).len(), 3);
    }

    #[test]
    fn a_hunk_patch_is_the_header_and_that_hunk() {
        let p = FilePatch::parse(TWO_HUNKS).unwrap();
        let h = p.hunk_patch(1).unwrap();
        assert!(h.starts_with("diff --git a/f.txt b/f.txt\n"));
        assert!(h.contains("@@ -8,3 +8,4 @@\n h\n i\n+j2\n j\n"), "{h}");
        assert!(!h.contains("-b"));
        assert_eq!(p.hunk_patch(2), None);
    }

    #[test]
    fn forward_selection_keeps_unselected_removals_as_context() {
        let p = FilePatch::parse(TWO_HUNKS).unwrap();
        // Only the removal of `b`: the addition of `B` is dropped.
        let out = p.select(&[(0, 1)], Direction::Forward).unwrap();
        assert!(
            out.contains("@@ -1,4 +1,3 @@ fn top\n a\n-b\n c\n d\n"),
            "{out}"
        );
        assert!(!out.contains("j2"), "untouched hunks are left out");
        // Only the addition: `b` stays as context; the second hunk moves by nothing.
        let out = p.select(&[(0, 2), (1, 2)], Direction::Forward).unwrap();
        assert!(
            out.contains("@@ -1,4 +1,5 @@ fn top\n a\n b\n+B\n c\n d\n"),
            "{out}"
        );
        assert!(
            out.contains("@@ -8,3 +9,4 @@\n"),
            "new start shifts by the first hunk: {out}"
        );
    }

    #[test]
    fn reverse_selection_keeps_unselected_additions_as_context() {
        let p = FilePatch::parse(TWO_HUNKS).unwrap();
        let out = p.select(&[(0, 1)], Direction::Reverse).unwrap();
        assert!(
            out.contains("@@ -1,5 +1,4 @@ fn top\n a\n-b\n B\n c\n d\n"),
            "{out}"
        );
    }

    #[test]
    fn refuses_empty_and_unsafe_selections() {
        let p = FilePatch::parse(TWO_HUNKS).unwrap();
        assert_eq!(
            p.select(&[(0, 0)], Direction::Forward),
            Err(PatchError::NothingSelected)
        );
        let created = "diff --git a/n b/n\nnew file mode 100644\n--- /dev/null\n+++ b/n\n@@ -0,0 +1,2 @@\n+x\n+y\n";
        let p = FilePatch::parse(created).unwrap();
        let fwd = p.select(&[(0, 1)], Direction::Forward).unwrap();
        assert!(
            fwd.contains("@@ -0,0 +1 @@\n+y\n"),
            "part of a new file can be staged: {fwd}"
        );
        assert_eq!(
            p.select(&[(0, 1)], Direction::Reverse),
            Err(PatchError::WholeOnly)
        );
        let eof = "diff --git a/e b/e\n--- a/e\n+++ b/e\n@@ -1,2 +1,2 @@\n a\n-b\n\\ No newline at end of file\n+c\n\\ No newline at end of file\n";
        let p = FilePatch::parse(eof).unwrap();
        assert!(p.hunks[0].lines[1].no_newline);
        assert_eq!(
            p.select(&[(0, 1)], Direction::Forward),
            Err(PatchError::WholeOnly)
        );
        let whole = p.select(&[(0, 1), (0, 2)], Direction::Forward).unwrap();
        assert!(
            whole.ends_with("-b\n\\ No newline at end of file\n+c\n\\ No newline at end of file\n")
        );
        assert_eq!(FilePatch::parse(""), Err(PatchError::Empty));
        assert_eq!(
            FilePatch::parse("diff --git a/x b/x\nBinary files a/x and b/x differ\n"),
            Err(PatchError::Binary)
        );
    }

    #[test]
    fn keeps_carriage_returns() {
        let crlf = "diff --git a/w b/w\n--- a/w\n+++ b/w\n@@ -1,2 +1,2 @@\n a\r\n-b\r\n+c\r\n";
        let p = FilePatch::parse(crlf).unwrap();
        assert_eq!(p.hunks[0].lines[1].text, "b\r");
        let out = p.select(&[(0, 2)], Direction::Forward).unwrap();
        assert!(out.contains(" a\r\n b\r\n+c\r\n"), "{out:?}");
    }
}
