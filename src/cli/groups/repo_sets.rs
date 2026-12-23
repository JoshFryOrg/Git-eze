//! Workspaces (N3e): `workspace list|save|remove|status|fetch|pull`, the same settings entries and
//! `app::repo_sets` reads the app uses.

use std::path::PathBuf;

use serde_json::json;

use crate::app::catch_up::{self, CaughtUp, Line};
use crate::app::repo_sets;
use crate::cli::args::WorkspaceCmd;
use crate::cli::context::Context;
use crate::cli::exit;
use crate::cli::groups::repo::save;
use crate::cli::output::{CliError, Outcome};

fn not_found(name: &str) -> CliError {
    CliError::new(
        exit::NOT_FOUND,
        "not_found",
        format!("there is no workspace {name:?} (see `workspace list`)"),
    )
}

pub async fn run(cmd: &WorkspaceCmd, cx: &Context) -> Result<Outcome, CliError> {
    let (file, mut s) = cx.settings()?;
    match cmd {
        WorkspaceCmd::List => {
            let human = s
                .repo_sets
                .iter()
                .map(|(n, p)| format!("{n} ({})", p.len()))
                .collect::<Vec<_>>()
                .join("\n");
            Ok(Outcome::new(
                json!({"workspaces": s.repo_sets.iter().map(|(n, p)| json!({"name": n, "repos": p})).collect::<Vec<_>>()}),
                human,
            ))
        }
        WorkspaceCmd::Save { name, paths } => {
            let name = repo_sets::clean_name(name)
                .ok_or_else(|| CliError::new(exit::USAGE, "usage", "the name is empty"))?;
            let mut roots: Vec<PathBuf> = Vec::new();
            for p in paths {
                let repo = crate::cli::context::open_repo(&s.git(), p, &cx.log).await?;
                roots.push(repo.root);
            }
            let roots = repo_sets::dedup(roots);
            if roots.is_empty() {
                return Err(CliError::new(
                    exit::USAGE,
                    "usage",
                    "name at least one repository folder",
                ));
            }
            let changed = s.repo_sets.get(&name) != Some(&roots);
            s.repo_sets.insert(name.clone(), roots.clone());
            if changed {
                save(cx, &file, &s)?;
            }
            Ok(Outcome::new(
                json!({"name": name, "repos": roots, "changed": changed, "dry_run": cx.dry_run}),
                format!("saved {name}"),
            ))
        }
        WorkspaceCmd::Remove { name } => {
            let changed = s.repo_sets.remove(name).is_some();
            if !changed {
                return Err(not_found(name));
            }
            save(cx, &file, &s)?;
            Ok(Outcome::new(
                json!({"name": name, "changed": true, "dry_run": cx.dry_run}),
                format!("removed {name} (the repositories stay)"),
            ))
        }
        WorkspaceCmd::Open { name } => {
            let paths = s
                .repo_sets
                .get(name)
                .ok_or_else(|| not_found(name))?
                .clone();
            let (found, missing) = crate::cli::control::repo_tops(&paths, cx).await;
            if found.is_empty() {
                return Err(CliError::new(
                    exit::NOT_FOUND,
                    "not_found",
                    format!("none of {name:?}'s repositories can be found"),
                ));
            }
            let data =
                crate::cli::control::send(crate::control::Request::WorkspaceOpen { paths: found })?;
            let n = data["opened"].as_array().map_or(0, Vec::len);
            let mut human = format!("opened {n} repositories of {name}");
            if !missing.is_empty() {
                human.push_str(&format!("; not found: {}", missing.len()));
            }
            Ok(Outcome::new(
                json!({"name": name, "opened": data["opened"], "already_open": data["already_open"],
                    "missing": missing}),
                human,
            ))
        }
        WorkspaceCmd::Status { name } => {
            let paths = s.repo_sets.get(name).ok_or_else(|| not_found(name))?;
            let lines = repo_sets::overview(&s.git(), paths, &cx.log).await;
            let human = lines
                .iter()
                .map(|l| match &l.error {
                    Some(e) => format!("{}: {e}", l.path.display()),
                    None => format!(
                        "{} {} +{} -{} changed {}",
                        l.path.display(),
                        l.branch.as_deref().unwrap_or("(detached)"),
                        l.ahead,
                        l.behind,
                        l.changed
                    ),
                })
                .collect::<Vec<_>>()
                .join("\n");
            Ok(Outcome::new(
                json!({"name": name, "repos": lines.iter().map(|l| json!({"path": l.path,
                    "branch": l.branch, "upstream": l.upstream, "ahead": l.ahead,
                    "behind": l.behind, "changed": l.changed, "clean": l.clean(),
                    "error": l.error})).collect::<Vec<_>>()}),
                human,
            ))
        }
        WorkspaceCmd::Fetch { name } => {
            let paths = s.repo_sets.get(name).ok_or_else(|| not_found(name))?;
            let results = repo_sets::fetch_all(&s.git(), paths, &cx.log, cx.dry_run).await;
            let failed = results.iter().filter(|(_, r)| r.is_err()).count();
            let out = Outcome::new(
                json!({"name": name, "dry_run": cx.dry_run, "repos": results.iter().map(|(p, r)| json!({
                    "path": p, "ok": r.is_ok(), "error": r.as_ref().err()})).collect::<Vec<_>>()}),
                format!("fetched {} of {}", results.len() - failed, results.len()),
            );
            if failed > 0 {
                return Err(CliError::new(
                    exit::REFUSED,
                    "fetch_failed",
                    format!("{failed} repository(ies) could not be fetched"),
                )
                .with_data(out.data));
            }
            Ok(out)
        }
        WorkspaceCmd::Pull { name } => {
            let paths = s.repo_sets.get(name).ok_or_else(|| not_found(name))?;
            let lines = catch_up::all(&s.git(), paths, &cx.log, cx.dry_run).await;
            pulled(name, &lines, cx.dry_run)
        }
    }
}

/// The answer of `workspace pull`: refused, with every line, when any repository was left.
fn pulled(name: &str, lines: &[Line], dry_run: bool) -> Result<Outcome, CliError> {
    let left = |l: &Line| match &l.result {
        CaughtUp::Left(why) => Some(why.clone()),
        _ => None,
    };
    let rows: Vec<_> = lines
        .iter()
        .map(|l| {
            let commits = match l.result {
                CaughtUp::Moved(n) => n,
                _ => 0,
            };
            let left = left(l).map(|w| json!({"reason": w.code(), "detail": w.detail()}));
            json!({"path": l.path, "branch": l.branch, "commits": commits, "left": left})
        })
        .collect();
    let data = json!({"name": name, "dry_run": dry_run, "repos": rows});
    let reasons: Vec<String> = lines
        .iter()
        .filter_map(|l| Some(format!("{} ({})", l.path.display(), left(l)?.code())))
        .collect();
    if reasons.is_empty() {
        let human = format!("{} repositories are up to date", lines.len());
        return Ok(Outcome::new(data, human));
    }
    let message = format!("left untouched: {}", reasons.join(", "));
    Err(CliError::new(exit::REFUSED, "some_left", message).with_data(data))
}
