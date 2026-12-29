//! History operations: the write half of the commit menu (reset, revert, cherry-pick, edit the
//! message, drop, save as patch, compare with the working directory, GitHub links), merge and rebase
//! from a branch's menu, applying a patch file, the in-progress banner (continue / skip / abort),
//! Undo and Redo from HEAD's reflog, stashes (toolbar, left panel, menus), and git hooks made
//! visible (the hooks list and the failed-hook banner with Retry). Every write goes through
//! `run_write` or `run_long`, so status, refs and the graph are read again after it.

use std::rc::Rc;

use gpui_kit::component::Disableable as _;
use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::menu::PopupMenu;

use super::branches::error_text;
use super::*;
use crate::git::history::{self, InProgress, ResetMode};
use crate::git::hooks::{self, HookedOp, Hooks};
use crate::git::reflog::{self, Action, NoUndo, Plan};
use crate::git::stash::Stash;
use crate::git::{GitError, oid};

/// Retry after a failed hook: `true` skips hooks.
pub(super) type RetryFn = Rc<dyn Fn(&mut Tab, bool, &mut Window, &mut Context<Tab>)>;

/// A commit or push stopped by a hook: which hooks could have stopped it, and their output.
pub(super) struct HookFailure {
    op: HookedOp,
    hooks: Vec<String>,
    output: String,
    retry: RetryFn,
}

/// The history-related state read on each refresh (`Mode::Background`).
pub(super) struct HistoryRead {
    in_progress: Option<InProgress>,
    rebase: Option<crate::git::history::RebaseProgress>,
    bisect: Option<crate::git::bisect::Bisect>,
    undo: Result<Plan, NoUndo>,
    undo_pushed: bool,
    hooks: Hooks,
    merge_tool: Option<String>,
}

/// "Rebasing topic: commit 2 of 3, 'Add line 3'." for the in-progress banner.
fn rebase_where(at: &crate::git::history::RebaseProgress) -> String {
    let (step, total) = (at.step, at.total);
    match (&at.branch, &at.subject) {
        (Some(branch), Some(subject)) => {
            crate::msg!("rebasing-branch-at-subject", branch, step, total, subject)
        }
        (Some(branch), None) => crate::msg!("rebasing-branch-at", branch, step, total),
        (None, Some(subject)) => crate::msg!("rebasing-at-subject", step, total, subject),
        (None, None) => crate::msg!("rebasing-at", step, total),
    }
}

pub(super) async fn read_state(repo: &Repo) -> Result<HistoryRead, GitError> {
    let paths = repo.state_paths().await?;
    let undo = reflog::plan(&repo.reflog().await?);
    let undo_pushed = match &undo {
        Ok(p) => repo.undo_unpushes(&p.action).await.unwrap_or(false),
        Err(_) => false,
    };
    Ok(HistoryRead {
        in_progress: paths.in_progress,
        rebase: paths.rebase,
        bisect: repo.bisect_state_if(paths.bisecting).await.ok().flatten(),
        undo,
        undo_pushed,
        hooks: Repo::hooks_in(paths.hooks_dir),
        merge_tool: repo.merge_tool().await.unwrap_or_default(),
    })
}

impl HistoryRead {
    pub(super) fn apply(self, state: &mut RepoState) {
        state.in_progress = self.in_progress;
        state.rebase = self.rebase;
        state.bisect = self.bisect;
        state.undo = self.undo;
        state.undo_pushed = self.undo_pushed;
        state.hooks = self.hooks;
        state.merge_tool = self.merge_tool;
        // Resolutions can be put back in conflict only while conflicts are being worked on.
        let conflicted = state.status.as_ref().is_some_and(|st| {
            st.files
                .iter()
                .any(|f| matches!(f.state, crate::git::status::FileState::Conflicted { .. }))
        });
        if state.in_progress.is_none() && !conflicted {
            state.resolved.clear();
        } else if let Some(st) = state.status.as_ref() {
            state.resolved.retain(|p| {
                !st.files.iter().any(|f| {
                    &f.path == p
                        && matches!(f.state, crate::git::status::FileState::Conflicted { .. })
                })
            });
        }
    }
}

