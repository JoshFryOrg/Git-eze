//! A pull request's Commits and Files tabs.

use super::*;
use crate::ui::zoom::px;

impl Tab {
    /// Commits by day, oldest first as the provider lists them; each jumps to the graph, and a
    /// commit with more than a subject unfolds its whole message.
    pub(super) fn render_pr_commits(
        &self,
        view: &PrView,
        d: &PrDetail,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let mut out = Vec::new();
        let mut last_day = String::new();
        for (i, c) in d.commits.iter().enumerate() {
            let day = c.date.get(..10).unwrap_or_default().to_string();
            if !day.is_empty() && day != last_day {
                out.push(
                    div()
                        .pt_1()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.muted_foreground)
                        .child(day.clone())
                        .into_any_element(),
                );
                last_day = day;
            }
            let has_body = !c.body.is_empty();
            let open = view.unfolded.contains(&c.id);
            let toggle_id = c.id.clone();
            let who = c
                .authors
                .first()
                .map(|a| {
                    if a.login.is_empty() {
                        a.name.clone()
                    } else {
                        a.login.clone()
                    }
                })
                .unwrap_or_default();
            let oid = c.id.clone();
            out.push(
                div()
                    .id(("pr-commit-row", i))
                    .flex()
                    .min_h(rems(crate::ui::layout::ROW_BUTTON_H))
                    .items_center()
                    .gap_2()
                    .radius_row()
                    .cursor_pointer()
                    .hover(|d| d.bg(theme.list_hover))
                    .tooltip(crate::ui::menus::tip(s::SHOW_IN_GRAPH))
                    .on_click(cx.listener(move |this, _, _, cx| this.jump_to_rev(oid.clone(), cx)))
                    .child(self.login_face(&who, px(16.), &theme))
                    .child(clip(("pr-commit", i), c.subject.clone()).flex_1())
                    .when(has_body, |row| {
                        row.child(
                            crate::ui::button::icon(
                                ("pr-commit-unfold", i),
                                if open {
                                    crate::ui::icons::DISCLOSURE_OPEN
                                } else {
                                    crate::ui::icons::DISCLOSURE_CLOSED
                                },
                                if open {
                                    s::COMMIT_FOLD_TIP
                                } else {
                                    s::COMMIT_UNFOLD_TIP
                                },
                                false,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.toggle_commit_message(&toggle_id, cx)
                                },
                            )),
                        )
                    })
                    .child(
                        clip(("pr-commit-by", i), who)
                            .flex_shrink(1.)
                            .max_w(px(140.))
                            .text_xs()
                            .text_color(theme.muted_foreground),
                    )
                    .child(
                        div()
                            .flex_none()
                            .font_family(theme.mono_font_family.clone())
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(c.id.chars().take(8).collect::<String>()),
                    )
                    .into_any_element(),
            );
            if open && has_body {
                out.push(
                    div()
                        .id(("pr-commit-body", i))
                        .pl_4()
                        .pb_1()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .font_family(theme.mono_font_family.clone())
                        .whitespace_normal()
                        .child(c.body.clone())
                        .into_any_element(),
                );
            }
        }
        out
    }

    pub(super) fn toggle_commit_message(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(v) = self.pr_view.as_mut() {
            if !v.unfolded.remove(id) {
                v.unfolded.insert(id.to_string());
            }
            cx.notify();
        }
    }

    /// Files changed: each opens in the diff view (with its line comments) once the commits are
    /// on this computer.
    pub(super) fn render_pr_files(
        &self,
        view: &PrView,
        d: &PrDetail,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let mut out = Vec::new();
        if view.needs_fetch {
            let n = d.number;
            out.push(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .child(s::PR_FILES_NOT_LOCAL),
                    )
                    .child(
                        crate::ui::button::secondary("pr-fetch", crate::ui::button::Size::Small)
                            .label(s::PR_GET_COMMITS)
                            .disabled(self.busy)
                            .on_click(
                                cx.listener(move |this, _, w, cx| this.fetch_pr_commits(n, w, cx)),
                            ),
                    )
                    .into_any_element(),
            );
        }
        let stats: HashMap<&str, (u64, u64)> = d
            .files
            .iter()
            .map(|f| (f.path.as_str(), (f.additions, f.deletions)))
            .collect();
        let commented: std::collections::HashSet<&str> =
            view.comments.iter().map(|c| c.path.as_str()).collect();
        match &view.files {
            Some(files) => {
                out.push(
                    div()
                        .flex()
                        .justify_end()
                        .child(self.view_toggle(cx))
                        .into_any_element(),
                );
                // Path view: one row each; Tree view: folders first, files below them.
                let descending = self.settings.files_descending;
                let order: Vec<(usize, Option<(usize, String)>)> = if self.tree_view {
                    crate::app::file_tree::build_in(
                        files.iter().map(|f| f.path.as_str()),
                        descending,
                    )
                    .into_iter()
                    .map(|r| match r {
                        crate::app::file_tree::TreeRow::Folder { depth, name, .. } => {
                            (usize::MAX, Some((depth, name)))
                        }
                        crate::app::file_tree::TreeRow::File { depth, index, .. } => {
                            (index, Some((depth, String::new())))
                        }
                    })
                    .collect()
                } else {
                    let mut order: Vec<_> = (0..files.len()).map(|i| (i, None)).collect();
                    if descending {
                        order.sort_by(|a, b| files[b.0].path.cmp(&files[a.0].path));
                    }
                    order
                };
                for (row, (i, tree)) in order.into_iter().enumerate() {
                    let depth = tree.as_ref().map_or(0, |(d, _)| *d);
                    if i == usize::MAX {
                        let name = tree.map(|(_, n)| n).unwrap_or_default();
                        out.push(
                            clip(("pr-folder", row), format!("{name}/"))
                                .pl(px(12. * depth as f32))
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.muted_foreground)
                                .into_any_element(),
                        );
                        continue;
                    }
                    let f = &files[i];
                    let shown = if tree.is_some() {
                        f.path.rsplit('/').next().unwrap_or(&f.path).to_string()
                    } else {
                        f.path.clone()
                    };
                    let src = PatchSource::Range {
                        base: d.base_sha.clone(),
                        head: d.head_sha.clone(),
                        file: f.clone(),
                    };
                    let stat = stats
                        .get(f.path.as_str())
                        .map(|(a, r)| format!("+{a} −{r}"))
                        .unwrap_or_default();
                    out.push(
                        div()
                            .id(("pr-file", i))
                            .flex()
                            .items_center()
                            .gap_2()
                            .pl(px(12. * depth as f32))
                            .radius_row()
                            .cursor_pointer()
                            .hover(|d| d.bg(theme.list_hover))
                            .child(crate::ui::status::mark(&f.status.to_string(), &theme))
                            .child(
                                clip_with_tip(("pr-file-path", i), shown, f.path.clone()).flex_1(),
                            )
                            .when(commented.contains(f.path.as_str()), |d| {
                                d.child(
                                    div()
                                        .flex_none()
                                        .text_xs()
                                        .text_color(theme.warning)
                                        .child("✎"),
                                )
                            })
                            .child(
                                div()
                                    .flex_none()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(stat),
                            )
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.open_diff(src.clone(), cx)),
                            )
                            .into_any_element(),
                    );
                }
            }
            None => {
                for (i, f) in d.files.iter().enumerate() {
                    out.push(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(clip(("pr-file-path", i), f.path.clone()).flex_1())
                            .child(
                                div()
                                    .flex_none()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(format!("+{} −{}", f.additions, f.deletions)),
                            )
                            .into_any_element(),
                    );
                }
            }
        }
        out
    }
}
