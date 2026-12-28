//! The history buttons and banners, and stashes.

use super::*;
use crate::ui::zoom::px;

/// The paused operation in words, for the banner over the graph and the tab's mark.
pub(in crate::ui::tab) fn paused_words(op: InProgress) -> &'static str {
    match op {
        InProgress::Merge => s::IN_PROGRESS_MERGE.get(),
        InProgress::CherryPick => s::IN_PROGRESS_CHERRY_PICK.get(),
        InProgress::Revert => s::IN_PROGRESS_REVERT.get(),
        InProgress::Rebase => s::IN_PROGRESS_REBASE.get(),
        InProgress::Am => s::IN_PROGRESS_AM.get(),
    }
}

impl Tab {
    pub(in crate::ui::tab) fn stash(
        &mut self,
        message: String,
        untracked: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.has_changes() {
            self.op_error = Some(s::NOTHING_TO_STASH.into());
            cx.notify();
            return;
        }
        self.doing(s::SETTING_ASIDE, "");
        self.run_write(
            window,
            cx,
            move |r| async move {
                let r = &r;
                {
                    r.stash_push(&message, untracked)
                        .await
                        .map_err(|e| error_text(&e))
                }
            },
            |_, _, _| {},
        );
    }

    /// The stash dialog with "Write with AI" (D8: only when AI is available): the answer
    /// fills the message box; stashing stays the dialog's own button.
    pub(in crate::ui::tab) fn stash_with_ai(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::ai::tasks::stash_message;
        let input = cx.new(|cx| {
            gpui_kit::component::input::InputState::new(window, cx).placeholder(s::STASH_MESSAGE)
        });
        let field = input.clone();
        let assist = super::ai_assist::Assist::new(move |ws, me, window, cx| {
            let field = field.clone();
            ws.assist_run(
                me,
                window,
                cx,
                |repo| async move {
                    let diff = stash_message::gather(&repo)
                        .await
                        .map_err(|e| error_text(&e))?;
                    if diff.files.is_empty() {
                        return Err(s::AI_NOTHING_CHANGED.into());
                    }
                    let req = stash_message::request(&diff);
                    Ok((req, super::ai_assist::Sends::Files(diff), ()))
                },
                |v, ()| async move { stash_message::parse(&v) },
                move |ws, m, cost, window, cx| {
                    field.update(cx, |i, cx| i.set_value(m, window, cx));
                    ws.ai_cost_notice(cost, cx);
                },
            );
        });
        self.field_dialog(
            window,
            cx,
            (s::STASH_TITLE.get(), s::STASH_MESSAGE.get(), s::STASH.get()),
            input,
            super::ai_assist::AiField {
                id: "stash-ai",
                label: s::AI_MESSAGE.get(),
                tip: s::AI_STASH_TIP.get(),
                assist,
                choices: None,
            },
            |this, m, w, cx| this.stash(m, true, w, cx),
        );
    }

    pub(in crate::ui::tab) fn stash_restore(
        &mut self,
        sel: String,
        pop: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.doing(s::BRINGING_BACK, "");
        self.run_write(
            window,
            cx,
            move |r| async move {
                let r = &r;
                {
                    let result = if pop {
                        r.stash_pop(&sel).await
                    } else {
                        r.stash_apply(&sel).await
                    };
                    let conflicted = match &result {
                        // git reports the conflict on stdout; the status says it plainly.
                        Err(_) => r.status().await.is_ok_and(|st| {
                            st.files.iter().any(|f| {
                                matches!(f.state, crate::git::status::FileState::Conflicted { .. })
                            })
                        }),
                        Ok(_) => false,
                    };
                    result.map_err(|e| {
                        if conflicted {
                            s::STASH_CONFLICT.to_string()
                        } else {
                            error_text(&e)
                        }
                    })
                }
            },
            |_, _, _| {},
        );
    }

    pub(in crate::ui::tab) fn stash_drop(
        &mut self,
        sel: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let message = self
            .repo
            .as_ref()
            .and_then(|s| s.stashes.iter().find(|x| x.selector == sel))
            .map(|x| x.message.clone())
            .unwrap_or_default();
        self.confirm(
            window,
            cx,
            s::STASH_DROP_TITLE.get(),
            crate::msg!("stash-drop-desc-sel-message", sel, message),
            s::DELETE.get(),
            move |this, w, cx| {
                let sel = sel.clone();
                this.doing(s::DELETING_STASH, "");
                this.run_write(
                    w,
                    cx,
                    move |r| async move {
                        let r = &r;
                        r.stash_drop(&sel).await.map_err(|e| error_text(&e))
                    },
                    |_, _, _| {},
                );
            },
        );
    }

