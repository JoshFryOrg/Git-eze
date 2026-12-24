//! `repo`: the recent and pinned lists in the settings (`Settings::{toggle_pin, recent,
//! pinned}`, as the welcome screen and the switcher change them), and `repo info`.

use std::path::PathBuf;

use serde_json::{Value, json};

use crate::app::settings::Settings;
use crate::cli::args::RepoCmd;
use crate::cli::context::Context;
use crate::cli::exit;
use crate::cli::output::{CliError, Outcome};
use crate::git::ObjectFormat;

pub async fn run(cmd: &RepoCmd, cx: &Context) -> Result<Outcome, CliError> {
    match cmd {
        RepoCmd::List(a) => list(cx, a.recent, a.pinned),
        RepoCmd::Pin => pin(cx, true).await,
        RepoCmd::Unpin => pin(cx, false).await,
        RepoCmd::Alias { name, clear } => {
            let name = if *clear { Some("") } else { name.as_deref() };
            alias(cx, name).await
        }
        RepoCmd::Forget { path } => forget(cx, path.clone()).await,
        RepoCmd::Info => info(cx).await,
        RepoCmd::Open { path } => crate::cli::control::repo_open(path, cx).await,
        RepoCmd::Init {
            path,
            branch,
            commit,
        } => init(cx, path, branch.as_deref(), *commit).await,
        RepoCmd::Clone {
            url,
            dest,
            partial,
            sparse,
        } => {
            crate::cli::groups::large::clone(
                url,
                dest,
                crate::git::large::CloneOptions {
                    partial: *partial,
                    sparse: *sparse,
                },
                cx,
            )
            .await
        }
    }
}

/// `repo init`: the same typed functions the New repository dialog calls.
async fn init(
    cx: &Context,
    path: &std::path::Path,
    branch: Option<&str>,
    commit: bool,
) -> Result<Outcome, CliError> {
    use crate::git::branch_ops;
    let (_, s) = cx.settings()?;
    let git = s.git();
    let branch = match branch {
        Some(b) => b.to_string(),
        None => branch_ops::default_initial_branch(&git, &cx.log).await,
    };
    let commit = commit && branch_ops::has_files(path);
    let data = |committed: bool| json!({"path": path, "branch": branch, "committed": committed, "dry_run": cx.dry_run});
    if cx.dry_run {
        return Ok(Outcome::new(
            data(false),
            format!("would make {} a repository on {branch}", path.display()),
        ));
    }
    branch_ops::init_repo(&git, path, &branch, &cx.log)
        .await
        .map_err(CliError::git)?;
    if commit {
        branch_ops::first_commit(&git, path, "Initial commit", &cx.log)
            .await
            .map_err(CliError::git)?;
    }
    Ok(Outcome::new(
        data(commit),
        format!("made {} a repository on {branch}", path.display()),
    ))
}

fn list(cx: &Context, only_recent: bool, only_pinned: bool) -> Result<Outcome, CliError> {
    let (_, s) = cx.settings()?;
    let mut rows: Vec<(PathBuf, bool, bool)> = Vec::new();
    for p in &s.pinned {
        rows.push((p.clone(), true, s.recent.contains(p)));
    }
    for p in s.unpinned_recent() {
        rows.push((p.clone(), false, true));
    }
    rows.retain(|(_, pinned, recent)| (!only_pinned || *pinned) && (!only_recent || *recent));
    let human = rows
        .iter()
        .map(|(p, pinned, _)| format!("{}{}", if *pinned { "* " } else { "  " }, p.display()))
        .collect::<Vec<_>>()
        .join("\n");
    let repos: Vec<Value> = rows
        .iter()
        .map(|(p, pinned, recent)| json!({"path": p, "name": s.repo_name(p), "pinned": pinned, "recent": recent}))
        .collect();
    Ok(Outcome::new(json!({ "repos": repos }), human))
}

pub(crate) fn save(cx: &Context, file: &std::path::Path, s: &Settings) -> Result<(), CliError> {
    if cx.dry_run {
        return Ok(());
    }
    s.save_to(file).map_err(|e| {
        CliError::new(
            exit::PRECONDITION,
            "save_failed",
            format!("could not save {}: {e}", file.display()),
        )
    })
}

