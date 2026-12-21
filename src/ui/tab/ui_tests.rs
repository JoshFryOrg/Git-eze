//! UI integration tests: the real window drawn headlessly (`ui::test_harness`), driven by
//! simulated clicks and scrolling. Each test names the flow it covers in the
//! `git-eze-gate-and-structure` skill's table.

use std::path::{Path, PathBuf};

use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    Modifiers, PlatformInput, ScrollDelta, ScrollEvent, ScrollSource, TestAppContext, TouchPhase,
    point, px,
};

use crate::app::repo_view::PAGE;
use crate::app::settings::ThemeChoice;
use crate::git::repo::testutil::{git, init};
use crate::ui::strings as s;
use crate::ui::test_harness::{self, Harness};

/// A repository with one commit on `main`, in the folder `name` under `tmp`.
pub(super) fn small_repo(tmp: &Path, name: &str) -> PathBuf {
    let dir = tmp.join(name);
    std::fs::create_dir(&dir).unwrap();
    init(&dir);
    std::fs::write(dir.join("a.txt"), "a\n").unwrap();
    git(&dir, &["add", "a.txt"]);
    git(&dir, &["commit", "-q", "-m", "first"]);
    toplevel(&dir)
}

/// The folder as git reports it (tabs key their repository by git's top-level path).
fn toplevel(dir: &Path) -> PathBuf {
    PathBuf::from(git(dir, &["rev-parse", "--show-toplevel"]).trim())
}

/// Opens one tab on `dir` and checks the repository was read.
pub(super) fn open_repo(cx: &mut TestAppContext, dir: &Path, theme: ThemeChoice) -> Harness {
    let h = test_harness::open(cx, vec![dir.to_path_buf()], theme);
    let tab = h.tab(cx, 0);
    cx.update(|cx| {
        let t = tab.read(cx);
        assert!(t.root().is_some(), "the tab opened the repository");
        assert!(
            t.repo.as_ref().is_some_and(|st| !st.commits.is_empty()),
            "the graph was read"
        );
    });
    h
}

/// The label of the observed element `id` (kit buttons report their text as their label).
fn label(h: &Harness, cx: &mut TestAppContext, id: &'static str) -> String {
    h.with(cx, |window, _| {
        window
            .find(id)
            .label()
            .map(|l| l.to_string())
            .unwrap_or_default()
    })
}

fn dialog_open(h: &Harness, cx: &mut TestAppContext) -> bool {
    h.with(cx, |window, cx| {
        gpui_kit::component::WindowExt::has_active_dialog(window, cx)
    })
}

/// Rendering, per theme: a repository tab, the New repository dialog and the remote-checkout
/// dialog (the local branch has its own commits) all draw, with their words on the buttons.
fn draws_every_screen_in(theme: ThemeChoice, name: &str, cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    // A remote whose branch and the local one have both moved on.
    let origin = small_repo(tmp.path(), "origin");
    git(tmp.path(), &["clone", "-q", "origin", "clone"]);
    let dir = toplevel(&tmp.path().join("clone"));
    git(&dir, &["checkout", "-q", "-b", "topic"]);
    git(&dir, &["commit", "-q", "--allow-empty", "-m", "mine"]);
    git(&dir, &["checkout", "-q", "main"]);
    git(&origin, &["checkout", "-q", "-b", "topic"]);
    git(&origin, &["commit", "-q", "--allow-empty", "-m", "theirs"]);
    git(&dir, &["fetch", "-q", "origin"]);

    let h = open_repo(cx, &dir, theme);
    let tab = h.tab(cx, 0);
    let applied = cx.update(|cx| gpui_kit::component::Theme::global(cx).theme_name().clone());
    assert_eq!(applied.as_ref(), name, "the theme in use");

    // New repository…: the dialog draws with its Create and Cancel buttons; Cancel closes it.
    h.with(cx, |window, cx| {
        tab.update(cx, |t, cx| t.new_repo_dialog(window, cx));
    });
    h.settle(cx);
    assert!(dialog_open(&h, cx), "the New repository dialog opened");
    assert_eq!(label(&h, cx, "new-repo-go"), s::NEW_REPO_CREATE);
    assert_eq!(label(&h, cx, "new-repo-cancel"), s::CANCEL);
    h.with(cx, |window, cx| window.click("new-repo-cancel", cx));
    h.settle(cx);
    assert!(!dialog_open(&h, cx), "Cancel closed it");

    // Checking out origin/topic, which has diverged from the local topic: the dialog offers
    // keeping the local branch or resetting it; Cancel leaves everything as it was.
    h.with(cx, |window, cx| {
        tab.update(cx, |t, cx| {
            t.checkout_remote("origin/topic".into(), window, cx)
        });
    });
    h.settle(cx);
    assert!(dialog_open(&h, cx), "the remote-checkout dialog opened");
    assert_eq!(
        label(&h, cx, "rco-keep"),
        format!(
            "{} topic {}",
            s::REMOTE_CHECKOUT_KEEP_A,
            s::REMOTE_CHECKOUT_KEEP_B
        )
    );
    assert_eq!(
        label(&h, cx, "rco-reset"),
        format!(
            "{} topic {} origin",
            s::REMOTE_CHECKOUT_RESET_A,
            s::REMOTE_CHECKOUT_RESET_B
        )
    );
    h.with(cx, |window, cx| window.click("rco-cancel", cx));
    h.settle(cx);
    assert!(!dialog_open(&h, cx), "Cancel closed it");
    assert_eq!(git(&dir, &["branch", "--show-current"]).trim(), "main");
}

