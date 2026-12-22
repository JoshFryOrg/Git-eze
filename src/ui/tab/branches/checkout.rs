//! Checking out, renaming and deleting branches and tags.

use super::*;
use crate::git::branch_ops::RemoteCheckout;
use crate::git::switch::{Changes, Switched, To};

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
        self.switch(To::Branch(name), Changes::AsGitDoes, window, cx);
    }

    /// Switches, asking what to do with uncommitted changes only when git finds them in the way.
    fn switch(&mut self, to: To, changes: Changes, window: &mut Window, cx: &mut Context<Self>) {
        // A local branch shows at once; a new one has no label yet and appears with the refresh.
        let backup = match &to {
            To::Branch(name) | To::Remote { local: name, .. } => self.show_switch(name, cx),
            To::CatchUp { .. } | To::Commit(_) => None,
        };
        let shown = backup.clone();
        let again = to.clone();
        let left = matches!(changes, Changes::Leave(_));
        let name = match &to {
            To::Branch(n) | To::Remote { local: n, .. } | To::CatchUp { local: n, .. } => n.clone(),
            To::Commit(id) => crate::git::oid::short(id, 7).to_string(),
        };
        self.doing(s::SWITCHING, &name);
        self.run_write_full(
            window,
            cx,
            move |r| async move {
                r.switch_to(&to, &changes).await.map_err(|e| {
                    // The worktree list was older than git's answer: still say it in plain words.
                    if crate::git::worktree::is_held_error(&e) {
                        format!("{} {}", s::WT_HELD_TITLE, error_text(&e))
                    } else {
                        error_text(&e)
                    }
                })
            },
            move |this, done, window, cx| match done {
                Switched::Done if left => this.op_notice = Some(s::SWITCH_LEFT.to_string()),
                Switched::Done => {}
                Switched::Clashed => this.op_error = Some(s::SWITCH_CLASHED.to_string()),
                Switched::Blocked => {
                    this.activity_dropped();
                    this.show_switch_undone(shown);
                    this.ask_changes(again, window, cx);
                }
            },
            move |this, e, _, cx| this.switch_refused(backup, e, cx),
        );
    }

    /// The uncommitted changes would be overwritten: bring them along (the default), leave them
    /// in a stash here, or stay.
    fn ask_changes(&mut self, to: To, window: &mut Window, cx: &mut Context<Self>) {
        let weak = cx.entity().downgrade();
        let from = self
            .current_branch()
            .unwrap_or_else(|| s::SWITCH_HERE.into());
        let name = match &to {
            To::Branch(n) | To::Remote { local: n, .. } | To::CatchUp { local: n, .. } => n.clone(),
            To::Commit(id) => crate::git::oid::short(id, 7).to_string(),
        };
        let bring = Changes::Bring(format!(
            "{} {from} {} {name}",
            s::STASH_MOVED,
            s::STASH_MOVED_TO
        ));
        let leave = Changes::Leave(format!("{} {from}", s::STASH_LEFT));
        let go = move |changes: &Changes| {
            let (weak, to, changes) = (weak.clone(), to.clone(), changes.clone());
            move |w: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |this, cx| {
                    this.switch(to.clone(), changes.clone(), w, cx)
                });
            }
        };
        window.open_dialog(cx, move |dialog, _, _| {
            let (on_leave, on_bring, on_enter) = (go(&leave), go(&bring), go(&bring));
            let footer = crate::ui::pattern::dialog_footer()
                .child(
                    crate::ui::button::secondary("switch-cancel", Size::Regular)
                        .label(s::CANCEL)
                        .on_click(|_, w, cx| w.close_dialog(cx)),
                )
                .child(
                    crate::ui::button::secondary("switch-leave", Size::Regular)
                        .label(s::SWITCH_LEAVE)
                        .on_click(move |_, w, cx| {
                            w.close_dialog(cx);
                            on_leave(w, cx);
                        }),
                )
                .child(
                    crate::ui::button::primary("switch-bring", Size::Regular)
                        .label(s::SWITCH_BRING)
                        .on_click(move |_, w, cx| {
                            w.close_dialog(cx);
                            on_bring(w, cx);
                        }),
                );
            dialog
                .title(s::SWITCH_BLOCKED_TITLE)
                .child(div().text_sm().child(s::SWITCH_BLOCKED_DESC))
                .on_ok(move |_, w, cx| {
                    let go = on_enter.clone();
                    w.defer(cx, move |w, cx| go(w, cx));
                    true
                })
                .footer(footer)
        });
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
        self.show_switch_undone(backup);
        self.op_error = Some(e);
        cx.notify();
    }

    fn show_switch_undone(&mut self, backup: Option<crate::app::repo_view::SwitchBackup>) {
        if let (Some(b), Some(state)) = (backup, self.repo.as_mut()) {
            state.undo_switch(b);
        }
    }

    /// Double-click on a remote branch: no local branch creates one tracking it (under a name of
    /// its own when that name already follows another remote); the same
    /// commit checks it out; only behind checks out and fast-forwards; ahead or diverged asks
    /// (check out as it is, the default, or reset to the remote after a backup).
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
                Ok::<_, GitError>(Some((local, plan)))
            }
            .await;
            let (local, read) = match read {
                Ok(None) => return,
                Ok(Some((local, plan))) => (local, Ok(plan)),
                Err(e) => (String::new(), Err(e)),
            };
            let _ = this.update_in(cx, |this, window, cx| match read {
                Err(e) => {
                    this.op_error = Some(error_text(&e));
                    cx.notify();
                }
                Ok(
                    plan @ (RemoteCheckout::Create
                    | RemoteCheckout::Same
                    | RemoteCheckout::FastForward),
                ) => {
                    let (remote, local) = (remote_branch.clone(), local.clone());
                    let to = if plan == RemoteCheckout::FastForward {
                        To::CatchUp { remote, local }
                    } else {
                        To::Remote { remote, local }
                    };
                    this.switch(to, Changes::AsGitDoes, window, cx);
                }
                Ok(RemoteCheckout::Diverged { ahead, behind }) => {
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
                                this.doing(s::RESETTING_BRANCH, &lb);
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
                this.switch(To::Commit(id.clone()), Changes::AsGitDoes, window, cx);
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
                this.doing(s::RENAMING_BRANCH, &new);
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
                this.doing(s::LINKING_BRANCH, "");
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
                this.doing(s::DELETING_TAG, &name);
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
