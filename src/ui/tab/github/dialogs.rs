//! Pull request dialogs: merge, comment, review and start a pull request.

use super::*;
use crate::ui::zoom::px;

impl Tab {
    pub(in crate::ui::tab) fn merge_pr_dialog(
        &mut self,
        number: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Only the ways this repository allows (read with the pull request).
        let allowed: Vec<MergeMethod> = self
            .pr_view
            .as_ref()
            .map(|v| v.merge_methods.clone())
            .filter(|m| !m.is_empty())
            .unwrap_or_else(|| MergeMethod::ALL.to_vec());
        let method = Rc::new(Cell::new(allowed[0]));
        let delete = Rc::new(Cell::new(true));
        let weak = cx.entity().downgrade();
        let title = self
            .pr_view
            .as_ref()
            .and_then(|v| v.detail.as_ref())
            .map(|d| format!("#{} {}", d.number, d.title))
            .unwrap_or_else(|| format!("#{number}"));
        window.open_alert_dialog(cx, move |alert, _, _| {
            let (m, d, weak) = (method.clone(), delete.clone(), weak.clone());
            let choice = |id: &'static str, label: &'static str, which: MergeMethod| {
                let m = m.clone();
                crate::ui::button::secondary(id, crate::ui::button::Size::Small)
                    .label(label)
                    .selected(m.get() == which)
                    .on_click(move |_, window, _| {
                        m.set(which);
                        window.refresh();
                    })
            };
            let d2 = d.clone();
            alert
                .title(s::MERGE_PR_TITLE)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .w_full()
                        .child(clip("merge-pr-name", title.clone()))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_1()
                                .when(allowed.contains(&MergeMethod::Merge), |d| {
                                    d.child(choice(
                                        "m-merge",
                                        s::MERGE_METHOD_MERGE.get(),
                                        MergeMethod::Merge,
                                    ))
                                })
                                .when(allowed.contains(&MergeMethod::Squash), |d| {
                                    d.child(choice(
                                        "m-squash",
                                        s::MERGE_METHOD_SQUASH.get(),
                                        MergeMethod::Squash,
                                    ))
                                })
                                .when(allowed.contains(&MergeMethod::Rebase), |d| {
                                    d.child(choice(
                                        "m-rebase",
                                        s::MERGE_METHOD_REBASE.get(),
                                        MergeMethod::Rebase,
                                    ))
                                }),
                        )
                        .child(
                            Checkbox::new("m-delete")
                                .label(s::MERGE_DELETE_BRANCH)
                                .checked(d.get())
                                .on_click(move |c: &bool, window, _| {
                                    d2.set(*c);
                                    window.refresh();
                                }),
                        ),
                )
                .confirm()
                .ok_text(s::MERGE_PR_OK)
                .ok_variant(ButtonVariant::Danger)
                .cancel_text(s::CANCEL)
                .on_ok(move |_, window, cx| {
                    let (method, delete) = (m.get(), d.get());
                    let _ = weak.update(cx, |this, cx| {
                        this.gh_action(window, cx, s::GH_DONE.into(), move |gh| async move {
                            gh.merge(number, method, delete).await
                        });
                    });
                    true
                })
        });
    }

    /// [`Self::text_dialog`] with its text filled in (a suggested change starts from the lines).
    pub(in crate::ui::tab) fn text_dialog_filled(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        words: (&'static str, &'static str, &'static str),
        required: Option<&'static str>,
        initial: Option<String>,
        on_ok: impl Fn(&mut Self, String, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let (title, placeholder, ok) = words;
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(4, 12)
                .placeholder(placeholder)
        });
        if let Some(t) = initial {
            input.update(cx, |i, cx| i.set_value(t, window, cx));
        }
        let weak = cx.entity().downgrade();
        let on_ok = Rc::new(on_ok);
        let field = input.clone();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let (weak, on_ok, input) = (weak.clone(), on_ok.clone(), input.clone());
            alert
                .title(title)
                .child(div().w_full().child(Textarea::new(&input)))
                .confirm()
                .ok_text(ok)
                .ok_variant(ButtonVariant::Primary)
                .cancel_text(s::CANCEL)
                .on_ok(move |_, window, cx| {
                    let text = input.read(cx).value().trim().to_string();
                    if text.is_empty()
                        && let Some(why) = required
                    {
                        let _ = weak.update(cx, |this, cx| {
                            this.op_error = Some(why.into());
                            cx.notify();
                        });
                        return true;
                    }
                    let _ = weak.update(cx, |this, cx| on_ok(this, text, window, cx));
                    true
                })
        });
        field.update(cx, |i, cx| i.focus(window, cx));
    }

    pub(in crate::ui::tab) fn review_pr(
        &mut self,
        number: u64,
        kind: ReviewKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (words, required) = match kind {
            ReviewKind::Approve => (
                (
                    s::APPROVE_TITLE.get(),
                    s::APPROVE_PLACEHOLDER.get(),
                    s::SEND.get(),
                ),
                None,
            ),
            ReviewKind::RequestChanges => (
                (
                    s::REQUEST_CHANGES_TITLE.get(),
                    s::COMMENT_PLACEHOLDER.get(),
                    s::SEND.get(),
                ),
                Some(s::CHANGES_NEED_TEXT.get()),
            ),
        };
        self.text_dialog(window, cx, words, required, move |this, body, w, cx| {
            this.gh_action(w, cx, s::GH_DONE.into(), move |gh| async move {
                gh.review(number, kind, &body).await
            })
        });
    }

    /// From a branch's menu: reads the commits it would contain, then opens the dialog with the
    /// title and description filled in from them.
    pub(in crate::ui::tab) fn start_pull_request(
        &mut self,
        branch: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        if !state.forge.kind.capabilities().change_requests {
            self.op_error = Some(s::GH_NOT_GITHUB.into());
            cx.notify();
            return;
        }
        if self.needs_sign_in(cx) {
            self.open_sign_in(
                Some(super::signin_dialog::After::PullRequest { branch }),
                window,
                cx,
            );
            return;
        }
        // A remote branch (`origin/feat`) starts a pull request for `feat`.
        let branch = match crate::git::refs::split_remote(&branch, &state.remotes) {
            Some((_, b)) if !state.refs_of(RefKind::Branch).any(|r| r.name == branch) => {
                b.to_string()
            }
            _ => branch,
        };
        // The base in settings wins; then the repository's default branch.
        let base = self
            .settings
            .default_pr_base
            .clone()
            .or_else(|| state.github.default_branch.clone())
            .unwrap_or_else(|| "main".into());
        let remote = state.default_remote();
        let local = state
            .refs_of(RefKind::Branch)
            .find(|r| r.name == branch)
            .cloned();
        let needs_push = local
            .as_ref()
            .is_some_and(|r| r.upstream.is_none() || r.ahead > 0 || r.gone);
        let repo = state.repo.clone();
        let (b, from) = (
            branch.clone(),
            match &remote {
                Some(r) => format!("{r}/{base}"),
                None => base.clone(),
            },
        );
        cx.spawn_in(window, async move |this, cx| {
            let msgs = async move {
                match repo.messages_between(&from, &b).await {
                    Ok(m) => Ok(m),
                    Err(_) => repo.messages_between(&base_only(&from), &b).await,
                }
            }
            .await
            .unwrap_or_default();
            let _ = this.update_in(cx, |this, window, cx| {
                let subjects: Vec<String> = msgs.iter().map(|m| m.subject.clone()).collect();
                let single = msgs.first().map(|m| m.body.clone()).unwrap_or_default();
                let (title, body) = text::prefill(&branch, &subjects, &single);
                let base = this
                    .settings
                    .default_pr_base
                    .clone()
                    .or_else(|| {
                        this.repo
                            .as_ref()
                            .and_then(|s| s.github.default_branch.clone())
                    })
                    .unwrap_or_else(|| "main".into());
                this.pr_dialog(branch, base, title, body, needs_push, remote, window, cx);
            });
        })
        .detach();
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::ui::tab) fn pr_dialog(
        &mut self,
        branch: String,
        base: String,
        title: String,
        body: String,
        needs_push: bool,
        remote: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let line = |cx: &mut Context<Self>, window: &mut Window, ph: &'static str, v: String| {
            cx.new(|cx| InputState::new(window, cx).placeholder(ph).default_value(v))
        };
        let title_in = line(cx, window, s::PR_TITLE.get(), title);
        let base_in = line(cx, window, s::PR_BASE.get(), base);
        let reviewers_in = line(cx, window, s::PR_REVIEWERS.get(), String::new());
        let labels_in = line(cx, window, s::PR_LABELS.get(), String::new());
        let assignees_in = line(cx, window, s::PR_ASSIGNEES_PH.get(), String::new());
        let caps = self.forge_capabilities();
        let (with_assignees, with_reviewers, with_labels) =
            (caps.new_assignees, caps.new_reviewers, caps.new_labels);
        let issues_in = line(cx, window, s::PR_ISSUES.get(), String::new());
        let body_in = cx.new(|cx| {
            let mut t = TextareaState::new(window, cx)
                .auto_grow(5, 14)
                .placeholder(s::PR_BODY);
            t.set_value(body, window, cx);
            t
        });
        let draft = Rc::new(Cell::new(false));
        let weak = cx.entity().downgrade();
        let first = title_in.clone();
        let head_label = Rc::new(RefCell::new(branch.clone()));
        // "Write with AI" (D8: only when AI is available here): fills the title and body.
        let assist = self.ai_available(cx).then(|| {
            let (t, b, ba) = (title_in.clone(), body_in.clone(), base_in.clone());
            let (head, remote) = (branch.clone(), remote.clone());
            super::ai_assist::Assist::new(move |ws, me, window, cx| {
                let base = ba.read(cx).value().trim().to_string();
                let base = match &remote {
                    Some(r) if !base.contains('/') => format!("{r}/{base}"),
                    _ => base,
                };
                let (head, t, b) = (head.clone(), t.clone(), b.clone());
                ws.assist_run(
                    me,
                    window,
                    cx,
                    move |repo| async move {
                        let repo = &repo;
                        let limits = crate::ai::context::Limits::default();
                        let i =
                            match crate::ai::tasks::pr_text::gather(repo, &base, &head, &limits)
                                .await
                            {
                                Ok(i) => Ok(i),
                                Err(_) => {
                                    crate::ai::tasks::pr_text::gather(
                                        repo,
                                        &base_only(&base),
                                        &head,
                                        &limits,
                                    )
                                    .await
                                }
                            }
                            .map_err(|e| super::branches::error_text(&e))?;
                        let req = crate::ai::tasks::pr_text::request(&i);
                        Ok((req, super::ai_assist::Sends::Files(i.diff), ()))
                    },
                    |v, ()| async move { crate::ai::tasks::pr_text::parse(&v) },
                    move |ws, pr, cost, window, cx| {
                        t.update(cx, |i, cx| i.set_value(pr.title.clone(), window, cx));
                        b.update(cx, |i, cx| i.set_value(pr.body.clone(), window, cx));
                        ws.ai_cost_notice(cost, cx);
                    },
                );
            })
        });
        let closing = assist.clone();
        window.open_alert_dialog(cx, move |alert, _, cx| {
            let theme = cx.theme().clone();
            let (weak, draft, d2) = (weak.clone(), draft.clone(), draft.clone());
            let (t, b, ba, rv, lb, is, asg) = (
                title_in.clone(),
                body_in.clone(),
                base_in.clone(),
                reviewers_in.clone(),
                labels_in.clone(),
                issues_in.clone(),
                assignees_in.clone(),
            );
            let field = |label: &'static str, el: AnyElement| {
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .child(div().text_xs().child(label))
                    .child(el)
            };
            let (branch, remote) = (head_label.borrow().clone(), remote.clone());
            let ai_row = assist.as_ref().map(|a| {
                a.render(
                    "pr-ai",
                    s::AI_MESSAGE.get(),
                    s::AI_PR_TIP.get(),
                    weak.clone(),
                    &theme,
                )
            });
            let (closing, closing2) = (closing.clone(), closing.clone());
            alert
                .title(s::START_PR_TITLE)
                .width(px(560.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .w_full()
                        .child(clip("pr-head", branch.clone()).font_weight(FontWeight::SEMIBOLD))
                        .children(ai_row)
                        .child(field(
                            s::PR_TITLE.get(),
                            Input::new(&t).cleanable(true).into_any_element(),
                        ))
                        .child(field(
                            s::PR_BODY.get(),
                            Textarea::new(&b).into_any_element(),
                        ))
                        .child(field(
                            s::PR_BASE.get(),
                            Input::new(&ba).cleanable(true).into_any_element(),
                        ))
                        .when(with_reviewers, |d| {
                            d.child(field(
                                s::PR_REVIEWERS.get(),
                                Input::new(&rv).cleanable(true).into_any_element(),
                            ))
                        })
                        .when(with_labels, |d| {
                            d.child(field(
                                s::PR_LABELS.get(),
                                Input::new(&lb).cleanable(true).into_any_element(),
                            ))
                        })
                        .when(with_assignees, |d| {
                            d.child(field(
                                s::PR_ASSIGNEES_PH.get(),
                                Input::new(&asg).cleanable(true).into_any_element(),
                            ))
                        })
                        .child(field(
                            s::PR_ISSUES.get(),
                            Input::new(&is).cleanable(true).into_any_element(),
                        ))
                        .child(
                            Checkbox::new("pr-draft")
                                .label(s::PR_DRAFT)
                                .checked(draft.get())
                                .on_click(move |c: &bool, window, _| {
                                    d2.set(*c);
                                    window.refresh();
                                }),
                        )
                        .when(needs_push, |d| {
                            d.child(div().text_xs().child(s::PR_WILL_PUSH))
                        }),
                )
                .confirm()
                .ok_text(s::PR_CREATE)
                .ok_variant(ButtonVariant::Primary)
                .cancel_text(s::CANCEL)
                .on_cancel(move |_, _, _| {
                    if let Some(a) = &closing2 {
                        a.cancel();
                    }
                    true
                })
                .on_ok(move |_, window, cx| {
                    if let Some(a) = &closing {
                        a.cancel();
                    }
                    let val =
                        |e: &Entity<InputState>, cx: &App| e.read(cx).value().trim().to_string();
                    let title = val(&t, cx);
                    let body = text::body_with_issues(
                        b.read(cx).value().trim(),
                        &text::issue_numbers(&val(&is, cx)),
                    );
                    let pr = NewPr {
                        head: branch.clone(),
                        base: val(&ba, cx),
                        title,
                        body,
                        draft: draft.get(),
                        reviewers: text::names(&val(&rv, cx)),
                        labels: text::names(&val(&lb, cx)),
                        assignees: text::names(&val(&asg, cx)),
                    };
                    let remote = remote.clone();
                    let _ = weak.update(cx, |this, cx| {
                        this.create_pr(pr, needs_push, remote, window, cx)
                    });
                    true
                })
        });
        first.update(cx, |i, cx| i.focus(window, cx));
    }

    pub(in crate::ui::tab) fn create_pr(
        &mut self,
        pr: NewPr,
        needs_push: bool,
        remote: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if pr.title.is_empty() || pr.base.is_empty() {
            self.op_error = Some(s::PR_NEEDS_TITLE.into());
            cx.notify();
            return;
        }
        if needs_push && remote.is_none() {
            self.op_error = Some(s::PR_NO_REMOTE.into());
            cx.notify();
            return;
        }
        let Some(gh) = self.gh(cx) else {
            return;
        };
        let shared = Arc::new(std::sync::Mutex::new(String::new()));
        let out = shared.clone();
        self.run_long_full(
            s::CREATING_PR,
            window,
            cx,
            move |repo, progress| async move {
                let (repo, progress) = (&repo, &progress);
                {
                    if needs_push && let Some(remote) = &remote {
                        repo.publish_branch(remote, &pr.head, progress)
                            .await
                            .map_err(|e| super::branches::error_text(&e))?;
                    }
                    let link = gh
                        .create_change_request(&pr)
                        .await
                        .map_err(|e| gh_error(gh.kind(), e))?;
                    if let Ok(mut o) = out.lock() {
                        *o = link;
                    }
                    Ok(())
                }
            },
            move |this, _, cx| {
                let link = shared.lock().map(|l| l.clone()).unwrap_or_default();
                this.op_notice = Some(crate::msg!("pr-created-link", link));
                this.refresh_github(true, cx);
            },
            |this, e, _, _| this.op_error = Some(e),
        );
    }
}
