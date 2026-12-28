//! UI integration tests for dragging tabs, with the presses, moves and releases a person makes:
//! along the tab bar, out into a window of its own, onto another window's tab bar, and let go
//! with Escape.

use gpui_kit::{
    AnyWindowHandle, AppContext as _, Entity, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, PlatformInput, Point, TestAppContext, point, px,
};

use super::Shell;
use crate::app::session::{self, WindowSession};
use crate::app::settings::ThemeChoice;
use crate::ui::app_state;
use crate::ui::tab::ui_tests::small_repo;
use crate::ui::test_harness::{Harness, open};

/// One of the test's windows.
#[derive(Clone)]
struct Win {
    handle: AnyWindowHandle,
    shell: Entity<Shell>,
}

fn windows(cx: &mut TestAppContext) -> Vec<Win> {
    cx.update(|cx| {
        app_state::shells(cx)
            .into_iter()
            .filter_map(|(handle, shell)| {
                let shell = shell.upgrade()?;
                Some(Win { handle, shell })
            })
            .collect()
    })
}

fn titles(w: &Win, cx: &mut TestAppContext) -> Vec<String> {
    cx.update(|cx| {
        let list = w.shell.read(cx).tab_list(cx);
        list.into_iter().map(|(_, _, title)| title).collect()
    })
}

fn draw(cx: &mut TestAppContext) {
    cx.run_until_parked();
    for w in windows(cx) {
        let _ = cx.update_window(w.handle, |_, window, cx| {
            gpui_kit::test::TestWindowExt::render_frame(window, cx)
        });
    }
}

fn send(w: &Win, event: PlatformInput, cx: &mut TestAppContext) {
    let _ = cx.update_window(w.handle, |_, window, cx| {
        window.dispatch_event(event, cx);
    });
    draw(cx);
}

/// Where the tab at `ix` is drawn, in its window.
fn middle(w: &Win, ix: usize, cx: &mut TestAppContext) -> Point<Pixels> {
    cx.update(|cx| w.shell.read(cx).drawn.borrow().tabs[ix].center())
}

/// `at` of the window `of`, as the window `from` measures it.
fn seen_from(from: &Win, of: &Win, at: Point<Pixels>, cx: &mut TestAppContext) -> Point<Pixels> {
    let mut origin = |w: &Win| {
        cx.update_window(w.handle, |_, window, _| window.bounds().origin)
            .unwrap()
    };
    let (o, f) = (origin(of), origin(from));
    point(o.x + at.x - f.x, o.y + at.y - f.y)
}

fn press(w: &Win, at: Point<Pixels>, cx: &mut TestAppContext) {
    let down = MouseDownEvent {
        button: MouseButton::Left,
        position: at,
        click_count: 1,
        ..Default::default()
    };
    send(w, PlatformInput::MouseDown(down), cx);
}

fn drag(w: &Win, at: Point<Pixels>, cx: &mut TestAppContext) {
    let moved = MouseMoveEvent {
        position: at,
        pressed_button: Some(MouseButton::Left),
        ..Default::default()
    };
    send(w, PlatformInput::MouseMove(moved), cx);
}

fn release(w: &Win, at: Point<Pixels>, cx: &mut TestAppContext) {
    let up = MouseUpEvent {
        button: MouseButton::Left,
        position: at,
        click_count: 1,
        ..Default::default()
    };
    send(w, PlatformInput::MouseUp(up), cx);
}

/// Picks up the tab at `ix` and moves it a little, as every drag starts.
fn pick_up(w: &Win, ix: usize, cx: &mut TestAppContext) -> Point<Pixels> {
    let at = middle(w, ix, cx);
    press(w, at, cx);
    drag(w, at + point(px(4.), px(0.)), cx);
    drag(w, at + point(px(6.), px(0.)), cx);
    at
}

