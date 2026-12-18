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
                format!("{} ({})", s::PULL_REQUESTS, g.prs.len()),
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
                        s::PR_ASSIGNED,
                        s::PR_ASSIGNED_TIP,
                        PrFilter::Assigned,
                        cx,
                    ))
                    .child(filter_button(
                        "prf-review",
                        s::PR_REVIEW,
                        s::PR_REVIEW_TIP,
                        PrFilter::ReviewRequested,
                        cx,
                    ))
                    .child(filter_button(
                        "prf-all",
                        s::PR_ALL,
                        s::PR_ALL_TIP,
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
                out.push(note("gh-no-prs", s::NO_PRS).into_any_element());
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
                format!("{} ({})", s::ISSUES, g.issues.len()),
                "gh-issue-head",
                cx,
            )
            .into_any_element(),
        );
        if g.issues.is_empty() && g.updated.is_some() && self.section_open("issues") {
            out.push(note("gh-no-issues", s::NO_ISSUES).into_any_element());
        }
        let issues: &[forge_api::Issue] = if self.section_open("issues") {
            &g.issues
        } else {
            &[]
        };
        for (i, depth) in crate::app::github_state::issue_tree(issues) {
            let issue = &issues[i];
            let url = issue.url.clone();
            let (u1, u2, n) = (url.clone(), url.clone(), issue.number);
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
                    .on_click(move |_, _, cx| cx.open_url(&url))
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
    /// Checks button's list, each opening its log in the browser. Shown only when there are runs.
    pub(in crate::ui::tab) fn render_actions(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(state) = self.repo.as_ref() else {
            return Vec::new();
        };
        let runs = &state.github.head_runs;
        if runs.is_empty() {
            return Vec::new();
        }
        let theme = cx.theme().clone();
        let mut out = vec![
            self.section_header(
                "actions",
                crate::ui::icons::ACTIONS,
                format!("{} ({})", s::ACTIONS, runs.len()),
                cx,
            )
            .into_any_element(),
        ];
        if !self.section_open("actions") {
            return out;
        }
        for (i, r) in runs.iter().enumerate() {
            let (glyph, colour, words) = super::check_look(r.check_state(), &theme);
            let url = r.url.clone();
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
                    .on_click(move |_, _, cx| cx.open_url(&url))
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
            "#{} {}\n{} {}",
            pr.number,
            pr.title,
            s::PR_BY,
            pr.author.login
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

    /// The pull request in the centre: header and actions, description, reviewers, checks,
    /// commits and files (each opening in the diff view once its commits are here).
    pub(in crate::ui::tab) fn render_pr(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let view = self.pr_view.as_ref().expect("pull request open");
        let number = view.number;
        let busy = self.busy || self.progress.is_some();
        let mut pane = div()
            .id("pr-view")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scrollbar()
            .p_3()
            .flex()
            .flex_col()
            .gap_2();
        let close = crate::ui::button::icon("pr-close", crate::ui::icons::CLOSE, s::CLOSE, false)
            .on_click(cx.listener(|this, _, _, cx| this.close_pr(cx)));
        let Some(d) = view.detail.as_ref() else {
            let text = view.error.clone().unwrap_or_else(|| s::PR_LOADING.into());
            return pane
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(if view.error.is_some() {
                            div().flex_1().child(text)
                        } else {
                            crate::ui::pattern::loading(text, cx).flex_1()
                        })
                        .child(close),
                )
                .into_any_element();
        };
        let heading = |t: &'static str| {
            div()
                .pt_2()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.muted_foreground)
                .child(t)
        };
        // Header.
        let mut meta = format!(
            "{} {}  ·  {} {} ← {}",
            s::PR_BY,
            d.author.login,
            s::PR_INTO,
            d.base_branch,
            d.head_branch
        );
        if d.from_fork {
            meta.push_str(&format!(" ({})", s::PR_FROM_FORK));
        }
        if let Some(r) = review_words(&d.review_decision) {
            meta.push_str(&format!("  ·  {r}"));
        }
        let url = d.url.clone();
        let draft = d.is_draft;
        pane = pane
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(self.login_face(&d.author.login, px(28.), &theme))
                    .child(
                        clip("pr-heading", format!("#{} {}", d.number, d.title))
                            .flex_1()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .when(draft, |el| {
                        el.child(
                            div()
                                .flex_none()
                                .px_1()
                                .radius_row()
                                .border_1()
                                .border_color(theme.border)
                                .text_xs()
                                .child(s::DRAFT),
                        )
                    })
                    .child(close),
            )
            .child(
                clip("pr-meta", meta)
                    .text_xs()
                    .text_color(theme.muted_foreground),
            );
        // Actions.
        let caps = self.forge_capabilities();
        let weak = cx.entity().downgrade();
        let act = |id: &'static str,
                   label: &'static str,
                   f: fn(&mut Tab, u64, &mut Window, &mut Context<Tab>)| {
            let weak = weak.clone();
            crate::ui::button::secondary(id, crate::ui::button::Size::Small)
                .label(label)
                .disabled(busy)
                .on_click(move |_, window, cx| {
                    let _ = weak.update(cx, |this, cx| f(this, number, window, cx));
                })
        };
        pane = pane.child(
            div()
                .flex()
                .flex_wrap()
                .gap_1()
                .child(act("pr-checkout", s::CHECKOUT_PR, Tab::checkout_pr))
                .child(crate::ui::toolbar::pointer(
                    crate::ui::button::secondary("pr-browser", crate::ui::button::Size::Small)
                        .label(s::OPEN_IN_BROWSER)
                        .on_click(move |_, _, cx| cx.open_url(&url)),
                    true,
                ))
                .child(act("pr-merge", s::MERGE_PR, Tab::merge_pr_dialog).disabled(busy || draft))
                .child(if draft {
                    act("pr-ready", s::MARK_READY, |t, n, w, cx| {
                        t.set_pr_draft(n, false, w, cx)
                    })
                } else {
                    act("pr-draft", s::TO_DRAFT, |t, n, w, cx| {
                        t.set_pr_draft(n, true, w, cx)
                    })
                })
                .child(act("pr-comment", s::COMMENT, Tab::comment_pr))
                // N3a: approve and request changes follow the provider's capabilities.
                .when(caps.reviews, |d| {
                    d.child(act("pr-approve", s::APPROVE, |t, n, w, cx| {
                        t.review_pr(n, ReviewKind::Approve, w, cx)
                    }))
                })
                .when(caps.reviews && caps.request_changes, |d| {
                    d.child(act("pr-changes", s::REQUEST_CHANGES, |t, n, w, cx| {
                        t.review_pr(n, ReviewKind::RequestChanges, w, cx)
                    }))
                }),
        );
        if let Some(e) = &view.error {
            pane = pane.child(div().text_color(theme.danger).child(e.clone()));
        }
        // Description.
        let lines = text::markdown_lite(&d.body);
        pane = pane.child(heading(s::PR_BODY));
        if lines.is_empty() {
            pane = pane.child(
                div()
                    .text_color(theme.muted_foreground)
                    .child(s::DESCRIPTION_NONE),
            );
        }
        let mut body = div().flex().flex_col().min_w_0();
        for line in lines {
            body = body.child(match line {
                Line::Heading(t) => div().pt_1().font_weight(FontWeight::SEMIBOLD).child(t),
                Line::Bullet(t) => div()
                    .flex()
                    .gap_1()
                    .child(div().flex_none().child("•"))
                    .child(div().min_w_0().child(t)),
                Line::Code(t) => div()
                    .px_2()
                    .bg(theme.muted)
                    .font_family(theme.mono_font_family.clone())
                    .text_xs()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(t),
                Line::Text(t) => div().min_w_0().child(t),
                Line::Blank => div().h_2(),
            });
        }
        pane = pane.child(body);
        // Reviewers and labels.
        pane = pane.child(heading(s::REVIEWERS));
        if d.reviews.is_empty() && d.review_requests.is_empty() {
            pane = pane.child(
                div()
                    .text_color(theme.muted_foreground)
                    .child(s::NO_REVIEWERS),
            );
        }
        for (i, r) in d.reviews.iter().enumerate() {
            let words = match r.state.as_str() {
                "APPROVED" => s::REVIEW_APPROVED.to_string(),
                "CHANGES_REQUESTED" => s::REVIEW_CHANGES.to_string(),
                other => other.to_lowercase().replace('_', " "),
            };
            pane = pane.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(self.login_face(&r.author.login, px(18.), &theme))
                    .child(
                        clip(
                            ("pr-reviewer", i),
                            format!("{}  ·  {words}", r.author.login),
                        )
                        .flex_1(),
                    ),
            );
        }
        for (i, r) in d.review_requests.iter().enumerate() {
            pane = pane.child(
                clip(
                    ("pr-requested", i),
                    format!("{}  ·  {}", r.who(), s::REVIEW_PENDING),
                )
                .text_color(theme.muted_foreground),
            );
        }
        if !d.labels.is_empty() {
            let names: Vec<&str> = d.labels.iter().map(|l| l.as_str()).collect();
            pane = pane
                .child(heading(s::LABELS))
                .child(clip("pr-labels", names.join(", ")));
        }
        // Checks.
        pane = pane.child(heading(s::CHECKS));
        if view.checks.is_empty() {
            pane = pane.child(
                div()
                    .text_color(theme.muted_foreground)
                    .child(s::CHECKS_NONE),
            );
        }
        for (i, c) in view.checks.iter().enumerate() {
            let (glyph, colour, words) = check_look(c.check_state(), &theme);
            let link = c.link.clone();
            let name = if c.pipeline.is_empty() {
                c.name.clone()
            } else {
                format!("{} / {}", c.pipeline, c.name)
            };
            pane = pane.child(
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
                            name.clone(),
                            format!("{name}: {words}"),
                        )
                        .flex_1(),
                    )
                    .on_click(move |_, _, cx| {
                        if !link.is_empty() {
                            cx.open_url(&link)
                        }
                    }),
            );
        }
        // Commits.
        pane = pane.child(heading(s::COMMITS));
        for (i, c) in d.commits.iter().enumerate() {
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
            pane = pane.child(
                div()
                    .id(("pr-commit-row", i))
                    .flex()
                    .items_center()
                    .gap_2()
                    .radius_row()
                    .cursor_pointer()
                    .hover(|d| d.bg(theme.list_hover))
                    .tooltip(crate::ui::menus::tip(s::SHOW_IN_GRAPH))
                    .on_click(cx.listener(move |this, _, _, cx| this.jump_to_rev(oid.clone(), cx)))
                    .child(
                        div()
                            .flex_none()
                            .font_family(theme.mono_font_family.clone())
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(c.id.chars().take(8).collect::<String>()),
                    )
                    .child(clip(("pr-commit", i), c.subject.clone()).flex_1())
                    .child(
                        clip(("pr-commit-by", i), who)
                            .flex_shrink(1.)
                            .max_w(px(140.))
                            .text_xs()
                            .text_color(theme.muted_foreground),
                    ),
            );
        }
        // N3a: comments on lines.
        if caps.inline_comments {
            pane = pane.child(heading(s::LINE_COMMENTS));
            pane = pane.children(self.render_line_comments(view, &theme, cx));
        }
        // Files.
        pane = pane.child(heading(s::FILES_CHANGED));
        if view.needs_fetch {
            pane = pane.child(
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
                    .child(act("pr-fetch", s::PR_GET_COMMITS, Tab::fetch_pr_commits)),
            );
        }
        let stats: HashMap<&str, (u64, u64)> = d
            .files
            .iter()
            .map(|f| (f.path.as_str(), (f.additions, f.deletions)))
            .collect();
        match &view.files {
            Some(files) => {
                for (i, f) in files.iter().enumerate() {
                    let src = PatchSource::Range {
                        base: d.base_sha.clone(),
                        head: d.head_sha.clone(),
                        file: f.clone(),
                    };
                    let stat = stats
                        .get(f.path.as_str())
                        .map(|(a, r)| format!("+{a} −{r}"))
                        .unwrap_or_default();
                    pane = pane.child(
                        div()
                            .id(("pr-file", i))
                            .flex()
                            .items_center()
                            .gap_2()
                            .radius_row()
                            .cursor_pointer()
                            .hover(|d| d.bg(theme.list_hover))
                            .child(crate::ui::status::mark(&f.status.to_string(), &theme))
                            .child(clip(("pr-file-path", i), f.path.clone()).flex_1())
                            .child(
                                div()
                                    .flex_none()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(stat),
                            )
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.open_diff(src.clone(), cx)),
                            ),
                    );
                }
            }
            None => {
                for (i, f) in d.files.iter().enumerate() {
                    pane = pane.child(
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
                            ),
                    );
                }
            }
        }
        pane.into_any_element()
    }
}
