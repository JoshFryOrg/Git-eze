//! The GitHub sections in the left panel and the pull request view.

use super::*;
use crate::ui::zoom::px;

impl Tab {
    /// The PULL REQUESTS and ISSUES sections of the left panel, in that pair: the panel lists
    /// Issues above Pull requests (maintainer, 2026-12-18).
    pub(in crate::ui::tab) fn render_github_sections(
        &self,
        cx: &mut Context<Self>,
    ) -> (Vec<AnyElement>, Vec<AnyElement>) {
        let theme = cx.theme().clone();
        let Some(state) = self.repo.as_ref() else {
            return (Vec::new(), Vec::new());
        };
        let g = &state.github;
        let header = |title: String, id: &'static str, cx: &mut Context<Self>| {
            let (key, icon) = if id == "gh-pr-head" {
                ("prs", crate::ui::icons::PULL_REQUEST)
            } else {
                ("issues", crate::ui::icons::ISSUE)
            };
            self.section_header(key, icon, title, cx)
                .when(
                    id == "gh-issue-head" && self.forge_capabilities().issue_view,
                    |d| {
                        d.child(crate::ui::toolbar::pointer(
                            crate::ui::button::ghost(
                                "gh-new-issue",
                                crate::ui::button::Size::Small,
                            )
                            .icon(crate::ui::icons::NEW_ISSUE)
                            .tooltip(s::NEW_ISSUE)
                            .on_click(cx.listener(|this, _, w, cx| this.new_issue_dialog(w, cx))),
                            true,
                        ))
                    },
                )
                .when(id == "gh-pr-head", |d| {
                    d.child(crate::ui::toolbar::pointer(
                        crate::ui::button::ghost("gh-refresh", crate::ui::button::Size::Small)
                            .icon(crate::ui::icons::REFRESH)
                            .tooltip(s::GH_REFRESH_TIP)
                            .disabled(g.loading)
                            .on_click(cx.listener(|this, _, _, cx| this.refresh_github(true, cx))),
                        !(g.loading),
                    ))
                })
        };
        // Not a GitHub repository: no pull request section at all, rather than a note saying so.
        if matches!(
            &g.availability,
            Some(other) if !matches!(
                other,
                Availability::Ready { .. } | Availability::Missing | Availability::SignedOut
            )
        ) {
            return (Vec::new(), Vec::new());
        }
        let mut out: Vec<AnyElement> = Vec::new();
        let filtered = g.filtered(self.pr_filter);
        out.push(
            header(
                crate::msg!("pull-requests-count", count = g.prs.len()),
                "gh-pr-head",
                cx,
            )
            .into_any_element(),
        );
        let note =
            |id: &'static str, text: &'static str| crate::ui::pattern::note(id, text, &theme);
        match &g.availability {
            None => {
                out.push(crate::ui::pattern::loading(s::GH_LOADING, cx).into_any_element());
                return (out, Vec::new());
            }
            Some(Availability::Ready { .. }) => {}
            Some(other) => {
                let missing = matches!(other, Availability::Missing);
                let git_login = self.forge_capabilities().git_credentials;
                let text = if git_login {
                    s::FORGE_GIT_LOGIN_NEEDED
                } else if missing {
                    s::GH_MISSING
                } else {
                    s::GH_SIGNED_OUT
                };
                let action = if git_login {
                    crate::ui::button::secondary("forge-git-login", crate::ui::button::Size::Small)
                        .label(s::FORGE_GIT_LOGIN_CHOOSE)
                        .on_click(cx.listener(|this, _, w, cx| this.open_git_login_settings(w, cx)))
                } else if missing {
                    crate::ui::button::secondary("gh-recheck", crate::ui::button::Size::Small)
                        .label(s::GH_CHECK_AGAIN)
                        .on_click(cx.listener(|this, _, _, cx| this.recheck_github(cx)))
                } else {
                    crate::ui::button::secondary("gh-open-accounts", crate::ui::button::Size::Small)
                        .label(s::SI_TITLE)
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.open_sign_in(Some(super::signin_dialog::After::GitHub), w, cx)
                        }))
                };
                out.push(
                    crate::ui::pattern::banner(crate::ui::pattern::Tone::Warning, cx)
                        .flex_col()
                        .items_start()
                        .gap_1()
                        .px_2()
                        .radius_box()
                        .child(div().text_xs().child(text))
                        .child(crate::ui::toolbar::pointer(action, true))
                        .into_any_element(),
                );
                return (out, Vec::new());
            }
        }
        let filter_button = |id: &'static str,
                             label: &'static str,
                             tip: &'static str,
                             f: PrFilter,
                             cx: &mut Context<Self>| {
            // One of a group: the shared `choice` look (the chosen one primary), like Path / Tree.
            crate::ui::button::choice(id, self.pr_filter == f, crate::ui::button::Size::Small)
                .label(label)
                .tooltip(tip)
                .on_click(cx.listener(move |this, _, _, cx| this.set_pr_filter(f, cx)))
        };
        // A folded section hides its filters, age and notes with its rows (maintainer,
        // 2026-12-18).
        let prs_open = self.section_open("prs");
        if prs_open {
            out.push(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_1()
                    .px_1()
                    .child(filter_button(
                        "prf-assigned",
                        s::PR_ASSIGNED.get(),
                        s::PR_ASSIGNED_TIP.get(),
                        PrFilter::Assigned,
                        cx,
                    ))
                    .child(filter_button(
                        "prf-review",
                        s::PR_REVIEW.get(),
                        s::PR_REVIEW_TIP.get(),
                        PrFilter::ReviewRequested,
                        cx,
                    ))
                    .child(filter_button(
                        "prf-all",
                        s::PR_ALL.get(),
                        s::PR_ALL_TIP.get(),
                        PrFilter::All,
                        cx,
                    ))
                    .into_any_element(),
            );
            let mut age = g
                .updated
                .map(|u| age_text(github_state::age(u.elapsed())))
                .unwrap_or_default();
            if g.loading && g.updated.is_none() {
                age = s::GH_LOADING.into();
            }
            if !age.is_empty() {
                out.push(
                    clip("gh-age", age)
                        .px_2()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .into_any_element(),
                );
            }
            if g.offline {
                out.push(
                    clip("gh-offline", s::GH_OFFLINE)
                        .px_2()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .into_any_element(),
                );
            }
            if let Some(e) = &g.error {
                out.push(
                    clip("gh-error", e.clone())
                        .px_2()
                        .text_xs()
                        .text_color(theme.danger)
                        .into_any_element(),
                );
            }
            if filtered.is_empty() && g.updated.is_some() {
                out.push(note("gh-no-prs", s::NO_PRS.get()).into_any_element());
            }
        }
        let open = self.pr_view.as_ref().map(|v| v.number);
        let filtered = if prs_open { filtered } else { Vec::new() };
        for (i, pr) in filtered.into_iter().enumerate() {
            out.push(self.pr_row(i, pr, open == Some(pr.number), cx));
        }

        let prs = std::mem::take(&mut out);
        out.push(
            header(
                crate::msg!("issues-count", count = g.issues.len()),
                "gh-issue-head",
                cx,
            )
            .into_any_element(),
        );
        let filtered_issues: Vec<forge_api::Issue> = crate::app::github_state::filter_issues(
            &g.issues,
            &g.closed_issues,
            g.login().unwrap_or(""),
            self.issue_filter,
        )
        .into_iter()
        .cloned()
        .collect();
        if self.section_open("issues") && self.forge_capabilities().issue_view {
            out.push(self.render_issue_filters(cx));
        }
        if filtered_issues.is_empty() && g.updated.is_some() && self.section_open("issues") {
            let text = if self.issue_filter == crate::app::github_state::IssueFilter::Open {
                s::NO_ISSUES
            } else {
                s::NO_ISSUES_HERE
            };
            out.push(note("gh-no-issues", text.get()).into_any_element());
        }
        let issues: &[forge_api::Issue] = if self.section_open("issues") {
            &filtered_issues
        } else {
            &[]
        };
        let open_issue = self.issue_view.as_ref().map(|v| v.number);
        for (i, depth) in crate::app::github_state::issue_tree(issues) {
            let issue = &issues[i];
            let url = issue.url.clone();
            let (u1, u2, n) = (url, issue.url.clone(), issue.number);
            out.push(
                div()
                    .id(("issue", i))
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .pl(px(8. + 12. * depth as f32))
                    .radius_row()
                    .cursor_pointer()
                    .hover(|d| d.bg(theme.list_hover))
                    .child(
                        div()
                            .flex_none()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(format!("#{n}")),
                    )
                    .child(clip(("issue-title", i), issue.title.clone()).flex_1())
                    .when(open_issue == Some(n), |d| d.bg(theme.list_active))
                    .on_click(cx.listener(move |this, _, _, cx| this.open_issue(n, cx)))
                    .context_menu(crate::ui::menus::full(move |menu: PopupMenu, _, _| {
                        let (a, b) = (u1.clone(), u2.clone());
                        menu.item(
                            crate::ui::menus::item(s::OPEN_IN_BROWSER)
                                .on_click(move |_, _, cx| cx.open_url(&a)),
                        )
                        .item(
                            crate::ui::menus::item(s::COPY_LINK).on_click(move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(b.clone()))
                            }),
                        )
                        .item(
                            crate::ui::menus::item(s::COPY_CLOSES).on_click(move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(format!(
                                    "Closes #{n}"
                                )))
                            }),
                        )
                    }))
                    .into_any_element(),
            );
        }
        (prs, out)
    }

    /// The ACTIONS section: the CI runs on the checked-out branch's latest commit, the
    /// Checks button's list, each opening its log, and the button that starts one by hand. Shown
    /// when there are runs, or when one can be started.
    pub(in crate::ui::tab) fn render_actions(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(state) = self.repo.as_ref() else {
            return Vec::new();
        };
        let runs = &state.github.head_runs;
        let able = self.forge_capabilities().start_runs && state.github.login().is_some();
        if runs.is_empty() && !able {
            return Vec::new();
        }
        let theme = cx.theme().clone();
        let mut out = vec![
            self.section_header(
                "actions",
                crate::ui::icons::ACTIONS,
                crate::msg!("actions-count", count = runs.len()),
                cx,
            )
            .when(able, |d| {
                d.child(crate::ui::toolbar::pointer(
                    crate::ui::button::ghost("start-run", crate::ui::button::Size::Small)
                        .icon(crate::ui::icons::START_RUN)
                        .tooltip(s::CMD_START_RUN)
                        .on_click(cx.listener(|t, _, w, cx| {
                            // The header under it folds the section.
                            cx.stop_propagation();
                            t.open_start_run(None, w, cx);
                        })),
                    true,
                ))
            })
            .into_any_element(),
        ];
        if !self.section_open("actions") {
            return out;
        }
        for (i, r) in runs.iter().enumerate() {
            let (glyph, colour, words) = super::check_look(r.check_state(), &theme);
            let run = r.clone();
            out.push(
                div()
                    .id(("action-run", i))
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .radius_row()
                    .cursor_pointer()
                    .hover(|d| d.bg(theme.list_hover))
                    .child(div().flex_none().text_color(colour).child(glyph))
                    .child(
                        clip_with_tip(
                            ("action-name", i),
                            r.pipeline.clone(),
                            format!("{} · {words}", r.pipeline),
                        )
                        .flex_1(),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.open_run_log(run.clone(), cx)))
                    .into_any_element(),
            );
        }
        out
    }

    pub(in crate::ui::tab) fn pr_row(
        &self,
        i: usize,
        pr: &PullRequest,
        active: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let (glyph, colour, check_words) = check_look(pr.checks(), &theme);
        let mut tip = format!(
            "#{} {}\n{}",
            pr.number,
            pr.title,
            crate::msg!("pr-by-login", login = pr.author.login)
        );
        if pr.is_draft {
            tip.push_str(&format!("\n{}", s::DRAFT));
        }
        tip.push_str(&format!("\n{check_words}"));
        if let Some(r) = review_words(&pr.review_decision) {
            tip.push_str(&format!("\n{r}"));
        }
        let number = pr.number;
        let url = pr.url.clone();
        let weak = cx.entity().downgrade();
        div()
            .id(("pr", i))
            .flex()
            .items_center()
            .gap_1()
            .px_2()
            .radius_row()
            .cursor_pointer()
            .when(active, |d| d.bg(theme.list_active))
            .hover(|d| d.bg(theme.list_hover))
            .child(div().flex_none().w(px(10.)).text_color(colour).child(glyph))
            .child(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(format!("#{number}")),
            )
            .child(
                clip_with_tip(("pr-title", i), pr.title.clone(), tip)
                    .flex_1()
                    .when(pr.is_draft, |d| d.text_color(theme.muted_foreground)),
            )
            .when(pr.is_draft, |d| {
                d.child(
                    div()
                        .flex_none()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(s::DRAFT),
                )
            })
            .when(pr.review_decision == "APPROVED", |d| {
                d.child(
                    div()
                        .flex_none()
                        .text_xs()
                        .text_color(theme.success)
                        .child("✓"),
                )
            })
            .when(pr.review_decision == "CHANGES_REQUESTED", |d| {
                d.child(
                    div()
                        .flex_none()
                        .text_xs()
                        .text_color(theme.danger)
                        .child("±"),
                )
            })
            .on_click(cx.listener(move |this, _, _, cx| this.open_pr(number, cx)))
            .context_menu(crate::ui::menus::full(move |menu: PopupMenu, _, _| {
                let (w1, w2, u1, u2) = (weak.clone(), weak.clone(), url.clone(), url.clone());
                menu.item(
                    crate::ui::menus::item(s::OPEN_PR).on_click(move |_, _, cx| {
                        let _ = w1.update(cx, |this, cx| this.open_pr(number, cx));
                    }),
                )
                .item(
                    crate::ui::menus::item(s::CHECKOUT_PR).on_click(move |_, window, cx| {
                        let _ = w2.update(cx, |this, cx| this.checkout_pr(number, window, cx));
                    }),
                )
                .item(
                    crate::ui::menus::item(s::OPEN_IN_BROWSER)
                        .on_click(move |_, _, cx| cx.open_url(&u1)),
                )
                .item(
                    crate::ui::menus::item(s::COPY_LINK).on_click(move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(u2.clone()))
                    }),
                )
            }))
            .into_any_element()
    }
}