/// A window with the repositories `names` as tabs.
fn start(cx: &mut TestAppContext, tmp: &std::path::Path, names: &[&str]) -> (Harness, Win) {
    let tabs = names.iter().map(|n| small_repo(tmp, n)).collect();
    let h = open(cx, tabs, ThemeChoice::Dark);
    let w = Win {
        handle: h.handle,
        shell: h.shell.clone(),
    };
    draw(cx);
    (h, w)
}

/// Adds a second window, away from the first, with the repository `name`.
fn second(cx: &mut TestAppContext, tmp: &std::path::Path, name: &str, first: &Win) -> Win {
    let tabs = vec![small_repo(tmp, name)];
    cx.update(|cx| {
        app_state::open_window(
            WindowSession {
                tabs,
                bounds: Some(session::Bounds {
                    x: 3000.,
                    y: 900.,
                    width: 1000.,
                    height: 700.,
                }),
                ..Default::default()
            },
            cx,
        )
    });
    draw(cx);
    let all = windows(cx);
    all.into_iter().find(|w| w.handle != first.handle).unwrap()
}

/// Tabs: dragging along the bar makes room at once, and letting go leaves the tab there.
#[gpui_kit::test]
fn a_tab_dragged_along_the_bar_changes_place(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (_h, w) = start(cx, tmp.path(), &["one", "two", "three"]);
    pick_up(&w, 0, cx);
    let past = middle(&w, 1, cx) + point(px(30.), px(0.));
    drag(&w, past, cx);
    assert_eq!(
        titles(&w, cx),
        ["two", "one", "three"],
        "before the release"
    );
    release(&w, past, cx);
    assert_eq!(titles(&w, cx), ["two", "one", "three"]);
    assert_eq!(windows(cx).len(), 1);
}

/// Tabs: let go off the bar, a tab gets its own window with what was typed in it; dragged back
/// onto the first window's bar it joins it, and the window it leaves empty closes.
#[gpui_kit::test]
fn a_tab_goes_out_to_its_own_window_and_back(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (h, w) = start(cx, tmp.path(), &["one", "two"]);
    let tab = h.tab(cx, 1);
    let summary = cx.update(|cx| tab.read(cx).commit_summary_input());
    h.with(cx, |window, cx| {
        summary.update(cx, |i, cx| i.set_value("half a message", window, cx))
    });
    let from = pick_up(&w, 1, cx);
    let out = from + point(px(0.), px(300.));
    drag(&w, out, cx);
    release(&w, out, cx);
    let all = windows(cx);
    assert_eq!(all.len(), 2);
    assert_eq!(titles(&w, cx), ["one"]);
    let new = all.into_iter().find(|n| n.handle != w.handle).unwrap();
    assert_eq!(titles(&new, cx), ["two"]);
    let typed = |w: &Win, ix: usize, cx: &mut TestAppContext| {
        cx.update(|cx| {
            let tab = w.shell.read(cx).tab(ix).unwrap();
            let input = tab.read(cx).commit_summary_input();
            input.read(cx).value().to_string()
        })
    };
    assert_eq!(typed(&new, 0, cx), "half a message");

    // Back, to the left of the tab that stayed.
    pick_up(&new, 0, cx);
    let left = middle(&w, 0, cx) - point(px(20.), px(0.));
    let at = seen_from(&new, &w, left, cx);
    drag(&new, at, cx);
    assert_eq!(cx.update(|cx| w.shell.read(cx).landing), Some(0));
    release(&new, at, cx);
    assert_eq!(titles(&w, cx), ["two", "one"]);
    assert_eq!(typed(&w, 0, cx), "half a message");
    assert_eq!(windows(cx).len(), 1, "the emptied window closed");
    assert_eq!(cx.update(|cx| w.shell.read(cx).landing), None);
}

