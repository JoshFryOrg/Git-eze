//! Branches, tags and remotes: the left panel with its menus, the toolbar's Fetch / Pull / Push /
//! Branch / Clone, text prompts, the progress banner for long commands and the background fetch.
//! Every write goes through `run_write` (or `run_long` for network commands), so the graph, refs
//! and status are read again after it.

use std::rc::Rc;

use gpui_kit::component::Disableable as _;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::menu::PopupMenu;

use super::*;
use crate::git::branch_ops::{self, PullMode};
use crate::git::refs::{Ref, split_remote};
use crate::git::runner::Progress;
use crate::git::{GitError, Mode};
use crate::ui::button::Size;
use crate::ui::zoom::px;

/// The text shown for a failed git command: git's own stderr when there is one.
/// Unzoomed width a left panel section header spends besides its title: padding, chevron,
/// icon, gaps and one small button.
const SECTION_HEADER_CHROME: f32 = 120.;
/// How long "Pushed" and the like stay after the refresh that shows the result.
const DONE_SHOWN_MS: u64 = 2500;

/// What a long command's notice says once it has finished.
pub(super) fn done_label(running: &'static str) -> &'static str {
    match running {
        s::FETCHING => s::FETCHED,
        s::PULLING => s::PULLED,
        s::PUSHING => s::PUSHED,
        s::COMMITTING_AND_PUSHING => s::COMMITTED_AND_PUSHED,
        _ => s::DONE,
    }
}

pub(super) fn error_text(e: &GitError) -> String {
    match e {
        GitError::Failed { stderr, .. } if !stderr.is_empty() => {
            super::signin_dialog::refusal_text(stderr)
                .or_else(|| plain_error(stderr).map(str::to_string))
                .unwrap_or_else(|| stderr.clone())
        }
        GitError::Cancelled => s::CANCELLED.to_string(),
        GitError::Other(m) => plain_error(m).map_or_else(|| m.clone(), str::to_string),
        other => other.to_string(),
    }
}

/// git's failure in one plain sentence, when [`problem::classify`] recognises it; git's own text
/// stays in the command log.
pub(super) fn plain_error(stderr: &str) -> Option<&'static str> {
    use crate::git::problem::{self, Problem};
    Some(match problem::classify(stderr)? {
        Problem::NoRemote => s::ERR_NO_REMOTE,
        Problem::Behind => s::ERR_BEHIND,
        Problem::StaleLease => s::ERR_STALE_LEASE,
        Problem::SignIn => s::ERR_SIGN_IN,
        Problem::SshKey => s::ERR_SSH_KEY,
        Problem::NotFound => s::ERR_NOT_FOUND,
        Problem::Offline => s::ERR_OFFLINE,
        Problem::RemoteExists => s::ERR_REMOTE_EXISTS,
        Problem::NoCommits => s::ERR_NO_COMMITS,
        Problem::LocalChanges => s::ERR_LOCAL_CHANGES,
        Problem::Locked => s::ERR_LOCKED,
    })
}

type Menu = PopupMenu;
/// A window action shared by several buttons of one dialog.
type WindowAction = Rc<dyn Fn(&mut Window, &mut App)>;

fn offer_signin_after_push(github: bool, signed_out: bool, offered: bool) -> bool {
    github && signed_out && !offered
}

impl Tab {
    /// Pins `full_ref` to the graph's leftmost lane, or unpins it when it already is (D9); saved
    /// for this repository, and every tab showing it lays its graph out again.
    pub(super) fn toggle_pin_branch(&mut self, full_ref: String, cx: &mut Context<Self>) {
        let Some(state) = self.repo.as_mut() else {
            return;
        };
        let pin = (state.pinned_branch.as_deref() != Some(full_ref.as_str())).then_some(full_ref);
        state.pinned_branch = pin.clone();
        state.relayout();
        let root = state.repo.root.clone();
        crate::ui::app_state::update_settings(cx, |st| {
            st.update_repo(&root, |p| p.pinned_branch = pin)
        });
        self.refresh_soon(cx);
        cx.notify();
    }

