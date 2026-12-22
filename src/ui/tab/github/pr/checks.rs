//! A pull request's Checks tab.

use super::*;
use crate::ui::zoom::px;

impl Tab {
    /// Checks, grouped by workflow (pipeline), failing first within each.
    pub(super) fn render_pr_checks(
        &self,
        view: &PrView,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let mut out = Vec::new();
        if view.checks.is_empty() {
            out.push(
                div()
                    .text_color(theme.muted_foreground)
                    .child(s::CHECKS_NONE)
                    .into_any_element(),
            );
            return out;
        }
        let mut groups: Vec<(&str, Vec<(usize, &Check)>)> = Vec::new();
        for (i, c) in view.checks.iter().enumerate() {
            match groups.iter_mut().find(|(p, _)| *p == c.pipeline) {
                Some((_, v)) => v.push((i, c)),
                None => groups.push((c.pipeline.as_str(), vec![(i, c)])),
            }
        }
        for (g, (pipeline, mut checks)) in groups.into_iter().enumerate() {
            checks.sort_by_key(|(_, c)| c.check_state() != CheckState::Fail);
            // The pipeline's newest run, when it failed and the provider can run it again.
            let failed_run = self
                .forge_capabilities()
                .check_reruns
                .then(|| {
                    view.runs.iter().find(|r| {
                        r.check_state() == CheckState::Fail
                            && (r.pipeline == pipeline || view.runs.len() == 1)
                    })
                })
                .flatten()
                .cloned();
            let log_run = self
                .forge_capabilities()
                .run_logs
                .then(|| {
                    view.runs
                        .iter()
                        .find(|r| r.pipeline == pipeline || view.runs.len() == 1)
                })
                .flatten()
                .cloned();
            if !pipeline.is_empty() || failed_run.is_some() || log_run.is_some() {
                out.push(
                    div()
                        .flex()
                        .min_h(rems(crate::ui::layout::ROW_BUTTON_H))
                        .items_center()
                        .gap_2()
                        .pt_1()
                        .child(
                            clip(("pr-check-group", g), pipeline.to_string())
                                .flex_1()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.muted_foreground),
                        )
                        .children(log_run.map(|run| {
                            crate::ui::button::ghost(
                                ("pr-run-log", g),
                                crate::ui::button::Size::Small,
                            )
                            .label(s::VIEW_RUN_LOG)
                            .on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.open_run_log(run.clone(), cx)
                                }),
                            )
                        }))
                        .children(failed_run.map(|run| {
                            crate::ui::button::in_row(crate::ui::button::secondary(
                                ("pr-rerun", g),
                                crate::ui::button::Size::Small,
                            ))
                            .label(s::RERUN_FAILED_JOBS)
                            .disabled(self.busy)
                            .on_click(cx.listener(
                                move |this, _, w, cx| this.rerun_failed(run.clone(), w, cx),
                            ))
                        }))
                        .into_any_element(),
                );
            }
            for (i, c) in checks {
                let (glyph, colour, words) = check_look(c.check_state(), &theme);
                let link = c.link.clone();
                out.push(
                    div()
                        .id(("pr-check", i))
                        .flex()
                        .items_center()
                        .gap_2()
                        .radius_row()
                        .when(!link.is_empty(), |d| {
                            d.cursor_pointer().hover(|d| d.bg(theme.list_hover))
                        })
                        .child(div().flex_none().w(px(12.)).text_color(colour).child(glyph))
                        .child(
                            clip_with_tip(
                                ("pr-check-name", i),
                                c.name.clone(),
                                format!("{}: {words}", c.name),
                            )
                            .flex_1(),
                        )
                        .on_click(move |_, _, cx| {
                            if crate::ui::markdown::is_web(&link) {
                                cx.open_url(&link)
                            }
                        })
                        .into_any_element(),
                );
            }
        }
        out
    }
}
