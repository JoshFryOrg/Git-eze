//! Stashes, undo and redo, and the network: `fetch`, `pull`, `push`. The same `git::stash`,
//! `git::reflog` and `git::branch_ops` calls the app makes; progress goes to stderr.

use serde_json::{Value, json};

use crate::cli::args::{PullArgs, PullModeArg, PushArgs, StashCmd};
use crate::cli::context::Context;
use crate::cli::exit;
use crate::cli::output::{CliError, Outcome};
use crate::git::branch_ops::PullMode;
use crate::git::reflog::{self, Action, NoUndo};
use crate::git::repo::Repo;
use crate::git::runner::Progress;
use crate::git::stash::Stash;

/// `stash@{N}` from what was typed: nothing (the newest), a number, or the selector itself.
pub fn stash_selector(arg: Option<&str>) -> Result<String, CliError> {
    let n = match arg {
        None => return Ok("stash@{0}".into()),
        Some(a) => a
            .strip_prefix("stash@{")
            .and_then(|r| r.strip_suffix('}'))
            .unwrap_or(a),
    };
    n.parse::<usize>()
        .map(|n| format!("stash@{{{n}}}"))
        .map_err(|_| {
            CliError::usage(
                "bad_stash",
                format!("{n:?} is not a stash (use 0, 1, ... or stash@{{N}})"),
            )
        })
}

async fn find_stash(repo: &Repo, arg: Option<&str>) -> Result<Stash, CliError> {
    let sel = stash_selector(arg)?;
    repo.stashes()
        .await
        .map_err(CliError::git)?
        .into_iter()
        .find(|s| s.selector == sel)
        .ok_or_else(|| CliError::new(exit::NOT_FOUND, "not_found", format!("there is no {sel}")))
}

/// A git refusal that left conflicts is exit 8.
/// A write's result, its failure put as [`conflict_or`] says.
pub(crate) trait OrConflict<T> {
    async fn or_conflict(self, repo: &Repo) -> Result<T, CliError>;
}

impl<T> OrConflict<T> for Result<T, crate::git::GitError> {
    async fn or_conflict(self, repo: &Repo) -> Result<T, CliError> {
        match self {
            Ok(v) => Ok(v),
            Err(e) => Err(conflict_or(repo, e).await),
        }
    }
}

pub(crate) async fn conflict_or(repo: &Repo, e: crate::git::GitError) -> CliError {
    let conflicted = repo.status().await.is_ok_and(|st| {
        st.files
            .iter()
            .any(|f| matches!(f.state, crate::git::status::FileState::Conflicted { .. }))
    });
    let mut err = CliError::git(e);
    if conflicted {
        err.exit = exit::CONFLICT;
        err.code = "conflict";
        err.hint = Some("resolve the files (`git-eze-cli status` lists them), then go on".into());
    }
    err
}

pub async fn stash(cmd: &StashCmd, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    match cmd {
        StashCmd::List => {
            let list = repo.stashes().await.map_err(CliError::git)?;
            let human = list
                .iter()
                .map(|s| format!("{} {}", s.selector, s.message))
                .collect::<Vec<_>>()
                .join("\n");
            let rows: Vec<Value> = list
                .iter()
                .map(|s| json!({"selector": s.selector, "id": s.id, "base": s.base, "message": s.message, "time": s.time}))
                .collect();
            Ok(Outcome::new(json!({ "stashes": rows }), human))
        }
        StashCmd::Save { message, untracked } => {
            let st = repo.status().await.map_err(CliError::git)?;
            let has = st.files.iter().any(|f| {
                f.is_staged()
                    || (f.is_unstaged()
                        && (*untracked
                            || !matches!(f.state, crate::git::status::FileState::Untracked)))
            });
            if !has {
                return Ok(Outcome::new(json!({"changed": false}), "nothing to stash"));
            }
            repo.stash_push(message.as_deref().unwrap_or(""), *untracked)
                .await
                .map_err(CliError::git)?;
            Ok(Outcome::new(
                json!({"changed": true, "dry_run": cx.dry_run}),
                "stashed",
            ))
        }
        StashCmd::Apply { stash } | StashCmd::Pop { stash } => {
            let s = find_stash(&repo, stash.as_deref()).await?;
            let pop = matches!(cmd, StashCmd::Pop { .. });
            let r = if pop {
                repo.stash_pop(&s.selector).await
            } else {
                repo.stash_apply(&s.selector).await
            };
            r.or_conflict(&repo).await?;
            Ok(Outcome::new(
                json!({"stash": s.selector, "dry_run": cx.dry_run}),
                format!("{} {}", if pop { "popped" } else { "applied" }, s.selector),
            ))
        }
        StashCmd::Drop { stash } => {
            let s = find_stash(&repo, stash.as_deref()).await?;
            let data = json!({"stash": s.selector, "id": s.id, "message": s.message});
            cx.confirm(
                format!("this deletes {} ({})", s.selector, s.message),
                data.clone(),
            )?;
            repo.stash_drop(&s.selector).await.map_err(CliError::git)?;
            Ok(Outcome::new(data, format!("dropped {}", s.selector)))
        }
    }
}