/// The first eight characters of a commit id.
/// After a failed write: when git stopped part-way (conflicts), say so in plain words with the next
/// step; otherwise git's own message.
pub(super) async fn explain(r: &Repo, e: GitError) -> String {
    match r.in_progress().await {
        Ok(Some(_)) => s::STOPPED_FOR_CONFLICTS.to_string(),
        _ => error_text(&e),
    }
}

/// A write's result with its failure put as [`explain`] says.
pub(super) trait Explained<T> {
    async fn explained(self, r: &Repo) -> Result<T, String>;
}

impl<T> Explained<T> for Result<T, GitError> {
    async fn explained(self, r: &Repo) -> Result<T, String> {
        match self {
            Ok(v) => Ok(v),
            Err(e) => Err(explain(r, e).await),
        }
    }
}

/// Whether an error goes in the red error bar. A stop for conflicts does not (plan
/// simple-by-default D3, maintainer 2026-12-16): the yellow in-progress bar already says it,
/// with Resolve, Continue, Skip and Abort.
pub(super) fn shows_as_error(e: &str) -> bool {
    e != s::STOPPED_FOR_CONFLICTS
}

impl Tab {
    pub(super) fn commit_by_id(&self, id: &str) -> Option<crate::git::log::Commit> {
        self.repo
            .as_ref()?
            .commits
            .iter()
            .find(|c| c.id == id)
            .cloned()
    }

    pub(super) fn head_id(&self) -> Option<String> {
        self.repo.as_ref()?.status.as_ref()?.branch.oid.clone()
    }

    pub(super) fn current_branch(&self) -> Option<String> {
        self.repo.as_ref()?.status.as_ref()?.branch.head.clone()
    }

    /// The commit as the user knows it: short id and subject.
    pub(super) fn describe(&self, id: &str) -> String {
        match self.commit_by_id(id) {
            Some(c) => format!("{} \"{}\"", oid::short(id, self.abbrev()), c.subject),
            None => oid::short(id, self.abbrev()).to_string(),
        }
    }

    /// Digits in a short id for the open repository, as git abbreviates (`Repo::abbrev`).
    pub(super) fn abbrev(&self) -> usize {
        self.repo
            .as_ref()
            .map_or(oid::DEFAULT_ABBREV, |s| s.repo.abbrev)
    }

    // Reset, revert, cherry-pick

    pub(super) fn reset_to(
        &mut self,
        id: String,
        mode: ResetMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let changed = state
            .status
            .as_ref()
            .map_or(0, |s| s.staged().count() + s.unstaged().count());
        let branch = self
            .current_branch()
            .unwrap_or_else(|| s::DETACHED.to_string());
        let target = self.describe(&id);
        // The preview names the commits that would be left on no branch (N1b).
        let (words, base) = if mode == ResetMode::Hard {
            (
                (s::RESET_HARD_TITLE.get(), s::RESET_HARD_OK.get()),
                crate::msg!("reset-hard-body", branch, target, changed),
            )
        } else {
            (
                (s::RESET_TITLE.get(), s::RESET_OK.get()),
                crate::msg!("reset-body", branch, target),
            )
        };
        let reset_id = id.clone();
        self.confirm_with_preview(
            window,
            cx,
            crate::git::preview::Risky::Reset(id),
            words,
            base,
            move |this, w, cx| {
                let id = reset_id.clone();
                this.doing(s::RESETTING, "");
                this.run_write(
                    w,
                    cx,
                    move |r| async move {
                        let r = &r;
                        r.reset(&id, mode).await.map_err(|e| error_text(&e))
                    },
                    |_, _, _| {},
                )
            },
        );
    }

    pub(super) fn revert_commit(
        &mut self,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_merge = self.commit_by_id(&id).is_some_and(|c| c.parents.len() > 1);
        self.doing(s::REVERTING, "");
        self.run_write(
            window,
            cx,
            move |r| async move {
                let r = &r;
                r.revert(&id, is_merge).await.explained(r).await
            },
            |_, _, _| {},
        );
    }

    pub(super) fn cherry_pick(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let is_merge = self.commit_by_id(&id).is_some_and(|c| c.parents.len() > 1);
        self.doing(s::COPYING_COMMITS, "");
        self.run_write(
            window,
            cx,
            move |r| async move {
                let r = &r;
                {
                    r.cherry_pick(std::slice::from_ref(&id), is_merge)
                        .await
                        .explained(r)
                        .await
                }
            },
            |_, _, _| {},
        );
    }

