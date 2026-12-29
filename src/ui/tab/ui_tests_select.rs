//! UI tests of picking text freely in the diff and the commit message, with a person's presses and
//! drags, and of the last line staying clear of the sideways scrollbar (maintainer, 2026-12-28).

use gpui_kit::{
    Entity, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    ScrollStrategy, TestAppContext, VisualTestContext, point,
};

use super::Tab;
use super::ui_tests::{open_repo, small_repo};
use crate::app::settings::ThemeChoice;
use crate::git::diff::PatchSource;
use crate::git::repo::testutil::git;
use crate::ui::test_harness::Harness;

const OLD: &str = "first line\nlet price = 1;\nlast line\n";
const NEW: &str = "first line\n\tlet cost = 2;\nlast line\n";

fn open_diff(cx: &mut TestAppContext, tmp: &std::path::Path, old: &str, new: &str) -> Harness {
    let dir = small_repo(tmp, "repo");
    std::fs::write(dir.join("a.txt"), old).unwrap();
    git(&dir, &["commit", "-q", "-a", "-m", "old"]);
    std::fs::write(dir.join("a.txt"), new).unwrap();
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let path = "a.txt".to_string();
    h.tab(cx, 0)
        .update(cx, |t, cx| t.open_diff(PatchSource::Unstaged { path }, cx));
    h.settle(cx);
    h.frame(cx);
    h
}

/// The gap before character `n` of the text drawn in `cell`.
fn gap(h: &Harness, cx: &mut TestAppContext, cell: &'static str, n: usize) -> Point<Pixels> {
    let tab = h.tab(cx, 0);
    let ch = h.with(cx, |w, cx| tab.read(cx).metrics(1, 1, w, cx).ch);
    let b = VisualTestContext::from_window(h.handle, cx)
        .debug_bounds(cell)
        .unwrap_or_else(|| panic!("{cell} is drawn"));
    point(b.left() + ch * n as f32, b.center().y)
}

fn press(h: &Harness, cx: &mut TestAppContext, at: Point<Pixels>, clicks: usize) {
    let mut w = VisualTestContext::from_window(h.handle, cx);
    w.simulate_event(MouseMoveEvent {
        position: at,
        pressed_button: None,
        modifiers: Modifiers::default(),
    });
    w.simulate_event(MouseDownEvent {
        button: MouseButton::Left,
        position: at,
        modifiers: Modifiers::default(),
        click_count: clicks,
        first_mouse: false,
    });
    h.frame(cx);
}

fn drag_to(h: &Harness, cx: &mut TestAppContext, at: Point<Pixels>) {
    VisualTestContext::from_window(h.handle, cx).simulate_event(MouseMoveEvent {
        position: at,
        pressed_button: Some(MouseButton::Left),
        modifiers: Modifiers::default(),
    });
    h.frame(cx);
}

fn release(h: &Harness, cx: &mut TestAppContext, at: Point<Pixels>, clicks: usize) {
    VisualTestContext::from_window(h.handle, cx).simulate_event(MouseUpEvent {
        button: MouseButton::Left,
        position: at,
        modifiers: Modifiers::default(),
        click_count: clicks,
    });
    h.frame(cx);
}

fn copied(tab: &Entity<Tab>, cx: &mut TestAppContext) -> String {
    tab.update(cx, |t, cx| t.copy_diff_lines(cx));
    cx.read_from_clipboard()
        .and_then(|c| c.text())
        .unwrap_or_default()
}

