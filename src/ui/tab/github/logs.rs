//! CI run logs in the app (plan phase 6, D8): a run's jobs down the side, the chosen job's whole
//! log (colour codes taken out) in a virtual list that opens at its end, with Find, and Stop /
//! Run again / Re-run failed. Opened from the ACTIONS rows, the Checks button and the pull
//! request's Checks tab.

use super::*;
use crate::forge::{JobLog, RunJob};
use crate::ui::zoom::px;

/// The run whose log is shown in the centre, per window.
pub(in crate::ui::tab) struct LogView {
    pub run: Run,
    pub jobs: Vec<RunJob>,
    pub job: Option<u64>,
    pub log: Option<Rc<JobLog>>,
    pub error: Option<String>,
    pub find: Option<Entity<InputState>>,
    /// The log list's scroll position: moved to the last line when a log arrives.
    pub scroll: UniformListScrollHandle,
    /// The lines Find last kept, with the text they were found for (a huge log is searched
    /// once per change of the text, not on every frame).
    pub shown: Option<(String, Rc<Vec<usize>>)>,
    /// The log lines the last frame drew, first and one past the last (the virtual list draws
    /// only those in view).
    pub drawn: Rc<Cell<(usize, usize)>>,
}

impl LogView {
    pub(in crate::ui::tab) fn new(run: Run) -> Self {
        LogView {
            run,
            jobs: Vec::new(),
            job: None,
            log: None,
            error: None,
            find: None,
            scroll: UniformListScrollHandle::new(),
            shown: None,
            drawn: Rc::default(),
        }
    }

    /// Shows `log`, scrolled to its last line (where a failure is).
    pub(in crate::ui::tab) fn set_log(&mut self, log: JobLog) {
        let last = log.lines.len().saturating_sub(1);
        self.log = Some(Rc::new(log));
        self.shown = None;
        self.scroll.scroll_to_item(last, ScrollStrategy::Bottom);
    }

    /// The indexes of the lines shown for `needle`, found again only when it changed.
    fn shown_for(&mut self, needle: &str) -> Rc<Vec<usize>> {
        let Some(log) = self.log.clone() else {
            return Rc::default();
        };
        match &self.shown {
            Some((n, s)) if n == needle => s.clone(),
            _ => {
                let s = Rc::new(matching_lines(&log.lines, needle));
                self.shown = Some((needle.to_string(), s.clone()));
                s
            }
        }
    }
}

/// The indexes of the lines holding `needle` (any case); all lines when it is empty.
pub(in crate::ui::tab) fn matching_lines(lines: &[String], needle: &str) -> Vec<usize> {
    let n = needle.trim().to_lowercase();
    (0..lines.len())
        .filter(|&i| n.is_empty() || lines[i].to_lowercase().contains(&n))
        .collect()
}

