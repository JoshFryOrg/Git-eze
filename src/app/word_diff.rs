//! Changed words inside a modified line: a removed line and the added line paired with it are cut
//! into tokens (words, runs of spaces, single punctuation marks, or single letters), the longest
//! common subsequence of tokens is found, and what is left on each side is the change. Pure: text
//! in, byte ranges out.
//!
//! Lines that share too little are left alone ([`MIN_SIMILARITY`]): a rewritten line sprinkled
//! with highlights on every other word is harder to read than a plain removed and added line.

use std::ops::Range;

/// How finely a changed line is compared.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Unit {
    /// Words and punctuation (the default).
    #[default]
    Words,
    /// Single letters.
    Letters,
}

/// The share of text (unchanged bytes on both sides over all bytes) below which two lines count
/// as unrelated and get no word highlights.
pub const MIN_SIMILARITY: f32 = 0.4;

/// The changed ranges in the old line and in the new one.
pub type Changes = (Vec<Range<usize>>, Vec<Range<usize>>);

/// Lines longer than this many tokens on either side are not compared (the table is n by m).
pub const MAX_TOKENS: usize = 400;

/// Cuts a line into tokens: runs of letters, digits and `_`, runs of whitespace, and every other
/// character on its own. With [`Unit::Letters`], every character is a token.
pub fn tokens(line: &str, unit: Unit) -> Vec<Range<usize>> {
    #[derive(PartialEq)]
    enum Class {
        Word,
        Space,
        Other,
    }
    let class = |c: char| {
        if c.is_alphanumeric() || c == '_' {
            Class::Word
        } else if c.is_whitespace() {
            Class::Space
        } else {
            Class::Other
        }
    };
    let mut out: Vec<Range<usize>> = Vec::new();
    let mut last: Option<Class> = None;
    for (i, c) in line.char_indices() {
        let k = class(c);
        let joins = unit == Unit::Words && k != Class::Other && last.as_ref() == Some(&k);
        match out.last_mut() {
            Some(r) if joins => r.end = i + c.len_utf8(),
            _ => out.push(i..i + c.len_utf8()),
        }
        last = Some(k);
    }
    out
}

/// The changed byte ranges in `old` and in `new`, or `None` when the two lines are too different
/// to compare usefully (or too long). Neighbouring changed tokens are merged into one range, and
/// so is a run of spaces between two changes.
pub fn changed(old: &str, new: &str, unit: Unit) -> Option<Changes> {
    let a = tokens(old, unit);
    let b = tokens(new, unit);
    if a.len() > MAX_TOKENS || b.len() > MAX_TOKENS {
        return None;
    }
    let (keep_a, keep_b) = lcs(&a, old, &b, new);
    let same: usize = a
        .iter()
        .zip(&keep_a)
        .filter(|(_, k)| **k)
        .map(|(r, _)| r.len())
        .sum::<usize>()
        * 2;
    let total = old.len() + new.len();
    if total == 0 || (same as f32) / (total as f32) < MIN_SIMILARITY {
        return None;
    }
    Some((merge(&a, &keep_a, old), merge(&b, &keep_b, new)))
}

/// Which tokens of each side are in the longest common subsequence.
fn lcs(a: &[Range<usize>], sa: &str, b: &[Range<usize>], sb: &str) -> (Vec<bool>, Vec<bool>) {
    let (n, m) = (a.len(), b.len());
    // table[i][j]: the LCS length of a[i..] and b[j..].
    let mut table = vec![0u16; (n + 1) * (m + 1)];
    let at = |i: usize, j: usize| i * (m + 1) + j;
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            table[at(i, j)] = if sa[a[i].clone()] == sb[b[j].clone()] {
                table[at(i + 1, j + 1)] + 1
            } else {
                table[at(i + 1, j)].max(table[at(i, j + 1)])
            };
        }
    }
    let (mut keep_a, mut keep_b) = (vec![false; n], vec![false; m]);
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if sa[a[i].clone()] == sb[b[j].clone()] {
            keep_a[i] = true;
            keep_b[j] = true;
            i += 1;
            j += 1;
        } else if table[at(i + 1, j)] >= table[at(i, j + 1)] {
            i += 1;
        } else {
            j += 1;
        }
    }
    (keep_a, keep_b)
}

/// The changed tokens as ranges, neighbours merged, a space run between two changes included.
fn merge(toks: &[Range<usize>], keep: &[bool], text: &str) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        if keep[i] {
            i += 1;
            continue;
        }
        let r = toks[i].clone();
        match out.last_mut() {
            Some(last) if last.end == r.start => last.end = r.end,
            Some(last)
                if i >= 2
                    && !keep[i - 2]
                    && text[toks[i - 1].clone()].trim().is_empty()
                    && last.end == toks[i - 1].start =>
            {
                last.end = r.end
            }
            _ => out.push(r),
        }
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests;
