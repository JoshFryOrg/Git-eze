//! UI tests of "Wrap lines" in the diff: what it draws, and that everything that scrolls,
//! selects and finds still lands on the right line.

use std::fmt::Write as _;
use std::time::Instant;

use gpui_kit::test::TestWindowExt;
use gpui_kit::{Entity, ScrollStrategy, TestAppContext};

use super::Tab;
use super::ui_tests::{open_repo, small_repo};
use crate::app::settings::ThemeChoice;
use crate::git::diff::PatchSource;
use crate::git::repo::testutil::git;
use crate::ui::test_harness::Harness;

/// A repository whose `a.txt` has `lines` changed lines, every third one long, and a hunk at
/// each end of it.
fn open_long_diff(cx: &mut TestAppContext, tmp: &std::path::Path, lines: usize) -> Harness {
    let dir = small_repo(tmp, "repo");
    let text = |word: &str| {
        let mut out = format!("{word} first\n");
        for i in 0..20 {
            let _ = writeln!(out, "kept {i}");
        }
        for i in 0..lines {
            let more = if i % 3 == 0 { " and more" } else { "" };
            let _ = writeln!(out, "{word} {i}{}", more.repeat(60));
        }
        out
    };
    std::fs::write(dir.join("a.txt"), text("old")).unwrap();
    git(&dir, &["commit", "-q", "-a", "-m", "long"]);
    std::fs::write(dir.join("a.txt"), text("new")).unwrap();
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let path = "a.txt".to_string();
    h.tab(cx, 0)
        .update(cx, |t, cx| t.open_diff(PatchSource::Unstaged { path }, cx));
    h.settle(cx);
    h
}

fn wrap(h: &Harness, cx: &mut TestAppContext) -> Entity<Tab> {
    h.with(cx, |window, cx| window.click("diff-wrap", cx));
    settle_width(h, cx);
    h.tab(cx, 0)
}

/// The pane's width is told to the tab on the frame after it is drawn.
fn settle_width(h: &Harness, cx: &mut TestAppContext) {
    for _ in 0..3 {
        h.settle(cx);
        h.frame(cx);
    }
}

/// Where row `ix` is on screen, as a share of the pane's height.
fn place(tab: &Entity<Tab>, cx: &mut TestAppContext, ix: usize) -> f32 {
    tab.read_with(cx, |t, _| {
        let list = &t.diff_wrap.list;
        let pane = list.viewport_bounds();
        let row = list.bounds_for_item(ix).expect("the row is drawn");
        (row.origin.y - pane.origin.y) / pane.size.height
    })
}

#[gpui_kit::test]
fn long_lines_wrap_in_both_layouts_and_the_choice_is_remembered(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let h = open_long_diff(cx, tmp.path(), 30);
    let tab = h.tab(cx, 0);
    assert!(!tab.read_with(cx, |t, _| t.diff_wrap.on), "off by default");
    wrap(&h, cx);
    let saved = cx.update(|cx| crate::ui::app_state::settings(cx).diff_wrap);
    assert!(saved);
    for split in [false, true] {
        tab.update(cx, |t, cx| t.set_diff_split(split, cx));
        settle_width(&h, cx);
        // The second hunk: its divider, kept lines, then the first long line.
        let long = tab.read_with(cx, |t, _| {
            let rows = t.diff_rows.as_ref().unwrap();
            (0..rows.lines().count())
                .find(|&i| {
                    rows.row_of((1, i), split).is_some() && {
                        rows.lines().any(|c| c.at == (1, i) && c.text.len() > 400)
                    }
                })
                .and_then(|i| rows.row_of((1, i), split))
                .unwrap()
        });
        tab.update(cx, |t, cx| {
            t.show_diff_row(long, ScrollStrategy::Top);
            cx.notify();
        });
        settle_width(&h, cx);
        let (tall, short) = tab.read_with(cx, |t, _| {
            let height = |ix| t.diff_wrap.list.bounds_for_item(ix).unwrap().size.height;
            (height(long), height(long + 1))
        });
        assert!(
            tall > short * 2.,
            "{tall:?} against {short:?}, split {split}"
        );
    }
}

