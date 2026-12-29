//! UI tests of stopping for a conflict, and what the person is told.

use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;

use super::ui_tests::{label, open_repo, small_repo};
use crate::app::settings::ThemeChoice;
use crate::git::repo::testutil::git;
use crate::ui::strings as s;

/// A pull that stops on a conflict shows no red error, only the bar with Resolve, and names the
/// other side by its branch: a pull's markers hold just the commit's id.
#[gpui_kit::test]
fn a_pull_stopping_on_a_conflict_is_no_error_and_names_the_branch(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    let server = tmp.path().join("server.git");
    let server = server.to_string_lossy().to_string();
    let commit = |text: &str| {
        std::fs::write(dir.join("a.txt"), text).unwrap();
        git(&dir, &["commit", "-q", "-am", "edit"]);
    };
    git(&dir, &["config", "user.name", "T"]);
    git(&dir, &["config", "user.email", "t@e"]);
    git(&dir, &["init", "-q", "--bare", &server]);
    git(&dir, &["remote", "add", "origin", &server]);
    commit("theirs\n");
    git(&dir, &["push", "-q", "-u", "origin", "main"]);
    git(&dir, &["reset", "-q", "--hard", "HEAD~1"]);
    commit("ours\n");
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    h.settle(cx);
    let pull = |cx: &mut TestAppContext| {
        h.with(cx, |w, cx| {
            tab.update(cx, |t, cx| {
                t.pull(crate::git::branch_ops::PullMode::FfIfPossible, w, cx)
            })
        });
        h.settle(cx);
        tab.read_with(cx, |t, _| t.op_error.clone())
    };
    assert_eq!(pull(cx), None, "the stop is not an error");
    assert_eq!(label(&h, cx, "op-continue"), s::CONTINUE);
    h.with(cx, |w, cx| {
        tab.update(cx, |t, cx| t.open_conflict("a.txt".into(), w, cx))
    });
    h.settle(cx);
    let theirs = h.with(cx, |w, _| {
        w.find(("card-take", 0usize)).label().map(|l| l.to_string())
    });
    assert_eq!(theirs.as_deref(), Some("Take incoming (origin/main)"));
    assert!(pull(cx).is_some(), "a pull refused by the paused merge is");
}
