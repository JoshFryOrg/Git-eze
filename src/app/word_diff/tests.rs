use super::*;

fn texts<'a>(s: &'a str, rs: &[Range<usize>]) -> Vec<&'a str> {
    rs.iter().map(|r| &s[r.clone()]).collect()
}

#[test]
fn tokens_are_words_spaces_and_single_marks() {
    let s = "let x_1 = foo(a, b);";
    assert_eq!(
        texts(s, &tokens(s, Unit::Words)),
        [
            "let", " ", "x_1", " ", "=", " ", "foo", "(", "a", ",", " ", "b", ")", ";"
        ]
    );
    assert_eq!(
        texts("ab c", &tokens("ab c", Unit::Letters)),
        ["a", "b", " ", "c"]
    );
    assert!(tokens("", Unit::Words).is_empty());
}

#[test]
fn tokens_keep_multibyte_characters_whole() {
    let s = "caf\u{e9} \u{2013}x";
    assert_eq!(
        texts(s, &tokens(s, Unit::Words)),
        ["caf\u{e9}", " ", "\u{2013}", "x"]
    );
}

#[test]
fn one_changed_word_is_found_on_both_sides() {
    let (old, new) = ("let total = price * count;", "let total = cost * count;");
    let (a, b) = changed(old, new, Unit::Words).unwrap();
    assert_eq!(texts(old, &a), ["price"]);
    assert_eq!(texts(new, &b), ["cost"]);
}

#[test]
fn an_added_argument_shows_only_on_the_new_side() {
    let (old, new) = ("call(a, b)", "call(a, b, c)");
    let (a, b) = changed(old, new, Unit::Words).unwrap();
    assert!(a.is_empty());
    assert_eq!(texts(new, &b), [", c"]);
}

#[test]
fn neighbouring_changes_merge_across_a_space() {
    let (old, new) = ("a red big dog", "a blue small dog");
    let (a, b) = changed(old, new, Unit::Words).unwrap();
    assert_eq!(texts(old, &a), ["red big"]);
    assert_eq!(texts(new, &b), ["blue small"]);
}

#[test]
fn unrelated_lines_are_left_alone() {
    assert_eq!(
        changed("fn main() {", "    return value + 42;", Unit::Words),
        None
    );
}

#[test]
fn identical_lines_have_no_changes() {
    let (a, b) = changed("same", "same", Unit::Words).unwrap();
    assert!(a.is_empty() && b.is_empty());
}

#[test]
fn letters_find_a_typo() {
    let (old, new) = ("recieve", "receive");
    let (a, b) = changed(old, new, Unit::Letters).unwrap();
    assert!(!a.is_empty() && !b.is_empty());
    assert!(a.iter().all(|r| r.len() <= 2));
}

#[test]
fn very_long_lines_are_not_compared() {
    let old = "a ".repeat(MAX_TOKENS);
    let new = format!("{old}b");
    assert_eq!(changed(&old, &new, Unit::Words), None);
}

#[test]
fn whitespace_only_change_is_marked() {
    let (old, new) = ("if x  {", "if x {");
    let (a, b) = changed(old, new, Unit::Words).unwrap();
    assert_eq!(texts(old, &a), ["  "]);
    assert_eq!(texts(new, &b), [" "]);
}