    /// Undo, Redo, Stash (with its menu) and Pop, for the toolbar.
    pub(in crate::ui::tab) fn render_history_buttons(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let busy = self.busy || self.progress.is_some();
        let state = self.repo.as_ref();
        let can_undo = state
            .is_some_and(|s| s.last_discarded().is_some() || (s.undo.is_ok() && !s.undo_pushed));
        let redo = state.and_then(|s| s.current_redo());
        let redo_tip = redo.map_or(s::NOTHING_TO_REDO.to_string(), |r| {
            crate::msg!("redo-tip-what", what = r.what)
        });
        let can_pop = state.is_some_and(|s| !s.stashes.is_empty());
        let bare = self.repo.as_ref().is_some_and(|s| s.repo.bare);
        let weak = cx.entity().downgrade();
        div()
            .flex()
            .items_center()
            .gap_1()
            .child(
                self.tool("undo", crate::ui::icons::UNDO, s::UNDO)
                    .tooltip(self.undo_tip())
                    .disabled(busy || !can_undo)
                    .on_click(cx.listener(|this, _, w, cx| this.undo(w, cx))),
            )
            .child(
                self.tool("redo", crate::ui::icons::REDO, s::REDO)
                    .tooltip(redo_tip)
                    .disabled(busy || redo.is_none())
                    .on_click(cx.listener(|this, _, w, cx| this.redo(w, cx))),
            )
            .child(crate::ui::toolbar::separator(cx))
            .child(
                self.tool("stash-main", crate::ui::icons::STASH, s::STASH)
                    .tooltip(s::STASH_TIP)
                    .menu_tip(s::STASH_OPTIONS)
                    .on_click(cx.listener(|this, _, w, cx| this.stash(String::new(), true, w, cx)))
                    .disabled(busy || bare)
                    .menu(crate::ui::menus::full(move |menu: PopupMenu, _, _| {
                        let (a, b, c, d) = (weak.clone(), weak.clone(), weak.clone(), weak.clone());
                        menu.item(
                            crate::ui::menus::item(s::STASH_ALL).on_click(move |_, w, cx| {
                                let _ = a.update(cx, |t, cx| t.stash(String::new(), true, w, cx));
                            }),
                        )
                        .item(
                            crate::ui::menus::item(s::STASH_TRACKED).on_click(move |_, w, cx| {
                                let _ = b.update(cx, |t, cx| t.stash(String::new(), false, w, cx));
                            }),
                        )
                        .item(crate::ui::menus::item(s::STASH_WITH_MESSAGE).on_click(
                            move |_, w, cx| {
                                let _ = c.update(cx, |t, cx| t.stash_with_message(w, cx));
                            },
                        ))
                        .separator()
                        .item(
                            crate::ui::menus::item(s::APPLY_PATCH_MENU).on_click(
                                move |_, w, cx| {
                                    let _ = d.update(cx, |t, cx| t.apply_patch_file(w, cx));
                                },
                            ),
                        )
                    })),
            )
            .child(
                self.tool("pop", crate::ui::icons::STASH_POP, s::POP)
                    .tooltip(s::POP_TIP)
                    .disabled(busy || !can_pop || bare)
                    .on_click(
                        cx.listener(|this, _, w, cx| this.stash_pop("stash@{0}".into(), w, cx)),
                    ),
            )
    }

