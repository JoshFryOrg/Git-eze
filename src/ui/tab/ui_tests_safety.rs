//! UI tests of what keeps uncommitted work safe: a blocked switch, and Undo of a discard.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::test::TestWindowExt;
use gpui_kit::{TestAppContext, VisualTestContext};

use super::ui_tests::{dialog_open, label, open_repo, small_repo};
use crate::app::settings::ThemeChoice;
use crate::git::repo::testutil::git;
use crate::ui::strings as s;

/// A switch blocked by uncommitted changes is put back and asks about them; left in a stash,
/// they no longer block it.
#[gpui_kit::test]
fn a_blocked_branch_switch_asks_about_the_changes(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    git(&dir, &["checkout", "-q", "-b", "topic"]);
    std::fs::write(dir.join("a.txt"), "topic\n").unwrap();
    git(&dir, &["commit", "-q", "-am", "on topic"]);
    git(&dir, &["checkout", "-q", "main"]);
    // A change git refuses to carry over to topic.
    std::fs::write(dir.join("a.txt"), "mine\n").unwrap();
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    h.settle(cx);
    h.with(cx, |window, cx| {
        tab.update(cx, |t, cx| t.checkout_local("topic".into(), window, cx))
    });
    h.settle(cx);
    tab.read_with(cx, |t, _| {
        let st = t
            .repo
            .as_ref()
            .and_then(|s| s.status.as_ref())
            .expect("status kept");
        assert_eq!(st.branch.head.as_deref(), Some("main"), "put back");
    });
    assert!(dialog_open(&h, cx), "asked what to do with the changes");
    assert_eq!(label(&h, cx, "switch-bring"), s::SWITCH_BRING);
    h.with(cx, |window, cx| window.click("switch-leave", cx));
    h.settle(cx);
    assert!(!dialog_open(&h, cx));
    assert_eq!(git(&dir, &["branch", "--show-current"]).trim(), "topic");
    assert!(git(&dir, &["stash", "list"]).contains("Left on main"));
    tab.read_with(cx, |t, _| {
        assert_eq!(t.op_notice.as_deref(), Some(s::SWITCH_LEFT.get()));
        assert_eq!(t.op_error, None);
    });
}

/// The toolbar's Undo puts back a file that was just discarded.
#[gpui_kit::test]
fn undo_puts_a_discarded_file_back(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    let read = || std::fs::read_to_string(dir.join("a.txt")).unwrap();
    std::fs::write(dir.join("a.txt"), "mine\n").unwrap();
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    h.settle(cx);
    h.with(cx, |window, cx| {
        tab.update(cx, |t, cx| {
            let status = t.repo.as_ref().and_then(|s| s.status.as_ref()).unwrap();
            let entry = status.files.iter().find(|f| f.path == "a.txt").unwrap();
            t.discard_file(entry.clone(), false, window, cx)
        })
    });
    h.settle(cx);
    h.with(cx, |window, cx| window.click("ask-ok", cx));
    h.settle(cx);
    assert_eq!(read().trim_end(), "a");
    // The toolbar draws no button the test window can find by id: what its Undo calls.
    h.with(cx, |window, cx| tab.update(cx, |t, cx| t.undo(window, cx)));
    h.settle(cx);
    assert_eq!(read(), "mine\n");
}

/// While a switch runs the header says so, its label spins instead of being ticked and the
/// sections about to change are dimmed; it is over only once the new branch is on screen.
#[gpui_kit::test]
fn a_running_switch_is_shown_until_it_is_on_screen(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    git(&dir, &["branch", "topic"]);
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    h.settle(cx);
    let solid = |cx: &mut TestAppContext| tab.read_with(cx, |t, _| t.solidity(s::Dims::All));
    assert_eq!(solid(cx), 1.);
    h.with(cx, |window, cx| {
        tab.update(cx, |t, cx| t.checkout_local("topic".into(), window, cx))
    });
    tab.read_with(cx, |t, _| {
        assert_eq!(t.switching_to().as_deref(), Some("topic"), "from the start");
        assert!(!t.is_working(), "a blink shows nothing");
    });
    tab.update(cx, |t, _| t.activity_shown_now());
    assert!(solid(cx) < 1.);
    h.settle(cx);
    assert_eq!(solid(cx), 1.);
    tab.read_with(cx, |t, _| assert_eq!(t.switching_to(), None));
}

/// "Send to Claude?" says what leaves this computer, so a stray Enter as it opens sends nothing.
#[gpui_kit::test]
fn enter_as_the_send_question_opens_sends_nothing(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    let sent = Rc::new(Cell::new(false));
    let flag = sent.clone();
    h.with(cx, |window, cx| {
        tab.update(cx, |t, cx| {
            t.ai_preview_dialog(
                window,
                cx,
                crate::ai::ProviderKind::Claude,
                ("2 files".into(), "all".into()),
                move |_, _, _| flag.set(true),
            )
        })
    });
    h.settle(cx);
    h.frame(cx);
    assert!(dialog_open(&h, cx));
    VisualTestContext::from_window(h.handle, cx).simulate_keystrokes("enter");
    h.settle(cx);
    assert!(!sent.get(), "Enter sent it");
}