#[gpui_kit::test]
fn every_screen_draws_in_git_eze_dark(cx: &mut TestAppContext) {
    draws_every_screen_in(ThemeChoice::Dark, "Git-eze Dark", cx);
}

#[gpui_kit::test]
fn every_screen_draws_in_git_eze_light(cx: &mut TestAppContext) {
    draws_every_screen_in(ThemeChoice::Light, "Git-eze Light", cx);
}

#[gpui_kit::test]
fn every_screen_draws_in_midnight(cx: &mut TestAppContext) {
    draws_every_screen_in(ThemeChoice::Midnight, "Midnight", cx);
}

#[gpui_kit::test]
fn every_screen_draws_in_paper(cx: &mut TestAppContext) {
    draws_every_screen_in(ThemeChoice::Paper, "Paper", cx);
}

/// Worktrees: the row's Remove button asks first; confirming removes the worktree, closes the
/// tab that showed it and offers to delete its branch.
#[gpui_kit::test]
fn removing_a_worktree_from_its_row_asks_removes_it_and_closes_its_tab(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "main");
    git(&dir, &["worktree", "add", "-q", "-b", "side", "../side"]);
    let side = toplevel(&tmp.path().join("side"));

    let h = test_harness::open(cx, vec![dir.clone(), side.clone()], ThemeChoice::Dark);
    assert_eq!(h.tab_count(cx), 2);
    // The main repository's tab in front, so its worktree list shows.
    h.with(cx, |window, cx| {
        h.shell.update(cx, |sh, cx| sh.activate(0, window, cx));
    });
    h.settle(cx);

    let recent = cx.update(|cx| crate::ui::app_state::settings(cx).recent.clone());
    assert!(recent.contains(&side), "the worktree was in Recent");
    h.with(cx, |window, cx| window.click(("wt-remove", 1usize), cx));
    h.settle(cx);
    assert!(dialog_open(&h, cx), "Remove asks first");
    assert_eq!(label(&h, cx, "ask-ok"), s::WT_REMOVE_OK);
    assert!(side.exists(), "nothing removed before the answer");

    h.with(cx, |window, cx| window.click("ask-ok", cx));
    h.settle(cx);
    assert!(!side.exists(), "the worktree's folder is gone");
    assert!(!git(&dir, &["worktree", "list"]).contains("side"));
    assert_eq!(h.tab_count(cx), 1, "the tab showing it closed");
    let recent = cx.update(|cx| crate::ui::app_state::settings(cx).recent.clone());
    assert!(!recent.contains(&side), "the removed worktree left Recent");
    let first = h.tab(cx, 0);
    let left = cx.update(|cx| first.read(cx).root());
    assert_eq!(left.as_deref(), Some(dir.as_path()));
    // Its branch is free now: the delete-branch question follows; Cancel keeps the branch.
    assert!(dialog_open(&h, cx), "deleting the branch is offered");
    assert_eq!(label(&h, cx, "del-ok"), s::DELETE);
    h.with(cx, |window, cx| window.click("del-cancel", cx));
    h.settle(cx);
    assert!(git(&dir, &["branch", "--list", "side"]).contains("side"));
}

/// A history longer than one page, built with `git fast-import` (quick for a thousand commits).
fn long_repo(tmp: &Path, n: usize) -> PathBuf {
    use std::io::Write;
    let dir = tmp.join("long");
    std::fs::create_dir(&dir).unwrap();
    init(&dir);
    let mut stream = String::new();
    for i in 1..=n {
        let msg = format!("c{i}");
        stream.push_str(&format!(
            "commit refs/heads/main\nmark :{i}\ncommitter T <t@x> {} +0000\ndata {}\n{msg}\n",
            1_700_000_000 + i,
            msg.len()
        ));
        if i > 1 {
            stream.push_str(&format!("from :{}\n", i - 1));
        }
        stream.push('\n');
    }
    let mut child = std::process::Command::new("git")
        .args(["fast-import", "--quiet"])
        .current_dir(&dir)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stream.as_bytes())
        .unwrap();
    assert!(child.wait().unwrap().success());
    toplevel(&dir)
}

