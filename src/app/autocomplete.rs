//! The editor's word completion (N2l): words already in the open file and in other open
//! editors, offered once two word characters are typed. No language server: a pure function
//! over the texts, ranked by how the word starts and then by how often it appears.

use std::collections::HashMap;

/// Word characters typed before anything is offered.
pub const MIN_PREFIX: usize = 2;
/// The most words offered at once.
pub const LIMIT: usize = 8;
/// Words longer than this are not offered (a minified line or a hash is not a word to type).
const MAX_WORD: usize = 64;

/// A character that can be part of a word: letters, digits and `_`, in any script.
pub fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The word being typed: where it starts (a byte offset) and its text up to `offset`. `offset`
/// is clamped to the text and moved back to a character boundary.
pub fn prefix_at(text: &str, offset: usize) -> (usize, &str) {
    let mut end = offset.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let start = text[..end]
        .char_indices()
        .rev()
        .take_while(|(_, c)| is_word(*c))
        .last()
        .map_or(end, |(i, _)| i);
    (start, &text[start..end])
}

/// Up to `limit` words from `sources` that complete `prefix`. Words that start with the prefix
/// exactly come first, then those that match it ignoring case; within each, the most frequent
/// first, then in alphabetical order. The prefix itself is not offered, and nothing is offered
/// for a prefix under [`MIN_PREFIX`] characters.
pub fn suggest(prefix: &str, sources: &[&str], limit: usize) -> Vec<String> {
    if prefix.chars().count() < MIN_PREFIX || !prefix.chars().all(is_word) {
        return Vec::new();
    }
    let lower = prefix.to_lowercase();
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for text in sources {
        for word in words(text) {
            if word.len() > prefix.len()
                && word.len() <= MAX_WORD
                && word.to_lowercase().starts_with(&lower)
            {
                *counts.entry(word).or_default() += 1;
            }
        }
    }
    let mut found: Vec<(&str, usize)> = counts.into_iter().collect();
    found.sort_by(|(a, ca), (b, cb)| {
        let exact = |w: &str| !w.starts_with(prefix);
        exact(a).cmp(&exact(b)).then(cb.cmp(ca)).then(a.cmp(b))
    });
    found
        .into_iter()
        .take(limit)
        .map(|(w, _)| w.to_string())
        .collect()
}

/// Every word in `text`, in order.
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !is_word(c)).filter(|w| !w.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_under_two_characters() {
        assert!(suggest("", &["apple apricot"], LIMIT).is_empty());
        assert!(suggest("a", &["apple apricot"], LIMIT).is_empty());
        assert_eq!(suggest("ap", &["apple apricot"], LIMIT).len(), 2);
    }

    #[test]
    fn frequent_words_first_then_alphabetical() {
        let text = "render renderer render_row render render_row render";
        assert_eq!(
            suggest("re", &[text], LIMIT),
            ["render", "render_row", "renderer"]
        );
    }

    #[test]
    fn exact_case_before_other_case() {
        let text = "Value value Value VALUES valuable";
        // "Va" exactly: "Value" (twice); then the rest, most frequent first.
        assert_eq!(
            suggest("Va", &[text], LIMIT),
            ["Value", "VALUES", "valuable", "value"]
        );
    }

    #[test]
    fn the_prefix_itself_is_not_offered() {
        assert_eq!(suggest("foo", &["foo foo foobar"], LIMIT), ["foobar"]);
    }

    #[test]
    fn words_come_from_every_source() {
        assert_eq!(
            suggest("wid", &["let width = 1;", "fn widget() {}"], LIMIT),
            ["widget", "width"]
        );
    }

    #[test]
    fn at_most_the_limit() {
        let text: String = (0..20).map(|i| format!("item{i} ")).collect();
        assert_eq!(suggest("it", &[&text], LIMIT).len(), LIMIT);
        assert_eq!(suggest("it", &[&text], 3).len(), 3);
    }

    #[test]
    fn words_in_other_scripts_and_long_tokens() {
        assert_eq!(suggest("gr", &["grüße grün"], LIMIT), ["grün", "grüße"]);
        let long = format!("ab{}", "c".repeat(80));
        assert!(suggest("ab", &[&long], LIMIT).is_empty());
    }

    #[test]
    fn a_prefix_with_punctuation_offers_nothing() {
        assert!(suggest("a.", &["a.b a.c"], LIMIT).is_empty());
    }

    #[test]
    fn the_word_before_the_caret() {
        assert_eq!(prefix_at("let wid", 7), (4, "wid"));
        assert_eq!(prefix_at("let wid = 1", 7), (4, "wid"));
        assert_eq!(prefix_at("let ", 4), (4, ""));
        assert_eq!(prefix_at("grü", 4), (0, "grü"));
        // Inside a multi-byte character: back to its start.
        assert_eq!(prefix_at("grü", 3), (0, "gr"));
        assert_eq!(prefix_at("ab", 99), (0, "ab"));
    }
}