    /// Runs a network command (fetch, pull, push, clone-like) with the progress banner and a
    /// Cancel button, then refreshes.
    pub(super) fn run_long<F: Future<Output = Result<(), GitError>> + Send + 'static>(
        &mut self,
        label: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(Repo, Progress) -> F + Send + 'static,
    ) {
        self.run_long_then(label, window, cx, f, |_, _, _| {});
    }

    /// As `run_long`, with `on_ok` after a success.
    pub(super) fn run_long_then<F: Future<Output = Result<(), GitError>> + Send + 'static>(
        &mut self,
        label: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(Repo, Progress) -> F + Send + 'static,
        on_ok: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        if self.progress.is_some() {
            return; // One long command at a time.
        }
        let p = self.start_progress(label, cx);
        self.run_write(
            window,
            cx,
            move |r| async move { f(r, p).await.map_err(|e| error_text(&e)) },
            on_ok,
        );
    }

    /// As `run_long_then`, with `on_err` deciding how a failure is shown.
    pub(super) fn run_long_full<F: Future<Output = Result<(), String>> + Send + 'static>(
        &mut self,
        label: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(Repo, Progress) -> F + Send + 'static,
        on_ok: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        on_err: impl FnOnce(&mut Self, String, &mut Window, &mut Context<Self>) + 'static,
    ) {
        if self.progress.is_some() {
            return; // One long command at a time.
        }
        let p = self.start_progress(label, cx);
        self.run_write_full(
            window,
            cx,
            move |r| f(r, p),
            move |this, (), w, cx| on_ok(this, w, cx),
            on_err,
        );
    }

    /// Shows the progress banner and repaints it while the command runs.
    pub(super) fn start_progress(
        &mut self,
        label: &'static str,
        cx: &mut Context<Self>,
    ) -> Progress {
        let p = Progress::default();
        self.progress = Some((label, p.clone()));
        self._progress_task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(150))
                    .await;
                let alive = this.update(cx, |this, cx| {
                    cx.notify();
                    this.progress.is_some()
                });
                if !matches!(alive, Ok(true)) {
                    break;
                }
            }
        }));
        cx.notify();
        p
    }

    /// A dialog with one text input per field: (label, initial value). `on_ok` gets the values.
    pub(super) fn prompt(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        title: &'static str,
        fields: Vec<(&'static str, String)>,
        ok: &'static str,
        on_ok: impl Fn(&mut Self, Vec<String>, &mut Window, &mut Context<Self>) + 'static,
    ) {
        self.prompt_checked(window, cx, (title, ok), fields, |_| None, on_ok);
    }

    /// [`Self::prompt`] whose OK button is disabled, saying why, while `check` (given the
    /// trimmed values) returns a reason.
    pub(super) fn prompt_checked(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        (title, ok): (&'static str, &'static str),
        fields: Vec<(&'static str, String)>,
        check: impl Fn(&[String]) -> Option<&'static str> + 'static,
        on_ok: impl Fn(&mut Self, Vec<String>, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let inputs: Vec<(&'static str, Entity<InputState>)> = fields
            .into_iter()
            .map(|(label, init)| {
                let input = cx.new(|cx| {
                    InputState::new(window, cx)
                        .placeholder(label)
                        .default_value(init)
                });
                (label, input)
            })
            .collect();
        let first = inputs.first().map(|(_, i)| i.read(cx).focus_handle(cx));
        let weak = cx.entity().downgrade();
        let values = inputs.clone();
        let checked = inputs.clone();
        crate::ui::modal::ask_checked(
            window,
            cx,
            crate::ui::modal::Ask {
                title: title.into(),
                ok: ok.into(),
                main: crate::ui::modal::Main::Primary,
            },
            move |_, _| {
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .children(inputs.iter().map(|(label, input)| {
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .w_full()
                            .child(div().text_xs().child(*label))
                            .child(Input::new(input).cleanable(true))
                    }))
                    .into_any_element()
            },
            first,
            move |cx| {
                let vals: Vec<String> = checked
                    .iter()
                    .map(|(_, i)| i.read(cx).value().trim().to_string())
                    .collect();
                check(&vals).map(SharedString::from)
            },
            move |window, cx| {
                let vals: Vec<String> = values
                    .iter()
                    .map(|(_, i)| i.read(cx).value().trim().to_string())
                    .collect();
                let _ = weak.update(cx, |this, cx| on_ok(this, vals, window, cx));
            },
        );
    }

    // Actions

    pub(super) fn create_branch_at(
        &mut self,
        at: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.ai_available(cx) {
            self.create_branch_with_ai(at, window, cx);
            return;
        }
        self.prompt(
            window,
            cx,
            s::CREATE_BRANCH_TITLE,
            vec![(s::BRANCH_NAME, String::new())],
            s::CREATE_BRANCH,
            move |this, v, window, cx| {
                let (name, at) = (v[0].clone(), at.clone());
                this.run_write(
                    window,
                    cx,
                    move |r| async move {
                        let r = &r;
                        {
                            r.create_branch(&name, &at, true)
                                .await
                                .map_err(|e| error_text(&e))
                        }
                    },
                    |_, _, _| {},
                );
            },
        );
    }

    /// The create-branch dialog with "Suggest names" (D8: only when AI is available): what
    /// is typed in the name box is sent as the description, and Claude's valid names show as
    /// buttons that fill the box. Creating stays the dialog's own button.
    fn create_branch_with_ai(&mut self, at: String, window: &mut Window, cx: &mut Context<Self>) {
        use crate::ai::tasks::branch_name;
        let name_in = cx.new(|cx| InputState::new(window, cx).placeholder(s::BRANCH_NAME));
        let names: std::rc::Rc<std::cell::RefCell<Vec<String>>> = Default::default();
        let assist = {
            let (input, names) = (name_in.clone(), names.clone());
            super::ai_assist::Assist::new(move |ws, me, window, cx| {
                let description = input.read(cx).value().trim().to_string();
                if description.is_empty() {
                    ws.op_error = Some(s::AI_BRANCH_NEED_TEXT.into());
                    cx.notify();
                    return;
                }
                let names = names.clone();
                ws.assist_run(
                    me,
                    window,
                    cx,
                    move |repo| async move {
                        let repo = &repo;
                        let prefixes =
                            branch_name::prefixes(&branch_name::local_branches(repo).await);
                        let req = branch_name::request(&description, &prefixes);
                        Ok((
                            req,
                            super::ai_assist::Sends::Only(s::AI_BRANCH_SENDS),
                            repo.clone(),
                        ))
                    },
                    |v, repo| async move {
                        Ok(branch_name::valid(&repo, branch_name::parse(&v)?).await)
                    },
                    move |ws, list, cost, window, cx| {
                        if list.is_empty() {
                            ws.op_error = Some(s::AI_BRANCH_NONE.into());
                        }
                        *names.borrow_mut() = list;
                        ws.ai_cost_notice(cost, cx);
                        window.refresh();
                    },
                );
            })
        };
        self.field_dialog(
            window,
            cx,
            (s::CREATE_BRANCH_TITLE, s::BRANCH_NAME, s::CREATE_BRANCH),
            name_in,
            super::ai_assist::AiField {
                id: "branch-ai",
                label: s::AI_BRANCH_SUGGEST,
                tip: s::AI_BRANCH_TIP,
                assist,
                choices: Some(names),
            },
            move |this, name, window, cx| {
                let at = at.clone();
                this.run_write(
                    window,
                    cx,
                    move |r| async move {
                        let r = &r;
                        {
                            r.create_branch(&name, &at, true)
                                .await
                                .map_err(|e| error_text(&e))
                        }
                    },
                    |_, _, _| {},
                );
            },
        );
    }

    pub(super) fn create_tag_at(
        &mut self,
        at: String,
        annotated: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut fields = vec![(s::TAG_NAME, String::new())];
        if annotated {
            fields.push((s::TAG_MESSAGE, String::new()));
        }
        self.prompt(
            window,
            cx,
            if annotated {
                s::CREATE_ANNOTATED_TAG_TITLE
            } else {
                s::CREATE_TAG_TITLE
            },
            fields,
            s::CREATE_TAG,
            move |this, v, window, cx| {
                let name = v[0].clone();
                let message = v.get(1).cloned().filter(|m| !m.is_empty());
                let at = at.clone();
                if annotated && message.is_none() {
                    this.op_error = Some(s::NEED_TAG_MESSAGE.into());
                    cx.notify();
                    return;
                }
                this.run_write(
                    window,
                    cx,
                    move |r| async move {
                        let r = &r;
                        {
                            r.create_tag(&name, &at, message.as_deref())
                                .await
                                .map_err(|e| error_text(&e))
                        }
                    },
                    |_, _, _| {},
                );
            },
        );
    }

    pub(super) fn checkout_local(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.follow_held_branch(&name, window, cx) {
            return;
        }
        self.run_write(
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
            |_, _, _| {},
        );
    }

    /// Double-click on a remote branch: no local branch creates one tracking it; the same
    /// commit checks it out; only behind checks out and fast-forwards; ahead or diverged asks
    /// (check out as it is, the default, or reset to the remote after a backup). Changes to
    /// tracked files refuse with a plain reason.
    pub(super) fn checkout_remote(
        &mut self,
        remote_branch: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let remotes = self.remotes();
        let Some(local) = branch_ops::local_name_for(&remote_branch, &remotes) else {
            return;
        };
        let Some(repo) = self.repo.as_ref().map(|st| st.repo.clone()) else {
            return;
        };
        let (rb, lb) = (remote_branch.clone(), local.clone());
        cx.spawn_in(window, async move |this, cx| {
            let read = async move {
                let plan = repo.remote_checkout_plan(&rb, &lb).await?;
                let dirty = repo.has_tracked_changes().await?;
                Ok::<_, GitError>((plan, dirty))
            }
            .await;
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
                    this.run_write(
                        window,
                        cx,
                        move |r| async move {
                            let r = &r;
                            r.checkout_remote(&rb, &lb)
                                .await
                                .map_err(|e| error_text(&e))
                        },
                        |_, _, _| {},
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
    fn ask_diverged_checkout(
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

    pub(super) fn checkout_commit(
        &mut self,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.confirm(
            window,
            cx,
            s::DETACH_TITLE,
            format!("{} {}", s::DETACH_DESC, &id[..id.len().min(8)]),
            s::CHECKOUT,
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

    fn rename_branch(&mut self, old: String, window: &mut Window, cx: &mut Context<Self>) {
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
    fn delete_branch(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        self.ask_delete_branch(name, None, window, cx);
    }

    /// Delete a remote branch (`origin/x`): there, here, or both (asked, the remote first).
    fn delete_remote_branch(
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
    pub(super) fn ask_delete_branch(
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

    fn show_delete_branch(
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

    fn set_upstream(&mut self, branch: String, window: &mut Window, cx: &mut Context<Self>) {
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

    fn delete_tag(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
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

    fn push_tag(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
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

    pub(super) fn fetch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.run_long_then(
            s::FETCHING,
            window,
            cx,
            move |r, p| async move {
                let (r, p) = (&r, &p);
                r.fetch_all(Mode::User, p).await
            },
            |this, _, cx| {
                this.refresh_remote_tags(cx);
                this.refresh_github(true, cx);
            },
        );
    }

    pub(super) fn pull(&mut self, mode: PullMode, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.pull_mode != mode {
            self.settings.pull_mode = mode;
            super::app_state::update_settings(cx, |s| s.pull_mode = mode);
        }
        self.run_long_then(
            s::PULLING,
            window,
            cx,
            move |r, p| async move {
                let (r, p) = (&r, &p);
                {
                    r.pull(mode, p).await.map_err(|e| {
                        if branch_ops::is_diverged_error(&e) {
                            GitError::Other(s::PULL_DIVERGED.into())
                        } else {
                            e
                        }
                    })?;
                    // LFS files of the new commits, with their own progress (a no-op when the
                    // checkout's filter already fetched them).
                    if r.uses_lfs() && r.lfs_version().await.is_some() {
                        r.lfs_pull(p).await?;
                    }
                    Ok(())
                }
            },
            |this, _, cx| this.refresh_remote_tags(cx),
        );
    }

    /// Let git use its own saved login first. Optional provider sign-in follows a successful
    /// push, and is never a condition for git to push.
    pub(super) fn push(&mut self, force: bool, window: &mut Window, cx: &mut Context<Self>) {
        // No remote yet: publish it (create on GitHub or add an address), then push.
        if self.repo.as_ref().is_some_and(|s| s.remotes.is_empty()) {
            self.open_publish(false, window, cx);
            return;
        }
        self.push_with(force, false, window, cx);
    }

    /// Ask once for this repository, after git has already completed the user's push.
    pub(super) fn offer_push_signin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(st) = self.repo.as_ref() else { return };
        let prefs = app_state::settings(cx).repo(&st.repo.root);
        if !offer_signin_after_push(
            st.forge.kind == crate::forge::ForgeKind::GitHub,
            self.needs_sign_in(cx),
            prefs.push_signin_offered,
        ) {
            return;
        }
        let root = st.repo.root.clone();
        app_state::update_settings(cx, |settings| {
            settings.update_repo(&root, |prefs| prefs.push_signin_offered = true)
        });
        self.settings = app_state::settings(cx).clone();
        let weak = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, _| {
            let weak = weak.clone();
            dialog.title(s::PUSH_SIGNIN_OFFER).footer(
                crate::ui::pattern::dialog_footer()
                    .child(
                        crate::ui::button::secondary(
                            "push-signin-later",
                            crate::ui::button::Size::Regular,
                        )
                        .label(s::WT_NOT_NOW)
                        .on_click(|_, w, cx| w.close_dialog(cx)),
                    )
                    .child(
                        crate::ui::button::primary(
                            "push-signin-yes",
                            crate::ui::button::Size::Regular,
                        )
                        .label(s::TOK_SIGN_IN)
                        .on_click(move |_, w, cx| {
                            w.close_dialog(cx);
                            let _ = weak.update(cx, |this, cx| this.open_sign_in(None, w, cx));
                        }),
                    ),
            )
        });
    }

    /// Push; `skip_hooks` (only from a failed pre-push hook's banner, confirmed) adds
    /// `--no-verify`. A failure with a pre-push hook installed gets the hook banner with Retry.
    pub(super) fn push_with(
        &mut self,
        force: bool,
        skip_hooks: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let has_upstream = self
            .repo
            .as_ref()
            .and_then(|s| s.status.as_ref())
            .is_some_and(|s| s.branch.upstream.is_some());
        let go = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            let pushed_root = this.root();
            let failed_root = pushed_root.clone();
            this.run_long_full(
                s::PUSHING,
                window,
                cx,
                move |r, p| async move {
                    let (r, p) = (&r, &p);
                    {
                        r.push_branch_with(has_upstream, force, skip_hooks, p)
                            .await
                            .map_err(|e| error_text(&e))
                    }
                },
                move |this, w, cx| {
                    if this.root() == pushed_root {
                        this.offer_push_signin(w, cx);
                    }
                },
                move |this, e, w, cx| {
                    if this.root() == failed_root
                        && this.signin_after_push_failure(&e, force, w, cx)
                    {
                        return;
                    }
                    if crate::git::lfs::is_locked_push_error(&e) {
                        // git-lfs's pre-push hook refused: skipping hooks would skip the upload.
                        this.op_error = Some(format!("{}\n\n{e}", s::LFS_PUSH_LOCKED));
                        cx.notify();
                        return;
                    }
                    this.report_hook_failure(
                        crate::git::hooks::HookedOp::Push,
                        e,
                        std::rc::Rc::new(move |this, skip, w, cx| {
                            this.push_with(force, skip, w, cx)
                        }),
                        cx,
                    )
                },
            );
        };
        if force {
            // The preview names the remote commits replaced and warns when the remote moved.
            self.confirm_with_preview(
                window,
                cx,
                crate::git::preview::Risky::ForcePush,
                (s::FORCE_PUSH_TITLE, s::FORCE_PUSH),
                s::FORCE_PUSH_DESC.to_string(),
                go,
            );
        } else {
            go(self, window, cx);
        }
    }

    pub(super) fn signin_after_push_failure(
        &mut self,
        error: &str,
        force: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if error == s::ERR_SIGN_IN && self.needs_sign_in(cx) {
            self.open_sign_in(Some(super::signin_dialog::After::Push { force }), w, cx);
            true
        } else {
            false
        }
    }

    pub(super) fn start_clone(
        &mut self,
        url: String,
        dest: PathBuf,
        opts: crate::git::large::CloneOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.progress.is_some() {
            return;
        }
        let p = self.start_progress(s::CLONING, cx);
        let (git, log) = (self.settings.git(), self.log.clone());
        self.busy = true;
        self.op_error = None;
        self.open_error = None;
        cx.spawn_in(window, async move |this, cx| {
            let target = dest.clone();
            let result =
                async move { branch_ops::clone_with(&git, &url, &target, opts, &log, &p).await }
                    .await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                this.progress = None;
                match result {
                    Ok(()) => this.open(dest, cx),
                    Err(e) => {
                        let text = error_text(&e);
                        this.open_error = Some(text.clone());
                        this.op_error = Some(text);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Restarts the background fetch timer for the open repo (off when the interval is 0).
    pub(super) fn schedule_background_fetch(&mut self, cx: &mut Context<Self>) {
        let minutes = self.settings.fetch_interval_minutes;
        if minutes == 0 {
            self._fetch_task = None;
            return;
        }
        self._fetch_task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_secs(u64::from(minutes) * 60))
                    .await;
                let repo = this.update(cx, |this, _| {
                    // Skip a round while the user's own command is running.
                    if this.busy || this.progress.is_some() {
                        None
                    } else {
                        this.repo.as_ref().map(|s| s.repo.clone())
                    }
                });
                let Ok(repo) = repo else { break };
                let Some(repo) = repo else { continue };
                let result =
                    async move { repo.fetch_all(Mode::Background, &Progress::default()).await }
                        .await;
                if let Err(e) = &result {
                    tracing::info!("background fetch failed: {e}");
                }
                let ok = result.is_ok();
                if this
                    .update(cx, |this, cx| {
                        this.refresh_soon(cx);
                        if ok {
                            this.refresh_remote_tags(cx);
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        }));
    }

    fn remotes(&self) -> Vec<String> {
        self.repo
            .as_ref()
            .map(|s| s.remotes.clone())
            .unwrap_or_default()
    }

    // Rendering

    /// Fetch, Pull (with its mode menu), Push (force-with-lease only from its menu), Branch.
    pub(super) fn render_remote_buttons(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = self.busy || self.progress.is_some();
        let mode = self.settings.pull_mode;
        let bare = self.repo.as_ref().is_some_and(|s| s.repo.bare);
        let (ahead, behind) = self
            .repo
            .as_ref()
            .and_then(|s| s.status.as_ref())
            .map_or((0, 0), |st| (st.branch.ahead, st.branch.behind));
        let weak = cx.entity().downgrade();
        let weak2 = weak.clone();
        div()
            .flex()
            .items_center()
            .gap_1()
            .child(
                self.tool("fetch", crate::ui::icons::FETCH, s::FETCH)
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, w, cx| this.fetch(w, cx))),
            )
            .child(
                self.tool("pull-main", crate::ui::icons::PULL, s::PULL)
                    .count((behind > 0).then(|| format!("↓{behind}")))
                    .tooltip(s::PULL_TIP)
                    .menu_tip(s::PULL_OPTIONS)
                    .on_click(cx.listener(move |this, _, w, cx| this.pull(mode, w, cx)))
                    .disabled(busy || bare)
                    .menu(crate::ui::menus::full(move |menu: Menu, _, _| {
                        let mut menu = menu;
                        for (m, label) in [
                            (PullMode::FfIfPossible, s::PULL_FF),
                            (PullMode::FfOnly, s::PULL_FF_ONLY),
                            (PullMode::Rebase, s::PULL_REBASE),
                        ] {
                            let weak = weak.clone();
                            menu = menu.item(
                                crate::ui::menus::item(label).checked(m == mode).on_click(
                                    move |_, window, cx| {
                                        let _ =
                                            weak.update(cx, |this, cx| this.pull(m, window, cx));
                                    },
                                ),
                            );
                        }
                        menu
                    })),
            )
            .child(
                self.tool("push-main", crate::ui::icons::PUSH, s::PUSH)
                    .count((ahead > 0).then(|| format!("↑{ahead}")))
                    .menu_tip(s::PUSH_OPTIONS)
                    .on_click(cx.listener(|this, _, w, cx| this.push(false, w, cx)))
                    .disabled(busy)
                    .menu(crate::ui::menus::full(move |menu: Menu, _, _| {
                        let (a, b) = (weak2.clone(), weak2.clone());
                        menu.item(
                            crate::ui::menus::item(s::PUSH).on_click(move |_, window, cx| {
                                let _ = a.update(cx, |this, cx| this.push(false, window, cx));
                            }),
                        )
                        .item(
                            crate::ui::menus::item(s::FORCE_PUSH_MENU).on_click(
                                move |_, window, cx| {
                                    let _ = b.update(cx, |this, cx| this.push(true, window, cx));
                                },
                            ),
                        )
                    })),
            )
            .child(crate::ui::toolbar::separator(cx))
            .child(
                self.tool("branch", crate::ui::icons::NEW_BRANCH, s::BRANCH)
                    .disabled(busy)
                    .on_click(
                        cx.listener(|this, _, w, cx| this.create_branch_at("HEAD".into(), w, cx)),
                    ),
            )
    }

    /// Clears the finished notice a moment after the refresh that shows its result.
    pub(super) fn clear_done_later(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(DONE_SHOWN_MS))
                .await;
            let _ = this.update(cx, |this, cx| {
                this.progress_done = None;
                cx.notify();
            });
        })
        .detach();
    }

    /// The running command's name, git's last progress line and Cancel, then what it finished;
    /// floating over the top of the panes, so nothing under it moves when it comes and goes.
    pub(super) fn render_progress_toast(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = cx.theme().clone();
        let content = crate::ui::pattern::banner(crate::ui::pattern::Tone::Info, cx);
        let content = if let Some((label, p)) = self.progress.as_ref() {
            let p = p.clone();
            content
                .child(div().font_weight(FontWeight::SEMIBOLD).child(*label))
                .child(
                    div()
                        .min_w_0()
                        .max_w(px(crate::ui::layout::TOAST_LINE_W))
                        .truncate()
                        .text_color(theme.muted_foreground)
                        .child(p.line()),
                )
                .child(crate::ui::toolbar::pointer(
                    crate::ui::button::secondary("cancel-op", crate::ui::button::Size::Small)
                        .label(s::CANCEL)
                        .on_click(move |_, _, _| p.cancel()),
                    true,
                ))
        } else {
            content
                .child(crate::ui::icons::inline(crate::ui::icons::DONE).text_color(theme.success))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(self.progress_done?),
                )
        };
        Some(
            div()
                .absolute()
                .top(px(crate::ui::layout::TOAST_INSET))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    div()
                        .id("progress-toast")
                        .occlude()
                        .max_w(px(crate::ui::layout::TOAST_MAX_W))
                        .bg(theme.popover)
                        .border_1()
                        .border_color(theme.border)
                        .rounded(theme.radius)
                        .shadow_md()
                        .overflow_hidden()
                        .child(content.py_2()),
                )
                .into_any_element(),
        )
    }

    /// The last error, in the flow above the panes (it stays until dismissed).
    pub(super) fn render_banners(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div().flex_none().when_some(
            self.op_error
                .clone()
                .filter(|e| super::history::shows_as_error(e)),
            |d, e| {
                d.child(
                    crate::ui::pattern::banner(crate::ui::pattern::Tone::Danger, cx)
                        .items_start()
                        .child(
                            div()
                                .id("op-error")
                                .flex_1()
                                .min_w_0()
                                .max_h(px(110.))
                                .overflow_y_scrollbar()
                                .child(e),
                        )
                        .when(self.ai_available(cx), |d| {
                            d.child(crate::ui::toolbar::pointer(
                                crate::ui::button::ghost(
                                    "explain-error",
                                    crate::ui::button::Size::Small,
                                )
                                .label(s::AI_EXPLAIN)
                                .tooltip(s::AI_EXPLAIN_TIP)
                                .disabled(self.busy)
                                .on_click(
                                    cx.listener(|this, _, w, cx| this.ai_explain_error(w, cx)),
                                ),
                                !self.busy,
                            ))
                        })
                        .child(crate::ui::toolbar::pointer(
                            crate::ui::button::secondary(
                                "dismiss-error",
                                crate::ui::button::Size::Small,
                            )
                            .label(s::DISMISS)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.op_error = None;
                                cx.notify();
                            })),
                            true,
                        )),
                )
            },
        )
    }

    /// Whether the left panel section `key` is open (sections start open; closing one is
    /// remembered for the repository).
    pub(super) fn section_open(&self, key: &str) -> bool {
        !self.collapsed.contains(key)
    }

    /// Opens or closes a left panel section and remembers it for this repository.
    pub(super) fn toggle_section(&mut self, key: &'static str, cx: &mut Context<Self>) {
        if !self.collapsed.remove(key) {
            self.collapsed.insert(key.to_string());
        }
        let list: Vec<String> = self.collapsed.iter().cloned().collect();
        if let Some(root) = self.repo.as_ref().map(|s| s.repo.root.clone()) {
            crate::ui::app_state::update_settings(cx, |st| {
                st.update_repo(&root, |p| {
                    p.collapsed = list;
                    p.collapsed.sort();
                })
            });
        }
        cx.notify();
    }

    /// Opens or closes every left panel section at once (keyboard: the command palette).
    pub(super) fn set_all_sections(&mut self, open: bool, cx: &mut Context<Self>) {
        for key in SECTIONS {
            if self.section_open(key) != open {
                self.toggle_section(key, cx);
            }
        }
    }

    /// From the folded rail: opens the panel with only the section `key` open, every other
    /// section closed, so the click lands on what was asked for.
    pub(super) fn open_only_section(&mut self, key: &str, cx: &mut Context<Self>) {
        for k in SECTIONS {
            if self.section_open(k) != (k == key) {
                self.toggle_section(k, cx);
            }
        }
        if self.panels.folded {
            self.toggle_sidebar(cx);
        }
    }

    /// A left panel section's header: chevron, icon, title with its count; a click opens or
    /// closes the section. Callers may add buttons on the right.
    pub(super) fn section_header(
        &self,
        key: &'static str,
        icon: IconName,
        title: String,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = cx.theme().clone();
        let open = self.section_open(key);
        div()
            .id(SharedString::from(format!("section-{key}")))
            .flex()
            .items_center()
            .gap_2()
            .mt_2()
            .px_1()
            .map(crate::ui::size::header_row)
            .radius_row()
            .cursor_pointer()
            .hover(|d| d.bg(theme.list_hover))
            .text_color(theme.muted_foreground)
            .child(
                crate::ui::icons::inline(if open {
                    crate::ui::icons::DISCLOSURE_OPEN
                } else {
                    crate::ui::icons::DISCLOSURE_CLOSED
                })
                .text_color(theme.muted_foreground),
            )
            .child(crate::ui::icons::row(icon).text_color(theme.muted_foreground))
            .child({
                // A tooltip only when the title may be cut off: the panel less its padding,
                // chevron, icon and gaps, and room for a header button.
                let avail = self.panels.sidebar - SECTION_HEADER_CHROME;
                let id = SharedString::from(format!("section-t-{key}"));
                let fits = crate::ui::labels::surely_fits(&title, 12., avail);
                if fits {
                    crate::ui::labels::clip_plain(id, title)
                } else {
                    crate::ui::labels::clip(id, title)
                }
                .flex_1()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
            })
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_section(key, cx)))
    }

    /// The left panel: local branches with ahead/behind, each remote with its branches, tags,
    /// then the stash, worktree and GitHub sections. A virtual list (`gpui::list`): only the
    /// rows on screen are built, so 5,000 branches cost what 40 do (plan `performance`, P5).
    pub(super) fn render_sidebar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        if self.panels.folded {
            return self.render_rail(cx);
        }
        let items = self.side_items();
        sync_list(&self.side_list, &self.side_rows, &items);
        self.side_rows = Rc::new(items);
        div()
            .id("sidebar")
            .w(px(self.panels.sidebar))
            .flex_none()
            .h_full()
            .px_2()
            .border_r_1()
            .border_color(theme.sidebar_border)
            .bg(theme.sidebar)
            .child(
                list(
                    self.side_list.clone(),
                    // Each row fills the panel's width, as it did in a plain column.
                    cx.processor(|this, ix: usize, _, cx| {
                        div()
                            .w_full()
                            .child(this.render_side_item(ix, cx))
                            .into_any_element()
                    }),
                )
                .size_full(),
            )
            .vertical_scrollbar(&self.side_list)
            .into_any_element()
    }

    /// What the left panel lists, top to bottom: cheap values, so a refresh can tell which rows
    /// moved without building any of them.
    fn side_items(&self) -> Vec<SideItem> {
        let state = self.repo.as_ref().expect("repo open");
        let mut out = vec![SideItem::Top, SideItem::Header("local")];
        let of = |kind: RefKind| -> Vec<(usize, &Ref)> {
            state
                .refs
                .iter()
                .enumerate()
                .filter(|(_, r)| r.kind == kind)
                .collect()
        };
        if self.section_open("local") {
            let refs = of(RefKind::Branch);
            let names: Vec<&str> = refs.iter().map(|(_, r)| r.name.as_str()).collect();
            self.tree_items("local", &names, 0, &mut out, |i, label, depth| {
                SideItem::Branch {
                    at: refs[i].0,
                    ix: i,
                    label,
                    depth,
                }
            });
        }
        out.push(SideItem::Header("remote"));
        if self.section_open("remote") {
            let refs = of(RefKind::Remote);
            for remote in &state.remotes {
                out.push(SideItem::RemoteHead(remote.clone()));
                let mine: Vec<(usize, usize, &str)> = refs
                    .iter()
                    .enumerate()
                    .filter_map(|(i, (at, r))| {
                        split_remote(&r.name, &state.remotes)
                            .filter(|(rm, _)| rm == remote)
                            .map(|(_, short)| (i, *at, short))
                    })
                    .collect();
                let names: Vec<&str> = mine.iter().map(|m| m.2).collect();
                let section = format!("remote/{remote}");
                self.tree_items(&section, &names, 1, &mut out, |j, label, depth| {
                    SideItem::Remote {
                        at: mine[j].1,
                        ix: mine[j].0,
                        label,
                        depth,
                    }
                });
            }
        }
        out.push(SideItem::Header("tags"));
        if self.section_open("tags") {
            let refs = of(RefKind::Tag);
            let names: Vec<&str> = refs.iter().map(|(_, r)| r.name.as_str()).collect();
            self.tree_items("tags", &names, 0, &mut out, |i, label, depth| {
                SideItem::Tag {
                    at: refs[i].0,
                    ix: i,
                    label,
                    depth,
                }
            });
        }
        out.extend([SideItem::Tail(0), SideItem::Tail(1), SideItem::Tail(2)]);
        out
    }

    /// One row of the left panel, built only when it is on screen.
    fn render_side_item(&mut self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(item) = self.side_rows.get(ix).cloned() else {
            return div().into_any_element();
        };
        let theme = cx.theme().clone();
        let state = self.repo.as_ref().expect("repo open");
        let referred = |at: usize| state.refs.get(at).cloned();
        match item {
            SideItem::Top => div()
                .flex()
                .justify_end()
                .pt_1()
                .child(crate::ui::toolbar::pointer(
                    crate::ui::button::ghost("fold-sidebar", crate::ui::button::Size::Small)
                        .icon(crate::ui::icons::FOLD_PANEL)
                        .tooltip(s::CMD_TOGGLE_SIDEBAR)
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx))),
                    true,
                ))
                .into_any_element(),
            SideItem::Header(key) => {
                let count = |k| state.refs_of(k).count();
                let (icon, title) = match key {
                    "local" => (
                        crate::ui::icons::LOCAL,
                        format!("{} ({})", s::LOCAL, count(RefKind::Branch)),
                    ),
                    "remote" => (
                        crate::ui::icons::REMOTE,
                        format!("{} ({})", s::REMOTE, state.remotes.len()),
                    ),
                    _ => (
                        crate::ui::icons::TAG,
                        format!("{} ({})", s::TAGS, count(RefKind::Tag)),
                    ),
                };
                self.section_header(key, icon, title, cx).into_any_element()
            }
            SideItem::Folder {
                key,
                name,
                count,
                depth,
            } => self.folder_row(key, name, count, depth, cx),
            SideItem::RemoteHead(remote) => {
                let pics = self.remote_pics();
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .pt_1()
                    .text_color(theme.muted_foreground)
                    .child(crate::ui::labels::remote_face(
                        &remote,
                        &pics,
                        px(14.),
                        &theme,
                    ))
                    .child(crate::ui::labels::clip(
                        SharedString::from(format!("remote-head-{remote}")),
                        remote.clone(),
                    ))
                    .into_any_element()
            }
            SideItem::Branch {
                at,
                ix,
                label,
                depth,
            } => match referred(at) {
                Some(r) => self.branch_row(ix, r, label, depth, cx).into_any_element(),
                None => div().into_any_element(),
            },
            SideItem::Remote {
                at,
                ix,
                label,
                depth,
            } => match referred(at) {
                Some(r) => self.remote_row(ix, r, label, depth, cx).into_any_element(),
                None => div().into_any_element(),
            },
            SideItem::Tag {
                at,
                ix,
                label,
                depth,
            } => match referred(at) {
                Some(r) => self.tag_row(ix, r, label, depth, cx).into_any_element(),
                None => div().into_any_element(),
            },
            SideItem::Tail(which) => {
                let parts = match which {
                    0 => self.render_stash_and_hooks(cx),
                    1 => self.render_worktree_sections(cx),
                    _ => self.render_github_sections(cx),
                };
                div().flex().flex_col().children(parts).into_any_element()
            }
        }
    }

    /// The folded left panel: one icon per section with its count in the tooltip; any of them
    /// unfolds the panel.
    fn render_rail(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let state = self.repo.as_ref().expect("repo open");
        let count = |k| state.refs_of(k).count();
        let items = [
            (
                "local",
                "rail-local",
                crate::ui::icons::LOCAL,
                s::LOCAL,
                count(RefKind::Branch),
            ),
            (
                "remote",
                "rail-remote",
                crate::ui::icons::REMOTE,
                s::REMOTE,
                state.remotes.len(),
            ),
            (
                "tags",
                "rail-tags",
                crate::ui::icons::TAG,
                s::TAGS,
                count(RefKind::Tag),
            ),
            (
                "stashes",
                "rail-stashes",
                crate::ui::icons::STASH,
                s::STASHES,
                state.stashes.len(),
            ),
            (
                "prs",
                "rail-prs",
                crate::ui::icons::PULL_REQUEST,
                s::PULL_REQUESTS,
                state.github.prs.len(),
            ),
        ];
        div()
            .id("sidebar")
            .w(px(self.panels.sidebar))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .gap_1()
            .pt_1()
            .border_r_1()
            .border_color(theme.sidebar_border)
            .bg(theme.sidebar)
            .child(crate::ui::toolbar::pointer(
                crate::ui::button::ghost("unfold-sidebar", crate::ui::button::Size::Small)
                    .icon(crate::ui::icons::FOLD_PANEL)
                    .tooltip(s::CMD_TOGGLE_SIDEBAR)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx))),
                true,
            ))
            .children(items.into_iter().map(|(key, id, icon, label, n)| {
                crate::ui::button::ghost(id, crate::ui::button::Size::Small)
                    .icon(icon)
                    .tooltip(format!("{label} ({n})"))
                    .on_click(cx.listener(move |this, _, _, cx| this.open_only_section(key, cx)))
            }))
            .into_any_element()
    }

    fn row_base(&self, id: (&'static str, usize), cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme();
        div()
            .id(id)
            .flex()
            .items_center()
            .gap_1()
            .px_2()
            .radius_row()
            .cursor_pointer()
            .hover(|d| d.bg(theme.list_hover))
    }

    /// Left panel rows for slash-separated names folded into folders (`app::name_tree`), pushed
    /// onto `out`: folder rows open or close for this session; `leaf` makes the item for each
    /// name, given its index in `names`, its last part and its depth. `indent` adds levels.
    fn tree_items(
        &self,
        section: &str,
        names: &[&str],
        indent: usize,
        out: &mut Vec<SideItem>,
        mut leaf: impl FnMut(usize, String, usize) -> SideItem,
    ) {
        let rows = crate::app::name_tree::build(names.iter().copied());
        let key = |path: &str| format!("{section}:{path}");
        let shown =
            crate::app::name_tree::visible(&rows, |p| !self.closed_folders.contains(&key(p)));
        for i in shown {
            match &rows[i] {
                crate::app::name_tree::NameRow::Folder {
                    depth,
                    name,
                    path,
                    count,
                } => out.push(SideItem::Folder {
                    key: key(path),
                    name: name.clone(),
                    count: *count,
                    depth: indent + depth,
                }),
                crate::app::name_tree::NameRow::Leaf { depth, name, index } => {
                    out.push(leaf(*index, name.clone(), indent + depth));
                }
            }
        }
    }

    /// A name folder's row: chevron, folder icon, name and count; a click opens or closes it.
    fn folder_row(
        &self,
        k: String,
        name: String,
        count: usize,
        depth: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let open = !self.closed_folders.contains(&k);
        let id = SharedString::from(format!("folder-{k}"));
        div()
            .id(id.clone())
            .flex()
            .items_center()
            .gap_1()
            .px_2()
            .pl(px(8. + 12. * depth as f32))
            .radius_row()
            .cursor_pointer()
            .hover(|d| d.bg(theme.list_hover))
            .text_color(theme.muted_foreground)
            .child(crate::ui::icons::inline(if open {
                crate::ui::icons::DISCLOSURE_OPEN
            } else {
                crate::ui::icons::DISCLOSURE_CLOSED
            }))
            .child(crate::ui::icons::inline(crate::ui::icons::FOLDER))
            .child(crate::ui::labels::clip(SharedString::from(format!("{id}-t")), name).flex_1())
            .child(div().flex_none().text_xs().child(count.to_string()))
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.closed_folders.remove(&k) {
                    this.closed_folders.insert(k.clone());
                }
                cx.notify();
            }))
            .into_any_element()
    }

    fn branch_row(
        &self,
        ix: usize,
        r: Ref,
        label: String,
        depth: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let track = if r.gone {
            s::GONE.to_string()
        } else {
            let mut t = String::new();
            if r.ahead > 0 {
                t.push_str(&format!("↑{}", r.ahead));
            }
            if r.behind > 0 {
                t.push_str(&format!(" ↓{}", r.behind));
            }
            t.trim().to_string()
        };
        let unpushed = crate::app::ref_labels::is_unpushed(&r);
        let elsewhere = self
            .repo
            .as_ref()
            .and_then(|s| s.held_elsewhere(&r.name))
            .map(|w| format!("{} {}", s::WT_ELSEWHERE, w.path.display()));
        let is_head = r.is_head;
        let text = if is_head {
            format!("● {label}")
        } else {
            label
        };
        let menu = ref_menu(cx.entity().downgrade(), r.clone());
        let activate = r.clone();
        self.row_base(("branch", ix), cx)
            .pl(px(8. + 12. * depth as f32))
            .when(is_head, |d| d.font_weight(FontWeight::BOLD))
            .child(crate::ui::labels::clip(("branch-name", ix), text).flex_1())
            .when(unpushed, |d| {
                d.child(
                    div()
                        .id(("unpushed", ix))
                        .flex_none()
                        .child(
                            crate::ui::icons::inline(crate::ui::icons::UNPUSHED)
                                .text_color(theme.muted_foreground),
                        )
                        .tooltip(crate::ui::menus::tip(s::NOT_PUSHED)),
                )
            })
            .when_some(elsewhere, |d, tip| {
                d.child(
                    div()
                        .id(("elsewhere", ix))
                        .flex_none()
                        .child(
                            crate::ui::icons::inline(crate::ui::icons::WORKTREE)
                                .text_color(theme.muted_foreground),
                        )
                        .tooltip(crate::ui::menus::tip(tip.clone())),
                )
            })
            .when(!track.is_empty(), |d| {
                d.child(
                    div()
                        .flex_none()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(track),
                )
            })
            .on_click(cx.listener(move |this, e: &ClickEvent, w, cx| {
                if e.click_count() == 2 {
                    this.activate_ref(activate.clone(), w, cx);
                }
            }))
            .context_menu(crate::ui::menus::full(menu))
    }

    fn remote_row(
        &self,
        ix: usize,
        r: Ref,
        short: String,
        depth: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let menu = ref_menu(cx.entity().downgrade(), r.clone());
        let activate = r.clone();
        self.row_base(("remote", ix), cx)
            .pl(px(8. + 12. * depth as f32))
            .child(crate::ui::labels::clip(("remote-name", ix), short).flex_1())
            .on_click(cx.listener(move |this, e: &ClickEvent, w, cx| {
                if e.click_count() == 2 {
                    this.activate_ref(activate.clone(), w, cx);
                }
            }))
            .context_menu(crate::ui::menus::full(menu))
    }

    fn tag_row(
        &self,
        ix: usize,
        r: Ref,
        label: String,
        depth: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let local_only = self
            .repo
            .as_ref()
            .and_then(|s| s.remote_tags.as_ref())
            .is_some_and(|t| !t.contains(&r.name));
        let menu = ref_menu(cx.entity().downgrade(), r.clone());
        self.row_base(("tag", ix), cx)
            .pl(px(8. + 12. * depth as f32))
            .child(crate::ui::labels::clip(("tag-name", ix), label).flex_1())
            .when(local_only, |d| {
                d.child(
                    div()
                        .id(("local-only", ix))
                        .flex_none()
                        .child(
                            crate::ui::icons::inline(crate::ui::icons::LOCAL_ONLY)
                                .text_color(theme.muted_foreground),
                        )
                        .tooltip(crate::ui::menus::tip(s::LOCAL_ONLY)),
                )
            })
            .context_menu(crate::ui::menus::full(menu))
    }

    /// Double-click on a ref: check out a branch (a remote one as a tracking branch); tags do
    /// nothing, since checking one out detaches HEAD and that asks through the menu.
    pub(super) fn activate_ref(&mut self, r: Ref, window: &mut Window, cx: &mut Context<Self>) {
        match r.kind {
            RefKind::Branch if !r.is_head => self.checkout_local(r.name, window, cx),
            RefKind::Remote => self.checkout_remote(r.name, window, cx),
            _ => {}
        }
    }

    /// Reads which tags the default remote has (`git ls-remote --tags`, `Mode::Background`), after
    /// a fetch, pull or tag push; never on a timer of its own.
    pub(super) fn refresh_remote_tags(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let Some(remote) = state.default_remote() else {
            return;
        };
        let repo = state.repo.clone();
        let root = repo.root.clone();
        cx.spawn(async move |this, cx| {
            let tags = async move { repo.remote_tags(&remote).await }.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(state) = this.repo.as_mut()
                    && state.repo.root == root
                {
                    match tags {
                        Ok(t) => state.remote_tags = Some(t),
                        Err(e) => tracing::info!("could not list remote tags: {e}"),
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

/// The right-click menu for one ref, shared by the left panel and the graph's labels.
pub(super) fn ref_menu(
    weak: WeakEntity<Tab>,
    r: Ref,
) -> impl Fn(Menu, &mut Window, &mut Context<Menu>) -> Menu + 'static {
    move |menu: Menu, window, cx| {
        let github = weak
            .upgrade()
            .and_then(|w| w.read(cx).repo.as_ref().and_then(|s| s.github_repo.clone()));
        // Start a change request only where the forge has them (never for plain git).
        let can_cr = weak
            .upgrade()
            .is_some_and(|w| w.read(cx).forge_capabilities().change_requests);
        let soloing = weak.upgrade().is_some_and(|w| {
            w.read(cx)
                .repo
                .as_ref()
                .is_some_and(|s| !s.walk.only.is_empty())
        });

        let item = |label: &'static str,
                    arg: String,
                    f: fn(&mut Tab, String, &mut Window, &mut Context<Tab>)| {
            let weak = weak.clone();
            crate::ui::menus::item(label).on_click(move |_, window, cx| {
                let _ = weak.update(cx, |this, cx| f(this, arg.clone(), window, cx));
            })
        };
        let copy = |label: &'static str, text: String| {
            crate::ui::menus::item(label).on_click(move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(text.clone()))
            })
        };
        let pin_item = crate::app::repo_view::full_branch_ref(&r).map(|full| {
            let pinned = weak.upgrade().is_some_and(|w| {
                w.read(cx)
                    .repo
                    .as_ref()
                    .is_some_and(|s| s.pinned_branch.as_deref() == Some(full.as_str()))
            });
            let weak = weak.clone();
            crate::ui::menus::item(if pinned { s::UNPIN } else { s::PIN_TO_LEFT }).on_click(
                move |_, _, cx| {
                    let _ = weak.update(cx, |this, cx| this.toggle_pin_branch(full.clone(), cx));
                },
            )
        });
        let menu = match pin_item {
            Some(i) => menu.item(i).separator(),
            None => menu,
        };
        let n = r.name.clone();
        let in_stack = weak
            .upgrade()
            .is_some_and(|w| w.read(cx).stack_of(&r.name).is_some());
        // A branch checked out in another worktree: open that worktree (here, a tab, a window).
        let held = weak.upgrade().and_then(|w| {
            w.read(cx)
                .repo
                .as_ref()
                .and_then(|s| s.held_elsewhere(&r.name))
                .map(|w| w.path.clone())
        });
        let menu = match (r.kind == RefKind::Branch, held) {
            (true, Some(path)) => {
                use super::tools::Target;
                let open = |label: &'static str, target: Target| {
                    let (weak, path) = (weak.clone(), path.clone());
                    crate::ui::menus::item(label).on_click(move |_, window, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.open_worktree(path.clone(), target, window, cx)
                        });
                    })
                };
                menu.item(open(s::WT_OPEN_ITS, Target::Here))
                    .item(open(s::WT_OPEN_ITS_TAB, Target::NewTab))
                    .item(open(s::WT_OPEN_ITS_WINDOW, Target::NewWindow))
                    .separator()
            }
            _ => menu,
        };
        // Every item has an icon; related actions sit in submenus (maintainer, 2026-12-16).
        let rebase_sub = |n: String| {
            let weak = weak.clone();
            move |m: Menu, _: &mut Window, _: &mut Context<Menu>| {
                let item =
                    |label: &'static str,
                     f: fn(&mut Tab, String, &mut Window, &mut Context<Tab>)| {
                        let (weak, n) = (weak.clone(), n.clone());
                        crate::ui::menus::item(label).on_click(move |_, window, cx| {
                            let _ = weak.update(cx, |this, cx| f(this, n.clone(), window, cx));
                        })
                    };
                m.item(item(s::REBASE_CURRENT_ONTO, Tab::rebase_onto))
                    .item(item(
                        s::REBASE_ONTO_INTERACTIVE,
                        Tab::rebase_onto_interactive,
                    ))
            }
        };
        let built = match r.kind {
            RefKind::Branch => {
                let m = menu
                    .item(item(s::CHECKOUT, n.clone(), Tab::checkout_local).disabled(r.is_head))
                    .item(item(
                        s::CREATE_BRANCH_HERE,
                        n.clone(),
                        Tab::create_branch_at,
                    ))
                    .item(
                        item(s::MERGE_INTO_CURRENT, n.clone(), Tab::merge_branch)
                            .disabled(r.is_head),
                    );
                let m = if r.is_head {
                    m.item(crate::ui::menus::item(s::REBASE_SUBMENU).disabled(true))
                } else {
                    crate::ui::menus::sub(m, s::REBASE_SUBMENU, window, cx, rebase_sub(n.clone()))
                };
                let m = m
                    .item(super::github::start_pr_item(&weak, &n, can_cr))
                    .separator();
                let (w, tn) = (weak.clone(), n.clone());
                let m = crate::ui::menus::sub(m, s::TAG_SUBMENU, window, cx, move |m, _, _| {
                    let item = |label: &'static str, annotated: bool| {
                        let (w, tn) = (w.clone(), tn.clone());
                        crate::ui::menus::item(label).on_click(move |_, window, cx| {
                            let _ = w.update(cx, |t, cx| {
                                t.create_tag_at(tn.clone(), annotated, window, cx)
                            });
                        })
                    };
                    m.item(item(s::CREATE_TAG_HERE, false))
                        .item(item(s::CREATE_ANNOTATED_TAG_HERE, true))
                });
                let m = m
                    .item(item(s::WT_CREATE, n.clone(), |t, n, w, c| {
                        t.create_worktree(n.clone(), Some(n), w, c)
                    }))
                    .item(item(s::SET_UPSTREAM_MENU, n.clone(), Tab::set_upstream))
                    .item(item(s::RENAME_MENU, n.clone(), Tab::rename_branch))
                    .item(
                        item(s::DELETE_BRANCH_MENU, n.clone(), Tab::delete_branch)
                            .disabled(r.is_head),
                    )
                    .separator()
                    .map(|m| super::stacks::stack_items(m, &weak, &n, in_stack, can_cr))
                    .separator();
                let (name, link) = (
                    n.clone(),
                    github
                        .as_ref()
                        .map(|g| crate::git::history::github_branch_url(g, &n)),
                );
                crate::ui::menus::sub(m, s::COPY_SUBMENU, window, cx, move |m, _, _| {
                    m.item(copy(s::COPY_BRANCH_NAME, name.clone()))
                        .item(match &link {
                            Some(l) => copy(s::COPY_BRANCH_LINK, l.clone()),
                            None => crate::ui::menus::item(s::COPY_BRANCH_LINK).disabled(true),
                        })
                })
            }
            RefKind::Remote => {
                let m = menu
                    .item(item(s::CHECKOUT_TRACKING, n.clone(), Tab::checkout_remote))
                    .item(item(
                        s::CREATE_BRANCH_HERE,
                        n.clone(),
                        Tab::create_branch_at,
                    ))
                    .item(item(s::MERGE_INTO_CURRENT, n.clone(), Tab::merge_branch));
                crate::ui::menus::sub(m, s::REBASE_SUBMENU, window, cx, rebase_sub(n.clone()))
                    .item(super::github::start_pr_item(&weak, &n, can_cr))
                    .separator()
                    .item(item(
                        s::DELETE_REMOTE_BRANCH_MENU,
                        n.clone(),
                        Tab::delete_remote_branch,
                    ))
                    .separator()
                    .item(copy(s::COPY_BRANCH_NAME, n))
            }
            RefKind::Tag => menu
                .item(item(
                    s::CHECKOUT_DETACHED,
                    r.target.clone(),
                    Tab::checkout_commit,
                ))
                .item(item(
                    s::CREATE_BRANCH_HERE,
                    r.target.clone(),
                    Tab::create_branch_at,
                ))
                .separator()
                .item(item(s::PUSH_TAG, n.clone(), Tab::push_tag))
                .item(item(s::DELETE_TAG_MENU, n.clone(), Tab::delete_tag))
                .separator()
                .item(copy(s::COPY_TAG_NAME, n)),
            RefKind::Stash => menu
                .item(item(s::STASH_APPLY, n.clone(), Tab::stash_apply))
                .item(item(s::STASH_POP, n.clone(), Tab::stash_pop))
                .item(item(s::STASH_VIEW, n.clone(), Tab::view_stash))
                .separator()
                .item(item(s::STASH_DROP, n.clone(), Tab::stash_drop))
                .separator()
                .item(copy(s::COPY_STASH_NAME, n)),
        };
        super::explore::ref_explore_items(built, &weak, &r, soloing, window, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::{GitError, error_text, offer_signin_after_push, plain_error, s};

    #[test]
    fn optional_signin_is_only_offered_once_for_a_signed_out_github_repo() {
        assert!(offer_signin_after_push(true, true, false));
        assert!(!offer_signin_after_push(true, true, true));
        assert!(!offer_signin_after_push(true, false, false));
        assert!(!offer_signin_after_push(false, true, false));
    }

    #[test]
    fn git_failures_read_as_plain_sentences() {
        let failed = |stderr: &str| GitError::Failed {
            command: "git push".into(),
            code: Some(1),
            stderr: stderr.into(),
        };
        assert_eq!(
            error_text(&failed(" ! [rejected]        main -> main (fetch first)")),
            s::ERR_BEHIND
        );
        assert_eq!(
            error_text(&GitError::Other("this repository has no remote".into())),
            s::ERR_NO_REMOTE
        );
        assert_eq!(error_text(&failed("hook said no")), "hook said no");
        assert_eq!(error_text(&GitError::Cancelled), s::CANCELLED);
        assert_eq!(
            plain_error("fatal: Could not resolve host: x"),
            Some(s::ERR_OFFLINE)
        );
        assert_eq!(plain_error("something else"), None);
    }
}

