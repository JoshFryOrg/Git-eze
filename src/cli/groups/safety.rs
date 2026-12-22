//! Safety: the undo timeline (`timeline list`, `timeline put-back N`) and the preview before a
//! risky action (`preview ...`), the same `git::timeline` and `git::preview` calls the app makes.

use serde_json::{Value, json};

use crate::cli::args::{PreviewCmd, TimelineCmd};
use crate::cli::context::Context;
use crate::cli::exit;
use crate::cli::output::{CliError, Outcome};
use crate::git::preview::Risky;
use crate::git::timeline::{Commit, Moment, PutBack};

fn put_back_json(p: &PutBack) -> Value {
    match p {
        PutBack::Reset(id) => json!({"kind": "reset", "id": id}),
        PutBack::Branch { name, id } => json!({"kind": "branch", "name": name, "id": id}),
        PutBack::File { id, path } => json!({"kind": "file", "id": id, "path": path}),
        PutBack::Stash { id, message } => json!({"kind": "stash", "id": id, "message": message}),
    }
}

fn moment_json(n: usize, m: &Moment) -> Value {
    json!({
        "n": n,
        "time": m.time,
        "source": m.source,
        "what": m.what,
        "put_back": m.put_back.as_ref().map(put_back_json),
    })
}

pub async fn timeline(cmd: &TimelineCmd, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    if let TimelineCmd::ClearBackups = cmd {
        let n = repo.backups().await.map_err(CliError::git)?.len();
        let data = json!({"cleared": n, "dry_run": cx.dry_run});
        if n == 0 {
            return Ok(Outcome::new(data, "there are no backups"));
        }
        cx.confirm(format!("this removes {n} backup(s)"), data.clone())?;
        repo.clear_backups().await.map_err(CliError::git)?;
        return Ok(Outcome::new(data, format!("cleared {n} backup(s)")));
    }
    // The command line has no app log of its own: the reflog, stashes and backups only.
    let list = repo.timeline(&[]).await.map_err(CliError::git)?;
    match cmd {
        TimelineCmd::ClearBackups => unreachable!("answered above"),
        TimelineCmd::List => {
            let human = list
                .iter()
                .enumerate()
                .map(|(n, m)| {
                    let mark = if m.put_back.is_some() { "*" } else { " " };
                    format!("{n:>3}{mark} {}", m.what)
                })
                .collect::<Vec<_>>()
                .join("\n");
            let rows: Vec<Value> = list
                .iter()
                .enumerate()
                .map(|(n, m)| moment_json(n, m))
                .collect();
            Ok(Outcome::new(json!({ "moments": rows }), human))
        }
        TimelineCmd::PutBack { n } => {
            let m = list.get(*n).ok_or_else(|| {
                CliError::new(
                    exit::NOT_FOUND,
                    "not_found",
                    format!("there is no moment {n} (see `timeline list`)"),
                )
            })?;
            let p = m.put_back.clone().ok_or_else(|| {
                CliError::new(
                    exit::PRECONDITION,
                    "no_put_back",
                    format!("{} cannot be put back", m.what),
                )
            })?;
            let data = json!({"moment": moment_json(*n, m), "dry_run": cx.dry_run});
            if matches!(p, PutBack::Reset(_)) {
                cx.confirm(
                    format!("this moves the current branch back to before: {}", m.what),
                    data.clone(),
                )?;
            }
            repo.put_back(&p).await.map_err(CliError::git)?;
            Ok(Outcome::new(data, format!("put back: {}", m.what)))
        }
    }
}

fn commit_json(c: &Commit) -> Value {
    json!({"id": c.id, "subject": c.subject, "time": c.time})
}

/// `preview reset|merge|rebase REV` and `preview force-push`: what it would do, changing nothing.
pub async fn preview(cmd: &PreviewCmd, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    let action = match cmd {
        PreviewCmd::Reset { rev } => Risky::Reset(rev.clone()),
        PreviewCmd::Merge { rev } => Risky::Merge(rev.clone()),
        PreviewCmd::Rebase { rev } => Risky::Rebase(rev.clone()),
        PreviewCmd::CherryPick { rev } => Risky::CherryPick(rev.clone()),
        PreviewCmd::ForcePush => Risky::ForcePush,
    };
    if let Risky::Reset(r) | Risky::Merge(r) | Risky::Rebase(r) | Risky::CherryPick(r) = &action {
        crate::cli::groups::history::commit_of(&repo, r).await?;
    }
    let p = repo.preview(&action).await.map_err(CliError::git)?;
    let list = |v: &[Commit]| v.iter().map(commit_json).collect::<Vec<_>>();
    let human = [
        (!p.lost.is_empty()).then(|| format!("lost: {}", p.lost.len())),
        (!p.moved.is_empty()).then(|| format!("moved: {}", p.moved.len())),
        (!p.conflicts.is_empty()).then(|| format!("conflicts: {}", p.conflicts.join(", "))),
        p.stops_at
            .as_ref()
            .map(|c| format!("stops at: {} {}", c.id, c.subject)),
        p.remote_moved
            .then(|| "the remote branch moved since the last fetch".to_string()),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>();
    let human = if human.is_empty() {
        "nothing is lost and nothing conflicts".to_string()
    } else {
        human.join("\n")
    };
    Ok(Outcome::new(
        json!({
            "safe": p.is_safe(),
            "lost": list(&p.lost),
            "moved": list(&p.moved),
            "conflicts": p.conflicts,
            "stops_at": p.stops_at.as_ref().map(commit_json),
            "remote_moved": p.remote_moved,
        }),
        human,
    ))
}

/// `suggest`: the next steps, the same pure `app::suggest` list the palette shows first.
pub async fn suggest(cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    let status = repo.status().await.map_err(CliError::git)?;
    let op = repo.in_progress().await.map_err(CliError::git)?;
    let list = crate::app::suggest::suggestions(&crate::app::suggest::Facts::read(&status, op));
    let rows: Vec<Value> = list
        .iter()
        .map(|s| json!({"id": s.id(), "command": s.command_id(), "cli": s.cli()}))
        .collect();
    let human = if list.is_empty() {
        "nothing to suggest: all caught up".to_string()
    } else {
        list.iter()
            .map(|s| format!("{:<14} git-eze-cli {}", s.id(), s.cli()))
            .collect::<Vec<_>>()
            .join("\n")
    };
    Ok(Outcome::new(json!({ "suggestions": rows }), human))
}