async fn pin(cx: &Context, want: bool) -> Result<Outcome, CliError> {
    let (file, mut s) = cx.settings()?;
    let root = cx.repo(&s).await?.root;
    let changed = s.pinned.contains(&root) != want;
    if changed {
        s.toggle_pin(&root);
        save(cx, &file, &s)?;
    }
    let verb = if want { "pinned" } else { "unpinned" };
    let human = match (changed, cx.dry_run) {
        (false, _) => format!("{} is already {verb}", root.display()),
        (true, true) => format!("would mark {} {verb}", root.display()),
        (true, false) => format!("{verb} {}", root.display()),
    };
    Ok(Outcome::new(
        json!({"path": root, "changed": changed, "dry_run": cx.dry_run}),
        human,
    ))
}

/// `repo alias`: sets the name the app shows (empty takes it off), or only reads it.
async fn alias(cx: &Context, name: Option<&str>) -> Result<Outcome, CliError> {
    let (file, mut s) = cx.settings()?;
    let root = cx.repo(&s).await?.root;
    let changed = name.is_some_and(|n| s.set_alias(&root, n));
    if changed {
        save(cx, &file, &s)?;
    }
    let shown = s.repo_name(&root);
    let human = match (name, changed, cx.dry_run) {
        (None, ..) => shown.clone(),
        (_, false, _) => format!("{} is already shown as {shown}", root.display()),
        (_, true, true) => format!("would show {} as {shown}", root.display()),
        (_, true, false) => format!("{} is now shown as {shown}", root.display()),
    };
    Ok(Outcome::new(
        json!({"path": root, "name": shown, "alias": s.repo(&root).alias, "changed": changed, "dry_run": cx.dry_run}),
        human,
    ))
}

async fn forget(cx: &Context, path: Option<PathBuf>) -> Result<Outcome, CliError> {
    let (file, mut s) = cx.settings()?;
    // A listed path is taken as written (the folder may be gone); else the repository.
    let target = match path {
        Some(p) if s.recent.contains(&p) || s.pinned.contains(&p) => p,
        Some(p) => crate::cli::context::open_repo(&s.git(), &p, &cx.log)
            .await
            .map(|r| r.root)
            .unwrap_or(p),
        None => cx.repo(&s).await?.root,
    };
    let before = (s.recent.len(), s.pinned.len());
    s.recent.retain(|p| *p != target);
    s.pinned.retain(|p| *p != target);
    let changed = before != (s.recent.len(), s.pinned.len());
    if changed {
        save(cx, &file, &s)?;
    }
    let human = match (changed, cx.dry_run) {
        (false, _) => format!("{} is not on the lists", target.display()),
        (true, true) => format!("would forget {}", target.display()),
        (true, false) => format!("forgot {}", target.display()),
    };
    Ok(Outcome::new(
        json!({"path": target, "changed": changed, "dry_run": cx.dry_run}),
        human,
    ))
}

fn format_name(f: &ObjectFormat) -> String {
    match f {
        ObjectFormat::Sha1 => "sha1".into(),
        ObjectFormat::Sha256 => "sha256".into(),
        ObjectFormat::Other { name, .. } => name.clone(),
    }
}

async fn info(cx: &Context) -> Result<Outcome, CliError> {
    let (_, s) = cx.settings()?;
    let repo = cx.repo(&s).await?;
    let branch = repo.status().await.ok().and_then(|st| st.branch.head);
    let prefs = serde_json::to_value(s.repo(&repo.root)).unwrap_or(Value::Null);
    let data = json!({
        "path": repo.root,
        "name": s.repo_name(&repo.root),
        "bare": repo.bare,
        "branch": branch,
        "object_format": format_name(&repo.format),
        "pinned": s.pinned.contains(&repo.root),
        "recent": s.recent.contains(&repo.root),
        "prefs": prefs,
    });
    let human = format!(
        "{}\nbranch: {}\nformat: {}",
        repo.root.display(),
        branch.as_deref().unwrap_or("(detached)"),
        format_name(&repo.format)
    );
    Ok(Outcome::new(data, human))
}