impl Tab {
    /// Opens a run's log pane; reads its jobs, then the first failing (or first) job's log.
    pub(in crate::ui::tab) fn open_run_log(&mut self, run: Run, cx: &mut Context<Self>) {
        if !self.forge_capabilities().run_logs {
            if crate::ui::markdown::is_web(&run.url) {
                cx.open_url(&run.url);
            }
            return;
        }
        let Some(gh) = self.gh(cx) else {
            return;
        };
        self.close_diff(cx);
        self.pr_view = None;
        self.issue_view = None;
        let id = run.id;
        self.log_view = Some(LogView::new(run));
        let kind = gh.kind();
        cx.spawn(async move |this, cx| {
            let jobs = gh.run_jobs(id).await;
            let _ = this.update(cx, |this, cx| {
                let Some(v) = this.log_view.as_mut().filter(|v| v.run.id == id) else {
                    return;
                };
                match jobs {
                    Ok(jobs) => {
                        let first = jobs
                            .iter()
                            .find(|j| j.state == CheckState::Fail)
                            .or(jobs.first())
                            .map(|j| j.id);
                        v.jobs = jobs;
                        if let Some(j) = first {
                            this.show_job_log(j, cx);
                        }
                    }
                    Err(e) => v.error = Some(gh_error(kind, e)),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn show_job_log(&mut self, job: u64, cx: &mut Context<Self>) {
        let Some(gh) = self.gh(cx) else {
            return;
        };
        let Some(v) = self.log_view.as_mut() else {
            return;
        };
        v.job = Some(job);
        v.log = None;
        v.shown = None;
        v.error = None;
        let run = v.run.id;
        let kind = gh.kind();
        cx.spawn(async move |this, cx| {
            let raw = gh.job_log(run, job).await;
            let result = match raw {
                // Reading the provider's format of a whole log is CPU work.
                Ok(bytes) => Ok(cx
                    .background_spawn(async move { forge_api::job_log_lines(kind, &bytes) })
                    .await),
                Err(e) => Err(e),
            };
            let _ = this.update(cx, |this, cx| {
                let Some(v) = this.log_view.as_mut().filter(|v| v.job == Some(job)) else {
                    return;
                };
                match result {
                    Ok(log) => v.set_log(log),
                    Err(e) => v.error = Some(gh_error(kind, e)),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(in crate::ui::tab) fn close_log_view(&mut self, cx: &mut Context<Self>) {
        if self.log_view.take().is_some() {
            cx.notify();
        }
    }

    fn run_action(&mut self, what: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(run) = self.log_view.as_ref().map(|v| v.run.clone()) else {
            return;
        };
        let id = run.id;
        self.gh_action(window, cx, s::GH_DONE.into(), move |gh| async move {
            match what {
                "cancel" => gh.cancel_run(id).await,
                "all" => gh.rerun_all(id).await,
                _ => gh.rerun_failed(id).await,
            }
        });
    }

    /// The log pane.
    pub(in crate::ui::tab) fn render_log_view(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if let Some(v) = self.log_view.as_mut()
            && v.find.is_none()
        {
            v.find = Some(cx.new(|cx| InputState::new(window, cx).placeholder(s::LOG_FIND_PH)));
        }
        let needle = self
            .log_view
            .as_ref()
            .and_then(|v| v.find.as_ref())
            .map(|f| f.read(cx).value().to_string())
            .unwrap_or_default();
        let shown = self.log_view.as_mut().map(|v| v.shown_for(&needle));
        let theme = cx.theme().clone();
        let caps = self.forge_capabilities();
        let busy = self.busy || self.progress.is_some();
        let v = self.log_view.as_ref().expect("log open");
        let (glyph, colour, words) = check_look(v.run.check_state(), &theme);
        let url = v.run.url.clone();
        let running = v.run.check_state() == CheckState::Pending;
        let failed = v.run.check_state() == CheckState::Fail;
        let head = div()
            .flex_none()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .px_3()
            .pt_3()
            .pb_2()
            .child(div().flex_none().text_color(colour).child(glyph))
            .child(
                clip_with_tip(
                    "log-title",
                    format!("{} · {}", v.run.pipeline, v.run.title),
                    words,
                )
                .flex_1()
                .font_weight(FontWeight::SEMIBOLD),
            )
            .when(running && caps.cancel_runs, |d| {
                d.child(
                    crate::ui::button::secondary("log-cancel", crate::ui::button::Size::Small)
                        .label(s::RUN_CANCEL)
                        .disabled(busy)
                        .on_click(cx.listener(|this, _, w, cx| this.run_action("cancel", w, cx))),
                )
            })
            .when(failed && caps.check_reruns, |d| {
                d.child(
                    crate::ui::button::secondary("log-rerun", crate::ui::button::Size::Small)
                        .label(s::RERUN_FAILED_JOBS)
                        .disabled(busy)
                        .on_click(cx.listener(|this, _, w, cx| this.run_action("failed", w, cx))),
                )
            })
            .when(!running && caps.rerun_all, |d| {
                d.child(
                    crate::ui::button::secondary("log-rerun-all", crate::ui::button::Size::Small)
                        .label(s::RUN_AGAIN)
                        .disabled(busy)
                        .on_click(cx.listener(|this, _, w, cx| this.run_action("all", w, cx))),
                )
            })
            .child(
                crate::ui::button::ghost("log-web", crate::ui::button::Size::Small)
                    .label(s::LOG_FULL_IN_BROWSER)
                    .on_click(move |_, _, cx| {
                        if crate::ui::markdown::is_web(&url) {
                            cx.open_url(&url)
                        }
                    }),
            )
            .child(
                crate::ui::button::icon("log-close", crate::ui::icons::CLOSE, s::CLOSE, false)
                    .on_click(cx.listener(|this, _, _, cx| this.close_log_view(cx))),
            );
        // The jobs down the side.
        let mut jobs = div()
            .id("log-jobs")
            .flex_none()
            .w(px(220.))
            .h_full()
            .overflow_y_scrollbar()
            .flex()
            .flex_col()
            .gap_1()
            .p_2()
            .border_r_1()
            .border_color(theme.border);
        for (i, j) in v.jobs.iter().enumerate() {
            let (g, c, _) = check_look(j.state, &theme);
            let id = j.id;
            let name = if j.stage.is_empty() {
                j.name.clone()
            } else {
                format!("{} · {}", j.stage, j.name)
            };
            jobs = jobs.child(
                div()
                    .id(("log-job", i))
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_1()
                    .radius_row()
                    .cursor_pointer()
                    .hover(|d| d.bg(theme.list_hover))
                    .when(v.job == Some(id), |d| d.bg(theme.list_active))
                    .child(div().flex_none().text_color(c).child(g))
                    .child(clip(("log-job-name", i), name).flex_1().text_sm())
                    .on_click(cx.listener(move |this, _, _, cx| this.show_job_log(id, cx))),
            );
        }
        let find = v.find.clone();
        let body: AnyElement = match (&v.log, &v.error) {
            (_, Some(e)) => div()
                .p_3()
                .text_color(theme.danger)
                .child(e.clone())
                .into_any_element(),
            (None, None) => crate::ui::pattern::loading(s::LOG_LOADING, cx)
                .p_3()
                .into_any_element(),
            (Some(log), None) => {
                let shown = shown.unwrap_or_default();
                let log = log.clone();
                let mono = theme.mono_font_family.clone();
                let drawn = v.drawn.clone();
                let count = shown.len();
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(
                        uniform_list("log-lines", count, move |range, _, _| {
                            if !range.is_empty() {
                                drawn.set((shown[range.start], shown[range.end - 1] + 1));
                            }
                            range
                                .map(|i| {
                                    div()
                                        .id(("log-line", shown[i]))
                                        .px_3()
                                        .font_family(mono.clone())
                                        .text_xs()
                                        .whitespace_nowrap()
                                        .child(log.lines[shown[i]].clone())
                                        .into_any_element()
                                })
                                .collect()
                        })
                        .track_scroll(&v.scroll)
                        .flex_1(),
                    )
                    .into_any_element()
            }
        };
        let right = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .children(find.map(|f| div().px_3().py_1().child(Input::new(&f).cleanable(true))))
            .child(body);
        div()
            .id("log-view")
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .child(head)
            .child(div().flex_1().min_h_0().flex().child(jobs).child(right))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn find_keeps_matching_lines_in_any_case() {
        let l: Vec<String> = ["ok", "Test FAILED", "done"].map(String::from).to_vec();
        assert_eq!(super::matching_lines(&l, "failed"), [1]);
        assert_eq!(super::matching_lines(&l, " "), [0, 1, 2]);
    }
}
