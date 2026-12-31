//! UI tests of what follows a merge and comes before a commit.

use std::path::{Path, PathBuf};

use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt;

use super::ui_tests::{dialog_open, open_repo, small_repo};
use crate::app::settings::ThemeChoice;
use crate::git::repo::testutil::git;
use crate::git::tidy::Merged;
use crate::git::worktree::same_path;
use crate::ui::strings as s;
use crate::ui::test_harness::{self, Harness};

/// A repository and a worktree of it whose branch `fix` is merged into `main` on the server.
fn merged_worktree(tmp: &Path) -> (PathBuf, PathBuf, Merged) {
    let dir = with_server(tmp);
    git(&dir, &["worktree", "add", "-q", "-b", "fix", "../fix"]);
    let side = tmp.join("fix");
    git(&side, &["commit", "-q", "--allow-empty", "-m", "fix it"]);
    git(&side, &["push", "-q", "-u", "origin", "fix"]);
    git(&side, &["push", "-q", "origin", "fix:main"]);
    let merged = Merged {
        number: 7,
        branch: "fix".into(),
        base: "main".into(),
        head: git(&side, &["rev-parse", "HEAD"]).trim().into(),
    };
    (dir, side, merged)
}

/// Tells the tab at `ix` of the merge, as a read of the provider would.
fn tell(h: &Harness, cx: &mut TestAppContext, ix: usize, merged: Merged) {
    h.tab(cx, ix).update(cx, |t, cx| {
        t.repo.as_mut().unwrap().github.merged.push(merged);
        cx.notify();
    });
    h.settle(cx);
}

/// A worktree whose branch was merged: the line above the graph asks, and that same tab ends in
/// the main folder with the branch and the worktree gone.
#[gpui_kit::test]
fn a_merged_worktree_is_tidied_from_its_own_tab(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, side, merged) = merged_worktree(tmp.path());
    let h = open_repo(cx, &side, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    tell(&h, cx, 0, merged);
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
    assert_eq!(h.tab(cx, 0), tab, "moved, not closed and replaced");
    h.with(cx, |w, _| assert!(w.try_find("tidy-up").is_none()));
}

/// Edits not saved in a tab on the worktree stop it, wherever it is asked from: git cannot see
/// them. Saved or closed, it goes, and that tab with it.
#[gpui_kit::test]
fn unsaved_edits_in_the_worktree_stop_the_tidying(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, side, merged) = merged_worktree(tmp.path());
    let h = test_harness::open(cx, vec![side.clone(), dir.clone()], ThemeChoice::Dark);
    let editing = h.tab(cx, 0);
    h.with(cx, |w, cx| {
        editing.update(cx, |t, cx| t.edit_file("a.txt".into(), w, cx))
    });
    h.settle(cx);
    h.with(cx, |w, cx| w.input("typed", cx));
    h.settle(cx);
    assert!(editing.read_with(cx, |t, _| t.editor_dirty()));
    let main = h.tab(cx, 1);
    let ask = |cx: &mut TestAppContext| {
        h.with(cx, |w, cx| {
            main.update(cx, |t, cx| t.ask_tidy(merged.clone(), w, cx))
        });
        h.settle(cx);
    };
    ask(cx);
    assert!(!dialog_open(&h, cx));
    main.read_with(cx, |t, _| {
        assert_eq!(t.op_notice.as_deref(), Some(s::TIDY_UNSAVED.get()))
    });
    assert!(side.exists());

    editing.update(cx, |t, cx| t.reload_editor(true, cx));
    h.settle(cx);
    assert!(!editing.read_with(cx, |t, _| t.editor_dirty()));
    ask(cx);
    press(&h, cx, "ask-ok");
    h.settle(cx);
    assert!(!side.exists());
    assert_eq!(h.tab_count(cx), 1);
    assert_eq!(h.tab(cx, 0), main);
}

/// Types `summary` and commits what is staged, or everything.
fn commit(h: &Harness, cx: &mut TestAppContext, summary: &'static str, all: bool) {
    let tab = h.tab(cx, 0);
    h.with(cx, |w, cx| {
        tab.update(cx, |t, cx| {
            let field = t.commit_box.summary.clone();
            field.update(cx, |i, cx| i.set_value(summary, w, cx));
            t.commit(all, false, w, cx);
        })
    });
    h.settle(cx);
}

fn press(h: &Harness, cx: &mut TestAppContext, id: &'static str) {
    h.with(cx, |w, cx| w.click(id, cx));
    h.settle(cx);
}