#[gpui_kit::test]
fn hunks_find_and_the_toggle_land_on_the_right_line(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let h = open_long_diff(cx, tmp.path(), 900);
    let tab = wrap(&h, cx);
    let hunk = tab.read_with(cx, |t, _| t.diff_rows.as_ref().unwrap().hunk_rows(false)[1]);
    tab.update(cx, |t, cx| t.step_hunk(true, cx));
    settle_width(&h, cx);
    assert_eq!(tab.read_with(cx, |t, _| t.diff_top()), hunk);
    let at = place(&tab, cx, hunk);
    assert!(at.abs() < 0.01, "at {at}");

    // Find scrolls a match far below, never measured before, into the pane's middle.
    let at = (1, 1500);
    let row = tab.update(cx, |t, cx| {
        t.scroll_diff_to(at);
        cx.notify();
        let rows = t.diff_rows.as_ref().unwrap();
        rows.row_of(at, false).unwrap()
    });
    settle_width(&h, cx);
    let middle = place(&tab, cx, row);
    assert!((0.2..0.8).contains(&middle), "at {middle}");

    // Off again: the same row stays at the top, in the list of same-height rows.
    let top = tab.read_with(cx, |t, _| t.diff_top());
    h.with(cx, |window, cx| window.click("diff-wrap", cx));
    settle_width(&h, cx);
    assert_eq!(tab.read_with(cx, |t, _| t.diff_top()), top);
}

#[gpui_kit::test]
fn a_selection_is_staged_while_wrapped(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let h = open_long_diff(cx, tmp.path(), 30);
    let tab = wrap(&h, cx);
    // The added first line alone: hunk 0, after its removal.
    h.with(cx, |window, cx| {
        tab.update(cx, |t, cx| {
            t.line_selection = Some(((0, 1), (0, 1)));
            t.stage_selection(window, cx);
        })
    });
    settle_width(&h, cx);
    let staged = git(&tmp.path().join("repo"), &["diff", "--cached", "-U0"]);
    assert!(staged.contains("+new first"), "{staged}");
    assert!(!staged.contains("+new 0"), "{staged}");
}

#[gpui_kit::test]
fn stepping_through_changes_goes_on_from_the_one_on_screen(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    let text = |word: &str| {
        (0..400).fold(String::new(), |mut out, i| {
            let _ = writeln!(out, "{} {i}", if i % 40 == 0 { word } else { "kept" });
            out
        })
    };
    std::fs::write(dir.join("a.txt"), text("old")).unwrap();
    git(&dir, &["commit", "-q", "-a", "-m", "hunks"]);
    std::fs::write(dir.join("a.txt"), text("new")).unwrap();
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let path = "a.txt".to_string();
    let tab = h.tab(cx, 0);
    tab.update(cx, |t, cx| t.open_diff(PatchSource::Unstaged { path }, cx));
    settle_width(&h, cx);
    for wrapped in [false, true] {
        if wrapped {
            wrap(&h, cx);
        }
        let hunks = tab.read_with(cx, |t, _| t.diff_rows.as_ref().unwrap().hunk_rows(false));
        for (forward, ix) in [
            (true, 1),
            (true, 2),
            (true, 3),
            (false, 2),
            (false, 1),
            (false, 0),
        ] {
            tab.update(cx, |t, cx| t.step_hunk(forward, cx));
            settle_width(&h, cx);
            let top = tab.read_with(cx, |t, _| t.diff_top());
            assert_eq!(top, hunks[ix], "wrapped {wrapped}, to change {ix}");
        }
    }
}

/// 20,000 changed lines: turning wrap on and scrolling draw in the time the plain list takes,
/// give or take, because only the rows near the screen are laid out.
#[gpui_kit::test]
fn a_huge_diff_measures_only_what_it_shows(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let h = open_long_diff(cx, tmp.path(), 10_000);
    let tab = h.tab(cx, 0);
    let count = tab.read_with(cx, |t, _| t.diff_rows.as_ref().unwrap().unified.len());
    assert!(count > 20_000);
    let jump = |cx: &mut TestAppContext, name: &str| {
        let started = Instant::now();
        for ix in (0..count).step_by(count / 40) {
            tab.update(cx, |t, cx| {
                t.show_diff_row(ix, ScrollStrategy::Top);
                cx.notify();
            });
            h.frame(cx);
        }
        println!("{name}: {:?} a frame", started.elapsed() / 41);
    };
    jump(cx, "plain");
    let started = Instant::now();
    wrap(&h, cx);
    println!("turning it on: {:?}", started.elapsed());
    jump(cx, "wrapped");
    let measured = tab.read_with(cx, |t, _| {
        let list = &t.diff_wrap.list;
        assert_eq!(list.item_count(), count);
        (0..count)
            .filter(|&ix| list.bounds_for_item(ix).is_some())
            .count()
    });
    assert!(measured < 500, "{measured} rows were laid out");
}
