//! Branches, `checkout`, tags and remotes: the same `git::branch_ops` calls the app's branch
//! panel makes.

use serde_json::{Value, json};

use crate::cli::args::{BranchCmd, CheckoutArgs, RemoteCmd, TagCmd};
use crate::cli::context::Context;
use crate::cli::exit;
use crate::cli::groups::work::check_rev;
use crate::cli::output::{CliError, Outcome};
use crate::git::refs::{Ref, RefKind};
use crate::git::repo::Repo;
use crate::git::runner::Progress;
use crate::git::{GitError, Mode};

async fn refs(repo: &Repo) -> Result<Vec<Ref>, CliError> {
    repo.refs().await.map_err(CliError::git)
}

/// The commit `rev` names, or `None` when it names none.
pub(crate) async fn resolve(repo: &Repo, rev: &str) -> Option<String> {
    if rev.starts_with('-') {
        return None;
    }
    let out = repo
        .git
        .run_async(
            [
                "rev-parse".to_string(),
                "--verify".into(),
                "--quiet".into(),
                format!("{rev}^{{commit}}"),
            ],
            Mode::Background,
        )
        .await
        .ok()?;
    Some(String::from_utf8_lossy(&out).trim().to_string()).filter(|s| !s.is_empty())
}

fn not_found(what: &str, name: &str) -> CliError {
    CliError::new(
        exit::NOT_FOUND,
        "not_found",
        format!("no {what} is called {name:?}"),
    )
}

fn exists_differently(what: &str, name: &str) -> CliError {
    CliError::new(
        exit::PRECONDITION,
        "exists",
        format!("a {what} called {name:?} already exists and points elsewhere"),
    )
}

/// git refused a name (`check_branch_name`): a usage error, not a git failure.
fn name_error(e: GitError) -> CliError {
    match e {
        GitError::Other(m) => CliError::usage("bad_name", m),
        other => CliError::git(other),
    }
}

fn kind_word(k: &RefKind) -> &'static str {
    match k {
        RefKind::Branch => "local",
        RefKind::Remote => "remote",
        RefKind::Tag => "tag",
        RefKind::Stash => "stash",
    }
}

