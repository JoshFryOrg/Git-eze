//! UI integration tests for what reaches the network with a secret: signing in to git with a
//! name and password, updates without gh, and AI through a hosted service.

use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt;

use super::signin_dialog::After;
use super::ui_tests::{dialog_open, open_repo, small_repo};
use crate::app::settings::ThemeChoice;
use crate::forge::github::signin_flow::{Screen, Way};
use crate::git::repo::testutil::git;
use crate::git::saved_login::{Keeper, Target};
use crate::ui::strings as s;
use crate::ui::test_harness::Harness;

const PASSWORD: &str = "made-up pa$$word=1";

/// A tab on a repository whose remote is an HTTPS server of its own, with git keeping logins by
/// `helper` (none when `None`) and never by the machine's own.
fn on_https(cx: &mut TestAppContext, tmp: &std::path::Path, helper: Option<&str>) -> Harness {
    let dir = small_repo(tmp, "repo");
    // Port 1 answers nobody: the check after saving finds the server away.
    let address = "https://127.0.0.1:1/team/app.git";
    git(&dir, &["remote", "add", "origin", address]);
    git(&dir, &["config", "--add", "credential.helper", ""]);
    if let Some(h) = helper {
        git(&dir, &["config", "--add", "credential.helper", h]);
    }
    open_repo(cx, &dir, ThemeChoice::Dark)
}

fn open_git_sign_in(h: &Harness, cx: &mut TestAppContext) {
    let tab = h.tab(cx, 0);
    h.with(cx, |w, cx| {
        tab.update(cx, |t, cx| t.open_git_sign_in(w, cx))
    });
    h.settle(cx);
    assert!(dialog_open(h, cx));
}

fn next(h: &Harness, cx: &mut TestAppContext) {
    let tab = h.tab(cx, 0);
    h.with(cx, |w, cx| tab.update(cx, |t, cx| t.signin_next(w, cx)));
    h.settle(cx);
}

/// Picks the password way and goes to its screen.
fn choose_password(h: &Harness, cx: &mut TestAppContext) {
    open_git_sign_in(h, cx);
    let tab = h.tab(cx, 0);
    cx.update(|cx| {
        tab.update(cx, |t, _| {
            let f = t.signin_flow.as_mut().unwrap();
            let ways: Vec<Way> = f.ways().iter().map(|w| w.0).collect();
            assert_eq!(ways, [Way::Token, Way::Password], "a token comes first");
            assert_eq!(f.way, Way::Token, "and is the default");
            f.way = Way::Password;
        })
    });
    next(h, cx);
    tab.read_with(cx, |t, _| {
        assert_eq!(t.signin_flow.as_ref().unwrap().screen, Screen::GitLogin)
    });
}

#[gpui_kit::test]
fn a_password_goes_to_git_and_nowhere_else(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let kept = tmp.path().join("kept");
    let helper = format!("store --file={}", crate::git::rebase::sh_path(&kept));
    let h = on_https(cx, tmp.path(), Some(&helper));
    choose_password(&h, cx);
    let tab = h.tab(cx, 0);
    let password = h.with(cx, |w, cx| {
        let g = tab
            .read(cx)
            .signin_flow
            .as_ref()
            .unwrap()
            .git
            .clone()
            .unwrap();
        g.name.update(cx, |i, cx| i.set_value("me", w, cx));
        g.password.update(cx, |i, cx| i.set_value(PASSWORD, w, cx));
        g.password
    });
    h.with(cx, |w, cx| w.click("si-git-next", cx));
    cx.update(|cx| {
        assert_eq!(
            password.read(cx).value(),
            "",
            "the field is emptied at once"
        )
    });
    h.settle(cx);
    assert!(!dialog_open(&h, cx), "signed in");
    assert!(
        std::fs::read_to_string(&kept)
            .unwrap()
            .contains("me:made-up")
    );
    tab.read_with(cx, |t, _| {
        assert!(t.op_notice.as_ref().unwrap().starts_with(s::GL_SAVED));
        for e in t.log.snapshot() {
            assert!(!format!("{} {}", e.display, e.stderr).contains("made-up"));
        }
    });
    let settings = cx.update(|cx| format!("{:?}", crate::ui::app_state::settings(cx)));
    assert!(!settings.contains("made-up"));
}

#[gpui_kit::test]
fn no_helper_is_said_before_anything_is_typed(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let h = on_https(cx, tmp.path(), None);
    choose_password(&h, cx);
    let tab = h.tab(cx, 0);
    tab.read_with(cx, |t, _| {
        let found = t
            .signin_flow
            .as_ref()
            .unwrap()
            .git
            .as_ref()
            .unwrap()
            .found
            .clone();
        assert_eq!(found.unwrap().unwrap().1, Keeper::Nobody);
    });
    h.with(cx, |w, _| {
        assert!(
            w.try_find("si-git-next").is_none(),
            "nothing to sign in with"
        );
    });
}

#[gpui_kit::test]
fn a_host_that_takes_tokens_only_leads_back_to_a_token(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let h = on_https(cx, tmp.path(), None);
    choose_password(&h, cx);
    let tab = h.tab(cx, 0);
    cx.update(|cx| {
        tab.update(cx, |t, cx| {
            let g = t.signin_flow.as_mut().unwrap().git.as_mut().unwrap();
            let target = Target::new("origin", "https://github.com/o/r.git").unwrap();
            g.found = Some(Some((target, Keeper::Helper)));
            cx.notify();
        })
    });
    assert_eq!(
        super::ui_tests::label(&h, cx, "si-git-next"),
        s::GL_USE_TOKEN
    );
    h.with(cx, |w, cx| w.click("si-git-next", cx));
    h.settle(cx);
    tab.read_with(cx, |t, _| {
        let f = t.signin_flow.as_ref().unwrap();
        assert_eq!((f.way, f.screen), (Way::Token, Screen::GitLogin));
    });
}

#[gpui_kit::test]
fn a_refused_push_asks_for_a_sign_in_and_other_failures_do_not(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let h = on_https(cx, tmp.path(), None);
    let tab = h.tab(cx, 0);
    let fail = |cx: &mut TestAppContext, text: &'static str| {
        let taken = h.with(cx, |w, cx| {
            tab.update(cx, |t, cx| {
                t.signin_after_failure(text, After::Push { force: false }, w, cx)
            })
        });
        h.settle(cx);
        taken
    };
    assert!(!fail(cx, s::PULL_DIVERGED));
    assert!(!dialog_open(&h, cx));
    assert!(fail(cx, s::ERR_SIGN_IN));
    assert!(dialog_open(&h, cx));
    tab.read_with(cx, |t, _| {
        let f = t.signin_flow.as_ref().unwrap();
        assert_eq!(f.then, Some(After::Push { force: false }));
        assert_eq!(f.error.as_deref(), Some(s::GL_AGAIN));
    });
}