fn action_json(a: &Action) -> Value {
    let kind = match a {
        Action::Soft(_) => "soft",
        Action::Keep(_) => "keep",
        Action::Restore(_) => "restore",
        Action::Checkout(_) => "checkout",
    };
    json!({"kind": kind, "target": a.target()})
}

pub async fn undo(cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    let plan = reflog::plan(&repo.reflog().await.map_err(CliError::git)?).map_err(|e| {
        let msg = match e {
            NoUndo::Nothing => "there is nothing to undo".to_string(),
            NoUndo::Initial => "the first commit cannot be undone".to_string(),
            NoUndo::Unknown(what) => format!("this cannot be undone here: {what}"),
        };
        CliError::new(exit::PRECONDITION, "no_undo", msg)
    })?;
    // As the app: never take back something already pushed.
    if repo
        .undo_unpushes(&plan.action)
        .await
        .map_err(CliError::git)?
    {
        return Err(CliError::new(
            exit::PRECONDITION,
            "pushed",
            format!("{} is already pushed, so it is not undone", plan.undoes),
        ));
    }
    repo.run_undo(&plan.action, reflog::UNDO_ACTION)
        .await
        .map_err(CliError::git)?;
    Ok(Outcome::new(
        json!({"undoes": plan.undoes, "action": action_json(&plan.action), "dry_run": cx.dry_run}),
        format!(
            "{}undid {}",
            if cx.dry_run { "would have " } else { "" },
            plan.undoes
        ),
    ))
}

pub async fn redo(cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    let action =
        reflog::redo_plan(&repo.reflog().await.map_err(CliError::git)?).ok_or_else(|| {
            CliError::new(
                exit::PRECONDITION,
                "no_redo",
                "there is nothing to redo (the last action was not an undo)",
            )
        })?;
    repo.run_undo(&action, reflog::REDO_ACTION)
        .await
        .map_err(CliError::git)?;
    Ok(Outcome::new(
        json!({"action": action_json(&action), "dry_run": cx.dry_run}),
        format!("redone (HEAD back to {})", action.target()),
    ))
}

/// Runs a long command with its progress lines on stderr (not with `--json`, whose stderr
/// stays quiet unless something fails).
pub(crate) async fn with_progress<T, F: Future<Output = Result<T, crate::git::GitError>>>(
    cx: &Context,
    f: impl FnOnce(Progress) -> F,
) -> Result<T, crate::git::GitError> {
    let progress = Progress::default();
    if cx.quiet_progress {
        return f(progress).await;
    }
    let watcher = progress.clone();
    let done = std::cell::Cell::new(false);
    let work = async {
        let r = f(progress).await;
        done.set(true);
        r
    };
    // The progress lines are printed while the command runs, on the same thread.
    let show = async {
        let mut last = String::new();
        while !done.get() {
            let line = watcher.line();
            if line != last && !line.is_empty() {
                eprintln!("{line}");
                last = line;
            }
            smol::Timer::after(std::time::Duration::from_millis(200)).await;
        }
    };
    smol::future::zip(work, show).await.0
}

