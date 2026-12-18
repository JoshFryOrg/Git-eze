//! History operations (`merge`, `rebase`, `cherry-pick`, `revert`, `reset`, `drop`, and
//! `continue` / `skip` / `abort` of a paused one), worktrees and a file's history: the same
//! `git::history`, `git::worktree` and `git::file_history` calls the app makes.

use std::path::Path;

use serde_json::{Value, json};

use crate::cli::args::{RebaseArgs, ResetArgs, WorktreeCmd};
use crate::cli::context::Context;
use crate::cli::exit;
use crate::cli::groups::branch::resolve;
use crate::cli::groups::sync::{OrConflict, conflict_or};
use crate::cli::groups::work::{check_rev, one_commit};
use crate::cli::output::{CliError, Outcome};
use crate::git::history::{InProgress, ResetMode};
use crate::git::repo::Repo;
use crate::git::worktree::Start;

fn op_word(op: InProgress) -> &'static str {
    match op {
        InProgress::Merge => "merge",
        InProgress::CherryPick => "cherry-pick",
        InProgress::Revert => "revert",
        InProgress::Rebase => "rebase",
        InProgress::Am => "am",
    }
}

/// A new operation cannot start while one is paused.
async fn not_busy(repo: &Repo) -> Result<(), CliError> {
    if let Some(op) = repo.in_progress().await.map_err(CliError::git)? {
        return Err(CliError::new(
            exit::PRECONDITION,
            "in_progress",
            format!("a {} is paused", op_word(op)),
        )
        .hint("finish it with `git-eze-cli continue`, `skip` or `abort`"));
    }
    Ok(())
}

/// The commit `rev` names, checked.
pub(crate) async fn commit_of(repo: &Repo, rev: &str) -> Result<String, CliError> {
    check_rev(rev)?;
    resolve(repo, rev).await.ok_or_else(|| {
        CliError::new(
            exit::NOT_FOUND,
            "not_found",
            format!("{rev:?} names no commit"),
        )
    })
}

async fn is_merge(repo: &Repo, id: &str) -> bool {
    one_commit(repo, id)
        .await
        .is_some_and(|c| c.parents.len() > 1)
}

fn done(cx: &Context, data: Value, human: String) -> Result<Outcome, CliError> {
    let mut data = data;
    data["dry_run"] = json!(cx.dry_run);
    Ok(Outcome::new(data, human))
}

pub async fn merge(rev: &str, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    not_busy(&repo).await?;
    commit_of(&repo, rev).await?;
    repo.merge(rev).await.or_conflict(&repo).await?;
    done(cx, json!({"rev": rev}), format!("merged {rev}"))
}

pub async fn rebase(a: &RebaseArgs, cx: &Context) -> Result<Outcome, CliError> {
    let rev = a.rev.as_str();
    let (_, repo) = cx.open().await?;
    not_busy(&repo).await?;
    commit_of(&repo, rev).await?;
    if a.interactive {
        return interactive(a, &repo, cx).await;
    }
    repo.rebase_onto(rev).await.or_conflict(&repo).await?;
    done(cx, json!({"rev": rev}), format!("rebased onto {rev}"))
}

pub async fn cherry_pick(revs: &[String], cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    not_busy(&repo).await?;
    let mut ids = Vec::with_capacity(revs.len());
    for r in revs {
        ids.push(commit_of(&repo, r).await?);
    }
    // As the app: a merge is copied against its first parent.
    let mut merge = false;
    for id in &ids {
        merge |= is_merge(&repo, id).await;
    }
    if let Err(e) = repo.cherry_pick(&ids, merge).await {
        return Err(conflict_or(&repo, e).await);
    }
    done(
        cx,
        json!({"revs": ids}),
        format!("copied {}", revs.join(", ")),
    )
}

