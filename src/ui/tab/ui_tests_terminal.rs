//! UI tests of the built-in terminal, each with a real shell in a temporary repository.

use std::path::Path;
use std::time::{Duration, Instant};

use gpui_kit::component::WindowExt as _;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::ui_tests::{open_repo, small_repo};
use crate::app::settings::ThemeChoice;
use crate::ui::keymap::ToggleTerminal;
use crate::ui::terminal::TerminalView;
use crate::ui::test_harness::Harness;

/// The plainest shell, so the user's own prompt and history stay out of the tests.
fn plain_shell() -> std::path::PathBuf {
    if cfg!(windows) {
        std::env::var_os("ComSpec").unwrap().into()
    } else {
        "/bin/sh".into()
    }
}

/// A program that gives an error at once and reads nothing.
fn failing_shell() -> std::path::PathBuf {
    if cfg!(windows) {
        Path::new(&std::env::var_os("SystemRoot").unwrap()).join(r"System32\findstr.exe")
    } else {
        "/usr/bin/false".into()
    }
}

fn use_shell(cx: &mut TestAppContext, shell: std::path::PathBuf) {
    cx.update(|cx| crate::ui::app_state::update_settings(cx, |s| s.terminal_shell = Some(shell)));
}

fn open_terminal(cx: &mut TestAppContext, dir: &Path) -> (Harness, Entity<TerminalView>) {
    // The shell and its output are on threads of their own.
    cx.executor().allow_parking();
    let h = open_repo(cx, dir, ThemeChoice::Dark);
    use_shell(cx, plain_shell());
    h.settle(cx);
    toggle(&h, cx);
    let view = h
        .tab(cx, 0)
        .read_with(cx, |t, _| t.terminal_view())
        .expect("a terminal");
    wait(&h, cx, "the shell", |cx| {
        view.read_with(cx, |v, _| v.session().is_some() && !v.shown().is_empty())
    });
    (h, view)
}

fn toggle(h: &Harness, cx: &mut TestAppContext) {
    let tab = h.tab(cx, 0);
    h.with(cx, |window, cx| {
        tab.update(cx, |t, cx| {
            t.on_toggle_terminal(&ToggleTerminal, window, cx)
        })
    });
    h.settle(cx);
    h.frame(cx);
}

/// Real time passes (the shell works), and the app takes in what came.
fn wait(
    h: &Harness,
    cx: &mut TestAppContext,
    what: &str,
    mut done: impl FnMut(&mut TestAppContext) -> bool,
) {
    let until = Instant::now() + Duration::from_secs(30);
    while !done(cx) {
        assert!(Instant::now() < until, "waited for {what}");
        std::thread::sleep(Duration::from_millis(20));
        cx.executor().advance_clock(Duration::from_millis(50));
        h.settle(cx);
        h.frame(cx);
    }
}

fn say(view: &Entity<TerminalView>, cx: &mut TestAppContext, line: &str) {
    view.read_with(cx, |v, _| {
        let session = v.session().expect("the shell runs");
        session.type_bytes(format!("{line}\r").into_bytes());
    });
}

fn shows(view: &Entity<TerminalView>, cx: &mut TestAppContext, text: &str) -> bool {
    view.read_with(cx, |v, _| v.shown().contains(text))
}

fn dialog_open(h: &Harness, cx: &mut TestAppContext) -> bool {
    h.with(cx, |window, cx| window.has_active_dialog(cx))
}

/// Starts something that runs for minutes.
fn run_long(h: &Harness, view: &Entity<TerminalView>, cx: &mut TestAppContext) {
    let long = if cfg!(windows) {
        "ping -n 120 127.0.0.1"
    } else {
        "sleep 120"
    };
    say(view, cx, long);
    wait(h, cx, "the program to run", |cx| {
        view.read_with(cx, |v, _| !v.running().is_empty())
    });
}

#[gpui_kit::test]
fn it_opens_in_the_repository_and_hiding_it_keeps_the_shell(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    std::fs::write(dir.join("only-here.txt"), "").unwrap();
    let (h, view) = open_terminal(cx, &dir);
    say(&view, cx, if cfg!(windows) { "dir /b" } else { "ls" });
    wait(&h, cx, "the folder's file", |cx| {
        shows(&view, cx, "only-here.txt")
    });
    let tab = h.tab(cx, 0);
    let shown = |cx: &mut TestAppContext| tab.read_with(cx, |t, _| t.terminal_shown());
    assert!(shown(cx));
    toggle(&h, cx);
    assert!(!shown(cx));
    toggle(&h, cx);
    assert!(shown(cx));
    assert!(shows(&view, cx, "only-here.txt"), "the same shell");
}

/// The terminal and the graph are two views of one repository: what is done in one shows in the
/// other.
#[gpui_kit::test]
fn a_commit_made_in_the_terminal_appears_in_the_graph(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    let (h, view) = open_terminal(cx, &dir);
    let tab = h.tab(cx, 0);
    say(
        &view,
        cx,
        "git -c user.name=T -c user.email=t@example.com -c commit.gpgsign=false commit \
         --allow-empty -m from-the-terminal",
    );
    wait(&h, cx, "the commit in the graph", |cx| {
        tab.read_with(cx, |t, _: &gpui_kit::App| {
            let state: &crate::app::repo_view::RepoState = t.repo.as_ref().unwrap();
            state
                .commits
                .iter()
                .any(|c| c.subject == "from-the-terminal")
        })
    });
}