#[gpui_kit::test]
fn text_is_picked_from_any_character_to_any_other(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let h = open_diff(cx, tmp.path(), OLD, NEW);
    let tab = h.tab(cx, 0);
    // Within one line: "price" of the removed line.
    let (from, to) = (
        gap(&h, cx, "diff-text-0-1", 4),
        gap(&h, cx, "diff-text-0-1", 9),
    );
    press(&h, cx, from, 1);
    drag_to(&h, cx, to);
    release(&h, cx, to, 1);
    assert_eq!(copied(&tab, cx), "price");
    // The button up: moving picks nothing more.
    let on = gap(&h, cx, "diff-text-0-0", 0);
    VisualTestContext::from_window(h.handle, cx).simulate_mouse_move(
        on,
        None,
        Modifiers::default(),
    );
    assert_eq!(copied(&tab, cx), "price");
    // Up across lines, the tab copied as a tab.
    let (from, to) = (
        gap(&h, cx, "diff-text-0-3", 4),
        gap(&h, cx, "diff-text-0-1", 10),
    );
    press(&h, cx, from, 1);
    drag_to(&h, cx, to);
    release(&h, cx, to, 1);
    assert_eq!(copied(&tab, cx), "= 1;\n\tlet cost = 2;\nlast");
    let lines = tab.read_with(cx, |t, _| t.selected_lines());
    assert_eq!(lines, [(0, 1), (0, 2), (0, 3)], "staging has its lines");
    // Twice takes the word, three times the line.
    let word = gap(&h, cx, "diff-text-0-2", 9);
    press(&h, cx, word, 2);
    release(&h, cx, word, 2);
    assert_eq!(copied(&tab, cx), "cost");
    press(&h, cx, word, 3);
    release(&h, cx, word, 3);
    assert_eq!(copied(&tab, cx), "\tlet cost = 2;");
    // A plain click still picks its line, whole.
    press(&h, cx, from, 1);
    release(&h, cx, from, 1);
    assert_eq!(copied(&tab, cx), "last line\n");
}

#[gpui_kit::test]
fn a_split_half_copies_its_own_side_only(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let h = open_diff(cx, tmp.path(), OLD, NEW);
    let tab = h.tab(cx, 0);
    tab.update(cx, |t, cx| t.set_diff_split(true, cx));
    h.settle(cx);
    let (from, to) = (
        gap(&h, cx, "diff-half-1-0", 6),
        gap(&h, cx, "diff-half-1-3", 4),
    );
    press(&h, cx, from, 1);
    drag_to(&h, cx, to);
    release(&h, cx, to, 1);
    assert_eq!(copied(&tab, cx), "line\n\tlet cost = 2;\nlast");
    // Nor is the other half's removed line staged with it.
    let lines = tab.read_with(cx, |t, _| t.selected_lines());
    assert_eq!(lines, [(0, 0), (0, 2), (0, 3)]);
}

/// The line numbers of a split half stay put while its text slides sideways: a press on them takes
/// the whole line however far the text has gone, and one beside them still picks text.
#[gpui_kit::test]
fn the_numbers_take_a_line_when_a_split_half_is_scrolled(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let new = format!("first line\n{}\nlast line\n", "wide ".repeat(80));
    let h = open_diff(cx, tmp.path(), OLD, &new);
    let tab = h.tab(cx, 0);
    tab.update(cx, |t, cx| t.set_diff_split(true, cx));
    h.settle(cx);
    let still = gap(&h, cx, "diff-half-1-2", 0);
    let slid = Pixels::from(200.0_f32);
    tab.update(cx, |t, cx| {
        let handle = t.diff_scroll.0.borrow().base_handle.clone();
        handle.set_offset(point(-slid, handle.offset().y));
        cx.notify();
    });
    h.frame(cx);
    let moved = gap(&h, cx, "diff-half-1-2", 0);
    assert_eq!(moved.x, still.x - slid, "the text slid");
    let ch = gap(&h, cx, "diff-half-1-2", 1).x - moved.x;
    let number = point(still.x - ch * 3., still.y);
    press(&h, cx, number, 1);
    release(&h, cx, number, 1);
    tab.read_with(cx, |t, _| {
        assert_eq!(t.text_pick, None, "no text is picked");
        assert_eq!(t.line_selection, Some(((0, 2), (0, 2))));
    });
    let beside = point(still.x + ch, still.y);
    press(&h, cx, beside, 1);
    release(&h, cx, beside, 1);
    assert!(tab.read_with(cx, |t, _| t.text_pick.is_some()), "text is");
}