/// Tabs: a window's only tab joins another window, and Escape lets a held tab go where it was.
#[gpui_kit::test]
fn escape_lets_a_tab_go_and_an_only_tab_can_join_another_window(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (_h, a) = start(cx, tmp.path(), &["one"]);
    let b = second(cx, tmp.path(), "two", &a);
    let over = |cx: &mut TestAppContext| {
        let right = middle(&a, 0, cx) + point(px(40.), px(0.));
        seen_from(&b, &a, right, cx)
    };
    pick_up(&b, 0, cx);
    let at = over(cx);
    drag(&b, at, cx);
    assert_eq!(cx.update(|cx| a.shell.read(cx).landing), Some(1));
    let _ = cx.update_window(b.handle, |_, window, cx| {
        gpui_kit::test::TestWindowExt::press(window, "escape", cx)
    });
    draw(cx);
    assert_eq!(cx.update(|cx| a.shell.read(cx).landing), None);
    release(&b, at, cx);
    assert_eq!(
        (titles(&a, cx), titles(&b, cx)),
        (vec!["one".into()], vec!["two".into()])
    );

    pick_up(&b, 0, cx);
    let at = over(cx);
    drag(&b, at, cx);
    release(&b, at, cx);
    assert_eq!(titles(&a, cx), ["one", "two"]);
    assert_eq!(windows(cx).len(), 1);
}

/// Tabs: a window's only tab let go over that window stays where it is.
#[gpui_kit::test]
fn an_only_tab_let_go_over_its_own_window_stays(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (_h, w) = start(cx, tmp.path(), &["one"]);
    let from = pick_up(&w, 0, cx);
    let down = from + point(px(0.), px(300.));
    drag(&w, down, cx);
    release(&w, down, cx);
    assert_eq!(titles(&w, cx), ["one"]);
    assert_eq!(windows(cx).len(), 1);
}

/// Closes `w` as its close button does.
fn close(w: &Win, cx: &mut TestAppContext) {
    let mut window = gpui_kit::VisualTestContext::from_window(w.handle, cx);
    assert!(window.simulate_close(), "nothing to ask about");
    draw(cx);
}

/// Two windows closed one after the other are both in the saved session; one closed well before
/// the last is not (maintainer, 2026-12-27: the app forgot the windows last open).
#[gpui_kit::test]
fn windows_closed_together_are_all_in_the_session(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (_h, first) = start(cx, tmp.path(), &["one", "two"]);
    let other = second(cx, tmp.path(), "three", &first);
    let gone = second(cx, tmp.path(), "four", &first);
    let gone = if gone.handle == other.handle {
        windows(cx).pop().unwrap()
    } else {
        gone
    };
    let saved = || -> Vec<Vec<String>> {
        let name = |p: &std::path::PathBuf| p.file_name().unwrap().to_string_lossy().into_owned();
        let windows = session::Session::load().windows;
        windows
            .iter()
            .map(|w| w.tabs.iter().map(name).collect())
            .collect()
    };
    close(&gone, cx);
    assert_eq!(saved(), [vec!["one", "two"], vec!["three"]]);
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(60));
    close(&first, cx);
    assert_eq!(saved(), [vec!["three"]]);
    close(&other, cx);
    assert_eq!(saved(), [vec!["one", "two"], vec!["three"]]);
}

/// Quit keeps every window, however long ago another was closed, and a tab whose folder could not
/// open (maintainer, 2026-12-28).
#[gpui_kit::test]
fn quit_keeps_every_window_and_a_tab_that_could_not_open(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (_h, first) = start(cx, tmp.path(), &["one"]);
    let unplugged = tmp.path().join("unplugged");
    let other = {
        let folder = unplugged.clone();
        cx.update(|cx| {
            app_state::open_window(
                WindowSession {
                    tabs: vec![folder],
                    ..Default::default()
                },
                cx,
            )
        });
        draw(cx);
        let all = windows(cx);
        all.into_iter().find(|w| w.handle != first.handle).unwrap()
    };
    assert_eq!(titles(&other, cx), ["unplugged"]);
    std::fs::remove_file(session::Session::file().unwrap()).unwrap();
    cx.dispatch_action(other.handle, crate::ui::keymap::Quit);
    draw(cx);
    let saved = session::Session::load().windows;
    assert_eq!(saved.len(), 2);
    assert_eq!(saved[1].tabs, [unplugged]);
}
