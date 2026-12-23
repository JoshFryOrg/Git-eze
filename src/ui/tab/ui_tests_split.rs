//! UI integration tests for splitting the uncommitted changes into several commits with AI.

use std::path::Path;

use gpui_kit::TestAppContext;
use gpui_kit::component::dialog::Confirm;
use gpui_kit::test::TestWindowExt;

use super::ui_tests::{dialog_open, open_repo, small_repo};
use crate::ai::fake::FakeClaude;
use crate::app::settings::ThemeChoice;
use crate::git::repo::testutil::git;
use crate::ui::strings as s;
use crate::ui::test_harness::Harness;

fn confirm(h: &Harness, cx: &mut TestAppContext) {
    assert!(dialog_open(h, cx));
    h.with(cx, |w, cx| {
        w.dispatch_action(Box::new(Confirm { secondary: false }), cx)
    });
    h.settle(cx);
}

fn press(h: &Harness, cx: &mut TestAppContext, action: impl gpui_kit::Action) {
    h.with(cx, |w, cx| w.dispatch_action(Box::new(action), cx));
    h.settle(cx);
}

fn click(h: &Harness, cx: &mut TestAppContext, id: &'static str) {
    h.with(cx, |w, cx| w.click(id, cx));
    h.settle(cx);
}

/// The commits to be made, as `message: changed paths`.
fn shown(h: &Harness, cx: &mut TestAppContext) -> Vec<String> {
    let tab = h.tab(cx, 0);
    tab.read_with(cx, |t, _| {
        let ed = t.split.as_ref().expect("the editor is open");
        let one = |g: &crate::git::split_commits::Group| {
            let paths: Vec<&str> = g.changes.iter().map(|c| ed.work.path(*c)).collect();
            format!("{}: {}", g.message, paths.join(" "))
        };
        ed.plan.groups.iter().map(one).collect()
    })
}

fn subjects(dir: &Path, n: &str) -> Vec<String> {
    let log = git(dir, &["log", "--format=%s", "--reverse", n]);
    log.lines().map(str::to_string).collect()
}

/// A repository with four new files, and the editor open on Claude's answer about them.
fn asked(cx: &mut TestAppContext, tmp: &Path, fake: &FakeClaude) -> (Harness, std::path::PathBuf) {
    let dir = small_repo(tmp, "repo");
    for f in ["n1.txt", "n2.txt", "n3.txt", "n4.txt"] {
        std::fs::write(dir.join(f), format!("{f}\n")).unwrap();
    }
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    // Looked for and not found first: setting the path is enough, without a new tab.
    let gone = Some(tmp.join("not-here"));
    cx.update(|cx| crate::ui::app_state::update_settings(cx, |s| s.ai.claude_path = gone));
    let tab = h.tab(cx, 0);
    assert!(!tab.read_with(cx, |t, cx| t.ai_available(cx)));
    let program = fake.program.clone();
    cx.update(|cx| crate::ui::app_state::update_settings(cx, |s| s.ai.claude_path = Some(program)));
    fake.status(
        include_str!("../../ai/claude/fixtures/auth-status-subscription.json"),
        0,
    );
    let answer = serde_json::json!({"type": "result", "subtype": "success", "is_error": false,
    "duration_ms": 1, "structured_output": {"commits": [
        {"changes": [1, 2], "subject": "Add one", "body": ""},
        {"changes": [3], "subject": "Add three", "body": "Why"},
    ]}});
    fake.reply(&format!("{answer}\n"));
    press(&h, cx, crate::ui::keymap::AiSplitCommits);
    let tab = h.tab(cx, 0);
    tab.read_with(cx, |t, _| assert_eq!(t.op_error, None));
    assert_eq!(fake.stdin(), "", "nothing goes before the preview");
    confirm(&h, cx);
    assert!(fake.stdin().contains("=== change 4: n4.txt"));
    (h, dir)
}