/// Text picked in one layout cannot be shown in the other, so switching lets go of it: nothing
/// unseen is copied or staged. A line that was only clicked stays selected.
#[gpui_kit::test]
fn switching_the_layout_lets_go_of_picked_text(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let h = open_diff(cx, tmp.path(), OLD, NEW);
    let tab = h.tab(cx, 0);
    for (split, first, last) in [
        (false, "diff-text-0-1", "diff-text-0-3"),
        (true, "diff-half-1-0", "diff-half-1-3"),
    ] {
        tab.update(cx, |t, cx| t.set_diff_split(split, cx));
        h.settle(cx);
        let (from, to) = (gap(&h, cx, first, 2), gap(&h, cx, last, 4));
        press(&h, cx, from, 1);
        drag_to(&h, cx, to);
        release(&h, cx, to, 1);
        // The layout it is in already changes nothing.
        tab.update(cx, |t, cx| t.set_diff_split(split, cx));
        assert!(!tab.read_with(cx, |t, _| t.selected_lines()).is_empty());
        tab.update(cx, |t, cx| t.set_diff_split(!split, cx));
        h.settle(cx);
        tab.read_with(cx, |t, _| {
            assert_eq!(t.text_pick, None);
            assert_eq!(t.selected_lines(), [], "nothing unseen to stage");
        });
        // A click, with nothing picked.
        tab.update(cx, |t, cx| t.set_diff_split(split, cx));
        h.settle(cx);
        press(&h, cx, to, 1);
        release(&h, cx, to, 1);
        tab.update(cx, |t, cx| t.set_diff_split(!split, cx));
        assert_eq!(tab.read_with(cx, |t, _| t.selected_lines()), [(0, 3)]);
    }
}

/// A box in the diff is a character like any other: at the start of a line, or all there is of it.
#[gpui_kit::test]
fn a_pick_in_the_diff_starts_on_a_boxed_character(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let new = "first line\n\u{200b}tea\n\u{200b}\nlast line\n";
    let h = open_diff(cx, tmp.path(), OLD, new);
    let tab = h.tab(cx, 0);
    for (cell, all) in [
        ("diff-text-0-2", "\u{200b}tea"),
        ("diff-text-0-3", "\u{200b}"),
    ] {
        let from = gap(&h, cx, cell, 0);
        let from = point(from.x + Pixels::from(6.0_f32), from.y);
        let to = point(from.x + Pixels::from(200.0_f32), from.y);
        press(&h, cx, from, 1);
        drag_to(&h, cx, to);
        release(&h, cx, to, 1);
        assert_eq!(copied(&tab, cx), all, "{cell}");
    }
}

/// A line drawn with a boxed character is selectable like any other, and the character itself is
/// copied, not the box's label.
#[gpui_kit::test]
fn a_conflict_line_with_a_boxed_character_is_selectable(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    let commit = |text: &str| {
        std::fs::write(dir.join("a.txt"), text).unwrap();
        git(&dir, &["commit", "-q", "-am", "edit"]);
    };
    git(&dir, &["checkout", "-q", "-b", "feature"]);
    commit("theirs\n");
    git(&dir, &["checkout", "-q", "main"]);
    commit("our\u{200b}words here\n");
    std::process::Command::new("git")
        .env(crate::git::runner::CEILING, crate::git::runner::ceiling())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(&dir)
        .args(["-c", "user.name=T", "-c", "user.email=t@e"])
        .args(["merge", "feature"])
        .output()
        .unwrap();
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    h.with(cx, |window, cx| {
        tab.update(cx, |t, cx| t.open_conflict("a.txt".into(), window, cx))
    });
    h.settle(cx);
    h.frame(cx);
    let b = VisualTestContext::from_window(h.handle, cx)
        .debug_bounds("card-ours-0-u0")
        .expect("the current version is drawn");
    let from = point(b.left(), b.center().y);
    let to = point(b.right(), b.center().y);
    press(&h, cx, from, 1);
    drag_to(&h, cx, to);
    release(&h, cx, to, 1);
    let text = h.with(cx, |w, cx| {
        gpui_kit::base::TextSelection::selected_text(w, cx)
    });
    assert_eq!(text, "our\u{200b}words here");
}