pub async fn revert(rev: &str, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    not_busy(&repo).await?;
    let id = commit_of(&repo, rev).await?;
    repo.revert(&id, is_merge(&repo, &id).await)
        .await
        .or_conflict(&repo)
        .await?;
    done(cx, json!({"rev": id}), format!("reverted {rev}"))
}

/// `rebase REV --interactive --todo FILE`: the todo (git's own format) names every commit after
/// the base once; the app's prepared rebase runs it, this program being the sequence editor.
async fn interactive(a: &RebaseArgs, repo: &Repo, cx: &Context) -> Result<Outcome, CliError> {
    use crate::git::rebase::{Base, RangeProblem, TodoItem, TodoLine, parse_todo};
    let todo = a.todo.as_ref().expect("clap requires --todo");
    let text = std::fs::read_to_string(todo).map_err(|e| {
        CliError::new(
            exit::NOT_FOUND,
            "not_found",
            format!("{}: {e}", todo.display()),
        )
    })?;
    let lines = parse_todo(&text).map_err(|e| CliError::usage("bad_todo", e.to_string()))?;
    // A commit of the branch is the point after which to rewrite; anything else is replayed onto.
    let id = commit_of(repo, &a.rev).await?;
    let mut base = Base::Commit(id);
    let mut range = repo.rebase_range(&base).await.map_err(CliError::git)?;
    if matches!(range, Err(RangeProblem::NotOnBranch)) {
        base = Base::Onto(a.rev.clone());
        range = repo.rebase_range(&base).await.map_err(CliError::git)?;
    }
    let range = range.map_err(|p| {
        let what = match p {
            RangeProblem::NotOnBranch => "the revision is not on the current branch",
            RangeProblem::Nothing => "there are no commits to rewrite",
        };
        CliError::new(exit::PRECONDITION, "bad_range", what)
    })?;
    // A todo file lists picks only; it cannot say where merges go.
    if range.merges > 0 {
        return Err(CliError::new(
            exit::PRECONDITION,
            "bad_range",
            "the commits include a merge, which a todo file cannot keep",
        ));
    }
    let mut messages = std::collections::HashMap::new();
    for m in &a.messages {
        let (id, file) = m
            .split_once('=')
            .ok_or_else(|| CliError::usage("bad_message", format!("{m:?} is not ID=FILE")))?;
        let body = std::fs::read_to_string(file)
            .map_err(|e| CliError::new(exit::NOT_FOUND, "not_found", format!("{file}: {e}")))?;
        messages.insert(id.to_string(), body);
    }
    let mut items = Vec::new();
    for line in lines {
        let (action, short) = match line {
            TodoLine::Commit(action, id) => (action, id),
            TodoLine::Exec(_) => {
                return Err(CliError::usage("bad_todo", "exec lines are not taken"));
            }
        };
        let hits: Vec<_> = range
            .commits
            .iter()
            .filter(|c| c.id.starts_with(&short))
            .collect();
        let [commit] = hits[..] else {
            return Err(CliError::usage(
                "bad_todo",
                format!("{short} names no single commit after the base"),
            ));
        };
        let new_message = messages
            .iter()
            .find(|(k, _)| commit.id.starts_with(k.as_str()))
            .map(|(_, v)| v.clone());
        items.push(TodoItem {
            commit: commit.clone(),
            action,
            new_message,
        });
    }
    let mut named: Vec<&str> = items.iter().map(|i| i.commit.id.as_str()).collect();
    named.sort_unstable();
    let before = named.len();
    named.dedup();
    if named.len() != before || named.len() != range.commits.len() {
        return Err(CliError::usage(
            "bad_todo",
            format!(
                "the todo must name each of the {} commits after the base exactly once",
                range.commits.len()
            ),
        )
        .with_data(json!({"commits": range.commits.iter().map(|c| json!({"id": c.id, "subject": c.subject})).collect::<Vec<_>>()})));
    }
    let lost: Vec<&str> = items
        .iter()
        .filter(|i| i.action == crate::git::rebase::TodoAction::Drop)
        .map(|i| i.commit.subject.as_str())
        .collect();
    if range.pushed || !lost.is_empty() {
        cx.confirm(
            if range.pushed {
                "these commits are on a remote; rewriting them changes history others have"
                    .to_string()
            } else {
                format!("{} commits would be dropped", lost.len())
            },
            json!({"pushed": range.pushed, "dropped": lost}),
        )?;
    }
    crate::git::rebase::build(&items).map_err(|e| CliError::usage("bad_todo", format!("{e:?}")))?;
    let actions: Vec<Value> = items
        .iter()
        .map(|i| json!({"id": i.commit.id, "action": i.action.word()}))
        .collect();
    if cx.dry_run {
        return done(
            cx,
            json!({"rev": a.rev, "todo": actions}),
            "(dry run) the todo reads back; nothing ran".into(),
        );
    }
    let dirty = repo
        .status()
        .await
        .map(|s| !s.files.is_empty())
        .unwrap_or(false);
    let exe = std::env::current_exe()
        .map_err(|e| CliError::new(exit::REFUSED, "refused", e.to_string()))?;
    repo.interactive_rebase(&base, &items, &exe, dirty)
        .await
        .or_conflict(repo)
        .await?;
    let paused = repo.in_progress().await.ok().flatten().is_some();
    done(
        cx,
        json!({"rev": a.rev, "todo": actions, "paused": paused}),
        if paused {
            "the rebase stopped (an edit, or conflicts): go on with `git-eze-cli continue`".into()
        } else {
            "rewritten".into()
        },
    )
}