/// The diverged-checkout dialog's text, in plain words with the right plurals:
/// "main has 1 commit that isn't on origin/main. origin/main has 2 commits you don't have.
/// Resetting keeps a backup of your commits in the Timeline."
fn remote_checkout_desc(local: &str, remote: &str, ahead: usize, behind: usize) -> String {
    let mine = if ahead == 1 {
        format!("{local} has 1 {} {remote}.", s::REMOTE_CHECKOUT_ONE)
    } else {
        format!("{local} has {ahead} {} {remote}.", s::REMOTE_CHECKOUT_MANY)
    };
    let theirs = match behind {
        0 => String::new(),
        1 => format!(" {remote} {}", s::REMOTE_CHECKOUT_THEIRS_ONE),
        n => format!(" {remote} has {n} {}", s::REMOTE_CHECKOUT_THEIRS_MANY),
    };
    format!("{mine}{theirs} {}", s::REMOTE_CHECKOUT_RESET_NOTE)
}

#[cfg(test)]
mod remote_checkout_desc_tests {
    use super::remote_checkout_desc;

    #[test]
    fn plain_words_and_plurals() {
        assert_eq!(
            remote_checkout_desc("main", "origin/main", 1, 0),
            "main has 1 commit that isn't on origin/main. Resetting keeps a backup of your commits in the Timeline."
        );
        assert_eq!(
            remote_checkout_desc("main", "origin/main", 3, 2),
            "main has 3 commits that aren't on origin/main. origin/main has 2 commits you don't have. Resetting keeps a backup of your commits in the Timeline."
        );
        assert!(
            remote_checkout_desc("main", "origin/main", 2, 1)
                .contains("has 1 commit you don't have.")
        );
    }
}

