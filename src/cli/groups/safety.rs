//! The undo timeline: `timeline list` and `timeline put-back N`, the same `git::timeline` calls
//! the app's Timeline panel makes.

use serde_json::{Value, json};

use crate::cli::args::TimelineCmd;
use crate::cli::context::Context;
use crate::cli::exit;
use crate::cli::output::{CliError, Outcome};
use crate::git::timeline::{Moment, PutBack};

fn put_back_json(p: &PutBack) -> Value {
    match p {
        PutBack::Reset(id) => json!({"kind": "reset", "id": id}),
        PutBack::Branch { name, id } => json!({"kind": "branch", "name": name, "id": id}),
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

pub fn timeline(cmd: &TimelineCmd, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open()?;
    // The command line has no app log of its own: the reflog, stashes and backups only.
    let list = repo.timeline(&[]).map_err(CliError::git)?;
    match cmd {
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
            repo.put_back(&p).map_err(CliError::git)?;
            Ok(Outcome::new(data, format!("put back: {}", m.what)))
        }
    }
}
