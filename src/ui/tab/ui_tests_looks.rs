//! UI tests of 0.1.6's looks: what the commit button says, and what a tab shows about its
//! repository.

use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt;

use super::ui_tests::{label, open_repo, small_repo};
use crate::app::repo_view::Selection;
use crate::app::settings::ThemeChoice;
use crate::git::repo::testutil::git;
use crate::ui::strings as s;

#[gpui_kit::test]
fn the_commit_button_says_what_it_does_and_why_it_cannot(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    for f in ["one.txt", "two.txt"] {
        std::fs::write(dir.join(f), "new\n").unwrap();
    }
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    tab.update(cx, |t, cx| t.select(Selection::WorkingTree, cx));
    h.settle(cx);
    assert_eq!(label(&h, cx, "commit"), s::COMMIT_STAGE_FIRST);
    h.with(cx, |window, cx| window.click("stage-all", cx));
    h.settle(cx);
    assert_eq!(label(&h, cx, "commit"), s::COMMIT_MESSAGE_FIRST);
    h.with(cx, |window, cx| {
        tab.update(cx, |t, cx| {
            let summary = t.commit_box.summary.clone();
            summary.update(cx, |i, cx| i.set_value("two files", window, cx));
        })
    });
    h.settle(cx);
    assert_eq!(label(&h, cx, "commit"), "Commit 2 files");
    h.with(cx, |window, cx| window.click("commit", cx));
    h.settle(cx);
    assert_eq!(git(&dir, &["log", "-1", "--format=%s"]), "two files\n");
    tab.update(cx, |t, cx| t.select(Selection::WorkingTree, cx));
    h.settle(cx);
    assert_eq!(label(&h, cx, "commit"), s::COMMIT_NOTHING);
    // Amending needs nothing staged.
    h.with(cx, |window, cx| {
        tab.update(cx, |t, cx| t.set_amend(true, window, cx))
    });
    h.settle(cx);
    assert_eq!(label(&h, cx, "commit"), s::AMEND_BTN);
}

#[gpui_kit::test]
fn a_tab_marks_uncommitted_changes_and_a_paused_merge(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    git(&dir, &["checkout", "-q", "-b", "other"]);
    std::fs::write(dir.join("a.txt"), "theirs\n").unwrap();
    git(&dir, &["commit", "-q", "-a", "-m", "theirs"]);
    git(&dir, &["checkout", "-q", "main"]);
    std::fs::write(dir.join("a.txt"), "ours\n").unwrap();
    git(&dir, &["commit", "-q", "-a", "-m", "ours"]);
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    let mark = |cx: &mut TestAppContext| tab.read_with(cx, |t, _| t.tab_mark());
    assert_eq!((mark(cx).paused, mark(cx).changed), (None, 0));

    std::fs::write(dir.join("new.txt"), "n\n").unwrap();
    tab.update(cx, |t, cx| t.refresh(cx));
    h.settle(cx);
    assert_eq!((mark(cx).paused, mark(cx).changed), (None, 1));

    let repo = crate::git::repo::testutil::user_repo(&dir);
    use crate::git::{Mode, Wait};
    let merge = repo.git.run_async(["merge", "other"], Mode::User).wait();
    assert!(merge.is_err(), "it conflicts");
    tab.update(cx, |t, cx| t.refresh(cx));
    h.settle(cx);
    assert_eq!(mark(cx).paused, Some(s::IN_PROGRESS_MERGE.get()));
}

/// A long branch name beside a pull request badge keeps its first letters at every column width
/// (maintainer, 2026-12-23: it was cut to ".."), and the badge stays whole at the default one.
#[gpui_kit::test]
fn a_long_branch_name_beside_a_badge_keeps_its_first_letters(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    let name = "dependabot/cargo/develop/cargo-fa1b2deda9";
    git(&dir, &["checkout", "-q", "-b", name]);
    git(&dir, &["commit", "-q", "--allow-empty", "-m", "bump"]);
    git(&dir, &["checkout", "-q", "-"]);
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    tab.update(cx, |t, cx| {
        let st = t.repo.as_mut().unwrap();
        st.github.prs = vec![crate::forge::ChangeRequest {
            number: 31,
            head_branch: name.into(),
            checks_state: crate::forge::CheckState::Pass,
            ..Default::default()
        }];
        cx.notify();
    });
    for width in [170., 130., 100.] {
        cx.update(|cx| {
            crate::ui::app_state::update_settings(cx, |s| {
                s.layout.refs_width = width;
                let l = s.layout.clone();
                s.update_repo(&dir, |p| p.columns = Some(l.columns()));
            })
        });
        h.settle(cx);
        h.frame(cx);
        let mut window = gpui_kit::VisualTestContext::from_window(h.handle, cx);
        let text = window
            .debug_bounds("label-dependabot/cargo/develop/cargo-fa1b2deda9")
            .expect("the label is drawn");
        let wide = f32::from(text.size.width);
        assert!(wide >= 29., "at {width} the name has {wide}");
        if width == 170. {
            assert!(wide >= 55., "the spare room is used: {wide}");
            let badge = window.debug_bounds("pr-badge-31").expect("the badge");
            // The name starts after the cell's and the chip's padding and the chip's border.
            let cell_end = f32::from(text.left()) - 13. + width;
            assert!(f32::from(badge.right()) <= cell_end, "the badge is whole");
        }
    }
}