    /// The in-progress operation (continue / skip / abort) and a failed hook (Retry), above the
    /// panes; nothing when neither applies.
    pub(in crate::ui::tab) fn render_history_banners(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let state = self.repo.as_ref();
        let op = state.and_then(|s| s.in_progress);
        let conflicts = state.and_then(|s| s.status.as_ref()).map_or(0, |st| {
            st.files
                .iter()
                .filter(|f| matches!(f.state, crate::git::status::FileState::Conflicted { .. }))
                .count()
        });
        let busy = self.busy || self.progress.is_some();
        let resolved_some = state.is_some_and(|s| !s.resolved.is_empty());
        let need_you = match conflicts {
            0 => String::new(),
            n => crate::msg!("need-you", n),
        };
        let resolve_btn = |cx: &mut Context<Self>| {
            crate::ui::button::primary("op-resolve", crate::ui::button::Size::Small)
                .label(s::RESOLVE_NEXT)
                .disabled(busy)
                .on_click(cx.listener(|t, _, w, cx| {
                    if let Some(p) = t.next_conflicted(None) {
                        t.open_conflict(p, w, cx);
                    }
                }))
        };
        div()
            .flex_none()
            .when(op.is_none() && conflicts > 0, |d| {
                d.child(
                    crate::ui::pattern::banner(crate::ui::pattern::Tone::Warning, cx)
                        .child(
                            clip(
                                "stash-conflicts",
                                crate::msg!("stash-conflicts-need-you", need_you),
                            )
                            .flex_1(),
                        )
                        .child(resolve_btn(cx)),
                )
            })
            .when_some(op, |d, op| {
                let text = match op {
                    InProgress::Rebase if conflicts == 0 && !resolved_some => {
                        s::IN_PROGRESS_REBASE_STOPPED.get()
                    }
                    op => paused_words(op),
                };
                let text = match state.and_then(|s| s.rebase.as_ref()) {
                    Some(at) if text == s::IN_PROGRESS_REBASE => rebase_where(at),
                    Some(at) if op == InProgress::Rebase => {
                        format!("{} {text}", rebase_where(at))
                    }
                    _ => text.to_string(),
                };
                let text = if conflicts > 0 {
                    format!("{text} {need_you}")
                } else if resolved_some {
                    crate::msg!("all-resolved-text", text)
                } else {
                    text
                };
                d.child(
                    crate::ui::pattern::banner(crate::ui::pattern::Tone::Warning, cx)
                        .child(clip("in-progress", text).flex_1())
                        // Continue / Skip / Abort sit in the right panel, where the commit
                        // button is, while the operation is paused (plan
                        // `switching-and-conflicts`); the banner keeps the summary.
                        .when(conflicts > 0, |d| d.child(resolve_btn(cx))),
                )
            })
            .when_some(self.hook_failure.as_ref(), |d, f| {
                let title = match f.op {
                    HookedOp::Commit => {
                        crate::msg!("hook-commit-failed-list", list = f.hooks.join(", "))
                    }
                    HookedOp::Push => crate::msg!("hook-push-failed-both"),
                };
                d.child(
                    crate::ui::pattern::banner(crate::ui::pattern::Tone::Danger, cx)
                        .items_start()
                        .child(
                            div()
                                .id("hook-output")
                                .flex_1()
                                .min_w_0()
                                .max_h(px(140.))
                                .overflow_y_scrollbar()
                                .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                                .child(div().text_xs().child(s::HOOK_OUTPUT))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_family(theme.mono_font_family.clone())
                                        .child(f.output.clone()),
                                ),
                        )
                        .child(crate::ui::toolbar::pointer(
                            crate::ui::button::secondary(
                                "hook-retry",
                                crate::ui::button::Size::Small,
                            )
                            .label(s::RETRY)
                            .disabled(busy)
                            .on_click(cx.listener(|t, _, w, cx| t.retry_hooked(false, w, cx))),
                            !(busy),
                        ))
                        .child(crate::ui::toolbar::pointer(
                            crate::ui::button::secondary(
                                "hook-skip",
                                crate::ui::button::Size::Small,
                            )
                            .label(s::SKIP_HOOKS_RETRY)
                            .disabled(busy)
                            .on_click(cx.listener(|t, _, w, cx| t.retry_hooked(true, w, cx))),
                            !(busy),
                        ))
                        .child(crate::ui::toolbar::pointer(
                            crate::ui::button::secondary(
                                "hook-dismiss",
                                crate::ui::button::Size::Small,
                            )
                            .icon(crate::ui::icons::CLOSE)
                            .label(s::DISMISS)
                            .on_click(cx.listener(|t, _, _, cx| {
                                t.hook_failure = None;
                                cx.notify();
                            })),
                            true,
                        )),
                )
            })
            .when_some(self.op_notice.clone(), |d, n| {
                d.child(
                    crate::ui::pattern::banner(crate::ui::pattern::Tone::Info, cx)
                        .child(clip("op-notice", n).flex_1())
                        .when_some(self.run_of_notice(), |d, run| {
                            d.child(crate::ui::toolbar::pointer(
                                crate::ui::button::secondary(
                                    "open-started-run",
                                    crate::ui::button::Size::Small,
                                )
                                .label(s::RUN_OPEN)
                                .on_click(
                                    cx.listener(move |t, _, _, cx| t.open_run_log(run.clone(), cx)),
                                ),
                                true,
                            ))
                        })
                        .child(crate::ui::toolbar::pointer(
                            crate::ui::button::secondary(
                                "dismiss-notice",
                                crate::ui::button::Size::Small,
                            )
                            .icon(crate::ui::icons::CLOSE)
                            .label(s::DISMISS)
                            .on_click(cx.listener(|t, _, _, cx| {
                                t.op_notice = None;
                                cx.notify();
                            })),
                            true,
                        )),
                )
            })
    }

    /// The STASHES and HOOKS sections of the left panel, as a pair: stashes sit at the top of
    /// the panel and hooks at the bottom (maintainer, 2026-12-18).
    pub(in crate::ui::tab) fn render_stash_and_hooks(
        &self,
        cx: &mut Context<Self>,
    ) -> (Vec<AnyElement>, Vec<AnyElement>) {
        let theme = cx.theme().clone();
        let Some(state) = self.repo.as_ref() else {
            return (Vec::new(), Vec::new());
        };
        let mut out = vec![
            self.section_header(
                "stashes",
                crate::ui::icons::STASH,
                crate::msg!("stashes-count", count = state.stashes.len()),
                cx,
            )
            .into_any_element(),
        ];
        if self.section_open("stashes") {
            for (ix, st) in state.stashes.iter().enumerate() {
                out.push(self.stash_row(ix, st.clone(), cx));
            }
        }
        let stashes = std::mem::take(&mut out);
        if !state.hooks.names.is_empty() {
            out.push(
                self.section_header(
                    "hooks",
                    crate::ui::icons::HOOKS,
                    crate::msg!("hooks-count", count = state.hooks.names.len()),
                    cx,
                )
                .into_any_element(),
            );
        }
        if !state.hooks.names.is_empty() && self.section_open("hooks") {
            let tip = crate::msg!("hooks-tip-path", path = state.hooks.dir.display());
            for (ix, name) in state.hooks.names.iter().enumerate() {
                out.push(
                    div()
                        .px_2()
                        .flex()
                        .text_color(theme.muted_foreground)
                        .child(
                            crate::ui::labels::clip_with_tip(
                                ("hook", ix),
                                name.clone(),
                                tip.clone(),
                            )
                            .flex_1(),
                        )
                        .into_any_element(),
                );
            }
        }
        (stashes, out)
    }
}