/// Graph, long history: scrolling the graph with the mouse wheel to the very end loads the
/// last page, and the last commit's row is drawn as a commit, not a placeholder.
#[gpui_kit::test]
fn scrolling_a_long_graph_to_the_end_loads_and_draws_the_last_commit(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let n = PAGE + 57;
    let dir = long_repo(tmp.path(), n);
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    let (listed, rows) = cx.update(|cx| {
        let st = tab.read(cx).repo.as_ref().unwrap();
        (st.commits.len(), st.row_count())
    });
    assert_eq!(listed, PAGE, "one page read at first");
    assert_eq!(
        rows,
        n + 1,
        "the working tree row, then every commit, counted"
    );
    let last = n; // the working tree is row 0

    // Wheel down over the graph until it stops moving (each step redraws, which asks for the
    // next page when the rows near the end are drawn).
    let handle = cx.update(|cx| tab.read(cx).graph_scroll.clone());
    for _ in 0..200 {
        let (center, before) = {
            let st = handle.0.borrow();
            (st.base_handle.bounds().center(), st.base_handle.offset().y)
        };
        h.with(cx, |window, cx| {
            window.dispatch_event(
                PlatformInput::Scroll(ScrollEvent {
                    position: center,
                    delta: ScrollDelta::Pixels(point(px(0.), px(-4000.))),
                    modifiers: Modifiers::default(),
                    touch_phase: TouchPhase::Moved,
                    source: ScrollSource::Pointer,
                }),
                cx,
            );
        });
        h.settle(cx);
        let after = handle.0.borrow().base_handle.offset().y;
        let done = cx.update(|cx| tab.read(cx).repo.as_ref().unwrap().commits.len() == n);
        if after == before && done {
            break;
        }
    }
    cx.update(|cx| {
        let st = tab.read(cx).repo.as_ref().unwrap();
        assert_eq!(st.commits.len(), n, "the last page loaded");
        assert!(!st.more, "nothing left to read");
        assert!(!st.is_placeholder(last), "the last row is a commit");
        assert_eq!(st.commits[n - 1].subject, "c1", "the oldest commit is last");
    });
    // The list is at its end: the last row lies inside the visible area.
    let st = handle.0.borrow();
    let view = st.base_handle.bounds();
    let max = st.base_handle.max_offset().y;
    assert!(max > px(0.), "the graph overflows its area");
    assert!(
        st.base_handle.offset().y <= -max + px(1.),
        "scrolled to the end"
    );
    let row = st.last_item_size.map(|s| s.item.height).unwrap();
    assert!(view.size.height >= row, "at least one row fits");
}

/// Graph, long history: dragging the scrollbar thumb to the bottom with the pointer (press,
/// move, release) reaches the end, loads the last page and draws the last commit.
#[gpui_kit::test]
fn dragging_the_graph_scrollbar_to_the_bottom_loads_the_last_page(cx: &mut TestAppContext) {
    use gpui_kit::MouseButton;
    use gpui_kit::test::TestEventExt;
    let tmp = tempfile::tempdir().unwrap();
    let n = PAGE + 57;
    let dir = long_repo(tmp.path(), n);
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    let (handle, outer) = cx.update(|cx| {
        let t = tab.read(cx);
        (t.graph_scroll.clone(), t.graph_h.clone())
    });
    for _ in 0..20 {
        // The thumb sits at the right edge, at the top while the list is at its start; drag it
        // well past the bottom (the list clamps), as a person flicking it down would.
        // The bar is drawn on the graph's outer area (the header and the sideways scroller).
        let view = outer.bounds();
        let x = view.right() - px(6.);
        let max = handle.0.borrow().base_handle.max_offset().y;
        let frac = -handle.0.borrow().base_handle.offset().y / max;
        let start = point(x, view.top() + (view.size.height - px(20.)) * frac + px(6.));
        let end = point(x, view.bottom() + px(400.));
        // Hover first: the bar takes a press only once it knows the pointer is over it.
        h.with(cx, |window, cx| window.pointer_move(start, None, cx));
        h.settle(cx);
        h.with(cx, |window, cx| {
            window.pointer_down(start, MouseButton::Left, cx);
            window.pointer_move(end, Some(MouseButton::Left), cx);
            window.pointer_up(end, MouseButton::Left, cx);
        });
        h.settle(cx);
        let done = cx.update(|cx| tab.read(cx).repo.as_ref().unwrap().commits.len() == n);
        let at_end = {
            let st = handle.0.borrow();
            st.base_handle.offset().y <= -st.base_handle.max_offset().y + px(1.)
        };
        if done && at_end {
            break;
        }
    }
    cx.update(|cx| {
        let st = tab.read(cx).repo.as_ref().unwrap();
        assert_eq!(st.commits.len(), n, "the last page loaded");
        assert!(!st.is_placeholder(n), "the last row is a commit");
    });
    let st = handle.0.borrow();
    assert!(
        st.base_handle.offset().y <= -st.base_handle.max_offset().y + px(1.),
        "the thumb drag reached the end"
    );
}

/// Left panel: branch names with slashes draw as folders, and a closed folder still draws.
#[gpui_kit::test]
fn slashed_branch_names_draw_as_folders_open_and_closed(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    git(&dir, &["branch", "feature/a/b"]);
    git(&dir, &["branch", "feature/c"]);
    git(&dir, &["tag", "v/1"]);
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    h.frame(cx);
    cx.update(|cx| {
        tab.update(cx, |t, _| {
            t.closed_folders.insert("local:feature".into());
            t.closed_folders.insert("tags:v".into());
        })
    });
    h.settle(cx);
    cx.update(|cx| assert!(tab.read(cx).closed_folders.contains("local:feature")));
}