/// A label's marks (this computer, the remote) stay inside the column at every width it can have
/// (maintainer, 2026-12-26: they disappeared in a narrow one), and a narrower saved width is raised.
#[gpui_kit::test]
fn a_labels_marks_stay_in_a_narrow_column(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    let bare = tmp.path().join("origin.git");
    git(&dir, &["init", "-q", "--bare", bare.to_str().unwrap()]);
    git(&dir, &["remote", "add", "origin", bare.to_str().unwrap()]);
    let long = "fix/a-long-branch-name";
    git(&dir, &["checkout", "-q", "-b", long]);
    git(&dir, &["commit", "-q", "--allow-empty", "-m", "fix"]);
    git(&dir, &["push", "-q", "-u", "origin", long]);
    git(&dir, &["checkout", "-q", "-b", "develop"]);
    git(&dir, &["commit", "-q", "--allow-empty", "-m", "next"]);
    git(&dir, &["push", "-q", "-u", "origin", "develop"]);
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    for width in [170., 130., 110., 100., 60.] {
        cx.update(|cx| {
            crate::ui::app_state::update_settings(cx, |s| {
                s.layout.refs_width = width;
                let l = s.layout.clone();
                s.update_repo(&dir, |p| p.columns = Some(l.columns()));
            })
        });
        h.settle(cx);
        h.frame(cx);
        let drawn = tab.read_with(cx, |t, cx| t.layout_prefs(cx).refs_width);
        assert_eq!(drawn, width.max(crate::ui::layout::REFS_MIN));
        let mut window = gpui_kit::VisualTestContext::from_window(h.handle, cx);
        let cell = window.debug_bounds("refs-cell-1").expect("the cell");
        for name in ["label-develop", "label-fix/a-long-branch-name"] {
            let text = window.debug_bounds(name).expect("the name");
            let marks = window
                .debug_bounds(match name {
                    "label-develop" => "marks-develop",
                    _ => "marks-fix/a-long-branch-name",
                })
                .expect("the marks are drawn");
            assert!(f32::from(marks.size.width) >= 26., "at {width}: {marks:?}");
            assert!(marks.right() <= cell.right(), "{name} at {width}");
            assert!(text.right() <= marks.left(), "{name} at {width}");
            assert!(f32::from(text.size.width) >= 29., "{name} at {width}");
        }
    }
}

/// Fourteen branches side by side: the graph column stops at ten lanes by itself, and dragging its
/// splitter, or a double-click on it, shows the rest (maintainer, 2026-12-24).
#[gpui_kit::test]
fn the_graph_column_can_be_dragged_to_show_every_lane(cx: &mut TestAppContext) {
    use gpui_kit::test::TestEventExt;
    use gpui_kit::{MouseButton, point};

    use crate::ui::layout::{GRAPH_AUTO_MAX, GraphMode};
    use crate::ui::zoom::px;
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    for n in 0..14 {
        git(&dir, &["checkout", "-q", "-b", &format!("b{n}"), "main"]);
        // Each its own message: the same commit made in the same second is one commit.
        git(
            &dir,
            &["commit", "-q", "--allow-empty", "-m", &format!("work {n}")],
        );
    }
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    h.frame(cx);
    let tab = h.tab(cx, 0);
    let drawn = |cx: &mut TestAppContext| tab.read_with(cx, |t, _| (t.graph_width, t.graph_mode));
    let all = tab.read_with(cx, |t, _| t.graph_lanes_width);
    assert!(all > GRAPH_AUTO_MAX, "more than ten lanes: {all}");
    assert_eq!(drawn(cx), (GRAPH_AUTO_MAX, GraphMode::Clipped));

    let drag = |by: f32, cx: &mut TestAppContext| {
        let from = gpui_kit::VisualTestContext::from_window(h.handle, cx)
            .debug_bounds("splitter-Column(Graph)")
            .expect("the splitter is drawn")
            .center();
        let left = Some(MouseButton::Left);
        h.with(cx, |w, cx| {
            w.pointer_move(from, None, cx);
            w.pointer_down(from, MouseButton::Left, cx);
            w.pointer_move(from + point(px(by / 2.), px(0.)), left, cx);
        });
        h.settle(cx);
        let to = from + point(px(by), px(0.));
        h.with(cx, |w, cx| {
            w.pointer_move(to, left, cx);
            w.pointer_up(to, MouseButton::Left, cx);
        });
        h.settle(cx);
        h.frame(cx);
    };
    drag(20., cx);
    assert_eq!(drawn(cx), (GRAPH_AUTO_MAX + 20., GraphMode::Clipped));
    drag(all - GRAPH_AUTO_MAX - 20., cx);
    assert_eq!(drawn(cx), (all, GraphMode::Full { margin: 0. }));

    drag(-60., cx);
    assert_eq!(drawn(cx), (all - 60., GraphMode::Clipped));
    h.with(cx, |window, cx| {
        let graph = crate::app::settings::GraphColumn::Graph;
        tab.update(cx, |t, cx| t.auto_fit(graph, window, cx))
    });
    h.settle(cx);
    h.frame(cx);
    assert_eq!(drawn(cx), (all, GraphMode::Full { margin: 0. }));
}

