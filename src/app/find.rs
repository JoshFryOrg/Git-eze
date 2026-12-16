//! Finding text in lines (the diff's Find bar), as byte ranges the diff view highlights.

use std::ops::Range;

/// Every non-overlapping match of `query` in `line`, as byte ranges of `line`. Case is ignored
/// unless `match_case`; an empty query matches nothing.
pub fn find_all(line: &str, query: &str, match_case: bool) -> Vec<Range<usize>> {
    if query.is_empty() {
        return Vec::new();
    }
    if match_case {
        return line
            .match_indices(query)
            .map(|(i, m)| i..i + m.len())
            .collect();
    }
    // Compare char by char with simple case folding, keeping byte offsets of the original.
    let q: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
    let chars: Vec<(usize, char)> = line.char_indices().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let mut qi = 0;
        let mut j = i;
        while j < chars.len() && qi < q.len() {
            let folded: Vec<char> = chars[j].1.to_lowercase().collect();
            if q[qi..].starts_with(&folded) {
                qi += folded.len();
                j += 1;
            } else {
                break;
            }
        }
        if qi == q.len() {
            let end = chars.get(j).map_or(line.len(), |c| c.0);
            out.push(chars[i].0..end);
            i = j.max(i + 1);
        } else {
            i += 1;
        }
    }
    out
}

/// True when `needle` appears in `hay` as a whole word: not preceded or followed by a letter,
/// digit or underscore.
pub fn contains_word(hay: &str, needle: &str, match_case: bool) -> bool {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    find_all(hay, needle, match_case).into_iter().any(|r| {
        let before = hay[..r.start].chars().next_back();
        let after = hay[r.end..].chars().next();
        !before.is_some_and(word) && !after.is_some_and(word)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_every_match_with_and_without_case() {
        assert_eq!(
            find_all("Foo foo FOO", "foo", false),
            vec![0..3, 4..7, 8..11]
        );
        assert_eq!(find_all("Foo foo FOO", "foo", true), vec![4..7]);
        assert_eq!(find_all("aaaa", "aa", false), vec![0..2, 2..4]);
        assert!(find_all("x", "", false).is_empty());
        // Byte offsets survive multi-byte text.
        assert_eq!(find_all("é Été", "été", false), vec![3..8]);
    }

    #[test]
    fn whole_words_only() {
        assert!(contains_word("fix the parser", "parser", false));
        assert!(contains_word("Parser: fix", "parser", false));
        assert!(!contains_word("fix the parsers", "parser", false));
        assert!(!contains_word("my_parser", "parser", false));
        assert!(contains_word("a parsers parser", "parser", false));
        assert!(!contains_word("Parser", "parser", true));
    }
}