/// The last line of a long, wide diff ends above the sideways scrollbar, and dragging past the
/// bottom scrolls on, picking as it goes.
#[gpui_kit::test]
fn the_last_line_is_clear_of_the_scrollbar_and_a_drag_scrolls(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let new: String = (0..200)
        .map(|i| format!("{i} {}\n", "wide ".repeat(80)))
        .collect();
    let h = open_diff(cx, tmp.path(), OLD, &new);
    let tab = h.tab(cx, 0);
    let from = gap(&h, cx, "diff-text-0-5", 0);
    press(&h, cx, from, 1);
    let below = point(from.x, h.with(cx, |w, _| w.viewport_size().height));
    drag_to(&h, cx, below);
    for _ in 0..300 {
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(40));
        h.settle(cx);
    }
    release(&h, cx, below, 1);
    let end = tab.read_with(cx, |t, _| t.text_pick.expect("picked").head.line);
    assert_eq!(end, (0, 202), "the drag reached the last line");

    tab.update(cx, |t, cx| {
        let last = t.diff_rows.as_ref().unwrap().count(false) - 1;
        t.show_diff_row(last, ScrollStrategy::Top);
        cx.notify();
    });
    h.settle(cx);
    let row = VisualTestContext::from_window(h.handle, cx)
        .debug_bounds("diff-text-0-202")
        .expect("the last line is drawn");
    let bottom = h.with(cx, |w, _| w.viewport_size().height);
    let strip = f32::from(bottom - row.bottom());
    assert!(strip >= 12., "{strip} between the last line and the edge");
}

/// The commit message is picked like any text, its links still open, and a plain click edits it.
#[gpui_kit::test]
fn a_commit_message_is_selectable_and_its_links_open(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    git(
        &dir,
        &[
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "https://example.com/a and words",
        ],
    );
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    tab.update(cx, |t, cx| t.select(super::Selection::Commit(0), cx));
    h.settle(cx);
    let b = VisualTestContext::from_window(h.handle, cx)
        .debug_bounds("commit-message")
        .expect("the message is drawn");
    let (from, to) = (
        point(
            b.left() + b.size.width * 0.01,
            b.top() + b.size.height * 0.25,
        ),
        point(b.right(), b.bottom() - b.size.height * 0.1),
    );
    press(&h, cx, from, 1);
    release(&h, cx, from, 1);
    assert_eq!(cx.opened_url().as_deref(), Some("https://example.com/a"));
    h.settle(cx);
    let editing = |cx: &mut TestAppContext| tab.read_with(cx, |t, _| t.message_edit().is_some());
    assert!(!editing(cx), "following a link is not editing");
    press(&h, cx, from, 1);
    drag_to(&h, cx, to);
    release(&h, cx, to, 1);
    let text = h.with(cx, |w, cx| {
        gpui_kit::base::TextSelection::selected_text(w, cx)
    });
    assert!(text.ends_with("and words"), "{text:?}");
    h.settle(cx);
    assert!(!editing(cx), "picking text is not editing");
    // A plain click on the words, on the second line, opens the message for editing.
    let words = point(
        b.left() + b.size.width * 0.05,
        b.top() + b.size.height * 0.75,
    );
    press(&h, cx, words, 1);
    release(&h, cx, words, 1);
    h.settle(cx);
    assert!(editing(cx));
}
