//! The commit box: message, type, template, amend, stash, AI draft and committing.

use super::*;
use crate::ui::tab::precommit::{Asked, Want};

/// What the commit button will do, or why it can't do it yet.
fn can_commit(
    st: &crate::git::status::Status,
    amend: bool,
    typed: bool,
) -> Result<String, &'static str> {
    let staged = st.staged().count();
    let conflict = |f: &FileEntry| matches!(f.state, FileState::Conflicted { .. });
    if st.files.iter().any(conflict) {
        Err(s::COMMIT_CONFLICTS_FIRST.get())
    } else if st.files.is_empty() && !amend {
        Err(s::COMMIT_NOTHING.get())
    } else if staged == 0 && !amend {
        Err(s::COMMIT_STAGE_FIRST.get())
    } else if !typed {
        Err(s::COMMIT_MESSAGE_FIRST.get())
    } else if amend {
        Ok(s::AMEND_BTN.into())
    } else {
        Ok(s::commit_files(staged))
    }
}

impl Tab {
    pub(in crate::ui::tab) fn new_commit_box(
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> CommitBox {
        let summary = cx.new(|cx| InputState::new(window, cx).placeholder(s::SUMMARY));
        let description = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(3, 10)
                .placeholder(s::DESCRIPTION)
        });
        let on_event =
            |this: &mut Self, ev: &InputEvent, window: &mut Window, cx: &mut Context<Self>| {
                match ev {
                    InputEvent::Change => cx.notify(),
                    // Ctrl+Enter inside an input is taken by the input itself; it arrives here.
                    InputEvent::PressEnter {
                        secondary: true, ..
                    } => this.commit(false, false, window, cx),
                    _ => {}
                }
            };
        // Observed, not subscribed to: words set or cleared by the app send no change event.
        let subs = vec![
            cx.observe(&summary, |this, _, cx| this.keep_draft(cx)),
            cx.observe(&description, |this, _, cx| this.keep_draft(cx)),
            cx.subscribe_in(&summary, window, move |this, _, ev: &InputEvent, w, cx| {
                on_event(this, ev, w, cx)
            }),
            cx.subscribe_in(
                &description,
                window,
                move |this, _, ev: &InputEvent, w, cx| on_event(this, ev, w, cx),
            ),
        ];
        CommitBox {
            summary,
            description,
            amend: false,
            stash_mode: false,
            skip_hooks: false,
            options_open: false,
            _subscriptions: subs,
        }
    }

    /// The Stash tab's button: stashes every change, untracked included, under the title and
    /// description typed in the box, then clears the box.
    pub(in crate::ui::tab) fn stash_from_box(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let title = self.commit_box.summary.read(cx).value().trim().to_string();
        let body = self
            .commit_box
            .description
            .read(cx)
            .value()
            .trim()
            .to_string();
        let message = if body.is_empty() {
            title
        } else {
            format!("{title}\n\n{body}")
        };
        self.doing(s::SETTING_ASIDE, "");
        self.run_write(
            window,
            cx,
            move |r| async move {
                r.stash_push(&message, true)
                    .await
                    .map_err(|e| super::branches::error_text(&e))
            },
            |this, window, cx| {
                this.commit_box
                    .summary
                    .update(cx, |i, cx| i.set_value("", window, cx));
                this.commit_box
                    .description
                    .update(cx, |i, cx| i.set_value("", window, cx));
            },
        );
    }

    /// Sets the summary's conventional type (N2g), adding the branch's issue key in front when
    /// the summary has none yet.
    pub(in crate::ui::tab) fn set_commit_type(
        &mut self,
        ty: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::app::commit_help;
        let current = self.commit_box.summary.read(cx).value().to_string();
        let mut next = commit_help::with_type(&current, ty);
        if let Some(key) = self
            .current_branch()
            .as_deref()
            .and_then(commit_help::issue_key)
            && !current.contains(&key)
        {
            next = format!("{key}: {next}");
        }
        self.commit_box
            .summary
            .update(cx, |i, cx| i.set_value(next, window, cx));
        cx.notify();
    }

    /// Puts the branch's issue key (`ABC-123: `) in front of the summary (N2g).
    pub(in crate::ui::tab) fn insert_issue_key(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let branch = self.current_branch();
        let Some(prefix) = crate::app::commit_help::prefill(branch.as_deref()) else {
            self.op_notice = Some(s::COMMIT_NO_KEY.to_string());
            cx.notify();
            return;
        };
        let current = self.commit_box.summary.read(cx).value().to_string();
        if current.starts_with(&prefix) {
            return;
        }
        self.commit_box.summary.update(cx, |i, cx| {
            i.set_value(format!("{prefix}{current}"), window, cx)
        });
        cx.notify();
    }

    /// Fills the description from git's `commit.template` (comment lines left out), read off
    /// the UI thread; an empty description only, so nothing typed is replaced.
    pub(in crate::ui::tab) fn use_commit_template(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(repo) = self.repo.as_ref().map(|s| s.repo.clone()) else {
            return;
        };
        cx.spawn_in(window, async move |this, cx| {
            let text = async move {
                repo.commit_template()
                    .await
                    .and_then(|t| crate::app::commit_help::template_text(&t))
            }
            .await;
            let _ = this.update_in(cx, |this, window, cx| {
                match text {
                    None => this.op_notice = Some(s::COMMIT_NO_TEMPLATE.to_string()),
                    Some(t) => {
                        let d = this.commit_box.description.read(cx).value().to_string();
                        if d.trim().is_empty() {
                            this.commit_box
                                .description
                                .update(cx, |i, cx| i.set_value(t, window, cx));
                        } else {
                            this.op_notice = Some(s::COMMIT_TEMPLATE_KEPT.to_string());
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::ui::tab) fn set_amend(
        &mut self,
        on: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.commit_box.amend = on;
        cx.notify();
        let empty = self.commit_box.summary.read(cx).value().trim().is_empty();
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        if !on || !empty || state.commits.is_empty() {
            return;
        }
        let repo = state.repo.clone();
        cx.spawn_in(window, async move |this, cx| {
            let msg = async move { repo.last_message().await }.await;
            let _ = this.update_in(cx, |this, window, cx| match msg {
                Ok(m) => {
                    let (summary, body) = split_message(&m);
                    this.commit_box
                        .summary
                        .update(cx, |i, cx| i.set_value(summary, window, cx));
                    this.commit_box
                        .description
                        .update(cx, |i, cx| i.set_value(body, window, cx));
                    cx.notify();
                }
                Err(e) => {
                    this.op_error = Some(e.to_string());
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// As `commit`; `skip_hooks` overrides the commit box's own choice (Retry from a failed hook's
    /// banner). Hook output streams into the progress banner.
    pub(in crate::ui::tab) fn commit_with(
        &mut self,
        stage_all: bool,
        push: bool,
        skip_hooks: Option<bool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A retry was asked about the first time.
        let asked = Asked {
            files: skip_hooks.is_some(),
            branch: skip_hooks.is_some(),
            ..Asked::default()
        };
        let want = Want {
            stage_all,
            push,
            skip_hooks,
        };
        self.commit_asked(want, asked, window, cx);
    }

    /// As `commit_with`, once what `asked` leaves out has been asked (`ui::tab::precommit`).
    pub(in crate::ui::tab) fn commit_asked(
        &mut self,
        want: Want,
        asked: Asked,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Want {
            stage_all,
            push,
            skip_hooks,
        } = want;
        if self.busy {
            return;
        }
        let Some(st) = self.repo.as_ref().and_then(|s| s.status.clone()) else {
            return;
        };
        let summary = self.commit_box.summary.read(cx).value().trim().to_string();
        let body = self
            .commit_box
            .description
            .read(cx)
            .value()
            .trim()
            .to_string();
        if summary.is_empty() {
            self.op_error = Some(s::NEED_SUMMARY.into());
            cx.notify();
            return;
        }
        let amend = self.commit_box.amend;
        if !stage_all && !amend && st.staged().next().is_none() {
            self.op_error = Some(s::NOTHING_STAGED.into());
            cx.notify();
            return;
        }
        if !self.ready_to_commit(want, asked, window, cx) {
            return;
        }
        let message = if body.is_empty() {
            summary
        } else {
            format!("{summary}\n\n{body}")
        };
        let opts = CommitOptions {
            amend,
            skip_hooks: skip_hooks.unwrap_or(self.commit_box.skip_hooks),
        };
        // A branch made just now for this commit syncs with nothing yet.
        let has_upstream = st.branch.upstream.is_some() && !asked.new_branch;
        let committed_root = self.root();
        let go = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            let committed_root = committed_root.clone();
            let message = message.clone();
            // Which step failed, so a failing hook is named for the right operation.
            let failed_at = std::sync::Arc::new(std::sync::Mutex::new(None));
            let failed = failed_at.clone();
            let clear = |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                this.commit_box.amend = false;
                this.commit_box
                    .summary
                    .update(cx, |i, cx| i.set_value("", window, cx));
                this.commit_box
                    .description
                    .update(cx, |i, cx| i.set_value("", window, cx));
            };
            this.run_long_full(
                if push {
                    s::COMMITTING_AND_PUSHING
                } else {
                    s::COMMITTING
                },
                window,
                cx,
                move |r, p| async move {
                    let (r, p) = (&r, &p);
                    {
                        let mark = |op| {
                            if let Ok(mut f) = failed.lock() {
                                *f = Some(op);
                            }
                        };
                        if stage_all {
                            r.stage_all().await.map_err(|e| e.to_string())?;
                        }
                        r.commit_streamed(&message, opts, p).await.map_err(|e| {
                            mark(HookedOp::Commit);
                            super::branches::error_text(&e)
                        })?;
                        if push {
                            r.push_branch_with(has_upstream, false, opts.skip_hooks, p)
                                .await
                                .map_err(|e| {
                                    mark(HookedOp::Push);
                                    super::branches::error_text(&e)
                                })?;
                        }
                        Ok(())
                    }
                },
                move |this, w, cx| {
                    clear(this, w, cx);
                    if push && this.root() == committed_root {
                        this.offer_push_signin(w, cx);
                    }
                },
                move |this, e, window, cx| {
                    let op = failed_at.lock().ok().and_then(|f| *f);
                    match op {
                        Some(HookedOp::Commit) => this.report_hook_failure(
                            HookedOp::Commit,
                            e,
                            Rc::new(move |this, skip, w, cx| {
                                this.commit_with(false, push, Some(skip), w, cx)
                            }),
                            cx,
                        ),
                        Some(HookedOp::Push) => {
                            // The commit was made: only the push is retried.
                            clear(this, window, cx);
                            if this.signin_after_failure(
                                &e,
                                crate::ui::tab::signin_dialog::After::Push { force: false },
                                window,
                                cx,
                            ) {
                                return;
                            }
                            this.report_hook_failure(
                                HookedOp::Push,
                                e,
                                Rc::new(|this, skip, w, cx| this.push_with(false, skip, w, cx)),
                                cx,
                            )
                        }
                        None => this.op_error = Some(e),
                    }
                },
            );
        };
        if stage_all {
            self.with_marker_check(self.unstaged_paths(), window, cx, go);
        } else {
            go(self, window, cx);
        }
    }

    /// Claude's message, greyed: streaming text first, then the answer with Use / Discard.
    pub(in crate::ui::tab) fn render_ai_draft(
        &self,
        theme: &gpui_kit::component::Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let d = self.ai_draft.as_ref()?;
        let done = d.answer.is_some();
        let text = d.shown();
        let small = crate::ui::button::Size::Small;
        Some(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .p_2()
                .border_1()
                .border_color(theme.border)
                .radius_box()
                .child(
                    div()
                        .id("ai-draft-text")
                        .max_h(rems(10.))
                        .overflow_y_scroll()
                        .text_sm()
                        .italic()
                        .text_color(theme.muted_foreground)
                        .child(SharedString::from(if text.is_empty() {
                            s::AI_WRITING.to_string()
                        } else {
                            text
                        })),
                )
                .when(done, |el| {
                    el.child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(s::AI_DRAFT_HINT),
                    )
                    .child(
                        crate::ui::pattern::dialog_footer()
                            .child(
                                crate::ui::button::secondary("ai-draft-discard", small)
                                    .label(s::AI_DISCARD)
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.ai_discard_draft(cx)),
                                    ),
                            )
                            .child(
                                crate::ui::button::primary("ai-draft-use", small)
                                    .label(s::AI_USE_MESSAGE)
                                    .tooltip(
                                        crate::ui::keymap::commands()
                                            .iter()
                                            .find(|c| c.id == "ai-accept-message")
                                            .map(crate::ui::keymap::shown_keys)
                                            .unwrap_or_default(),
                                    )
                                    .on_click(
                                        cx.listener(|this, _, w, cx| this.ai_use_draft(w, cx)),
                                    ),
                            ),
                    )
                })
                .into_any_element(),
        )
    }

    /// The "Message help" menu (N2g): a conventional type, the branch's issue key, git's commit
    /// template.
    pub(in crate::ui::tab) fn render_commit_box(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let show_ai = self.ai_available(cx);
        let theme = cx.theme().clone();
        let b = &self.commit_box;
        let len = b.summary.read(cx).value().chars().count();
        let amend = b.amend;
        let options = b.options_open || b.skip_hooks;
        let busy = self.busy;
        let stash = b.stash_mode;
        let show_ai = show_ai && !stash;
        // Nothing staged means nothing to describe: the AI button waits for a staged change.
        let status = self.repo.as_ref().and_then(|st| st.status.as_ref());
        let staged = status.is_some_and(|st| st.staged().next().is_some());
        let typed = !b.summary.read(cx).value().trim().is_empty();
        let can = status.map_or(Err(s::COMMIT_NOTHING.get()), |st| {
            can_commit(st, amend, typed)
        });
        let ready = !busy && can.is_ok();
        let why_not = can.as_ref().err().copied();
        let can_split = !busy && self.split.is_none() && self.has_changes();
        let ai_draft = if stash {
            None
        } else {
            self.render_ai_draft(&theme, cx)
        };
        // Shrinks and scrolls on a short panel rather than squeezing the file lists above it
        // (they keep `FILES_MIN`).
        let inner = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .border_t_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    // Commit or Stash: what the box below does (maintainer, 2026-12-18).
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .map(crate::ui::size::gap)
                            .child(
                                crate::ui::button::choice(
                                    "box-commit",
                                    !stash,
                                    crate::ui::button::Size::Small,
                                )
                                .label(s::BOX_COMMIT)
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.commit_box.stash_mode = false;
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                crate::ui::button::choice(
                                    "box-stash",
                                    stash,
                                    crate::ui::button::Size::Small,
                                )
                                .label(s::BOX_STASH)
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.commit_box.stash_mode = true;
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(if len > SUMMARY_SOFT_LIMIT {
                                theme.warning
                            } else {
                                theme.muted_foreground
                            })
                            .child(len.to_string()),
                    ),
            )
            .children(ai_draft)
            // The AI draft sits beside the summary it writes, as an icon (maintainer, 2026-12-17).
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&b.summary).cleanable(true)),
                    )
                    .when(show_ai, |d| {
                        d.child(crate::ui::toolbar::pointer(
                            crate::ui::button::icon(
                                "ai-message",
                                crate::ui::icons::AI,
                                if staged {
                                    crate::msg!("ai-message-both")
                                } else {
                                    s::AI_STAGE_FIRST.to_string()
                                },
                                false,
                            )
                            .disabled(busy || !staged)
                            .on_click(cx.listener(|this, _, w, cx| this.ai_commit_message(w, cx))),
                            !busy && staged,
                        ))
                    }),
            )
            .child(Textarea::new(&b.description))
            .map(|d| {
                if stash {
                    d.child(
                        crate::ui::toolbar::pointer(
                            crate::ui::button::primary(
                                "stash-box",
                                crate::ui::button::Size::Regular,
                            )
                            .w_full()
                            .loading(self.spins("stash-main"))
                            .label(s::STASH_CHANGES)
                            .disabled(busy)
                            .on_click(cx.listener(|this, _, w, cx| this.stash_from_box(w, cx))),
                            !busy,
                        )
                        .w_full(),
                    )
                } else {
                    d // Skip-checks sits behind "Options", closed by default; it stays open while ticked
                        // so a choice in effect is never hidden.
                        // In a row of its own so the column does not stretch it and centre its label.
                        .child(
                            div()
                                .flex()
                                .child(
                                    crate::ui::button::ghost(
                                        "commit-options",
                                        crate::ui::button::Size::Small,
                                    )
                                    .label(s::COMMIT_OPTIONS)
                                    .icon(if options {
                                        crate::ui::icons::DISCLOSURE_OPEN
                                    } else {
                                        crate::ui::icons::DISCLOSURE_CLOSED
                                    })
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.commit_box.options_open =
                                                !this.commit_box.options_open;
                                            cx.notify();
                                        },
                                    )),
                                )
                                .child(div().flex_1())
                                .when(show_ai, |d| {
                                    d.child(crate::ui::toolbar::pointer(
                                        crate::ui::button::ghost(
                                            "ai-split",
                                            crate::ui::button::Size::Small,
                                        )
                                        .icon(crate::ui::icons::AI)
                                        .label(s::SC_BUTTON)
                                        .tooltip(s::SC_BUTTON_TIP)
                                        .loading(self.spins("ai-split"))
                                        .disabled(!can_split)
                                        .on_click(
                                            cx.listener(|this, _, w, cx| {
                                                this.ai_split_commits(w, cx)
                                            }),
                                        ),
                                        can_split,
                                    ))
                                }),
                        )
                        .when(options, |d| {
                            d.child(
                                div()
                                    .id("skip-hooks-wrap")
                                    .tooltip(crate::ui::menus::tip(s::SKIP_HOOKS_TIP))
                                    .child(
                                        Checkbox::new("skip-hooks")
                                            .label(s::SKIP_HOOKS)
                                            .checked(b.skip_hooks)
                                            .on_click(cx.listener(
                                                |this, checked: &bool, _, cx| {
                                                    this.commit_box.skip_hooks = *checked;
                                                    cx.notify();
                                                },
                                            )),
                                    ),
                            )
                        })
                        // Amend is always in view, right above the button it changes (maintainer, 2026-12-18).
                        .child(
                            Checkbox::new("amend")
                                .label(s::AMEND)
                                .checked(amend)
                                .on_click(cx.listener(|this, checked: &bool, w, cx| {
                                    this.set_amend(*checked, w, cx)
                                })),
                        )
                        .child(
                            crate::ui::toolbar::pointer(
                                crate::ui::button::primary(
                                    "commit",
                                    crate::ui::button::Size::Regular,
                                )
                                .w_full()
                                .loading(self.spins("commit"))
                                .label(match &can {
                                    Ok(does) => does.clone(),
                                    Err(why) => why.to_string(),
                                })
                                .disabled(!ready)
                                .on_click(
                                    cx.listener(|this, _, w, cx| this.commit(false, false, w, cx)),
                                ),
                                ready,
                            )
                            .w_full(),
                        )
                        // "Stage all and commit" is gone (maintainer, 2026-12-18): "Stage all changes" sits
                        // above the file list. A button in a flex row needs `min_w_0` or its label runs off.
                        .child(
                            div()
                                .flex()
                                .map(crate::ui::size::gap)
                                .when(self.panels.detail < layout::BUTTON_ROW_MIN, |d| {
                                    d.flex_col()
                                })
                                .child(
                                    crate::ui::toolbar::pointer(
                                        crate::ui::button::secondary(
                                            "commit-push",
                                            crate::ui::button::Size::Small,
                                        )
                                        .flex_1()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .label(s::COMMIT_AND_PUSH)
                                        .when_some(why_not, |b, why| b.tooltip(why))
                                        .disabled(!ready)
                                        .on_click(
                                            cx.listener(|this, _, w, cx| {
                                                this.commit(false, true, w, cx)
                                            }),
                                        ),
                                        ready,
                                    )
                                    // The wrapper shares the row, not only the button inside it: two
                                    // full-width wrappers ran past the panel's right edge.
                                    .flex_1()
                                    .min_w_0(),
                                ),
                        )
                }
            });
        div()
            .flex_shrink(1.)
            .min_h_0()
            .flex()
            .flex_col()
            .child(div().id("commit-box").overflow_y_scrollbar().child(inner))
    }
}
