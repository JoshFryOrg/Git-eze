//! UI integration tests for starting a CI run by hand, against a fake provider.

use std::sync::Arc;

use gpui_kit::test::TestWindowExt;
use gpui_kit::{Entity, TestAppContext};

use super::Tab;
use super::ui_tests::{dialog_open, open_repo, small_repo};
use crate::app::settings::ThemeChoice;
use crate::forge::Capabilities;
use crate::forge::dispatch::{InputKind, RunInput, Workflow};
use crate::forge::fake::FakeForge;
use crate::git::repo::testutil::git;
use crate::ui::strings as s;
use crate::ui::test_harness::Harness;

fn input(name: &str, kind: InputKind) -> RunInput {
    RunInput {
        name: name.into(),
        kind,
        ..Default::default()
    }
}

fn release() -> Workflow {
    Workflow {
        id: "11".into(),
        name: "Release".into(),
        path: ".github/workflows/deploy.yml".into(),
        inputs: vec![
            RunInput {
                required: true,
                description: "The version\u{202e}".into(),
                ..input("version", InputKind::Text)
            },
            RunInput {
                options: vec!["test".into(), "live".into()],
                default: "live".into(),
                ..input("where", InputKind::Choice)
            },
            input("dry", InputKind::YesNo),
        ],
    }
}

fn opened(
    cx: &mut TestAppContext,
    tmp: &std::path::Path,
    f: FakeForge,
) -> (Harness, Entity<Tab>, Arc<FakeForge>) {
    let dir = small_repo(tmp, "repo");
    git(&dir, &["branch", "-M", "trunk"]);
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    let fake = Arc::new(f);
    let as_forge = fake.clone();
    cx.update(|cx| tab.update(cx, |t, _| t.test_forge = Some(as_forge)));
    press(&h, cx, crate::ui::keymap::StartRun);
    (h, tab, fake)
}

fn press(h: &Harness, cx: &mut TestAppContext, action: impl gpui_kit::Action) {
    h.with(cx, |w, cx| w.dispatch_action(Box::new(action), cx));
    h.settle(cx);
}

/// Presses the dialog's main button (the keyboard is in its first field, or on Cancel).
fn agree(h: &Harness, cx: &mut TestAppContext) {
    h.with(cx, |w, cx| w.click("ask-ok", cx));
    h.settle(cx);
}

fn starts(f: &FakeForge) -> Vec<String> {
    let calls = f.calls().into_iter();
    calls.filter(|c| c.starts_with("start ")).collect()
}

#[gpui_kit::test]
fn a_run_starts_after_its_values_and_one_confirmation(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut f = FakeForge::new(Capabilities::ALL);
    let plain = Workflow {
        name: "Nightly".into(),
        ..Default::default()
    };
    f.workflows = vec![release(), plain];
    let (h, tab, fake) = opened(cx, tmp.path(), f);
    assert!(fake.calls().contains(&"workflows trunk".to_string()));
    // The version is needed: the button does nothing yet.
    agree(&h, cx);
    assert!(dialog_open(&h, cx));
    let form = tab.read_with(cx, |t, _| t.run_form.clone().unwrap());
    h.with(cx, |w, cx| {
        form.update(cx, |form, cx| form.type_in(0, "1.2.3", w, cx))
    });
    h.settle(cx);
    agree(&h, cx);
    assert!(dialog_open(&h, cx), "the confirmation");
    assert_eq!(starts(&fake), [""; 0], "nothing starts before it");
    agree(&h, cx);
    assert_eq!(
        starts(&fake),
        ["start Release on trunk version=1.2.3 where=live dry=false"]
    );
    assert!(!dialog_open(&h, cx));
    tab.read_with(cx, |t, _| {
        assert_eq!(t.op_error, None);
        assert_eq!(t.op_notice, Some(s::run_started("Release", "trunk")));
    });
    h.with(cx, |w, cx| w.click("open-started-run", cx));
    h.settle(cx);
    tab.read_with(cx, |t, _| {
        assert_eq!(t.log_view.as_ref().unwrap().run.id, 77, "opened in the app");
    });
}

#[gpui_kit::test]
fn a_refused_start_names_the_permission(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut f = FakeForge::new(Capabilities::ALL);
    f.workflows = vec![Workflow {
        name: "Nightly".into(),
        ..Default::default()
    }];
    let refused = include_str!("../../forge/github/fixtures/refusals/gh-api-dispatch.txt");
    f.start_refused = Some(refused.into());
    let (h, tab, _) = opened(cx, tmp.path(), f);
    agree(&h, cx);
    agree(&h, cx);
    tab.read_with(cx, |t, _| {
        let said = t.op_error.clone().unwrap();
        assert!(said.contains(s::TOK_REFUSED_RUN.get()), "{said}");
        assert!(said.contains("Actions: Read and write"), "{said}");
        assert!(t.run_of_notice().is_none());
    });
}

#[gpui_kit::test]
fn a_server_that_cannot_opens_nothing(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (h, tab, fake) = opened(cx, tmp.path(), FakeForge::new(Capabilities::NONE));
    assert!(!dialog_open(&h, cx));
    tab.read_with(cx, |t, _| {
        assert_eq!(t.op_error.as_deref(), Some(s::RUN_UNSUPPORTED.get()))
    });
    assert_eq!(starts(&fake), [""; 0]);
}

#[gpui_kit::test]
fn nothing_to_start_cannot_go_on(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (h, _, fake) = opened(cx, tmp.path(), FakeForge::new(Capabilities::ALL));
    agree(&h, cx);
    agree(&h, cx);
    assert!(dialog_open(&h, cx), "it stays, saying why");
    assert_eq!(starts(&fake), [""; 0]);
}

#[gpui_kit::test]
fn the_header_button_leaves_its_section_open(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut f = FakeForge::new(Capabilities::ALL);
    f.workflows = vec![release()];
    let (h, tab, _) = opened(cx, tmp.path(), f);
    h.with(cx, |w, cx| w.click("ask-cancel", cx));
    h.settle(cx);
    assert!(!dialog_open(&h, cx));
    cx.update(|cx| {
        tab.update(cx, |t, cx| {
            let ready = crate::forge::Availability::Ready { login: "me".into() };
            t.repo.as_mut().unwrap().github.availability = Some(ready);
            cx.notify();
        })
    });
    h.settle(cx);
    h.with(cx, |w, cx| w.click("start-run", cx));
    h.settle(cx);
    assert!(dialog_open(&h, cx));
    tab.read_with(cx, |t, _| assert!(t.section_open("actions")));
}
