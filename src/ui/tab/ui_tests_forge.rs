//! UI integration tests for the provider views (`ui::test_harness`): a CI log and pictures in
//! pull request bodies. Split from `ui_tests` to keep each file short.

use gpui_kit::TestAppContext;

use super::ui_tests::{open_repo, small_repo};
use crate::app::settings::ThemeChoice;
use crate::forge::{CheckRun, JobLog};
use crate::ui::tab::github::LogView;

/// D8: a 50,000-line CI log is shown whole in its virtual list, opened at its end, so the
/// last line is drawn (and the first is not, being far out of view).
#[gpui_kit::test]
fn a_fifty_thousand_line_log_draws_its_last_line(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    let text: String = (1..=50_000).map(|i| format!("line {i}\n")).collect();
    cx.update(|cx| {
        tab.update(cx, |t, cx| {
            let mut v = LogView::new(CheckRun {
                id: 1,
                pipeline: "CI".into(),
                title: "build".into(),
                ..Default::default()
            });
            v.set_log(JobLog::from_text(&text));
            t.log_view = Some(v);
            cx.notify();
        })
    });
    h.settle(cx);
    h.settle(cx);
    tab.read_with(cx, |t, _| {
        let drawn = t.log_view.as_ref().unwrap().drawn.get();
        assert_eq!(drawn.1, 50_000, "the last line drew");
        assert!(drawn.0 > 49_000, "only the lines in view drew: {drawn:?}");
    });
}

/// D1: a picture in a pull request description is its alt-text link until the provider's
/// program has fetched it, then drawn in place from the disk cache; a picture on a host the
/// provider does not own is never asked for.
#[gpui_kit::test]
fn a_picture_placeholder_becomes_an_image_through_the_provider(cx: &mut TestAppContext) {
    use crate::forge::fake::FakeForge;
    use crate::forge::github::model;
    use crate::forge::pictures::Picture;
    use crate::ui::tab::github::{PrTab, PrView};
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    let shot = "https://github.com/user-attachments/assets/shot";
    let other = "https://elsewhere.test/a.png";
    let mut fake = FakeForge::new(crate::forge::Capabilities::ALL);
    fake.pictures = vec![(shot.to_string(), super::ui_tests::png(4, 3, 200))];
    let fake = std::sync::Arc::new(fake);
    let mut detail: crate::forge::ChangeRequestDetail =
        model::parse_pr_view(include_bytes!("../../forge/github/fixtures/pr_view.json"))
            .unwrap()
            .into();
    detail.body = format!("Before ![the screen]({shot}) and ![x]({other})");
    let body = detail.body.clone();
    cx.update(|cx| {
        tab.update(cx, |t, cx| {
            t.test_forge = Some(fake.clone());
            t.pr_view = Some(PrView {
                number: detail.number,
                detail: Some(detail),
                checks: Vec::new(),
                error: None,
                files: None,
                needs_fetch: false,
                comments: Vec::new(),
                timeline: Vec::new(),
                tab: PrTab::Conversation,
                unfolded: Default::default(),
                runs: Vec::new(),
                merge_methods: Vec::new(),
                behind: None,
            });
            cx.notify();
        })
    });
    // The first frame draws the link and asks for the picture.
    h.frame(cx);
    tab.read_with(cx, |t, _| {
        assert_eq!(t.pictures.get(shot), Some(Picture::Loading));
        let text =
            crate::app::markdown::prepare_pictures(&body, true, &|u| t.pictures.ready(u).is_some());
        assert!(text.contains("[the screen \u{2197}]"), "a link meanwhile");
    });
    h.settle(cx);
    tab.read_with(cx, |t, _| {
        let path = t.pictures.ready(shot).expect("fetched and cached");
        assert!(path.is_file());
        let text =
            crate::app::markdown::prepare_pictures(&body, true, &|u| t.pictures.ready(u).is_some());
        assert!(
            text.contains(&format!("[![the screen]({shot})]({shot})")),
            "{text}"
        );
        assert!(text.contains(&format!("[x \u{2197}]({other})")), "{text}");
        assert_eq!(t.pictures.get(other), None, "another host is never asked");
    });
    assert_eq!(fake.calls(), [format!("picture {shot}")]);
    h.settle(cx);
}
