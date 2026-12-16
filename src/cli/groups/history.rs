//! History operations (`merge`, `rebase`, `cherry-pick`, `revert`, `reset`, `drop`, and
//! `continue` / `skip` / `abort` of a paused one), worktrees and a file's history: the same
//! `git::history`, `git::worktree` and `git::file_history` calls the app makes.

use std::path::Path;

use serde_json::{Value, json};

use crate::cli::args::{ResetArgs, WorktreeCmd};
use crate::cli::context::Context;
use crate::cli::exit;
use crate::cli::groups::branch::resolve;
use crate::cli::groups::sync::conflict_or;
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
fn not_busy(repo: &Repo) -> Result<(), CliError> {
    if let Some(op) = repo.in_progress().map_err(CliError::git)? {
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
fn commit_of(repo: &Repo, rev: &str) -> Result<String, CliError> {
    check_rev(rev)?;
    resolve(repo, rev).ok_or_else(|| {
        CliError::new(
            exit::NOT_FOUND,
            "not_found",
            format!("{rev:?} names no commit"),
        )
    })
}

fn is_merge(repo: &Repo, id: &str) -> bool {
    one_commit(repo, id).is_some_and(|c| c.parents.len() > 1)
}

fn done(cx: &Context, data: Value, human: String) -> Result<Outcome, CliError> {
    let mut data = data;
    data["dry_run"] = json!(cx.dry_run);
    Ok(Outcome::new(data, human))
}

pub fn merge(rev: &str, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open()?;
    not_busy(&repo)?;
    commit_of(&repo, rev)?;
    repo.merge(rev).map_err(|e| conflict_or(&repo, e))?;
    done(cx, json!({"rev": rev}), format!("merged {rev}"))
}

pub fn rebase(rev: &str, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open()?;
    not_busy(&repo)?;
    commit_of(&repo, rev)?;
    repo.rebase_onto(rev).map_err(|e| conflict_or(&repo, e))?;
    done(cx, json!({"rev": rev}), format!("rebased onto {rev}"))
}

pub fn cherry_pick(revs: &[String], cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open()?;
    not_busy(&repo)?;
    let ids = revs
        .iter()
        .map(|r| commit_of(&repo, r))
        .collect::<Result<Vec<_>, _>>()?;
    // As the app: a merge is copied against its first parent.
    let merge = ids.iter().any(|id| is_merge(&repo, id));
    repo.cherry_pick(&ids, merge)
        .map_err(|e| conflict_or(&repo, e))?;
    done(
        cx,
        json!({"revs": ids}),
        format!("copied {}", revs.join(", ")),
    )
}

pub fn revert(rev: &str, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open()?;
    not_busy(&repo)?;
    let id = commit_of(&repo, rev)?;
    repo.revert(&id, is_merge(&repo, &id))
        .map_err(|e| conflict_or(&repo, e))?;
    done(cx, json!({"rev": id}), format!("reverted {rev}"))
}

fn head(repo: &Repo) -> Option<String> {
    resolve(repo, "HEAD")
}

/// Commits reachable from HEAD but not from `target`: what a reset there leaves behind.
fn left_behind(repo: &Repo, target: &str) -> usize {
    repo.git
        .run(
            [
                "rev-list".to_string(),
                "--count".into(),
                format!("{target}..HEAD"),
                "--".into(),
            ],
            crate::git::Mode::Background,
        )
        .ok()
        .and_then(|o| String::from_utf8_lossy(&o).trim().parse().ok())
        .unwrap_or(0)
}

pub fn reset(a: &ResetArgs, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open()?;
    let target = commit_of(&repo, &a.rev)?;
    let (mode, word) = if a.soft {
        (ResetMode::Soft, "soft")
    } else if a.hard {
        (ResetMode::Hard, "hard")
    } else {
        (ResetMode::Mixed, "mixed")
    };
    let from = head(&repo);
    if mode == ResetMode::Hard {
        let changed = repo.status().map(|s| s.files.len()).unwrap_or(0);
        let behind = left_behind(&repo, &target);
        cx.confirm(
            format!(
                "a hard reset throws away {changed} changed files and leaves {behind} commits behind"
            ),
            json!({"rev": target, "from": from, "changed_files": changed, "commits_left_behind": behind}),
        )?;
    }
    repo.reset(&target, mode).map_err(CliError::git)?;
    done(
        cx,
        json!({"rev": target, "mode": word, "from": from}),
        format!("reset ({word}) to {}", a.rev),
    )
}

pub fn drop(rev: &str, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open()?;
    not_busy(&repo)?;
    let id = commit_of(&repo, rev)?;
    if let Some(why) = repo.drop_blocker(&id).map_err(CliError::git)? {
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
    let subject = one_commit(&repo, &id).map(|c| c.subject);
    let data = json!({"rev": id, "subject": subject});
    cx.confirm(
        format!(
            "this removes the commit {} from the branch",
            subject.as_deref().unwrap_or(rev)
        ),
        data.clone(),
    )?;
    repo.drop_commit(&id).map_err(|e| conflict_or(&repo, e))?;
    done(cx, data, format!("dropped {rev}"))
}

#[derive(Clone, Copy)]
pub enum Paused {
    Continue,
    Skip,
    Abort,
}

pub fn paused(what: Paused, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open()?;
    let op = repo.in_progress().map_err(CliError::git)?.ok_or_else(|| {
        CliError::new(
            exit::PRECONDITION,
            "nothing_paused",
            "no operation is paused",
        )
    })?;
    let word = op_word(op);
    let r = match what {
        Paused::Continue => repo.continue_op(op),
        Paused::Skip => {
            if op == InProgress::Merge {
                return Err(CliError::usage("cannot_skip", "a merge cannot be skipped")
                    .hint("continue or abort it"));
            }
            repo.skip_op(op)
        }
        Paused::Abort => {
            cx.confirm(
                format!("this abandons the {word}, putting the branch back where it was"),
                json!({"operation": word}),
            )?;
            repo.abort_op(op)
        }
    };
    r.map_err(|e| conflict_or(&repo, e))?;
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

pub fn worktree(cmd: &WorktreeCmd, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open()?;
    let list = repo.worktrees().map_err(CliError::git)?;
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
            repo.add_worktree(&path, &start).map_err(CliError::git)?;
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
        WorktreeCmd::Remove { path, force } => {
            let w = find(path)?;
            let changes = repo.worktree_changes(&w.path).unwrap_or(0);
            let data = json!({"path": w.path, "branch": w.branch, "changes": changes});
            if changes > 0 && !force {
                return Err(CliError::new(
                    exit::PRECONDITION,
                    "dirty",
                    format!("{} has {changes} uncommitted changes", w.path.display()),
                )
                .hint("add --force as well to remove it and lose them")
                .with_data(data));
            }
            cx.confirm(
                format!("this removes the worktree folder {}", w.path.display()),
                data.clone(),
            )?;
            repo.remove_worktree(&w.path, *force)
                .map_err(CliError::git)?;
            done(cx, data, format!("removed {}", w.path.display()))
        }
        WorktreeCmd::Lock { path, reason } => {
            let w = find(path)?;
            repo.lock_worktree(&w.path, reason).map_err(CliError::git)?;
            done(
                cx,
                json!({"path": w.path}),
                format!("locked {}", w.path.display()),
            )
        }
        WorktreeCmd::Unlock { path } => {
            let w = find(path)?;
            repo.unlock_worktree(&w.path).map_err(CliError::git)?;
            done(
                cx,
                json!({"path": w.path}),
                format!("unlocked {}", w.path.display()),
            )
        }
        WorktreeCmd::Prune => {
            repo.prune_worktrees().map_err(CliError::git)?;
            done(cx, json!({}), "pruned".into())
        }
    }
}

pub fn file_history(path: &str, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open()?;
    if path.starts_with('-') {
        return Err(CliError::usage(
            "bad_path",
            format!("{path:?} is not a path"),
        ));
    }
    let list = repo.file_history(path).map_err(CliError::git)?;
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