#[gpui_kit::test]
fn the_plan_is_edited_then_made_with_one_confirmation(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let fake = FakeClaude::new();
    let (h, dir) = asked(cx, tmp.path(), &fake);
    let tab = h.tab(cx, 0);
    let before = git(&dir, &["rev-parse", "HEAD"]);
    assert_eq!(
        shown(&h, cx),
        ["Add one: n1.txt n2.txt", "Add three\n\nWhy: n3.txt"]
    );
    // Down to n2, which goes to the second commit; n4 comes in from the uncommitted ones.
    use super::split_commits::{SplitDown, SplitMoveDown, SplitMoveUp, SplitUp};
    press(&h, cx, SplitDown);
    press(&h, cx, SplitDown);
    press(&h, cx, SplitMoveDown);
    for _ in 0..4 {
        press(&h, cx, SplitDown);
    }
    press(&h, cx, SplitMoveUp);
    assert_eq!(
        shown(&h, cx),
        ["Add one: n1.txt", "Add three\n\nWhy: n2.txt n3.txt n4.txt"]
    );
    // The box edits the message of the commit the selected change is in.
    h.with(cx, |w, cx| {
        let input = tab.read(cx).split.as_ref().unwrap().message.clone();
        input.update(cx, |i, cx| i.focus(w, cx));
    });
    h.settle(cx);
    // Ctrl+A goes to the start of the line on macOS.
    let all = if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    };
    h.with(cx, |w, cx| w.press(all, cx));
    h.with(cx, |w, cx| w.input("Add the rest", cx));
    h.settle(cx);
    h.with(cx, |w, cx| {
        let list = tab.read(cx).split.as_ref().unwrap().focus.clone();
        w.focus(&list, cx);
    });
    h.settle(cx);
    press(&h, cx, SplitUp);
    assert_eq!(
        shown(&h, cx)[1],
        "Add the rest: n2.txt n3.txt n4.txt",
        "typing changed one message only"
    );
    click(&h, cx, "split-create");
    assert_eq!(git(&dir, &["rev-parse", "HEAD"]), before);
    confirm(&h, cx);
    tab.read_with(cx, |t, _| {
        assert_eq!(t.op_error, None);
        assert!(t.split.is_none(), "the graph is back");
    });
    assert_eq!(subjects(&dir, "-2"), ["Add one", "Add the rest"]);
    assert_eq!(git(&dir, &["status", "--porcelain"]), "");
}

#[gpui_kit::test]
fn a_refused_commit_keeps_the_editor_and_every_message(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let fake = FakeClaude::new();
    let (h, dir) = asked(cx, tmp.path(), &fake);
    let tab = h.tab(cx, 0);
    let hook = dir.join(".git/hooks/pre-commit");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    let no = "#!/bin/sh\nif git diff --cached --name-only | grep -q n3; then echo no threes >&2; exit 1; fi\n";
    std::fs::write(&hook, no).unwrap();
    #[cfg(unix)]
    crate::git::repo::testutil::make_executable(&hook);

    click(&h, cx, "split-create");
    confirm(&h, cx);
    tab.read_with(cx, |t, _| {
        let said = t.op_error.clone().unwrap();
        assert!(said.starts_with("Made 1 of 2 commits"), "{said}");
        assert!(said.contains("no threes"), "{said}");
    });
    assert_eq!(subjects(&dir, "-1"), ["Add one"]);
    assert_eq!(shown(&h, cx), ["Add three\n\nWhy: n3.txt"]);

    std::fs::remove_file(&hook).unwrap();
    click(&h, cx, "split-create");
    confirm(&h, cx);
    assert_eq!(subjects(&dir, "-2"), ["Add one", "Add three"]);
    let left = git(&dir, &["status", "--porcelain"]);
    assert_eq!(left.trim(), "?? n4.txt");
}

#[gpui_kit::test]
fn commits_are_joined_left_out_and_need_a_message(cx: &mut TestAppContext) {
    use super::split_commits::{SplitDown, SplitDrop, SplitJoin, SplitNew};
    let tmp = tempfile::tempdir().unwrap();
    let fake = FakeClaude::new();
    let (h, _dir) = asked(cx, tmp.path(), &fake);
    let tab = h.tab(cx, 0);
    press(&h, cx, SplitDown);
    press(&h, cx, SplitNew);
    assert_eq!(shown(&h, cx)[..2], ["Add one: n2.txt", ": n1.txt"]);
    click(&h, cx, "split-create");
    assert!(!dialog_open(&h, cx));
    tab.read_with(cx, |t, _| {
        assert_eq!(t.op_error.as_deref(), Some(s::SC_WRITE_MESSAGE))
    });
    press(&h, cx, SplitJoin);
    assert_eq!(shown(&h, cx)[0], "Add one: n1.txt n2.txt");
    press(&h, cx, SplitDrop);
    assert_eq!(shown(&h, cx), ["Add three\n\nWhy: n3.txt"]);
    // Asked again, it still says what goes: these are not only the staged changes.
    press(&h, cx, super::split_commits::SplitCancel);
    press(&h, cx, crate::ui::keymap::AiSplitCommits);
    assert!(dialog_open(&h, cx));
}
