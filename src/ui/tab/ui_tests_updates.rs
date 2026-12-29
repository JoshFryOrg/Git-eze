//! UI tests of the Updates page's list ("What's new", what each program is for) and of asking Codex.

use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt;

use super::ui_tests::{dialog_open, label, open_repo, small_repo};
use crate::ai::ProviderKind;
use crate::ai::fake::FakeClaude;
use crate::app::settings::{Settings, ThemeChoice};
use crate::forge::github::fake::FakeGh;
use crate::git::repo::testutil::git;
use crate::ui::app_state;
use crate::ui::test_harness::Harness;
use crate::updates::release::Release;
use crate::updates::{GhState, Report, Tool, ToolStatus};

const NOTES: &str = r###"{"data":{"repository":{"releases":{"nodes":[
{"tagName":"rust-v0.180.0","isDraft":false,"isPrerelease":false,"description":"## New\nA pet."},
{"tagName":"rust-v0.179.0","isDraft":false,"isPrerelease":false,"description":"Old."}],
"pageInfo":{"endCursor":"a","hasNextPage":false}}}}}"###;

fn set(cx: &mut TestAppContext, f: impl FnOnce(&mut Settings)) {
    cx.update(|cx| app_state::update_settings(cx, f));
}

fn drawn(h: &Harness, cx: &mut TestAppContext, id: &'static str) -> bool {
    gpui_kit::VisualTestContext::from_window(h.handle, cx)
        .debug_bounds(id)
        .is_some()
}

#[gpui_kit::test]
fn whats_new_opens_under_its_program_and_closes(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    let gh = FakeGh::new();
    gh.answer(
        "auth-status",
        include_str!("../../forge/github/fixtures/auth_ok.json"),
    );
    gh.answer("api-graphql", NOTES);
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    let program = gh.program.clone();
    set(cx, |s| s.gh_path = Some(program));
    let tool = |tool, installed: Option<&str>, tag: Option<&str>| ToolStatus {
        tool,
        installed: installed.map(String::from),
        latest: tag.map(|t| Release {
            tag_name: t.into(),
            assets: Vec::new(),
        }),
        latest_note: None,
    };
    cx.update(|cx| {
        cx.global_mut::<app_state::AppState>().updates = Some(Report {
            gh: GhState::Ready,
            tools: vec![
                tool(Tool::Codex, Some("0.179.0"), Some("rust-v0.180.0")),
                tool(Tool::Claude, None, None),
            ],
        })
    });
    tab.update(cx, |t, cx| t.open_updates_page(cx));
    h.settle(cx);
    h.frame(cx);
    let button = ("upd-notes", Tool::Codex as usize);
    h.with(cx, |w, cx| w.click(button, cx));
    h.settle(cx);
    h.frame(cx);
    assert!(drawn(&h, cx, "upd-notes-open"));
    let asked = gh.calls().join("\n");
    assert!(asked.contains("owner=openai"), "{asked}");
    h.with(cx, |w, cx| w.click(button, cx));
    h.settle(cx);
    h.frame(cx);
    assert!(
        !drawn(&h, cx, "upd-notes-open"),
        "the same button closes it"
    );
}

/// Codex chosen in Settings: its own first question names OpenAI, whoever was asked before, and
/// its answer fills the commit box.
#[gpui_kit::test]
fn codex_asks_first_and_writes_the_message(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    let codex = FakeClaude::new();
    codex.reply(include_str!("../../ai/codex/fixtures/ok.jsonl"));
    let program = codex.program.clone();
    set(cx, |s| {
        s.ai.codex_path = Some(program);
        s.ai.notice_seen = true;
        s.ai.use_provider(ProviderKind::Codex);
    });
    std::fs::write(dir.join("new.txt"), "more\n").unwrap();
    git(&dir, &["add", "new.txt"]);
    cx.update(|cx| assert!(tab.read(cx).ai_available(cx)));
    h.with(cx, |w, cx| {
        tab.update(cx, |t, cx| t.ai_commit_message(w, cx))
    });
    h.settle(cx);
    assert!(dialog_open(&h, cx), "Codex was not asked before");
    assert_eq!(codex.stdin(), "", "nothing went yet");
    h.with(cx, |w, cx| {
        w.dispatch_action(
            Box::new(gpui_kit::component::dialog::Confirm { secondary: false }),
            cx,
        )
    });
    h.settle(cx);
    tab.read_with(cx, |t, _| {
        assert_eq!(t.op_error, None);
        assert_eq!(t.ai_draft.as_ref().unwrap().shown(), "Add search");
    });
    assert!(codex.stdin().contains("new.txt"));
    let seen = cx.update(|cx| app_state::settings(cx).ai.seen(ProviderKind::Codex));
    assert!(seen);
}

/// Where Codex is installed, Settings offers it; picking it makes it the one that answers.
#[gpui_kit::test]
fn settings_offer_codex_where_it_is_installed(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let (claude, codex) = (FakeClaude::new(), FakeClaude::new());
    claude.status(
        include_str!("../../ai/claude/fixtures/auth-status-subscription.json"),
        0,
    );
    let programs = (claude.program.clone(), codex.program.clone());
    set(cx, |s| {
        s.ai.claude_path = Some(programs.0);
        s.ai.codex_path = Some(programs.1);
    });
    let tab = h.tab(cx, 0);
    h.with(cx, |w, cx| {
        tab.update(cx, |t, cx| t.open_settings_page(w, cx))
    });
    h.settle(cx);
    tab.update(cx, |t, cx| {
        t.settings_page.as_mut().unwrap().ai_more_open = true;
        cx.notify();
    });
    h.frame(cx);
    assert_eq!(label(&h, cx, "set-ai-profile"), "Claude ▾");
    set(cx, |s| s.ai.use_provider(ProviderKind::Codex));
    tab.update(cx, |t, cx| t.read_ai_status(cx));
    h.settle(cx);
    h.frame(cx);
    assert_eq!(label(&h, cx, "set-ai-profile"), "Codex ▾");
    let status = tab.read_with(cx, |t, _| t.ai_status.clone());
    assert_eq!(status.as_deref(), Some("Signed in to Codex"));
}
