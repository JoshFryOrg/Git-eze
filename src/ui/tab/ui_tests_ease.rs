//! UI tests of the small things that save a step: a worktree switch that says so, words that
//! outlive their tab, a refused push with Pull beside it, a dropped folder.

use gpui_kit::test::TestWindowExt;
use gpui_kit::{Entity, TestAppContext};

use super::Tab;
use super::ui_tests::{label, open_repo, small_repo};
use crate::app::settings::ThemeChoice;
use crate::git::repo::testutil::git;
use crate::git::worktree::same_path;
use crate::ui::strings as s;

fn summary(cx: &mut TestAppContext, tab: &Entity<Tab>) -> String {
    tab.read_with(cx, |t, cx| {
        t.commit_box.summary.read(cx).value().to_string()
    })
}

/// A branch open in another worktree is shown by going there: said, spun and dimmed as a branch
/// switch is, until the new folder is on screen (maintainer, 2026-12-30: "there's no actual
/// animation"). A read of the old folder still running must not keep the new one from being read.
#[gpui_kit::test]
fn a_worktree_switch_says_so_until_it_is_on_screen(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    git(&dir, &["worktree", "add", "-q", "-b", "side", "../side"]);
    let side = tmp.path().join("side");
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    h.settle(cx);
    tab.update(cx, |t, cx| t.refresh(cx));
    h.with(cx, |window, cx| {
        tab.update(cx, |t, cx| t.checkout_local("side".into(), window, cx))
    });
    tab.read_with(cx, |t, _| {
        assert_eq!(t.switching_to().as_deref(), Some("side"), "from the start");
        assert!(!t.is_working(), "a blink shows nothing");
    });
    tab.update(cx, |t, _| t.activity_shown_now());
    assert!(tab.read_with(cx, |t, _| t.solidity(s::Dims::All)) < 1.);
    h.settle(cx);
    tab.read_with(cx, |t, _| {
        let st = t.repo.as_ref().unwrap();
        assert!(same_path(&st.repo.root, &side));
        assert!(!st.status_stale, "the new folder was read");
        let head = st.status.as_ref().unwrap().branch.head.as_deref();
        assert_eq!(head, Some("side"));
        assert_eq!(t.switching_to(), None);
        assert_eq!(t.solidity(s::Dims::All), 1.);
    });
}

/// A worktree already open in another tab comes to the front there: nothing is left running here.
#[gpui_kit::test]
fn a_worktree_open_in_another_tab_leaves_nothing_running(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    git(&dir, &["worktree", "add", "-q", "-b", "side", "../side"]);
    let side = tmp.path().join("side");
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    h.settle(cx);
    h.with(cx, |window, cx| {
        tab.update(cx, |t, cx| t.open_dropped(side, window, cx))
    });
    h.settle(cx);
    h.with(cx, |window, cx| {
        tab.update(cx, |t, cx| t.checkout_local("side".into(), window, cx))
    });
    h.settle(cx);
    tab.read_with(cx, |t, _| {
        assert_eq!(t.switching_to(), None);
        assert!(same_path(&t.root().unwrap(), &dir), "this tab stays");
    });
}

/// A worktree whose folder has gone cannot be opened: the switch ends, with the reason.
#[gpui_kit::test]
fn a_worktree_switch_that_fails_ends(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    git(&dir, &["worktree", "add", "-q", "-b", "side", "../side"]);
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    h.settle(cx);
    std::fs::remove_dir_all(tmp.path().join("side")).unwrap();
    h.with(cx, |window, cx| {
        tab.update(cx, |t, cx| t.checkout_local("side".into(), window, cx))
    });
    h.settle(cx);
    tab.read_with(cx, |t, _| {
        assert_eq!(t.switching_to(), None);
        assert!(t.open_error.is_some());
        assert!(same_path(&t.root().unwrap(), &dir), "still here");
    });
}

/// Words typed for one folder stay with it: gone from the box in another, back on return.
#[gpui_kit::test]
fn a_typed_message_stays_with_its_folder(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    git(&dir, &["worktree", "add", "-q", "-b", "side", "../side"]);
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    h.settle(cx);
    h.frame(cx);
    h.with(cx, |window, cx| {
        let input = tab.read(cx).commit_box.summary.clone();
        input.update(cx, |i, cx| i.set_value("half a thought", window, cx));
    });
    let go = |cx: &mut TestAppContext, to: &std::path::Path| {
        let to = to.to_path_buf();
        tab.update(cx, |t, cx| t.switch_to_worktree(to, cx));
        h.settle(cx);
        h.frame(cx);
        summary(cx, &tab)
    };
    assert_eq!(go(cx, &tmp.path().join("side")), "");
    assert_eq!(go(cx, &dir), "half a thought");
    // Committed or cleared, it does not come back.
    h.with(cx, |window, cx| {
        let input = tab.read(cx).commit_box.summary.clone();
        input.update(cx, |i, cx| i.set_value("", window, cx));
    });
    assert_eq!(go(cx, &tmp.path().join("side")), "");
    assert_eq!(go(cx, &dir), "");
}

/// A push the server refuses for being behind offers the Pull it asks for.
#[gpui_kit::test]
fn a_refused_push_offers_pull(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    git(&dir, &["clone", "-q", "--bare", ".", "../server.git"]);
    git(&dir, &["remote", "add", "origin", "../server.git"]);
    git(&dir, &["push", "-q", "-u", "origin", "main"]);
    git(&dir, &["clone", "-q", "../server.git", "../other"]);
    let other = tmp.path().join("other");
    git(&other, &["config", "user.name", "Bob Johnson"]);
    git(&other, &["config", "user.email", "bob@example.com"]);
    git(&other, &["commit", "-q", "--allow-empty", "-m", "theirs"]);
    git(&other, &["push", "-q", "origin", "main"]);
    git(&dir, &["commit", "-q", "--allow-empty", "-m", "ours"]);
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    h.settle(cx);
    h.with(cx, |window, cx| {
        tab.update(cx, |t, cx| t.push(false, window, cx))
    });
    h.settle(cx);
    tab.read_with(cx, |t, _| {
        assert_eq!(t.op_error.as_deref(), Some(s::ERR_BEHIND.get()))
    });
    h.frame(cx);
    assert_eq!(label(&h, cx, "error-pull"), s::PULL);
    h.with(cx, |window, cx| window.click("error-pull", cx));
    h.settle(cx);
    assert!(git(&dir, &["log", "--format=%s"]).contains("theirs"));
    tab.read_with(cx, |t, _| assert_eq!(t.op_error, None));
}

/// A folder dropped on a window with a repository open gets a tab of its own; dropped again, that
/// tab comes to the front.
#[gpui_kit::test]
fn a_dropped_folder_opens_once(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    let dropped = small_repo(tmp.path(), "dropped");
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    h.settle(cx);
    for _ in 0..2 {
        h.with(cx, |window, cx| {
            tab.update(cx, |t, cx| t.open_dropped(dropped.clone(), window, cx))
        });
        h.settle(cx);
    }
    let shown = h.tab(cx, 1).read_with(cx, |t, _| t.root()).unwrap();
    assert!(same_path(&shown, &dropped));
    h.with(cx, |_, cx| {
        assert_eq!(crate::ui::app_state::open_repos(cx).len(), 2);
    });
}
