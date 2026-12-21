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