impl Tab {
    /// In the commit box's place while git has paused a merge, rebase, cherry-pick, revert or
    /// patch series: what is under way, then Continue (once nothing is left in conflict), Skip
    /// (not for a merge) and Abort, which asks first.
    pub(in crate::ui::tab) fn render_op_box(
        &self,
        op: InProgress,
        conflicts: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let busy = self.busy || self.progress.is_some();
        let title = match op {
            InProgress::Merge => s::OP_BOX_MERGE,
            InProgress::Rebase => s::OP_BOX_REBASE,
            InProgress::CherryPick => s::OP_BOX_CHERRY_PICK,
            InProgress::Revert => s::OP_BOX_REVERT,
            InProgress::Am => s::OP_BOX_AM,
        };
        let hint = if conflicts > 0 {
            s::OP_BOX_RESOLVE_FIRST
        } else {
            s::OP_BOX_READY
        };
        div()
            .id("op-box")
            .flex_none()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .border_t_1()
            .border_color(theme.border)
            .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(hint),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(crate::ui::toolbar::pointer(
                        crate::ui::button::primary("op-continue", crate::ui::button::Size::Small)
                            .label(s::CONTINUE)
                            .disabled(busy || conflicts > 0)
                            .on_click(cx.listener(move |t, _, w, cx| t.continue_op(op, w, cx))),
                        !(busy || conflicts > 0),
                    ))
                    .when(op != InProgress::Merge, |d| {
                        d.child(crate::ui::toolbar::pointer(
                            crate::ui::button::secondary("op-skip", crate::ui::button::Size::Small)
                                .label(s::SKIP)
                                .disabled(busy)
                                .on_click(cx.listener(move |t, _, w, cx| t.skip_op(op, w, cx))),
                            !busy,
                        ))
                    })
                    .child(crate::ui::toolbar::pointer(
                        crate::ui::button::secondary("op-abort", crate::ui::button::Size::Small)
                            .label(s::ABORT)
                            .disabled(busy)
                            .on_click(cx.listener(move |t, _, w, cx| t.abort_op(op, w, cx))),
                        !busy,
                    )),
            )
    }
}
