//! Checking out, renaming and deleting branches and tags.

use super::*;

impl Tab {
    pub(in crate::ui::tab) fn checkout_local(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.follow_held_branch(&name, window, cx) {
            return;
        }
        let backup = self.show_switch(&name, cx);
        self.run_write_full(
            window,
            cx,
            move |r| async move {
                let r = &r;
                {
                    r.checkout_branch(&name).await.map_err(|e| {
                        // The worktree list was older than git's answer: still say it in plain words.
                        if crate::git::worktree::is_held_error(&e) {
                            format!("{} {}", s::WT_HELD_TITLE, error_text(&e))
                        } else {
                            error_text(&e)
                        }
                    })
                }
            },
            |_, _, _, _| {},
            move |this, e, _, cx| this.switch_refused(backup, e, cx),
        );
    }

    /// Shows a switch to `name` before git answers (the label bold, the WIP row on its tip);
    /// nothing else on screen changes. The backup puts it back if git refuses.
    pub(in crate::ui::tab) fn show_switch(
        &mut self,
        name: &str,
        cx: &mut Context<Self>,
    ) -> Option<crate::app::repo_view::SwitchBackup> {
        let backup = self.repo.as_mut()?.show_switch(name);
        cx.notify();
        backup
    }

    /// Git refused a switch shown early: the old branch comes back, with git's reason.
    fn switch_refused(
        &mut self,
        backup: Option<crate::app::repo_view::SwitchBackup>,
        e: String,
        cx: &mut Context<Self>,
    ) {
        if let (Some(b), Some(state)) = (backup, self.repo.as_mut()) {
            state.undo_switch(b);
        }
        self.op_error = Some(e);
        cx.notify();
    }

    /// Double-click on a remote branch: no local branch creates one tracking it (under a name of
    /// its own when that name already follows another remote); the same
    /// commit checks it out; only behind checks out and fast-forwards; ahead or diverged asks
    /// (check out as it is, the default, or reset to the remote after a backup). Changes to
    /// tracked files refuse with a plain reason.
    pub(in crate::ui::tab) fn checkout_remote(
        &mut self,
        remote_branch: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let remotes = self.remotes();
        let Some(repo) = self.repo.as_ref().map(|st| st.repo.clone()) else {
            return;
        };
        let rb = remote_branch.clone();
        cx.spawn_in(window, async move |this, cx| {
            let read = async move {
                let Some(local) = repo.local_branch_for(&rb, &remotes).await? else {
                    return Ok(None);
                };
                let plan = repo.remote_checkout_plan(&rb, &local).await?;
                let dirty = repo.has_tracked_changes().await?;
                Ok::<_, GitError>(Some((local, plan, dirty)))
            }
            .await;
            let (local, read) = match read {
                Ok(None) => return,
                Ok(Some((local, plan, dirty))) => (local, Ok((plan, dirty))),
                Err(e) => (String::new(), Err(e)),
            };
            let _ = this.update_in(cx, |this, window, cx| match read {
                Err(e) => {
                    this.op_error = Some(error_text(&e));
                    cx.notify();
                }
                Ok((_, true)) => {
                    this.op_error = Some(s::REMOTE_CHECKOUT_DIRTY.to_string());
                    cx.notify();
                }
                Ok((branch_ops::RemoteCheckout::Create | branch_ops::RemoteCheckout::Same, _)) => {
                    let (rb, lb) = (remote_branch.clone(), local.clone());
                    // A local branch already on the remote's commit shows at once; a new one
                    // has no label yet and appears with the refresh.
                    let backup = this.show_switch(&lb, cx);
                    this.run_write_full(
                        window,
                        cx,
                        move |r| async move {
                            let r = &r;
                            r.checkout_remote(&rb, &lb)
                                .await
                                .map_err(|e| error_text(&e))
                        },
                        |_, _, _, _| {},
                        move |this, e, _, cx| this.switch_refused(backup, e, cx),
                    );
                }
                Ok((branch_ops::RemoteCheckout::FastForward, _)) => {
                    let (rb, lb) = (remote_branch.clone(), local.clone());
                    this.run_write(
                        window,
                        cx,
                        move |r| async move {
                            let r = &r;
                            {
                                r.checkout_and_fast_forward(&rb, &lb)
                                    .await
                                    .map_err(|e| error_text(&e))
                            }
                        },
                        |_, _, _| {},
                    );
                }
                Ok((branch_ops::RemoteCheckout::Diverged { ahead, behind }, _)) => {
                    this.ask_diverged_checkout(
                        remote_branch.clone(),
                        local.clone(),
                        (ahead, behind),
                        window,
                        cx,
                    );
                }
            });
        })
        .detach();
    }