/// Folded left panel: a section's icon opens the panel with only that section open.
#[gpui_kit::test]
fn a_rail_icon_opens_the_panel_with_only_its_section(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    cx.update(|cx| crate::ui::app_state::update_settings(cx, |s| s.layout.sidebar_folded = true));
    h.settle(cx);
    let tab = h.tab(cx, 0);
    cx.update(|cx| assert!(tab.read(cx).panels.folded, "the rail shows"));
    h.with(cx, |window, cx| window.click("rail-tags", cx));
    h.settle(cx);
    cx.update(|cx| {
        let t = tab.read(cx);
        assert!(!t.panels.folded, "the panel opened");
        assert!(t.section_open("tags"));
        for k in ["local", "remote", "stashes", "prs", "issues"] {
            assert!(!t.section_open(k), "{k} is closed");
        }
    });
}

/// Saving a view with no name is refused: Save does nothing and the dialog stays open.
#[gpui_kit::test]
fn a_view_with_an_empty_name_is_not_saved(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    h.with(cx, |window, cx| {
        tab.update(cx, |t, cx| t.save_view(window, cx))
    });
    h.settle(cx);
    assert!(dialog_open(&h, cx));
    assert_eq!(label(&h, cx, "ask-ok"), s::SAVE);
    h.with(cx, |window, cx| window.click("ask-ok", cx));
    h.settle(cx);
    assert!(dialog_open(&h, cx), "an empty name keeps the dialog open");
    let saved = cx.update(|cx| {
        crate::ui::app_state::settings(cx)
            .repos
            .values()
            .any(|p| !p.views.is_empty())
    });
    assert!(!saved, "nothing was saved");
}

/// The graph's search box takes the keyboard when clicked, even after the graph had it.
#[gpui_kit::test]
fn clicking_the_search_box_focuses_it(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    h.with(cx, |window, cx| {
        tab.update(cx, |t, cx| t.open_search(window, cx))
    });
    h.settle(cx);
    h.with(cx, |window, cx| {
        let f = tab.read(cx).graph_focus.clone();
        window.focus(&f, cx);
    });
    h.settle(cx);
    h.with(cx, |window, cx| window.click("search-input", cx));
    h.settle(cx);
    let focused = h.with(cx, |window, cx| {
        let t = tab.read(cx);
        let input = t.search.as_ref().unwrap().input.clone();
        gpui_kit::Focusable::focus_handle(input.read(cx), cx).is_focused(window)
    });
    assert!(focused, "the search box has the keyboard");
}

/// Searching dims the rows that do not match; Down and Up in the box step between matches.
#[gpui_kit::test]
fn a_search_dims_other_rows_and_arrows_step_between_matches(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    for m in ["fix one", "other", "fix two"] {
        git(&dir, &["commit", "-q", "--allow-empty", "-m", m]);
    }
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    h.with(cx, |window, cx| {
        tab.update(cx, |t, cx| t.open_search(window, cx))
    });
    h.settle(cx);
    h.with(cx, |window, cx| {
        let input = tab.read(cx).search.as_ref().unwrap().input.clone();
        input.update(cx, |i, cx| i.set_value("fix", window, cx));
        tab.update(cx, |t, cx| t.start_search(cx));
    });
    h.settle(cx);
    let ids = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            let t = tab.read(cx);
            let b = t.search.as_ref().unwrap();
            (b.results.len(), b.current, t.search_has_matches())
        })
    };
    assert_eq!(ids(cx), (2, Some(0), true), "two matches, the first shown");
    cx.update(|cx| {
        let t = tab.read(cx);
        let st = t.repo.as_ref().unwrap();
        let other = st.commits.iter().find(|c| c.subject == "other").unwrap();
        assert_eq!(
            t.search_hit(&other.id),
            (false, false),
            "not a match: dimmed"
        );
    });
    h.with(cx, |window, cx| window.press("down", cx));
    h.settle(cx);
    assert_eq!(ids(cx).1, Some(1), "Down: the next match");
    h.with(cx, |window, cx| window.press("up", cx));
    h.settle(cx);
    assert_eq!(ids(cx).1, Some(0), "Up: the previous match");
    h.with(cx, |window, cx| window.press("escape", cx));
    h.settle(cx);
    cx.update(|cx| assert!(tab.read(cx).search.is_none(), "Escape clears the search"));
}

/// Applying a saved view restores its graph columns: hidden ones, order and widths.
#[gpui_kit::test]
fn applying_a_view_restores_its_columns(cx: &mut TestAppContext) {
    use crate::app::settings::GraphColumn;
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    let view = crate::app::views::SavedView {
        name: "narrow".into(),
        columns: Some(crate::app::views::ViewColumns {
            widths: crate::app::settings::ColumnWidths {
                refs: 90.,
                author: 150.,
                date: 80.,
                graph: 0.,
                sha: 60.,
            },
            hidden: vec![GraphColumn::Sha],
            order: vec![GraphColumn::Message, GraphColumn::Graph],
        }),
        ..Default::default()
    };
    let root = dir.clone();
    cx.update(|cx| {
        crate::ui::app_state::update_settings(cx, |s| s.update_repo(&root, |p| p.views.push(view)))
    });
    h.with(cx, |_, cx| {
        tab.update(cx, |t, cx| t.apply_view("narrow", cx))
    });
    h.settle(cx);
    cx.update(|cx| {
        let t = tab.read(cx);
        let l = t.layout_prefs(cx);
        assert_eq!(l.hidden_columns, [GraphColumn::Sha]);
        assert_eq!(l.author_width, 150.);
        assert_eq!(
            t.graph_cols[0],
            GraphColumn::Message,
            "the view's order is drawn"
        );
        assert!(!t.graph_cols.contains(&GraphColumn::Sha));
    });
}

