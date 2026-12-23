//! UI tests of finding from the palette: branches, commits and the toolbar's branch picker.

use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt;

use super::tools::PaletteKind;
use super::ui_tests::{open_repo, small_repo};
use crate::app::repo_view::Selection;
use crate::app::settings::ThemeChoice;
use crate::git::repo::testutil::git;
use crate::ui::test_harness::Harness;

/// Opens the palette, types `text` as a person does and presses Enter.
fn pick(h: &Harness, cx: &mut TestAppContext, kind: PaletteKind, text: &str) {
    let tab = h.tab(cx, 0);
    h.with(cx, |window, cx| {
        tab.update(cx, |t, cx| t.open_palette(kind, window, cx))
    });
    h.settle(cx);
    h.with(cx, |window, cx| window.input(text, cx));
    h.settle(cx);
    h.with(cx, |window, cx| window.press("enter", cx));
    h.settle(cx);
    assert!(tab.read_with(cx, |t, _| t.palette.is_none()), "it closed");
}

#[gpui_kit::test]
fn a_branch_typed_in_the_palette_is_switched_to(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    git(&dir, &["branch", "topic/login"]);
    git(&dir, &["branch", "other"]);
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let on = || git(&dir, &["branch", "--show-current"]).trim().to_string();
    pick(&h, cx, PaletteKind::Commands, "topic/login");
    assert_eq!(on(), "topic/login");
    pick(&h, cx, PaletteKind::Branches, "oth");
    assert_eq!(on(), "other");
}

#[gpui_kit::test]
fn a_commit_typed_in_the_palette_is_selected_in_the_graph(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    git(&dir, &["commit", "-q", "--allow-empty", "-m", "zebra one"]);
    git(&dir, &["commit", "-q", "--allow-empty", "-m", "last"]);
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    let subject = |cx: &mut TestAppContext| {
        tab.read_with(cx, |t, _| {
            let st = t.repo.as_ref().unwrap();
            assert!(matches!(st.selection, Selection::Commit(_)));
            st.selected_commit().unwrap().subject.clone()
        })
    };
    pick(&h, cx, PaletteKind::Commands, "zebra");
    assert_eq!(subject(cx), "zebra one");
    let id = git(&dir, &["rev-parse", "HEAD~2"]);
    pick(&h, cx, PaletteKind::Commands, &id[..10]);
    assert_eq!(subject(cx), "first");
}

/// An id the graph has not loaded is still found, through git.
#[gpui_kit::test]
fn an_id_out_of_the_graph_is_asked_of_git(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    git(
        &dir,
        &["commit", "-q", "--allow-empty", "-m", "left behind"],
    );
    let id = git(&dir, &["rev-parse", "HEAD"]).trim().to_string();
    git(&dir, &["reset", "-q", "--hard", "HEAD~1"]);
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    h.with(cx, |window, cx| {
        tab.update(cx, |t, cx| {
            t.open_palette(PaletteKind::Commands, window, cx);
            t.palette_typed(id[..10].to_string(), cx);
        })
    });
    h.settle(cx);
    tab.read_with(cx, |t, _| {
        let found = &t.palette.as_ref().unwrap().found.commits;
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].subject, "left behind");
    });
}