pub async fn branch(cmd: &BranchCmd, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    match cmd {
        BranchCmd::List { local } => {
            let list: Vec<Ref> = refs(&repo)
                .await?
                .into_iter()
                .filter(|r| {
                    matches!(r.kind, RefKind::Branch)
                        || (!local && matches!(r.kind, RefKind::Remote))
                })
                .collect();
            let human = list
                .iter()
                .map(|r| format!("{} {}", if r.is_head { "*" } else { " " }, r.name))
                .collect::<Vec<_>>()
                .join("\n");
            let rows: Vec<Value> = list
                .iter()
                .map(|r| {
                    json!({
                        "name": r.name, "kind": kind_word(&r.kind), "target": r.target,
                        "current": r.is_head, "upstream": r.upstream, "ahead": r.ahead,
                        "behind": r.behind, "gone": r.gone,
                    })
                })
                .collect();
            Ok(Outcome::new(json!({ "branches": rows }), human))
        }
        BranchCmd::Create { name, at, checkout } => {
            let at = at.clone().unwrap_or_else(|| "HEAD".into());
            check_rev(&at)?;
            repo.check_branch_name(name).await.map_err(name_error)?;
            let target = resolve(&repo, &at)
                .await
                .ok_or_else(|| not_found("commit, branch or tag", &at))?;
            let existing = refs(&repo)
                .await?
                .into_iter()
                .find(|r| matches!(r.kind, RefKind::Branch) && r.name == *name);
            if let Some(r) = existing {
                if r.target != target {
                    return Err(exists_differently("branch", name));
                }
                if *checkout && !r.is_head {
                    repo.checkout_branch(name).await.map_err(CliError::git)?;
                }
                return Ok(Outcome::new(
                    json!({"name": name, "at": target, "changed": false}),
                    format!("{name} already points at {at}"),
                ));
            }
            repo.create_branch(name, &target, *checkout)
                .await
                .map_err(CliError::git)?;
            Ok(Outcome::new(
                json!({"name": name, "at": target, "changed": true, "dry_run": cx.dry_run}),
                format!("created {name} at {at}"),
            ))
        }
        BranchCmd::Rename { old, new } => {
            if !refs(&repo)
                .await?
                .iter()
                .any(|r| matches!(r.kind, RefKind::Branch) && r.name == *old)
            {
                return Err(not_found("branch", old));
            }
            repo.check_branch_name(new).await.map_err(name_error)?;
            repo.rename_branch(old, new).await.map_err(CliError::git)?;
            Ok(Outcome::new(
                json!({"old": old, "new": new, "dry_run": cx.dry_run}),
                format!("renamed {old} to {new}"),
            ))
        }
        BranchCmd::Delete {
            name,
            force,
            remote,
            both,
        } => {
            use crate::git::branch_ops::DeleteWhere;
            let which = match (*remote, *both) {
                (_, true) => DeleteWhere::Both,
                (true, false) => DeleteWhere::Remote,
                (false, false) => DeleteWhere::Local,
            };
            let plan = repo.delete_plan(name, None).await.map_err(CliError::git)?;
            if which.local() && !plan.local {
                return Err(not_found("branch", name));
            }
            if which.local() && plan.checked_out {
                return Err(CliError::new(
                    exit::PRECONDITION,
                    "checked_out",
                    format!("{name} is the branch checked out here"),
                )
                .hint("switch to another branch first"));
            }
            if which.remote() && plan.remote.is_none() {
                return Err(not_found("remote branch", name));
            }
            let lost = repo
                .lost_commits(&plan, which)
                .await
                .map_err(CliError::git)?;
            let remote_copy = plan.remote.as_ref().map(|(r, b)| format!("{r}/{b}"));
            let data = json!({
                "name": name,
                "where": which,
                "remote": remote_copy,
                "lost": lost,
                "force": force,
            });
            let place = match which {
                DeleteWhere::Local => "here".to_string(),
                DeleteWhere::Remote => format!("on {}", remote_copy.clone().unwrap_or_default()),
                DeleteWhere::Both => {
                    format!("here and on {}", remote_copy.clone().unwrap_or_default())
                }
            };
            cx.confirm(
                format!("this deletes the branch {name} {place}"),
                data.clone(),
            )?;
            if !lost.is_empty() && !force {
                return Err(CliError::new(
                    exit::PRECONDITION,
                    "unmerged",
                    format!(
                        "{} commits are only on {name} and would be lost",
                        lost.len()
                    ),
                )
                .hint("add --force as well to delete it anyway (a backup ref is kept)")
                .with_data(data));
            }
            repo.delete_branch_in(&plan, which, true, &Progress::default())
                .await
                .map_err(CliError::git)?;
            let mut out = data;
            out["dry_run"] = json!(cx.dry_run);
            Ok(Outcome::new(out, format!("deleted {name} {place}")))
        }
        BranchCmd::Upstream { upstream, branch } => {
            let branch = match branch {
                Some(b) => b.clone(),
                None => repo
                    .status()
                    .await
                    .map_err(CliError::git)?
                    .branch
                    .head
                    .ok_or_else(|| {
                        CliError::new(exit::PRECONDITION, "detached", "HEAD is detached")
                            .hint("name the branch with --branch")
                    })?,
            };
            check_rev(upstream)?;
            repo.set_upstream(&branch, upstream)
                .await
                .map_err(CliError::git)?;
            Ok(Outcome::new(
                json!({"branch": branch, "upstream": upstream, "dry_run": cx.dry_run}),
                format!("{branch} now tracks {upstream}"),
            ))
        }
    }
}

pub async fn checkout(a: &CheckoutArgs, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    check_rev(&a.target)?;
    let all = refs(&repo).await?;
    let local = all
        .iter()
        .find(|r| matches!(r.kind, RefKind::Branch) && r.name == a.target);
    let remote = all
        .iter()
        .find(|r| matches!(r.kind, RefKind::Remote) && r.name == a.target);
    let (branch, detached) = if a.detach {
        let id = resolve(&repo, &a.target)
            .await
            .ok_or_else(|| not_found("commit, branch or tag", &a.target))?;
        repo.checkout_detached(&id).await.map_err(CliError::git)?;
        (None, true)
    } else if let Some(r) = local {
        if r.is_head {
            return Ok(Outcome::new(
                json!({"target": a.target, "branch": a.target, "detached": false, "changed": false}),
                format!("already on {}", a.target),
            ));
        }
        repo.checkout_branch(&a.target)
            .await
            .map_err(CliError::git)?;
        (Some(a.target.clone()), false)
    } else if remote.is_some() {
        let remotes = repo.remotes().await.map_err(CliError::git)?;
        let name = repo
            .local_branch_for(&a.target, &remotes)
            .await
            .map_err(CliError::git)?
            .ok_or_else(|| not_found("remote branch", &a.target))?;
        repo.checkout_remote(&a.target, &name)
            .await
            .map_err(CliError::git)?;
        (Some(name), false)
    } else {
        return Err(not_found("branch", &a.target).hint("to check out a commit, add --detach"));
    };
    Ok(Outcome::new(
        json!({"target": a.target, "branch": branch, "detached": detached, "changed": true, "dry_run": cx.dry_run}),
        match &branch {
            Some(b) => format!("switched to {b}"),
            None => format!("HEAD is now at {} (detached)", a.target),
        },
    ))
}