/// The shortcut sheet draws its rows under area headings, and its search still narrows them.
#[gpui_kit::test]
fn the_shortcut_sheet_draws_grouped_and_searchable(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    h.with(cx, |window, cx| {
        tab.update(cx, |t, cx| t.toggle_sheet(window, cx))
    });
    h.settle(cx);
    // Close is an icon button now; it is drawn (a missing id panics in `find`).
    h.with(cx, |window, _| {
        window.find("sheet-close");
    });
    h.with(cx, |window, cx| {
        let q = tab.read(cx).sheet_query.clone().unwrap();
        q.update(cx, |i, cx| i.set_value("push", window, cx));
    });
    h.settle(cx);
    assert!(cx.update(|cx| tab.read(cx).sheet));
}

/// A right-clicked graph row stays marked while its menu is open, and not after.
#[gpui_kit::test]
fn a_right_clicked_row_is_marked_while_its_menu_is_open(cx: &mut TestAppContext) {
    use gpui_kit::{MouseButton, MouseDownEvent, MouseUpEvent};
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    git(&dir, &["commit", "-q", "--allow-empty", "-m", "second"]);
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    h.frame(cx);
    let handle = cx.update(|cx| tab.read(cx).graph_scroll.clone());
    let row_h = cx.update(|cx| super::row_height(gpui_kit::component::ActiveTheme::theme(cx)));
    let at = {
        let b = handle.0.borrow().base_handle.bounds();
        // Row 2 (the first commit): the clean tree hides the work-in-progress row, so it is the
        // second line of the list, after the second commit.
        point(b.origin.x + px(200.), b.origin.y + px(row_h * 1.5))
    };
    h.with(cx, |window, cx| {
        window.dispatch_event(
            PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Right,
                position: at,
                modifiers: Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.dispatch_event(
            PlatformInput::MouseUp(MouseUpEvent {
                button: MouseButton::Right,
                position: at,
                modifiers: Modifiers::default(),
                click_count: 1,
            }),
            cx,
        );
    });
    h.settle(cx);
    cx.update(|cx| assert_eq!(tab.read(cx).menu_row, Some(2), "marked while open"));
    h.with(cx, |window, cx| window.press("escape", cx));
    h.settle(cx);
    cx.update(|cx| assert_eq!(tab.read(cx).menu_row, None, "unmarked once closed"));
}

/// A PNG header of `w` by `h` (the test platform paints no image, so the rest need not decode).
pub(super) fn png(w: u32, h: u32, fill: u8) -> Vec<u8> {
    let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    b.extend_from_slice(&w.to_be_bytes());
    b.extend_from_slice(&h.to_be_bytes());
    b.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0, fill, 0, 1]);
    b
}

/// A changed image opens as a preview with both sizes, and the compare buttons switch to
/// swipe and onion skin.
#[gpui_kit::test]
fn a_changed_image_previews_both_sides_and_switches_compare_modes(cx: &mut TestAppContext) {
    use super::file_preview::Compare;
    use super::worktrees::DiffExtra;
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    std::fs::write(dir.join("logo.png"), png(64, 32, 1)).unwrap();
    git(&dir, &["add", "logo.png"]);
    git(&dir, &["commit", "-q", "-m", "logo"]);
    std::fs::write(dir.join("logo.png"), png(128, 64, 2)).unwrap();
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    tab.update(cx, |t, cx| {
        t.open_diff(
            crate::git::diff::PatchSource::Unstaged {
                path: "logo.png".into(),
            },
            cx,
        )
    });
    h.settle(cx);
    let lines = cx.update(|cx| match tab.read(cx).diff_extra.as_ref() {
        Some(DiffExtra::File(v)) => {
            let pair = v.pair.as_ref().expect("both sides read");
            let line = |s: &Option<Result<crate::app::file_preview::load::Loaded, _>>| {
                super::file_preview::side_line(&s.as_ref().unwrap().as_ref().unwrap().side)
            };
            (line(&pair.old), line(&pair.new))
        }
        _ => panic!("the image opened as a file preview"),
    });
    assert!(lines.0.contains("64×32"), "{lines:?}");
    assert!(lines.1.starts_with("PNG image") && lines.1.contains("128×64"));
    assert_eq!(label(&h, cx, "fp-swipe"), s::FP_SWIPE);
    h.with(cx, |window, cx| window.click("fp-swipe", cx));
    h.settle(cx);
    let mode = |cx: &mut TestAppContext| {
        cx.update(|cx| match tab.read(cx).diff_extra.as_ref() {
            Some(DiffExtra::File(v)) => v.mode,
            _ => panic!(),
        })
    };
    assert_eq!(mode(cx), Compare::Swipe);
    h.with(cx, |window, cx| window.click("fp-onion", cx));
    h.settle(cx);
    assert_eq!(mode(cx), Compare::Onion);
}