#[gpui_kit::test]
fn typing_goes_to_the_shell_and_shift_escape_leaves(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    let (h, view) = open_terminal(cx, &dir);
    let window = h.handle;
    let mut vcx = VisualTestContext::from_window(window, cx);
    vcx.simulate_input("echo typed");
    // A shortcut of the app (Refresh) is the shell's here.
    vcx.simulate_keystrokes("backspace enter");
    wait(&h, cx, "the echo", |cx| {
        view.read_with(cx, |v, _| v.shown().lines().any(|l| l.trim() == "type"))
    });
    let has_keys =
        |cx: &mut TestAppContext| h.with(cx, |window, cx| view.read(cx).focus.is_focused(window));
    assert!(has_keys(cx));
    VisualTestContext::from_window(window, cx).simulate_keystrokes("shift-escape");
    assert!(!has_keys(cx));
    VisualTestContext::from_window(window, cx).simulate_keystrokes("alt-f12");
    assert!(has_keys(cx));
}

#[gpui_kit::test]
fn closing_a_busy_tab_asks_and_an_idle_one_does_not(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    let (h, view) = open_terminal(cx, &dir);
    run_long(&h, &view, cx);
    let shell = h.shell.clone();
    let close = |cx: &mut TestAppContext| {
        h.with(cx, |window, cx| {
            shell.update(cx, |s, cx| s.close(0, window, cx))
        });
        h.settle(cx);
        h.frame(cx);
    };
    close(cx);
    assert!(dialog_open(&h, cx), "asks while a program runs");
    assert!(view.read_with(cx, |v, _| !v.over()));
    h.with(cx, |window, cx| window.close_dialog(cx));
    h.settle(cx);
    // Ctrl+C ends the program: now it closes at once.
    view.read_with(cx, |v, _| v.session().unwrap().type_bytes(vec![3]));
    wait(&h, cx, "the program to end", |cx| {
        view.read_with(cx, |v, _| v.running().is_empty())
    });
    close(cx);
    assert!(!dialog_open(&h, cx));
    assert!(h.tab(cx, 0).read_with(cx, |t, _| t.root().is_none()));
}

/// The window's own close button: "Close anyway" closes the window, which saves the session (that
/// reads the shell, so it must not happen while the shell is being changed).
#[gpui_kit::test]
fn closing_a_busy_window_asks_and_then_closes(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    let (h, view) = open_terminal(cx, &dir);
    run_long(&h, &view, cx);
    let closed = gpui_kit::VisualTestContext::from_window(h.handle, cx).simulate_close();
    assert!(!closed, "asks first");
    h.settle(cx);
    assert!(dialog_open(&h, cx));
    h.with(cx, |window, cx| window.click("ask-ok", cx));
    cx.run_until_parked();
    assert!(cx.windows().is_empty());
}

#[gpui_kit::test]
fn updating_the_app_names_what_is_still_running(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    let (h, view) = open_terminal(cx, &dir);
    let body = |cx: &mut TestAppContext| {
        h.tab(cx, 0)
            .update(cx, |t, cx| t.self_update_body("9.9.9", cx))
    };
    assert!(!body(cx).contains("Still running"));
    run_long(&h, &view, cx);
    let named = body(cx);
    assert!(
        named.contains("9.9.9") && named.contains("Updating ends it"),
        "{named}"
    );
}

#[gpui_kit::test]
fn exit_closes_the_panel_and_a_failure_stays(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    let (h, view) = open_terminal(cx, &dir);
    let tab = h.tab(cx, 0);
    let shown = |cx: &mut TestAppContext| tab.read_with(cx, |t, _| t.terminal_shown());
    // `exit` passes on the last command's code, which is no failure of the shell.
    say(&view, cx, "exit 3");
    wait(&h, cx, "the panel to go", |cx| !shown(cx));
    // This "shell" ends with an error of its own, with nothing typed.
    use_shell(cx, failing_shell());
    toggle(&h, cx);
    let view = tab.read_with(cx, |t, _| t.terminal_view()).unwrap();
    wait(&h, cx, "the end", |cx| view.read_with(cx, |v, _| v.over()));
    assert!(shown(cx));
    // "Start again" in the header.
    use_shell(cx, plain_shell());
    h.with(cx, |window, cx| window.click("terminal-start", cx));
    h.settle(cx);
    h.frame(cx);
    let again = tab.read_with(cx, |t, _| t.terminal_view()).unwrap();
    assert_ne!(again.entity_id(), view.entity_id());
    wait(&h, cx, "the new shell", |cx| {
        again.read_with(cx, |v, _| !v.shown().is_empty())
    });
    say(&again, cx, "exit");
    wait(&h, cx, "the panel to go again", |cx| !shown(cx));
}

/// Several lines on the clipboard are asked about where the shell would run them at once.
#[gpui_kit::test]
fn pasting_lines_that_would_run_asks_first(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    let (h, view) = open_terminal(cx, &dir);
    let paste = |cx: &mut TestAppContext, text: &str| {
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text.to_string()));
        view.update(cx, |v, cx| v.paste(cx));
        h.settle(cx);
        h.frame(cx);
    };
    paste(cx, "echo one-line");
    assert!(!dialog_open(&h, cx));
    wait(&h, cx, "the pasted text", |cx| {
        shows(&view, cx, "echo one-line")
    });
    paste(cx, "echo a\necho b\n");
    assert!(dialog_open(&h, cx));
}