async fn head(repo: &Repo) -> Option<String> {
    resolve(repo, "HEAD").await
}

/// Commits reachable from HEAD but not from `target`: what a reset there leaves behind.
async fn left_behind(repo: &Repo, target: &str) -> usize {
    repo.git
        .run_async(
            [
                "rev-list".to_string(),
                "--count".into(),
                format!("{target}..HEAD"),
                "--".into(),
            ],
            crate::git::Mode::Background,
        )
        .await
        .ok()
        .and_then(|o| String::from_utf8_lossy(&o).trim().parse().ok())
        .unwrap_or(0)
}

pub async fn reset(a: &ResetArgs, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    let target = commit_of(&repo, &a.rev).await?;
    let (mode, word) = if a.soft {
        (ResetMode::Soft, "soft")
    } else if a.hard {
        (ResetMode::Hard, "hard")
    } else {
        (ResetMode::Mixed, "mixed")
    };
    let from = head(&repo).await;
    if mode == ResetMode::Hard {
        let changed = repo.status().await.map(|s| s.files.len()).unwrap_or(0);
        let behind = left_behind(&repo, &target).await;
        cx.confirm(
            format!(
                "a hard reset throws away {changed} changed files and leaves {behind} commits behind"
            ),
            json!({"rev": target, "from": from, "changed_files": changed, "commits_left_behind": behind}),
        )?;
    }
    repo.reset(&target, mode).await.map_err(CliError::git)?;
    done(
        cx,
        json!({"rev": target, "mode": word, "from": from}),
        format!("reset ({word}) to {}", a.rev),
    )
}

pub async fn drop(rev: &str, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    not_busy(&repo).await?;
    let id = commit_of(&repo, rev).await?;
    if let Some(why) = repo.drop_blocker(&id).await.map_err(CliError::git)? {
        let msg = match why {
            "not-on-branch" => "it is not on the current branch",
            "root" => "it is the first commit",
            "merge" => "it is a merge",
            _ => "merges come after it",
        };
        return Err(CliError::new(
            exit::PRECONDITION,
            "cannot_drop",
            format!("{rev} cannot be dropped: {msg}"),
        ));
    }
    let subject = one_commit(&repo, &id).await.map(|c| c.subject);
    let data = json!({"rev": id, "subject": subject});
    cx.confirm(
        format!(
            "this removes the commit {} from the branch",
            subject.as_deref().unwrap_or(rev)
        ),
        data.clone(),
    )?;
    repo.drop_commit(&id).await.or_conflict(&repo).await?;
    done(cx, data, format!("dropped {rev}"))
}