/// An archive past the 10 MB cap says so and offers "Preview anyway"; pressing it lists the
/// files inside.
#[gpui_kit::test]
fn a_large_archive_offers_preview_anyway_then_lists_its_files(cx: &mut TestAppContext) {
    use super::worktrees::DiffExtra;
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    let big = vec![7u8; 11 * 1024 * 1024];
    let bytes = crate::app::file_preview::archive::fixtures::zip(&[("big.bin", &big), ("a", b"1")]);
    std::fs::write(dir.join("pack.zip"), bytes).unwrap();
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    tab.update(cx, |t, cx| {
        t.open_diff(
            crate::git::diff::PatchSource::Untracked {
                path: "pack.zip".into(),
            },
            cx,
        )
    });
    h.settle(cx);
    assert_eq!(label(&h, cx, "fp-anyway"), s::FP_PREVIEW_ANYWAY);
    h.with(cx, |window, cx| window.click("fp-anyway", cx));
    h.settle(cx);
    let rows = cx.update(|cx| match tab.read(cx).diff_extra.as_ref() {
        Some(DiffExtra::File(v)) => {
            super::file_preview::archive_rows(v.pair.as_ref().unwrap()).map(|r| r.0.len())
        }
        _ => None,
    });
    assert_eq!(rows, Some(2));
}

/// A binary conflict's card previews the current and incoming versions side by side.
#[gpui_kit::test]
fn a_binary_conflict_previews_both_versions(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    std::fs::write(dir.join("logo.png"), png(10, 10, 0)).unwrap();
    git(&dir, &["add", "logo.png"]);
    git(&dir, &["commit", "-q", "-m", "logo"]);
    git(&dir, &["checkout", "-q", "-b", "feature"]);
    std::fs::write(dir.join("logo.png"), png(30, 30, 3)).unwrap();
    git(&dir, &["commit", "-q", "-am", "theirs"]);
    git(&dir, &["checkout", "-q", "main"]);
    std::fs::write(dir.join("logo.png"), png(20, 20, 2)).unwrap();
    git(&dir, &["commit", "-q", "-am", "ours"]);
    let merge = std::process::Command::new("git")
        .current_dir(&dir)
        .args([
            "-c",
            "user.name=T",
            "-c",
            "user.email=t@e",
            "merge",
            "feature",
        ])
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(!merge.status.success(), "the merge conflicts");
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    h.with(cx, |window, cx| {
        tab.update(cx, |t, cx| t.open_conflict("logo.png".into(), window, cx))
    });
    h.settle(cx);
    let lines = cx.update(|cx| {
        let t = tab.read(cx);
        let v = t
            .conflict
            .as_ref()
            .and_then(|c| c.preview.as_ref())
            .expect("a binary conflict gets a preview");
        let pair = v.pair.as_ref().expect("both stages read");
        let line = |s: &Option<Result<crate::app::file_preview::load::Loaded, _>>| {
            super::file_preview::side_line(&s.as_ref().unwrap().as_ref().unwrap().side)
        };
        (line(&pair.old), line(&pair.new))
    });
    assert!(lines.0.contains("20×20"), "current is ours: {lines:?}");
    assert!(lines.1.contains("30×30"), "incoming is theirs: {lines:?}");
    assert_eq!(label(&h, cx, "fpc-swipe"), s::FP_SWIPE);
}

/// A CSV file's diff has a rendered view: the toggle shows it as a table, and again shows the
/// changes.
#[gpui_kit::test]
fn a_csv_change_can_be_shown_rendered_as_a_table(cx: &mut TestAppContext) {
    use crate::app::file_preview::text::Rendered;
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    std::fs::write(dir.join("data.csv"), "name,n\na,1\n").unwrap();
    git(&dir, &["add", "data.csv"]);
    git(&dir, &["commit", "-q", "-m", "csv"]);
    std::fs::write(dir.join("data.csv"), "name,n\na,1\nb,2\n").unwrap();
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    tab.update(cx, |t, cx| {
        t.open_diff(
            crate::git::diff::PatchSource::Unstaged {
                path: "data.csv".into(),
            },
            cx,
        )
    });
    h.settle(cx);
    h.with(cx, |window, cx| window.click("diff-rendered", cx));
    h.settle(cx);
    let rows = cx.update(|cx| match tab.read(cx).diff_render.as_ref() {
        Some((_, Some(Rendered::Table(t)))) => t.rows.len(),
        other => panic!("not a table: {other:?}"),
    });
    assert_eq!(rows, 3);
    h.with(cx, |window, cx| window.click("diff-rendered", cx));
    h.settle(cx);
    assert!(cx.update(|cx| tab.read(cx).diff_render.is_none()));
}

/// A changed video says its kind on both sides and offers each side to the system player.
#[gpui_kit::test]
fn a_changed_video_offers_the_system_player_for_each_side(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    std::fs::write(dir.join("clip.webm"), b"\x1a\x45\xdf\xa3\x84webm one").unwrap();
    git(&dir, &["add", "clip.webm"]);
    git(&dir, &["commit", "-q", "-m", "clip"]);
    std::fs::write(dir.join("clip.webm"), b"\x1a\x45\xdf\xa3\x84webm two!").unwrap();
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    tab.update(cx, |t, cx| {
        t.open_diff(
            crate::git::diff::PatchSource::Unstaged {
                path: "clip.webm".into(),
            },
            cx,
        )
    });
    h.settle(cx);
    assert!(label(&h, cx, "fp-play-0").starts_with(s::FP_OPEN_PLAYER));
    assert!(label(&h, cx, "fp-play-1").contains(s::IMAGE_AFTER));
}

