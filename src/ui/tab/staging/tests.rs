use super::{hunk_label, split_message, staging_allowed};
use crate::git::diff::Whitespace;

#[test]
fn staging_by_hunk_is_off_while_any_whitespace_is_hidden() {
    assert!(staging_allowed(Whitespace::default()));
    for ws in [
        Whitespace {
            all: true,
            ..Default::default()
        },
        Whitespace {
            space_change: true,
            ..Default::default()
        },
        Whitespace {
            blank_lines: true,
            ..Default::default()
        },
        Whitespace {
            cr_at_eol: true,
            ..Default::default()
        },
    ] {
        assert!(!staging_allowed(ws), "{ws:?}");
    }
}

#[test]
fn hunk_rows_say_which_lines() {
    assert_eq!(hunk_label(10, 15, ""), "Lines 10\u{2013}24");
    assert_eq!(hunk_label(3, 1, " fn main()"), "Line 3 \u{b7} fn main()");
    assert_eq!(hunk_label(7, 0, ""), "Lines removed near line 7");
}

#[test]
fn splits_summary_and_body() {
    assert_eq!(split_message("one"), ("one".into(), String::new()));
    assert_eq!(
        split_message("sum\n\nbody line\n\nmore"),
        ("sum".into(), "body line\n\nmore".into())
    );
}
