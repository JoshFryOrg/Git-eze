//! UI tests of the lists: whole folders staged, the next version offered, and Pull all.

use std::path::Path;

use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt;

use super::ui_tests::{dialog_open, open_repo, small_repo};
use crate::app::repo_view::Selection;
use crate::app::settings::ThemeChoice;
use crate::git::repo::testutil::git;
use crate::ui::app_state;
use crate::ui::test_harness::Harness;

fn click(h: &Harness, cx: &mut TestAppContext, id: &'static str) {
    h.with(cx, |window, cx| window.click(id, cx));
    h.settle(cx);
}

#[gpui_kit::test]
fn a_folder_is_staged_and_unstaged_from_its_row(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    std::fs::create_dir(dir.join("docs")).unwrap();
    for f in ["docs/one.md", "docs/two.md", "top.txt"] {
        std::fs::write(dir.join(f), "new\n").unwrap();
    }
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    tab.update(cx, |t, cx| {
        t.tree_view = true;
        t.select(Selection::WorkingTree, cx);
    });
    h.settle(cx);
    let staged = || git(&dir, &["diff", "--cached", "--name-only"]);
    click(&h, cx, "unstaged-folder-action-0");
    assert_eq!(staged(), "docs/one.md\ndocs/two.md\n");
    click(&h, cx, "staged-folder-action-0");
    assert_eq!(staged(), "");
}

#[gpui_kit::test]
fn create_tag_offers_the_next_version(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    git(&dir, &["tag", "v0.9.0"]);
    git(&dir, &["tag", "v0.10.0"]);
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    h.with(cx, |window, cx| {
        tab.update(cx, |t, cx| {
            t.create_tag_at("HEAD".into(), false, window, cx)
        })
    });
    h.settle(cx);
    h.with(cx, |window, cx| window.press("enter", cx));
    h.settle(cx);
    assert!(!dialog_open(&h, cx));
    assert!(git(&dir, &["tag"]).contains("v0.10.1\n"));
}

/// Pull all moves the repository that can move, leaves the other, and lists both.
#[gpui_kit::test]
fn pull_all_catches_up_and_lists_what_it_left(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let origin = small_repo(tmp.path(), "origin");
    let clone = |name: &str| {
        git(tmp.path(), &["clone", "-q", "origin", name]);
        let top = git(&tmp.path().join(name), &["rev-parse", "--show-toplevel"]);
        Path::new(top.trim()).to_path_buf()
    };
    let (behind, own) = (clone("behind"), clone("own"));
    git(&own, &["commit", "-q", "--allow-empty", "-m", "mine"]);
    git(&origin, &["commit", "-q", "--allow-empty", "-m", "theirs"]);
    let h = open_repo(cx, &behind, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    let paths = vec![behind.clone(), own.clone()];
    cx.update(|cx| {
        app_state::update_settings(cx, move |st| {
            st.repo_sets.insert("team".into(), paths);
        })
    });
    h.with(cx, |window, cx| {
        tab.update(cx, |t, cx| t.repo_set_overview("team".into(), window, cx))
    });
    h.settle(cx);
    click(&h, cx, "ws-pull");
    assert_eq!(git(&behind, &["log", "-1", "--format=%s"]), "theirs\n");
    assert_eq!(git(&own, &["log", "-1", "--format=%s"]), "mine\n");
    h.with(cx, |window, _| window.find("ws-pulled-close"));
}

#[test]
fn stage_items_have_their_own_icons_not_the_tag() {
    use crate::ui::{icons, strings as s};
    assert_eq!(icons::for_menu(s::STAGE_FOLDER), icons::STAGE);
    assert_eq!(icons::for_menu(s::UNSTAGE_FOLDER), icons::UNSTAGE);
    assert_eq!(icons::for_menu(s::CREATE_TAG), icons::TAG);
}