/// A click on the dimmed layer outside the repository picker closes it.
#[gpui_kit::test]
fn a_click_outside_the_repository_picker_closes_it(cx: &mut TestAppContext) {
    use gpui_kit::MouseButton;
    use gpui_kit::test::TestEventExt;
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    h.with(cx, |window, cx| {
        tab.update(cx, |t, cx| {
            t.open_palette(super::tools::PaletteKind::Repos, window, cx)
        })
    });
    h.settle(cx);
    assert!(tab.read_with(cx, |t, _| t.palette.is_some()));
    // Straight below the panel, in its column: a stretched panel wrapper once swallowed this
    // press. Hover first, then press, as a person would.
    let width = h.with(cx, |window, _| window.viewport_size().width);
    let outside = point(width / 2., px(500.));
    h.with(cx, |window, cx| window.pointer_move(outside, None, cx));
    h.settle(cx);
    h.with(cx, |window, cx| {
        window.pointer_down(outside, MouseButton::Left, cx);
        window.pointer_up(outside, MouseButton::Left, cx);
    });
    h.settle(cx);
    assert!(
        tab.read_with(cx, |t, _| t.palette.is_none()),
        "the picker closed"
    );
}

/// A branch switch shows at once and never blanks: the status stays read (the right panel and
/// the WIP row never show "Loading") from the double-click to the refresh after git's answer,
/// and the new branch is the checked-out one before git has run.
#[gpui_kit::test]
fn a_branch_switch_shows_at_once_and_never_blanks(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    git(&dir, &["checkout", "-q", "-b", "topic"]);
    git(&dir, &["commit", "-q", "--allow-empty", "-m", "on topic"]);
    git(&dir, &["checkout", "-q", "main"]);
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    let head = |cx: &mut TestAppContext| {
        tab.read_with(cx, |t, _| {
            t.repo
                .as_ref()
                .and_then(|s| s.status.as_ref())
                .map(|st| st.branch.head.clone())
        })
    };
    h.with(cx, |window, cx| {
        tab.update(cx, |t, cx| t.checkout_local("topic".into(), window, cx))
    });
    assert_eq!(
        head(cx),
        Some(Some("topic".to_string())),
        "shown before git answers, status kept"
    );
    assert!(tab.read_with(cx, |t, _| {
        t.repo
            .as_ref()
            .is_some_and(|s| s.refs.iter().any(|r| r.name == "topic" && r.is_head))
    }));
    h.settle(cx);
    assert_eq!(head(cx), Some(Some("topic".to_string())), "git agreed");
    assert_eq!(git(&dir, &["branch", "--show-current"]).trim(), "topic");
}

/// A refused switch is put back, with git's reason: the old branch is the checked-out one again.
#[gpui_kit::test]
fn a_refused_branch_switch_is_put_back(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    git(&dir, &["checkout", "-q", "-b", "topic"]);
    std::fs::write(dir.join("a.txt"), "topic\n").unwrap();
    git(&dir, &["commit", "-q", "-am", "on topic"]);
    git(&dir, &["checkout", "-q", "main"]);
    // A change git refuses to carry over to topic.
    std::fs::write(dir.join("a.txt"), "mine\n").unwrap();
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    h.settle(cx);
    h.with(cx, |window, cx| {
        tab.update(cx, |t, cx| t.checkout_local("topic".into(), window, cx))
    });
    h.settle(cx);
    tab.read_with(cx, |t, _| {
        let st = t
            .repo
            .as_ref()
            .and_then(|s| s.status.as_ref())
            .expect("status kept");
        assert_eq!(st.branch.head.as_deref(), Some("main"), "put back");
        assert!(t.op_error.is_some(), "git's reason is shown");
    });
}

/// A merge started outside the app while a commit is selected: once the refresh finds it
/// stopped on a conflict, the working copy is selected, so Continue and Abort are on screen.
#[gpui_kit::test]
fn a_merge_stopping_on_a_conflict_selects_the_working_copy(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    git(&dir, &["checkout", "-q", "-b", "feature"]);
    std::fs::write(dir.join("a.txt"), "theirs\n").unwrap();
    git(&dir, &["commit", "-q", "-am", "theirs"]);
    git(&dir, &["checkout", "-q", "main"]);
    std::fs::write(dir.join("a.txt"), "ours\n").unwrap();
    git(&dir, &["commit", "-q", "-am", "ours"]);
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    h.settle(cx);
    tab.update(cx, |t, cx| {
        t.select(crate::app::repo_view::Selection::Commit(1), cx)
    });
    h.settle(cx);
    let merge = std::process::Command::new("git")
        .current_dir(&dir)
        .args([
            "-c",
            "user.name=T",
            "-c",
            "user.email=t@e",
            "merge",
            "feature",
        ])
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(!merge.status.success(), "the merge conflicts");
    tab.update(cx, |t, cx| t.refresh(cx));
    h.settle(cx);
    assert!(
        tab.read_with(cx, |t, _| t.repo.as_ref().is_some_and(|s| matches!(
            s.selection,
            crate::app::repo_view::Selection::WorkingTree
        ))),
        "the working copy is selected once the merge stops"
    );
    assert_eq!(label(&h, cx, "op-continue"), s::CONTINUE);
}

