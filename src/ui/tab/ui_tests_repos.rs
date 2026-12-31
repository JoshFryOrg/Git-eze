//! UI tests of naming and finding repositories (a worktree's tab, every recent one, the
//! repositories folder), and of branches whose place on the server is missing or named otherwise.

use gpui_kit::test::TestWindowExt;
use gpui_kit::{TestAppContext, VisualTestContext};

use super::ui_tests::{dialog_open, label, open_repo, small_repo};
use crate::app::settings::ThemeChoice;
use crate::forge::github::fake::FakeGh;
use crate::git::repo::testutil::git;
use crate::ui::app_state;
use crate::ui::strings as s;
use crate::ui::test_harness::{self, Harness};

/// Whether the element with this debug name was drawn.
fn drawn(h: &Harness, cx: &mut TestAppContext, name: &'static str) -> bool {
    let mut window = VisualTestContext::from_window(h.handle, cx);
    window.debug_bounds(name).is_some()
}

/// A worktree's tab leads with the repository's name, alias included, and says which worktree.
#[gpui_kit::test]
fn a_worktree_tab_leads_with_its_repository(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    git(
        &dir,
        &["worktree", "add", "-q", "-b", "side", "../repo-side"],
    );
    let h = open_repo(cx, &tmp.path().join("repo-side"), ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    let names = |cx: &mut TestAppContext| tab.read_with(cx, |t, cx| t.tab_names(cx));
    let side = Some("repo-side".to_string());
    assert_eq!(names(cx), ("repo".into(), side.clone()));
    let main = tab.read_with(cx, |t, _| t.worktree_of.clone().unwrap());
    cx.update(|cx| {
        app_state::update_settings(cx, |s| {
            s.set_alias(&main, "Billing");
        })
    });
    assert_eq!(names(cx), ("Billing".into(), side));
    assert_eq!(
        tab.read_with(cx, |t, cx| t.tab_title(cx)),
        "Billing · repo-side"
    );
    h.frame(cx);
    assert!(drawn(&h, cx, "tab-worktree-0"));
}

/// The empty window lists every recent repository, and those in the repositories folder that are
/// not among them; a click opens one.
#[gpui_kit::test]
fn the_empty_window_lists_every_recent_repository_and_the_folder(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let repos = tmp.path().join("repos");
    std::fs::create_dir(&repos).unwrap();
    let (one, _two) = (small_repo(&repos, "one"), small_repo(&repos, "two"));
    let h = test_harness::open(cx, vec![], ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    h.frame(cx);
    h.with(cx, |w, _| {
        assert!(w.try_find("repos-folder").is_some(), "a way to choose one");
    });
    assert!(!drawn(&h, cx, "folder-repo-0"));
    cx.update(|cx| {
        app_state::update_settings(cx, |s| {
            for i in 0..11 {
                s.touch_recent(&tmp.path().join(format!("old-{i}")));
            }
            s.touch_recent(&one);
        });
        app_state::set_repos_folder(Some(repos.clone()), cx);
    });
    h.settle(cx);
    h.frame(cx);
    assert!(drawn(&h, cx, "empty-recent-11"), "all 12");
    assert!(drawn(&h, cx, "folder-repo-0"), "two");
    assert!(!drawn(&h, cx, "folder-repo-1"), "one is above");
    let offered = tab.read_with(cx, |t, cx| t.switcher_repos(cx));
    assert!(offered.iter().any(|p| p.ends_with("two")), "{offered:?}");
}

/// A branch that syncs with one of another name says so in the left panel and on Push; a push git
/// refuses for it offers to choose where it syncs, and one the server lacks is then pushed there.
#[gpui_kit::test]
fn a_branch_with_another_name_on_the_server_warns(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    git(&dir, &["clone", "-q", "--bare", ".", "../server.git"]);
    git(&dir, &["remote", "add", "origin", "../server.git"]);
    git(&dir, &["push", "-q", "-u", "origin", "main"]);
    git(
        &dir,
        &["checkout", "-q", "-b", "fix", "--track", "origin/main"],
    );
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    h.settle(cx);
    h.frame(cx);
    let warned = |cx: &mut TestAppContext| {
        h.frame(cx);
        drawn(&h, cx, "other-name")
    };
    assert!(warned(cx));
    let push = |cx: &mut TestAppContext| {
        h.with(cx, |w, cx| tab.update(cx, |t, cx| t.push(false, w, cx)));
        h.settle(cx);
        h.frame(cx);
    };
    push(cx);
    tab.read_with(cx, |t, _| {
        assert_eq!(t.op_error.as_deref(), Some(s::ERR_OTHER_NAME.get()))
    });
    h.with(cx, |w, cx| w.click("error-syncs", cx));
    h.settle(cx);
    assert!(dialog_open(&h, cx), "origin/fix is offered");
    h.with(cx, |w, cx| w.press("enter", cx));
    h.settle(cx);
    assert!(!warned(cx));

    // Not there yet: Pull says so, and offers the push that makes it.
    h.with(cx, |w, cx| {
        tab.update(cx, |t, cx| t.pull(Default::default(), w, cx))
    });
    h.settle(cx);
    h.frame(cx);
    assert_eq!(label(&h, cx, "error-push"), s::PUSH);
    h.with(cx, |w, cx| w.click("error-push", cx));
    h.settle(cx);
    assert!(git(&tmp.path().join("server.git"), &["branch"]).contains("fix"));
}

/// New repository asks for a name, goes in the repositories folder and starts on `main`.
#[gpui_kit::test]
fn a_new_repository_needs_only_a_name(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let h = test_harness::open(cx, vec![], ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    let repos = tmp.path().to_path_buf();
    cx.update(|cx| app_state::set_repos_folder(Some(repos.clone()), cx));
    h.with(cx, |w, cx| tab.update(cx, |t, cx| t.new_repo_dialog(w, cx)));
    h.settle(cx);
    h.with(cx, |w, cx| {
        w.input("fresh", cx);
        w.click("new-repo-go", cx);
    });
    h.settle(cx);
    assert!(!dialog_open(&h, cx));
    let made = repos.join("fresh");
    assert_eq!(git(&made, &["symbolic-ref", "--short", "HEAD"]), "main\n");
    let readme = std::fs::read_to_string(made.join("README.md")).unwrap();
    assert_eq!(readme, "# fresh\n");
    assert!(tab.read_with(cx, |t, _| t.root()).is_some(), "and opens");
}

/// Publishing asks whose the repository is and what it is, and makes it there.
#[gpui_kit::test]
fn publishing_can_go_to_an_organisation_with_a_description(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    git(&dir, &["init", "-q", "--bare", "../server/repo.git"]);
    // The address gh answers with, kept on this computer.
    let server = format!("url.{}/server/.insteadOf", tmp.path().display());
    git(&dir, &["config", &server, "https://github.com/Acme/"]);
    let gh = FakeGh::new();
    gh.answer(
        "api-graphql",
        r#"{"data":{"viewer":{"login":"alice","organizations":{"nodes":[
            {"login":"Acme","viewerCanCreateRepositories":true}]}}}}"#,
    );
    gh.answer("repo-create", "https://github.com/Acme/repo.git\n");
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    let program = gh.program.clone();
    cx.update(|cx| app_state::update_settings(cx, |s| s.gh_path = Some(program)));
    tab.update(cx, |t, cx| t.settings = app_state::settings(cx).clone());
    // Not this computer's own accounts: with none, publishing asks to sign in first.
    cx.update(|cx| cx.global_mut::<app_state::AppState>().gh_accounts = None);
    // Push asks where first, and Enter goes on from there.
    h.with(cx, |w, cx| tab.update(cx, |t, cx| t.push(false, w, cx)));
    h.settle(cx);
    h.with(cx, |w, cx| w.press("enter", cx));
    h.settle(cx);
    let screen = tab.read_with(cx, |t, _| t.publish_flow.as_ref().map(|f| f.screen));
    assert_eq!(screen, Some(super::publish::PubScreen::Details));
    assert_eq!(label(&h, cx, "pub-owner"), "alice (you) \u{25be}");
    h.with(cx, |w, cx| {
        tab.update(cx, |t, cx| {
            let f = t.publish_flow.as_mut().unwrap();
            f.owner = Some("Acme".into());
            let text = f.description.clone();
            text.update(cx, |i, cx| i.set_value("Reads the weather", w, cx));
        })
    });
    h.settle(cx);
    assert_eq!(label(&h, cx, "pub-owner"), "Acme \u{25be}");
    h.with(cx, |w, cx| w.click("pub-next", cx));
    h.settle(cx);
    let made = gh
        .calls()
        .into_iter()
        .find(|c| c.starts_with("repo create"));
    let made = made.expect("gh was asked to make it");
    assert!(made.contains("Acme/repo --private"), "{made}");
    assert!(made.contains("--description=Reads the weather"), "{made}");
    assert!(git(&tmp.path().join("server/repo.git"), &["branch"]).contains("main"));
}

/// Enter on the first screen goes on; it never lands on Cancel.
#[gpui_kit::test]
fn enter_goes_on_from_the_sign_in_dialog(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    // A gh that is there: without one the first screen's button would install it.
    let gh = FakeGh::new();
    let program = gh.program.clone();
    cx.update(|cx| app_state::update_settings(cx, |s| s.gh_path = Some(program)));
    tab.update(cx, |t, cx| t.settings = app_state::settings(cx).clone());
    h.with(cx, |w, cx| {
        tab.update(cx, |t, cx| t.open_sign_in(None, w, cx))
    });
    h.settle(cx);
    h.with(cx, |w, cx| w.press("enter", cx));
    h.settle(cx);
    assert!(tab.read_with(cx, |t, _| t.signin_flow.is_some()));
}
