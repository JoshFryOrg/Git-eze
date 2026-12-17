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
use crate::ui::zoom::px;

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
    let mut text = match &at.branch {
        Some(b) => format!("{} {b}: ", s::REBASING_BRANCH),
        None => format!("{}: ", s::REBASING_BRANCH),
    };
    text.push_str(&format!(
        "{} {} {} {}",
        s::REBASE_COMMIT,
        at.step,
        s::REBASE_OF,
        at.total
    ));
    if let Some(subj) = &at.subject {
        text.push_str(&format!(", '{subj}'"));
    }
    text.push('.');
    text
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

    fn head_id(&self) -> Option<String> {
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
                (s::RESET_HARD_TITLE, s::RESET_HARD_OK),
                format!(
                    "Reset {branch} to {target}. This throws away {changed} uncommitted file change(s)."
                ),
            )
        } else {
            (
                (s::RESET_TITLE, s::RESET_OK),
                format!("Reset {branch} to {target}. Your files are not changed."),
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
            (s::CHERRY_PICK_TITLE, s::CHERRY_PICK_OK),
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
            let (pushed, message) = cx
                .background_spawn(async move {
                    (
                        repo.is_pushed(&id).await.unwrap_or(false),
                        repo.last_message().await.unwrap_or_default(),
                    )
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                let (summary, body) = super::staging::split_message(&message);
                let ask = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                    this.prompt(
                        window,
                        cx,
                        s::EDIT_MESSAGE_TITLE,
                        vec![
                            (s::SUMMARY, summary.clone()),
                            (s::DESCRIPTION, body.clone()),
                        ],
                        s::SAVE,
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
                        s::EDIT_PUSHED_TITLE,
                        s::EDIT_PUSHED_DESC.to_string(),
                        s::EDIT_ANYWAY,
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
                cx.background_spawn(async move {
                    let blocker = repo.drop_blocker(&id).await?;
                    Ok::<_, GitError>((blocker, repo.is_pushed(&id).await.unwrap_or(false)))
                })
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
                let mut desc = format!("{} {what}.", s::DROP_DESC);
                if pushed {
                    desc = format!("{desc} {}", s::DROP_PUSHED);
                }
                let id = id.clone();
                this.confirm(
                    window,
                    cx,
                    s::DROP_TITLE,
                    desc,
                    s::DROP_OK,
                    move |t, w, cx| {
                        let id = id.clone();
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
                    this.run_write(
                        window,
                        cx,
                        move |r| async move {
                            let r = &r;
                            r.create_patch(&id, &file).await.map_err(|e| error_text(&e))
                        },
                        move |this, _, _| {
                            this.op_notice = Some(format!("{} {shown}", s::PATCH_SAVED))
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
                cx.background_spawn(async move { repo.preview_patch(&file).await })
                    .await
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
                    desc.push_str(&format!("\n\n{} {p}", s::APPLY_PATCH_PROBLEM));
                }
                let as_commits = preview.as_commits;
                this.confirm_as(
                    window,
                    cx,
                    ButtonVariant::Primary,
                    (s::APPLY_PATCH_TITLE, s::APPLY),
                    desc,
                    move |this, w, cx| {
                        let file = file.clone();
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
        self.select(Selection::Commit(ix), cx);
        let Some(state) = self.repo.as_mut() else {
            return;
        };
        state.compare = None;
        let repo = state.repo.clone();
        cx.spawn(async move |this, cx| {
            let files = {
                let id = id.clone();
                cx.background_spawn(async move { repo.compare_files(&id).await })
                    .await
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
        let base = format!("Merge {name} into the current branch.");
        let rev = name.clone();
        self.confirm_with_preview(
            window,
            cx,
            crate::git::preview::Risky::Merge(rev),
            (s::MERGE_TITLE, s::MERGE_OK),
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

    pub(super) fn rebase_onto(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let base = format!("Replay the current branch's own commits on top of {name}.");
        let rev = name.clone();
        self.confirm_with_preview(
            window,
            cx,
            crate::git::preview::Risky::Rebase(rev),
            (s::REBASE_ASK_TITLE, s::REBASE_OK),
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
            s::ABORT_TITLE,
            s::ABORT_BODY.into(),
            s::ABORT,
            move |this, window, cx| {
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
        let Some(state) = self.repo.as_ref() else {
            return;
        };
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
        match &state.undo {
            Ok(_) if state.undo_pushed => s::UNDO_PUSHED.into(),
            Ok(p) => format!("{} {}", s::UNDO_TIP, p.undoes),
            Err(NoUndo::Nothing) => s::NOTHING_TO_UNDO.into(),
            Err(NoUndo::Initial) => s::UNDO_INITIAL.into(),
            Err(NoUndo::Unknown(what)) => format!("{} {what}", s::UNDO_UNKNOWN),
        }
    }

    // Stashes

    pub(super) fn has_changes(&self) -> bool {
        self.repo
            .as_ref()
            .and_then(|s| s.status.as_ref())
            .is_some_and(|s| s.staged().next().is_some() || s.unstaged().next().is_some())
    }

    pub(super) fn stash(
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

    fn stash_with_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.ai_available(cx) {
            self.stash_with_ai(window, cx);
            return;
        }
        self.prompt(
            window,
            cx,
            s::STASH_TITLE,
            vec![(s::STASH_MESSAGE, String::new())],
            s::STASH,
            |this, v, w, cx| this.stash(v[0].clone(), true, w, cx),
        );
    }

    /// The stash dialog with "Write with AI" (D8: only when AI is available): the answer
    /// fills the message box; stashing stays the dialog's own button.
    fn stash_with_ai(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
                |repo| {
                    let diff = stash_message::gather(repo).map_err(|e| error_text(&e))?;
                    if diff.files.is_empty() {
                        return Err(s::AI_NOTHING_CHANGED.into());
                    }
                    let req = stash_message::request(&diff);
                    Ok((req, super::ai_assist::Sends::Files(diff), ()))
                },
                |v, ()| stash_message::parse(v),
                move |ws, m, cost, window, cx| {
                    field.update(cx, |i, cx| i.set_value(m, window, cx));
                    ws.ai_cost_notice(cost, cx);
                },
            );
        });
        self.field_dialog(
            window,
            cx,
            (s::STASH_TITLE, s::STASH_MESSAGE, s::STASH),
            input,
            super::ai_assist::AiField {
                id: "stash-ai",
                label: s::AI_MESSAGE,
                tip: s::AI_STASH_TIP,
                assist,
                choices: None,
            },
            |this, m, w, cx| this.stash(m, true, w, cx),
        );
    }

    pub(super) fn stash_apply(&mut self, sel: String, window: &mut Window, cx: &mut Context<Self>) {
        self.stash_restore(sel, false, window, cx);
    }

    pub(super) fn stash_pop(&mut self, sel: String, window: &mut Window, cx: &mut Context<Self>) {
        self.stash_restore(sel, true, window, cx);
    }

    fn stash_restore(
        &mut self,
        sel: String,
        pop: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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

    pub(super) fn stash_drop(&mut self, sel: String, window: &mut Window, cx: &mut Context<Self>) {
        let message = self
            .repo
            .as_ref()
            .and_then(|s| s.stashes.iter().find(|x| x.selector == sel))
            .map(|x| x.message.clone())
            .unwrap_or_default();
        self.confirm(
            window,
            cx,
            s::STASH_DROP_TITLE,
            format!("{} {sel} \"{message}\"", s::STASH_DROP_DESC),
            s::DELETE,
            move |this, w, cx| {
                let sel = sel.clone();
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
                .scroll_to_item(ix + 1, ScrollStrategy::Center);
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
        let desc = format!("{} {}", s::SKIP_HOOKS_DESC, f.hooks.join(", "));
        let retry = f.retry.clone();
        self.hook_failure = Some(f);
        self.confirm(
            window,
            cx,
            s::SKIP_HOOKS_TITLE,
            desc,
            s::SKIP_HOOKS_OK,
            move |this, w, cx| {
                this.hook_failure = None;
                retry(this, true, w, cx)
            },
        );
    }

    // Rendering

    /// Undo, Redo, Stash (with its menu) and Pop, for the toolbar.
    pub(super) fn render_history_buttons(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = self.busy || self.progress.is_some();
        let state = self.repo.as_ref();
        let can_undo = state.is_some_and(|s| s.undo.is_ok() && !s.undo_pushed);
        let redo = state.and_then(|s| s.current_redo());
        let redo_tip = redo.map_or(s::NOTHING_TO_REDO.to_string(), |r| {
            format!("{} {}", s::REDO_TIP, r.what)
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
                    .tooltip(s::STASH_ALL)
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
                    .disabled(busy || !can_pop || bare)
                    .on_click(
                        cx.listener(|this, _, w, cx| this.stash_pop("stash@{0}".into(), w, cx)),
                    ),
            )
    }

    /// The in-progress operation (continue / skip / abort) and a failed hook (Retry), above the
    /// panes; nothing when neither applies.
    pub(super) fn render_history_banners(&self, cx: &mut Context<Self>) -> impl IntoElement {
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
            1 => s::NEED_YOU_ONE.to_string(),
            n => format!("{n} {}", s::NEED_YOU_MANY),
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
                                format!("{} {need_you}", s::STASH_CONFLICTS),
                            )
                            .flex_1(),
                        )
                        .child(resolve_btn(cx)),
                )
            })
            .when_some(op, |d, op| {
                let text = match op {
                    InProgress::Merge => s::IN_PROGRESS_MERGE,
                    InProgress::CherryPick => s::IN_PROGRESS_CHERRY_PICK,
                    InProgress::Revert => s::IN_PROGRESS_REVERT,
                    InProgress::Rebase if conflicts == 0 && !resolved_some => {
                        s::IN_PROGRESS_REBASE_STOPPED
                    }
                    InProgress::Rebase => s::IN_PROGRESS_REBASE,
                    InProgress::Am => s::IN_PROGRESS_AM,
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
                    format!("{text} {}", s::ALL_RESOLVED)
                } else {
                    text
                };
                d.child(
                    crate::ui::pattern::banner(crate::ui::pattern::Tone::Warning, cx)
                        .child(clip("in-progress", text).flex_1())
                        .when(conflicts > 0, |d| d.child(resolve_btn(cx)))
                        .child(crate::ui::toolbar::pointer(
                            crate::ui::button::primary(
                                "op-continue",
                                crate::ui::button::Size::Small,
                            )
                            .label(s::CONTINUE)
                            .disabled(busy || conflicts > 0)
                            .on_click(cx.listener(move |t, _, w, cx| t.continue_op(op, w, cx))),
                            !(busy || conflicts > 0),
                        ))
                        .when(op != InProgress::Merge, |d| {
                            d.child(crate::ui::toolbar::pointer(
                                crate::ui::button::secondary(
                                    "op-skip",
                                    crate::ui::button::Size::Small,
                                )
                                .label(s::SKIP)
                                .disabled(busy)
                                .on_click(cx.listener(move |t, _, w, cx| t.skip_op(op, w, cx))),
                                !(busy),
                            ))
                        })
                        .child(crate::ui::toolbar::pointer(
                            crate::ui::button::secondary(
                                "op-abort",
                                crate::ui::button::Size::Small,
                            )
                            .label(s::ABORT)
                            .disabled(busy)
                            .on_click(cx.listener(move |t, _, w, cx| t.abort_op(op, w, cx))),
                            !(busy),
                        )),
                )
            })
            .when_some(self.hook_failure.as_ref(), |d, f| {
                let title = match f.op {
                    HookedOp::Commit => {
                        format!("{} ({}).", s::HOOK_COMMIT_FAILED, f.hooks.join(", "))
                    }
                    HookedOp::Push => format!("{}.", s::HOOK_PUSH_FAILED),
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
                        .child(crate::ui::toolbar::pointer(
                            crate::ui::button::secondary(
                                "dismiss-notice",
                                crate::ui::button::Size::Small,
                            )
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

    /// The STASHES and HOOKS sections of the left panel.
    pub(super) fn render_stash_and_hooks(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let Some(state) = self.repo.as_ref() else {
            return Vec::new();
        };
        let mut out = vec![
            self.section_header(
                "stashes",
                crate::ui::icons::STASH,
                format!("{} ({})", s::STASHES, state.stashes.len()),
                cx,
            )
            .into_any_element(),
        ];
        if self.section_open("stashes") {
            for (ix, st) in state.stashes.iter().enumerate() {
                out.push(self.stash_row(ix, st.clone(), cx));
            }
        }
        if !state.hooks.names.is_empty() {
            out.push(
                self.section_header(
                    "hooks",
                    crate::ui::icons::HOOKS,
                    format!("{} ({})", s::HOOKS, state.hooks.names.len()),
                    cx,
                )
                .into_any_element(),
            );
        }
        if !state.hooks.names.is_empty() && self.section_open("hooks") {
            let tip = format!("{} {}", s::HOOKS_TIP, state.hooks.dir.display());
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
        out
    }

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
    menu.item(item(s::RESET_SOFT, ResetMode::Soft))
        .item(item(s::RESET_MIXED, ResetMode::Mixed))
        .item(item(s::RESET_HARD, ResetMode::Hard))
}

/// The commit menu's Bisect submenu: mark this commit bad or good.
pub(super) fn bisect_items(menu: PopupMenu, weak: &WeakEntity<Tab>, id: &str) -> PopupMenu {
    let action = |label: &'static str, f: fn(&mut Tab, String, &mut Window, &mut Context<Tab>)| {
        super::commit_action(weak, label, id, f)
    };
    menu.item(action(s::BISECT_MARK_BAD, |t, id, w, cx| {
        t.bisect_pick(id, crate::git::bisect::Mark::Bad, w, cx)
    }))
    .item(action(s::BISECT_MARK_GOOD, |t, id, w, cx| {
        t.bisect_pick(id, crate::git::bisect::Mark::Good, w, cx)
    }))
}

/// The commit menu's Patch submenu: save this commit as a patch, apply a patch file.
pub(super) fn patch_items(menu: PopupMenu, weak: &WeakEntity<Tab>, id: &str) -> PopupMenu {
    let w = weak.clone();
    menu.item(super::commit_action(
        weak,
        s::CREATE_PATCH_MENU,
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

#[cfg(test)]
mod tests {
    use super::{explain, rebase_where, shows_as_error};
    use crate::git::Wait;
    use crate::git::repo::testutil::{git, init, user_repo};

    #[test]
    fn the_banner_says_where_the_rebase_is() {
        let at = crate::git::history::RebaseProgress {
            step: 2,
            total: 3,
            branch: Some("topic".into()),
            subject: Some("Add line 3".into()),
        };
        assert_eq!(
            rebase_where(&at),
            "Rebasing topic: commit 2 of 3, 'Add line 3'."
        );
        let bare = crate::git::history::RebaseProgress {
            branch: None,
            subject: None,
            ..at
        };
        assert_eq!(rebase_where(&bare), "Rebasing: commit 2 of 3.");
    }

    /// D3: a cherry-pick that stops for conflicts shows only the yellow bar; a plain failure
    /// stays red.
    #[test]
    fn a_stop_for_conflicts_is_not_shown_as_a_red_error() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        init(dir);
        std::fs::write(dir.join("f"), "a\n").unwrap();
        git(dir, &["add", "f"]);
        git(dir, &["commit", "-q", "-m", "base"]);
        git(dir, &["checkout", "-q", "-b", "side"]);
        std::fs::write(dir.join("f"), "side\n").unwrap();
        git(dir, &["commit", "-q", "-am", "side"]);
        let side = git(dir, &["rev-parse", "HEAD"]).trim().to_string();
        git(dir, &["checkout", "-q", "-"]);
        std::fs::write(dir.join("f"), "main\n").unwrap();
        git(dir, &["commit", "-q", "-am", "main"]);
        let r = user_repo(dir);
        let e = r.cherry_pick(&[side], false).wait().unwrap_err();
        let text = explain(&r, e).wait();
        assert!(!shows_as_error(&text), "the in-progress bar says it");
        assert!(
            shows_as_error("fatal: not a commit"),
            "a real error stays red"
        );
    }
}