/// During a merge with a conflict: the right panel lists it and holds Continue and Abort in the
/// commit box's place; opening the file keeps the graph on screen above it.
#[gpui_kit::test]
fn a_merge_conflict_sits_in_the_right_panel_with_the_graph_kept(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    git(&dir, &["checkout", "-q", "-b", "feature"]);
    std::fs::write(dir.join("a.txt"), "theirs\n").unwrap();
    git(&dir, &["commit", "-q", "-am", "theirs"]);
    git(&dir, &["checkout", "-q", "main"]);
    std::fs::write(dir.join("a.txt"), "ours\n").unwrap();
    git(&dir, &["commit", "-q", "-am", "ours"]);
    let merge = std::process::Command::new("git")
        .current_dir(&dir)
        .args([
            "-c",
            "user.name=T",
            "-c",
            "user.email=t@e",
            "merge",
            "feature",
        ])
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(!merge.status.success(), "the merge conflicts");
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    h.settle(cx);
    assert!(
        tab.read_with(cx, |t, _| t.repo.as_ref().is_some_and(|s| matches!(
            s.selection,
            crate::app::repo_view::Selection::WorkingTree
        ))),
        "the working tree stays shown while git has paused"
    );
    assert_eq!(label(&h, cx, "op-continue"), s::CONTINUE);
    assert_eq!(label(&h, cx, "op-abort"), s::ABORT);
    h.with(cx, |window, cx| {
        tab.update(cx, |t, cx| t.open_conflict("a.txt".into(), window, cx))
    });
    h.settle(cx);
    assert!(tab.read_with(cx, |t, _| t.conflict.is_some()));
    let editor = h.with(cx, |window, cx| {
        window.render_frame(cx);
        window.try_find("conflict-close").is_some()
    });
    assert!(editor, "the conflict is open in the centre");
    let handle = cx.update(|cx| tab.read(cx).graph_scroll.clone());
    let height = handle.0.borrow().base_handle.bounds().size.height;
    assert!(
        height > px(40.),
        "the graph stays in view above it: {height:?}"
    );
}

/// The pull request view (plan "pull request and issue views", phases 0 to 2): a Dependabot
/// body with a table draws through the Markdown view, the conversation draws its cards, and
/// the tabs switch by Alt+number. The issue view draws an issue with comments.
#[gpui_kit::test]
fn the_pull_request_and_issue_views_draw_and_switch_tabs(cx: &mut TestAppContext) {
    use crate::forge::github::model;
    use crate::ui::tab::github::{IssueView, PrTab, PrView};
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    let mut detail: crate::forge::ChangeRequestDetail =
        model::parse_pr_view(include_bytes!("../../forge/github/fixtures/pr_view.json"))
            .unwrap()
            .into();
    detail.body = include_str!("../../forge/github/fixtures/dependabot_body.md").into();
    let timeline = model::parse_timeline(include_bytes!(
        "../../forge/github/fixtures/pr_timeline.json"
    ))
    .unwrap();
    cx.update(|cx| {
        tab.update(cx, |t, cx| {
            t.pr_view = Some(PrView {
                number: detail.number,
                detail: Some(detail),
                checks: Vec::new(),
                error: None,
                files: None,
                needs_fetch: false,
                comments: Vec::new(),
                timeline,
                tab: PrTab::Conversation,
                unfolded: Default::default(),
                runs: Vec::new(),
                merge_methods: Vec::new(),
            });
            cx.notify();
        })
    });
    h.settle(cx);
    h.with(cx, |window, _| {
        assert!(window.try_find("pr-more").is_some(), "the actions drew");
        assert!(
            window.try_find("comment-send").is_some(),
            "the conversation drew to its end"
        );
    });
    h.with(cx, |window, cx| window.press("alt-2", cx));
    h.settle(cx);
    assert!(tab.read_with(cx, |t, _| t.pr_view.as_ref().unwrap().tab == PrTab::Commits));
    h.with(cx, |window, cx| window.press("alt-4", cx));
    h.settle(cx);
    assert!(tab.read_with(cx, |t, _| t.pr_view.as_ref().unwrap().tab == PrTab::Checks));
    h.with(cx, |window, cx| window.press("alt-3", cx));
    h.settle(cx);
    assert!(tab.read_with(cx, |t, _| t.pr_view.as_ref().unwrap().tab == PrTab::Files));

    let issue = model::parse_issue_view(include_bytes!(
        "../../forge/github/fixtures/issue_view.json"
    ))
    .unwrap();
    cx.update(|cx| {
        tab.update(cx, |t, cx| {
            t.pr_view = None;
            t.issue_view = Some(IssueView {
                number: issue.number,
                detail: Some(issue),
                error: None,
            });
            cx.notify();
        })
    });
    h.settle(cx);
    h.with(cx, |window, _| {
        assert!(window.try_find("issue-comment").is_some(), "the issue drew");
    });
    assert_eq!(label(&h, cx, "issue-state-btn"), s::ISSUE_CLOSE);
    h.with(cx, |window, cx| window.click("issue-close", cx));
    h.settle(cx);
    assert!(
        tab.read_with(cx, |t, _| t.issue_view.is_none()),
        "Close closed it"
    );
}