    /// Cherry-picks `id` (the tip of `branch`) after a preview of what it copies and where it
    /// would conflict (N2b's drop).
    pub(super) fn cherry_pick_previewed(
        &mut self,
        id: String,
        branch: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let base = s::drop_cherry_pick_body(&branch);
        self.confirm_with_preview(
            window,
            cx,
            crate::git::preview::Risky::CherryPick(id.clone()),
            (s::CHERRY_PICK_TITLE.get(), s::CHERRY_PICK_OK.get()),
            base,
            move |this, w, cx| this.cherry_pick(id.clone(), w, cx),
        );
    }

    // Edit message, drop

    /// Edits the latest commit's message; asks first when it is already pushed.
    pub(super) fn edit_message(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let repo = state.repo.clone();
        cx.spawn_in(window, async move |this, cx| {
            let (pushed, message) = async move {
                (
                    repo.is_pushed(&id).await.unwrap_or(false),
                    repo.last_message().await.unwrap_or_default(),
                )
            }
            .await;
            let _ = this.update_in(cx, |this, window, cx| {
                let (summary, body) = super::staging::split_message(&message);
                let ask = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                    this.prompt(
                        window,
                        cx,
                        s::EDIT_MESSAGE_TITLE.get(),
                        vec![
                            (s::SUMMARY.get(), summary.clone()),
                            (s::DESCRIPTION.get(), body.clone()),
                        ],
                        s::SAVE.get(),
                        |this, v, w, cx| {
                            if v[0].is_empty() {
                                this.op_error = Some(s::NEED_SUMMARY.into());
                                cx.notify();
                                return;
                            }
                            let msg = if v[1].is_empty() {
                                v[0].clone()
                            } else {
                                format!("{}\n\n{}", v[0], v[1])
                            };
                            this.doing(s::REWORDING, "");
                            this.run_write(
                                w,
                                cx,
                                move |r| async move {
                                    let r = &r;
                                    r.reword_head(&msg).await.map_err(|e| error_text(&e))
                                },
                                |_, _, _| {},
                            );
                        },
                    );
                };
                if pushed {
                    this.confirm(
                        window,
                        cx,
                        s::EDIT_PUSHED_TITLE.get(),
                        s::EDIT_PUSHED_DESC.to_string(),
                        s::EDIT_ANYWAY.get(),
                        ask,
                    );
                } else {
                    ask(this, window, cx);
                }
            });
        })
        .detach();
    }

    /// Drops a commit from the current branch, after checking it can be and asking once.
    pub(super) fn drop_commit(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let repo = state.repo.clone();
        let what = self.describe(&id);
        cx.spawn_in(window, async move |this, cx| {
            let check = {
                let id = id.clone();
                async move {
                    let blocker = repo.drop_blocker(&id).await?;
                    Ok::<_, GitError>((blocker, repo.is_pushed(&id).await.unwrap_or(false)))
                }
                .await
            };
            let _ = this.update_in(cx, |this, window, cx| {
                let pushed = match check {
                    Err(e) => {
                        this.op_error = Some(error_text(&e));
                        cx.notify();
                        return;
                    }
                    Ok((Some(why), _)) => {
                        this.op_error = Some(
                            match why {
                                "root" => s::DROP_ROOT,
                                "merge" => s::DROP_MERGE,
                                "merges-after" => s::DROP_MERGES_AFTER,
                                _ => s::DROP_NOT_ON_BRANCH,
                            }
                            .to_string(),
                        );
                        cx.notify();
                        return;
                    }
                    Ok((None, pushed)) => pushed,
                };
                let mut desc = crate::msg!("drop-desc-what", what);
                if pushed {
                    desc = crate::msg!("drop-pushed-desc", desc);
                }
                let id = id.clone();
                this.confirm(
                    window,
                    cx,
                    s::DROP_TITLE.get(),
                    desc,
                    s::DROP_OK.get(),
                    move |t, w, cx| {
                        let id = id.clone();
                        t.doing(s::DROPPING, "");
                        t.run_write(
                            w,
                            cx,
                            move |r| async move {
                                let r = &r;
                                r.drop_commit(&id).await.explained(r).await
                            },
                            |_, _, _| {},
                        );
                    },
                );
            });
        })
        .detach();
    }

    // Patches

    pub(super) fn save_patch(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let root = state.repo.root.clone();
        let subject = self
            .commit_by_id(&id)
            .map(|c| c.subject)
            .unwrap_or_default();
        let name = history::patch_file_name(&id, &subject);
        let path = cx.prompt_for_new_path(&root, Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(file))) = path.await {
                let _ = this.update_in(cx, |this, window, cx| {
                    let shown = file.display().to_string();
                    this.doing(s::SAVING_PATCH, "");
                    this.run_write(
                        window,
                        cx,
                        move |r| async move {
                            let r = &r;
                            r.create_patch(&id, &file).await.map_err(|e| error_text(&e))
                        },
                        move |this, _, _| {
                            this.op_notice = Some(crate::msg!("patch-saved-shown", shown))
                        },
                    );
                });
            }
        })
        .detach();
    }

    /// Picks a patch file, shows what it would change and whether it applies, then applies it.
    pub(super) fn apply_patch_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let repo = state.repo.clone();
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(s::APPLY_PATCH_PROMPT.into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            let Some(file) = paths.into_iter().next() else {
                return;
            };
            let preview = {
                let file = file.clone();
                async move { repo.preview_patch(&file).await }.await
            };
            let _ = this.update_in(cx, |this, window, cx| {
                let preview = match preview {
                    Ok(p) => p,
                    Err(e) => {
                        this.op_error = Some(error_text(&e));
                        cx.notify();
                        return;
                    }
                };
                let mut desc = format!(
                    "{}\n\n{}",
                    file.display(),
                    if preview.as_commits {
                        s::APPLY_PATCH_COMMITS
                    } else {
                        s::APPLY_PATCH_FILES
                    }
                );
                for f in &preview.files {
                    let counts = match (f.added, f.removed) {
                        (Some(a), Some(r)) => format!("+{a} -{r}"),
                        _ => "binary".to_string(),
                    };
                    desc.push_str(&format!("\n{}  {counts}", f.path));
                }
                if let Some(p) = &preview.problem {
                    desc.push_str(&format!(
                        "\n\n{}",
                        crate::msg!("apply-patch-problem-why", why = p)
                    ));
                }
                let as_commits = preview.as_commits;
                this.confirm_as(
                    window,
                    cx,
                    ButtonVariant::Primary,
                    (s::APPLY_PATCH_TITLE.get(), s::APPLY.get()),
                    desc,
                    move |this, w, cx| {
                        let file = file.clone();
                        this.doing(s::APPLYING_PATCH, "");
                        this.run_write(
                            w,
                            cx,
                            move |r| async move {
                                let r = &r;
                                {
                                    r.apply_patch_file(&file, as_commits)
                                        .await
                                        .explained(r)
                                        .await
                                }
                            },
                            |_, _, _| {},
                        );
                    },
                );
            });
        })
        .detach();
    }

    // Compare with the working directory

    /// Selects the commit and lists the files that differ between it and the working tree.
    pub(super) fn compare_with_worktree(
        &mut self,
        id: String,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ix) = self
            .repo
            .as_ref()
            .and_then(|s| s.commits.iter().position(|c| c.id == id))
        else {
            return;
        };
        self.explore = None;
        self.marked = vec![id.clone()];
        self.picked = None;
        self.select(Selection::Commit(ix), cx);
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let repo = state.repo.clone();
        cx.spawn(async move |this, cx| {
            let files = {
                let id = id.clone();
                async move { repo.compare_files(&id).await }.await
            };
            let _ = this.update(cx, |this, cx| {
                if let Some(state) = this.repo.as_mut()
                    && state.selected_commit().is_some_and(|c| c.id == id)
                {
                    match files {
                        Ok(f) => state.compare = Some((id, f)),
                        Err(e) => state.error = Some(e.to_string()),
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    // Merge and rebase from a branch

    pub(super) fn merge_branch(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let base = crate::msg!("merge-body", name);
        let rev = name.clone();
        self.confirm_with_preview(
            window,
            cx,
            crate::git::preview::Risky::Merge(rev),
            (s::MERGE_TITLE.get(), s::MERGE_OK.get()),
            base,
            move |this, w, cx| {
                let name = name.clone();
                this.run_long(s::MERGING, w, cx, move |r, _| async move {
                    let r = &r;
                    {
                        r.merge(&name)
                            .await
                            .explained(r)
                            .await
                            .map_err(GitError::Other)
                    }
                });
            },
        );
    }

    /// Moves the current branch forward to `full_ref`. Nothing is rewritten or lost and Undo
    /// takes it back, so it does not ask first.
    pub(super) fn fast_forward(
        &mut self,
        full_ref: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.run_long(s::CATCHING_UP, window, cx, move |r, _| async move {
            r.fast_forward(&full_ref)
                .await
                .explained(&r)
                .await
                .map_err(GitError::Other)
        });
    }

    pub(super) fn rebase_onto(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let base = crate::msg!("rebase-body", name);
        let rev = name.clone();
        self.confirm_with_preview(
            window,
            cx,
            crate::git::preview::Risky::Rebase(rev),
            (s::REBASE_ASK_TITLE.get(), s::REBASE_OK.get()),
            base,
            move |this, w, cx| {
                let name = name.clone();
                this.run_long(s::REBASING, w, cx, move |r, _| async move {
                    let r = &r;
                    {
                        r.rebase_onto(&name)
                            .await
                            .explained(r)
                            .await
                            .map_err(GitError::Other)
                    }
                });
            },
        );
    }

    // In-progress operations

    /// Continues whatever git has paused (the palette's "Continue", N2e).
    pub(super) fn continue_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(op) = self.repo.as_ref().and_then(|s| s.in_progress) {
            self.continue_op(op, window, cx);
        }
    }

    /// Aborts whatever git has paused, after the same confirmation as the banner's button.
    pub(super) fn abort_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(op) = self.repo.as_ref().and_then(|s| s.in_progress) {
            self.abort_op(op, window, cx);
        }
    }

    /// The next steps the palette offers first (N2e), from the state last read.
    pub(super) fn suggestions(&self) -> Vec<crate::app::suggest::Suggestion> {
        let Some(state) = self.repo.as_ref() else {
            return Vec::new();
        };
        let Some(st) = state.status.as_ref() else {
            return Vec::new();
        };
        let facts = crate::app::suggest::Facts::read(st, state.in_progress);
        crate::app::suggest::suggestions(&facts)
    }

    fn continue_op(&mut self, op: InProgress, window: &mut Window, cx: &mut Context<Self>) {
        self.doing(s::CONTINUING, "");
        self.run_write(
            window,
            cx,
            move |r| async move {
                let r = &r;
                r.continue_op(op).await.explained(r).await
            },
            |_, _, _| {},
        );
    }

    fn skip_op(&mut self, op: InProgress, window: &mut Window, cx: &mut Context<Self>) {
        self.doing(s::SKIPPING, "");
        self.run_write(
            window,
            cx,
            move |r| async move {
                let r = &r;
                r.skip_op(op).await.explained(r).await
            },
            |_, _, _| {},
        );
    }

    /// Abort throws away every conflict resolved so far, so it asks first.
    fn abort_op(&mut self, op: InProgress, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm(
            window,
            cx,
            s::ABORT_TITLE.get(),
            s::ABORT_BODY.into(),
            s::ABORT.get(),
            move |this, window, cx| {
                this.doing(s::ABORTING, "");
                this.run_write(
                    window,
                    cx,
                    move |r| async move {
                        let r = &r;
                        r.abort_op(op).await.map_err(|e| error_text(&e))
                    },
                    |_, _, _| {},
                );
            },
        );
    }

    // Undo and redo

    pub(super) fn undo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(state) = self.repo.as_mut() else {
            return;
        };
        if let Some(d) = state.take_discarded() {
            self.doing(s::UNDOING, "");
            self.run_write(
                window,
                cx,
                move |r| async move { r.put_file_back(&d.id).await.map_err(|e| error_text(&e)) },
                |_, _, _| {},
            );
            return;
        }
        let plan = match &state.undo {
            Ok(p) => p.clone(),
            Err(_) => return,
        };
        if state.undo_pushed {
            self.op_error = Some(s::UNDO_PUSHED.into());
            cx.notify();
            return;
        }
        // How to come back: the branch (or commit) we are on now, or the commit HEAD is on now.
        let back = match &plan.action {
            Action::Checkout(_) => Action::Checkout(
                self.current_branch()
                    .or_else(|| self.head_id())
                    .unwrap_or_else(|| plan.from.clone()),
            ),
            Action::Soft(_) => Action::Soft(plan.from.clone()),
            Action::Keep(_) => Action::Keep(plan.from.clone()),
            Action::Restore(_) => Action::Restore(plan.from.clone()),
        };
        let what = plan.undoes.clone();
        let action = plan.action.clone();
        self.doing(s::UNDOING, "");
        self.run_write_with(
            window,
            cx,
            move |r| async move {
                let r = &r;
                {
                    r.run_undo(&action, reflog::UNDO_ACTION)
                        .await
                        .map_err(|e| error_text(&e))?;
                    let head = r
                        .git
                        .run_async(["rev-parse", "HEAD"], crate::git::Mode::Background)
                        .await
                        .map_err(|e| error_text(&e))?;
                    Ok(String::from_utf8_lossy(&head).trim().to_string())
                }
            },
            move |this, after, _, _| {
                if let Some(state) = this.repo.as_mut() {
                    state.redo.push(crate::app::repo_view::Redo {
                        action: back,
                        what,
                        after,
                    });
                }
            },
        );
    }

    pub(super) fn redo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(redo) = self.repo.as_ref().and_then(|s| s.current_redo()).cloned() else {
            return;
        };
        if let Some(state) = self.repo.as_mut() {
            state.redo.pop();
        }
        self.doing(s::REDOING, "");
        self.run_write(
            window,
            cx,
            move |r| async move {
                let r = &r;
                {
                    r.run_undo(&redo.action, reflog::REDO_ACTION)
                        .await
                        .map_err(|e| error_text(&e))
                }
            },
            |_, _, _| {},
        );
    }

    fn undo_tip(&self) -> String {
        let Some(state) = self.repo.as_ref() else {
            return s::NOTHING_TO_UNDO.into();
        };
        if let Some(d) = state.last_discarded() {
            return crate::msg!("undo-tip-discard-path", path = d.path);
        }
        match &state.undo {
            Ok(_) if state.undo_pushed => s::UNDO_PUSHED.into(),
            Ok(p) => crate::msg!("undo-tip-undoes", undoes = p.undoes),
            Err(NoUndo::Nothing) => s::NOTHING_TO_UNDO.into(),
            Err(NoUndo::Initial) => s::UNDO_INITIAL.into(),
            Err(NoUndo::Unknown(what)) => crate::msg!("undo-unknown-what", what),
        }
    }

    // Stashes

    pub(super) fn has_changes(&self) -> bool {
        self.repo
            .as_ref()
            .and_then(|s| s.status.as_ref())
            .is_some_and(|s| s.staged().next().is_some() || s.unstaged().next().is_some())
    }

    fn stash_with_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.ai_available(cx) {
            self.stash_with_ai(window, cx);
            return;
        }
        self.prompt(
            window,
            cx,
            s::STASH_TITLE.get(),
            vec![(s::STASH_MESSAGE.get(), String::new())],
            s::STASH.get(),
            |this, v, w, cx| this.stash(v[0].clone(), true, w, cx),
        );
    }

    pub(super) fn stash_apply(&mut self, sel: String, window: &mut Window, cx: &mut Context<Self>) {
        self.stash_restore(sel, false, window, cx);
    }

    pub(super) fn stash_pop(&mut self, sel: String, window: &mut Window, cx: &mut Context<Self>) {
        self.stash_restore(sel, true, window, cx);
    }

    /// Selects a stash's node in the graph, showing its changes in the right panel.
    pub(super) fn view_stash(&mut self, sel: String, _: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let Some(id) = state
            .stashes
            .iter()
            .find(|x| x.selector == sel)
            .map(|x| x.id.clone())
        else {
            return;
        };
        if let Some(ix) = state.commits.iter().position(|c| c.id == id) {
            self.graph_scroll
                .scroll_to_item(ix + 1 - state.wip_offset(), ScrollStrategy::Center);
            self.select(Selection::Commit(ix), cx);
        }
    }

    // Hooks

    /// Shows a failed commit or push: with hooks that could have stopped it, the hook banner
    /// (their names, the output, Retry, Skip hooks and retry); otherwise the plain error.
    pub(super) fn report_hook_failure(
        &mut self,
        op: HookedOp,
        output: String,
        retry: RetryFn,
        cx: &mut Context<Self>,
    ) {
        let installed = self
            .repo
            .as_ref()
            .map(|s| s.hooks.names.clone())
            .unwrap_or_default();
        let hooks = hooks::blocking_hooks(op, &installed);
        if hooks.is_empty() || output == s::CANCELLED {
            self.op_error = Some(output);
        } else {
            self.hook_failure = Some(HookFailure {
                op,
                hooks,
                output,
                retry,
            });
        }
        cx.notify();
    }

    fn retry_hooked(&mut self, skip: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = self.hook_failure.take() else {
            return;
        };
        if !skip {
            return (f.retry)(self, false, window, cx);
        }
        let desc = crate::msg!("skip-hooks-desc-list", list = f.hooks.join(", "));
        let retry = f.retry.clone();
        self.hook_failure = Some(f);
        self.confirm(
            window,
            cx,
            s::SKIP_HOOKS_TITLE.get(),
            desc,
            s::SKIP_HOOKS_OK.get(),
            move |this, w, cx| {
                this.hook_failure = None;
                retry(this, true, w, cx)
            },
        );
    }

    // Rendering

    fn stash_row(&self, ix: usize, st: Stash, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let r = crate::git::refs::stash_ref(&st);
        let menu = super::branches::ref_menu(cx.entity().downgrade(), r);
        let sel = st.selector.clone();
        div()
            .id(("stash", ix))
            .flex()
            .items_center()
            .gap_1()
            .px_2()
            .radius_row()
            .cursor_pointer()
            .hover(|d| d.bg(theme.list_hover))
            .child(
                crate::ui::icons::inline(crate::ui::icons::STASH)
                    .text_color(theme.muted_foreground),
            )
            .child(crate::ui::labels::clip(("stash-msg", ix), st.message.clone()).flex_1())
            .on_click(cx.listener(move |this, _, w, cx| this.view_stash(sel.clone(), w, cx)))
            .context_menu(crate::ui::menus::full(menu))
            .into_any_element()
    }
}