/// One row of the left panel's virtual list (`Tab::side_items`). Equal items have equal heights,
/// which is all the list keeps between frames.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum SideItem {
    /// The fold button.
    Top,
    /// A section header: `local`, `remote` or `tags`.
    Header(&'static str),
    /// A name folder (`key` is `section:path`), at `depth` levels in.
    Folder {
        key: String,
        name: String,
        count: usize,
        depth: usize,
    },
    /// A remote's name above its branches.
    RemoteHead(String),
    /// A local branch: `at` in the repository's refs, `ix` among the local branches.
    Branch {
        at: usize,
        ix: usize,
        label: String,
        depth: usize,
    },
    /// A remote branch: `at` in the repository's refs, `ix` among the remote branches.
    Remote {
        at: usize,
        ix: usize,
        label: String,
        depth: usize,
    },
    /// A tag: `at` in the repository's refs, `ix` among the tags.
    Tag {
        at: usize,
        ix: usize,
        label: String,
        depth: usize,
    },
    /// The stash and hooks (0), worktree (1) and GitHub (2) sections, each one item.
    Tail(u8),
}

/// Tells the list which items changed between `old` and `new`: the run between their common
/// start and end is spliced, so the scroll position holds when rows above it do not change.
/// The tail sections are always measured again, as their contents change without their item.
pub(super) fn sync_list(state: &ListState, old: &[SideItem], new: &[SideItem]) {
    let (from, old_end, new_end) = changed_run(old, new);
    if from < old_end || from < new_end {
        state.splice(from..old_end, new_end - from);
    }
    let tails = new
        .iter()
        .position(|i| matches!(i, SideItem::Tail(_)))
        .unwrap_or(new.len());
    if tails < new.len() {
        state.remeasure_items(tails..new.len());
    }
}

