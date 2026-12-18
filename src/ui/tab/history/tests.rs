use super::{explain, rebase_where, shows_as_error};
use crate::git::Wait;
use crate::git::repo::testutil::{git, init, user_repo};

#[test]
fn the_banner_says_where_the_rebase_is() {
    let at = crate::git::history::RebaseProgress {
        step: 2,
        total: 3,
        branch: Some("topic".into()),
        subject: Some("Add line 3".into()),
    };
    assert_eq!(
        rebase_where(&at),
        format!(
            "{} topic: commit 2 of 3, 'Add line 3'.",
            crate::ui::strings::REBASING_BRANCH
        )
    );
    let bare = crate::git::history::RebaseProgress {
        branch: None,
        subject: None,
        ..at
    };
    assert_eq!(
        rebase_where(&bare),
        format!("{}: commit 2 of 3.", crate::ui::strings::REBASING_BRANCH)
    );
}

/// D3: a cherry-pick that stops for conflicts shows only the yellow bar; a plain failure
/// stays red.
#[test]
fn a_stop_for_conflicts_is_not_shown_as_a_red_error() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    init(dir);
    std::fs::write(dir.join("f"), "a\n").unwrap();
    git(dir, &["add", "f"]);
    git(dir, &["commit", "-q", "-m", "base"]);
    git(dir, &["checkout", "-q", "-b", "side"]);
    std::fs::write(dir.join("f"), "side\n").unwrap();
    git(dir, &["commit", "-q", "-am", "side"]);
    let side = git(dir, &["rev-parse", "HEAD"]).trim().to_string();
    git(dir, &["checkout", "-q", "-"]);
    std::fs::write(dir.join("f"), "main\n").unwrap();
    git(dir, &["commit", "-q", "-am", "main"]);
    let r = user_repo(dir);
    let e = r.cherry_pick(&[side], false).wait().unwrap_err();
    let text = explain(&r, e).wait();
    assert!(!shows_as_error(&text), "the in-progress bar says it");
    assert!(
        shows_as_error("fatal: not a commit"),
        "a real error stays red"
    );
}