pub async fn tag(cmd: &TagCmd, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    let mut tags: Vec<Ref> = refs(&repo)
        .await?
        .into_iter()
        .filter(|r| matches!(r.kind, RefKind::Tag))
        .collect();
    // Newest version first, as the app's left panel lists them.
    tags.sort_by(|a, b| crate::app::version_order::newest_first(&a.name, &b.name));
    match cmd {
        TagCmd::List => {
            let human = tags
                .iter()
                .map(|t| t.name.clone())
                .collect::<Vec<_>>()
                .join("\n");
            let rows: Vec<Value> = tags
                .iter()
                .map(|t| json!({"name": t.name, "target": t.target}))
                .collect();
            Ok(Outcome::new(json!({ "tags": rows }), human))
        }
        TagCmd::Create { name, at, message } => {
            let at = at.clone().unwrap_or_else(|| "HEAD".into());
            check_rev(&at)?;
            repo.check_tag_name(name).await.map_err(name_error)?;
            let target = resolve(&repo, &at)
                .await
                .ok_or_else(|| not_found("commit, branch or tag", &at))?;
            if let Some(t) = tags.iter().find(|t| t.name == *name) {
                if t.target != target {
                    return Err(exists_differently("tag", name));
                }
                return Ok(Outcome::new(
                    json!({"name": name, "at": target, "annotated": message.is_some(), "changed": false}),
                    format!("{name} already marks {at}"),
                ));
            }
            repo.create_tag(name, &target, message.as_deref())
                .await
                .map_err(CliError::git)?;
            Ok(Outcome::new(
                json!({"name": name, "at": target, "annotated": message.is_some(), "changed": true, "dry_run": cx.dry_run}),
                format!("tagged {at} as {name}"),
            ))
        }
        TagCmd::Delete { name } => {
            let t = tags
                .iter()
                .find(|t| t.name == *name)
                .ok_or_else(|| not_found("tag", name))?;
            let data = json!({"name": name, "target": t.target});
            cx.confirm(format!("this deletes the tag {name}"), data.clone())?;
            repo.delete_tag(name).await.map_err(CliError::git)?;
            Ok(Outcome::new(data, format!("deleted the tag {name}")))
        }
        TagCmd::Push { name, remote } => {
            if !tags.iter().any(|t| t.name == *name) {
                return Err(not_found("tag", name));
            }
            let remote = match remote {
                Some(r) => r.clone(),
                None => repo.default_remote().await.map_err(CliError::git)?,
            };
            check_rev(&remote)?;
            repo.push_tag(&remote, name, &Progress::default())
                .await
                .map_err(CliError::git)?;
            Ok(Outcome::new(
                json!({"name": name, "remote": remote, "dry_run": cx.dry_run}),
                format!("pushed {name} to {remote}"),
            ))
        }
    }
}

pub async fn remote(cmd: &RemoteCmd, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    let urls = repo.remote_urls().await.map_err(CliError::git)?;
    let url_of = |n: &str| {
        urls.iter()
            .find(|(name, _)| name == n)
            .map(|(_, u)| u.clone())
    };
    match cmd {
        RemoteCmd::List => {
            let human = urls
                .iter()
                .map(|(n, u)| format!("{n}\t{u}"))
                .collect::<Vec<_>>()
                .join("\n");
            let rows: Vec<Value> = urls
                .iter()
                .map(|(n, u)| json!({"name": n, "url": u}))
                .collect();
            Ok(Outcome::new(json!({ "remotes": rows }), human))
        }
        RemoteCmd::Add { name, url } => {
            if let Some(old) = url_of(name) {
                if old == *url {
                    return Ok(Outcome::new(
                        json!({"name": name, "url": url, "changed": false}),
                        format!("{name} is already {url}"),
                    ));
                }
                return Err(exists_differently("remote", name));
            }
            repo.add_remote(name, url).await.map_err(CliError::git)?;
            Ok(Outcome::new(
                json!({"name": name, "url": url, "changed": true, "dry_run": cx.dry_run}),
                format!("added {name} ({url})"),
            ))
        }
        RemoteCmd::SetUrl { name, url } => {
            let old = url_of(name).ok_or_else(|| not_found("remote", name))?;
            let changed = old != *url;
            if changed {
                repo.set_remote_url(name, url)
                    .await
                    .map_err(CliError::git)?;
            }
            Ok(Outcome::new(
                json!({"name": name, "url": url, "changed": changed, "dry_run": cx.dry_run}),
                format!("{name} is {url}"),
            ))
        }
        RemoteCmd::Remove { name } => {
            let url = url_of(name);
            if url.is_none() && !repo.remotes().await.map_err(CliError::git)?.contains(name) {
                return Err(not_found("remote", name));
            }
            let data = json!({"name": name, "url": url});
            cx.confirm(
                format!("this removes the remote {name} and its remote branches"),
                data.clone(),
            )?;
            repo.remove_remote(name).await.map_err(CliError::git)?;
            Ok(Outcome::new(data, format!("removed {name}")))
        }
    }
}