pub async fn fetch(cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    with_progress(cx, |p| {
        let repo = &repo;
        async move { repo.fetch_all(crate::git::Mode::User, &p).await }
    })
    .await
    .map_err(CliError::git)?;
    Ok(Outcome::new(json!({"dry_run": cx.dry_run}), "fetched"))
}

fn mode_word(m: PullMode) -> &'static str {
    match m {
        PullMode::FfIfPossible => "ff-if-possible",
        PullMode::FfOnly => "ff-only",
        PullMode::Rebase => "rebase",
    }
}

pub async fn pull(a: &PullArgs, cx: &Context) -> Result<Outcome, CliError> {
    let (settings, repo) = cx.open().await?;
    let mode = match a.mode {
        Some(PullModeArg::FfIfPossible) => PullMode::FfIfPossible,
        Some(PullModeArg::FfOnly) => PullMode::FfOnly,
        Some(PullModeArg::Rebase) => PullMode::Rebase,
        None => settings.pull_mode,
    };
    let settings = &settings;
    let pulled = with_progress(cx, |p| {
        let repo = &repo;
        async move {
            let keep = settings.update_submodules;
            repo.pull_with_submodules(mode, keep, &p).await
        }
    })
    .await;
    if let Err(e) = pulled {
        if crate::git::branch_ops::is_diverged_error(&e) {
            let mut err = CliError::git(e);
            err.exit = exit::PRECONDITION;
            err.code = "diverged";
            err.hint = Some("pull with --mode ff-if-possible or --mode rebase".into());
            return Err(err);
        }
        return Err(conflict_or(&repo, e).await);
    }
    Ok(Outcome::new(
        json!({"mode": mode_word(mode), "dry_run": cx.dry_run}),
        format!("pulled ({})", mode_word(mode)),
    ))
}

pub async fn push(a: &PushArgs, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    let st = repo.status().await.map_err(CliError::git)?;
    let branch = st.branch.head.clone().ok_or_else(|| {
        CliError::new(
            exit::PRECONDITION,
            "detached",
            "HEAD is detached: nothing to push",
        )
    })?;
    let has_upstream = st.branch.upstream.is_some();
    // As the app: say plainly when the remote moved since the last fetch (the lease refuses then).
    let remote_moved = a.force_with_lease && repo.remote_moved().await.unwrap_or(false);
    if remote_moved {
        eprintln!(
            "warning: {branch} on the remote has changed since your last fetch; fetch and look first"
        );
    }
    if a.force_with_lease || a.no_verify {
        let what = if a.force_with_lease {
            format!(
                "this overwrites {branch} on the remote (with lease: only if it has not moved since the last fetch and you have included what you fetched){}",
                if remote_moved {
                    "; the remote has moved since your last fetch"
                } else {
                    ""
                }
            )
        } else {
            "this skips the pre-push hook".to_string()
        };
        cx.confirm(
            what,
            json!({"branch": branch, "force": a.force_with_lease, "no_verify": a.no_verify, "remote_moved": remote_moved}),
        )?;
    }
    with_progress(cx, |p| {
        let repo = &repo;
        async move {
            repo.push_branch_with(has_upstream, a.force_with_lease, a.no_verify, &p)
                .await
        }
    })
    .await
    .map_err(CliError::git)?;
    Ok(Outcome::new(
        json!({"branch": branch, "set_upstream": !has_upstream, "force": a.force_with_lease, "remote_moved": remote_moved, "dry_run": cx.dry_run}),
        format!("pushed {branch}"),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stash_selectors() {
        assert_eq!(stash_selector(None).unwrap(), "stash@{0}");
        assert_eq!(stash_selector(Some("2")).unwrap(), "stash@{2}");
        assert_eq!(stash_selector(Some("stash@{1}")).unwrap(), "stash@{1}");
        assert!(stash_selector(Some("--all")).is_err());
        assert!(stash_selector(Some("x")).is_err());
    }
}
