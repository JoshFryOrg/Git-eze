//! UI tests of what follows a merge and comes before a commit.

use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt;

use super::ui_tests::{dialog_open, open_repo, small_repo};
use crate::app::settings::ThemeChoice;
use crate::git::repo::testutil::git;
use crate::git::tidy::Merged;
use crate::git::worktree::same_path;

/// A worktree whose branch was merged: the line above the graph asks, and the tab ends in the
/// main folder with the branch and the folder gone. "Not now" is remembered.
#[gpui_kit::test]
fn a_merged_worktree_is_tidied_from_its_own_tab(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    git(&dir, &["clone", "-q", "--bare", ".", "../server.git"]);
    git(&dir, &["remote", "add", "origin", "../server.git"]);
    git(&dir, &["push", "-q", "-u", "origin", "main"]);
    git(&dir, &["worktree", "add", "-q", "-b", "fix", "../fix"]);
    let side = tmp.path().join("fix");
    git(&side, &["commit", "-q", "--allow-empty", "-m", "fix it"]);
    git(&side, &["push", "-q", "-u", "origin", "fix"]);
    git(&side, &["push", "-q", "origin", "fix:main"]);
    let h = open_repo(cx, &side, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    let merged = Merged {
        number: 7,
        branch: "fix".into(),
        base: "main".into(),
        head: git(&side, &["rev-parse", "HEAD"]).trim().into(),
    };
    tab.update(cx, |t, cx| {
        t.repo.as_mut().unwrap().github.merged.push(merged);
        cx.notify();
    });
    h.settle(cx);
    h.with(cx, |w, cx| w.click("tidy-up", cx));
    h.settle(cx);
    assert!(dialog_open(&h, cx), "it asks first");
    assert!(side.exists());
    h.with(cx, |w, cx| w.click("ask-ok", cx));
    h.settle(cx);
    h.settle(cx);
    assert!(!side.exists());
    assert_eq!(git(&dir, &["branch"]).trim(), "* main");
    tab.read_with(cx, |t, _| {
        assert_eq!(t.op_error, None);
        assert!(same_path(&t.root().unwrap(), &dir), "{:?}", t.root());
    });
    assert_eq!(h.tab_count(cx), 1);
    h.with(cx, |w, _| assert!(w.try_find("tidy-up").is_none()));
}