/// The left panel's rows end where its scrollbar starts, at any zoom (maintainer, 2026-12-30: the
/// bar covered the icons at the end of each row).
#[gpui_kit::test]
fn the_left_panels_rows_are_clear_of_its_scrollbar(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    let head = git(&dir, &["rev-parse", "HEAD"]);
    let packed: String = (0..80)
        .map(|i| format!("{} refs/heads/many/branch-{i:02}\n", head.trim()))
        .collect();
    std::fs::write(dir.join(".git/packed-refs"), packed).unwrap();
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    // Zoomed in, the window is narrow enough to fold the panel: open it over the graph.
    h.tab(cx, 0).update(cx, |t, _| t.sidebar_peek = true);
    for percent in [100, 200, 50] {
        cx.update(|cx| crate::ui::app_state::update_settings(cx, |s| s.ui_scale = percent));
        h.settle(cx);
        h.frame(cx);
        let mut window = gpui_kit::VisualTestContext::from_window(h.handle, cx);
        let panel = window.debug_bounds("sidebar").expect("the panel");
        let row = window.debug_bounds("side-item-2").expect("a row");
        let free = f32::from(panel.right() - row.right());
        assert!(
            free >= crate::ui::layout::SCROLLBAR_W,
            "{free} px for the scrollbar at {percent}%"
        );
    }
}

/// From a worktree, the main folder is a home mark on its branch's label, never a worktree of its
/// own, and a double-click on that label goes back to it (maintainer, 2026-12-30).
#[gpui_kit::test]
fn a_double_click_on_the_home_label_goes_back_to_the_main_folder(cx: &mut TestAppContext) {
    use gpui_kit::{Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent};
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    git(&dir, &["worktree", "add", "-q", "-b", "side", "../side"]);
    let side = git(&tmp.path().join("side"), &["rev-parse", "--show-toplevel"]);
    let h = open_repo(cx, side.trim().as_ref(), ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    let root = |cx: &mut TestAppContext| tab.read_with(cx, |t, _| t.root().unwrap());
    assert!(crate::git::worktree::same_path(
        &root(cx),
        side.trim().as_ref()
    ));
    tab.update(cx, |t, cx| {
        t.hovered_refs = Some(1);
        cx.notify();
    });
    h.settle(cx);
    h.frame(cx);
    let mut window = gpui_kit::VisualTestContext::from_window(h.handle, cx);
    assert!(
        window.debug_bounds("label-repo").is_none(),
        "no entry of its own"
    );
    let position = window
        .debug_bounds("label-main")
        .expect("main's label")
        .center();
    let (button, modifiers) = (MouseButton::Left, Modifiers::default());
    window.simulate_event(MouseMoveEvent {
        position,
        pressed_button: None,
        modifiers,
    });
    for click_count in [1, 2] {
        window.simulate_event(MouseDownEvent {
            button,
            position,
            modifiers,
            click_count,
            first_mouse: false,
        });
        window.simulate_event(MouseUpEvent {
            button,
            position,
            modifiers,
            click_count,
        });
    }
    h.settle(cx);
    assert!(
        crate::git::worktree::same_path(&root(cx), &dir),
        "{:?}",
        root(cx)
    );
}

/// Moving down a commit's stacked labels lights the one under the pointer and only that one
/// (maintainer, 2026-12-30: the first stayed lit, so it was unclear which a double-click opens).
#[gpui_kit::test]
fn moving_down_the_stacked_labels_repaints_the_highlight(cx: &mut TestAppContext) {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui_kit::{Modifiers, VisualTestContext};
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    for name in ["one", "two", "three"] {
        git(&dir, &["branch", name]);
    }
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    let move_to = |cx: &mut TestAppContext, name: &'static str| {
        let mut window = VisualTestContext::from_window(h.handle, cx);
        let at = window.debug_bounds(name).expect(name).center();
        window.simulate_mouse_move(at, None, Modifiers::default());
        h.settle(cx);
    };
    move_to(cx, "refs-cell-1");
    move_to(cx, "label-one");
    assert_eq!(tab.read_with(cx, |t, _| t.hovered_refs), Some(1));
    // The highlight is drawn by a repaint of the tab, which only a change of hover asks for.
    let repaints = Rc::new(Cell::new(0));
    let seen = repaints.clone();
    let _watch = cx.update(|cx| cx.observe(&tab, move |_, _| seen.set(seen.get() + 1)));
    for name in ["label-two", "label-three", "label-one"] {
        repaints.set(0);
        move_to(cx, name);
        assert!(repaints.get() > 0, "{name} is not lit");
        assert_eq!(tab.read_with(cx, |t, _| t.hovered_refs), Some(1));
    }
}
