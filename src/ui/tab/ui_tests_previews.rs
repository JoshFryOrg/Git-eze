//! UI tests of the drawn file previews: fonts, a PDF's pages, and pictures freed on close.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::test::TestWindowExt;
use gpui_kit::{Entity, TestAppContext};

use super::Tab;
use super::file_preview::pictures::draw_with;
use super::file_preview::{FileView, side_line};
use super::ui_tests::{label, open_repo, small_repo};
use super::worktrees::DiffExtra;
use crate::app::file_preview::font::fixtures::ttf;
use crate::app::file_preview::pdf::fixtures::pdf;
use crate::app::file_preview::pdf_render::{Bitmap, Page, PageChange, Pages, rgba_to_bmp};
use crate::app::settings::ThemeChoice;
use crate::git::diff::PatchSource;
use crate::git::repo::testutil::git;
use crate::ui::strings as s;
use crate::ui::test_harness::Harness;

/// A repository with `name` committed as `old` and changed to `new` in the work tree.
fn changed(tmp: &Path, name: &str, old: &[u8], new: &[u8]) -> PathBuf {
    let dir = small_repo(tmp, "repo");
    std::fs::write(dir.join(name), old).unwrap();
    git(&dir, &["add", name]);
    git(&dir, &["commit", "-q", "-m", "file"]);
    std::fs::write(dir.join(name), new).unwrap();
    dir
}

fn open(h: &Harness, cx: &mut TestAppContext, tab: &Entity<Tab>, name: &str) {
    let path = name.to_string();
    tab.update(cx, |t, cx| t.open_diff(PatchSource::Unstaged { path }, cx));
    h.settle(cx);
}

fn view(t: &Tab) -> &FileView {
    match t.diff_extra.as_ref() {
        Some(DiffExtra::File(v)) => v,
        _ => panic!("the file opened as a preview"),
    }
}

/// A changed font shows its name and glyphs, and both versions' letters to compare as pictures.
#[gpui_kit::test]
fn a_changed_font_is_drawn_on_both_sides(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = changed(
        tmp.path(),
        "boxy.ttf",
        &ttf("Boxy", "Regular", 26, 300),
        &ttf("Boxy", "Bold", 26, 500),
    );
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    open(&h, cx, &tab, "boxy.ttf");
    tab.read_with(cx, |t, cx| {
        let v = view(t);
        let pair = v.pair.as_ref().expect("both sides read");
        let line = side_line(&pair.new.as_ref().unwrap().as_ref().unwrap().side);
        assert!(line.starts_with("TrueType font, "), "{line}");
        assert!(line.ends_with(", “Boxy Bold”, 27 glyphs"), "{line}");
        let sides = v.pictures.read(cx).sides.as_ref().expect("drawn");
        for side in sides {
            assert!(side.pages[0].image.is_some(), "the letters decode");
        }
    });
    assert_eq!(label(&h, cx, "fp-swipe"), s::FP_SWIPE);
}

/// `shades.len()` drawn pages of a document that has `total`.
fn pages(shades: &[u8], total: usize) -> Pages {
    let bitmap = |shade: u8| Bitmap {
        width: 2,
        height: 3,
        bmp: rgba_to_bmp(2, 3, &[shade; 24]).unwrap(),
    };
    let page = |&shade: &u8| Page {
        full: bitmap(shade),
        thumb: bitmap(shade),
    };
    Pages {
        pages: shades.iter().map(page).collect(),
        total,
    }
}

/// The strip names how each page differs, opens on the first that does, and picks the page
/// shown on both sides. The pages are given, since a test has no PDFium beside it.
#[gpui_kit::test]
fn a_pdf_strip_marks_the_pages_and_picks_one(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = changed(tmp.path(), "plan.pdf", &pdf(2, "Plan"), &pdf(9, "Plan"));
    let h = open_repo(cx, &dir, ThemeChoice::Light);
    let tab = h.tab(cx, 0);
    open(&h, cx, &tab, "plan.pdf");
    tab.update(cx, |t, cx| {
        let v = view(t);
        let drawn = draw_with(
            v.pair.as_ref().unwrap(),
            Some(pages(&[1, 2], 2)),
            Some(pages(&[1, 9, 3], 9)),
            cx.svg_renderer(),
        );
        v.pictures.clone().update(cx, |p, cx| p.fill(drawn, cx));
        cx.notify();
    });
    h.settle(cx);
    let shown = |cx: &mut TestAppContext| {
        tab.read_with(cx, |t, cx| view(t).pictures.read(cx).page(view(t).page))
    };
    assert_eq!(shown(cx), 1, "opens on the first page that differs");
    assert_eq!(
        label(&h, cx, "fp-page-0"),
        s::fp_page(1, Some(PageChange::Same))
    );
    assert_eq!(label(&h, cx, "fp-page-1"), "Page 2, changed");
    assert_eq!(label(&h, cx, "fp-page-2"), "Page 3, added");
    h.with(cx, |window, cx| window.click("fp-page-2", cx));
    h.settle(cx);
    assert_eq!(shown(cx), 2);
    h.with(cx, |window, cx| window.click("fp-page-0", cx));
    h.settle(cx);
    assert_eq!(shown(cx), 0);
    h.with(cx, |window, cx| window.click("fp-onion", cx));
    h.settle(cx);
    assert_eq!(shown(cx), 0, "comparing another way keeps the page");
}

/// Opening another file lets go of the last preview's decoded pictures.
#[gpui_kit::test]
fn a_closed_preview_frees_its_pictures(cx: &mut TestAppContext) {
    let svg = |fill: &str| {
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"8\" height=\"8\">\
             <rect width=\"8\" height=\"8\" fill=\"{fill}\"/></svg>"
        )
    };
    let tmp = tempfile::tempdir().unwrap();
    let dir = changed(
        tmp.path(),
        "logo.svg",
        svg("red").as_bytes(),
        svg("blue").as_bytes(),
    );
    std::fs::write(dir.join("a.txt"), "changed\n").unwrap();
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    open(&h, cx, &tab, "logo.svg");
    let held: Vec<_> = tab.read_with(cx, |t, cx| {
        let sides = view(t).pictures.read(cx).sides.as_ref().expect("drawn");
        sides
            .iter()
            .map(|d| Arc::downgrade(d.pages[0].image.as_ref().expect("decoded")))
            .collect()
    });
    assert!(held.iter().all(|w| w.upgrade().is_some()));
    open(&h, cx, &tab, "a.txt");
    assert!(
        held.iter().all(|w| w.upgrade().is_none()),
        "still in memory"
    );
}