/// The commit menu's Reset submenu: soft, mixed, hard.
pub(super) fn reset_items(menu: PopupMenu, weak: &WeakEntity<Tab>, id: &str) -> PopupMenu {
    let item = |label: &'static str, mode: ResetMode| {
        let (w, id) = (weak.clone(), id.to_string());
        crate::ui::menus::item(label).on_click(move |_, window, cx| {
            let _ = w.update(cx, |t, cx| t.reset_to(id.clone(), mode, window, cx));
        })
    };
    menu.item(item(s::RESET_SOFT.get(), ResetMode::Soft))
        .item(item(s::RESET_MIXED.get(), ResetMode::Mixed))
        .item(item(s::RESET_HARD.get(), ResetMode::Hard))
}

/// The commit menu's Bisect submenu: mark this commit bad or good.
pub(super) fn bisect_items(menu: PopupMenu, weak: &WeakEntity<Tab>, id: &str) -> PopupMenu {
    let action = |label: &'static str, f: fn(&mut Tab, String, &mut Window, &mut Context<Tab>)| {
        super::commit_action(weak, label, id, f)
    };
    menu.item(action(s::BISECT_MARK_BAD.get(), |t, id, w, cx| {
        t.bisect_pick(id, crate::git::bisect::Mark::Bad, w, cx)
    }))
    .item(action(s::BISECT_MARK_GOOD.get(), |t, id, w, cx| {
        t.bisect_pick(id, crate::git::bisect::Mark::Good, w, cx)
    }))
}

/// The commit menu's Patch submenu: save this commit as a patch, apply a patch file.
pub(super) fn patch_items(menu: PopupMenu, weak: &WeakEntity<Tab>, id: &str) -> PopupMenu {
    let w = weak.clone();
    menu.item(super::commit_action(
        weak,
        s::CREATE_PATCH_MENU.get(),
        id,
        Tab::save_patch,
    ))
    .item(
        crate::ui::menus::item(s::APPLY_PATCH_MENU).on_click(move |_, window, cx| {
            let _ = w.update(cx, |t, cx| t.apply_patch_file(window, cx));
        }),
    )
}

/// The commit's address on GitHub, for the Copy submenu.
pub(super) fn commit_link(github: Option<String>, id: &str) -> Option<String> {
    github.map(|repo| history::github_commit_url(&repo, id))
}

pub(in crate::ui::tab) mod panels;
#[cfg(test)]
mod tests;