    /// The local branch has its own commits: check it out as it is (default), or reset it to
    /// the remote branch after a backup ref, or cancel.
    pub(in crate::ui::tab) fn ask_diverged_checkout(
        &mut self,
        remote_branch: String,
        local: String,
        (ahead, behind): (usize, usize),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let weak = cx.entity().downgrade();
        let desc = remote_checkout_desc(&local, &remote_branch, ahead, behind);
        let keep_label = format!(
            "{} {local} {}",
            s::REMOTE_CHECKOUT_KEEP_A,
            s::REMOTE_CHECKOUT_KEEP_B
        );
        // "Reset main to origin": the remote's name is the ref's first part.
        let remote_name = remote_branch.split('/').next().unwrap_or(&remote_branch);
        let reset_label = format!(
            "{} {local} {} {remote_name}",
            s::REMOTE_CHECKOUT_RESET_A,
            s::REMOTE_CHECKOUT_RESET_B
        );
        window.open_dialog(cx, move |dialog, _, _| {
            let (wk, wr) = (weak.clone(), weak.clone());
            let (lk, lr, rr) = (local.clone(), local.clone(), remote_branch.clone());
            let footer = crate::ui::pattern::dialog_footer()
                .child(
                    crate::ui::button::secondary("rco-cancel", Size::Regular)
                        .label(s::CANCEL)
                        .on_click(|_, w, cx| w.close_dialog(cx)),
                )
                .child(
                    crate::ui::button::danger("rco-reset", Size::Regular)
                        .label(reset_label.clone())
                        .on_click(move |_, w, cx| {
                            w.close_dialog(cx);
                            let (rb, lb) = (rr.clone(), lr.clone());
                            let _ = wr.update(cx, |this, cx| {
                                this.run_write(
                                    w,
                                    cx,
                                    move |r| async move {
                                        let r = &r;
                                        {
                                            r.reset_branch_to_remote(&rb, &lb)
                                                .await
                                                .map_err(|e| error_text(&e))
                                        }
                                    },
                                    |_, _, _| {},
                                );
                            });
                        }),
                )
                .child(
                    crate::ui::button::primary("rco-keep", Size::Regular)
                        .label(keep_label.clone())
                        .on_click(move |_, w, cx| {
                            w.close_dialog(cx);
                            let lb = lk.clone();
                            let _ = wk.update(cx, |this, cx| this.checkout_local(lb, w, cx));
                        }),
                );
            dialog
                .title(s::REMOTE_CHECKOUT_TITLE)
                .child(div().text_sm().child(desc.clone()))
                .footer(footer)
        });
    }

    pub(in crate::ui::tab) fn checkout_commit(
        &mut self,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.confirm(
            window,
            cx,
            s::DETACH_TITLE,
            format!("{} {} {}", s::DETACH_DESC, s::DETACH_AT, self.describe(&id)),
            s::DETACH_OK,
            move |this, window, cx| {
                let id = id.clone();
                this.run_write(
                    window,
                    cx,
                    move |r| async move {
                        let r = &r;
                        r.checkout_detached(&id).await.map_err(|e| error_text(&e))
                    },
                    |_, _, _| {},
                );
            },
        );
    }

    pub(in crate::ui::tab) fn rename_branch(
        &mut self,
        old: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.prompt(
            window,
            cx,
            s::RENAME_BRANCH_TITLE,
            vec![(s::BRANCH_NAME, old.clone())],
            s::RENAME,
            move |this, v, window, cx| {
                let (old, new) = (old.clone(), v[0].clone());
                this.run_write(
                    window,
                    cx,
                    move |r| async move {
                        let r = &r;
                        r.rename_branch(&old, &new)
                            .await
                            .map_err(|e| error_text(&e))
                    },
                    |_, _, _| {},
                );
            },
        );
    }

    /// Delete a local branch: here, on its remote, or both (asked).
    pub(in crate::ui::tab) fn delete_branch(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ask_delete_branch(name, None, window, cx);
    }

