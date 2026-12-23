//! UI integration tests for the right panel's file lists: stepping with the arrow keys, and the
//! menus' compares, which pick commits the way Ctrl+click does.

use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt;

use super::ui_tests::{open_repo, small_repo};
use crate::app::repo_view::Selection;
use crate::app::settings::ThemeChoice;
use crate::git::repo::testutil::git;
use crate::ui::test_harness::Harness;

/// The path of the open diff.
fn open_path(h: &Harness, cx: &mut TestAppContext) -> String {
    let tab = h.tab(cx, 0);
    cx.update(|cx| {
        let t = tab.read(cx);
        t.diff_open
            .as_ref()
            .map(|s| s.path().to_string())
            .unwrap_or_default()
    })
}

/// What a click on the file row at `ix` (folders not counted) does. The test window finds only the
/// kit's own controls by id, not a plain row.
fn click_file(h: &Harness, cx: &mut TestAppContext, ix: usize) {
    let tab = h.tab(cx, 0);
    h.with(cx, |window, cx| {
        let focus = tab.read(cx).files_focus.clone();
        window.focus(&focus, cx);
        let (kind, source) = tab.read(cx).shown_files.borrow()[ix].clone();
        tab.update(cx, |t, cx| t.open_file_row(kind, source, window, cx));
    });
    h.settle(cx);
}

fn press(h: &Harness, cx: &mut TestAppContext, key: &'static str) {
    h.with(cx, |window, cx| window.press(key, cx));
    h.settle(cx);
}

/// Files: after a click on a file, Up and Down open the row above and below it as drawn, in the
/// folder tree (whose order is not git's) and across the staging lists.
#[gpui_kit::test]
fn arrows_after_a_click_follow_the_rows_on_screen(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    // git lists a.txt, b/one.txt, c.txt; the tree puts the folder first.
    std::fs::create_dir(dir.join("b")).unwrap();
    for f in ["a.txt", "b/one.txt", "c.txt"] {
        std::fs::write(dir.join(f), "changed\n").unwrap();
    }
    git(&dir, &["add", "a.txt", "b/one.txt", "c.txt"]);
    git(&dir, &["commit", "-q", "-m", "three files"]);
    std::fs::write(dir.join("a.txt"), "again\n").unwrap();
    std::fs::write(dir.join("c.txt"), "again\n").unwrap();
    git(&dir, &["add", "a.txt"]);
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);

    // Working directory: c.txt is unstaged and drawn first, a.txt staged below it.
    tab.update(cx, |t, cx| t.select(Selection::WorkingTree, cx));
    h.settle(cx);
    click_file(&h, cx, 1);
    assert_eq!(open_path(&h, cx), "a.txt");
    press(&h, cx, "up");
    assert_eq!(open_path(&h, cx), "c.txt");

    // A commit, as a tree with the folder opened.
    tab.update(cx, |t, cx| {
        t.tree_view = true;
        t.select(Selection::Commit(0), cx);
        t.open_folders.insert(("cfile", "b".into()), true);
    });
    h.settle(cx);
    // Rows: folder b, b/one.txt, a.txt, c.txt.
    click_file(&h, cx, 1);
    assert_eq!(open_path(&h, cx), "a.txt");
    press(&h, cx, "up");
    assert_eq!(open_path(&h, cx), "b/one.txt");
    press(&h, cx, "down");
    press(&h, cx, "down");
    assert_eq!(open_path(&h, cx), "c.txt");
}

/// Compare: "Compare with current branch" and "Compare with…" pick both commits and list the
/// run's files in the right panel, exactly as Ctrl+click does; the graph stays.
#[gpui_kit::test]
fn a_menu_compare_picks_both_rows_like_ctrl_click(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    for n in ["two", "three", "four"] {
        std::fs::write(dir.join(format!("{n}.txt")), n).unwrap();
        git(&dir, &["add", "."]);
        git(&dir, &["commit", "-q", "-m", n]);
    }
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    let ids: Vec<String> = cx.update(|cx| {
        tab.read(cx).repo.as_ref().unwrap().commits[..]
            .iter()
            .map(|c| c.id.clone())
            .collect()
    });

    // Ctrl+click: the newest, then the third row.
    tab.update(cx, |t, cx| t.select(Selection::Commit(0), cx));
    tab.update(cx, |t, cx| {
        t.mark(3, true, false);
        t.select(Selection::Commit(2), cx);
        t.load_picked(cx);
    });
    h.settle(cx);
    let shown = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            let t = tab.read(cx);
            let mut marked = t.marked.clone();
            marked.sort();
            let p = t.picked.as_ref().expect("two commits picked");
            let files = p.files.as_ref().unwrap().as_ref().unwrap().clone();
            assert!(t.explore.is_none(), "the graph stays");
            (marked, files)
        })
    };
    let by_click = shown(cx);
    assert_eq!(by_click.1.files.len(), 3);

    // The menu, from the third row, against the current branch (the newest).
    tab.update(cx, |t, cx| t.clear_picked(cx));
    h.with(cx, |window, cx| {
        tab.update(cx, |t, cx| {
            t.compare_with_current(ids[2].clone(), window, cx)
        })
    });
    h.settle(cx);
    assert_eq!(shown(cx), by_click);
}

/// Compare: a commit against the working directory (the menu item and Ctrl+click on that row call
/// the same function) shows in the same panel, and Clear selection ends it.
#[gpui_kit::test]
fn comparing_with_the_working_directory_is_a_pick_too(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    std::fs::write(dir.join("a.txt"), "changed\n").unwrap();
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    tab.update(cx, |t, cx| t.select(Selection::Commit(0), cx));
    h.settle(cx);
    let id = cx.update(|cx| {
        let st = tab.read(cx).repo.as_ref().unwrap();
        st.selected_commit().unwrap().id.clone()
    });
    h.with(cx, |window, cx| {
        tab.update(cx, |t, cx| t.compare_with_worktree(id, window, cx))
    });
    h.settle(cx);
    let compared = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            let st = tab.read(cx).repo.as_ref().unwrap();
            st.compare.as_ref().map(|(_, f)| f.len())
        })
    };
    assert_eq!(compared(cx), Some(1));
    click_file(&h, cx, 0);
    assert_eq!(open_path(&h, cx), "a.txt");
    h.with(cx, |window, cx| window.click("picked-one", cx));
    h.settle(cx);
    assert_eq!(compared(cx), None);
}
