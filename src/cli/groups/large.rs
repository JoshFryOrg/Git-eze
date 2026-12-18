//! Large repositories (N3c): `sparse status|set|add|disable`, `tune list|apply`, and
//! `repo clone --partial --sparse`; the same `git::large` calls the app makes. Changes to the
//! checkout or to git's config need `--yes` (the app's confirmation).

use serde_json::json;

use crate::cli::args::{SparseCmd, TuneCmd};
use crate::cli::context::Context;
use crate::cli::exit;
use crate::cli::output::{CliError, Outcome};
use crate::git::large;

fn dirs_of(dirs: &[String]) -> Result<Vec<String>, CliError> {
    let d = large::parse_dirs(&dirs.join("\n")).map_err(|bad| {
        CliError::new(exit::USAGE, "usage", format!("{bad} is not a folder path"))
    })?;
    if d.is_empty() {
        return Err(CliError::new(
            exit::USAGE,
            "usage",
            "name at least one folder",
        ));
    }
    Ok(d)
}

pub async fn sparse(cmd: &SparseCmd, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    let now = repo.sparse().await.map_err(CliError::git)?;
    let state = |s: &large::Sparse| json!({"enabled": s.enabled, "cone": s.cone, "dirs": s.dirs});
    match cmd {
        SparseCmd::Status => {
            let human = if now.enabled {
                format!(
                    "only these folders are checked out:\n{}",
                    now.dirs.join("\n")
                )
            } else {
                "every file is checked out".into()
            };
            Ok(Outcome::new(state(&now), human))
        }
        SparseCmd::Set { dirs } | SparseCmd::Add { dirs } => {
            let d = dirs_of(dirs)?;
            let add = matches!(cmd, SparseCmd::Add { .. });
            let data = json!({"dirs": d, "add": add, "dry_run": cx.dry_run});
            cx.confirm(
                format!(
                    "files outside {} leave the work folder (their history stays)",
                    d.join(", ")
                ),
                data.clone(),
            )?;
            if add && now.enabled {
                repo.sparse_add(&d).await
            } else {
                repo.sparse_set(&d).await
            }
            .map_err(CliError::git)?;
            let after = if cx.dry_run {
                now
            } else {
                repo.sparse().await.map_err(CliError::git)?
            };
            Ok(Outcome::new(
                json!({"dirs": d, "add": add, "dry_run": cx.dry_run, "state": state(&after)}),
                format!("checked out: {}", after.dirs.join(", ")),
            ))
        }
        SparseCmd::Disable => {
            let data = json!({"changed": now.enabled, "dry_run": cx.dry_run});
            if !now.enabled {
                return Ok(Outcome::new(data, "every file is already checked out"));
            }
            cx.confirm("every file is checked out again", data.clone())?;
            repo.sparse_disable().await.map_err(CliError::git)?;
            Ok(Outcome::new(data, "every file is checked out"))
        }
    }
}

pub async fn tune(cmd: &TuneCmd, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    let files = repo.tracked_count().await.map_err(CliError::git)?;
    let tunes = repo.tunes().await.map_err(CliError::git)?;
    match cmd {
        TuneCmd::List => {
            let human = if tunes.is_empty() {
                format!("{files} tracked files: nothing to suggest")
            } else {
                tunes
                    .iter()
                    .map(|t| format!("{} = {}", t.key, t.value))
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            Ok(Outcome::new(
                json!({"files": files, "suggestions": tunes.iter().map(|t| json!({"key": t.key, "value": t.value})).collect::<Vec<_>>()}),
                human,
            ))
        }
        TuneCmd::Apply { key } => {
            let Some(t) = large::TUNE_KEYS.iter().find(|k| **k == key.as_str()) else {
                return Err(CliError::new(
                    exit::USAGE,
                    "usage",
                    format!("{key} is not one of {}", large::TUNE_KEYS.join(", ")),
                ));
            };
            let suggested = tunes.iter().any(|s| s.key == *t);
            let data =
                json!({"key": t, "value": "true", "changed": suggested, "dry_run": cx.dry_run});
            if !suggested {
                return Ok(Outcome::new(data, format!("{t} is not needed here")));
            }
            cx.confirm(
                format!("sets {t} = true in this repository's config"),
                data.clone(),
            )?;
            repo.set_tune(t, "true").await.map_err(CliError::git)?;
            Ok(Outcome::new(data, format!("{t} = true")))
        }
    }
}

/// `repo clone URL DEST [--partial] [--sparse]`.
pub async fn clone(
    url: &str,
    dest: &std::path::Path,
    opts: large::CloneOptions,
    cx: &Context,
) -> Result<Outcome, CliError> {
    let (_, settings) = cx.settings()?;
    let target = crate::git::branch_ops::clone_target(url, dest);
    let data = json!({"url": url, "dest": target, "partial": opts.partial, "sparse": opts.sparse,
        "dry_run": cx.dry_run});
    if cx.dry_run {
        return Ok(Outcome::new(
            data,
            format!("would clone into {}", target.display()),
        ));
    }
    let progress = crate::git::runner::Progress::default();
    crate::git::branch_ops::clone_with(&settings.git(), url, &target, opts, &cx.log, &progress)
        .await
        .map_err(CliError::git)?;
    Ok(Outcome::new(
        data,
        format!("cloned into {}", target.display()),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_must_be_named_and_safe() {
        assert!(dirs_of(&[]).is_err());
        assert!(dirs_of(&["../x".into()]).is_err());
        assert_eq!(dirs_of(&["a/".into(), "a".into()]).unwrap(), vec!["a"]);
    }
}