#[derive(Clone, Copy)]
pub enum Paused {
    Continue,
    Skip,
    Abort,
}

pub async fn paused(what: Paused, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    let op = repo
        .in_progress()
        .await
        .map_err(CliError::git)?
        .ok_or_else(|| {
            CliError::new(
                exit::PRECONDITION,
                "nothing_paused",
                "no operation is paused",
            )
        })?;
    let word = op_word(op);
    let r = match what {
        Paused::Continue => repo.continue_op(op).await,
        Paused::Skip => {
            if op == InProgress::Merge {
                return Err(CliError::usage("cannot_skip", "a merge cannot be skipped")
                    .hint("continue or abort it"));
            }
            repo.skip_op(op).await
        }
        Paused::Abort => {
            cx.confirm(
                format!("this abandons the {word}, putting the branch back where it was"),
                json!({"operation": word}),
            )?;
            repo.abort_op(op).await
        }
    };
    r.or_conflict(&repo).await?;
    let verb = match what {
        Paused::Continue => "continued",
        Paused::Skip => "skipped a commit of",
        Paused::Abort => "abandoned",
    };
    done(cx, json!({"operation": word}), format!("{verb} the {word}"))
}

fn wt_path(p: &Path) -> std::path::PathBuf {
    std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf())
}

pub async fn worktree(cmd: &WorktreeCmd, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    let list = repo.worktrees().await.map_err(CliError::git)?;
    let find = |p: &Path| {
        let p = wt_path(p);
        list.iter()
            .find(|w| crate::git::worktree::same_path(&w.path, &p))
            .cloned()
            .ok_or_else(|| {
                CliError::new(
                    exit::NOT_FOUND,
                    "not_found",
                    format!("{} is not a worktree of this repository", p.display()),
                )
            })
    };
    match cmd {
        WorktreeCmd::List => {
            let human = list
                .iter()
                .map(|w| {
                    format!(
                        "{}  {}",
                        w.path.display(),
                        w.branch.as_deref().unwrap_or("(detached)")
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            let rows: Vec<Value> = list
                .iter()
                .map(|w| {
                    json!({"path": w.path, "branch": w.branch, "head": w.head, "bare": w.bare,
                        "detached": w.detached, "locked": w.locked, "prunable": w.prunable})
                })
                .collect();
            Ok(Outcome::new(json!({ "worktrees": rows }), human))
        }
        WorktreeCmd::Add {
            path,
            branch,
            new,
            at,
        } => {
            let path = wt_path(path);
            let start = match (branch, new) {
                (_, Some(name)) => {
                    repo.check_branch_name(name)
                        .await
                        .map_err(|e| CliError::usage("bad_name", e.to_string()))?;
                    let at = at.clone().unwrap_or_else(|| "HEAD".into());
                    check_rev(&at)?;
                    Start::NewBranch {
                        name: name.clone(),
                        at,
                    }
                }
                (Some(b), None) => {
                    if let Some(w) = crate::git::worktree::held_elsewhere(&list, b, &repo.root) {
                        return Err(CliError::new(
                            exit::PRECONDITION,
                            "held",
                            format!("{b} is checked out in {}", w.path.display()),
                        ));
                    }
                    Start::Branch(b.clone())
                }
                (None, None) => {
                    return Err(CliError::usage("missing_branch", "name a branch, or --new"));
                }
            };
            repo.add_worktree(&path, &start)
                .await
                .map_err(CliError::git)?;
            let branch = match &start {
                Start::Branch(b) => b.clone(),
                Start::NewBranch { name, .. } => name.clone(),
            };
            done(
                cx,
                json!({"path": path, "branch": branch}),
                format!("added {} ({branch})", path.display()),
            )
        }
        WorktreeCmd::Remove {
            path,
            force,
            delete_branch,
        } => {
            let w = find(path)?;
            if let Some(why) = repo.remove_refusal(&w.path).await.map_err(CliError::git)? {
                return Err(CliError::new(exit::PRECONDITION, "refused", why));
            }
            let changes = repo.worktree_changes(&w.path).await.unwrap_or(0);
            // Its branch, when asked to go too: what it would lose is checked first.
            let branch = match (&w.branch, *delete_branch) {
                (Some(b), true) => {
                    let plan = repo.delete_plan(b, None).await.map_err(CliError::git)?;
                    let lost = repo
                        .lost_commits(&plan, crate::git::branch_ops::DeleteWhere::Local)
                        .await
                        .map_err(CliError::git)?;
                    Some((plan, lost))
                }
                _ => None,
            };
            let lost = branch.as_ref().map_or(0, |(_, l)| l.len());
            let data = json!({
                "path": w.path,
                "branch": w.branch,
                "changes": changes,
                "delete_branch": branch.is_some(),
                "lost": branch.as_ref().map(|(_, l)| l.clone()),
            });
            if changes > 0 && !force {
                return Err(CliError::new(
                    exit::PRECONDITION,
                    "dirty",
                    format!("{} has {changes} uncommitted changes", w.path.display()),
                )
                .hint("add --force as well to remove it and lose them")
                .with_data(data));
            }
            if lost > 0 && !force {
                return Err(CliError::new(
                    exit::PRECONDITION,
                    "unmerged",
                    format!("{lost} commits are only on its branch and would be lost"),
                )
                .hint("add --force as well to delete the branch anyway (a backup ref is kept)")
                .with_data(data));
            }
            cx.confirm(
                format!("this removes the worktree folder {}", w.path.display()),
                data.clone(),
            )?;
            repo.remove_worktree(&w.path, *force)
                .await
                .map_err(CliError::git)?;
            if let Some((plan, _)) = &branch {
                // The worktree held it, so the plan read it as not checked out here.
                repo.delete_branch_in(
                    plan,
                    crate::git::branch_ops::DeleteWhere::Local,
                    true,
                    &crate::git::runner::Progress::default(),
                )
                .await
                .map_err(CliError::git)?;
            }
            done(cx, data, format!("removed {}", w.path.display()))
        }
        WorktreeCmd::Lock { path, reason } => {
            let w = find(path)?;
            repo.lock_worktree(&w.path, reason)
                .await
                .map_err(CliError::git)?;
            done(
                cx,
                json!({"path": w.path}),
                format!("locked {}", w.path.display()),
            )
        }
        WorktreeCmd::Unlock { path } => {
            let w = find(path)?;
            repo.unlock_worktree(&w.path).await.map_err(CliError::git)?;
            done(
                cx,
                json!({"path": w.path}),
                format!("unlocked {}", w.path.display()),
            )
        }
        WorktreeCmd::Prune => {
            repo.prune_worktrees().await.map_err(CliError::git)?;
            done(cx, json!({}), "pruned".into())
        }
    }
}

pub async fn file_history(path: &str, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    if path.starts_with('-') {
        return Err(CliError::usage(
            "bad_path",
            format!("{path:?} is not a path"),
        ));
    }
    let list = repo.file_history(path).await.map_err(CliError::git)?;
    let human = list
        .iter()
        .map(|f| {
            format!(
                "{} {} ({})",
                crate::git::oid::short(&f.commit.id, repo.abbrev),
                f.commit.subject,
                f.file.path
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let rows: Vec<Value> = list
        .iter()
        .map(|f| {
            json!({"id": f.commit.id, "path": f.file.path, "subject": f.commit.subject,
                "author_name": f.commit.author_name, "author_time": f.commit.author_time})
        })
        .collect();
    Ok(Outcome::new(json!({"path": path, "commits": rows}), human))
}