fn with_server(tmp: &Path) -> PathBuf {
    let dir = small_repo(tmp, "repo");
    git(&dir, &["clone", "-q", "--bare", ".", "../server.git"]);
    git(&dir, &["remote", "add", "origin", "../server.git"]);
    git(&dir, &["push", "-q", "-u", "origin", "main"]);
    dir
}

/// A commit to `main` asks first: it can go on a new branch with the changes, or there after all,
/// and the question can be turned off for the repository.
#[gpui_kit::test]
fn a_commit_to_the_main_branch_asks_first(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = with_server(tmp.path());
    std::fs::write(dir.join("a.txt"), "changed\n").unwrap();
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let last = || git(&dir, &["log", "-1", "--format=%s"]);
    commit(&h, cx, "on a branch", true);
    assert!(dialog_open(&h, cx));
    assert_eq!(last(), "first\n");
    press(&h, cx, "main-new-branch");
    assert!(dialog_open(&h, cx), "its name");
    h.with(cx, |w, cx| {
        w.input("change", cx);
        w.press("enter", cx);
    });
    h.settle(cx);
    h.settle(cx);
    assert_eq!(git(&dir, &["branch", "--show-current"]), "change\n");
    assert_eq!(last(), "on a branch\n");

    // Not asked on another branch.
    std::fs::write(dir.join("a.txt"), "again\n").unwrap();
    let tab = h.tab(cx, 0);
    let read = |cx: &mut TestAppContext| {
        tab.update(cx, |t, cx| t.refresh_soon(cx));
        h.settle(cx);
    };
    read(cx);
    commit(&h, cx, "two", true);
    assert_eq!(last(), "two\n");

    git(&dir, &["switch", "-q", "main"]);
    std::fs::write(dir.join("a.txt"), "on main\n").unwrap();
    read(cx);
    commit(&h, cx, "three", true);
    press(&h, cx, "main-dont-ask");
    press(&h, cx, "main-here");
    assert_eq!(last(), "three\n");
    std::fs::write(dir.join("a.txt"), "on main again\n").unwrap();
    read(cx);
    commit(&h, cx, "four", true);
    assert!(!dialog_open(&h, cx), "told not to ask");
    assert_eq!(last(), "four\n");
}

/// A file with passwords is asked about: ignored, it stays out and the rest is committed.
#[gpui_kit::test]
fn a_risky_file_can_be_ignored_or_committed_anyway(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    std::fs::write(dir.join(".env"), "PASSWORD=1\n").unwrap();
    std::fs::write(dir.join("a.txt"), "changed\n").unwrap();
    git(&dir, &["add", "."]);
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let files = || git(&dir, &["ls-files"]);
    commit(&h, cx, "two", false);
    assert!(dialog_open(&h, cx));
    press(&h, cx, "pre-cancel");
    assert_eq!(git(&dir, &["log", "-1", "--format=%s"]), "first\n");
    commit(&h, cx, "two", false);
    press(&h, cx, "risky-ignore");
    h.settle(cx);
    assert_eq!(git(&dir, &["log", "-1", "--format=%s"]), "two\n");
    assert_eq!(files(), "a.txt\n");
    assert!(dir.join(".env").exists(), "the file itself is kept");
    let ignored = std::fs::read_to_string(dir.join(".gitignore")).unwrap();
    assert_eq!(ignored, "/.env\n");

    std::fs::write(dir.join("dump.bak"), "x").unwrap();
    let tab = h.tab(cx, 0);
    tab.update(cx, |t, cx| t.refresh_soon(cx));
    h.settle(cx);
    commit(&h, cx, "three", true);
    press(&h, cx, "risky-anyway");
    assert!(files().contains("dump.bak"));
}

/// The worktree open in two tabs (a session can hold that): the one asked moves to the main
/// folder, the other closes rather than staying on a folder that is gone.
#[gpui_kit::test]
fn a_second_tab_on_the_removed_worktree_closes(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, side, merged) = merged_worktree(tmp.path());
    let h = test_harness::open(cx, vec![side.clone(), side.clone()], ThemeChoice::Dark);
    assert_eq!(h.tab_count(cx), 2);
    let tab = h.tab(cx, 0);
    h.with(cx, |w, cx| {
        tab.update(cx, |t, cx| t.ask_tidy(merged, w, cx))
    });
    h.settle(cx);
    press(&h, cx, "ask-ok");
    h.settle(cx);
    assert!(!side.exists());
    assert_eq!(h.tab_count(cx), 1);
    assert_eq!(h.tab(cx, 0), tab);
    let root = tab.read_with(cx, |t, _| t.root().unwrap());
    assert!(same_path(&root, &dir), "{root:?}");
}