    /// Delete a remote branch (`origin/x`): there, here, or both (asked, the remote first).
    pub(in crate::ui::tab) fn delete_remote_branch(
        &mut self,
        remote_branch: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let remotes = self.remotes();
        let Some((remote, branch)) =
            split_remote(&remote_branch, &remotes).map(|(r, b)| (r.to_string(), b.to_string()))
        else {
            return;
        };
        self.ask_delete_branch(branch, Some(remote), window, cx);
    }

    /// Reads where branch `name` exists and what deleting it each way would lose (off the UI
    /// thread), then asks which (maintainer, 2026-12-16). `remote` names the remote copy (from
    /// a remote row, which then offers the remote first).
    pub(in crate::ui::tab) fn ask_delete_branch(
        &mut self,
        name: String,
        remote: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use branch_ops::DeleteWhere::{Both, Local, Remote};
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let repo = state.repo.clone();
        let from_remote = remote.is_some();
        cx.spawn_in(window, async move |this, cx| {
            let read = async move {
                let plan = repo
                    .delete_plan(&name, remote.as_deref().map(|r| (r, name.as_str())))
                    .await?;
                let mut lost: [Vec<_>; 3] = Default::default();
                for (slot, w) in lost.iter_mut().zip([Local, Remote, Both]) {
                    *slot = repo.lost_commits(&plan, w).await.unwrap_or_default();
                }
                Ok::<_, GitError>((plan, lost))
            }
            .await;
            let _ = this.update_in(cx, |this, window, cx| match read {
                Ok((plan, lost)) => this.show_delete_branch(plan, lost, from_remote, window, cx),
                Err(e) => {
                    this.op_error = Some(error_text(&e));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(in crate::ui::tab) fn show_delete_branch(
        &mut self,
        plan: branch_ops::DeletePlan,
        lost: [Vec<branch_ops::LostCommit>; 3],
        from_remote: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use branch_ops::DeleteWhere;
        let choices = DeleteWhere::choices(plan.local && !plan.checked_out, plan.remote.is_some());
        let first = if from_remote && plan.remote.is_some() {
            Some(DeleteWhere::Remote)
        } else {
            DeleteWhere::default_for(plan.local && !plan.checked_out, plan.remote.is_some())
        };
        let Some(first) = first else {
            // Checked out here and on no remote: nothing may be deleted.
            self.op_error = Some(format!("{} {}", plan.name, s::DEL_CHECKED_OUT));
            cx.notify();
            return;
        };
        let chosen = Rc::new(std::cell::Cell::new(first));
        let weak = cx.entity().downgrade();
        let title = SharedString::from(format!("{} {}", s::DELETE_BRANCH_WHERE, plan.name));
        let remote_name = plan
            .remote
            .as_ref()
            .map(|(r, _)| r.clone())
            .unwrap_or_default();
        let label = move |w: DeleteWhere| match w {
            DeleteWhere::Local => s::LOCAL.to_string(),
            DeleteWhere::Remote => remote_name.to_string(),
            DeleteWhere::Both => format!("{} {} {remote_name}", s::LOCAL, s::DEL_BOTH_JOIN),
        };
        let lost_for = move |w: DeleteWhere| match w {
            DeleteWhere::Local => lost[0].clone(),
            DeleteWhere::Remote => lost[1].clone(),
            DeleteWhere::Both => lost[2].clone(),
        };
        let go: WindowAction = {
            let (chosen, plan, weak, lost_for) =
                (chosen.clone(), plan.clone(), weak.clone(), lost_for.clone());
            Rc::new(move |window, cx| {
                let which = chosen.get();
                let plan = plan.clone();
                let lost = lost_for(which);
                let _ = weak.update(cx, |this, cx| {
                    let run = move |this: &mut Tab, window: &mut Window, cx: &mut Context<Tab>| {
                        let plan = plan.clone();
                        this.run_long(s::DELETING_BRANCH, window, cx, move |r, p| async move {
                            let (r, p) = (&r, &p);
                            {
                                // What is lost was shown and, when anything is, confirmed twice.
                                r.delete_branch_in(&plan, which, true, p).await
                            }
                        });
                    };
                    if lost.is_empty() {
                        run(this, window, cx);
                    } else {
                        // A second, explicit confirmation before commits are lost.
                        this.confirm(
                            window,
                            cx,
                            s::FORCE_DELETE_TITLE,
                            s::force_delete_desc(lost.len()),
                            s::FORCE_DELETE,
                            run,
                        );
                    }
                });
            })
        };
        let checked_out = plan.checked_out;
        window.open_dialog(cx, move |dialog, _, cx| {
            let theme = cx.theme().clone();
            let now = chosen.get();
            let row = choices.iter().enumerate().fold(
                div().flex().flex_wrap().gap_1(),
                |row, (i, &w)| {
                    let chosen = chosen.clone();
                    row.child(
                        crate::ui::button::choice(("del-where", i), w == now, Size::Small)
                            .icon(crate::ui::icons::row(match w {
                                DeleteWhere::Local => crate::ui::icons::LOCAL,
                                DeleteWhere::Remote => crate::ui::icons::REMOTE,
                                DeleteWhere::Both => crate::ui::icons::LOCAL_AND_REMOTE,
                            }))
                            .label(label(w))
                            .on_click(move |_, window, _| {
                                chosen.set(w);
                                window.refresh();
                            }),
                    )
                },
            );
            let lost = lost_for(now);
            let mut body = div().flex().flex_col().gap_2().w_full().child(row);
            if checked_out {
                body = body.child(div().text_sm().child(s::DEL_CHECKED_OUT_NOTE));
            }
            if now.remote() {
                body = body.child(div().text_sm().child(s::DEL_REMOTE_NOTE));
            }
            body = if lost.is_empty() {
                body.child(div().text_sm().child(s::DEL_NOTHING_LOST))
            } else {
                const SHOWN: usize = 8;
                body.child(
                    div()
                        .text_sm()
                        .text_color(theme.danger)
                        .child(s::del_lost(lost.len())),
                )
                .children(lost.iter().take(SHOWN).enumerate().map(|(i, c)| {
                    crate::ui::labels::clip(("del-lost", i), format!("{}  {}", c.id, c.summary))
                        .text_xs()
                        .font_family(theme.mono_font_family.clone())
                }))
                .when(lost.len() > SHOWN, |d| {
                    d.child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(format!("{} {}", s::DEL_AND_MORE, lost.len() - SHOWN)),
                    )
                })
            };
            let (go1, go2) = (go.clone(), go.clone());
            dialog
                .title(title.clone())
                .child(body)
                .on_ok(move |_, w, cx| {
                    let go = go1.clone();
                    w.defer(cx, move |w, cx| go(w, cx));
                    true
                })
                .footer(
                    crate::ui::pattern::dialog_footer()
                        .child(
                            crate::ui::button::secondary("del-cancel", Size::Regular)
                                .label(s::CANCEL)
                                .on_click(|_, w, cx| w.close_dialog(cx)),
                        )
                        .child(
                            crate::ui::button::danger("del-ok", Size::Regular)
                                .label(s::DELETE)
                                .on_click(move |_, w, cx| {
                                    w.close_dialog(cx);
                                    go2(w, cx);
                                }),
                        ),
                )
        });
    }

    pub(in crate::ui::tab) fn set_upstream(
        &mut self,
        branch: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let remotes = self.remotes();
        let guess = remotes
            .iter()
            .find(|r| *r == "origin")
            .or(remotes.first())
            .map(|r| format!("{r}/{branch}"))
            .unwrap_or_default();
        self.prompt(
            window,
            cx,
            s::SET_UPSTREAM_TITLE,
            vec![(s::UPSTREAM_NAME, guess)],
            s::SET_UPSTREAM,
            move |this, v, window, cx| {
                let (branch, up) = (branch.clone(), v[0].clone());
                this.run_write(
                    window,
                    cx,
                    move |r| async move {
                        let r = &r;
                        r.set_upstream(&branch, &up)
                            .await
                            .map_err(|e| error_text(&e))
                    },
                    |_, _, _| {},
                );
            },
        );
    }

    pub(in crate::ui::tab) fn delete_tag(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.confirm(
            window,
            cx,
            s::DELETE_TAG_TITLE,
            format!("{} {name}", s::DELETE_TAG_DESC),
            s::DELETE,
            move |this, window, cx| {
                let name = name.clone();
                this.run_write(
                    window,
                    cx,
                    move |r| async move {
                        let r = &r;
                        r.delete_tag(&name).await.map_err(|e| error_text(&e))
                    },
                    |_, _, _| {},
                );
            },
        );
    }

    pub(in crate::ui::tab) fn push_tag(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.run_long_then(
            s::PUSHING,
            window,
            cx,
            move |r, p| async move {
                let (r, p) = (&r, &p);
                {
                    let remote = r.default_remote().await?;
                    r.push_tag(&remote, &name, p).await
                }
            },
            |this, _, cx| this.refresh_remote_tags(cx),
        );
    }
}