/// The run of `old` (`from..old_end`) that becomes `new[from..new_end]`, the rest being equal.
fn changed_run<T: PartialEq>(old: &[T], new: &[T]) -> (usize, usize, usize) {
    let from = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let tail = old[from..]
        .iter()
        .rev()
        .zip(new[from..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    (from, old.len() - tail, new.len() - tail)
}

#[cfg(test)]
mod side_list_tests {
    use super::changed_run;

    #[test]
    fn only_the_changed_run_is_replaced() {
        assert_eq!(changed_run(&[1, 2, 3], &[1, 2, 3]), (3, 3, 3));
        assert_eq!(changed_run(&[1, 2, 3, 4], &[1, 9, 9, 4]), (1, 3, 3));
        assert_eq!(changed_run(&[1, 2, 3], &[1, 2, 7, 8, 3]), (2, 2, 4));
        assert_eq!(changed_run(&[1, 2, 3, 4], &[1, 4]), (1, 3, 1));
        assert_eq!(changed_run::<u8>(&[], &[5, 6]), (0, 0, 2));
        assert_eq!(changed_run(&[5, 6], &[]), (0, 2, 0));
        // A repeated value at the join is not counted twice.
        assert_eq!(changed_run(&[1, 1], &[1]), (1, 2, 1));
    }
}
